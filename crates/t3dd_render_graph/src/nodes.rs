//! The graph of the image of an output (§3.5): the head of its owner, then the three nodes of this
//! crate — the plan (exclusive), the recording (parallel), the gathering (exclusive) — then the
//! nodes of the card in the order of `gpu.md` amendment 47 (lend, encode, submit, take back), the
//! node of the lock of the camera just before the submission, the notice just after.
//!
//! What the three nodes share lives in one `OutputImage`, made off the image with its form: the
//! tables of the plan, in one case taken and put back by the exclusive nodes (a queue of one
//! place, without a lock); the plan of the recording and the facts of the image, in atomic words
//! the parallel node reads; the tapes recorded, one case per unit (`BlockOutput`). Nothing is
//! allocated at the image.

use core::cell::Cell;
use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use t3dd_base::{ErrorCode, HasErrorCode, ModuleName, NameKey};
use t3dd_collections::BoundedQueue;
use t3dd_gpu::{
    BindIndex, CommandTape, GpuDevice, ImageAccess, ImageTape, ImageTapesSlot, KeptTape,
    LendTapesTask, NativeEncodeTask, PassHeader, PassRegion, QueueRole, RenderPassDesc, SubmitTask,
    TakeBackTapesTask,
};
use t3dd_tasks::{
    BlockOutput, BoundGraph, ExclusiveOutcome, ExclusiveTask, FrameTask, GraphCompiler, GraphSpec,
    NodeKind, NodeSpec, OrderConstraint, PlanInput, RunInput, TaskContext, TaskFault, WorkPlan,
};

use crate::bind::BoundForm;
use crate::compile::CompiledRenderGraph;
use crate::declare::PassKind;
use crate::image::{ImagePlan, PassDecision, PlanSwitches};
use crate::output::{OutputExtent, OutputHooks};
use crate::record::{ImageFacts, PassContext};

/// Fixed (format): the names of the three nodes of this crate and of the nodes of the card it
/// places, in the graph of an image.
const NODE_NAMES: [&str; 7] = [
    "render_graph.plan",
    "render_graph.record",
    "render_graph.gather",
    "render_graph.lend",
    "render_graph.encode",
    "render_graph.submit",
    "render_graph.take_back",
];

/// The counts of the images of an output, read by `render_graph.stats.read` (§3.15).
#[derive(Debug, Default)]
pub struct OutputCounts {
    /// Images planned.
    pub images: AtomicU64,
    /// Passes recorded.
    pub recorded: AtomicU64,
    /// Passes whose kept tape was taken back.
    pub kept: AtomicU64,
    /// Passes skipped.
    pub skipped: AtomicU64,
    /// Passes whose recording failed or whose tape the card refused, skipped with their group.
    pub faults: AtomicU64,
    /// Images lost: a fault that reached what leaves the graph, a case of image refused, a list
    /// of tapes lost.
    pub images_lost: AtomicU64,
    /// Tokens of another pass given to `bind`, answered by the neutral index.
    pub tokens_refused: AtomicU64,
    /// Tapes the card refused to keep: recorded again at the next image.
    pub keep_refused: AtomicU64,
    /// Passes without a stamp of their own, at the last image.
    pub without_stamp: AtomicU64,
    /// Imports whose producer is gone, at the last image.
    pub imports_lost: AtomicU64,
}

impl OutputCounts {
    /// Adds `value` to `counter`.
    fn add(counter: &AtomicU64, value: u64) {
        counter.fetch_add(value, Ordering::Relaxed);
    }
}

/// The tables of the exclusive nodes of an image: taken by the node that runs, put back as it
/// ends.
#[derive(Debug)]
struct ImageState {
    plan: ImagePlan,
    /// The kept tape taken back for each place, between the plan and the gathering.
    reused: Vec<Option<KeptTape>>,
    /// The passes skipped at this image because a pass they read failed.
    broken: Vec<bool>,
    /// The units each pass is cut into at this image.
    unit_counts: Vec<u32>,
    /// The images planned: the number of an image run without the input of a conductor.
    images: u64,
    /// The tape of the head of the image: the slice of the image blocks, submitted first.
    head: Option<CommandTape>,
}

