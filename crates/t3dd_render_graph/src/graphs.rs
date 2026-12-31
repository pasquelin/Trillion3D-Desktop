//! The outputs of the graph and their point of service (§3.3, §3.7, §3.9, §3.10, §4).
//!
//! - **Contributions** come through a bounded queue without a lock (`ContributionSink`): a full
//!   queue gives the contribution back, never a wait. A withdrawal is the deposit of an empty
//!   contribution.
//! - **The point of service** (`RenderGraphs::serve`), off the image: it applies the
//!   contributions; for each output whose shape key changed (a contribution, a setting of shape,
//!   the table of its device, an extent past the capacity of its form), it posts the compilation
//!   of a form in a work of the background (`compile_work.rs`): at most one in flight
//!   per output, the last demand kept, an idle one cancelled by its ticket. At its end
//!   (`RenderGraphs::compile_ended`, at node S3), the module makes the objects of the card the
//!   form asks, binds it, and makes the graph of its image, which the owner of the output takes
//!   (`take_ready_graph`) to deposit or replace it in its stage; the images go on with the form in
//!   place meanwhile. A compilation that fails or is interrupted leaves the form in place and is
//!   not tried again until something changes (D16).
//! - **The forms held** (R5.6): an exchange waits for the image out, so the old graph still draws
//!   after its owner took the new one. The owner says what became of the graph it deposited
//!   (`graph_in_force`, `graph_refused`), then that an image of it left (`form_proved`): the form
//!   before is let go only then. A new form that loses its images gives way to the one proved
//!   before it (`graph_before`), and is not tried again of itself.
//! - **The arena of the transients** is one per device (`render_graph.arena.scope = device`),
//!   sized at the largest form in place on it; one that must grow is made anew, its generation
//!   raised, and every output of the device is bound again: their kept tapes do not survive it.
//!   The heaps replaced are given back once no form held is bound on them. An arena belongs to the
//!   gate of its device, never to its number: a device opened again finds a new one (R5.9). With
//!   `render_graph.arena.scope = image`, each output has a set of heaps per region of the upload
//!   ring of its device, and each transient an object in each: an image takes the one of the
//!   region the device gave it, which no image before on it still uses, so that no image waits
//!   at its entry for another.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use t3dd_alloc::MemoryAccount;
use t3dd_base::{ErrorCode, ModuleName, MonotonicClock, NameKey, NanoDuration};
use t3dd_collections::{BoundedQueue, NameId};
use t3dd_gpu::{
    AccessMask, BindIndex, BufferDesc, BufferUsage, DeviceObject, GpuDevice, HeapDesc, HeapId,
    ImageAccess, Layout, MemoryKind, Placement, ResourceDesc, StageMask, SyncCut, TextureDesc,
    TextureFormat, TextureUsage, ViewDesc, ViewResource,
};
use t3dd_module::{BackgroundTicket, JobPriority, ServiceRequester};
use t3dd_tasks::{BoundGraph, GraphCompiler};

use crate::bind::{CardObject, bind};
use crate::compile::graph::ResourceRole;
use crate::compile::memory::CLASSES;
use crate::compile::{
    CompileInput, CompiledRenderGraph, CutsMode, Footprint, FootprintSource, OrderMode,
    ResourceShape,
};
use crate::compile_work::{CompileEnd, CompileOrder, CompilePoster, CompileWork};
use crate::declare::{ContributionId, ImportedBuffer, ImportedTexture, PassSet, ResourceOrigin};
use crate::error::{RenderGraphError, refused};
use crate::image::PlanSwitches;
use crate::loading::ShapeLedger;
use crate::nodes::{ImageNotes, OutputImage, OutputImageParts, PassFault, image_graph};
use crate::output::{
    ImageLoss, OutputDesc, OutputExtent, OutputHooks, OutputOutcome, capacity_for, fits,
    rendered_extent,
};
use crate::policy::{ArenaScope, MeasuredPolicy};
use crate::record::NeutralObjects;

/// Fixed (structure): how many times the wait of a form given up for want of room doubles at most: some
/// ten seconds with the least wait of a project that sets nothing (`render_graph.compile.retry_after_ms`).
const MOST_DOUBLINGS: u32 = 9;

/// Fixed (format): the capacity of a form no resource of which follows the extent of its output:
/// every extent fits it, and none compiles it again (R5.7).
const UNBOUNDED: [u32; t3dd_gpu::EXTENT_AXES] = [u32::MAX; t3dd_gpu::EXTENT_AXES];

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
    /// The first output of the place `slot`, that no graph opened, for the tests.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub(crate) const fn unopened(slot: u32) -> Self {
        Self {
            slot,
            generation: 1,
        }
    }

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
    /// `render_graph.stats.history_images`: the fewest images whose times each form keeps.
    pub timing_images: u32,
    /// `render_graph.stats.history_ms`, in nanoseconds: how long the times each form keeps
    /// cover at the period of the fastest output (R5.8).
    pub history_ns: u64,
    /// `render_graph.trial.lost_images`: the images a form loses in a row before it is given up.
    pub trial_lost_images: u32,
    /// `render_graph.compile.retry_after_ms`, in nanoseconds: how long a compilation the reserve
    /// of the jobs refused, or the cases of a life that ended held, waits before it is posted
    /// again.
    pub retry_after_ns: u64,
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
    /// The compilations posted in the background since it opened.
    pub compilations_posted: u64,
    /// The compilations cancelled since it opened, by the module or by the command.
    pub compilations_cancelled: u64,
    /// The compilations interrupted since it opened.
    pub compilations_interrupted: u64,
    /// The demands of a compilation whose post was refused since it opened, once each.
    pub compilations_refused_to_post: u64,
    /// The compilations finished since it opened whose form was let go, stale: the shape had gone
    /// back to the form in place during their flight.
    pub compilations_stale: u64,
    /// The compilations finished since it opened whose form or refusal was let go, no board of
    /// the outputs at their end to make it with: their demand is posted again.
    pub compilations_let_go: u64,
    /// How long its last compilation took, in nanoseconds; 0 before one.
    pub last_compile_ns: u64,
    /// The last pass at fault noted at a point of service since it opened, and why.
    pub last_fault: Option<PassFault>,
    /// Where its forms stand.
    pub trial: TrialState,
    /// The images its form in force lost in a row, for a cause that counts against it.
    pub lost_images: u32,
    /// The images it lost in a row because the upload ring, which can grow no more, had no room for one
    /// of their passes, at fault for nothing.
    pub images_without_room: u32,
    /// The first of those passes noted at a point of service of that row; `None` without one.
    pub pass_without_room: Option<NameKey>,
    /// The forms it holds.
    pub forms_held: u32,
    /// The forms rejected since it opened.
    pub forms_rejected: u64,
}

/// An output that shows its last image still, the upload ring having no room for the next ones.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OutputWithoutRoom {
    /// The name of the output.
    pub output: NameKey,
    /// The first pass without room.
    pub pass: NameKey,
    /// The images lost in a row.
    pub images: u32,
}

/// What `RenderGraphs::graph_before` answers.
pub enum GraphBefore {
    /// The form is rejected; a new graph of the one proved before it, to deposit in its place.
    Graph(BoundGraph),
    /// The form is rejected, and none was proved before it, or the memory took it back
    /// (`RenderGraphs::trim`): the output fails, for its owner to open again.
    NoFormBefore,
    /// The form was rejected by a call before this one, which answered already: nothing is
    /// rejected twice.
    AlreadyRejected,
    /// The form is not the one on trial: proved, let go or never in force. Nothing is rejected.
    NotOnTrial,
}

/// Where the forms of an output stand (R5.6), as `render_graph.status` says it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TrialState {
    /// No form made.
    None,
    /// A graph made waits: for its owner to take it, or, deposited, for its exchange. Said only
    /// while no form is in force, or once one is deposited: a graph made behind a form in force
    /// changes nothing said.
    Waiting,
    /// The form in force has not drawn an image that left yet.
    OnTrial,
    /// The form in force drew an image that left.
    Proved,
}

impl TrialState {
    /// Its name, for the commands.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Waiting => "waiting",
            Self::OnTrial => "on_trial",
            Self::Proved => "proved",
        }
    }
}

/// Where the compilation of an output stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CompilationState {
    /// Nothing asked: the form in place is the one its shape asks.
    Idle,
    /// A compilation runs or waits in the background.
    InFlight,
    /// A demand without a work in flight: refused, or waiting for its retry.
    Waiting,
}

/// What `render_graph.status` reads of the compilation of one output.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct CompilationFacts {
    /// Where it stands.
    pub(crate) state: CompilationState,
    /// The priority of the work in flight, or of the demand waiting; `None` at rest.
    pub(crate) priority: Option<JobPriority>,
    /// Since its post, or since its demand began to wait, in nanoseconds; 0 at rest.
    pub(crate) age_ns: u64,
    /// The ticket of the work in flight.
    pub(crate) ticket: Option<BackgroundTicket>,
    /// Whether the module asked the work in flight to be cancelled at rest.
    pub(crate) cancel_asked: bool,
    /// The priority of a newer demand waiting for the end of the work in flight.
    pub(crate) waiting: Option<JobPriority>,
    /// When a post refused for the reserve is tried again, in nanoseconds from now; 0 otherwise.
    pub(crate) retry_in_ns: u64,
    /// The code of the last refusal of a post, while it stands.
    pub(crate) refused: Option<ErrorCode>,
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

