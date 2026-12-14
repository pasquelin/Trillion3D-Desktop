//! The outputs of the graph and their point of service (§3.3, §3.7, §3.9, §3.10, §4).
//!
//! - **Contributions** come through a bounded queue without a lock (`ContributionSink`): a full
//!   queue gives the contribution back, never a wait. A withdrawal is the deposit of an empty
//!   contribution.
//! - **The point of service** (`RenderGraphs::serve`), off the image: it applies the
//!   contributions; for each output whose shape key changed (a contribution, a setting of shape,
//!   the table of its device, an extent past the capacity of its form), it compiles a form, makes
//!   the objects of the card it asks, binds it, and makes the graph of its image, which the owner
//!   of the output takes (`take_ready_graph`) to deposit or replace it in its stage. The objects
//!   of the form replaced are given back once the owner took the new graph. A compilation that
//!   fails leaves the form in place and is not tried again until something changes (D16).
//! - **The arena of the transients** is one per device (`render_graph.arena.scope = device`),
//!   sized at the largest form in place on it; one that must grow is made anew, its generation
//!   raised, and every output of the device is bound again: their kept tapes do not survive it.
//!   The heaps replaced are given back once every output of the device took its new graph. With
//!   `render_graph.arena.scope = image`, each output has a set of heaps per region of the upload
//!   ring of its device, and each transient an object in each: an image takes the one of the
//!   region the device gave it, which no image before on it still uses, so that no image waits
//!   at its entry for another.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use t3dd_alloc::MemoryAccount;
use t3dd_base::{ModuleName, NameKey};
use t3dd_collections::BoundedQueue;
use t3dd_gpu::{
    AccessMask, BindIndex, BufferDesc, BufferUsage, DeviceObject, GpuDevice, HeapDesc, HeapId,
    ImageAccess, Layout, MemoryKind, PassHeader, PassRegion, Placement, QueueRole, StageMask,
    SyncCut, TextureDesc, TextureFormat, TextureUsage, ViewDesc, ViewResource,
};
use t3dd_module::ServiceRequester;
use t3dd_tasks::{BoundGraph, GraphCompiler};

use crate::bind::{CardObject, bind, first_layouts};
use crate::compile::graph::ResourceRole;
use crate::compile::memory::CLASSES;
use crate::compile::{
    CompileInput, CompiledRenderGraph, CutsMode, FootprintSource, OrderMode, ResourceShape, compile,
};
use crate::declare::{ContributionId, ImportedBuffer, ImportedTexture, PassSet, ResourceOrigin};
use crate::error::{RenderGraphError, refused};
use crate::image::PlanSwitches;
use crate::nodes::{OutputImage, OutputImageParts, image_graph};
use crate::output::{OutputDesc, OutputExtent, OutputHooks, capacity_for, fits, rendered_extent};
use crate::policy::{ArenaScope, MeasuredPolicy};
use crate::record::NeutralObjects;

/// Fixed (format): the side of the neutral texture of a device, the one texel a refused token
/// or a lost import of a texture reads.
const NEUTRAL_SIDE: u32 = 1;

/// An output of the graph: its slot and the generation of the slot; a stale identifier is
/// refused (`render_graph.unknown_output`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct RenderOutputId {
    slot: u32,
    generation: u32,
}

impl RenderOutputId {
    /// Whether `text` is its text, `<slot>v<generation>`, as the commands write it: read
    /// without making a text.
    pub(crate) fn is_text(self, text: &str) -> bool {
        text.split_once('v').is_some_and(|(slot, generation)| {
            number(slot) == Some(self.slot) && number(generation) == Some(self.generation)
        })
    }

    /// Its text, `<slot>v<generation>`, as the commands write it.
    pub fn to_text(self) -> String {
        format!("{}v{}", self.slot, self.generation)
    }
}

/// The number `text` writes in decimal digits alone, without a zero ahead of another digit, as
/// `to_text` writes it; `None` for any other text.
fn number(text: &str) -> Option<u32> {
    let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let leading_zero = text.len() > 1 && text.starts_with('0');
    (digits && !leading_zero)
        .then(|| text.parse().ok())
        .flatten()
}

/// What comes through the queue of the contributions: a contribution for an output; an empty
/// one withdraws the one of its identifier.
type Deposit = (RenderOutputId, PassSet);

/// Where contributions are deposited from any thread: a clone of the bounded queue of the
/// module. A deposit never waits.
#[derive(Clone, Debug)]
pub struct ContributionSink {
    queue: Arc<BoundedQueue<Deposit>>,
    service: Arc<OnceLock<ServiceRequester>>,
}

impl ContributionSink {
    /// Deposits `set` for `output`, applied at the next point of service.
    ///
    /// # Errors
    ///
    /// The set itself when the queue is full (`render_graph.contribution_queue_full`): its author
    /// gives it again at the next point of service; nothing waits, nothing is lost.
    pub fn deposit(&self, output: RenderOutputId, set: PassSet) -> Result<(), PassSet> {
        self.queue.push((output, set)).map_err(|(_, set)| set)?;
        ask_service(&self.service);
        Ok(())
    }

    /// Withdraws the contribution `contribution` from `output`: the deposit of it empty.
    ///
    /// # Errors
    ///
    /// The identifier itself when the queue is full.
    pub fn withdraw(
        &self,
        output: RenderOutputId,
        contribution: ContributionId,
    ) -> Result<(), ContributionId> {
        self.deposit(output, PassSet::withdrawn(contribution))
            .map_err(|_| contribution)
    }
}

/// The settings the outputs read, resolved from `render_graph.*` (§9).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct GraphSettings {
    /// `render_graph.order`.
    pub order: OrderMode,
    /// `render_graph.alias.mode`: whether the transients share memory.
    pub alias: bool,
    /// `render_graph.cuts.mode`: `None` for `auto`, the table of the device.
    pub cuts: Option<CutsMode>,
    /// `render_graph.arena.scope`: `None` for `auto`.
    pub arena: Option<ArenaScope>,
    /// `render_graph.extent.headroom_permille`.
    pub headroom_permille: u32,
    /// `render_graph.memory.warn_permille`.
    pub warn_permille: u32,
    /// `render_graph.kept.enabled`, `render_graph.skip_unchanged` and `render_graph.record.split`:
    /// read by each image, never compiled.
    pub switches: PlanSwitches,
    /// `render_graph.limits.passes`.
    pub limit_passes: u32,
    /// `render_graph.limits.resources`.
    pub limit_resources: u32,
    /// `render_graph.timing.per_pass`: whether each pass has a range of time of the card.
    pub timing: bool,
    /// `render_graph.unused.window_ms`, in nanoseconds: how long a use never bound by the
    /// recording of its pass is watched before it is said.
    pub unused_window_ns: u64,
    /// `render_graph.extent.shrink_after_ms`, in nanoseconds.
    pub shrink_after_ns: u64,
    /// `render_graph.memory.release_after_ms`, in nanoseconds.
    pub release_after_ns: u64,
    /// `render_graph.neutral.buffer_bytes`: the bytes of the neutral buffer of a device, made
    /// with its first form.
    pub neutral_buffer_bytes: u64,
    /// `render_graph.stats.history_images`: the images whose times each form keeps.
    pub timing_images: u32,
}

/// What the commands read of one output, off the image.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OutputFacts {
    /// The device of its gate, by its group.
    pub device: u32,
    /// Its contributions.
    pub contributions: u32,
    /// The extent its owner asks.
    pub extent: [u32; t3dd_gpu::EXTENT_AXES],
    /// The capacity of its form.
    pub capacity: [u32; t3dd_gpu::EXTENT_AXES],
    /// The forms made since it opened.
    pub compiled: u64,
    /// The compilations refused since it opened.
    pub refused: u64,
}

/// What the commands read of the arena of one device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DeviceMemory {
    /// The device, by its group.
    pub device: u32,
    /// The bytes of its heap of each class.
    pub heap_bytes: [u64; CLASSES],
    /// Its generation: raised each time it is made anew.
    pub generation: u64,
    /// The heaps it replaced, not given back yet.
    pub stale_heaps: u32,
    /// The outputs open on it.
    pub outputs: u32,
    /// The largest arena a form in place on it asks: its peak.
    pub forms_bytes: u64,
}

/// What a point of service did.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ServeReport {
    /// Contributions applied.
    pub applied: u32,
    /// Forms compiled.
    pub compiled: u32,
    /// Compilations refused.
    pub failed: u32,
    /// Arenas made anew.
    pub arenas: u32,
    /// Arenas given back after `render_graph.memory.release_after_ms` without a form.
    pub arenas_released: u32,
    /// Forms kept whose code of passes was taken from a contribution deposited again with the
    /// same declarations: a new image of the same form, nothing compiled, nothing made.
    pub codes_taken: u32,
}