/// What the three nodes of the graph of an image of one form share.
pub struct OutputImage {
    form: CompiledRenderGraph,
    bound: BoundForm,
    access: ImageAccess,
    slot: ImageTapesSlot,
    /// The images of the device that claimed their cases, every output of it together.
    claims: Arc<AtomicU64>,
    extent: OutputExtent,
    images_in_flight: u32,
    neutral: BindIndex,
    state: BoundedQueue<Box<ImageState>>,
    tapes: BlockOutput<Option<CommandTape>>,
    /// The positions of the passes to record at this image, and how many.
    units: Box<[AtomicU64]>,
    unit_count: AtomicU32,
    /// The words each pass recorded at its last recording, its units together: what cuts a long
    /// pass into units.
    words: Box<[AtomicU64]>,
    /// `render_graph.record.split`.
    split: bool,
    /// The participants of the machine, as the form saw them: the most units of its passes.
    participants: u64,
    /// Whether each pass, by position, read an image block at its last recording.
    read_blocks: Box<[AtomicBool]>,
    /// The facts of this image, as the plan wrote them.
    image: AtomicU64,
    region: AtomicU32,
    real_extent: AtomicU64,
    /// The offset of the slice of the image blocks in the upload ring, at this image.
    block_base: AtomicU64,
    skip_unchanged: AtomicBool,
    kept: AtomicBool,
    /// The counts.
    pub counts: OutputCounts,
}

impl core::fmt::Debug for OutputImage {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("OutputImage")
            .field("form", &self.form)
            .finish_non_exhaustive()
    }
}

/// What an output image is made of, off the image.
#[derive(Debug)]
pub struct OutputImageParts {
    /// The form.
    pub form: CompiledRenderGraph,
    /// The form bound to the objects of the card.
    pub bound: BoundForm,
    /// The gate of the image of the device.
    pub access: ImageAccess,
    /// The case of the tapes of this form, made with its places of kept tapes.
    pub slot: ImageTapesSlot,
    /// The claims of the cases of image of the device, shared by its outputs.
    pub claims: Arc<AtomicU64>,
    /// The extent of the output, written by its owner.
    pub extent: OutputExtent,
    /// The images in flight of the output.
    pub images_in_flight: u32,
    /// The index of the neutral texture of the layer.
    pub neutral: BindIndex,
    /// The switches of the plan.
    pub switches: PlanSwitches,
    /// `render_graph.record.split`: whether a long pass is cut into units.
    pub split: bool,
}

impl OutputImage {
    /// The shared state of the images of `parts.form`: its tables reserved now, off the image.
    pub fn new(parts: OutputImageParts) -> Arc<Self> {
        let passes = parts.form.passes.len();
        let plan = ImagePlan::new(&parts.form);
        let places = usize::try_from(parts.form.kept_places()).unwrap_or(0);
        let state = BoundedQueue::new(NonZeroUsize::MIN);
        let _ = state.push(Box::new(ImageState {
            plan,
            reused: (0..places).map(|_| None).collect(),
            broken: vec![false; passes],
            unit_counts: vec![1; passes],
            images: 0,
            head: None,
        }));
        let units = parts
            .form
            .passes
            .iter()
            .map(|pass| pass.max_units)
            .fold(0u32, u32::saturating_add);
        Arc::new(Self {
            bound: parts.bound,
            access: parts.access,
            slot: parts.slot,
            claims: parts.claims,
            extent: parts.extent,
            images_in_flight: parts.images_in_flight.max(1),
            neutral: parts.neutral,
            state,
            tapes: BlockOutput::with_capacity(units, || None),
            units: (0..units).map(|_| AtomicU64::new(0)).collect(),
            unit_count: AtomicU32::new(0),
            words: (0..passes).map(|_| AtomicU64::new(0)).collect(),
            split: parts.split,
            participants: u64::from(
                parts
                    .form
                    .passes
                    .iter()
                    .map(|pass| pass.max_units)
                    .max()
                    .unwrap_or(1)
                    .max(1),
            ),
            read_blocks: (0..passes).map(|_| AtomicBool::new(false)).collect(),
            image: AtomicU64::new(0),
            region: AtomicU32::new(0),
            real_extent: AtomicU64::new(0),
            block_base: AtomicU64::new(0),
            skip_unchanged: AtomicBool::new(parts.switches.skip_unchanged),
            kept: AtomicBool::new(parts.switches.kept),
            counts: OutputCounts::default(),
            form: parts.form,
        })
    }