/// What a point of service, or the end of a compilation, did.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ServeReport {
    /// Contributions applied.
    pub applied: u32,
    /// Compilations posted in the background.
    pub posted: u32,
    /// Forms made and bound.
    pub compiled: u32,
    /// Forms in place bound again on an arena made anew, nothing compiled.
    pub rebound: u32,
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
    /// Passes skipped, or at fault, since the last point of service
    /// (`render_graph.pass_skipped`): one event that counts, never one per image.
    Skipped {
        /// The output.
        output: RenderOutputId,
        /// The passes skipped by the plan.
        passes: u64,
        /// The passes at fault.
        faults: u64,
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
    /// A new form given up after the images it lost (`render_graph.form_rejected`).
    Rejected {
        /// The output.
        output: RenderOutputId,
        /// The images it lost in a row.
        lost: u32,
        /// Whether a form proved before it draws again.
        form_before: bool,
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
    number: u64,
    form: CompiledRenderGraph,
    bound: crate::bind::BoundForm,
    slot: t3dd_gpu::ImageTapesSlot,
    claims: Arc<core::sync::atomic::AtomicU64>,
    neutral: NeutralObjects,
    neutral_filled: Arc<AtomicBool>,
    /// Whether a case still takes the heaps of the form before over.
    takes_over: bool,
}

/// The heaps of an arena, one per class of heap: each its heap and its bytes.
type Heaps = [Option<(HeapId, u64)>; CLASSES];

/// Fixed (structure): the words of a shape key: the content of the sets, the capacity, the images
/// in flight, the order, the alias, the cuts, the scope, the warning, the two limits, the timing.
pub(crate) const SHAPE_WORDS: usize = 11;
/// Fixed (structure): the word of the content of the sets in the words of a shape.
const CONTENT_WORD: usize = 0;
/// Fixed (structure): the word of the capacity in the words of a shape.
const CAPACITY_WORD: usize = 1;
/// Fixed (structure): the bytes of one word of a shape key.
const WORD_BYTES: usize = core::mem::size_of::<u64>();

/// The neutral objects of a device: what a token refused or an import lost reads, never an
/// object of a form.
#[derive(Debug)]
struct Neutral {
    objects_read: NeutralObjects,
    /// The texture, the buffer and their views, as made.
    made: Made,
    /// Whether an image that ran gave them their value (R1.30), shared with every image of the
    /// device: the point of service, on a thread of the image, is refused a submission of its own.
    filled: Arc<AtomicBool>,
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
    /// Whether it is the arena of the device of the output of `desc`: the one of its gate.
    fn serves(&self, desc: &OutputDesc) -> bool {
        self.access.same_gate(&desc.access)
    }

    /// Puts `heaps` in place of its heaps, kept until the outputs of the device leave them:
    /// they bind again at their next service.
    fn replace_heaps(&mut self, heaps: Heaps) {
        self.stale
            .extend(self.heaps.iter().flatten().map(|(heap, _)| *heap));
        self.heaps = heaps;
        self.generation += 1;
    }

    /// The neutral objects of the device, made the first time they are asked, and whether an image
    /// filled them; what was made is given back on a refusal.
    fn neutral(
        &mut self,
        device: &GpuDevice,
        account: MemoryAccount,
        buffer_bytes: u64,
    ) -> Result<(NeutralObjects, Arc<AtomicBool>), RenderGraphError> {
        if let Some(neutral) = &self.neutral {
            return Ok((neutral.objects_read, Arc::clone(&neutral.filled)));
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
        let filled = Arc::new(AtomicBool::new(false));
        self.neutral = Some(Neutral {
            objects_read,
            made,
            filled: Arc::clone(&filled),
        });
        Ok((objects_read, filled))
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

/// The objects of the card a form made, given back once no form held names them.
#[derive(Debug, Default)]
pub(crate) struct Made {
    objects: Vec<DeviceObject>,
}

/// A form an output holds: its image, its objects, and the heaps they are placed in. An image
/// made again of the same form — its code taken, its ring resized, the form drawn again after a
/// rejection — shares the objects and the heaps of the one before: they go with the last of them.
struct HeldForm {
    /// Its image, which has its number (`ImageEnd::form`).
    image: Arc<OutputImage>,
    made: Arc<Made>,
    /// Its own heaps, one set per region of the upload ring, when its arena is one per image in
    /// flight (`render_graph.arena.scope = image`); none otherwise.
    heaps: Arc<Vec<Heaps>>,
    /// The words of the shape it was compiled for.
    words: [u64; SHAPE_WORDS],
    capacity: [u32; t3dd_gpu::EXTENT_AXES],
    /// The scope of the arena of its transients.
    scope: ArenaScope,
    /// The generation of the arena of its device it was bound on.
    generation: u64,
    /// Whether it is the form proved, drawn again after the rejection of another.
    restored: bool,
    /// Whether it was rejected (`graph_before`): it draws until the exchange, and is never
    /// rejected twice.
    rejected: bool,
    /// What was said of its images.
    watched: Watched,
    /// The watch of the uses never bound of each of its passes, by position.
    unused: Vec<UnusedWatch>,
}

impl HeldForm {
    /// The last of its passes at fault, those noted since the last point of service read now: kept, and
    /// noted in `last` for the commands.
    fn last_fault(&mut self, last: &mut Option<PassFault>) -> Option<PassFault> {
        if let Some(fault) = self.image.notes().take_fault() {
            self.watched.fault = Some(fault);
            *last = Some(fault);
        }
        self.watched.fault
    }

    /// Whether it has transients placed in the arena of its device.
    fn on_device_arena(&self) -> bool {
        self.scope == ArenaScope::Device && self.image.form().arena_bytes() > 0
    }
}

/// When a form given up for want of room in the upload ring alone is compiled again: a wait after each
/// such loss, twice as long each time, then a last image that found room.
#[derive(Clone, Copy, Default, Debug)]
struct RoomRetry {
    /// The waits begun since a form was proved.
    waits: u32,
    /// The end of the last one; `None` when no form waits so.
    at_ns: Option<u64>,
}

impl RoomRetry {
    /// Begins a wait at `now`, the first one of `after` nanoseconds.
    fn wait(&mut self, now: u64, after: u64) {
        let apart = after.saturating_mul(1 << self.waits.min(MOST_DOUBLINGS));
        self.waits = self.waits.saturating_add(1);
        self.at_ns = Some(now.saturating_add(apart));
    }
}

/// The forms an output holds (R5.6), four at most: at rest, the one proved alone.
#[derive(Default)]
struct Forms {
    /// The last form that drew an image that left; in force unless another is tried.
    proved: Option<HeldForm>,
    /// The form in force that has not proved itself.
    trial: Option<HeldForm>,
    /// The form whose graph the owner took, its exchange not said yet.
    deposited: Option<HeldForm>,
    /// The newest form, whose graph waits for the owner to take it.
    ready: Option<(HeldForm, BoundGraph)>,
}

impl Forms {
    /// The forms held, the oldest first.
    fn iter(&self) -> impl Iterator<Item = &HeldForm> {
        self.proved
            .iter()
            .chain(&self.trial)
            .chain(&self.deposited)
            .chain(self.ready.as_ref().map(|(held, _)| held))
    }

    /// The forms held, the oldest first, to change.
    fn iter_mut(&mut self) -> impl Iterator<Item = &mut HeldForm> {
        self.proved
            .iter_mut()
            .chain(&mut self.trial)
            .chain(&mut self.deposited)
            .chain(self.ready.as_mut().map(|(held, _)| held))
    }

    /// The newest form, the one a demand is compared with.
    fn latest(&self) -> Option<&HeldForm> {
        self.ready
            .as_ref()
            .map(|(held, _)| held)
            .or(self.deposited.as_ref())
            .or(self.trial.as_ref())
            .or(self.proved.as_ref())
    }

    /// Where they stand.
    fn state(&self) -> TrialState {
        if self.deposited.is_some() {
            TrialState::Waiting
        } else if self.trial.is_some() {
            TrialState::OnTrial
        } else if self.proved.is_some() {
            TrialState::Proved
        } else if self.ready.is_some() {
            TrialState::Waiting
        } else {
            TrialState::None
        }
    }
}

/// One output.
struct Output {
    desc: OutputDesc,
    hooks: Box<dyn OutputHooks>,
    extent: OutputExtent,
    /// Its contributions, shared with its compilation in flight until it ran: copied at a deposit
    /// only while that work holds them.
    sets: Arc<Vec<PassSet>>,
    /// The content word of its contributions (`content_word`), computed at each deposit: the same
    /// declarations deposited again give the same word, and compile nothing.
    content: u64,
    /// Whether a resource of its contributions follows its extent, read with their content:
    /// without one, no extent compiles a form again (R5.7).
    follows_extent: bool,
    /// The words of the shape last tried — made, refused or interrupted —: not posted again until
    /// they change, or, refused or interrupted, until a contribution is deposited. The words
    /// themselves, compared exactly: no hash computed at a point of service where nothing
    /// changed.
    tried: Option<Tried>,
    /// The words of the forms rejected since the last contribution deposited: not posted again
    /// of themselves, whatever was tried since.
    rejected: Vec<[u64; SHAPE_WORDS]>,
    /// The generation of the arena of its device the form in place was last bound again for,
    /// made or refused: a refusal is not tried again until the arena changes again.
    rebound: u64,
    /// The shape key of the words last tried (§3.7): their content hash, computed only when they
    /// change; `None` before a first try.
    shape_key: Option<u64>,
    /// Its compilation in the background, at most one.
    in_flight: Option<InFlight>,
    /// A demand of a compilation not posted yet: the last one, whose words are read again from
    /// the output at its post.
    waiting: Option<Waiting>,
    /// What the commands count of its compilations.
    flights: FlightCounts,
    /// The code of the last refusal of a post of its compilation, until a post is taken: read by
    /// its status, a demand waiting or not.
    last_refused: Option<ErrorCode>,
    /// The forms it holds.
    forms: Forms,
    /// How its last image ended, whatever form drew it.
    outcome: OutputOutcome,
    /// The period of its images, as its owner said it.
    period: Option<NanoDuration>,
    /// The size of the ring of the times its form was last made again for, made or refused: a
    /// refusal is not tried again until the size changes.
    ring_tried: Option<u32>,
    failed: Option<RenderGraphError>,
    /// The forms rejected since it opened.
    forms_rejected: u64,
    /// When the one rejected for want of room is tried again.
    room_retry: RoomRetry,
    /// Since when its capacity is larger than a new form would take.
    oversized_since: Option<u64>,
    /// The notes of the forms let go, each with what was said of it, while the graph of one may
    /// still run: an image begun ends with the old one. The form is the graph's alone from there.
    leaving: Vec<(ImageNotes, Watched)>,
    /// The last pass at fault noted, kept from one form to the next.
    last_fault: Option<PassFault>,
    /// What its images in a row without room in the upload ring say.
    without_room: WithoutRoom,
    /// The forms made since it opened.
    compiled: u64,
    /// The compilations refused since it opened.
    refused: u64,
    /// Whether a contribution was deposited since the last point of service: its code is taken
    /// even when its declarations are those of the form in place.
    code_deposited: bool,
    /// Whether its compilation was cut and not said, a window of loading being there to start it
    /// again: said at the first point of service that asks its shape and does not; none once a form
    /// arrives.
    cut_unsaid: bool,
    /// The optional passes switched off, by name: applied again to each new form.
    switched_off: Vec<NameKey>,
}

/// What the images of an output lost in a row for want of room say.
#[derive(Clone, Copy, Default, Debug)]
struct WithoutRoom {
    /// The first pass without room; `None` outside such a row.
    pass: Option<NameKey>,
    /// Whether the row was said.
    said: bool,
}

/// The words of a shape tried, and whether their compilation was interrupted (a panic, a
/// cancel by `module.background.cancel`): neither is posted again of itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Tried {
    words: [u64; SHAPE_WORDS],
    interrupted: bool,
}

/// A compilation posted and not taken back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct InFlight {
    ticket: BackgroundTicket,
    words: [u64; SHAPE_WORDS],
    priority: JobPriority,
    posted_ns: u64,
    /// Whether its cancel at rest was asked: once per work.
    cancel_tried: bool,
    /// Whether that cancel took it.
    cancel_asked: bool,
}

/// A demand waiting for its post.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Waiting {
    /// The words of the shape asked: the demand stands until it is posted, or another replaces it.
    words: [u64; SHAPE_WORDS],
    priority: JobPriority,
    since_ns: u64,
    /// When a post refused is tried again, on the clock of the engine; `None`: at the next point
    /// of service, or, every case of the module taken by its own works, at the next end.
    retry_at_ns: Option<u64>,
    /// Whether a refusal of its post was counted: once per demand.
    refused: bool,
}

/// What the commands count of the compilations of an output since it opened.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct FlightCounts {
    posted: u64,
    cancelled: u64,
    interrupted: u64,
    refused_to_post: u64,
    stale: u64,
    let_go: u64,
    last_ns: u64,
}

/// Fixed (structure): the order the demands waiting are posted in, by their priority — a person
/// waits first, then what is seen, then the rest.
const POST_ORDER: &[JobPriority] = &[
    JobPriority::Interactive,
    JobPriority::Normal,
    JobPriority::Background,
];

/// The rank of posting of a priority: its place in `POST_ORDER`.
fn rank(priority: JobPriority) -> usize {
    POST_ORDER
        .iter()
        .position(|&listed| listed == priority)
        .unwrap_or(POST_ORDER.len())
}

/// The higher of two priorities: a person waits as soon as one of the causes says so.
fn higher(first: JobPriority, second: JobPriority) -> JobPriority {
    if rank(second) < rank(first) {
        second
    } else {
        first
    }
}

/// What the shape of an output asks at a point of service: its capacity, its cuts and scope,
/// the words of its shape, the extent rendered, and the wait of a capacity too large.
#[derive(Clone, Copy, Debug)]
struct Demand {
    capacity: [u32; t3dd_gpu::EXTENT_AXES],
    cuts: CutsMode,
    scope: ArenaScope,
    words: [u64; SHAPE_WORDS],
    rendered: [u32; t3dd_gpu::EXTENT_AXES],
    /// Since when its capacity is too large, `None` when it is not: kept until a form of the
    /// capacity asked comes into place.
    oversized_since: Option<u64>,
}

/// What a post refused asks of the demands still waiting.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Refusal {
    /// Every case of the module taken: tried again at the next end of one of its works, or past
    /// the delay when none of its works is in flight.
    Busy,
    /// The reserve of the jobs full: tried again past the delay.
    TableFull,
    /// The scheduler stops, or the life of the module ended: never asked again.
    Final,
}

/// The priority of the demand `demand` of `output`: `Interactive` when a
/// person waits for it — no form in place, an extent rendered past the capacity, declarations or
/// a setting of shape changed —; `Normal` when only the capacity changes and the form in place
/// holds the extent rendered: the memory given back, the image already right.
fn demand_priority(output: &Output, demand: &Demand) -> JobPriority {
    let Some(form) = output.forms.latest() else {
        return JobPriority::Interactive;
    };
    let only_capacity = form
        .words
        .iter()
        .zip(&demand.words)
        .enumerate()
        .all(|(at, (was, is))| at == CAPACITY_WORD || was == is);
    if only_capacity && fits(demand.rendered, form.capacity) {
        JobPriority::Normal
    } else {
        JobPriority::Interactive
    }
}

/// Counts a refusal on the output at `slot` of `outputs`, and asks the service of its owner.
fn output_refused(outputs: &mut [Option<Output>], slot: usize) {
    if let Some(output) = outputs.get_mut(slot).and_then(Option::as_mut) {
        output.refused += 1;
        output.desc.owner.request();
    }
}

/// Whether `output` may still have an image on heaps `arena` replaced: a form it holds, whose
/// graph may run, is bound on an older generation of them.
fn holds_old_heaps(output: &Output, arena: &DeviceArena) -> bool {
    arena.serves(&output.desc)
        && output
            .forms
            .iter()
            .any(|held| held.on_device_arena() && held.generation != arena.generation)
}

impl Output {
    /// The image of its newest form.
    fn image(&self) -> Option<&Arc<OutputImage>> {
        self.forms.latest().map(|held| &held.image)
    }

    /// The capacity of its newest form; zero without one.
    fn capacity(&self) -> [u32; t3dd_gpu::EXTENT_AXES] {
        self.forms
            .latest()
            .map(|held| held.capacity)
            .unwrap_or_default()
    }

    /// What was said of the images of a form made now: nothing, but an import still lost, the
    /// same loss in the new form, not said twice.
    fn watched_anew(&self) -> Watched {
        Watched {
            lost: self.forms.latest().is_some_and(|held| held.watched.lost),
            ..Watched::default()
        }
    }

    /// Puts `held` and its graph `graph` before its owner, whose service it asks. A graph made
    /// before and never taken never ran: its form is let go at once.
    fn offer(&mut self, held: HeldForm, graph: BoundGraph) {
        if let Some((never_taken, _)) = self.forms.ready.replace((held, graph)) {
            self.let_go(never_taken);
        }
        self.desc.owner.request();
    }

    /// Lets the form `held` go: its image watched until its graph is gone ([`Self::watch`]), its
    /// objects then its own heaps given back unless another form held shares them — the card
    /// retires them once the images that use them ended.
    fn let_go(&mut self, held: HeldForm) {
        self.leaving.push((held.image.notes(), held.watched));
        let made = Arc::into_inner(held.made);
        let heaps = Arc::into_inner(held.heaps);
        if made.is_none() && heaps.is_none() {
            return;
        }
        if let Some(device) = self.desc.access.enter() {
            if let Some(made) = made {
                give_back_objects(&device, made);
            }
            for heaps in heaps.iter().flatten() {
                give_back_heaps(&device, heaps);
            }
        }
    }