/// What the module says of its outputs at its point of service, each by its event.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Said {
    /// A form compiled, made and bound (`render_graph.compiled`).
    Compiled {
        /// The output.
        output: RenderOutputId,
        /// The passes of the form.
        passes: u32,
    },
    /// A compilation refused (`render_graph.compile_failed`).
    Refused {
        /// The output.
        output: RenderOutputId,
        /// The refusal.
        error: RenderGraphError,
    },
    /// Passes skipped since the last point of service (`render_graph.pass_skipped`): one event
    /// that counts, never one per image.
    Skipped {
        /// The output.
        output: RenderOutputId,
        /// The passes skipped.
        passes: u64,
    },
    /// An import whose producer is gone, said once (`render_graph.import_lost`).
    ImportLost {
        /// The output.
        output: RenderOutputId,
        /// The imports lost at the last image.
        imports: u64,
    },
    /// A use never bound by the recordings of its pass during `render_graph.unused.window_ms`
    /// (`render_graph.declared_unused`): said only, never removed (§3.6, the observation).
    Unused {
        /// The output.
        output: RenderOutputId,
        /// The position of the pass in the order of submission.
        position: u32,
        /// The rank of the use in its pass.
        rank: u32,
    },
    /// An optional pass switched (`render_graph.pass_state_changed`).
    Switched {
        /// The output.
        output: RenderOutputId,
        /// The position of the pass in the order of submission.
        position: u32,
        /// Whether it is off now.
        off: bool,
    },
}

/// Where the watch of the uses never bound of one pass stands (§3.6, the observation).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum UnusedWatch {
    /// The pass has not recorded yet: its window has not begun.
    NotRecorded,
    /// Seen recorded at this point of service, on the clock of the engine: its window began.
    Since(u64),
    /// Its uses never bound were said, once.
    Said,
}

/// What an image of an output is made of besides its output and the settings of the module.
struct FormParts {
    form: CompiledRenderGraph,
    bound: crate::bind::BoundForm,
    slot: t3dd_gpu::ImageTapesSlot,
    claims: Arc<core::sync::atomic::AtomicU64>,
    neutral: NeutralObjects,
    /// Whether a case still takes the heaps of the form before over.
    takes_over: bool,
}

/// The heaps of an arena, one per class of heap: each its heap and its bytes.
type Heaps = [Option<(HeapId, u64)>; CLASSES];

/// Fixed (structure): the words of a shape key: the content of the sets, the capacity, the images
/// in flight, the order, the alias, the cuts, the scope, the warning, the two limits, the timing.
const SHAPE_WORDS: usize = 11;
/// Fixed (structure): the bytes of one word of a shape key.
const WORD_BYTES: usize = core::mem::size_of::<u64>();

/// The neutral objects of a device: what a token refused or an import lost reads, never an
/// object of a form.
#[derive(Debug)]
struct Neutral {
    objects_read: NeutralObjects,
    /// The texture, the buffer and their views, as made.
    made: Made,
    /// Whether their value was copied into them: tried again at each point of service until a
    /// background region of the upload ring is free for it.
    filled: bool,
}

impl Neutral {
    /// Their value copied once, off the image, then laid out for a read: whether they are filled
    /// now. A background region not free yet (the first point of service of the card opens them)
    /// is tried again at the next point of service.
    fn fill(&mut self, device: &GpuDevice) {
        let api = device.capabilities().profile().column;
        let objects = self.objects_read;
        self.filled = device
            .begin_background_region()
            .and_then(|mut region| {
                let tape = neutral_tape(device, &objects, region.pass_region(), api)?;
                device.submit_background(QueueRole::Main, &[&tape], &[], Some(&mut region))
            })
            .is_ok();
    }
}

/// What the module holds of one device: the arena of its transients shared by its outputs, the
/// claims of its cases of image, its neutral objects.
#[derive(Debug)]
struct DeviceArena {
    group: u32,
    generation: u64,
    heaps: Heaps,
    claims: Arc<AtomicU64>,
    /// The gate of its device, to give its objects back.
    access: ImageAccess,
    /// Since when no form in place needs its heaps, on the clock of the engine.
    idle_since: Option<u64>,
    /// The heaps replaced, given back once every output of the device took a graph bound on the
    /// heaps in place.
    stale: Vec<HeapId>,
    neutral: Option<Neutral>,
}

impl DeviceArena {
    /// Puts `heaps` in place of its heaps, kept until the outputs of the device leave them:
    /// they bind again at their next service.
    fn replace_heaps(&mut self, heaps: Heaps) {
        self.stale
            .extend(self.heaps.iter().flatten().map(|(heap, _)| *heap));
        self.heaps = heaps;
        self.generation += 1;
    }

    /// The neutral objects of the device, made the first time they are asked; what was made is
    /// given back on a refusal.
    fn neutral(
        &mut self,
        device: &GpuDevice,
        account: MemoryAccount,
        buffer_bytes: u64,
    ) -> Result<NeutralObjects, RenderGraphError> {
        if let Some(neutral) = &self.neutral {
            return Ok(neutral.objects_read);
        }
        let name = t3dd_collections::intern("render_graph.neutral").map_err(refused)?;
        let mut made = Made::default();
        let objects = neutral_objects(device, account, name, buffer_bytes, &mut made);
        let objects_read = match objects {
            Ok(objects) => objects,
            Err(error) => {
                give_back_objects(device, made);
                return Err(refused(error));
            }
        };
        let mut neutral = Neutral {
            objects_read,
            made,
            filled: false,
        };
        neutral.fill(device);
        self.neutral = Some(neutral);
        Ok(objects_read)
    }

    /// Copies the value of its neutral texture when it is not yet: at each point of service
    /// until a background region is free.
    fn fill_neutral(&mut self) {
        let Some(neutral) = self.neutral.as_mut().filter(|neutral| !neutral.filled) else {
            return;
        };
        if let Some(device) = self.access.enter() {
            neutral.fill(&device);
        }
    }

    /// Gives back every object it holds: at the end of the module.
    fn release(&mut self) {
        let Some(device) = self.access.enter() else {
            return;
        };
        let heaps = self.heaps.iter().flatten().map(|(heap, _)| *heap);
        for heap in heaps.chain(self.stale.drain(..)) {
            let _ = device.destroy(DeviceObject::Heap(heap));
        }
        self.heaps = [None; CLASSES];
        if let Some(neutral) = self.neutral.take() {
            give_back_objects(&device, neutral.made);
        }
    }
}

/// The objects of the card a form made, given back when another replaces it.
#[derive(Debug, Default)]
pub(crate) struct Made {
    objects: Vec<DeviceObject>,
}

/// One output.
struct Output {
    desc: OutputDesc,
    hooks: Box<dyn OutputHooks>,
    extent: OutputExtent,
    sets: Vec<PassSet>,
    /// The content word of its contributions (`content_word`), computed at each deposit: the same
    /// declarations deposited again give the same word, and compile nothing.
    content: u64,
    /// The content word of the contributions the form in place was compiled from: a deposit takes
    /// its code into it only when its content is this one.
    image_content: u64,
    /// The words of the shape and the generation of the arena last tried, made or refused:
    /// neither is tried again until one of them changes. The words themselves, compared exactly:
    /// no hash computed at a point of service where nothing changed.
    tried: Option<([u64; SHAPE_WORDS], u64)>,
    /// The shape key of the words last tried (§3.7): their content hash, computed only when they
    /// change; `None` before a first try.
    shape_key: Option<u64>,
    capacity: [u32; t3dd_gpu::EXTENT_AXES],
    image: Option<Arc<OutputImage>>,
    made: Made,
    /// The objects of the forms replaced, given back once the owner took the new graph.
    retiring: Made,
    /// Its own heaps, one set per region of the upload ring, when its arena is one per image in
    /// flight (`render_graph.arena.scope = image`); none otherwise.
    heaps: Vec<Heaps>,
    /// The scope of the arena of the form in place.
    scope: ArenaScope,
    ready: Option<BoundGraph>,
    failed: Option<RenderGraphError>,
    arena_generation: u64,
    /// Since when its capacity is larger than a new form would take.
    oversized_since: Option<u64>,
    /// The passes skipped already said, by the image in place.
    skipped_said: u64,
    /// The forms made since it opened.
    compiled: u64,
    /// The compilations refused since it opened.
    refused: u64,
    /// Whether a contribution was deposited since the last point of service: its code is taken
    /// even when its declarations are those of the form in place.
    code_deposited: bool,
    /// Whether a lost import was said.
    lost_said: bool,
    /// The watch of the uses never bound of each pass of the form in place, by position.
    unused: Vec<UnusedWatch>,
    /// The optional passes switched off, by name: applied again to each new form.
    switched_off: Vec<NameKey>,
}

/// Whether `output` may still have an image on heaps `arena` replaced: its form in place bound on
/// an older generation of them, or, whatever the scope of its new form, a graph not taken yet or
/// the objects of the form it replaced not given back (the old graph still in its stage).
fn holds_old_heaps(output: &Output, arena: &DeviceArena) -> bool {
    output.desc.access.group() == arena.group
        && (output.holds_device_arena() && output.arena_generation != arena.generation
            || output.in_passage())
}