    /// The form.
    pub fn form(&self) -> &CompiledRenderGraph {
        &self.form
    }

    /// The address of the image block `name` at the image being made: its region of the upload
    /// ring and its offset; what the lock of the owner rewrites before the submission (§3.16).
    pub fn image_block(&self, name: NameKey) -> Option<crate::record::ImageBlockAddress> {
        let offset = self.form.block_offset(name)?;
        Some(crate::record::ImageBlockAddress {
            region: self.region.load(Ordering::Acquire),
            offset: self
                .block_base
                .load(Ordering::Acquire)
                .saturating_add(offset),
        })
    }

    /// Sets the switches of the plan, read at the next image.
    pub fn set_switches(&self, switches: PlanSwitches) {
        self.skip_unchanged
            .store(switches.skip_unchanged, Ordering::Relaxed);
        self.kept.store(switches.kept, Ordering::Relaxed);
    }

    /// Switches the optional pass `pass` on or off for the images that follow: taken at the next
    /// image; `false` when no image state is free now (an image runs) or the pass is unknown.
    pub fn switch_pass(&self, pass: NameKey, off: bool) -> bool {
        let Some(position) = self.form.pass_names().position(|name| name == pass) else {
            return false;
        };
        self.with_state(|state| state.plan.switch(position, off))
            .is_some()
    }

    /// The decision of each pass at the last image, by position; `None` while an image runs.
    pub fn decisions(&self, out: &mut Vec<Option<PassDecision>>) -> bool {
        self.with_state(|state| {
            out.clear();
            out.extend((0..self.form.passes.len()).map(|position| state.plan.decision(position)));
        })
        .is_some()
    }

    /// The facts of the image the plan wrote.
    fn facts(&self) -> ImageFacts {
        let image = self.image.load(Ordering::Acquire);
        ImageFacts {
            image,
            extent: crate::output::unpack(self.real_extent.load(Ordering::Acquire)),
            region: self.region.load(Ordering::Acquire),
            case: u32::try_from(image % u64::from(self.images_in_flight)).unwrap_or(0),
            layer: u32::try_from(image & u64::from(u32::MAX)).unwrap_or(0),
        }
    }

    /// The node of the plan: claims the cases of the image, plans it, writes the plan of the
    /// recording; `EndRun` when the image cannot run (its cases refused, the device ending).
    fn plan(&self, image: Option<u64>) -> ExclusiveOutcome {
        self.with_state(|state| self.plan_with(state, image))
            .unwrap_or_else(|| self.lose())
    }

    /// Runs `work` on the state of the images, taken for the time of it; `None` when another
    /// holds it (an image runs).
    fn with_state<R>(&self, work: impl FnOnce(&mut ImageState) -> R) -> Option<R> {
        let mut state = self.state.pop()?;
        let result = work(&mut state);
        let _ = self.state.push(state);
        Some(result)
    }