    /// Lets every form it holds go: at its closing.
    fn let_all_go(&mut self) {
        let forms = core::mem::take(&mut self.forms);
        let ready = forms.ready.map(|(held, _)| held);
        for held in [ready, forms.deposited, forms.trial, forms.proved]
            .into_iter()
            .flatten()
        {
            self.let_go(held);
        }
    }

    /// Notes the form `held` given up by `error`: its words are not compiled again of themselves,
    /// only for a contribution deposited or other words.
    fn give_up(&mut self, held: &HeldForm, error: RenderGraphError) {
        self.failed = Some(error);
        if !self.rejected.contains(&held.words) {
            self.rejected.push(held.words);
        }
    }

    /// Whether the form given up for want of room is tried again at `now`: its wait is over, and the last
    /// image found room. Another wait begins when it did not, from `after` nanoseconds.
    fn room_is_back(&mut self, now: u64, after: u64) -> bool {
        if self.room_retry.at_ns.is_none_or(|at| at > now) {
            return false;
        }
        if self.outcome.lacked_room() {
            self.room_retry.wait(now, after);
            return false;
        }
        self.room_retry.at_ns = None;
        true
    }

    /// Notes what its images did since the last point of service, named `id`: those of the forms
    /// let go first, each dropped once nothing runs it any more, then those of the forms held.
    fn watch(&mut self, id: RenderOutputId, said: &mut Vec<Said>) {
        let last_fault = &mut self.last_fault;
        self.leaving.retain_mut(|(notes, watched)| {
            // Asked before its counts are read: alone, nothing writes them any more.
            let runs = !notes.is_over();
            watch_image(notes, watched, last_fault, id, said);
            runs
        });
        for held in self.forms.iter_mut() {
            watch_image(&held.image.notes(), &mut held.watched, last_fault, id, said);
        }
    }

    /// Follows its images lost in a row for want of room: what to say of them, once per row, when it
    /// is as long as the one a form is given up by.
    fn watch_room(&mut self) -> Option<OutputWithoutRoom> {
        let pass = self.outcome.take_pass_without_room();
        let images = self.outcome.images_without_room();
        if images == 0 {
            self.without_room = WithoutRoom::default();
            return None;
        }
        let pass = self.without_room.pass.or(pass)?;
        self.without_room.pass = Some(pass);
        if self.without_room.said || images < self.outcome.bound() {
            return None;
        }
        self.without_room.said = true;
        Some(OutputWithoutRoom {
            output: self.desc.name,
            pass,
            images,
        })
    }

    /// Tells its images whether a form proved is kept behind the one on trial: at each change of its
    /// forms, between two images.
    fn say_form_before(&self) {
        let kept = self.forms.trial.is_some() && self.forms.proved.is_some();
        self.outcome.set_form_before(kept);
    }

    /// Whether its newest form has transients placed in the arena of its device.
    fn holds_device_arena(&self) -> bool {
        self.forms.latest().is_some_and(HeldForm::on_device_arena)
    }

    /// Whether a form of it compiles, or waits to.
    fn compiles(&self) -> bool {
        self.in_flight.is_some() || self.waiting.is_some()
    }