impl Output {
    /// Whether it is between two forms: a graph made and not taken, or the objects of the form
    /// replaced not given back.
    fn in_passage(&self) -> bool {
        self.ready.is_some() || !self.retiring.objects.is_empty()
    }

    /// Whether its form in place has transients placed in the arena of its device.
    fn holds_device_arena(&self) -> bool {
        self.scope == ArenaScope::Device
            && self
                .image
                .as_ref()
                .is_some_and(|image| image.form().arena_bytes() > 0)
    }
}

/// The outputs of the graph: the state of the module.
pub struct RenderGraphs {
    outputs: Vec<Option<Output>>,
    generations: Vec<u32>,
    queue: Arc<BoundedQueue<Deposit>>,
    service: Arc<OnceLock<ServiceRequester>>,
    arenas: Vec<DeviceArena>,
    policies: Vec<(u32, MeasuredPolicy)>,
    settings: GraphSettings,
    footprints: Option<Box<dyn FootprintSource + Send + Sync>>,
    account: MemoryAccount,
    module: ModuleName,
    /// The compilations made since the module last said them.
    said: Vec<Said>,
    /// The instant of the point of service, on the clock of the engine.
    now_ns: u64,
    /// The participants of the machine, read at the opening: the most units of a long pass.
    max_units: u32,
    /// The shape keys computed since the opening: what proves none is computed where nothing
    /// changed.
    #[cfg(test)]
    pub(crate) shape_hashes: u32,
}

impl core::fmt::Debug for RenderGraphs {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("RenderGraphs")
            .field("outputs", &self.outputs.iter().flatten().count())
            .finish_non_exhaustive()
    }
}

/// The identifier of the output at `slot`, of its generation in `generations`.
fn id_at(generations: &[u32], slot: usize) -> RenderOutputId {
    RenderOutputId {
        slot: t3dd_base::noise::saturated_u32(slot),
        generation: generations.get(slot).copied().unwrap_or(0),
    }
}

/// Asks the point of service of the module, once it is known: a store and a wake, never a wait.
fn ask_service(service: &OnceLock<ServiceRequester>) {
    if let Some(service) = service.get() {
        service.request();
    }
}

impl RenderGraphs {
    /// The outputs of a module `module`, under `settings`, its contributions through a queue of
    /// `queue` places (`render_graph.contribution_queue`), its objects under `account`. The
    /// footprints of the device are read by `footprints` (`gpu.md` demand G6); without them, an
    /// output whose form holds a transient is refused and said.
    pub fn new(
        module: ModuleName,
        settings: GraphSettings,
        queue: NonZeroUsize,
        account: MemoryAccount,
        footprints: Option<Box<dyn FootprintSource + Send + Sync>>,
    ) -> Self {
        Self {
            outputs: Vec::new(),
            generations: Vec::new(),
            queue: Arc::new(BoundedQueue::new(queue)),
            service: Arc::default(),
            arenas: Vec::new(),
            policies: Vec::new(),
            settings,
            footprints,
            account,
            module,
            said: Vec::new(),
            now_ns: 0,
            max_units: t3dd_base::processing_units_seen().unwrap_or(1),
            #[cfg(test)]
            shape_hashes: 0,
        }
    }

    /// Where contributions are deposited.
    pub fn sink(&self) -> ContributionSink {
        ContributionSink {
            queue: Arc::clone(&self.queue),
            service: Arc::clone(&self.service),
        }
    }

    /// The service of the module, asked by each deposit.
    pub fn set_service(&mut self, service: ServiceRequester) {
        let _ = self.service.set(service);
    }