    /// Counts the image lost and ends its run.
    fn lose(&self) -> ExclusiveOutcome {
        OutputCounts::add(&self.counts.images_lost, 1);
        ExclusiveOutcome::EndRun
    }

    /// The plan, its state held.
    fn plan_with(&self, state: &mut ImageState, image: Option<u64>) -> ExclusiveOutcome {
        state.images += 1;
        let number = image.unwrap_or(state.images);
        let Some(device) = self.access.enter() else {
            return self.lose();
        };
        let regions = u64::from(device.upload_ring().regions().max(1));
        let claim = self.claims.fetch_add(1, Ordering::Relaxed);
        let region = u32::try_from(claim % regions).unwrap_or(0);
        if device.claim_image_cases(region).is_err() {
            return self.lose();
        }
        // The head of the image: the slice of its image blocks, taken from the upload ring of its
        // region, written by their authors and the lock of the owner.
        state.head = None;
        if self.form.block_bytes() > 0 {
            let head = PassHeader::main(
                t3dd_base::noise::saturated_u32(self.form.passes.len()),
                PassRegion::image(region),
            );
            let bytes = usize::try_from(self.form.block_bytes()).unwrap_or(usize::MAX);
            let taken = device.begin_copy(&head).and_then(|mut recorder| {
                let range = recorder.upload(bytes, &mut |slice| {
                    let _ = slice.fill(0, slice.len(), 0);
                })?;
                Ok((range, recorder.finish()?))
            });
            match taken {
                Ok((range, tape)) => {
                    self.block_base.store(range.offset, Ordering::Release);
                    state.head = Some(tape);
                }
                Err(_) => {
                    return self.lose();
                }
            }
        }
        drop(device);
        let capacity = self.form.capacity();
        let asked = self.extent.read();
        let extent = [asked[0].min(capacity[0]), asked[1].min(capacity[1])];
        self.image.store(number, Ordering::Release);
        self.region.store(region, Ordering::Release);
        self.real_extent
            .store(crate::output::pack(extent), Ordering::Release);
        let facts = self.facts();
        let switches = PlanSwitches {
            skip_unchanged: self.skip_unchanged.load(Ordering::Relaxed),
            kept: self.kept.load(Ordering::Relaxed),
        };
        let ImageState {
            plan,
            reused,
            broken,
            unit_counts,
            ..
        } = state;
        broken.fill(false);
        self.cut_units(unit_counts);
        let slot = &self.slot;
        plan.plan(
            &self.form,
            &facts,
            switches,
            &mut |place| match (
                reused.get_mut(usize::try_from(place).unwrap_or(usize::MAX)),
                slot.take_kept(place),
            ) {
                (Some(case), Some(tape)) => {
                    *case = Some(tape);
                    true
                }
                _ => false,
            },
            unit_counts,
        );
        let units = plan.units();
        for (at, &unit) in units.iter().enumerate() {
            if let Some(word) = self.units.get(at) {
                word.store(unit, Ordering::Relaxed);
            }
            let (position, _, _) = ImagePlan::unit_of(unit);
            if let Some(words) = self
                .words
                .get(usize::try_from(position).unwrap_or(usize::MAX))
            {
                words.store(0, Ordering::Relaxed);
            }
        }
        let count = t3dd_base::noise::saturated_u32(units.len());
        self.unit_count.store(count, Ordering::Release);
        if self.tapes.begin(count).is_err() {
            return self.lose();
        }
        let counts = plan.counts();
        let counters = &self.counts;
        OutputCounts::add(&counters.images, 1);
        OutputCounts::add(&counters.recorded, u64::from(counts.recorded));
        OutputCounts::add(&counters.kept, u64::from(counts.kept));
        OutputCounts::add(&counters.skipped, u64::from(counts.skipped));
        counters
            .without_stamp
            .store(u64::from(counts.without_stamp), Ordering::Relaxed);
        counters
            .imports_lost
            .store(u64::from(counts.imports_lost), Ordering::Relaxed);
        ExclusiveOutcome::Continue
    }