    /// Whether its newest form is the form of the words `words`.
    fn holds_form_for(&self, words: [u64; SHAPE_WORDS]) -> bool {
        self.forms.latest().is_some_and(|held| held.words == words)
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
    /// What makes the source of the footprints of each compilation, on the gate of the device of
    /// its output.
    footprints: FootprintsOf,
    account: MemoryAccount,
    module: ModuleName,
    /// The clock of the engine, a copy of which each compilation dates itself by.
    clock: MonotonicClock,
    /// The tickets of the compilations of outputs closed while in flight, kept until their end
    /// comes back — each holds a case of the module until then —, and whether their cancel at
    /// rest was asked, once, at the next point of service.
    orphans: Vec<(BackgroundTicket, bool)>,
    /// The demands due at the last point of service, by rank of priority, age and place: room
    /// kept from one point of service to the next.
    due: Vec<(usize, u64, usize)>,
    /// Every case of the module taken by its own works at the last post: no post is tried again
    /// before one of them ends.
    wait_for_end: bool,
    /// The compilations made since the module last said them.
    said: Vec<Said>,
    /// The outputs without room not said yet.
    without_room: Vec<OutputWithoutRoom>,
    /// The number of the last form made, of any output: 0 names none.
    last_form: u64,
    /// The instant of the point of service, on the clock of the engine.
    now_ns: u64,
    /// The participants of the machine, read at the opening: the most units of a long pass.
    max_units: u32,
    /// What the depot of the window of loading is owed of the forms (render graph R2.3:
    /// `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/011-retenue-de-chargement-et-depot-des-formes.md`).
    pub(crate) shapes: ShapeLedger,
    /// The shape keys computed since the opening: what proves none is computed where nothing
    /// changed.
    #[cfg(test)]
    pub(crate) shape_hashes: u32,
    /// What goes wrong, for the tests.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub faults: crate::test_support::GraphFaults,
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
        slot: t3dd_base::saturated_u32(slot),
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
    /// `queue` places (`render_graph.contribution_queue`), its objects under `account`, its
    /// compilations dated by `clock`. Each compilation reads the footprints of its resources through
    /// a source of its own, which `footprints` makes on the gate of the device of its output: two
    /// outputs on two devices each ask their own (`device_footprints` for the module).
    pub fn new(
        module: ModuleName,
        settings: GraphSettings,
        queue: NonZeroUsize,
        account: MemoryAccount,
        footprints: FootprintsOf,
        clock: MonotonicClock,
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
            clock,
            orphans: Vec::new(),
            due: Vec::new(),
            wait_for_end: false,
            said: Vec::new(),
            without_room: Vec::new(),
            last_form: 0,
            now_ns: 0,
            max_units: t3dd_base::processing_units_seen().unwrap_or(1),
            shapes: ShapeLedger::default(),
            #[cfg(test)]
            shape_hashes: 0,
            #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
            faults: crate::test_support::GraphFaults::default(),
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

    /// The outputs whose images are lost in a row for want of room in the upload ring, since the last
    /// call, for the module to say them: once per row.
    pub fn take_without_room(&mut self) -> impl Iterator<Item = OutputWithoutRoom> + '_ {
        self.without_room.drain(..)
    }

    /// The words of the slot and the generation of `id`, for an event.
    pub fn words(id: RenderOutputId) -> (u64, u64) {
        (u64::from(id.slot), u64::from(id.generation))
    }

    /// What the commands read of the output `id`; `None` for an output not open.
    pub fn output_facts(&self, id: RenderOutputId) -> Option<OutputFacts> {
        let output = self.output(id).ok()?;
        let images_without_room = output.outcome.images_without_room();
        Some(OutputFacts {
            device: output.desc.access.group(),
            contributions: t3dd_base::saturated_u32(output.sets.len()),
            extent: output.extent.read(),
            capacity: output.capacity(),
            compiled: output.compiled,
            refused: output.refused,
            compilations_posted: output.flights.posted,
            compilations_cancelled: output.flights.cancelled,
            compilations_interrupted: output.flights.interrupted,
            compilations_refused_to_post: output.flights.refused_to_post,
            compilations_stale: output.flights.stale,
            compilations_let_go: output.flights.let_go,
            last_compile_ns: output.flights.last_ns,
            last_fault: output.last_fault,
            trial: output.forms.state(),
            lost_images: output.outcome.lost_images_ended(),
            images_without_room,
            pass_without_room: output.without_room.pass.filter(|_| images_without_room > 0),
            forms_held: t3dd_base::saturated_u32(output.forms.iter().count()),
            forms_rejected: output.forms_rejected,
        })
    }

    /// Where the compilation of the output `id` stands at `now_ns`, on the clock of the engine;
    /// `None` for an output not open.
    pub(crate) fn compilation(&self, id: RenderOutputId, now_ns: u64) -> Option<CompilationFacts> {
        let output = self.output(id).ok()?;
        let flight = output.in_flight;
        let waiting = output.waiting;
        let (state, priority, since_ns) = match (flight, waiting) {
            (Some(flight), _) => (
                CompilationState::InFlight,
                Some(flight.priority),
                flight.posted_ns,
            ),
            (None, Some(waiting)) => (
                CompilationState::Waiting,
                Some(waiting.priority),
                waiting.since_ns,
            ),
            (None, None) => (CompilationState::Idle, None, now_ns),
        };
        Some(CompilationFacts {
            state,
            priority,
            age_ns: now_ns.saturating_sub(since_ns),
            ticket: flight.map(|flight| flight.ticket),
            cancel_asked: flight.is_some_and(|flight| flight.cancel_asked),
            // A demand newer than the work in flight, waiting for its end.
            waiting: flight.and(waiting).map(|waiting| waiting.priority),
            retry_in_ns: waiting
                .and_then(|waiting| waiting.retry_at_ns)
                .map_or(0, |at| at.saturating_sub(now_ns)),
            refused: output.last_refused,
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
                .filter(|output| arena.serves(&output.desc))
                .fold((0usize, 0u64), |(count, most), output| {
                    let bytes = output
                        .image()
                        .filter(|_| output.holds_device_arena())
                        .map_or(0, |image| image.form().region_arena_bytes());
                    (count + 1, most.max(bytes))
                });
            DeviceMemory {
                device: arena.group,
                heap_bytes: arena.heaps.map(|heap| heap.map_or(0, |(_, held)| held)),
                generation: arena.generation,
                stale_heaps: t3dd_base::saturated_u32(arena.stale.len()),
                outputs: t3dd_base::saturated_u32(outputs),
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
    /// given back. A form proved that is only kept behind the one tried goes too: should the new
    /// one fail, nothing draws in its place (R5.6).
    pub fn trim(&mut self) -> u64 {
        let mut given = 0u64;
        for output in self.outputs.iter_mut().flatten() {
            if output.forms.trial.is_some()
                && let Some(proved) = output.forms.proved.take()
            {
                output.let_go(proved);
                output.say_form_before();
                ask_service(&self.service);
            }
        }
        for arena in &mut self.arenas {
            let mut needed = [0u64; CLASSES];
            for output in self.outputs.iter().flatten() {
                if !arena.serves(&output.desc) || !output.holds_device_arena() {
                    continue;
                }
                if let Some(image) = output.image() {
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
            output.outcome.set_bound(settings.trial_lost_images);
            for held in output.forms.iter() {
                held.image.set_switches(settings.switches);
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
            extent: OutputExtent::new(desc.extent, Arc::clone(&self.service)),
            desc,
            hooks,
            sets: Arc::default(),
            last_refused: None,
            content: crate::content::content_word(&[]),
            follows_extent: false,
            tried: None,
            rejected: Vec::new(),
            rebound: 0,
            shape_key: None,
            in_flight: None,
            waiting: None,
            flights: FlightCounts::default(),
            forms: Forms::default(),
            outcome: OutputOutcome::new(self.settings.trial_lost_images),
            period: None,
            ring_tried: None,
            failed: None,
            forms_rejected: 0,
            room_retry: RoomRetry::default(),
            oversized_since: None,
            leaving: Vec::new(),
            last_fault: None,
            without_room: WithoutRoom::default(),
            compiled: 0,
            refused: 0,
            code_deposited: false,
            cut_unsaid: false,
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
                slot: t3dd_base::saturated_u32(slot),
                generation: *generation,
            });
        }
        Err(RenderGraphError::UnknownOutput)
    }

    /// Closes the output `id`: its form, the objects it made and its own heaps are given back.
    /// Its compilation in flight is cancelled at rest at the next point of service, which it
    /// asks; its end, whatever it is, is let go.
    ///
    /// # Errors
    ///
    /// `render_graph.unknown_output`.
    pub fn close_output(&mut self, id: RenderOutputId) -> Result<(), RenderGraphError> {
        self.output(id)?;
        let slot = usize::try_from(id.slot).map_err(|_| RenderGraphError::UnknownOutput)?;
        if let Some(mut output) = self.outputs.get_mut(slot).and_then(Option::take) {
            self.shapes.released(slot);
            if let Some(flight) = output.in_flight {
                self.orphans.push((flight.ticket, false));
                ask_service(&self.service);
            }
            output.let_all_go();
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

    /// How the last image of the output `id` ended, whatever form drew it: for its owner to read
    /// as each image returns.
    ///
    /// # Errors
    ///
    /// `render_graph.unknown_output`.
    pub fn outcome_handle(&self, id: RenderOutputId) -> Result<OutputOutcome, RenderGraphError> {
        Ok(self.output(id)?.outcome.clone())
    }

    /// The graph of the image of the output `id` made at the last point of service, for its
    /// owner to deposit or replace in its stage. Its form is deposited: the one in force keeps its
    /// objects, its graph drawing until the exchange the owner says (`graph_in_force`). One graph
    /// is deposited at a time: `None` too while the answer to the one before is not said, the
    /// newest form waiting here.
    pub fn take_ready_graph(&mut self, id: RenderOutputId) -> Option<BoundGraph> {
        let forms = &mut self.output_mut(id).ok()?.forms;
        if forms.deposited.is_some() {
            return None;
        }
        let (held, graph) = forms.ready.take()?;
        forms.deposited = Some(held);
        Some(graph)
    }

    /// Says the graph deposited of the output `id` in force: its form is on trial until
    /// `form_proved`; one in force that never proved itself is let go, the last one proved kept
    /// behind. A graph of `graph_before` was proved already. Nothing without a graph deposited.
    ///
    /// # Errors
    ///
    /// `render_graph.unknown_output`.
    pub fn graph_in_force(&mut self, id: RenderOutputId) -> Result<(), RenderGraphError> {
        let output = self.output_mut(id)?;
        let Some(mut deposited) = output.forms.deposited.take() else {
            return Ok(());
        };
        let tried = output.forms.trial.take();
        let replaced = if core::mem::take(&mut deposited.restored) {
            output.forms.proved.replace(deposited)
        } else {
            output.forms.trial = Some(deposited);
            None
        };
        for held in [tried, replaced].into_iter().flatten() {
            output.let_go(held);
        }
        output.say_form_before();
        ask_service(&self.service);
        Ok(())
    }

    /// Says the graph deposited of the output `id` refused for good by `code`: its form is let
    /// go, the one in force stays, and its words are not compiled again of themselves. Nothing
    /// without a graph deposited.
    ///
    /// # Errors
    ///
    /// `render_graph.unknown_output`.
    pub fn graph_refused(
        &mut self,
        id: RenderOutputId,
        code: ErrorCode,
    ) -> Result<(), RenderGraphError> {
        let output = self.output_mut(id)?;
        let Some(deposited) = output.forms.deposited.take() else {
            return Ok(());
        };
        let error = RenderGraphError::Refused { code };
        output.give_up(&deposited, error);
        output.refused += 1;
        output.let_go(deposited);
        self.said.push(Said::Refused { output: id, error });
        self.drawn_again(id);
        ask_service(&self.service);
        Ok(())
    }

    /// Says an image of the form `form` of the output `id` left: the form is proved, and the one
    /// proved before it let go. Nothing for a form no longer in force, or proved already.
    ///
    /// # Errors
    ///
    /// `render_graph.unknown_output`.
    pub fn form_proved(&mut self, id: RenderOutputId, form: u64) -> Result<(), RenderGraphError> {
        let output = self.output_mut(id)?;
        let Some(proved) = output
            .forms
            .trial
            .take_if(|held| held.image.number() == form)
        else {
            return Ok(());
        };
        output.room_retry = RoomRetry::default();
        let before = output.forms.proved.replace(proved);
        output.say_form_before();
        if let Some(before) = before {
            output.let_go(before);
            ask_service(&self.service);
        }
        Ok(())
    }

    /// The number of the form in force of the output `id`, whose graph draws: the one on trial, else
    /// the one proved; `None` before a first graph in force. What tells its owner a form given up
    /// that draws still from one replaced since.
    pub fn form_in_force(&self, id: RenderOutputId) -> Option<u64> {
        let forms = &self.output(id).ok()?.forms;
        forms
            .trial
            .as_ref()
            .or(forms.proved.as_ref())
            .map(|held| held.image.number())
    }

    /// The number of the form of the output `id` whose graph its owner took and has not said in force
    /// or refused; `None` without one.
    pub fn form_deposited(&self, id: RenderOutputId) -> Option<u64> {
        let deposited = self.output(id).ok()?.forms.deposited.as_ref()?;
        Some(deposited.image.number())
    }

    /// Why the form `form` of the output `id`, held, lost the image its owner gave it up by
    /// (`OutputOutcome::give_up`), whatever image runs since, by the most precise code known now:
    /// that of the pass at fault, or of the first command the card skipped. `None` for a form not
    /// given up, when that image left, when nothing says more than its loss (a node that failed, said by
    /// `frame.stage_failed`; an image the card refused, said by its journal), and for an image that
    /// ended before its plan. Asked by the owner before it gives the form up, once: a code of the
    /// card is taken.
    pub fn loss_code(&mut self, id: RenderOutputId, form: u64) -> Option<ErrorCode> {
        let output = self.output_mut(id).ok()?;
        match output.outcome.given_up_by(form)? {
            ImageLoss::PassFault => {
                let held = output
                    .forms
                    .iter_mut()
                    .find(|held| held.image.number() == form)?;
                held.last_fault(&mut output.last_fault)
                    .map(|fault| fault.code)
            }
            ImageLoss::CommandFault | ImageLoss::Incomplete => output.outcome.take_given_up_code(),
            _ => None,
        }
    }

    /// A new graph of the last form proved of the output `id`, for its owner to deposit in place
    /// of the form `form` on trial, whose images are lost (`OutputOutcome::gives_up`): `form` is
    /// rejected, said, held until the owner says the graph in force, and not compiled again of
    /// itself, but for one lost for want of room in the upload ring, once there is some. The form proved keeps its objects and its binding; its graph alone is made again,
    /// its tapes recorded once. The other answers give no graph, each for its own reason
    /// (`GraphBefore`).
    ///
    /// # Errors
    ///
    /// `render_graph.unknown_output`; what the card or the scheduler refused, by its code: `form`
    /// stays rejected, and the output fails as without a form before.
    pub fn graph_before(
        &mut self,
        id: RenderOutputId,
        form: u64,
        compiler: &GraphCompiler,
    ) -> Result<GraphBefore, RenderGraphError> {
        let slot = usize::try_from(id.slot).map_err(|_| RenderGraphError::UnknownOutput)?;
        let (now, retry_after) = (self.now_ns, self.settings.retry_after_ns);
        let output = self.output_mut(id)?;
        let tried = |held: &mut HeldForm| held.image.number() == form;
        let Some(mut trial) = output.forms.trial.take_if(tried) else {
            return Ok(GraphBefore::NotOnTrial);
        };
        if core::mem::replace(&mut trial.rejected, true) {
            output.forms.trial = Some(trial);
            return Ok(GraphBefore::AlreadyRejected);
        }
        let lost = output.outcome.given_up_after();
        output.give_up(&trial, RenderGraphError::FormRejected { lost });
        output.forms_rejected += 1;
        // A right form, which had no room: what it brings would never be drawn.
        let by_a_pass = output
            .outcome
            .given_up_by(form)
            .is_none_or(|loss| loss == ImageLoss::PassFault);
        let fault = trial.last_fault(&mut output.last_fault);
        if by_a_pass
            && output.forms.proved.is_some()
            && fault.is_some_and(|fault| fault.code == t3dd_gpu::codes::UPLOAD_FULL)
        {
            output.room_retry.wait(now, retry_after);
        }
        // It draws until the exchange.
        output.forms.trial = Some(trial);
        let before = output.forms.proved.as_ref().map(|proved| {
            // Its own heaps served the form rejected since: their bytes are taken over again.
            let takes_over = proved.scope == ArenaScope::Image && !proved.heaps.is_empty();
            (proved.image.form().clone(), takes_over)
        });
        self.said.push(Said::Rejected {
            output: id,
            lost,
            form_before: before.is_some(),
        });
        ask_service(&self.service);
        let Some((form, takes_over)) = before else {
            return Ok(GraphBefore::NoFormBefore);
        };
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        if let Some(code) = self.faults.no_graph_before {
            return Err(RenderGraphError::Refused { code });
        }
        let (mut held, graph) = self.image_again(
            slot,
            compiler,
            |forms| forms.proved.as_ref(),
            form,
            takes_over,
        )?;
        held.restored = true;
        let output = self.output_mut(id)?;
        // The owner deposits one graph at a time; one it never answered for is replaced by this.
        if let Some(unanswered) = output.forms.deposited.replace(held) {
            output.let_go(unanswered);
        }
        self.drawn_again(id);
        Ok(GraphBefore::Graph(graph))
    }

    /// Says to the depot of the window of loading that the newest form of the output `id` is one
    /// that came into place before: its pipelines are asked again.
    fn drawn_again(&mut self, id: RenderOutputId) {
        let Some(slot) = usize::try_from(id.slot).ok() else {
            return;
        };
        let Some(output) = self.outputs.get(slot).and_then(Option::as_ref) else {
            return;
        };
        if let Some(image) = output.image() {
            let group = output.desc.access.group();
            self.shapes.placed(slot, group, image.form().pipelines());
        }
    }

    /// Says the period of the images of the output `id`, at any time: the ring of the times of
    /// every form covers `render_graph.stats.history_ms` at the period of the fastest output. A
    /// ring of another size is made at the point of service this asks, nothing compiled. A period
    /// of zero says nothing.
    ///
    /// # Errors
    ///
    /// `render_graph.unknown_output`.
    pub fn set_period(
        &mut self,
        id: RenderOutputId,
        period: NanoDuration,
    ) -> Result<(), RenderGraphError> {
        let output = self.output_mut(id)?;
        let period = Some(period).filter(|period| period.0 > 0);
        if output.period != period {
            output.period = period;
            ask_service(&self.service);
        }
        Ok(())
    }

    /// The images the ring of the times of each form holds (R5.8).
    fn timing_images(&self) -> u32 {
        let least = self.settings.timing_images;
        self.outputs
            .iter()
            .flatten()
            .filter_map(|output| output.period)
            .min_by_key(|period| period.0)
            .map_or(least, |fastest| {
                let images = self.settings.history_ns.div_ceil(fastest.0);
                t3dd_base::saturated_u32_of(images).max(least)
            })
    }

    /// The image state of the output `id`: its form, its counts.
    pub fn image(&self, id: RenderOutputId) -> Option<Arc<OutputImage>> {
        self.output(id).ok()?.image().cloned()
    }

    /// The images of the output `id` still watched behind its newest form.
    #[cfg(test)]
    pub(crate) fn images_leaving(&self, id: RenderOutputId) -> usize {
        self.output(id).map_or(0, |output| {
            output.leaving.len() + output.forms.iter().count().saturating_sub(1)
        })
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

    /// Whether a form of the output `id` compiles, or waits to: a refusal that stands is then that
    /// of a form before it.
    pub fn compiles(&self, id: RenderOutputId) -> bool {
        self.output(id).is_ok_and(Output::compiles)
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

    /// The pipelines of the form in place of the output at `slot`, for the depot of the window of
    /// loading; none without a form.
    pub(crate) fn pipelines_in_place(&self, slot: usize) -> Option<Box<[t3dd_gpu::PipelineId]>> {
        let output = self.outputs.get(slot)?.as_ref()?;
        Some(output.image()?.form().pipelines().collect())
    }

    /// The outputs whose compilation is in flight or waits to be posted: what a window of loading
    /// waits for.
    pub(crate) fn compiling(&self) -> u32 {
        let compiling = self
            .outputs
            .iter()
            .flatten()
            .filter(|output| output.compiles())
            .count();
        t3dd_base::saturated_u32(compiling)
    }

    /// The point of service: applies the contributions, then, for every output whose shape key
    /// changed, posts the compilation of its form through `poster`, the last demand
    /// kept while one is in flight; binds again the form in place of an output whose arena alone
    /// changed, nothing compiled. The form comes into place at the end of its compilation
    /// (`compile_ended`).
    pub fn serve(
        &mut self,
        compiler: &GraphCompiler,
        now_ns: u64,
        poster: &mut dyn CompilePoster,
    ) -> ServeReport {
        self.now_ns = now_ns;
        let mut report = ServeReport::default();
        self.forget_dead_arenas();
        // The compilations of the outputs closed meanwhile: their ends are let go.
        for (ticket, cancel_tried) in &mut self.orphans {
            if !*cancel_tried {
                *cancel_tried = true;
                let _ = poster.cancel_idle(*ticket);
            }
        }
        while let Some((id, set)) = self.queue.pop() {
            report.applied += 1;
            if let Ok(output) = self.output_mut(id) {
                output.code_deposited = true;
                // A withdrawal of a contribution absent changes nothing: no copy.
                if set.is_empty()
                    && !output
                        .sets
                        .iter()
                        .any(|other| other.contribution == set.contribution)
                {
                    continue;
                }
                // Copied only while a compilation posted and not run yet holds them: a work lets
                // them go as soon as it ran (`CompileWork::run`).
                let sets = Arc::make_mut(&mut output.sets);
                // In place of the one before of its contribution, in its place: the order of the
                // contributions, and so their content, does not change with a deposit again.
                if set.is_empty() {
                    sets.retain(|other| other.contribution != set.contribution);
                } else if let Some(place) = sets
                    .iter_mut()
                    .find(|other| other.contribution == set.contribution)
                {
                    *place = set;
                } else {
                    sets.push(set);
                }
            }
        }
        // The content of each output deposited into, once for all its deposits of this point.
        for output in self.outputs.iter_mut().flatten() {
            if output.code_deposited {
                output.content = crate::content::content_word(&output.sets);
                output.follows_extent = crate::content::follows_extent(&output.sets);
                // What was rejected is tried again once its author deposits.
                output.rejected.clear();
            }
        }
        for slot in 0..self.outputs.len() {
            self.serve_output(slot, compiler, poster, &mut report);
        }
        self.post_waiting(poster, &mut report);
        for output in self.outputs.iter().flatten() {
            let comes = output.compiles() || output.room_retry.at_ns.is_some();
            let refused = output.failed.is_some() && !comes;
            output.outcome.set_next_refused(refused);
        }
        self.open_regions();
        self.watch_images();
        self.watch_unused();
        // The stale heaps are given back at its end.
        report.arenas_released = self.release_idle_arenas();
        report
    }

    /// Notes what the images of each output did since the last point of service, those of a form
    /// replaced whose graph still ran included ([`Output::watch`]).
    fn watch_images(&mut self) {
        for (slot, output) in self.outputs.iter_mut().enumerate() {
            if let Some(output) = output.as_mut() {
                output.watch(id_at(&self.generations, slot), &mut self.said);
                self.without_room.extend(output.watch_room());
            }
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
            // The newest form alone, the last of those held.
            let Some(held) = output.forms.iter_mut().last() else {
                continue;
            };
            let image = &held.image;
            let id = id_at(&self.generations, slot);
            for (position, watch) in held.unused.iter_mut().enumerate() {
                let since = match *watch {
                    UnusedWatch::NotRecorded if image.recorded(position) => now,
                    UnusedWatch::Since(since) => since,
                    UnusedWatch::NotRecorded | UnusedWatch::Said => continue,
                };
                *watch = UnusedWatch::Since(since);
                if now.saturating_sub(since) < window {
                    continue;
                }
                let at = t3dd_base::saturated_u32(position);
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
                arena.serves(&output.desc) && output.forms.iter().any(HeldForm::on_device_arena)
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
        // A wait already past asked its compilation: the form that comes ends it.
        let now = self.now_ns;
        let shrink = self
            .outputs
            .iter()
            .flatten()
            .filter_map(|output| output.oversized_since)
            .map(|since| since.saturating_add(self.settings.shrink_after_ns))
            .filter(|due| *due > now);
        let release = self
            .arenas
            .iter()
            .filter_map(|arena| arena.idle_since)
            .map(|since| since.saturating_add(self.settings.release_after_ns));
        let unused = self
            .outputs
            .iter()
            .flatten()
            .filter_map(|output| output.forms.latest())
            .flat_map(|held| held.unused.iter())
            .filter_map(|watch| match watch {
                UnusedWatch::Since(since) => Some(*since),
                UnusedWatch::NotRecorded | UnusedWatch::Said => None,
            })
            .map(|since| since.saturating_add(self.settings.unused_window_ns));
        // A post refused for the reserve, or for cases a life that ended holds, past its delay.
        // Every case taken by the works of the module, none is tried again before an end.
        let waiting: &[Option<Output>] = if self.wait_for_end {
            &[]
        } else {
            &self.outputs
        };
        let retry = waiting
            .iter()
            .flatten()
            .filter_map(|output| output.waiting.and_then(|waiting| waiting.retry_at_ns));
        let room = self.outputs.iter().flatten();
        let room = room.filter_map(|output| output.room_retry.at_ns);
        shrink
            .chain(release)
            .chain(unused)
            .chain(retry)
            .chain(room)
            .min()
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
        let image = output.image().ok_or(RenderGraphError::UnknownResource)?;
        let (position, changed) = image.switch_pass(pass, off)?;
        // The forms behind it draw until the exchange, or again after a rejection: a form that
        // does not hold the pass has nothing to switch.
        for held in output.forms.iter() {
            let _ = held.image.switch_pass(pass, off);
        }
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
    /// image has not ended waits (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.8: at the point of service only). Each image of
    /// such a form asks the point of service, so that the region it sealed opens again.
    fn open_regions(&self) {
        for output in self.outputs.iter().flatten() {
            let blocks = output
                .forms
                .iter()
                .any(|held| held.image.form().block_bytes() > 0);
            if !blocks {
                continue;
            }
            if let Some(device) = output.desc.access.enter() {
                open_upload_regions(&device);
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
            t3dd_base::word_of_pair(capacity),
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

    /// The arena of the device of the output of `desc`; `None` before its first form, and once
    /// the device ended.
    fn arena(&self, desc: &OutputDesc) -> Option<&DeviceArena> {
        self.arenas.iter().find(|arena| arena.serves(desc))
    }

    /// What the shape of `output` asks now: its capacity — the one of its form while the extent
    /// rendered fits, a new one past it or once a capacity too large waited
    /// `render_graph.extent.shrink_after_ms` —, its cuts and scope, and the words of its shape.
    /// Contributions none of whose resources follows the extent ask no capacity: the extent is
    /// none of their words (R5.7).
    fn demand_of(&self, output: &Output) -> Demand {
        let rendered = rendered_extent(output.extent.read(), output.desc.guard_band_permille);
        let held = output.capacity();
        let wanted = if output.follows_extent {
            capacity_for(rendered, self.settings.headroom_permille)
        } else {
            UNBOUNDED
        };
        // A capacity without bound is none to keep for resources that follow the extent.
        let fitting = output.follows_extent
            && output.forms.latest().is_some()
            && held != UNBOUNDED
            && fits(rendered, held);
        // A capacity larger than a new form would take is kept
        // `render_graph.extent.shrink_after_ms` before a smaller form gives the memory back.
        let oversized = fitting && held != wanted && fits(wanted, held);
        let now = self.now_ns;
        let since = oversized.then(|| output.oversized_since.unwrap_or(now));
        let shrink =
            since.is_some_and(|since| now.saturating_sub(since) >= self.settings.shrink_after_ns);
        let capacity = if fitting && !shrink { held } else { wanted };
        let (cuts, scope) = self.resolved(output);
        Demand {
            capacity,
            cuts,
            scope,
            words: self.shape_words(output, capacity, cuts, scope),
            rendered,
            oversized_since: since,
        }
    }

    /// Serves the output at `slot`: a demand of a compilation when its shape changed, kept as
    /// the last one while a compilation is in flight — whose cancel at rest it asks once, as for
    /// a flight its shape went back from —; the form in place bound again when its arena alone
    /// changed; and the code of a contribution deposited again with the declarations of the form
    /// in place given to it, whatever compiles or waits.
    fn serve_output(
        &mut self,
        slot: usize,
        compiler: &GraphCompiler,
        poster: &mut dyn CompilePoster,
        report: &mut ServeReport,
    ) {
        let Some(output) = self.outputs.get(slot).and_then(Option::as_ref) else {
            return;
        };
        let demand = self.demand_of(output);
        let generation = self.arena(&output.desc).map(|arena| arena.generation);
        let ring = self.timing_images();
        let (now, retry_after) = (self.now_ns, self.settings.retry_after_ns);
        let Some(output) = self.outputs.get_mut(slot).and_then(Option::as_mut) else {
            return;
        };
        output.oversized_since = demand.oversized_since;
        // Whether a contribution was deposited since the last point of service, taken now.
        let deposited = core::mem::take(&mut output.code_deposited);
        let words = demand.words;
        if output.room_is_back(now, retry_after) && output.rejected.contains(&words) {
            output.rejected.retain(|held| *held != words);
            output.tried = None;
        }
        let interrupted = output.tried.is_some_and(|tried| tried.interrupted);
        let tried = output.tried.is_some_and(|tried| tried.words == words)
            || output.rejected.contains(&words);
        // A deposit again of what was refused or interrupted is tried again: a refusal may have
        // been passing (the card, the scheduler). An interruption during a window of loading
        // starts again of itself, once per window (render graph R2.4; spec 334, point 4): the
        // output never holds the window for ever.
        let in_place = output.holds_form_for(words);
        // The declarations of the form that draws again after a rejection: nothing to compile.
        if deposited
            && in_place
            && matches!(output.failed, Some(RenderGraphError::FormRejected { .. }))
        {
            output.failed = None;
        }
        // A demand its post refused for a place that comes waits on: what asked it is taken.
        let retried = (deposited && (output.failed.is_some() || interrupted))
            || output.waiting.is_some_and(|waiting| waiting.words == words)
            || (interrupted && tried && self.shapes.restarts(slot));
        let flying = output.in_flight.is_some_and(|flight| flight.words == words);
        let nothing = output.sets.is_empty() && output.forms.latest().is_none();
        let wants = !flying && !nothing && (retried || !(in_place || tried));
        // A contribution deposited again with the declarations of the form in place gives that
        // form its code now, whatever compiles or waits: a form that arrives with the same
        // content takes it again (`arrive`); a flight refused or cut never loses it.
        let code_due = deposited
            && output
                .forms
                .latest()
                .is_some_and(|held| held_content(held) == output.content);
        if wants {
            let priority = demand_priority(output, &demand);
            let waiting = output.waiting.get_or_insert(Waiting {
                words,
                priority,
                since_ns: now,
                retry_at_ns: None,
                refused: false,
            });
            waiting.words = words;
            waiting.priority = higher(waiting.priority, priority);
        } else {
            // The demand is the work in flight, the form in place, or none: a refusal of a demand
            // that goes away no longer stands; one for good, its demand gone already, stays.
            if output.waiting.take().is_some() {
                output.last_refused = None;
                // Its owner waited for that demand: a refusal before it stands again.
                if output.failed.is_some() {
                    output.desc.owner.request();
                }
            }
        }
        // A flight for other words, under a newer demand or back to the form in place: cancelled
        // at rest once, only if no step of it began; begun, it goes to its end — its form comes
        // into place (no starvation), or its form or its refusal is let go when stale
        // (`compile_ended`).
        if (wants || in_place)
            && let Some(flight) = output.in_flight.as_mut()
            && flight.words != words
            && !flight.cancel_tried
        {
            flight.cancel_tried = true;
            flight.cancel_asked = poster.cancel_idle(flight.ticket);
        }
        // The generation the arena of its device took since, when its form is bound on another.
        let moved = generation.filter(|&generation| {
            !wants
                && in_place
                && output.rebound != generation
                && output
                    .forms
                    .latest()
                    .is_some_and(|held| held.on_device_arena() && held.generation != generation)
        });
        let resized = output.ring_tried != Some(ring)
            && output
                .image()
                .is_some_and(|image| image.timing_images() != ring);
        // Interrupted during a window of loading that ended before it started again: said now.
        let unsaid = output.cut_unsaid && interrupted && tried && !in_place && !wants && !flying;
        if let Some(generation) = moved {
            output.rebound = generation;
            if self.rebind(slot, compiler, code_due, report) {
                return;
            }
        }
        if code_due || resized {
            self.give_code(slot, compiler, report, (code_due, resized.then_some(ring)));
        }
        if unsaid {
            self.say_no_form(slot);
        }
    }

    /// Gives the form in place of the output at `slot`, `with_code`, the code of its contributions
    /// deposited again (`take_code`), and the ring of times `ring` when its size changed (R5.8); a refusal
    /// said and counted, the form in place kept with its code.
    fn give_code(
        &mut self,
        slot: usize,
        compiler: &GraphCompiler,
        report: &mut ServeReport,
        (with_code, ring): (bool, Option<u32>),
    ) {
        let id = id_at(&self.generations, slot);
        if ring.is_some()
            && let Some(output) = self.outputs.get_mut(slot).and_then(Option::as_mut)
        {
            output.ring_tried = ring;
        }
        match self.take_code(slot, compiler, with_code, ring.is_some()) {
            Ok(taken) => report.codes_taken += u32::from(taken),
            Err(error) => {
                report.failed += 1;
                output_refused(&mut self.outputs, slot);
                self.said.push(Said::Refused { output: id, error });
            }
        }
    }

    /// Notes the refusal `error` of the output at `slot`, `id`: said, counted, kept by its status
    /// while it stands; the form in place stays.
    fn refuse(
        &mut self,
        slot: usize,
        id: RenderOutputId,
        error: RenderGraphError,
        report: &mut ServeReport,
    ) {
        report.failed += 1;
        if let Some(output) = self.outputs.get_mut(slot).and_then(Option::as_mut) {
            output.failed = Some(error);
            output.refused += 1;
            output.desc.owner.request();
        }
        self.said.push(Said::Refused { output: id, error });
    }

    /// Notes the words `words` tried for the output at `slot`, `interrupted` or not: not posted
    /// again of themselves. The shape key is hashed only when its words change.
    fn note_tried(&mut self, slot: usize, words: [u64; SHAPE_WORDS], interrupted: bool) {
        let Some(output) = self.outputs.get_mut(slot).and_then(Option::as_mut) else {
            return;
        };
        if output.tried.is_none_or(|tried| tried.words != words) {
            output.shape_key = Some(shape_key(&words));
            #[cfg(test)]
            {
                self.shape_hashes += 1;
            }
        }
        output.tried = Some(Tried { words, interrupted });
    }

    /// Posts the demands waiting — no compilation of their own in flight, their retry due — by
    /// priority, then by the age of their wait, never by their place,
    /// sorted once, until one is refused for the cases of the module or the reserve of the jobs:
    /// those still due then wait for what that refusal asks.
    fn post_waiting(&mut self, poster: &mut dyn CompilePoster, report: &mut ServeReport) {
        if self.wait_for_end {
            return;
        }
        let now = self.now_ns;
        // The list of the last point of service, its room kept.
        let mut due = core::mem::take(&mut self.due);
        due.clear();
        due.extend(
            self.outputs
                .iter()
                .enumerate()
                .filter_map(|(slot, output)| {
                    let output = output.as_ref()?;
                    let waiting = output.waiting?;
                    let ready = waiting.retry_at_ns.is_none_or(|at| at <= now);
                    (output.in_flight.is_none() && ready).then_some((
                        rank(waiting.priority),
                        waiting.since_ns,
                        slot,
                    ))
                }),
        );
        due.sort_unstable();
        for &(_, _, slot) in &due {
            let Some(refusal) = self.post(slot, poster, report) else {
                continue;
            };
            if refusal != Refusal::Final {
                self.hold_due(refusal);
                break;
            }
        }
        self.due = due;
    }

    /// Every demand still due waits after a refusal of the kind `refusal` of a post: for the next
    /// end of a work of the module when it holds one in flight — of an output open or closed —
    /// and every case is taken, past `render_graph.compile.retry_after_ms` otherwise.
    fn hold_due(&mut self, refusal: Refusal) {
        let now = self.now_ns;
        let in_flight = !self.orphans.is_empty()
            || self
                .outputs
                .iter()
                .flatten()
                .any(|output| output.in_flight.is_some());
        let for_an_end = refusal == Refusal::Busy && in_flight;
        self.wait_for_end = for_an_end;
        let retry_at = (!for_an_end).then(|| now.saturating_add(self.settings.retry_after_ns));
        for output in self.outputs.iter_mut().flatten() {
            if output.in_flight.is_some() {
                continue;
            }
            let Some(waiting) = output.waiting.as_mut() else {
                continue;
            };
            if waiting.retry_at_ns.is_some_and(|at| at > now) {
                continue;
            }
            waiting.retry_at_ns = retry_at;
        }
    }

    /// Posts the compilation of the output at `slot`, its demand read again from the output now:
    /// the copy of its declarations, what the compilation reads, a source of the footprints on the
    /// device of the output. `None` when posted, when no demand waits, or when the device ended (a
    /// refusal of the compilation, said); the kind of a refusal of the post otherwise — its code
    /// kept for the status, the work dropped by the host, the form in place kept.
    fn post(
        &mut self,
        slot: usize,
        poster: &mut dyn CompilePoster,
        report: &mut ServeReport,
    ) -> Option<Refusal> {
        let output = self.outputs.get(slot).and_then(Option::as_ref)?;
        let priority = output.waiting?.priority;
        let demand = self.demand_of(output);
        let id = id_at(&self.generations, slot);
        let Some(device) = output.desc.access.enter() else {
            // A device that ended refuses before any post: the form in place stays.
            if let Some(output) = self.outputs.get_mut(slot).and_then(Option::as_mut) {
                output.waiting = None;
            }
            self.refuse(slot, id, RenderGraphError::DeviceEnded, report);
            self.note_tried(slot, demand.words, false);
            return None;
        };
        let profile = device.capabilities().profile();
        let input = CompileInput {
            api: profile.column,
            order: self.settings.order,
            cuts: demand.cuts,
            alias: self.settings.alias,
            arena: demand.scope,
            capacity: demand.capacity,
            images_in_flight: output.desc.images_in_flight,
            regions: device.upload_ring().regions(),
            budget_bytes: profile.memory.budget_bytes,
            warn_permille: self.settings.warn_permille,
            limit_passes: self.settings.limit_passes,
            limit_resources: self.settings.limit_resources,
            max_units: self.max_units,
            block_align: u64::from(profile.limits.upload_align_bytes),
        };
        drop(device);
        let work = Box::new(CompileWork::new(
            Arc::clone(&output.sets),
            CompileOrder {
                input,
                footprints: (self.footprints)(&output.desc.access),
                words: demand.words,
                capacity: demand.capacity,
                scope: demand.scope,
                priority,
                clock: self.clock,
            },
        ));
        let traits = work.traits();
        let posted = poster.post(work, traits);
        let now = self.now_ns;
        let output = self.outputs.get_mut(slot).and_then(Option::as_mut)?;
        let error = match posted {
            Ok(ticket) => {
                output.in_flight = Some(InFlight {
                    ticket,
                    words: demand.words,
                    priority,
                    posted_ns: now,
                    cancel_tried: false,
                    cancel_asked: false,
                });
                output.waiting = None;
                output.last_refused = None;
                output.flights.posted += 1;
                report.posted += 1;
                return None;
            }
            Err(error) => error,
        };
        output.last_refused = Some(error.code);
        // A demand counts its refusal once, whatever its kind.
        if let Some(waiting) = output.waiting.as_mut()
            && !waiting.refused
        {
            waiting.refused = true;
            output.flights.refused_to_post += 1;
        }
        let refusal = if error.code == t3dd_module::codes::BACKGROUND_BUSY {
            Refusal::Busy
        } else if error.code == t3dd_tasks::codes::JOB_TABLE_FULL {
            Refusal::TableFull
        } else {
            // `task.stopping`, `task.owner_revoked`, and what cannot come
            // (`task.blocking_without_worker`): never asked again, the form kept.
            Refusal::Final
        };
        if refusal == Refusal::Final {
            // Its words are not posted again of themselves: only a contribution deposited, or
            // other words, ask again.
            output.waiting = None;
            self.note_tried(slot, demand.words, true);
            self.say_no_form(slot);
        }
        Some(refusal)
    }

    /// The end of the compilation of `ticket`, at node S3 before the point of service that
    /// follows: finished, its form made, bound and given the code of the
    /// contributions deposited meanwhile with the same declarations, its graph ready for the
    /// owner; refused, the refusal said; a form or a refusal let go, counted stale, when the shape
    /// went back to the form in place meanwhile; cancelled by the module, nothing; cancelled by
    /// the command, interrupted, or finished without its form, its words not posted again of
    /// themselves. The form in place
    /// stays on every refusal. An end of an output closed meanwhile is let go.
    pub fn compile_ended(
        &mut self,
        ticket: BackgroundTicket,
        end: CompileEnd,
        compiler: &GraphCompiler,
        now_ns: u64,
    ) -> ServeReport {
        self.now_ns = now_ns;
        let mut report = ServeReport::default();
        let Some((slot, flight)) = self.take_flight(ticket) else {
            return report;
        };
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        let end = self.faults.end(end);
        let work = match end {
            CompileEnd::Finished(work) => work,
            other => {
                self.ended_without_form(slot, flight, matches!(other, CompileEnd::Cancelled(_)));
                return report;
            }
        };
        let id = id_at(&self.generations, slot);
        let result = work.into_result();
        let Some(made) = result.form else {
            // The scheduler cancelled its task before its step, the flag of its case down: it
            // compiled nothing.
            self.ended_without_form(slot, flight, false);
            return report;
        };
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        let made = self
            .faults
            .refused
            .map_or(made, |code| Err(RenderGraphError::Refused { code }));
        // The shape went back to the form in place during the flight: what arrives — a form or
        // its refusal — answers words no one asks any more; let go, counted, its words not noted.
        let stale = self
            .outputs
            .get(slot)
            .and_then(Option::as_ref)
            .is_some_and(|output| {
                !output.holds_form_for(result.words)
                    && output.holds_form_for(self.demand_of(output).words)
            });
        if let Some(output) = self.outputs.get_mut(slot).and_then(Option::as_mut) {
            output.flights.last_ns = result.took_ns;
            output.flights.stale += u64::from(stale);
        }
        if stale {
            return report;
        }
        match made {
            Ok(form) => {
                self.arrive(
                    slot,
                    form,
                    (result.words, result.capacity, result.scope),
                    compiler,
                    &mut report,
                );
                self.note_tried(slot, result.words, false);
            }
            Err(error) => {
                self.refuse(slot, id, error, &mut report);
                self.note_tried(slot, result.words, false);
            }
        }
        report
    }

    /// Lets go the compilation of `ticket`, ended `end` without a board of the outputs to make
    /// its form with: finished with a form or its refusal, counted let go, the time it took kept,
    /// its demand posted again at the first point of service that has one; cancelled,
    /// interrupted, or finished without its form, as `compile_ended` does. The service is asked.
    pub(crate) fn let_go_compilation(&mut self, ticket: BackgroundTicket, end: CompileEnd) {
        ask_service(&self.service);
        let Some((slot, flight)) = self.take_flight(ticket) else {
            return;
        };
        let cancelled = match end {
            CompileEnd::Finished(work) => {
                let result = work.into_result();
                if result.form.is_some() {
                    if let Some(output) = self.outputs.get_mut(slot).and_then(Option::as_mut) {
                        output.flights.let_go += 1;
                        output.flights.last_ns = result.took_ns;
                    }
                    return;
                }
                false
            }
            CompileEnd::Interrupted => false,
            CompileEnd::Cancelled(_) => true,
        };
        self.ended_without_form(slot, flight, cancelled);
    }

    /// Takes back the compilation of `ticket` from its output: the output and the flight. One of
    /// the works of the module ended, so a case is free; `None` for an output closed meanwhile,
    /// whose work no longer holds a case.
    fn take_flight(&mut self, ticket: BackgroundTicket) -> Option<(usize, InFlight)> {
        self.wait_for_end = false;
        let Some(slot) = self.flight_of(ticket) else {
            if let Some(orphan) = self.orphans.iter().position(|(held, _)| *held == ticket) {
                self.orphans.swap_remove(orphan);
            }
            return None;
        };
        let flight = self
            .outputs
            .get_mut(slot)
            .and_then(Option::as_mut)
            .and_then(|output| output.in_flight.take())?;
        Some((slot, flight))
    }

    /// The compilation `flight` of the output at `slot` ended without a form to put in place,
    /// `cancelled` or interrupted: counted. Cancelled by the module, a newer demand is posted at
    /// the point of service that follows; by the command, or interrupted, its words are not posted
    /// again of themselves.
    fn ended_without_form(&mut self, slot: usize, flight: InFlight, cancelled: bool) {
        if let Some(output) = self.outputs.get_mut(slot).and_then(Option::as_mut) {
            if cancelled {
                output.flights.cancelled += 1;
            } else {
                output.flights.interrupted += 1;
            }
        }
        if !(cancelled && flight.cancel_asked) {
            self.note_tried(slot, flight.words, true);
            self.say_no_form(slot);
        } else if let Some(output) = self.outputs.get(slot).and_then(Option::as_ref)
            && output.failed.is_some()
        {
            // Its owner waited for that compilation: a refusal before it stands again.
            output.desc.owner.request();
        }
    }

    /// Says to the owner of the output at `slot`, and by the events, that its compilation gave no
    /// form and is not posted again of itself: without a form in place, nothing would draw and
    /// nothing would say it. Not said while a window of loading starts it again.
    fn say_no_form(&mut self, slot: usize) {
        if self.shapes.would_restart(slot) {
            if let Some(output) = self.outputs.get_mut(slot).and_then(Option::as_mut) {
                output.cut_unsaid = true;
            }
            return;
        }
        let id = id_at(&self.generations, slot);
        let error = RenderGraphError::Refused {
            code: crate::codes::COMPILE_INTERRUPTED,
        };
        if let Some(output) = self.outputs.get_mut(slot).and_then(Option::as_mut) {
            output.cut_unsaid = false;
            output.failed = Some(error);
            output.desc.owner.request();
            self.said.push(Said::Refused { output: id, error });
        }
    }

    /// The output whose compilation in flight is `ticket`.
    fn flight_of(&self, ticket: BackgroundTicket) -> Option<usize> {
        self.outputs.iter().position(|output| {
            output
                .as_ref()
                .and_then(|output| output.in_flight)
                .is_some_and(|flight| flight.ticket == ticket)
        })
    }

    /// The form `form`, compiled for the words, capacity and scope `shape`, comes into place on
    /// the output at `slot`: given first the code of the contributions deposited during its
    /// flight with the same declarations, then made, bound, its graph ready.
    fn arrive(
        &mut self,
        slot: usize,
        mut form: CompiledRenderGraph,
        shape: ([u64; SHAPE_WORDS], [u32; t3dd_gpu::EXTENT_AXES], ArenaScope),
        compiler: &GraphCompiler,
        report: &mut ServeReport,
    ) {
        let Some(output) = self.outputs.get(slot).and_then(Option::as_ref) else {
            return;
        };
        let (words, capacity, scope) = shape;
        // The code before the post never comes into place over a code deposited since.
        if output.content == words[CONTENT_WORD] {
            form.take_records(&output.sets);
        }
        let id = id_at(&self.generations, slot);
        match self.install(slot, form, (words, capacity, scope), compiler) {
            Ok(arena_made) => {
                report.compiled += 1;
                report.arenas += u32::from(arena_made);
                if let Some(output) = self.outputs.get_mut(slot).and_then(Option::as_mut) {
                    output.compiled += 1;
                    if let Some(image) = output.image() {
                        let group = output.desc.access.group();
                        self.shapes.placed(slot, group, image.form().pipelines());
                    }
                    let passes = output.image().map_or(0, |image| image.form().passes.len());
                    self.said.push(Said::Compiled {
                        output: id,
                        passes: t3dd_base::saturated_u32(passes),
                    });
                }
            }
            Err(error) => self.refuse(slot, id, error, report),
        }
    }

    /// Binds the form in place of the output at `slot` again, on the arena of its device made
    /// anew by another output or by a trim: its objects made again on
    /// the new heaps, nothing compiled; given at once, `with_code`, the code of its contributions
    /// deposited again. Whether it was bound again: refused, said and counted, the form in place
    /// stays as it was.
    fn rebind(
        &mut self,
        slot: usize,
        compiler: &GraphCompiler,
        with_code: bool,
        report: &mut ServeReport,
    ) -> bool {
        let Some(output) = self.outputs.get(slot).and_then(Option::as_ref) else {
            return false;
        };
        let Some(held) = output.forms.latest() else {
            return false;
        };
        // The image in place stays shared with the graph that runs: its form is copied.
        let mut form = held.image.form().clone();
        let code_taken = with_code && form.take_records(&output.sets);
        let shape = (held.words, held.capacity, held.scope);
        let id = id_at(&self.generations, slot);
        match self.install(slot, form, shape, compiler) {
            Ok(arena_made) => {
                report.rebound += 1;
                report.arenas += u32::from(arena_made);
                report.codes_taken += u32::from(code_taken);
                true
            }
            Err(error) => {
                self.refuse(slot, id, error, report);
                false
            }
        }
    }

    /// Gives the form in place of the output at `slot` the code of the passes of its
    /// contributions, deposited again with the same declarations: a new image of the same form —
    /// its objects, its placement, its bound tables kept, nothing compiled, nothing made — whose
    /// graph its owner takes as any other. Its kept tapes start empty: a tape the old code
    /// recorded is never taken back by the new one; each pass records once.
    ///
    /// `false` when every pass already holds the code deposited, or without `with_code` — a code
    /// rejected is never taken again of itself —: nothing made then, but the image again when
    /// `resized`, for its ring of times of another size.
    ///
    /// # Errors
    ///
    /// What the card or the scheduler refused, by its code: the image in place stays.
    fn take_code(
        &mut self,
        slot: usize,
        compiler: &GraphCompiler,
        with_code: bool,
        resized: bool,
    ) -> Result<bool, RenderGraphError> {
        let output = self
            .outputs
            .get(slot)
            .and_then(Option::as_ref)
            .ok_or(RenderGraphError::UnknownOutput)?;
        let old = output
            .forms
            .latest()
            .ok_or(RenderGraphError::UnknownOutput)?;
        let coded = with_code
            .then(|| old.image.form().with_records(&output.sets))
            .flatten();
        let taken = coded.is_some();
        let Some(form) = coded.or_else(|| resized.then(|| old.image.form().clone())) else {
            return Ok(false);
        };
        let takes_over = old.image.still_taking_over();
        let (held, graph) = self.image_again(slot, compiler, Forms::latest, form, takes_over)?;
        let output = self
            .outputs
            .get_mut(slot)
            .and_then(Option::as_mut)
            .ok_or(RenderGraphError::UnknownOutput)?;
        output.offer(held, graph);
        Ok(taken)
    }

    /// Another image of the form `of` picks among those of the output at `slot`, and its graph:
    /// `form`, its passes and the code they hold, on the same objects, the same binding and the
    /// same heaps, taken over again when `takes_over`; its kept tapes empty, nothing compiled.
    ///
    /// # Errors
    ///
    /// What the card or the scheduler refused, by its code: nothing changed.
    fn image_again(
        &mut self,
        slot: usize,
        compiler: &GraphCompiler,
        of: impl Fn(&Forms) -> Option<&HeldForm>,
        form: CompiledRenderGraph,
        takes_over: bool,
    ) -> Result<(HeldForm, BoundGraph), RenderGraphError> {
        self.last_form += 1;
        let number = self.last_form;
        let output = self
            .outputs
            .get(slot)
            .and_then(Option::as_ref)
            .ok_or(RenderGraphError::UnknownOutput)?;
        let old = of(&output.forms).ok_or(RenderGraphError::UnknownOutput)?;
        let claims = self
            .arena(&output.desc)
            .map(|arena| Arc::clone(&arena.claims))
            .ok_or(RenderGraphError::DeviceEnded)?;
        let slot = tapes_of(output, &form)?;
        let image = self.image_of(
            output,
            FormParts {
                number,
                form,
                bound: old.image.bound().clone(),
                slot,
                claims,
                neutral: old.image.neutral(),
                neutral_filled: old.image.neutral_filled(),
                takes_over,
            },
        );
        let graph = image_graph(compiler, &image, output.hooks.as_ref(), self.module)
            .map_err(|code| RenderGraphError::Refused { code })?;
        let held = HeldForm {
            unused: vec![UnusedWatch::NotRecorded; image.form().passes.len()],
            image,
            made: Arc::clone(&old.made),
            heaps: Arc::clone(&old.heaps),
            words: old.words,
            capacity: old.capacity,
            scope: old.scope,
            generation: old.generation,
            restored: false,
            rejected: false,
            watched: output.watched_anew(),
        };
        Ok((held, graph))
    }

    /// The image of `output` of the form and objects `parts`, with the settings of the module.
    fn image_of(&self, output: &Output, parts: FormParts) -> Arc<OutputImage> {
        OutputImage::new(OutputImageParts {
            number: parts.number,
            outcome: output.outcome.clone(),
            form: parts.form,
            bound: parts.bound,
            access: output.desc.access.clone(),
            slot: parts.slot,
            claims: parts.claims,
            extent: output.extent.clone(),
            images_in_flight: output.desc.images_in_flight,
            neutral: parts.neutral,
            neutral_filled: parts.neutral_filled,
            switches: self.settings.switches,
            service: Arc::clone(&self.service),
            switched_off: &output.switched_off,
            timing: self.settings.timing,
            timing_images: self.timing_images(),
            takes_over: parts.takes_over,
        })
    }

    /// Forgets the arena of each device that ended, its gate closed: nothing is given back to a
    /// card that is gone, and a device opened again under its number finds none of its heaps.
    fn forget_dead_arenas(&mut self) {
        self.arenas.retain(|arena| arena.access.enter().is_some());
    }

    /// The arena of the device of `access`, made the first time.
    fn arena_of(&mut self, access: &ImageAccess) -> &mut DeviceArena {
        let group = access.group();
        let held = |arena: &DeviceArena| arena.access.same_gate(access);
        let at = match self.arenas.iter().position(held) {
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

    /// Makes the objects of the card `form` asks for the output at `slot`, compiled for the words,
    /// capacity and scope `shape`, binds it and makes the graph of its image (§3.7, steps 1 to 4,
    /// and step 12 by `compiler`): whether the arena of its device was made anew. On any refusal,
    /// what this call made is given back and the form in place stays.
    fn install(
        &mut self,
        slot: usize,
        form: CompiledRenderGraph,
        (words, capacity, scope): ([u64; SHAPE_WORDS], [u32; t3dd_gpu::EXTENT_AXES], ArenaScope),
        compiler: &GraphCompiler,
    ) -> Result<bool, RenderGraphError> {
        let Some(output) = self.outputs.get(slot).and_then(Option::as_ref) else {
            return Err(RenderGraphError::UnknownOutput);
        };
        let access = output.desc.access.clone();
        let device = access.enter().ok_or(RenderGraphError::DeviceEnded)?;
        let own = output
            .forms
            .latest()
            .map(|held| Arc::clone(&held.heaps))
            .unwrap_or_default();
        let cases = usize::try_from(form.arena_cases).unwrap_or(1);
        let account = self.account;
        let neutral_buffer_bytes = self.settings.neutral_buffer_bytes;
        // The heaps the form is placed in: the arena of the device, or one arena per region of the
        // upload ring for the output, each grown only when the form needs more than it holds.
        let arena = self.arena_of(&access);
        let (neutral, neutral_filled) = arena.neutral(&device, account, neutral_buffer_bytes)?;
        let (heaps, fresh_own, arena_made) = match scope {
            ArenaScope::Device => {
                let made = match grown(&device, &arena.heaps, &form, true, account)? {
                    Some(heaps) => {
                        arena.replace_heaps(heaps);
                        true
                    }
                    None => false,
                };
                (Arc::new(vec![arena.heaps]), false, made)
            }
            ArenaScope::Image => match grown_cases(&device, &own, cases, &form, account)? {
                Some(heaps) => (Arc::new(heaps), true, false),
                None => (own, false, false),
            },
        };
        let (claims, generation) = (Arc::clone(&arena.claims), arena.generation);
        let mut made = Made::default();
        let built = self
            .build(&device, &form, &heaps, neutral, &mut made)
            .and_then(|bound| {
                let output = self
                    .outputs
                    .get(slot)
                    .and_then(Option::as_ref)
                    .ok_or(RenderGraphError::UnknownOutput)?;
                Ok((bound, tapes_of(output, &form)?))
            });
        let (bound, tapes) = match built {
            Ok(built) => built,
            Err(error) => {
                undo(&device, made, fresh_own.then(|| &*heaps));
                return Err(error);
            }
        };
        drop(device);
        self.last_form += 1;
        let number = self.last_form;
        let Some(output) = self.outputs.get(slot).and_then(Option::as_ref) else {
            return Err(RenderGraphError::UnknownOutput);
        };
        let image = self.image_of(
            output,
            FormParts {
                number,
                form,
                bound,
                slot: tapes,
                claims,
                neutral,
                neutral_filled,
                // Its own heaps kept from the form before: each transient takes their bytes over.
                takes_over: scope == ArenaScope::Image && !fresh_own && !heaps.is_empty(),
            },
        );
        let graph = match image_graph(compiler, &image, output.hooks.as_ref(), self.module) {
            Ok(graph) => graph,
            Err(code) => {
                if let Some(device) = access.enter().as_deref() {
                    undo(device, made, fresh_own.then(|| &*heaps));
                }
                return Err(RenderGraphError::Refused { code });
            }
        };
        let passes = image.form().passes.len();
        let Some(output) = self.outputs.get_mut(slot).and_then(Option::as_mut) else {
            return Err(RenderGraphError::UnknownOutput);
        };
        output.cut_unsaid = false;
        output.failed = None;
        // The wait of a capacity too large begins again from a form of another capacity only: a
        // form bound again, or of the same capacity, keeps it, so that steady changes never keep
        // the memory from going back.
        if output.capacity() != capacity {
            output.oversized_since = None;
        }
        output.rebound = generation;
        let held = HeldForm {
            image,
            made: Arc::new(made),
            // The heaps of the device are its arena's, never the form's.
            heaps: if scope == ArenaScope::Image {
                heaps
            } else {
                Arc::default()
            },
            words,
            capacity,
            scope,
            generation,
            restored: false,
            rejected: false,
            watched: output.watched_anew(),
            unused: vec![UnusedWatch::NotRecorded; passes],
        };
        output.offer(held, graph);
        Ok(arena_made)
    }

    /// The objects of `form` made on `device` in `heaps`, noted in `made`, then the form bound to
    /// them. Nothing is submitted: the engine serves its modules on a thread of the image, which is
    /// refused it, and the first image of the form lays its textures out (R1.55).
    fn build(
        &self,
        device: &GpuDevice,
        form: &CompiledRenderGraph,
        heaps: &[Heaps],
        neutral: NeutralObjects,
        made: &mut Made,
    ) -> Result<crate::bind::BoundForm, RenderGraphError> {
        let objects = self.objects(device, form, heaps, neutral, made)?;
        let bound = bind(form, &objects)?;
        if let Some(place) = device.declared_place() {
            bound.check_declared(form, place)?;
        }
        Ok(bound)
    }

    /// The objects of the card of every resource of `form`, by rank, each noted in `made`; a
    /// transient once per set of `heaps` (one per region of the upload ring for an arena per
    /// image, one for the arena of the device), at its offset in each. The neutral texture of
    /// `neutral` holds the place of a current import until an image writes its texture there.
    fn objects(
        &self,
        device: &GpuDevice,
        form: &CompiledRenderGraph,
        heaps: &[Heaps],
        neutral: NeutralObjects,
        made: &mut Made,
    ) -> Result<Vec<Vec<CardObject>>, RenderGraphError> {
        let mut objects: Vec<Vec<CardObject>> = Vec::with_capacity(form.resources.len());
        let name = resource_name()?;
        let make = |shape, at, made: &mut Made| {
            make_one(
                device,
                shape,
                at,
                (self.account, name),
                neutral.texture_index,
                made,
            )
            .map_err(refused)
        };
        // The layers of a history, made with its layer before, given to its layer now.
        let mut history: Option<Vec<CardObject>> = None;
        let import = |texture, usage, made: &mut Made| {
            let named = ViewResource::Texture(texture);
            index_of_import(device, named, usage, neutral.texture_index, made)
                .map(|index| CardObject::Texture { texture, index })
                .map_err(refused)
        };
        // The bytes of an imported buffer are unknown to the graph: its range is the whole buffer,
        // as the card reads it.
        let import_buffer = |buffer, usage, made: &mut Made| {
            let named = ViewResource::Buffer(buffer);
            index_of_import(device, named, usage, neutral.buffer_index, made)
                .map(|index| CardObject::Buffer {
                    buffer,
                    index,
                    bytes: u64::MAX,
                })
                .map_err(refused)
        };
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
                    vec![import(*texture, resource.usage, made)?]
                }
                (ResourceOrigin::ImportedTexture(ImportedTexture::Varying(textures)), _) => {
                    textures
                        .iter()
                        .map(|texture| import(*texture, resource.usage, made))
                        .collect::<Result<_, _>>()?
                }
                (ResourceOrigin::ImportedTexture(ImportedTexture::Current(_)), _) => {
                    vec![CardObject::Current {
                        blank: neutral.texture,
                        index: neutral.texture_index,
                    }]
                }
                (ResourceOrigin::ImportedBuffer(ImportedBuffer::Fixed { buffer, .. }), _) => {
                    vec![import_buffer(*buffer, resource.usage, made)?]
                }
                (ResourceOrigin::ImportedBuffer(ImportedBuffer::Varying(buffers)), _) => buffers
                    .iter()
                    .map(|buffer| import_buffer(*buffer, resource.usage, made))
                    .collect::<Result<_, _>>()?,
                (ResourceOrigin::HistoryPrevious(_, layers), _) => {
                    // Shaped as the layer of this image, declared right after it.
                    let shape = form.shape(rank + 1);
                    let list = (0..*layers)
                        .map(|_| make(shape, None, made))
                        .collect::<Result<Vec<_>, _>>()?;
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
                    .map(|place| make(shape, Some(place), made))
                    .collect::<Result<Vec<_>, _>>()?,
                (ResourceOrigin::Texture(_) | ResourceOrigin::Buffer(_), _) => {
                    vec![make(shape, None, made)?]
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
        for mut output in self.outputs.iter_mut().filter_map(Option::take) {
            output.let_all_go();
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
/// content undefined until the head of an image fills them (`fill_neutral`).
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

/// Fixed (structure): the neutral objects a device has: a texture and a buffer.
pub(crate) const NEUTRAL_ACCESSES: usize = 2;

/// What the tape that fills the neutral objects `objects` declares: both written by a copy.
pub(crate) fn neutral_accesses(
    objects: &NeutralObjects,
) -> [t3dd_gpu::DeclaredAccess; NEUTRAL_ACCESSES] {
    [
        DeviceObject::Texture(objects.texture),
        DeviceObject::Buffer(objects.buffer),
    ]
    .map(|resource| t3dd_gpu::DeclaredAccess {
        resource,
        stages: StageMask::COPY,
        accesses: AccessMask::COPY_WRITE,
        writes: true,
    })
}

/// Records in `recorder`, at the head of an image, what gives the neutral objects `objects` their
/// value, with the changes of layout of an API that has them (`layouts`): the wait for the images
/// before, whose head may have filled them and whose shaders may read them; the texture from a
/// content undefined to the destination of a copy, the copy, then the layout of a read the shaders
/// wait for; the buffer filled with zeros, the same wait. No allocation but in the upload ring.
pub(crate) fn fill_neutral(
    recorder: &mut t3dd_gpu::PassRecorder<'_>,
    objects: &NeutralObjects,
    layouts: bool,
) -> Result<(), t3dd_gpu::GpuError> {
    /// The stages of the passes that read a neutral object.
    const READERS: StageMask = crate::declare::ReadStage::Any.stages();
    let texture = objects.texture;
    let layout = |from, to| SyncCut::Layout {
        texture,
        range: t3dd_gpu::SubresourceRange::FIRST_LEVEL,
        from,
        to,
    };
    let before = SyncCut::Stages {
        before: READERS.with(StageMask::COPY),
        after: StageMask::COPY,
        before_access: AccessMask::SHADER_READ.with(AccessMask::COPY_WRITE),
        after_access: AccessMask::COPY_WRITE,
    };
    if layouts {
        recorder.cuts(&[before, layout(Layout::Undefined, Layout::CopyDestination)]);
    } else {
        recorder.cuts(&[before]);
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
        after: READERS,
        before_access: AccessMask::COPY_WRITE,
        after_access: AccessMask::SHADER_READ,
    };
    if layouts {
        recorder.cuts(&[read, layout(Layout::CopyDestination, Layout::ShaderRead)]);
    } else {
        recorder.cuts(&[read]);
    }
    Ok(())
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

/// Opens every region of the upload ring of `device` whose image ended: a region already open
/// stays, one whose image has not ended waits. At a point of service. The module does it for the
/// forms that hold image blocks; the owner of passes that write in the ring themselves
/// (`PassRecorder::upload`) does it at a point of service after each of its images.
pub fn open_upload_regions(device: &GpuDevice) {
    for region in 0..device.upload_ring().regions() {
        let _ = device.begin_upload_region(region);
    }
}

/// What the point of service already said of the images of one form.
#[derive(Debug, Clone, Copy, Default)]
struct Watched {
    /// The passes skipped already said.
    skipped: u64,
    /// The passes at fault already said.
    faults: u64,
    /// Whether a lost import was said.
    lost: bool,
    /// The last of its passes at fault, and why.
    fault: Option<PassFault>,
}

/// Notes what the images of `image`, a form of the output `id`, did since `watched`: the passes
/// skipped, those at fault and why, in `last_fault`, an import lost.
fn watch_image(
    notes: &ImageNotes,
    watched: &mut Watched,
    last_fault: &mut Option<PassFault>,
    id: RenderOutputId,
    said: &mut Vec<Said>,
) {
    // A pass that waits for the texture of its owner is skipped without a word.
    let skipped = notes
        .counts
        .skipped
        .load(Ordering::Relaxed)
        .saturating_sub(notes.counts.skipped_absent.load(Ordering::Relaxed));
    let faults = notes.counts.faults.load(Ordering::Relaxed);
    if skipped > watched.skipped || faults > watched.faults {
        said.push(Said::Skipped {
            output: id,
            passes: skipped.saturating_sub(watched.skipped),
            faults: faults.saturating_sub(watched.faults),
        });
    }
    if let Some(fault) = notes.take_fault() {
        watched.fault = Some(fault);
        *last_fault = Some(fault);
    }
    let lost = notes.counts.imports_lost.load(Ordering::Relaxed);
    if lost > 0 && !watched.lost {
        said.push(Said::ImportLost {
            output: id,
            imports: lost,
        });
    }
    *watched = Watched {
        skipped,
        faults,
        lost: lost > 0,
        fault: watched.fault,
    };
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

/// The content word of the contributions `held` was compiled from.
fn held_content(held: &HeldForm) -> u64 {
    held.words[CONTENT_WORD]
}

/// The case of the tapes of `form` for `output`, which says how each of its images ended into the
/// outcome of the output, as the cases of its other forms do.
fn tapes_of(
    output: &Output,
    form: &CompiledRenderGraph,
) -> Result<t3dd_gpu::ImageTapesSlot, RenderGraphError> {
    t3dd_gpu::ImageTapesSlot::reporting(
        &output.desc.access,
        form.kept_places(),
        output.outcome.tapes(),
    )
    .map_err(refused)
}

/// Gives back the objects `made` on `device`, the last made first.
fn give_back_objects(device: &GpuDevice, made: Made) {
    for object in made.objects.into_iter().rev() {
        let _ = device.destroy(object);
    }
}

/// Fixed (format): the name every resource the graph makes carries on the card.
const RESOURCE_NAME: &str = "render_graph.resource";

/// The name of the resources of the graph, interned.
fn resource_name() -> Result<NameId, RenderGraphError> {
    t3dd_collections::intern(RESOURCE_NAME).map_err(refused)
}

/// What makes the source of the footprints of one compilation, on the gate of the device of its
/// output.
pub type FootprintsOf =
    Box<dyn Fn(&ImageAccess) -> Box<dyn FootprintSource + Send + Sync> + Send + Sync>;

/// The sources that ask the device of each output, for resources the graph makes under `account`.
///
/// # Errors
///
/// The refusal of the interner, for the name of the resources.
pub(crate) fn device_footprints(account: MemoryAccount) -> Result<FootprintsOf, RenderGraphError> {
    let name = resource_name()?;
    Ok(Box::new(move |access| {
        Box::new(DeviceFootprints {
            access: access.clone(),
            account,
            name,
        })
    }))
}

/// The footprints of the resources of one form, asked of the device of its output by its
/// compilation, off the image: one question to the driver per resource, no object made. The gate
/// of the device is held for the time of a question only, so that a device that closes never waits
/// for a whole compilation.
pub(crate) struct DeviceFootprints {
    access: ImageAccess,
    account: MemoryAccount,
    name: NameId,
}

impl FootprintSource for DeviceFootprints {
    fn footprint(&self, shape: &ResourceShape) -> Result<Footprint, RenderGraphError> {
        let desc = CardDesc::of(shape, self.account, self.name);
        #[cfg(test)]
        DESCRIBED.with(|described| described.borrow_mut().asked.push(desc));
        let device = self.access.enter().ok_or(RenderGraphError::DeviceEnded)?;
        device.footprint(desc.as_resource()).map_err(refused)
    }
}

/// The description of a resource of the graph: the one its footprint is asked for, and the one it
/// is created by. Written once (`CardDesc::of`): another description at the question would give a
/// place too small, and two resources would share bytes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum CardDesc {
    Texture(TextureDesc),
    Buffer(BufferDesc),
}

impl CardDesc {
    /// The description of the resource of `shape`, under `account` and `name`.
    fn of(shape: &ResourceShape, account: MemoryAccount, name: NameId) -> Self {
        match *shape {
            ResourceShape::Texture {
                extent: [width, height],
                mips,
                layers,
                samples,
                format,
                usage,
            } => Self::Texture(TextureDesc {
                width,
                height,
                mips,
                layers,
                samples,
                format,
                usage,
                kind: MemoryKind::Device,
                account,
                name,
            }),
            ResourceShape::Buffer { bytes } => Self::Buffer(BufferDesc {
                bytes,
                kind: MemoryKind::Device,
                usage: BufferUsage::SHADER_READ
                    .with(BufferUsage::SHADER_WRITE)
                    .with(BufferUsage::COPY_SOURCE)
                    .with(BufferUsage::COPY_DESTINATION)
                    .with(BufferUsage::INDIRECT),
                account,
                name,
            }),
        }
    }

    /// The description as a footprint is asked for.
    const fn as_resource(&self) -> ResourceDesc<'_> {
        match self {
            Self::Texture(desc) => ResourceDesc::Texture(desc),
            Self::Buffer(desc) => ResourceDesc::Buffer(desc),
        }
    }
}

/// For the tests: the descriptions asked for their footprint and those created, in their order.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct Described {
    pub(crate) asked: Vec<CardDesc>,
    pub(crate) created: Vec<CardDesc>,
}

#[cfg(test)]
thread_local! {
    /// For the tests: what this thread described to a device.
    pub(crate) static DESCRIBED: core::cell::RefCell<Described> = core::cell::RefCell::default();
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

/// The index the shaders name `resource` by, for its uses `usage`: the one of its view, made and
/// noted, writable when a shader writes it. A resource no shader reads or writes (a depth only
/// tested, a target only drawn into or copied, the arguments of indirect commands) has no view,
/// which an API refuses without a use of the shaders: its index is `unread`, the one of the
/// neutral object of its kind, as for a current import.
fn index_for_shaders(
    device: &GpuDevice,
    resource: ViewResource,
    usage: TextureUsage,
    unread: BindIndex,
    made: &mut Made,
) -> Result<BindIndex, t3dd_gpu::GpuError> {
    let writable = usage.contains(TextureUsage::SHADER_WRITE);
    if writable || usage.contains(TextureUsage::SHADER_READ) {
        noted_view(device, resource, writable, made)
    } else {
        Ok(unread)
    }
}

/// The index of `index_for_shaders` for an import, which others made: the card is asked first what
/// that index alone would not ask. A view that writes asks the use of a write only: an import read
/// too is asked by a view that reads, given back at once. An import without a view is asked
/// whether it is there; one that awaits its residency is taken (the card skips what names it).
fn index_of_import(
    device: &GpuDevice,
    resource: ViewResource,
    usage: TextureUsage,
    unread: BindIndex,
    made: &mut Made,
) -> Result<BindIndex, t3dd_gpu::GpuError> {
    let reads = usage.contains(TextureUsage::SHADER_READ);
    let writes = usage.contains(TextureUsage::SHADER_WRITE);
    if reads && writes {
        let asked = device.create_view(&ViewDesc {
            resource,
            writable: false,
        })?;
        let asked = DeviceObject::View(asked);
        if device.destroy(asked).is_err() {
            // No room to retire it now: it goes with the form.
            made.objects.push(asked);
        }
    } else if !reads && !writes {
        still_there(device, resource)?;
    }
    index_for_shaders(device, resource, usage, unread, made)
}

/// Refuses `resource` as a view of it would when the card no longer holds it, or retires it.
fn still_there(device: &GpuDevice, resource: ViewResource) -> Result<(), t3dd_gpu::GpuError> {
    let (named, object) = match resource {
        ViewResource::Buffer(buffer) => (DeviceObject::Buffer(buffer), "buffer"),
        ViewResource::Texture(texture) => (DeviceObject::Texture(texture), "texture"),
    };
    match device.resource(named) {
        None => Err(t3dd_gpu::GpuError::StaleHandle { object }),
        Some(entry) if entry.retiring => Err(t3dd_gpu::GpuError::UseAfterDestroy { object }),
        Some(_) => Ok(()),
    }
}

/// Makes the resource of `shape`, at `at` in the arena or apart, under its account and its name
/// `(account, name)`, and its view, if a shader names it (`index_for_shaders`, given `unread`).
fn make_one(
    device: &GpuDevice,
    shape: Option<ResourceShape>,
    at: Option<Placement>,
    (account, name): (MemoryAccount, NameId),
    unread: BindIndex,
    made: &mut Made,
) -> Result<CardObject, t3dd_gpu::GpuError> {
    // A resource without a shape is refused by the card, as a buffer of no byte.
    let shape = shape.unwrap_or(ResourceShape::Buffer { bytes: 0 });
    let desc = CardDesc::of(&shape, account, name);
    #[cfg(test)]
    DESCRIBED.with(|described| described.borrow_mut().created.push(desc));
    match desc {
        CardDesc::Texture(desc) => {
            let texture = device.create_texture(&desc, at)?;
            made.objects.push(DeviceObject::Texture(texture));
            let index = index_for_shaders(
                device,
                ViewResource::Texture(texture),
                desc.usage,
                unread,
                made,
            )?;
            Ok(CardObject::Texture { texture, index })
        }
        CardDesc::Buffer(desc) => {
            let buffer = device.create_buffer(&desc, at)?;
            made.objects.push(DeviceObject::Buffer(buffer));
            let index = noted_view(device, ViewResource::Buffer(buffer), true, made)?;
            Ok(CardObject::Buffer {
                buffer,
                index,
                bytes: desc.bytes,
            })
        }
    }
}