    /// The compilations made since the last call, for the module to say them.
    pub fn take_said(&mut self) -> impl Iterator<Item = Said> + '_ {
        self.said.drain(..)
    }

    /// The words of the slot and the generation of `id`, for an event.
    pub fn words(id: RenderOutputId) -> (u64, u64) {
        (u64::from(id.slot), u64::from(id.generation))
    }

    /// What the commands read of the output `id`; `None` for an output not open.
    pub fn output_facts(&self, id: RenderOutputId) -> Option<OutputFacts> {
        let output = self.output(id).ok()?;
        Some(OutputFacts {
            device: output.desc.access.group(),
            contributions: t3dd_base::noise::saturated_u32(output.sets.len()),
            extent: output.extent.read(),
            capacity: output.capacity,
            compiled: output.compiled,
            refused: output.refused,
        })
    }

    /// What the commands read of the arena of each device, in the order the devices were met.
    pub fn device_memory(&self) -> impl Iterator<Item = DeviceMemory> + '_ {
        self.arenas.iter().map(|arena| {
            // Its outputs and the largest arena of a form in place on it, in one pass.
            let (outputs, forms_bytes) = self
                .outputs
                .iter()
                .flatten()
                .filter(|output| output.desc.access.group() == arena.group)
                .fold((0usize, 0u64), |(count, most), output| {
                    let bytes = output
                        .image
                        .as_ref()
                        .filter(|_| output.holds_device_arena())
                        .map_or(0, |image| image.form().region_arena_bytes());
                    (count + 1, most.max(bytes))
                });
            DeviceMemory {
                device: arena.group,
                heap_bytes: arena.heaps.map(|heap| heap.map_or(0, |(_, held)| held)),
                generation: arena.generation,
                stale_heaps: t3dd_base::noise::saturated_u32(arena.stale.len()),
                outputs: t3dd_base::noise::saturated_u32(outputs),
                forms_bytes,
            }
        })
    }

    /// Whether an output is open on the device `group`.
    pub fn has_device(&self, group: u32) -> bool {
        self.outputs
            .iter()
            .flatten()
            .any(|output| output.desc.access.group() == group)
    }

    /// The devices of the outputs open, by the group of their gate.
    pub fn devices(&self) -> Vec<u32> {
        let mut groups: Vec<u32> = Vec::new();
        for output in self.outputs.iter().flatten() {
            let group = output.desc.access.group();
            if !groups.contains(&group) {
                groups.push(group);
            }
        }
        groups
    }

    /// Forces the line `kind` (`cuts`, `arena`) of the table of the device `group` to `choice`,
    /// or gives it back to the measure (`measured`), and asks the service that compiles its
    /// outputs again.
    ///
    /// # Errors
    ///
    /// `render_graph.unknown_output` when no output is open on the device `group`.
    pub fn force_policy(&mut self, group: u32, line: PolicyLine) -> Result<(), RenderGraphError> {
        if !self.has_device(group) {
            return Err(RenderGraphError::UnknownOutput);
        }
        let mut policy = self.policy(group);
        let defaults = MeasuredPolicy::default();
        let forced = crate::policy::PolicyChoice::Forced;
        match line {
            PolicyLine::Cuts(Some(mode)) => policy.cuts = (mode, forced),
            PolicyLine::Cuts(None) => policy.cuts = defaults.cuts,
            PolicyLine::Arena(Some(scope)) => policy.arena = (scope, forced),
            PolicyLine::Arena(None) => policy.arena = defaults.arena,
        }
        self.set_policy(group, policy);
        Ok(())
    }

    /// Gives back the arenas held past the largest form in place on their device: made anew at
    /// the next point of service at the size of their forms, their outputs bound again. The bytes
    /// given back.
    pub fn trim(&mut self) -> u64 {
        let mut given = 0u64;
        for arena in &mut self.arenas {
            let mut needed = [0u64; CLASSES];
            for output in self.outputs.iter().flatten() {
                if output.desc.access.group() != arena.group || !output.holds_device_arena() {
                    continue;
                }
                if let Some(image) = &output.image {
                    for (need, &bytes) in needed.iter_mut().zip(image.form().arena.iter()) {
                        *need = (*need).max(bytes);
                    }
                }
            }
            let held: u64 = arena.heaps.iter().flatten().map(|(_, bytes)| *bytes).sum();
            let kept: u64 = needed.iter().sum();
            if held <= kept {
                continue;
            }
            arena.replace_heaps([None; CLASSES]);
            given += held - kept;
        }
        if given > 0 {
            ask_service(&self.service);
        }
        given
    }

    /// Applies new settings: each image reads its switches at once; what changes a form is
    /// compiled at the point of service it asks, and only for what it changes (the shape key).
    pub fn apply_settings(&mut self, settings: GraphSettings) {
        if settings == self.settings {
            return;
        }
        self.settings = settings;
        for output in self.outputs.iter().flatten() {
            if let Some(image) = &output.image {
                image.set_switches(settings.switches);
            }
        }
        ask_service(&self.service);
    }

    /// The output `id`.
    fn output(&self, id: RenderOutputId) -> Result<&Output, RenderGraphError> {
        let slot = usize::try_from(id.slot).map_err(|_| RenderGraphError::UnknownOutput)?;
        (self.generations.get(slot) == Some(&id.generation))
            .then(|| self.outputs.get(slot).and_then(Option::as_ref))
            .flatten()
            .ok_or(RenderGraphError::UnknownOutput)
    }

    /// The output `id`, to change.
    fn output_mut(&mut self, id: RenderOutputId) -> Result<&mut Output, RenderGraphError> {
        let slot = usize::try_from(id.slot).map_err(|_| RenderGraphError::UnknownOutput)?;
        if self.generations.get(slot) != Some(&id.generation) {
            return Err(RenderGraphError::UnknownOutput);
        }
        self.outputs
            .get_mut(slot)
            .and_then(Option::as_mut)
            .ok_or(RenderGraphError::UnknownOutput)
    }

    /// Opens an output of `desc`, its owner's nodes made by `hooks` at each form.
    ///
    /// # Errors
    ///
    /// `render_graph.name_taken` when an output of that name is open.
    pub fn open_output(
        &mut self,
        desc: OutputDesc,
        hooks: Box<dyn OutputHooks>,
    ) -> Result<RenderOutputId, RenderGraphError> {
        if self
            .outputs
            .iter()
            .flatten()
            .any(|output| output.desc.name == desc.name)
        {
            return Err(RenderGraphError::NameTaken { name: desc.name });
        }
        let output = Output {
            extent: OutputExtent::new(desc.extent),
            capacity: [0; t3dd_gpu::EXTENT_AXES],
            desc,
            hooks,
            sets: Vec::new(),
            content: crate::content::content_word(&[]),
            image_content: crate::content::content_word(&[]),
            tried: None,
            shape_key: None,
            image: None,
            made: Made::default(),
            retiring: Made::default(),
            heaps: Vec::new(),
            scope: ArenaScope::Device,
            ready: None,
            failed: None,
            arena_generation: 0,
            oversized_since: None,
            skipped_said: 0,
            compiled: 0,
            refused: 0,
            code_deposited: false,
            lost_said: false,
            unused: Vec::new(),
            switched_off: Vec::new(),
        };
        let slot = match self.outputs.iter().position(Option::is_none) {
            Some(free) => free,
            None => {
                self.outputs.push(None);
                self.generations.push(0);
                self.outputs.len() - 1
            }
        };
        if let (Some(place), Some(generation)) =
            (self.outputs.get_mut(slot), self.generations.get_mut(slot))
        {
            *generation = generation.wrapping_add(1);
            *place = Some(output);
            return Ok(RenderOutputId {
                slot: t3dd_base::noise::saturated_u32(slot),
                generation: *generation,
            });
        }
        Err(RenderGraphError::UnknownOutput)
    }

    /// Closes the output `id`: its form, the objects it made and its own heaps are given back.
    ///
    /// # Errors
    ///
    /// `render_graph.unknown_output`.
    pub fn close_output(&mut self, id: RenderOutputId) -> Result<(), RenderGraphError> {
        self.output(id)?;
        let slot = usize::try_from(id.slot).map_err(|_| RenderGraphError::UnknownOutput)?;
        if let Some(output) = self.outputs.get_mut(slot).and_then(Option::take) {
            release_output(output);
        }
        Ok(())
    }

    /// The extent of the output `id`, which its owner writes at any time.
    ///
    /// # Errors
    ///
    /// `render_graph.unknown_output`.
    pub fn extent_handle(&self, id: RenderOutputId) -> Result<OutputExtent, RenderGraphError> {
        Ok(self.output(id)?.extent.clone())
    }

    /// The graph of the image of the output `id` made at the last point of service, for its
    /// owner to deposit or replace in its stage: the objects of the form it replaces are given
    /// back now, the card retiring them once the images that use them ended.
    pub fn take_ready_graph(&mut self, id: RenderOutputId) -> Option<BoundGraph> {
        let output = self.output_mut(id).ok()?;
        let graph = output.ready.take()?;
        give_back(&output.desc, core::mem::take(&mut output.retiring));
        Some(graph)
    }

    /// The image state of the output `id`: its form, its counts.
    pub fn image(&self, id: RenderOutputId) -> Option<Arc<OutputImage>> {
        self.output(id).ok()?.image.clone()
    }

    /// The shape key of the output `id` (§3.7), the content hash of the words of the shape last
    /// tried; `None` before a first try.
    pub fn shape_key(&self, id: RenderOutputId) -> Option<u64> {
        self.output(id).ok()?.shape_key
    }

    /// The refusal of the last compilation of the output `id`, while it stands.
    pub fn failure(&self, id: RenderOutputId) -> Option<RenderGraphError> {
        self.output(id).ok()?.failed
    }

    /// The table of policy of the device of `group`.
    pub fn policy(&self, group: u32) -> MeasuredPolicy {
        self.policies
            .iter()
            .find(|(device, _)| *device == group)
            .map_or_else(MeasuredPolicy::default, |(_, policy)| *policy)
    }

    /// Writes the table of policy of the device of `group`: its outputs compile again at the
    /// point of service it asks, those whose form the table changes.
    pub fn set_policy(&mut self, group: u32, policy: MeasuredPolicy) {
        match self
            .policies
            .iter_mut()
            .find(|(device, _)| *device == group)
        {
            Some((_, line)) => *line = policy,
            None => self.policies.push((group, policy)),
        }
        ask_service(&self.service);
    }

    /// The identifiers of the outputs open.
    pub fn outputs(&self) -> impl Iterator<Item = (RenderOutputId, NameKey)> + '_ {
        self.outputs
            .iter()
            .enumerate()
            .filter_map(|(slot, output)| {
                let output = output.as_ref()?;
                Some((id_at(&self.generations, slot), output.desc.name))
            })
    }

    /// The point of service: applies the contributions, then compiles, makes and binds the form
    /// of every output whose shape key changed, and makes the graph of its image.
    pub fn serve(&mut self, compiler: &GraphCompiler, now_ns: u64) -> ServeReport {
        self.now_ns = now_ns;
        let mut report = ServeReport::default();
        while let Some((id, set)) = self.queue.pop() {
            report.applied += 1;
            if let Ok(output) = self.output_mut(id) {
                // In place of the one before of its contribution, in its place: the order of the
                // contributions, and so their content, does not change with a deposit again.
                if set.is_empty() {
                    output
                        .sets
                        .retain(|other| other.contribution != set.contribution);
                } else if let Some(place) = output
                    .sets
                    .iter_mut()
                    .find(|other| other.contribution == set.contribution)
                {
                    *place = set;
                } else {
                    output.sets.push(set);
                }
                output.code_deposited = true;
            }
        }
        // The content of each output deposited into, once for all its deposits of this point.
        for output in self.outputs.iter_mut().flatten() {
            if output.code_deposited {
                output.content = crate::content::content_word(&output.sets);
            }
        }
        for slot in 0..self.outputs.len() {
            self.serve_output(slot, compiler, &mut report);
        }
        self.open_regions();
        for arena in &mut self.arenas {
            arena.fill_neutral();
        }
        self.watch_images();
        self.watch_unused();
        // The stale heaps are given back at its end.
        report.arenas_released = self.release_idle_arenas();
        report
    }

    /// Notes what the images of each output did since the last point of service: the passes
    /// skipped, an import lost.
    fn watch_images(&mut self) {
        for (slot, output) in self.outputs.iter_mut().enumerate() {
            let Some(output) = output.as_mut() else {
                continue;
            };
            let Some(image) = &output.image else {
                continue;
            };
            let id = id_at(&self.generations, slot);
            let skipped = image.counts.skipped.load(Ordering::Relaxed);
            if skipped > output.skipped_said {
                self.said.push(Said::Skipped {
                    output: id,
                    passes: skipped - output.skipped_said,
                });
            }
            output.skipped_said = skipped;
            let lost = image.counts.imports_lost.load(Ordering::Relaxed);
            if lost > 0 && !output.lost_said {
                self.said.push(Said::ImportLost {
                    output: id,
                    imports: lost,
                });
            }
            output.lost_said = lost > 0;
        }
    }

    /// Says, once per form, the uses its passes never bound during
    /// `render_graph.unused.window_ms` of their recordings: said only, never removed (§3.6).
    fn watch_unused(&mut self) {
        let now = self.now_ns;
        let window = self.settings.unused_window_ns;
        for (slot, output) in self.outputs.iter_mut().enumerate() {
            let Some(output) = output.as_mut() else {
                continue;
            };
            let Some(image) = &output.image else {
                continue;
            };
            let id = id_at(&self.generations, slot);
            for (position, watch) in output.unused.iter_mut().enumerate() {
                let since = match *watch {
                    UnusedWatch::NotRecorded if image.recorded(position) => now,
                    UnusedWatch::Since(since) => since,
                    UnusedWatch::NotRecorded | UnusedWatch::Said => continue,
                };
                *watch = UnusedWatch::Since(since);
                if now.saturating_sub(since) < window {
                    continue;
                }
                let at = t3dd_base::noise::saturated_u32(position);
                self.said
                    .extend(image.unbound_uses(position).map(|rank| Said::Unused {
                        output: id,
                        position: at,
                        rank,
                    }));
                *watch = UnusedWatch::Said;
            }
        }
    }

    /// Gives back the heaps an arena replaced once no output of its device still holds a form,
    /// or a graph not taken yet, bound on an older generation.
    fn give_back_stale_heaps(&mut self) {
        for arena in &mut self.arenas {
            if arena.stale.is_empty() {
                continue;
            }
            let held = self
                .outputs
                .iter()
                .flatten()
                .any(|output| holds_old_heaps(output, arena));
            if held {
                continue;
            }
            if let Some(device) = arena.access.enter() {
                for heap in arena.stale.drain(..) {
                    let _ = device.destroy(DeviceObject::Heap(heap));
                }
            }
        }
    }

    /// Gives back the heaps of each arena no form in place has needed for
    /// `render_graph.memory.release_after_ms`: how many arenas were given back.
    fn release_idle_arenas(&mut self) -> u32 {
        let mut released = 0;
        let now = self.now_ns;
        let after = self.settings.release_after_ns;
        for arena in &mut self.arenas {
            let needed = self.outputs.iter().flatten().any(|output| {
                output.desc.access.group() == arena.group
                    && (output.holds_device_arena() || output.in_passage())
            });
            if needed || arena.heaps.iter().all(Option::is_none) {
                arena.idle_since = None;
                continue;
            }
            let since = *arena.idle_since.get_or_insert(now);
            if now.saturating_sub(since) < after {
                continue;
            }
            arena.replace_heaps([None; CLASSES]);
            arena.idle_since = None;
            released += 1;
        }
        // No output holds them: given back at once.
        self.give_back_stale_heaps();
        released
    }

    /// When the module wants to be served again without a request, on the clock of the engine:
    /// the end of the wait of a capacity too large or of an arena no form needs.
    pub fn next_due(&self) -> Option<u64> {
        let shrink = self
            .outputs
            .iter()
            .flatten()
            .filter_map(|output| output.oversized_since)
            .map(|since| since.saturating_add(self.settings.shrink_after_ns));
        let release = self
            .arenas
            .iter()
            .filter_map(|arena| arena.idle_since)
            .map(|since| since.saturating_add(self.settings.release_after_ns));
        let unused = self
            .outputs
            .iter()
            .flatten()
            .flat_map(|output| output.unused.iter())
            .filter_map(|watch| match watch {
                UnusedWatch::Since(since) => Some(*since),
                UnusedWatch::NotRecorded | UnusedWatch::Said => None,
            })
            .map(|since| since.saturating_add(self.settings.unused_window_ns));
        shrink.chain(release).chain(unused).min()
    }

    /// Switches the optional pass `pass` of `output` on or off, for the images that follow and
    /// for the forms made after: whether its state changed, said at the next point of service,
    /// which it asks.
    ///
    /// # Errors
    ///
    /// `render_graph.unknown_output`; `render_graph.unknown_resource` for a pass the form in
    /// place does not hold; `render_graph.not_optional`.
    pub(crate) fn switch(
        &mut self,
        id: RenderOutputId,
        pass: NameKey,
        off: bool,
    ) -> Result<bool, RenderGraphError> {
        let output = self.output_mut(id)?;
        let image = output
            .image
            .as_ref()
            .ok_or(RenderGraphError::UnknownResource)?;
        let (position, changed) = image.switch_pass(pass, off)?;
        if off && !output.switched_off.contains(&pass) {
            output.switched_off.push(pass);
        } else if !off {
            output.switched_off.retain(|name| *name != pass);
        }
        if changed {
            self.said.push(Said::Switched {
                output: id,
                position,
                off,
            });
            ask_service(&self.service);
        }
        Ok(changed)
    }

    /// Opens the regions of the upload ring of the images of every device of an output whose
    /// form holds image blocks, for the images to come: a region already open stays, one whose
    /// image has not ended waits (`gpu.md` §3.8: at the point of service only). Each image of
    /// such a form asks the point of service, so that the region it sealed opens again.
    fn open_regions(&self) {
        for output in self.outputs.iter().flatten() {
            let blocks = output
                .image
                .as_ref()
                .is_some_and(|image| image.form().block_bytes() > 0);
            if !blocks {
                continue;
            }
            if let Some(device) = output.desc.access.enter() {
                for region in 0..device.upload_ring().regions() {
                    let _ = device.begin_upload_region(region);
                }
            }
        }
    }

    /// The scope of the arena and the cuts the output at `slot` takes, by the settings and the
    /// table of its device.
    fn resolved(&self, output: &Output) -> (CutsMode, ArenaScope) {
        let policy = self.policy(output.desc.access.group());
        (
            policy.cuts_under(self.settings.cuts),
            policy.arena_under(self.settings.arena),
        )
    }

    /// The words of the shape of `output` for a capacity `capacity`, its cuts and its scope: what
    /// changes a form, and nothing else.
    fn shape_words(
        &self,
        output: &Output,
        capacity: [u32; t3dd_gpu::EXTENT_AXES],
        cuts: CutsMode,
        scope: ArenaScope,
    ) -> [u64; SHAPE_WORDS] {
        let settings = &self.settings;
        [
            output.content,
            crate::output::pack(capacity),
            u64::from(output.desc.images_in_flight),
            u64::from(settings.order == OrderMode::Declared),
            u64::from(settings.alias),
            u64::from(cuts == CutsMode::Coarse),
            u64::from(scope == ArenaScope::Image),
            u64::from(settings.warn_permille),
            u64::from(settings.limit_passes),
            u64::from(settings.limit_resources),
            u64::from(settings.timing),
        ]
    }

    /// The generation of the arena of the device `group`.
    fn generation(&self, group: u32) -> u64 {
        self.arenas
            .iter()
            .find(|arena| arena.group == group)
            .map_or(0, |arena| arena.generation)
    }

    /// Serves the output at `slot`.
    fn serve_output(&mut self, slot: usize, compiler: &GraphCompiler, report: &mut ServeReport) {
        let Some(output) = self.outputs.get(slot).and_then(Option::as_ref) else {
            return;
        };
        let rendered = rendered_extent(output.extent.read(), output.desc.guard_band_permille);
        let wanted = capacity_for(rendered, self.settings.headroom_permille);
        let fitting = output.image.is_some() && fits(rendered, output.capacity);
        // A capacity larger than a new form would take is kept
        // `render_graph.extent.shrink_after_ms` before a smaller form gives the memory back.
        let oversized = fitting && output.capacity != wanted && fits(wanted, output.capacity);
        let now = self.now_ns;
        let since = oversized.then(|| output.oversized_since.unwrap_or(now));
        let shrink =
            since.is_some_and(|since| now.saturating_sub(since) >= self.settings.shrink_after_ns);
        let capacity = if fitting && !shrink {
            output.capacity
        } else {
            wanted
        };
        let (cuts, scope) = self.resolved(output);
        let words = self.shape_words(output, capacity, cuts, scope);
        // An output whose transients are in the arena of its device is bound again when the
        // arena changes; one of its own heaps, or without transients, is not.
        let group = output.desc.access.group();
        let generation = if output.holds_device_arena() || output.image.is_none() {
            self.generation(group)
        } else {
            output.arena_generation
        };
        // Whether a contribution was deposited since the last point of service, taken now.
        let mut deposited = false;
        if let Some(entry) = self.outputs.get_mut(slot).and_then(Option::as_mut) {
            entry.oversized_since = if shrink { None } else { since };
            deposited = core::mem::take(&mut entry.code_deposited);
        }
        let Some(output) = self.outputs.get(slot).and_then(Option::as_ref) else {
            return;
        };
        // What was tried already: nothing to compile; a contribution deposited again with the
        // same declarations as the form in place gives it its code all the same. A deposit again
        // of what was refused is tried again: a refusal may have been passing (the card, the
        // scheduler); its code never goes into the form in place, compiled from other
        // declarations.
        let retried = deposited && output.failed.is_some();
        if output.tried == Some((words, generation)) && !retried {
            if deposited && output.image.is_some() && output.image_content == output.content {
                let id = id_at(&self.generations, slot);
                match self.take_code(slot, compiler) {
                    Ok(taken) => report.codes_taken += u32::from(taken),
                    Err(error) => {
                        report.failed += 1;
                        if let Some(output) = self.outputs.get_mut(slot).and_then(Option::as_mut) {
                            output.refused += 1;
                        }
                        self.said.push(Said::Refused { output: id, error });
                    }
                }
            }
            return;
        }
        if output.sets.is_empty() && output.image.is_none() {
            return;
        }
        let id = id_at(&self.generations, slot);
        let made = self.make(slot, capacity, (cuts, scope), compiler);
        let made_generation = self.generation(group);
        match made {
            Ok(arena_made) => {
                report.compiled += 1;
                if let Some(output) = self.outputs.get_mut(slot).and_then(Option::as_mut) {
                    output.compiled += 1;
                }
                report.arenas += u32::from(arena_made);
                let passes = self
                    .outputs
                    .get(slot)
                    .and_then(Option::as_ref)
                    .and_then(|output| output.image.as_ref())
                    .map_or(0, |image| image.form().passes.len());
                self.said.push(Said::Compiled {
                    output: id,
                    passes: t3dd_base::noise::saturated_u32(passes),
                });
            }
            Err(error) => {
                report.failed += 1;
                if let Some(output) = self.outputs.get_mut(slot).and_then(Option::as_mut) {
                    output.failed = Some(error);
                    output.refused += 1;
                }
                self.said.push(Said::Refused { output: id, error });
            }
        }
        if let Some(output) = self.outputs.get_mut(slot).and_then(Option::as_mut) {
            let generation = if output.holds_device_arena() {
                made_generation
            } else {
                generation
            };
            // The shape key, only when its words changed.
            if output.tried.is_none_or(|(tried, _)| tried != words) {
                output.shape_key = Some(shape_key(&words));
                #[cfg(test)]
                {
                    self.shape_hashes += 1;
                }
            }
            output.tried = Some((words, generation));
        }
    }

    /// Gives the form in place of the output at `slot` the code of the passes of its
    /// contributions, deposited again with the same declarations: a new image of the same form —
    /// its objects, its placement, its bound tables kept, nothing compiled, nothing made — whose
    /// graph its owner takes as any other. Its kept tapes start empty: a tape the old code
    /// recorded is never taken back by the new one; each pass records once.
    ///
    /// `false`, nothing made, when every pass already holds the code deposited.
    ///
    /// # Errors
    ///
    /// What the card or the scheduler refused, by its code: the image in place stays.
    fn take_code(
        &mut self,
        slot: usize,
        compiler: &GraphCompiler,
    ) -> Result<bool, RenderGraphError> {
        let output = self
            .outputs
            .get(slot)
            .and_then(Option::as_ref)
            .ok_or(RenderGraphError::UnknownOutput)?;
        let old = output
            .image
            .as_ref()
            .ok_or(RenderGraphError::UnknownOutput)?;
        let Some(form) = old.form().with_records(&output.sets) else {
            return Ok(false);
        };
        let access = output.desc.access.clone();
        let tapes = t3dd_gpu::ImageTapesSlot::new(&access, form.kept_places()).map_err(refused)?;
        let claims = self
            .arenas
            .iter()
            .find(|arena| arena.group == access.group())
            .map(|arena| Arc::clone(&arena.claims))
            .ok_or(RenderGraphError::UnknownOutput)?;
        let image = self.image_of(
            output,
            FormParts {
                form,
                bound: old.bound().clone(),
                slot: tapes,
                claims,
                neutral: old.neutral(),
                takes_over: old.still_taking_over(),
            },
        );
        let graph = image_graph(compiler, &image, output.hooks.as_ref(), self.module)
            .map_err(|code| RenderGraphError::Refused { code })?;
        let output = self
            .outputs
            .get_mut(slot)
            .and_then(Option::as_mut)
            .ok_or(RenderGraphError::UnknownOutput)?;
        let passes = image.form().passes.len();
        output.image = Some(image);
        output.ready = Some(graph);
        output.skipped_said = 0;
        output.unused = vec![UnusedWatch::NotRecorded; passes];
        Ok(true)
    }

    /// The image of `output` of the form and objects `parts`, with the settings of the module.
    fn image_of(&self, output: &Output, parts: FormParts) -> Arc<OutputImage> {
        OutputImage::new(OutputImageParts {
            form: parts.form,
            bound: parts.bound,
            access: output.desc.access.clone(),
            slot: parts.slot,
            claims: parts.claims,
            extent: output.extent.clone(),
            images_in_flight: output.desc.images_in_flight,
            neutral: parts.neutral,
            switches: self.settings.switches,
            service: Arc::clone(&self.service),
            switched_off: &output.switched_off,
            timing: self.settings.timing,
            timing_images: self.settings.timing_images,
            takes_over: parts.takes_over,
        })
    }

    /// The arena of the device of `access`, made the first time.
    fn arena_of(&mut self, access: &ImageAccess) -> &mut DeviceArena {
        let group = access.group();
        let at = match self.arenas.iter().position(|arena| arena.group == group) {
            Some(at) => at,
            None => {
                self.arenas.push(DeviceArena {
                    group,
                    generation: 0,
                    heaps: [None; CLASSES],
                    claims: Arc::default(),
                    access: access.clone(),
                    idle_since: None,
                    stale: Vec::new(),
                    neutral: None,
                });
                self.arenas.len() - 1
            }
        };
        &mut self.arenas[at]
    }

    /// Compiles, makes, binds the form of the output at `slot` at `capacity`, under its cuts and
    /// the scope of its arena, and makes the graph of its image: whether the arena of its device
    /// was made anew. On any refusal, what this call made is given back and the form in place
    /// stays.
    fn make(
        &mut self,
        slot: usize,
        capacity: [u32; t3dd_gpu::EXTENT_AXES],
        (cuts, scope): (CutsMode, ArenaScope),
        compiler: &GraphCompiler,
    ) -> Result<bool, RenderGraphError> {
        let Some(output) = self.outputs.get(slot).and_then(Option::as_ref) else {
            return Err(RenderGraphError::UnknownOutput);
        };
        let access = output.desc.access.clone();
        let device = access.enter().ok_or(RenderGraphError::DeviceEnded)?;
        let profile = device.capabilities().profile();
        let input = CompileInput {
            api: profile.column,
            order: self.settings.order,
            cuts,
            alias: self.settings.alias,
            arena: scope,
            capacity,
            images_in_flight: output.desc.images_in_flight,
            regions: device.upload_ring().regions(),
            budget_bytes: profile.memory.budget_bytes,
            warn_permille: self.settings.warn_permille,
            limit_passes: self.settings.limit_passes,
            limit_resources: self.settings.limit_resources,
            max_units: self.max_units,
            block_align: u64::from(profile.limits.upload_align_bytes),
        };
        let footprints: &dyn FootprintSource = match &self.footprints {
            Some(source) => source.as_ref(),
            None => &NoFootprints,
        };
        let form = compile(&output.sets, &input, footprints)?;
        let own = output.heaps.clone();
        let cases = usize::try_from(form.arena_cases).unwrap_or(1);
        let account = self.account;
        let neutral_buffer_bytes = self.settings.neutral_buffer_bytes;
        // The heaps the form is placed in: the arena of the device, or one arena per region of the
        // upload ring for the output, each grown only when the form needs more than it holds.
        let arena = self.arena_of(&access);
        let neutral = arena.neutral(&device, account, neutral_buffer_bytes)?;
        let (heaps, fresh_own, arena_made) = match scope {
            ArenaScope::Device => {
                let made = match grown(&device, &arena.heaps, &form, true, account)? {
                    Some(heaps) => {
                        arena.replace_heaps(heaps);
                        true
                    }
                    None => false,
                };
                (vec![arena.heaps], false, made)
            }
            ArenaScope::Image => match grown_cases(&device, &own, cases, &form, account)? {
                Some(heaps) => (heaps, true, false),
                None => (own, false, false),
            },
        };
        let (claims, generation) = (Arc::clone(&arena.claims), arena.generation);
        let mut made = Made::default();
        let built = self
            .build(&device, &form, &heaps, &mut made)
            .and_then(|bound| {
                t3dd_gpu::ImageTapesSlot::new(&access, form.kept_places())
                    .map(|tapes| (bound, tapes))
                    .map_err(refused)
            });
        let (bound, tapes) = match built {
            Ok(built) => built,
            Err(error) => {
                undo(&device, made, fresh_own.then_some(&heaps));
                return Err(error);
            }
        };
        drop(device);
        let Some(output) = self.outputs.get(slot).and_then(Option::as_ref) else {
            return Err(RenderGraphError::UnknownOutput);
        };
        let image = self.image_of(
            output,
            FormParts {
                form,
                bound,
                slot: tapes,
                claims,
                neutral,
                // Its own heaps kept from the form before: each transient takes their bytes over.
                takes_over: scope == ArenaScope::Image && !fresh_own && !heaps.is_empty(),
            },
        );
        let graph = match image_graph(compiler, &image, output.hooks.as_ref(), self.module) {
            Ok(graph) => graph,
            Err(code) => {
                if let Some(device) = access.enter().as_deref() {
                    undo(device, made, fresh_own.then_some(&heaps));
                }
                return Err(RenderGraphError::Refused { code });
            }
        };
        let passes = image.form().passes.len();
        let Some(output) = self.outputs.get_mut(slot).and_then(Option::as_mut) else {
            return Err(RenderGraphError::UnknownOutput);
        };
        // A graph made before and never taken never ran: its objects go back at once. Those of
        // the form in place wait for the owner to take the new one.
        let replaced = core::mem::replace(&mut output.made, made);
        if output.ready.is_some() {
            give_back(&output.desc, replaced);
        } else {
            output.retiring.objects.extend(replaced.objects);
        }
        // Its own heaps replaced, or none kept once its transients are in the arena of the device.
        if fresh_own {
            retire_heaps(output, heaps);
        } else if scope == ArenaScope::Device {
            retire_heaps(output, Vec::new());
        }
        output.image = Some(image);
        output.ready = Some(graph);
        output.image_content = output.content;
        output.skipped_said = 0;
        output.failed = None;
        output.capacity = capacity;
        output.scope = scope;
        output.arena_generation = generation;
        output.unused = vec![UnusedWatch::NotRecorded; passes];
        Ok(arena_made)
    }

    /// The objects of `form` made on `device` in `heaps`, noted in `made`, then the form bound to
    /// them, and the layers of its histories laid out once, off the image.
    fn build(
        &self,
        device: &GpuDevice,
        form: &CompiledRenderGraph,
        heaps: &[Heaps],
        made: &mut Made,
    ) -> Result<crate::bind::BoundForm, RenderGraphError> {
        let objects = self.objects(device, form, heaps, made)?;
        let bound = bind(form, &objects)?;
        let (cuts, accesses) = first_layouts(form, &objects);
        if !cuts.is_empty() {
            let header = PassHeader {
                pass: u32::MAX,
                queue: QueueRole::Main,
                region: PassRegion::without(),
                accesses: &accesses,
            };
            let mut recorder = device.begin_copy(&header).map_err(refused)?;
            recorder.cuts(&cuts);
            let tape = recorder.finish().map_err(refused)?;
            device
                .submit_background(QueueRole::Main, &[&tape], &[], None)
                .map_err(refused)?;
        }
        Ok(bound)
    }

    /// The objects of the card of every resource of `form`, by rank, each noted in `made`; a
    /// transient once per set of `heaps` (one per region of the upload ring for an arena per
    /// image, one for the arena of the device), at its offset in each.
    fn objects(
        &self,
        device: &GpuDevice,
        form: &CompiledRenderGraph,
        heaps: &[Heaps],
        made: &mut Made,
    ) -> Result<Vec<Vec<CardObject>>, RenderGraphError> {
        let mut objects: Vec<Vec<CardObject>> = Vec::with_capacity(form.resources.len());
        let name = t3dd_collections::intern("render_graph.resource").map_err(refused)?;
        // The layers of a history, made with its layer before, given to its layer now.
        let mut history: Option<Vec<CardObject>> = None;
        for (rank, resource) in form.resources.iter().enumerate() {
            let shape = form.shape(rank);
            let at = |heaps: &Heaps| {
                resource.placed.and_then(|placed| {
                    heaps
                        .get(usize::from(placed.class))
                        .copied()
                        .flatten()
                        .map(|(heap, _)| Placement {
                            heap,
                            offset: placed.offset,
                        })
                })
            };
            let list = match (&resource.origin, resource.role) {
                (ResourceOrigin::ImportedTexture(ImportedTexture::Fixed { texture, .. }), _) => {
                    vec![view_texture(device, *texture, made)?]
                }
                (ResourceOrigin::ImportedTexture(ImportedTexture::Varying(textures)), _) => {
                    textures
                        .iter()
                        .map(|texture| view_texture(device, *texture, made))
                        .collect::<Result<_, _>>()?
                }
                (ResourceOrigin::ImportedBuffer(ImportedBuffer::Fixed { buffer, .. }), _) => {
                    vec![view_buffer(device, *buffer, made)?]
                }
                (ResourceOrigin::ImportedBuffer(ImportedBuffer::Varying(buffers)), _) => buffers
                    .iter()
                    .map(|buffer| view_buffer(device, *buffer, made))
                    .collect::<Result<_, _>>()?,
                (ResourceOrigin::HistoryPrevious(_, layers), _) => {
                    // Shaped as the layer of this image, declared right after it.
                    let shape = form.shape(rank + 1);
                    let list = (0..*layers)
                        .map(|_| make_one(device, shape, None, self.account, name, made))
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(refused)?;
                    history = Some(list.clone());
                    list
                }
                (ResourceOrigin::HistoryCurrent(..), _) => history.take().unwrap_or_default(),
                (
                    ResourceOrigin::Texture(_) | ResourceOrigin::Buffer(_),
                    ResourceRole::Transient,
                ) => heaps
                    .iter()
                    .filter_map(at)
                    .map(|place| make_one(device, shape, Some(place), self.account, name, made))
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(refused)?,
                (ResourceOrigin::Texture(_) | ResourceOrigin::Buffer(_), _) => {
                    vec![make_one(device, shape, None, self.account, name, made).map_err(refused)?]
                }
            };
            objects.push(list);
        }
        Ok(objects)
    }
}