    /// The units of each pass at this image (§3.13): a pass of items is cut so that each unit
    /// weighs about the words of the last image divided by the participants of the machine, by
    /// the words it recorded at its last recording; at most its most units; one when
    /// `render_graph.record.split` is off or nothing was measured.
    fn cut_units(&self, counts: &mut [u32]) {
        if !self.split {
            counts.fill(1);
            return;
        }
        let total: u64 = self
            .words
            .iter()
            .map(|words| words.load(Ordering::Relaxed))
            .sum();
        let target = total.div_ceil(self.participants).max(1);
        for (position, count) in counts.iter_mut().enumerate() {
            let Some(pass) = self.form.pass_at(position) else {
                continue;
            };
            let words = self
                .words
                .get(position)
                .map_or(0, |words| words.load(Ordering::Relaxed));
            *count = if pass.max_units > 1 && words > 0 {
                u32::try_from(words.div_ceil(target))
                    .unwrap_or(u32::MAX)
                    .clamp(1, pass.max_units)
            } else {
                1
            };
        }
    }

    /// Records the unit `block` of the plan into its case of the output, on `device` (none: the
    /// device ends) for the image of `facts`.
    fn record(&self, block: u32, device: Option<&GpuDevice>, facts: ImageFacts) {
        let word = self
            .units
            .get(usize::try_from(block).unwrap_or(usize::MAX))
            .map_or(u64::MAX, |word| word.load(Ordering::Relaxed));
        let (position, unit, units) = ImagePlan::unit_of(word);
        let tape = device.and_then(|device| {
            self.record_pass(
                device,
                facts,
                usize::try_from(position).unwrap_or(usize::MAX),
                unit,
                units,
            )
        });
        if let (Some(tape), Some(words)) = (
            tape.as_ref(),
            self.words
                .get(usize::try_from(position).unwrap_or(usize::MAX)),
        ) {
            words.fetch_add(tape.words(), Ordering::Relaxed);
        }
        let _ = self.tapes.write(block, |case| *case = tape);
    }

    /// Records the pass at `position`: its cuts, its code, its exit cuts; `None` when the card or
    /// the code refused.
    fn record_pass(
        &self,
        device: &GpuDevice,
        facts: ImageFacts,
        position: usize,
        unit: u32,
        units: u32,
    ) -> Option<CommandTape> {
        let pass = self.form.pass_at(position)?;
        let case = self
            .bound
            .case(position, ImagePlan::case_of(pass.kept_places, &facts))?;
        let header = PassHeader {
            pass: t3dd_base::noise::saturated_u32(position),
            queue: QueueRole::Main,
            region: PassRegion::image(facts.region),
            accesses: case.accesses(),
        };
        let recorder = match pass.kind {
            PassKind::Render => device.begin_render(
                &RenderPassDesc {
                    colors: &case.colors,
                    depth: case.depth,
                    resumes: false,
                    suspends: false,
                },
                &header,
            ),
            PassKind::Compute => device.begin_compute(&header),
            PassKind::Copy => device.begin_copy(&header),
        };
        let mut recorder = recorder.ok()?;
        recorder.cuts(case.entry());
        let mut ctx = PassContext {
            recorder,
            pass: pass.local,
            name: pass.name,
            bound: &case.bound,
            neutral: self.neutral,
            blocks: self.form.blocks_at(position),
            block_base: self.block_base.load(Ordering::Acquire),
            pipelines: &pass.pipelines,
            facts,
            read_block: Cell::new(false),
            refused: Cell::new(0),
        };
        // The items of the unit: an even share of the items of the pass, contiguous.
        let items = u64::from(pass.items.max(1));
        let share = |unit: u32| {
            u32::try_from(items * u64::from(unit) / u64::from(units.max(1))).unwrap_or(u32::MAX)
        };
        let recorded = pass.record.record(&mut ctx, share(unit)..share(unit + 1));
        OutputCounts::add(&self.counts.tokens_refused, u64::from(ctx.refused.get()));
        if let Some(flag) = self.read_blocks.get(position) {
            flag.store(ctx.read_block.get(), Ordering::Relaxed);
        }
        let mut recorder = ctx.recorder;
        recorder.cuts(case.exit());
        let tape = recorder.finish().ok();
        recorded.ok().and(tape)
    }

