//! The outputs of the graph and their point of service (§3.3, §3.7, §3.9, §3.10, §4).
//!
//! - **Contributions** come through a bounded queue without a lock (`ContributionSink`): a full
//!   queue gives the contribution back, never a wait.
//! - **The point of service** (`RenderGraphs::serve`), off the image: it applies the
//!   contributions; for each output whose shape key changed (a contribution, a setting of shape,
//!   an extent past the capacity of its form), it compiles a form, makes the objects of the card
//!   it asks, binds it, and makes the graph of its image, which the owner of the output takes
//!   (`take_ready_graph`) to deposit or replace it in its stage. A compilation that fails leaves
//!   the form in place and is not tried again until something changes (D16).
//! - **The arena of the transients** is one per device (`render_graph.arena.scope = device`),
//!   sized at the largest form in place on it; one that must grow is made anew, its generation
//!   raised, and every output of the device is bound again: their kept tapes do not survive it.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use t3dd_alloc::MemoryAccount;
use t3dd_base::{ModuleName, NameKey};
use t3dd_collections::BoundedQueue;
use t3dd_gpu::{
    BindIndex, BufferDesc, BufferUsage, DeviceObject, GpuDevice, HeapDesc, HeapId, ImageAccess,
    MemoryKind, Placement, TextureDesc, ViewDesc, ViewResource,
};
use t3dd_module::ServiceRequester;
use t3dd_tasks::{BoundGraph, GraphCompiler};

use crate::bind::{CardObject, bind};
use crate::compile::graph::ResourceRole;
use crate::compile::memory::CLASSES;
use crate::compile::{
    CompileInput, CompiledRenderGraph, CutsMode, FootprintSource, OrderMode, ResourceShape, compile,
};
use crate::declare::{ContributionId, ImportedBuffer, ImportedTexture, PassSet, ResourceOrigin};
use crate::error::RenderGraphError;
use crate::image::PlanSwitches;
use crate::nodes::{OutputImage, OutputImageParts, image_graph};
use crate::output::{OutputDesc, OutputExtent, OutputHooks, capacity_for, fits, rendered_extent};
use crate::policy::{ArenaScope, ByPolicy, MeasuredPolicy};

/// An output of the graph: its slot and the generation of the slot; a stale identifier is
/// refused (`render_graph.unknown_output`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct RenderOutputId {
    slot: u32,
    generation: u32,
}

impl RenderOutputId {
    /// Its text, `<slot>v<generation>`, as the commands write it.
    pub fn to_text(self) -> String {
        format!("{}v{}", self.slot, self.generation)
    }
}

/// What comes through the queue of the contributions.
#[derive(Debug)]
enum Deposit {
    Put(RenderOutputId, PassSet),
    Withdraw(RenderOutputId, ContributionId),
}

/// Where contributions are deposited from any thread: a clone of the bounded queue of the
/// module. A deposit never waits.
#[derive(Clone, Debug)]
pub struct ContributionSink {
    queue: Arc<BoundedQueue<Deposit>>,
    service: Arc<OnceLock<ServiceRequester>>,
}

impl ContributionSink {
    /// Asks the point of service of the module: a store and a wake, never a wait.
    fn ask(&self) {
        if let Some(service) = self.service.get() {
            service.request();
        }
    }
}

impl ContributionSink {
    /// Deposits `set` for `output`, applied at the next point of service.
    ///
    /// # Errors
    ///
    /// The set itself when the queue is full (`render_graph.contribution_queue_full`): its author
    /// gives it again at the next point of service; nothing waits, nothing is lost.
    pub fn deposit(&self, output: RenderOutputId, set: PassSet) -> Result<(), PassSet> {
        match self.queue.push(Deposit::Put(output, set)) {
            Ok(()) => {
                self.ask();
                Ok(())
            }
            Err(Deposit::Put(_, set)) => Err(set),
            // The queue gives back what it was given: a `Put`, never this.
            Err(Deposit::Withdraw(..)) => Ok(()),
        }
    }