impl Drop for RenderGraphs {
    /// The end of the module: every output closed, every object and every heap given back.
    fn drop(&mut self) {
        for output in self.outputs.iter_mut().filter_map(Option::take) {
            release_output(output);
        }
        for arena in &mut self.arenas {
            arena.release();
        }
    }
}

/// A line of the table of policy forced by `render_graph.policy.set`: its value, or `None` to
/// give it back to the measure.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PolicyLine {
    /// The cuts.
    Cuts(Option<CutsMode>),
    /// The scope of the arena.
    Arena(Option<ArenaScope>),
}

/// Fixed (format): the value of the neutral texture, every channel zero: what a token refused
/// or an import lost reads.
const NEUTRAL_TEXEL: [u8; 4] = [0; 4];
/// Fixed (format): the value of every word of the neutral buffer: what a lost import of a buffer
/// reads.
const NEUTRAL_WORD: u32 = 0;
/// The neutral texture and buffer of a device and their views, each noted in `made`: their
/// content undefined until `neutral_tape` fills them.
///
/// The buffer is `buffer_bytes` long (`render_graph.neutral.buffer_bytes`), rounded up to a
/// multiple of the word of its fill: the bytes its view binds and the range `range` gives.
pub(crate) fn neutral_objects(
    device: &GpuDevice,
    account: MemoryAccount,
    name: t3dd_collections::NameId,
    buffer_bytes: u64,
    made: &mut Made,
) -> Result<NeutralObjects, t3dd_gpu::GpuError> {
    let word = u64::try_from(core::mem::size_of_val(&NEUTRAL_WORD)).unwrap_or(1);
    let buffer_bytes = buffer_bytes.max(word).next_multiple_of(word);
    let texture = device.create_texture(
        &TextureDesc::one_level(
            [NEUTRAL_SIDE, NEUTRAL_SIDE],
            TextureFormat::Rgba8Unorm,
            TextureUsage::SHADER_READ.with(TextureUsage::COPY_DESTINATION),
            account,
            name,
        ),
        None,
    )?;
    made.objects.push(DeviceObject::Texture(texture));
    let texture_index = noted_view(device, ViewResource::Texture(texture), false, made)?;
    let buffer = device.create_buffer(
        &BufferDesc {
            bytes: buffer_bytes,
            kind: MemoryKind::Device,
            usage: BufferUsage::SHADER_READ.with(BufferUsage::COPY_DESTINATION),
            account,
            name,
        },
        None,
    )?;
    made.objects.push(DeviceObject::Buffer(buffer));
    let buffer_index = noted_view(device, ViewResource::Buffer(buffer), false, made)?;
    Ok(NeutralObjects {
        texture,
        texture_index,
        buffer,
        buffer_index,
        buffer_bytes,
    })
}