    /// The node of the gathering: the tapes in the order of submission, the kept ones at their
    /// places; a fault skips its group, and loses the image when the group reaches what leaves
    /// the graph.
    fn gather(&self) -> ExclusiveOutcome {
        self.with_state(|state| self.gather_with(state))
            .unwrap_or_else(|| self.lose())
    }

    /// The gathering, its state held.
    fn gather_with(&self, state: &mut ImageState) -> ExclusiveOutcome {
        let Some(mut list) = self.slot.take_for_new_image() else {
            return self.lose();
        };
        if let Some(head) = state.head.take()
            && list.push(ImageTape::Recorded(head)).is_err()
        {
            self.slot.put(list);
            return self.lose();
        }
        let facts = self.facts();
        let kept_on = self.kept.load(Ordering::Relaxed);
        let mut block = 0u32;
        let mut lost = false;
        for position in 0..self.form.passes.len() {
            let Some(pass) = self.form.pass_at(position) else {
                continue;
            };
            let decision = state.plan.decision(position);
            if matches!(decision, Some(PassDecision::Skip(_)) | None) {
                continue;
            }
            for unit in 0..state.plan.units_of(position) {
                let place =
                    ImagePlan::kept_place(&self.form, position, &facts, unit).unwrap_or(u32::MAX);
                let broken = state.broken.get(position).copied().unwrap_or(false);
                let tape = if decision == Some(PassDecision::Record) {
                    let taken = self.tapes.write(block, Option::take).ok().flatten();
                    block += 1;
                    taken.map(Gathered::Recorded)
                } else {
                    state
                        .reused
                        .get_mut(usize::try_from(place).unwrap_or(usize::MAX))
                        .and_then(Option::take)
                        .map(Gathered::Kept)
                };
                let Some(tape) = tape.filter(|_| !broken) else {
                    // A fault, or a pass that reads one: skipped with what reads it, recorded
                    // again at the next image.
                    OutputCounts::add(&self.counts.faults, u64::from(!broken));
                    state.plan.forget(position);
                    if let Some(flag) = state.broken.get_mut(position) {
                        *flag = true;
                    }
                    for &consumer in self.form.consumers_at(position) {
                        if let Some(flag) = state
                            .broken
                            .get_mut(usize::try_from(consumer).unwrap_or(usize::MAX))
                        {
                            *flag = true;
                        }
                    }
                    lost |= pass.writes_root;
                    continue;
                };
                let pushed = match tape {
                    Gathered::Kept(kept) => self.slot.push_kept(&mut list, place, kept).is_ok(),
                    Gathered::Recorded(tape) => {
                        let reads_block = self
                            .read_blocks
                            .get(position)
                            .is_some_and(|flag| flag.load(Ordering::Relaxed));
                        let keeps = kept_on
                            && state.plan.stamped(position)
                            && !reads_block
                            && !tape.writes_readback();
                        if keeps {
                            match tape.keep() {
                                Ok(kept) => self.slot.push_kept(&mut list, place, kept).is_ok(),
                                Err(_) => {
                                    OutputCounts::add(&self.counts.keep_refused, 1);
                                    state.plan.forget(position);
                                    false
                                }
                            }
                        } else {
                            list.push(ImageTape::Recorded(tape)).is_ok()
                        }
                    }
                };
                if !pushed {
                    lost |= pass.writes_root;
                }
            }
        }
        self.slot.put(list);
        if lost {
            return self.lose();
        }
        ExclusiveOutcome::Continue
    }
}