    /// Withdraws the contribution `contribution` from `output`.
    ///
    /// # Errors
    ///
    /// The identifier itself when the queue is full.
    pub fn withdraw(
        &self,
        output: RenderOutputId,
        contribution: ContributionId,
    ) -> Result<(), ContributionId> {
        self.queue
            .push(Deposit::Withdraw(output, contribution))
            .map_err(|_| contribution)?;
        self.ask();
        Ok(())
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
    /// `render_graph.kept.enabled` and `render_graph.skip_unchanged`.
    pub switches: PlanSwitches,
    /// `render_graph.limits.passes`.
    pub limit_passes: u32,
    /// `render_graph.limits.resources`.
    pub limit_resources: u32,
    /// `render_graph.record.split`.
    pub split: bool,
    /// `render_graph.extent.shrink_after_ms`, in nanoseconds.
    pub shrink_after_ns: u64,
    /// `render_graph.memory.release_after_ms`, in nanoseconds.
    pub release_after_ns: u64,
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

/// The arena of the transients of one device.
#[derive(Debug)]
struct DeviceArena {
    group: u32,
    generation: u64,
    heaps: [Option<(HeapId, u64)>; CLASSES],
    claims: Arc<AtomicU64>,
    /// The gate of its device, to give its heaps back.
    access: ImageAccess,
    /// Since when no form in place needs its heaps, on the clock of the engine.
    idle_since: Option<u64>,
}

/// The objects a form made, given back when another replaces it.
#[derive(Debug, Default)]
struct Made {
    objects: Vec<DeviceObject>,
}

/// One output.
struct Output {
    desc: OutputDesc,
    hooks: Box<dyn OutputHooks>,
    extent: OutputExtent,
    sets: Vec<PassSet>,
    /// Raised at each change of its contributions.
    version: u64,
    /// The shape key of the form in place, or of the last one refused.
    key: Option<u64>,
    capacity: [u32; t3dd_gpu::EXTENT_AXES],
    image: Option<Arc<OutputImage>>,
    made: Made,
    ready: Option<BoundGraph>,
    failed: Option<RenderGraphError>,
    arena_generation: u64,
    /// Since when its capacity is larger than a new form would take.
    oversized_since: Option<u64>,
    /// The passes skipped already said.
    skipped_said: u64,
    /// Whether a lost import was said.
    lost_said: bool,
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
    /// The settings changed since the last point of service: every output compiles again.
    settings_version: u64,
    /// The compilations made since the module last said them.
    said: Vec<Said>,
    /// The instant of the point of service, on the clock of the engine.
    now_ns: u64,
    /// The participants of the machine, read at the opening: the most units of a long pass.
    max_units: u32,
}

impl core::fmt::Debug for RenderGraphs {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("RenderGraphs")
            .field("outputs", &self.outputs.iter().flatten().count())
            .finish_non_exhaustive()
    }
}

/// Mixes a word into a key.
const fn mix(state: u64, value: u64) -> u64 {
    crate::image::mix(state, value)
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
            settings_version: 0,
            said: Vec::new(),
            now_ns: 0,
            max_units: std::thread::available_parallelism()
                .map_or(1, |cores| t3dd_base::noise::saturated_u32(cores.get())),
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
    /// or gives it back to the measure (`measured`): whether the line and the choice are known.
    pub fn force_policy(&mut self, group: u32, kind: &str, choice: &str) -> bool {
        let mut policy = self.policy(group);
        let defaults = MeasuredPolicy::default();
        let forced = crate::policy::PolicyChoice::Forced;
        match (kind, choice) {
            ("cuts", "precise") => policy.cuts = (CutsMode::Precise, forced),
            ("cuts", "coarse") => policy.cuts = (CutsMode::Coarse, forced),
            ("cuts", "measured") => policy.cuts = defaults.cuts,
            ("arena", "device") => policy.arena = (ArenaScope::Device, forced),
            ("arena", "image") => policy.arena = (ArenaScope::Image, forced),
            ("arena", "measured") => policy.arena = defaults.arena,
            _ => return false,
        }
        self.set_policy(group, policy);
        true
    }

    /// Gives back the arenas held past the largest form in place on their device: made anew at
    /// the next point of service at the size of their forms, their outputs bound again. The bytes
    /// given back.
    pub fn trim(&mut self) -> u64 {
        let mut given = 0u64;
        for arena in &mut self.arenas {
            let mut needed = [0u64; CLASSES];
            let mut access = None;
            for output in self.outputs.iter().flatten() {
                if output.desc.access.group() != arena.group {
                    continue;
                }
                access = Some(output.desc.access.clone());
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
            if let Some(device) = access.as_ref().and_then(ImageAccess::enter) {
                for (heap, _) in arena.heaps.iter().flatten() {
                    let _ = device.destroy(DeviceObject::Heap(*heap));
                }
            }
            arena.heaps = [None; CLASSES];
            arena.generation += 1;
            given += held - kept;
        }
        given
    }

    /// Applies new settings: every output compiles again at the next point of service, and each
    /// image reads the new switches at once.
    pub fn apply_settings(&mut self, settings: GraphSettings) {
        if settings != self.settings {
            self.settings = settings;
            self.settings_version += 1;
            for output in self.outputs.iter().flatten() {
                if let Some(image) = &output.image {
                    image.set_switches(settings.switches);
                }
            }
        }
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
            version: 0,
            key: None,
            image: None,
            made: Made::default(),
            ready: None,
            failed: None,
            arena_generation: 0,
            oversized_since: None,
            skipped_said: 0,
            lost_said: false,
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

    /// Closes the output `id`: its form and the objects it made are given back.
    ///
    /// # Errors
    ///
    /// `render_graph.unknown_output`.
    pub fn close_output(&mut self, id: RenderOutputId) -> Result<(), RenderGraphError> {
        self.output(id)?;
        let slot = usize::try_from(id.slot).map_err(|_| RenderGraphError::UnknownOutput)?;
        if let Some(output) = self.outputs.get_mut(slot).and_then(Option::take) {
            give_back(&output.desc, output.made);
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
    /// owner to deposit or replace in its stage.
    pub fn take_ready_graph(&mut self, id: RenderOutputId) -> Option<BoundGraph> {
        self.output_mut(id).ok()?.ready.take()
    }

    /// The image state of the output `id`: its form, its counts.
    pub fn image(&self, id: RenderOutputId) -> Option<Arc<OutputImage>> {
        self.output(id).ok()?.image.clone()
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

    /// Writes the table of policy of the device of `group`: every output compiles again.
    pub fn set_policy(&mut self, group: u32, policy: MeasuredPolicy) {
        match self
            .policies
            .iter_mut()
            .find(|(device, _)| *device == group)
        {
            Some((_, line)) => *line = policy,
            None => self.policies.push((group, policy)),
        }
        self.settings_version += 1;
    }

    /// The identifiers of the outputs open.
    pub fn outputs(&self) -> impl Iterator<Item = (RenderOutputId, NameKey)> + '_ {
        self.outputs
            .iter()
            .enumerate()
            .filter_map(|(slot, output)| {
                let output = output.as_ref()?;
                Some((
                    RenderOutputId {
                        slot: t3dd_base::noise::saturated_u32(slot),
                        generation: self.generations.get(slot).copied().unwrap_or(0),
                    },
                    output.desc.name,
                ))
            })
    }

    /// The point of service: applies the contributions, then compiles, makes and binds the form
    /// of every output whose shape key changed, and makes the graph of its image.
    pub fn serve(&mut self, compiler: &GraphCompiler, now_ns: u64) -> ServeReport {
        self.now_ns = now_ns;
        let mut report = ServeReport::default();
        while let Some(deposit) = self.queue.pop() {
            report.applied += 1;
            match deposit {
                Deposit::Put(id, set) => {
                    if let Ok(output) = self.output_mut(id) {
                        output
                            .sets
                            .retain(|other| other.contribution != set.contribution);
                        output.sets.push(set);
                        output.version += 1;
                    }
                }
                Deposit::Withdraw(id, contribution) => {
                    if let Ok(output) = self.output_mut(id) {
                        output
                            .sets
                            .retain(|other| other.contribution != contribution);
                        output.version += 1;
                    }
                }
            }
        }
        for slot in 0..self.outputs.len() {
            self.serve_output(slot, compiler, &mut report);
        }
        self.open_regions();
        self.watch_images();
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
            let id = RenderOutputId {
                slot: t3dd_base::noise::saturated_u32(slot),
                generation: self.generations.get(slot).copied().unwrap_or(0),
            };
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

    /// Gives back the heaps of each arena no form in place has needed for
    /// `render_graph.memory.release_after_ms`: how many arenas were given back.
    fn release_idle_arenas(&mut self) -> u32 {
        let mut released = 0;
        let now = self.now_ns;
        let after = self.settings.release_after_ns;
        for arena in &mut self.arenas {
            let needed = self.outputs.iter().flatten().any(|output| {
                output.desc.access.group() == arena.group
                    && output
                        .image
                        .as_ref()
                        .is_some_and(|image| image.form().arena_bytes() > 0)
            });
            if needed || arena.heaps.iter().all(Option::is_none) {
                arena.idle_since = None;
                continue;
            }
            let since = *arena.idle_since.get_or_insert(now);
            if now.saturating_sub(since) < after {
                continue;
            }
            if let Some(device) = arena.access.enter() {
                for (heap, _) in arena.heaps.iter().flatten() {
                    let _ = device.destroy(DeviceObject::Heap(*heap));
                }
            }
            arena.heaps = [None; CLASSES];
            arena.generation += 1;
            arena.idle_since = None;
            released += 1;
        }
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
        shrink.chain(release).min()
    }

    /// Notes a switch of an optional pass of `output`, said at the next point of service, which
    /// it asks.
    pub(crate) fn note_switch(&mut self, output: RenderOutputId, position: u32, off: bool) {
        self.said.push(Said::Switched {
            output,
            position,
            off,
        });
        if let Some(service) = self.service.get() {
            service.request();
        }
    }

    /// Opens the regions of the upload ring of the images of every device of an output whose
    /// form holds image blocks, for the images to come: a region already open stays, one whose
    /// image has not ended waits (`gpu.md` §3.8: at the point of service only).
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

    /// The shape key of the output at `slot` for a capacity `capacity`.
    fn key(&self, output: &Output, capacity: [u32; t3dd_gpu::EXTENT_AXES]) -> u64 {
        let words = [
            output.version,
            self.settings_version,
            crate::output::pack(capacity),
            u64::from(output.desc.images_in_flight),
        ];
        words.iter().fold(0, |key, &word| mix(key, word))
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
        if let Some(entry) = self.outputs.get_mut(slot).and_then(Option::as_mut) {
            entry.oversized_since = if shrink { None } else { since };
        }
        let Some(output) = self.outputs.get(slot).and_then(Option::as_ref) else {
            return;
        };
        let generation = self
            .arenas
            .iter()
            .find(|arena| arena.group == output.desc.access.group())
            .map_or(0, |arena| arena.generation);
        let key = self.key(output, capacity);
        let arena_stale = output.image.is_some() && output.arena_generation != generation;
        if output.key == Some(key) && !arena_stale {
            return;
        }
        if output.sets.is_empty() {
            return;
        }
        let id = RenderOutputId {
            slot: t3dd_base::noise::saturated_u32(slot),
            generation: self.generations.get(slot).copied().unwrap_or(0),
        };
        match self.make(slot, capacity, compiler) {
            Ok(arena_made) => {
                report.compiled += 1;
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
                }
                self.said.push(Said::Refused { output: id, error });
            }
        }
        if let Some(output) = self.outputs.get_mut(slot).and_then(Option::as_mut) {
            output.key = Some(key);
        }
    }

    /// Compiles, makes, binds the form of the output at `slot` at `capacity`, and makes the
    /// graph of its image: whether the arena of its device was made anew.
    fn make(
        &mut self,
        slot: usize,
        capacity: [u32; t3dd_gpu::EXTENT_AXES],
        compiler: &GraphCompiler,
    ) -> Result<bool, RenderGraphError> {
        let Some(output) = self.outputs.get(slot).and_then(Option::as_ref) else {
            return Err(RenderGraphError::UnknownOutput);
        };
        let access = output.desc.access.clone();
        let extent = output.extent.clone();
        let images_in_flight = output.desc.images_in_flight;
        let group = access.group();
        let device = access.enter().ok_or(RenderGraphError::UnknownOutput)?;
        let policy = self.policy(group);
        let input = CompileInput {
            api: device.capabilities().profile().column,
            order: self.settings.order,
            cuts: policy.cuts_under(self.settings.cuts.map_or(ByPolicy::Auto, ByPolicy::Forced)),
            alias: self.settings.alias,
            capacity,
            images_in_flight: output.desc.images_in_flight,
            budget_bytes: device.capabilities().profile().memory.budget_bytes,
            warn_permille: self.settings.warn_permille,
            limit_passes: self.settings.limit_passes,
            limit_resources: self.settings.limit_resources,
            max_units: self.max_units,
            block_align: u64::from(device.capabilities().profile().limits.upload_align_bytes),
        };
        let footprints: &dyn FootprintSource = match &self.footprints {
            Some(source) => source.as_ref(),
            None => &NoFootprints,
        };
        let form = compile(&output.sets, &input, footprints)?;
        let scope =
            policy.arena_under(self.settings.arena.map_or(ByPolicy::Auto, ByPolicy::Forced));
        let arena_made = self.grow_arena(&device, &access, &form, scope)?;
        let arena = self
            .arenas
            .iter()
            .find(|arena| arena.group == group)
            .ok_or(RenderGraphError::UnknownOutput)?;
        let (heaps, claims, generation) =
            (arena.heaps, Arc::clone(&arena.claims), arena.generation);
        let (objects, made, neutral) = self.objects(&device, &form, &heaps)?;
        let bound = bind(&form, &objects)?;
        let tapes = t3dd_gpu::ImageTapesSlot::new(&access, form.kept_places())
            .map_err(|_| RenderGraphError::UnknownOutput)?;
        drop(device);
        let image = OutputImage::new(OutputImageParts {
            form,
            bound,
            access,
            slot: tapes,
            claims,
            extent,
            images_in_flight,
            neutral,
            switches: self.settings.switches,
            split: self.settings.split,
        });
        let Some(output) = self.outputs.get(slot).and_then(Option::as_ref) else {
            return Err(RenderGraphError::UnknownOutput);
        };
        let graph = image_graph(compiler, &image, output.hooks.as_ref(), self.module)
            .map_err(|_| RenderGraphError::UnknownOutput)?;
        let Some(output) = self.outputs.get_mut(slot).and_then(Option::as_mut) else {
            return Err(RenderGraphError::UnknownOutput);
        };
        give_back(&output.desc, core::mem::replace(&mut output.made, made));
        output.image = Some(image);
        output.ready = Some(graph);
        output.failed = None;
        output.capacity = capacity;
        output.arena_generation = generation;
        Ok(arena_made)
    }

    /// Makes the arena of the device of `group` anew when `form` needs more than it holds:
    /// whether it was made anew. Its generation raised, every other output of the device is bound
    /// again at its next service.
    fn grow_arena(
        &mut self,
        device: &GpuDevice,
        access: &ImageAccess,
        form: &CompiledRenderGraph,
        scope: ArenaScope,
    ) -> Result<bool, RenderGraphError> {
        let group = access.group();
        if !self.arenas.iter().any(|arena| arena.group == group) {
            self.arenas.push(DeviceArena {
                group,
                generation: 0,
                heaps: [None; CLASSES],
                claims: Arc::default(),
                access: access.clone(),
                idle_since: None,
            });
        }
        let account = self.account;
        let Some(arena) = self.arenas.iter_mut().find(|arena| arena.group == group) else {
            return Err(RenderGraphError::UnknownOutput);
        };
        // A scope per image keeps no arena to share: each form its own heaps, made anew.
        let shared = scope == ArenaScope::Device;
        let needs = form
            .arena
            .iter()
            .zip(arena.heaps.iter())
            .any(|(&bytes, heap)| {
                bytes > 0 && (!shared || heap.is_none_or(|(_, held)| held < bytes))
            });
        if !needs {
            return Ok(false);
        }
        let name = t3dd_collections::intern("render_graph.arena")
            .map_err(|_| RenderGraphError::UnknownOutput)?;
        let mut heaps = [None; CLASSES];
        for (class, &bytes) in form.arena.iter().enumerate() {
            let held = arena
                .heaps
                .get(class)
                .copied()
                .flatten()
                .map_or(0, |(_, held)| held);
            let size = if shared { bytes.max(held) } else { bytes };
            if size == 0 {
                continue;
            }
            let heap = device
                .create_heap(&HeapDesc {
                    bytes: size,
                    kind: MemoryKind::Device,
                    account,
                    name,
                })
                .map_err(|_| RenderGraphError::MemoryOverBudget { bytes: size })?;
            if let Some(place) = heaps.get_mut(class) {
                *place = Some((heap, size));
            }
        }
        for (heap, _) in arena.heaps.iter().flatten() {
            let _ = device.destroy(DeviceObject::Heap(*heap));
        }
        arena.heaps = heaps;
        arena.generation += 1;
        Ok(true)
    }

    /// The objects of the card of every resource of `form`, by rank, the objects made to give
    /// back, and the neutral index.
    fn objects(
        &self,
        device: &GpuDevice,
        form: &CompiledRenderGraph,
        heaps: &[Option<(HeapId, u64)>; CLASSES],
    ) -> Result<(Vec<Vec<CardObject>>, Made, BindIndex), RenderGraphError> {
        let mut made = Made::default();
        let mut objects: Vec<Vec<CardObject>> = Vec::with_capacity(form.resources.len());
        let name = t3dd_collections::intern("render_graph.resource")
            .map_err(|_| RenderGraphError::UnknownOutput)?;
        let refuse = |_| RenderGraphError::UnknownResource;
        // The layers of a history, made with its layer before, given to its layer now.
        let mut history: Option<Vec<CardObject>> = None;
        for (rank, resource) in form.resources.iter().enumerate() {
            let shape = form.shape(rank);
            let at = resource.placed.and_then(|placed| {
                heaps
                    .get(usize::from(placed.class))
                    .copied()
                    .flatten()
                    .map(|(heap, _)| Placement {
                        heap,
                        offset: placed.offset,
                    })
            });
            let list = match (&resource.origin, resource.role) {
                (ResourceOrigin::ImportedTexture(ImportedTexture::Fixed { texture, .. }), _) => {
                    vec![view_texture(device, *texture, &mut made)?]
                }
                (ResourceOrigin::ImportedTexture(ImportedTexture::Varying(textures)), _) => {
                    textures
                        .iter()
                        .map(|texture| view_texture(device, *texture, &mut made))
                        .collect::<Result<_, _>>()?
                }
                (ResourceOrigin::ImportedBuffer(ImportedBuffer::Fixed { buffer, .. }), _) => {
                    vec![view_buffer(device, *buffer, &mut made)?]
                }
                (ResourceOrigin::ImportedBuffer(ImportedBuffer::Varying(buffers)), _) => buffers
                    .iter()
                    .map(|buffer| view_buffer(device, *buffer, &mut made))
                    .collect::<Result<_, _>>()?,
                (ResourceOrigin::HistoryPrevious(_, layers), _) => {
                    // Shaped as the layer of this image, declared right after it.
                    let shape = form.shape(rank + 1);
                    let list = (0..*layers)
                        .map(|_| make_one(device, shape, None, self.account, name, &mut made))
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(refuse)?;
                    history = Some(list.clone());
                    list
                }
                (ResourceOrigin::HistoryCurrent(..), _) => history.take().unwrap_or_default(),
                (
                    ResourceOrigin::Texture(_) | ResourceOrigin::Buffer(_),
                    ResourceRole::Transient,
                ) if at.is_none() => {
                    // A transient no pass alive touches: never used.
                    Vec::new()
                }
                (ResourceOrigin::Texture(_) | ResourceOrigin::Buffer(_), role) => {
                    let place = if role == ResourceRole::Transient {
                        at
                    } else {
                        None
                    };
                    vec![
                        make_one(device, shape, place, self.account, name, &mut made)
                            .map_err(refuse)?,
                    ]
                }
            };
            objects.push(list);
        }
        let neutral = objects
            .iter()
            .flatten()
            .find_map(|object| match object {
                CardObject::Texture { index, .. } => Some(*index),
                CardObject::Buffer { .. } => None,
            })
            .unwrap_or(BindIndex(u32::MAX));
        Ok((objects, made, neutral))
    }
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
        for object in made.objects.into_iter().rev() {
            let _ = device.destroy(object);
        }
    }
}

/// The view of the texture `texture`, made and noted.
fn view_texture(
    device: &GpuDevice,
    texture: t3dd_gpu::TextureId,
    made: &mut Made,
) -> Result<CardObject, RenderGraphError> {
    let view = device
        .create_view(&ViewDesc {
            resource: ViewResource::Texture(texture),
            writable: false,
        })
        .map_err(|_| RenderGraphError::UnknownResource)?;
    made.objects.push(DeviceObject::View(view));
    Ok(CardObject::Texture {
        texture,
        index: view.index(),
    })
}

/// The view of the buffer `buffer`, made and noted; its bytes unknown to the graph, its range
/// the whole buffer as the card reads it.
fn view_buffer(
    device: &GpuDevice,
    buffer: t3dd_gpu::BufferId,
    made: &mut Made,
) -> Result<CardObject, RenderGraphError> {
    let view = device
        .create_view(&ViewDesc {
            resource: ViewResource::Buffer(buffer),
            writable: false,
        })
        .map_err(|_| RenderGraphError::UnknownResource)?;
    made.objects.push(DeviceObject::View(view));
    Ok(CardObject::Buffer {
        buffer,
        index: view.index(),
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
            let view = device.create_view(&ViewDesc {
                resource: ViewResource::Texture(texture),
                writable: usage.contains(t3dd_gpu::TextureUsage::SHADER_WRITE),
            })?;
            made.objects.push(DeviceObject::View(view));
            Ok(CardObject::Texture {
                texture,
                index: view.index(),
            })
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
            let view = device.create_view(&ViewDesc {
                resource: ViewResource::Buffer(buffer),
                writable: true,
            })?;
            made.objects.push(DeviceObject::View(view));
            Ok(CardObject::Buffer {
                buffer,
                index: view.index(),
                bytes,
            })
        }
    }
}