/// The tape that gives the neutral objects `objects` their value, on the region `region` of the
/// upload ring, under the API `api`: the texture from a content undefined to the destination of a
/// copy, the copy, then the layout of a read the shaders wait for; the buffer filled with zeros,
/// the same wait.
pub(crate) fn neutral_tape(
    device: &GpuDevice,
    objects: &NeutralObjects,
    region: PassRegion,
    api: t3dd_gpu::ApiFamily,
) -> Result<t3dd_gpu::CommandTape, t3dd_gpu::GpuError> {
    let texture = objects.texture;
    let written = |resource| t3dd_gpu::DeclaredAccess {
        resource,
        stages: StageMask::COPY,
        accesses: AccessMask::COPY_WRITE,
        writes: true,
    };
    let accesses = [
        written(DeviceObject::Texture(texture)),
        written(DeviceObject::Buffer(objects.buffer)),
    ];
    let header = PassHeader {
        pass: u32::MAX,
        queue: QueueRole::Main,
        region,
        accesses: &accesses,
    };
    let layout = |from, to| SyncCut::Layout {
        texture,
        range: t3dd_gpu::SubresourceRange::FIRST_LEVEL,
        from,
        to,
    };
    let layouts = crate::compile::cuts::has_layouts(api);
    let mut recorder = device.begin_copy(&header)?;
    if layouts {
        recorder.cuts(&[layout(Layout::Undefined, Layout::CopyDestination)]);
    }
    recorder.upload_texels(
        &NEUTRAL_TEXEL,
        texture,
        [NEUTRAL_SIDE, NEUTRAL_SIDE],
        TextureFormat::Rgba8Unorm,
    )?;
    recorder.fill_buffer(
        t3dd_gpu::BufferRange {
            buffer: t3dd_gpu::BufferRef::Buffer(objects.buffer),
            offset: 0,
            bytes: objects.buffer_bytes,
        },
        NEUTRAL_WORD,
    );
    let read = SyncCut::Stages {
        before: StageMask::COPY,
        after: StageMask::VERTEX
            .with(StageMask::FRAGMENT)
            .with(StageMask::COMPUTE),
        before_access: AccessMask::COPY_WRITE,
        after_access: AccessMask::SHADER_READ,
    };
    if layouts {
        recorder.cuts(&[read, layout(Layout::CopyDestination, Layout::ShaderRead)]);
    } else {
        recorder.cuts(&[read]);
    }
    recorder.finish()
}