/// A tape of a pass on its way into the list.
enum Gathered {
    Recorded(CommandTape),
    Kept(KeptTape),
}

/// The node of the plan.
struct PlanImageTask(Arc<OutputImage>);

impl ExclusiveTask for PlanImageTask {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let _zone = t3dd_profiling::cpu_zone!("render_graph.plan");
        let image = input
            .as_any_mut()
            .downcast_mut::<t3dd_frame::conductor::ImageInput>()
            .map(|input| input.image.0);
        Ok(self.0.plan(image))
    }
}

/// The node of the recording: one block per unit to record, the longest first.
struct RecordPassesTask(Arc<OutputImage>);

impl FrameTask for RecordPassesTask {
    fn plan(&self, _input: &PlanInput) -> WorkPlan {
        WorkPlan {
            blocks: self.0.unit_count.load(Ordering::Acquire),
            rows: None,
        }
    }

    fn run(&self, _ctx: &TaskContext<'_>, blocks: core::ops::Range<u32>) -> Result<(), TaskFault> {
        let _zone = t3dd_profiling::cpu_zone!("render_graph.record");
        // The device entered and the facts read once for the blocks of this worker, not per unit.
        let device = self.0.access.enter();
        let facts = self.0.facts();
        for block in blocks {
            self.0.record(block, device.as_deref(), facts);
        }
        Ok(())
    }
}

/// The node of the gathering.
struct GatherTapesTask(Arc<OutputImage>);

impl ExclusiveTask for GatherTapesTask {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let _zone = t3dd_profiling::cpu_zone!("render_graph.gather");
        Ok(self.0.gather())
    }
}

/// The graph of the image of `image`, its owner's nodes from `hooks`, compiled by `compiler` and
/// bound, off the image: the head, the plan, the recording, the gathering, the lend, the
/// encoding, the lock, the submission, the taking back, the notice, each after the one before.
///
/// # Errors
///
/// The code of what the compiler or the binding refused.
pub fn image_graph(
    compiler: &GraphCompiler,
    image: &Arc<OutputImage>,
    hooks: &dyn OutputHooks,
    module: ModuleName,
) -> Result<BoundGraph, ErrorCode> {
    let [plan, record, gather, lend, encode, submit, take_back] = NODE_NAMES;
    let exclusive =
        |name, task: Box<dyn ExclusiveTask>| NodeSpec::new(name, module, NodeKind::Exclusive(task));
    let mut nodes = hooks.head();
    nodes.push(exclusive(plan, Box::new(PlanImageTask(Arc::clone(image)))));
    nodes.push(NodeSpec::new(
        record,
        module,
        NodeKind::Parallel(Box::new(RecordPassesTask(Arc::clone(image)))),
    ));
    nodes.push(exclusive(
        gather,
        Box::new(GatherTapesTask(Arc::clone(image))),
    ));
    nodes.push(exclusive(
        lend,
        Box::new(LendTapesTask::new(&image.access, &image.slot)),
    ));
    nodes.push(NodeSpec::new(
        encode,
        module,
        NodeKind::Parallel(Box::new(NativeEncodeTask::new(&image.access))),
    ));
    nodes.extend(hooks.before_submit());
    nodes.push(exclusive(submit, Box::new(SubmitTask::new(&image.access))));
    nodes.push(exclusive(
        take_back,
        Box::new(TakeBackTapesTask::new(&image.access, &image.slot)),
    ));
    nodes.extend(hooks.after_submit());
    for (before, node) in nodes.iter_mut().skip(1).enumerate() {
        node.order.push(OrderConstraint::After(before));
    }
    let compiled = compiler
        .compile_graph(GraphSpec::new("render_graph.image", nodes))
        .map_err(|error| error.code())?;
    compiled.bind(&mut ()).map_err(|error| error.error.code)
}