/// The heaps a form needs past `held`, made anew, or `None` when `held` holds it. A `shared`
/// arena keeps the larger of what it holds and what the form asks, class by class. Each heap
/// made before a refusal is given back.
fn grown(
    device: &GpuDevice,
    held: &Heaps,
    form: &CompiledRenderGraph,
    shared: bool,
    account: MemoryAccount,
) -> Result<Option<Heaps>, RenderGraphError> {
    if !needs_more(held, form) {
        return Ok(None);
    }
    let name = t3dd_collections::intern("render_graph.arena").map_err(refused)?;
    let mut heaps: Heaps = [None; CLASSES];
    for (class, &bytes) in form.arena.iter().enumerate() {
        let held = held
            .get(class)
            .copied()
            .flatten()
            .map_or(0, |(_, held)| held);
        let size = if shared { bytes.max(held) } else { bytes };
        if size == 0 {
            continue;
        }
        let heap = device.create_heap(&HeapDesc {
            bytes: size,
            kind: MemoryKind::Device,
            account,
            name,
        });
        match heap {
            Ok(heap) => {
                if let Some(place) = heaps.get_mut(class) {
                    *place = Some((heap, size));
                }
            }
            Err(error) => {
                give_back_heaps(device, &heaps);
                return Err(refused(error));
            }
        }
    }
    Ok(Some(heaps))
}

/// Whether `form` needs more than the heaps `held` hold, in a class.
fn needs_more(held: &Heaps, form: &CompiledRenderGraph) -> bool {
    form.arena
        .iter()
        .zip(held.iter())
        .any(|(&bytes, heap)| bytes > 0 && heap.is_none_or(|(_, held)| held < bytes))
}

/// The arenas of a form per image in flight: `cases` sets of heaps, each the size the form asks,
/// made anew when `held` has not as many or one of them is too small; `None` when `held` holds
/// it. Each heap made before a refusal is given back.
fn grown_cases(
    device: &GpuDevice,
    held: &[Heaps],
    cases: usize,
    form: &CompiledRenderGraph,
    account: MemoryAccount,
) -> Result<Option<Vec<Heaps>>, RenderGraphError> {
    let none: Heaps = [None; CLASSES];
    let fits = held.len() == cases && !held.iter().any(|heaps| needs_more(heaps, form));
    let nothing = form.arena.iter().all(|&bytes| bytes == 0) && held.is_empty();
    if fits || nothing {
        return Ok(None);
    }
    let mut made: Vec<Heaps> = Vec::with_capacity(cases);
    for _ in 0..cases {
        match grown(device, &none, form, false, account) {
            Ok(heaps) => made.push(heaps.unwrap_or(none)),
            Err(error) => {
                for heaps in &made {
                    give_back_heaps(device, heaps);
                }
                return Err(error);
            }
        }
    }
    Ok(Some(made))
}

/// The shape key of the words `words` (§3.7): the content hash of the foundation, over the words
/// laid out once on the stack, one call of the hash.
fn shape_key(words: &[u64; SHAPE_WORDS]) -> u64 {
    let mut bytes = [0_u8; SHAPE_WORDS * WORD_BYTES];
    for (chunk, word) in bytes.as_chunks_mut::<WORD_BYTES>().0.iter_mut().zip(words) {
        *chunk = word.to_le_bytes();
    }
    t3dd_collections::ContentHash::of(&bytes).head_word()
}

/// Gives back the heaps `heaps` on `device`.
fn give_back_heaps(device: &GpuDevice, heaps: &Heaps) {
    for (heap, _) in heaps.iter().flatten() {
        let _ = device.destroy(DeviceObject::Heap(*heap));
    }
}

/// Gives back what a refused `make` made on `device`: its objects `made`, and its own heaps
/// `fresh_own` when it made them.
fn undo(device: &GpuDevice, made: Made, fresh_own: Option<&Vec<Heaps>>) {
    give_back_objects(device, made);
    for heaps in fresh_own.into_iter().flatten() {
        give_back_heaps(device, heaps);
    }
}

/// Puts `heaps` in place of the own heaps of `output`, those before given back with the objects
/// of the forms it replaced.
fn retire_heaps(output: &mut Output, heaps: Vec<Heaps>) {
    let old = core::mem::replace(&mut output.heaps, heaps);
    output.retiring.objects.extend(
        old.iter()
            .flatten()
            .flatten()
            .map(|(heap, _)| DeviceObject::Heap(*heap)),
    );
}

/// Gives back the objects `made` on `device`, the last made first.
fn give_back_objects(device: &GpuDevice, made: Made) {
    for object in made.objects.into_iter().rev() {
        let _ = device.destroy(object);
    }
}

/// Gives back everything the output `output` holds: its objects, those of the forms it replaced,
/// its own heaps.
fn release_output(mut output: Output) {
    retire_heaps(&mut output, Vec::new());
    give_back(&output.desc, core::mem::take(&mut output.retiring));
    give_back(&output.desc, core::mem::take(&mut output.made));
}

/// A source of footprints that has none: the device does not give them yet (`gpu.md` demand
/// G6), and a form that holds a resource of its own is refused by its budget.
struct NoFootprints;

impl FootprintSource for NoFootprints {
    fn footprint(&self, _shape: &ResourceShape) -> crate::compile::Footprint {
        crate::compile::Footprint {
            bytes: u64::MAX,
            align: 1,
        }
    }
}

/// Gives back the objects `made` of a form of the output of `desc`: retired by the card once the
/// images that use them ended.
fn give_back(desc: &OutputDesc, made: Made) {
    if let Some(device) = desc.access.enter() {
        give_back_objects(&device, made);
    }
}

/// The view of `resource`, writable or not, made and noted in `made`: its index.
fn noted_view(
    device: &GpuDevice,
    resource: ViewResource,
    writable: bool,
    made: &mut Made,
) -> Result<BindIndex, t3dd_gpu::GpuError> {
    let view = device.create_view(&ViewDesc { resource, writable })?;
    made.objects.push(DeviceObject::View(view));
    Ok(view.index())
}

/// The view of the texture `texture`, made and noted.
fn view_texture(
    device: &GpuDevice,
    texture: t3dd_gpu::TextureId,
    made: &mut Made,
) -> Result<CardObject, RenderGraphError> {
    let index = noted_view(device, ViewResource::Texture(texture), false, made).map_err(refused)?;
    Ok(CardObject::Texture { texture, index })
}

/// The view of the buffer `buffer`, made and noted; its bytes unknown to the graph, its range
/// the whole buffer as the card reads it.
fn view_buffer(
    device: &GpuDevice,
    buffer: t3dd_gpu::BufferId,
    made: &mut Made,
) -> Result<CardObject, RenderGraphError> {
    let index = noted_view(device, ViewResource::Buffer(buffer), false, made).map_err(refused)?;
    Ok(CardObject::Buffer {
        buffer,
        index,
        bytes: u64::MAX,
    })
}

/// Makes the resource of `shape`, at `at` in the arena or apart, and its view.
fn make_one(
    device: &GpuDevice,
    shape: Option<ResourceShape>,
    at: Option<Placement>,
    account: MemoryAccount,
    name: t3dd_collections::NameId,
    made: &mut Made,
) -> Result<CardObject, t3dd_gpu::GpuError> {
    match shape {
        Some(ResourceShape::Texture {
            extent,
            mips,
            layers,
            samples,
            format,
            usage,
        }) => {
            let texture = device.create_texture(
                &TextureDesc {
                    width: extent[0],
                    height: extent[1],
                    mips,
                    layers,
                    samples,
                    format,
                    usage,
                    kind: MemoryKind::Device,
                    account,
                    name,
                },
                at,
            )?;
            made.objects.push(DeviceObject::Texture(texture));
            let writable = usage.contains(TextureUsage::SHADER_WRITE);
            let index = noted_view(device, ViewResource::Texture(texture), writable, made)?;
            Ok(CardObject::Texture { texture, index })
        }
        Some(ResourceShape::Buffer { .. }) | None => {
            let bytes = match shape {
                Some(ResourceShape::Buffer { bytes }) => bytes,
                _ => 0,
            };
            let buffer = device.create_buffer(
                &BufferDesc {
                    bytes,
                    kind: MemoryKind::Device,
                    usage: BufferUsage::SHADER_READ
                        .with(BufferUsage::SHADER_WRITE)
                        .with(BufferUsage::COPY_SOURCE)
                        .with(BufferUsage::COPY_DESTINATION)
                        .with(BufferUsage::INDIRECT),
                    account,
                    name,
                },
                at,
            )?;
            made.objects.push(DeviceObject::Buffer(buffer));
            let index = noted_view(device, ViewResource::Buffer(buffer), true, made)?;
            Ok(CardObject::Buffer {
                buffer,
                index,
                bytes,
            })
        }
    }
}
