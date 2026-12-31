//! The graph of the image of an output (§3.5): the head of its owner, then the three nodes of this
//! crate — the plan (exclusive), the recording (parallel), the gathering (exclusive) — then the
//! nodes of the card in the order of `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (lend, encode, submit, take back), the
//! node of the lock of the camera just before the submission, the notice just after.
//!
//! What the three nodes share lives in one `OutputImage`, made off the image with its form: the
//! tables of the plan, in one case taken and put back by the exclusive nodes (a queue of one
//! place, without a lock); the plan of the recording and the facts of the image, in atomic words
//! the parallel node reads; the tapes recorded, one case per unit (`BlockOutput`). Nothing is
//! allocated at the image.
//!
//! A unit that touches a current import (R5.1) records from lists of its own, reserved with the
//! form, where the texture of the image is written; the other units pay nothing for it. How each
//! image ends is written in the outcome of the output (R5.4), which every form of it shares.

use core::cell::Cell;
use core::num::NonZeroUsize;
use core::panic::AssertUnwindSafe;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering, fence};
use std::panic::{catch_unwind, resume_unwind};
use std::sync::{Arc, OnceLock};

use t3dd_base::{ErrorCode, FrameIndex, HasErrorCode, ModuleName, NameKey};
use t3dd_collections::{BoundedQueue, FixedRecord, RingRead, RingReader, SequencedRing};
use t3dd_gpu::{
    BindIndex, CommandTape, DeclaredAccess, GpuDevice, ImageAccess, ImageTape, ImageTapes,
    ImageTapesSlot, KeptTape, LendTapesTask, NativeEncodeTask, NumberedImage, OutputLastWrite,
    PassHeader, PassKind, PassRegion, QueueRole, RecordedTiming, RenderPassDesc, RingLook,
    SubmitTask, TakeBackTapesTask, TimingLabel, UploadSpan,
};
use t3dd_tasks::{
    BlockOutput, BoundGraph, ExclusiveOutcome, ExclusiveTask, FrameTask, GraphCompiler, GraphSpec,
    NodeCatch, NodeKind, NodeSpec, OrderConstraint, PlanInput, RunInput, TaskContext, TaskFault,
    WorkPlan,
};

use t3dd_module::ServiceRequester;

use crate::bind::{BoundCase, BoundForm, CasePatch};
use crate::compile::CompiledRenderGraph;
use crate::compile::cuts::has_layouts;
use crate::compile::form::FormPass;
use crate::compile::graph::ResourceRole;
use crate::current::CurrentSlots;
use crate::error::RenderGraphError;
use crate::graphs::{NEUTRAL_ACCESSES, fill_neutral, neutral_accesses};
use crate::image::{ImagePlan, PassDecision, PlanSwitches, SkipReason};
use crate::output::{ImageLoss, OutputExtent, OutputHooks, OutputOutcome};
use crate::record::{ImageFacts, NeutralObjects, PassContext};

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

/// The times of the processor of the three nodes of one image (§3.15), read by
/// `render_graph.timing.read`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ImageTiming {
    /// The number of the image.
    pub image: u64,
    /// The image as the card times it; `None` for one no conductor numbered.
    pub numbered: Option<NumberedImage>,
    /// Its instant, on the clock of its output, in nanoseconds: what the window of
    /// `render_graph.stats.history_ms` is read against.
    pub at_ns: u64,
    /// The node of the plan, in nanoseconds.
    pub plan_ns: u64,
    /// The recording, every unit together, in nanoseconds of the processor.
    pub record_ns: u64,
    /// The node of the gathering, in nanoseconds.
    pub gather_ns: u64,
}

/// Fixed (structure): the words of the times of one image: its number, its stage, its instant, the
/// times of its three nodes.
const TIMING_WORDS: usize = 6;

impl FixedRecord for ImageTiming {
    const WORDS: usize = TIMING_WORDS;
    type Words = [u64; TIMING_WORDS];
    const EMPTY_WORDS: Self::Words = [0; TIMING_WORDS];

    fn to_words(&self, out: &mut [u64]) {
        out.copy_from_slice(&[
            self.image,
            stage_word(self.numbered),
            self.at_ns,
            self.plan_ns,
            self.record_ns,
            self.gather_ns,
        ]);
    }

    fn from_words(words: &[u64]) -> Self {
        let [image, stage, at_ns, plan_ns, record_ns, gather_ns]: [u64; TIMING_WORDS] =
            core::array::from_fn(|at| words.get(at).copied().unwrap_or(0));
        Self {
            image,
            numbered: numbered_of(stage, image),
            at_ns,
            plan_ns,
            record_ns,
            gather_ns,
        }
    }
}

/// Fixed (format): the word of the stage of an image no conductor numbered: the identity of a stage
/// never passes 48 bits.
const NO_STAGE: u64 = u64::MAX;

/// The stage of `image` in one word.
fn stage_word(image: Option<NumberedImage>) -> u64 {
    image.map_or(NO_STAGE, |image| image.output_key())
}

/// The image `number` of the stage [`stage_word`] wrote.
fn numbered_of(stage: u64, number: u64) -> Option<NumberedImage> {
    (stage != NO_STAGE).then(|| NumberedImage::of_key(stage, FrameIndex(number)))
}

/// The counts of the images of an output, read by `render_graph.stats.read` (§3.15).
#[derive(Debug)]
pub struct OutputCounts {
    /// Images planned.
    pub images: AtomicU64,
    /// Passes recorded.
    pub recorded: AtomicU64,
    /// Passes whose kept tape was taken back.
    pub kept: AtomicU64,
    /// Passes skipped.
    pub skipped: AtomicU64,
    /// Those of them skipped for a current import without a texture: never said by an event.
    pub skipped_absent: AtomicU64,
    /// Passes whose recording failed or whose tape the card refused, skipped with their group.
    pub faults: AtomicU64,
    /// Images lost: a fault that reached what leaves the graph, a case of image refused, a list
    /// of tapes lost.
    pub images_lost: AtomicU64,
    /// Tokens of another pass given to `bind`, answered by the neutral index.
    pub tokens_refused: AtomicU64,
    /// Tapes the card refused to keep: the pass at fault, recorded again at the next image.
    pub keep_refused: AtomicU64,
    /// Passes without a stamp of their own, at the last image.
    pub without_stamp: AtomicU64,
    /// Imports whose producer is gone, at the last image.
    pub imports_lost: AtomicU64,
    /// The number the conductor gave the last image planned; `NO_NUMBER` before one, for one no
    /// conductor numbered, and while it is written.
    number: AtomicU64,
}

/// Fixed (format): the number of no image of the conductor.
const NO_NUMBER: u64 = u64::MAX;

/// Fixed (structure): the readings of the last image before it is given without its number: the plan
/// writes it in a few nanoseconds, so that the second one finds it whole.
const NUMBER_READS: u32 = 8;

impl Default for OutputCounts {
    fn default() -> Self {
        let zero = || AtomicU64::new(0);
        Self {
            images: zero(),
            recorded: zero(),
            kept: zero(),
            skipped: zero(),
            skipped_absent: zero(),
            faults: zero(),
            images_lost: zero(),
            tokens_refused: zero(),
            keep_refused: zero(),
            without_stamp: zero(),
            imports_lost: zero(),
            number: AtomicU64::new(NO_NUMBER),
        }
    }
}

impl OutputCounts {
    /// Counts the image planned, `number` being the one the conductor gave it. In an image: four words.
    pub(crate) fn count_image(&self, number: Option<u64>) {
        // No number while the count moves: a reading never joins one image and the number of another.
        self.number.store(NO_NUMBER, Ordering::Relaxed);
        fence(Ordering::Release);
        Self::add(&self.images, 1);
        self.number
            .store(number.unwrap_or(NO_NUMBER), Ordering::Release);
    }

    /// The images planned, and the number the conductor gave the last of them: what joins it to its
    /// times of the card (`GpuDevice::card_times`). `None` for an image no conductor numbered. Off the
    /// image.
    pub fn last_image(&self) -> (u64, Option<u64>) {
        for _ in 0..NUMBER_READS {
            let number = self.number.load(Ordering::Acquire);
            let images = self.images.load(Ordering::Relaxed);
            fence(Ordering::Acquire);
            if number != NO_NUMBER && self.number.load(Ordering::Relaxed) == number {
                return (images, Some(number));
            }
            core::hint::spin_loop();
        }
        (self.images.load(Ordering::Relaxed), None)
    }

    /// Adds `value` to `counter`.
    fn add(counter: &AtomicU64, value: u64) {
        counter.fetch_add(value, Ordering::Relaxed);
    }
}

/// What the images of a form say to the point of service, kept once the form itself is gone: the graph
/// that ran it alone holds the form then, and lets its passes go without a point of service.
#[derive(Debug)]
pub(crate) struct ImageNotes {
    /// The counts.
    pub(crate) counts: Arc<OutputCounts>,
    /// The first pass at fault since the last time it was taken.
    fault: Arc<BoundedQueue<PassFault>>,
}

impl ImageNotes {
    /// The first pass at fault since the last call, taken at the point of service.
    pub(crate) fn take_fault(&self) -> Option<PassFault> {
        self.fault.pop()
    }

    /// Whether the form is gone: nothing writes them any more.
    pub(crate) fn is_over(&mut self) -> bool {
        Arc::get_mut(&mut self.counts).is_some()
    }
}

/// A pass whose recording failed, whose tape the card refused, or which the list had no place
/// for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PassFault {
    /// The pass.
    pub pass: NameKey,
    /// Why: the code its recording gave, or the one of the card.
    pub code: ErrorCode,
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
    /// Whether the last image wrote the tables of the plan: lost after that, they prove nothing.
    planned: bool,
    /// What the settings of the times put in the tapes of the last image; `None` before the first.
    timing: Option<RecordedTiming>,
    /// The tape of the head of the image: the first layouts of the textures of the form, the slice of
    /// the image blocks, submitted first.
    head: Option<CommandTape>,
    /// Whether the head of the last image planned filled the neutral objects of the device.
    fills_neutral: bool,
    /// The look of the service point for a larger upload ring at the first of the images lost in a
    /// row to a refusal of the ring; `None` once an image left.
    refused_since: Option<RingLook>,
    /// The times of the last images, a ring of `render_graph.stats.history_images` places,
    /// written by the gathering alone.
    timings: SequencedRing<ImageTiming>,
}

/// An image block of an output, resolved once off the image by its name: what the lock of its
/// owner reads the address of at each image (§3.16).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BlockSlot {
    /// Its offset in the slice of the image blocks.
    offset: u64,
}

/// An import of an output, resolved once off the image by its name: what the notice of its owner
/// reads the content of at each image (R5.3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ContentSlot {
    /// Its rank among the imports of the form.
    import: usize,
    /// What the form leaves it in.
    left: OutputLastWrite,
}

impl ContentSlot {
    /// What the graph leaves the import in at the end of each image: the layout its contribution
    /// declared for the use after the graph, with the stages and the accesses of that use and those
    /// of every pass that writes it. The writers are named too: the cut at the exit of the last pass
    /// orders that use on an API that chains its barriers, and nothing on Metal 4, whose barriers
    /// order work alone. Whoever uses the import after the graph (the copy of a presentation) waits
    /// for them, starts from that layout and gives the import back in it: an image that skips the
    /// import finds it so.
    pub const fn left(self) -> OutputLastWrite {
        self.left
    }
}

/// One import of a form, and who writes it.
#[derive(Debug)]
struct WrittenImport {
    name: NameKey,
    /// The rank of its resource in the form.
    resource: u32,
    /// Its writers: their range of `ImportWriters::positions`.
    writers: core::ops::Range<usize>,
}

/// The passes that write each import of a form, in the order of submission.
#[derive(Debug, Default)]
struct ImportWriters {
    /// Each import, by the rank of its resource in the form.
    imports: Vec<WrittenImport>,
    positions: Vec<usize>,
}

impl ImportWriters {
    /// The writers of the imports of `form`, off the image.
    fn of(form: &CompiledRenderGraph) -> Self {
        let mut writers = Self::default();
        for (rank, resource) in form.resources.iter().enumerate() {
            if resource.role != ResourceRole::Imported {
                continue;
            }
            let rank = t3dd_base::saturated_u32(rank);
            let first = writers.positions.len();
            writers
                .positions
                .extend((0..form.passes.len()).filter(|&position| {
                    form.uses_at(position)
                        .iter()
                        .any(|used| used.resource == rank && used.access.writes)
                }));
            let range = first..writers.positions.len();
            writers.imports.push(WrittenImport {
                name: resource.name,
                resource: rank,
                writers: range,
            });
        }
        writers
    }
}

/// What the three nodes of the graph of an image of one form share.
pub struct OutputImage {
    /// The number of the form, that `ImageEnd` says: one per graph made, never reused.
    number: u64,
    form: CompiledRenderGraph,
    bound: BoundForm,
    /// How the last image of the output ended, shared with its other forms.
    outcome: OutputOutcome,
    /// The current textures of this image, as its plan read them.
    current: CurrentSlots,
    /// The first room of the units of each pass in `patches`, by position; `None` for a pass
    /// that touches no current import.
    patch_first: Box<[Option<u32>]>,
    /// The lists of each unit that touches a current import.
    patches: BlockOutput<CasePatch>,
    /// The passes that write each import.
    writers: ImportWriters,
    access: ImageAccess,
    slot: ImageTapesSlot,
    /// The images of the device that claimed their cases, every output of it together.
    claims: Arc<AtomicU64>,
    extent: OutputExtent,
    images_in_flight: u32,
    neutral: NeutralObjects,
    /// Whether an image that ran filled the neutral objects, shared by every image of the device.
    neutral_filled: Arc<AtomicBool>,
    /// What the head of an image may declare written: the neutral objects, then the textures the
    /// form lays out.
    head_accesses: Box<[DeclaredAccess]>,
    state: BoundedQueue<Box<ImageState>>,
    /// The panics of the code of the passes as they record.
    pass_panics: NodeCatch,
    /// The tape each unit recorded, or why it has none; nothing when the device ends.
    tapes: BlockOutput<Option<Result<CommandTape, ErrorCode>>>,
    /// The first pass at fault since the last point of service, written by the gathering, taken
    /// there.
    fault: Arc<BoundedQueue<PassFault>>,
    /// The positions of the passes to record at this image, and how many.
    units: Box<[AtomicU64]>,
    unit_count: AtomicU32,
    /// The words each pass recorded at its last recording, its units together: what cuts a long
    /// pass into units.
    words: Box<[AtomicU64]>,
    /// The participants of the machine, as the form saw them: the most units of its passes.
    participants: u64,
    /// Whether each pass, by position, read an image block at its last recording, any of its
    /// units: cleared by the plan of each image that records it.
    read_blocks: Box<[AtomicBool]>,
    /// The optional passes switched off, by position: read by the plan of each image, written
    /// by the commands at any time.
    switched_off: Box<[AtomicBool]>,
    /// What the last image did with each pass, by position (`PassDecision::byte`): read by the
    /// commands at any time.
    decisions: Box<[AtomicU8]>,
    /// Whether each use of the form, by its rank in the form, was bound by a recording of its
    /// pass: what the point of service says of a use never bound (§3.6).
    bound_uses: Box<[AtomicBool]>,
    /// Whether each use of the form names, at this image, an import whose producer is gone:
    /// written by the plan, read by the recording.
    lost_uses: Box<[AtomicBool]>,
    /// The uses of the form that name an import of a version, each with the rank of the import:
    /// what the plan reads the loss of.
    import_uses: Box<[(usize, u32)]>,
    /// Whether each pass recorded once.
    recorded_once: Box<[AtomicBool]>,
    /// Whether each pass, at each of its turns of region, still has to run once with its cuts
    /// of alias on heaps a form before used: one flag per pass and per region, the object of a
    /// transient depending on the region alone; set for a form placed in the heaps of its
    /// output's form before, cleared by the gathering of the image that submits it.
    taking_over: Box<[AtomicBool]>,
    /// The first flag of each pass in `taking_over`, by position.
    taking_first: Box<[u32]>,
    /// The flags of `taking_over` still set: what spares the gathering its loop once none is.
    takes_over: AtomicU32,
    /// The stamp each pass gave at the last image planned, by position: read by the commands.
    stamps: Box<[AtomicU64]>,
    /// The images the ring of the times was asked to hold.
    timing_images: u32,
    /// The reading end of the ring of the times of the last images.
    timings: RingReader<ImageTiming>,
    /// The time of the plan of this image.
    plan_ns: AtomicU64,
    /// The time of the recording of each unit of this image, by block: each unit writes its own,
    /// the gathering sums them.
    unit_ns: Box<[AtomicU64]>,
    /// The clock of the instants of its times.
    clock: t3dd_base::MonotonicClock,
    /// The label of the range of time of the card of each pass, by position: none when
    /// `render_graph.timing.per_pass` is off.
    labels: Box<[Option<TimingLabel>]>,
    /// The facts of this image, as the plan wrote them.
    image: AtomicU64,
    /// Its stage in the conductor, by [`stage_word`].
    stage: AtomicU64,
    region: AtomicU32,
    real_extent: AtomicU64,
    /// The offset of the slice of the image blocks in the upload ring, at this image.
    block_base: AtomicU64,
    /// Where a shader reads the start of that slice, at this image: the index of the view of its
    /// region and the offset in the region.
    block_index: AtomicU32,
    block_start: AtomicU32,
    skip_unchanged: AtomicBool,
    kept: AtomicBool,
    split: AtomicBool,
    /// The service of the module, asked by each image of a form that holds image blocks: the
    /// region of the upload ring it sealed opens again there.
    service: Arc<OnceLock<ServiceRequester>>,
    /// The counts.
    pub counts: Arc<OutputCounts>,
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
pub struct OutputImageParts<'a> {
    /// The number of the form.
    pub number: u64,
    /// The outcome of the output, whose report the case of the tapes is made with.
    pub outcome: OutputOutcome,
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
    /// The neutral objects of the device.
    pub neutral: NeutralObjects,
    /// Whether an image that ran gave them their value: shared by every image of the device.
    pub neutral_filled: Arc<AtomicBool>,
    /// The switches of the plan.
    pub switches: PlanSwitches,
    /// The service of the module.
    pub service: Arc<OnceLock<ServiceRequester>>,
    /// The optional passes switched off by name, kept by the output from one form to the next.
    pub switched_off: &'a [NameKey],
    /// `render_graph.timing.per_pass`: whether each pass has a range of time of the card, named
    /// by the name of the pass.
    pub timing: bool,
    /// The images whose times are kept (R5.8).
    pub timing_images: u32,
    /// Whether the form is placed in the heaps the form before of its output used: each
    /// transient then takes its bytes over, at the first image of each case, by a cut of alias.
    pub takes_over: bool,
}

impl OutputImage {
    /// The shared state of the images of `parts.form`: its tables reserved now, off the image.
    pub fn new(parts: OutputImageParts<'_>) -> Arc<Self> {
        let passes = parts.form.passes.len();
        let plan = ImagePlan::new(&parts.form);
        let places = usize::try_from(parts.form.kept_places()).unwrap_or(0);
        let state = BoundedQueue::new(NonZeroUsize::MIN);
        let ring = SequencedRing::new(
            usize::try_from(parts.timing_images)
                .ok()
                .and_then(NonZeroUsize::new)
                .unwrap_or(NonZeroUsize::MIN),
        );
        let timings = ring.reader();
        let _ = state.push(Box::new(ImageState {
            plan,
            reused: (0..places).map(|_| None).collect(),
            broken: vec![false; passes],
            unit_counts: vec![1; passes],
            images: 0,
            planned: false,
            timing: None,
            head: None,
            fills_neutral: false,
            refused_since: None,
            timings: ring,
        }));
        let units = parts
            .form
            .passes
            .iter()
            .map(|pass| pass.max_units)
            .fold(0u32, u32::saturating_add);
        // One flag per pass and per turn of region: whether a pass takes heaps over depends on
        // its position alone, the same at each of its cases.
        let mut taking_first = Vec::with_capacity(passes);
        let mut taking_over = Vec::new();
        for (position, pass) in parts.form.passes.iter().enumerate() {
            taking_first.push(t3dd_base::saturated_u32(taking_over.len()));
            let takes = parts.takes_over
                && parts
                    .bound
                    .case(position, 0)
                    .is_some_and(|case| parts.bound.takes_over(case.rank));
            taking_over.extend((0..pass.turns()).map(|_| AtomicBool::new(takes)));
        }
        let taking_over: Box<[AtomicBool]> = taking_over.into_boxed_slice();
        // A room of lists per unit of a pass that touches a current import, none for the others.
        let mut rooms: Vec<usize> = Vec::new();
        let patch_first = parts
            .form
            .passes
            .iter()
            .enumerate()
            .map(|(position, pass)| {
                parts.form.touches_current(position).then(|| {
                    let first = t3dd_base::saturated_u32(rooms.len());
                    rooms.extend((0..pass.max_units).map(|_| position));
                    first
                })
            })
            .collect();
        let head_accesses = neutral_accesses(&parts.neutral)
            .iter()
            .chain(&parts.bound.first_layouts().accesses)
            .copied()
            .collect();
        let mut room = rooms.iter();
        let patches = BlockOutput::with_capacity(t3dd_base::saturated_u32(rooms.len()), || {
            room.next().map_or_else(CasePatch::default, |&position| {
                CasePatch::of(&parts.bound, position)
            })
        });
        Arc::new(Self {
            number: parts.number,
            outcome: parts.outcome,
            current: CurrentSlots::new(&parts.form),
            patch_first,
            patches,
            writers: ImportWriters::of(&parts.form),
            timing_images: parts.timing_images,
            bound: parts.bound,
            access: parts.access,
            slot: parts.slot,
            claims: parts.claims,
            extent: parts.extent,
            images_in_flight: parts.images_in_flight.max(1),
            neutral: parts.neutral,
            neutral_filled: parts.neutral_filled,
            head_accesses,
            state,
            pass_panics: NodeCatch::new(),
            tapes: BlockOutput::with_capacity(units, || None),
            fault: Arc::new(BoundedQueue::new(NonZeroUsize::MIN)),
            units: (0..units).map(|_| AtomicU64::new(0)).collect(),
            unit_count: AtomicU32::new(0),
            words: (0..passes).map(|_| AtomicU64::new(0)).collect(),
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
            switched_off: parts
                .form
                .passes
                .iter()
                .map(|pass| {
                    AtomicBool::new(pass.flags.optional && parts.switched_off.contains(&pass.name))
                })
                .collect(),
            decisions: (0..passes)
                .map(|_| AtomicU8::new(PassDecision::NONE_BYTE))
                .collect(),
            bound_uses: (0..parts.form.uses.len())
                .map(|_| AtomicBool::new(false))
                .collect(),
            lost_uses: (0..parts.form.uses.len())
                .map(|_| AtomicBool::new(false))
                .collect(),
            import_uses: parts
                .form
                .uses
                .iter()
                .enumerate()
                .filter(|(_, used)| {
                    parts
                        .form
                        .resource(used.resource)
                        .is_some_and(|resource| resource.version().is_some())
                })
                .map(|(at, used)| (at, used.resource))
                .collect(),
            recorded_once: (0..passes).map(|_| AtomicBool::new(false)).collect(),
            takes_over: AtomicU32::new(t3dd_base::saturated_u32(
                taking_over
                    .iter()
                    .filter(|flag| flag.load(Ordering::Relaxed))
                    .count(),
            )),
            taking_over,
            taking_first: taking_first.into_boxed_slice(),
            stamps: (0..passes).map(|_| AtomicU64::new(0)).collect(),
            timings,
            plan_ns: AtomicU64::new(0),
            unit_ns: (0..units).map(|_| AtomicU64::new(0)).collect(),
            clock: t3dd_base::MonotonicClock::start(),
            labels: parts
                .form
                .passes
                .iter()
                .map(|pass| {
                    parts
                        .timing
                        .then(|| t3dd_collections::intern(pass.name.as_str()).ok())
                        .flatten()
                        .map(TimingLabel)
                })
                .collect(),
            image: AtomicU64::new(0),
            stage: AtomicU64::new(NO_STAGE),
            region: AtomicU32::new(0),
            real_extent: AtomicU64::new(0),
            block_base: AtomicU64::new(0),
            block_index: AtomicU32::new(0),
            block_start: AtomicU32::new(0),
            skip_unchanged: AtomicBool::new(parts.switches.skip_unchanged),
            kept: AtomicBool::new(parts.switches.kept),
            split: AtomicBool::new(parts.switches.split),
            service: parts.service,
            counts: Arc::default(),
            form: parts.form,
        })
    }

    /// The form.
    pub fn form(&self) -> &CompiledRenderGraph {
        &self.form
    }

    /// The number of the form, that `ImageEnd` says.
    pub fn number(&self) -> u64 {
        self.number
    }

    /// The images the ring of its times was asked to hold.
    pub(crate) fn timing_images(&self) -> u32 {
        self.timing_images
    }

    /// Says the image played by a test left, as the nodes of the card do: its list emptied, its
    /// kept tapes back at their places.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub(crate) fn played_out(&self) {
        if let Some(list) = self.slot.take_for_new_image() {
            self.slot.put(list);
        }
        self.outcome.tapes().taken_back_for_tests(None);
    }

    /// The neutral objects its refusals and its lost imports give.
    pub(crate) fn neutral(&self) -> NeutralObjects {
        self.neutral
    }

    /// Whether an image that ran filled them: shared by every image of the device.
    pub(crate) fn neutral_filled(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.neutral_filled)
    }

    /// The form bound to the objects of the card.
    pub(crate) fn bound(&self) -> &BoundForm {
        &self.bound
    }

    /// Whether a case still has to take the heaps of the form before over.
    pub(crate) fn still_taking_over(&self) -> bool {
        self.takes_over.load(Ordering::Relaxed) > 0
    }

    /// The tape the unit `block` of this image recorded, taken out of its case.
    #[cfg(test)]
    pub(crate) fn take_tape(&self, block: u32) -> Option<CommandTape> {
        self.tapes
            .write(block, Option::take)
            .ok()
            .flatten()
            .and_then(Result::ok)
    }

    /// Loses the kept tapes the plan took back, before the gathering.
    #[cfg(test)]
    pub(crate) fn lose_taken_back(&self) {
        let _ = self.with_state(|state| state.reused.fill_with(|| None));
    }

    /// The draws of the kept tapes the plan took back, before the gathering.
    #[cfg(test)]
    pub(crate) fn taken_back_draws(&self) -> usize {
        let draws = |state: &mut ImageState| {
            state
                .reused
                .iter()
                .flatten()
                .flat_map(|kept| kept.tape().read())
                .filter(|(opcode, _)| *opcode == t3dd_gpu::Opcode::Draw)
                .count()
        };
        self.with_state(draws).unwrap_or(0)
    }

    /// The cuts the tape of the unit `block` of this image poses, read in place.
    #[cfg(test)]
    pub(crate) fn tape_cuts(&self, block: u32) -> Vec<t3dd_gpu::SyncCut> {
        self.tapes
            .write(block, |case| {
                let recorded = case.as_ref().and_then(|recorded| recorded.as_ref().ok());
                recorded.map_or_else(Vec::new, cuts_of)
            })
            .unwrap_or_default()
    }

    /// The cuts the head of this image poses, between its plan and its gathering.
    #[cfg(test)]
    pub(crate) fn head_cuts(&self) -> Vec<t3dd_gpu::SyncCut> {
        self.with_state(|state| state.head.as_ref().map_or_else(Vec::new, cuts_of))
            .unwrap_or_default()
    }

    /// The commands the head of this image records, between its plan and its gathering.
    #[cfg(test)]
    pub(crate) fn head_opcodes(&self) -> Vec<t3dd_gpu::Opcode> {
        self.with_state(|state| {
            state.head.as_ref().map_or_else(Vec::new, |head| {
                head.read().map(|(opcode, _)| opcode).collect()
            })
        })
        .unwrap_or_default()
    }

    /// The units to record at this image.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub(crate) fn unit_count(&self) -> u32 {
        self.unit_count.load(Ordering::Acquire)
    }

    /// Runs `work` while the state of the images is held, as a node of a running image holds it.
    #[cfg(test)]
    pub(crate) fn holding_the_state(&self, work: impl FnOnce()) {
        let held = self.state.pop();
        work();
        if let Some(state) = held {
            let _ = self.state.push(state);
        }
    }

    /// Takes the list of the tapes of the image away, as a fault of a node loses it, for the tests:
    /// whether one was there to take.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn lose_tapes_for_tests(&self) -> bool {
        self.slot.take().is_some()
    }

    /// The image block `name`, resolved once, off the image: what `block_address` reads at each
    /// image. `None` when the output has no block of that name.
    pub fn block_slot(&self, name: NameKey) -> Option<BlockSlot> {
        self.form
            .block_offset(name)
            .map(|offset| BlockSlot { offset })
    }

    /// The address of the image block `slot` at the image being made: its region of the upload
    /// ring and its offset, what the lock of the owner rewrites before the submission (§3.16); and
    /// where a shader reads it. Four atomic loads.
    pub fn block_address(&self, slot: BlockSlot) -> crate::record::ImageBlockAddress {
        crate::record::ImageBlockAddress {
            region: self.region.load(Ordering::Acquire),
            offset: self
                .block_base
                .load(Ordering::Acquire)
                .saturating_add(slot.offset),
            shader: UploadSpan {
                index: BindIndex(self.block_index.load(Ordering::Acquire)),
                offset: self
                    .block_start
                    .load(Ordering::Acquire)
                    .saturating_add(t3dd_base::saturated_u32_of(slot.offset)),
            },
        }
    }

    /// The import `import`, resolved once, off the image: what `holds_content` reads at each
    /// image. `None` when the form has no import of that name.
    pub fn content_slot(&self, import: NameKey) -> Option<ContentSlot> {
        let (import, written) = self
            .writers
            .imports
            .iter()
            .enumerate()
            .find(|(_, written)| written.name == import)?;
        // Every import declares the use it leaves for.
        let leave = self.form.resource(written.resource)?.leave?.access();
        let mut left = OutputLastWrite {
            layout: leave.layout,
            stages: leave.stages,
            accesses: leave.accesses,
        };
        let writers = self.writers.positions.get(written.writers.clone())?;
        for used in writers
            .iter()
            .flat_map(|&position| self.form.uses_at(position))
            .filter(|used| used.resource == written.resource && used.access.writes)
        {
            left.stages = left.stages.with(used.access.stages);
            left.accesses = left.accesses.with(used.access.accesses);
        }
        Some(ContentSlot { import, left })
    }

    /// Whether the import `slot` holds its content once the image being made ran: its last
    /// writer recorded, took its tape back, or was skipped because nothing changed. A writer
    /// switched off or not due leaves the word to the one before it; an import no pass writes at
    /// this image holds none. An image the card did not run whole keeps it, with what the skipped
    /// commands lack (`ImageLoss::Incomplete`): an object gone for good never freezes a window.
    /// A pass laid over what others draw (`PassSetBuilder::overlay_texture`) leaves the word to the
    /// one before it too: what it adds is no image.
    /// Read by the nodes after the plan: one atomic load per writer.
    pub fn holds_content(&self, slot: ContentSlot) -> bool {
        let positions = self
            .writers
            .imports
            .get(slot.import)
            .and_then(|import| self.writers.positions.get(import.writers.clone()))
            .unwrap_or(&[]);
        for &position in positions.iter().rev() {
            if self
                .form
                .pass_at(position)
                .is_some_and(|pass| pass.flags.laid_over)
            {
                continue;
            }
            match self.decision(position) {
                Some(
                    PassDecision::Record
                    | PassDecision::Reuse
                    | PassDecision::Skip(SkipReason::Unchanged),
                ) => return true,
                Some(PassDecision::Skip(SkipReason::Optional | SkipReason::NotDue)) => {}
                Some(PassDecision::Skip(
                    SkipReason::Unread | SkipReason::ImportLost | SkipReason::ImportAbsent,
                ))
                | None => return false,
            }
        }
        false
    }

    /// The texture of the import `slot` the image being made draws into, as its plan read it:
    /// `None` for an empty cell, and for an import whose texture is no cell. Its owner compares it
    /// with the one it holds as it shows the image. Read as `holds_content`: three atomic loads.
    pub fn texture_read(&self, slot: ContentSlot) -> Option<t3dd_gpu::TextureId> {
        let import = self.writers.imports.get(slot.import)?;
        self.current
            .texture(import.resource)
            .map(|current| current.texture)
    }

    /// Sets the switches of the plan, read at the next image.
    pub fn set_switches(&self, switches: PlanSwitches) {
        self.skip_unchanged
            .store(switches.skip_unchanged, Ordering::Relaxed);
        self.kept.store(switches.kept, Ordering::Relaxed);
        self.split.store(switches.split, Ordering::Relaxed);
    }

    /// Switches the optional pass `pass` on or off for the images that follow, taken at the next
    /// image, even while one runs: its position, and whether its state changed.
    ///
    /// # Errors
    ///
    /// `render_graph.unknown_resource` for a pass the form does not hold;
    /// `render_graph.not_optional` for a pass that is not optional.
    pub fn switch_pass(&self, pass: NameKey, off: bool) -> Result<(u32, bool), RenderGraphError> {
        let position = self.form.optional_pass(pass)?;
        let before = self
            .switched_off
            .get(position)
            .is_some_and(|slot| slot.swap(off, Ordering::Relaxed));
        Ok((t3dd_base::saturated_u32(position), before != off))
    }

    /// Whether the pass at `position` recorded once.
    pub(crate) fn recorded(&self, position: usize) -> bool {
        self.recorded_once
            .get(position)
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
    }

    /// The uses of the pass at `position` never bound by its recordings, each by its rank in it:
    /// off the image. A target is posed by the graph itself, never bound by the code of its
    /// pass: never said.
    pub(crate) fn unbound_uses(&self, position: usize) -> impl Iterator<Item = u32> + '_ {
        let uses = self
            .form
            .pass_at(position)
            .map_or(0..0, |pass| pass.uses.clone());
        uses.enumerate().filter_map(move |(rank, at)| {
            let target = self
                .form
                .uses
                .get(at)
                .is_some_and(|used| used.kind.is_target());
            let bound = self
                .bound_uses
                .get(at)
                .is_some_and(|flag| flag.load(Ordering::Relaxed));
            (!bound && !target).then(|| t3dd_base::saturated_u32(rank))
        })
    }

    /// What the last image did with the pass at `position`; `None` before the first image. Read
    /// at any time, an image running or not.
    pub fn decision(&self, position: usize) -> Option<PassDecision> {
        self.decisions
            .get(position)
            .and_then(|byte| PassDecision::of_byte(byte.load(Ordering::Relaxed)))
    }

    /// The facts of the image the plan wrote.
    pub(crate) fn facts(&self) -> ImageFacts {
        let image = self.image.load(Ordering::Acquire);
        ImageFacts {
            image,
            form: self.number,
            extent: t3dd_base::pair_of_word(self.real_extent.load(Ordering::Acquire)),
            capacity: self.form.capacity(),
            region: self.region.load(Ordering::Acquire),
            case: u32::try_from(image % u64::from(self.images_in_flight)).unwrap_or(0),
            layer: t3dd_base::low_half(image),
        }
    }

    /// The node of the plan: claims the cases of the image, plans it, writes the plan of the
    /// recording; `EndRun` when the image cannot run (its cases refused, the device ending).
    pub(crate) fn plan(&self, image: Option<NumberedImage>) -> ExclusiveOutcome {
        let watch = t3dd_base::ThreadStopwatch::start();
        let outcome = self
            .with_state(|state| self.plan_with(state, image))
            .unwrap_or_else(|| self.lose(ImageLoss::Interrupted));
        // Only an image that runs on has times to keep.
        if outcome == ExclusiveOutcome::Continue {
            self.plan_ns.store(watch.elapsed().0, Ordering::Relaxed);
        }
        outcome
    }

    /// Runs `work` on the state of the images, taken for the time of it; `None` when another
    /// holds it (an image runs).
    fn with_state<R>(&self, work: impl FnOnce(&mut ImageState) -> R) -> Option<R> {
        let state = self.state.pop()?;
        Some(put_back(
            state,
            |state| work(state),
            |state| {
                let _ = self.state.push(state);
            },
        ))
    }

    /// Runs `node`, an exclusive node of the graph, `what`: its panic loses the image and fails its
    /// run, which its form is blamed for.
    fn node_caught(
        &self,
        panics: &NodeCatch,
        what: &str,
        node: &mut dyn FnMut() -> ExclusiveOutcome,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let mut outcome = ExclusiveOutcome::EndRun;
        panics
            .once(
                crate::codes::NODE_PANICKED,
                format_args!("`{what}`"),
                &mut || outcome = node(),
            )
            .inspect_err(|_| {
                self.lose(ImageLoss::Interrupted);
            })?;
        Ok(outcome)
    }

    /// Counts the image lost, says why, and ends its run.
    fn lose(&self, loss: ImageLoss) -> ExclusiveOutcome {
        OutputCounts::add(&self.counts.images_lost, 1);
        self.outcome.lose(loss);
        ExclusiveOutcome::EndRun
    }

    /// The plan, its state held.
    fn plan_with(&self, state: &mut ImageState, image: Option<NumberedImage>) -> ExclusiveOutcome {
        // The first words of the image: how the one before ended is read, then forgotten.
        let (before, last) = self.outcome.begin(self.number, || {
            self.access
                .enter()
                .is_some_and(|device| self.current.any_replaced(&device))
        });
        // One the card cut for a command it does not encode ran for the rest, and lacks that one at
        // each recording: what it noted stands.
        let ran = before
            .lost
            .is_none_or(|lost| lost == ImageLoss::PathBlocked);
        self.current.settle(ran.then_some(last));
        // An image planned that never left recorded nothing on the card: what the tables say
        // unchanged was never drawn.
        if core::mem::take(&mut state.planned) {
            if !ran {
                state.plan.forget_all();
            } else if self.takes_over.load(Ordering::Relaxed) > 0 {
                // The facts of that image still, none of this one being written yet.
                self.took_over(state, &self.facts());
            }
        }
        // The head leaves with the rest: an image that lacks a command posed it all the same, unless
        // the card refused it whole, which `Incomplete` does not tell from an object gone.
        let head_ran = before
            .lost
            .is_none_or(|lost| lost.went_to_its_end() && lost != ImageLoss::Incomplete);
        self.bound.first_layouts().settle(&before, head_ran);
        // An image of another form came between: how that one ended is lost, and another fills again.
        if core::mem::take(&mut state.fills_neutral) && head_ran && before.form == self.number {
            self.neutral_filled.store(true, Ordering::Relaxed);
        }
        state.images += 1;
        let given = image.map(|image| image.number.0);
        let number = given.unwrap_or(state.images);
        // The kept tapes a lost image left taken: given up, never gathered by a later image.
        for case in &mut state.reused {
            *case = None;
        }
        state.head = None;
        let Some(device) = self.access.enter() else {
            return self.lose(ImageLoss::DeviceEnded);
        };
        // Its kept tapes hold the ranges of timing of their recording: recorded again when what is
        // asked of them changed.
        let timing = device.recorded_timing();
        if state
            .timing
            .replace(timing)
            .is_some_and(|last| last != timing)
        {
            state.plan.forget_all();
        }
        let regions = u64::from(device.upload_ring().regions().max(1));
        let claim = self.claims.fetch_add(1, Ordering::Relaxed);
        let region = u32::try_from(claim % regions).unwrap_or(0);
        // A refusal from here on gives the claim back: the next image takes the same region, in
        // turn; only when no other claim came between (one image of the device at a time keeps
        // it so; should another have come, nothing is undone, the turn moves on). The reserves a
        // claim took stay with their region, free for its next image (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.10).
        let unclaim = |loss| {
            let _ = self.claims.compare_exchange(
                claim.wrapping_add(1),
                claim,
                Ordering::Relaxed,
                Ordering::Relaxed,
            );
            self.lose(loss)
        };
        if device.claim_image_cases(region).is_err() {
            return unclaim(ImageLoss::NoReserve);
        }
        // The region held before anything is recorded, whatever the form takes from it: recorded in a
        // region not open, every command that takes from it would be skipped, and the image shown black.
        if !device.hold_image_region(region) {
            // A region whose end no one could prove is the fault of a node of the card, not a reserve
            // taken: a card that fails each submission fails its output at the bound, and says it.
            let in_doubt = device.upload_ring().is_in_doubt(region);
            return unclaim(if in_doubt {
                ImageLoss::Interrupted
            } else {
                ImageLoss::NoReserve
            });
        }
        self.region.store(region, Ordering::Release);
        let _held = RegionOfAPanic(self);
        // The head of the image: the neutral objects of the device given their value, until an image
        // that did it ran (R1.30); the textures made with the form laid out, until an image that did it
        // ran, of this form or of one made on the same textures; then the slice of its image blocks,
        // taken from the upload ring of its region, each block written by its author or by the lock
        // of the owner: nothing written here. A slice no shader reads yet (the views of the ring not
        // written) loses the image, as a region not open does.
        let first = self.bound.first_layouts().due(self.number);
        let fills = !self.neutral_filled.load(Ordering::Relaxed);
        if self.form.block_bytes() > 0 || first.is_some() || fills {
            // The neutral objects come first in the list, then the textures laid out.
            let start = if fills { 0 } else { NEUTRAL_ACCESSES };
            let end = if first.is_some() {
                self.head_accesses.len()
            } else {
                NEUTRAL_ACCESSES
            };
            let head = PassHeader {
                accesses: self.head_accesses.get(start..end).unwrap_or_default(),
                ..PassHeader::main(
                    t3dd_base::saturated_u32(self.form.passes.len()),
                    PassRegion::image(region),
                )
            };
            let bytes = usize::try_from(self.form.block_bytes()).unwrap_or(usize::MAX);
            let taken = device.begin_copy(&head).and_then(|mut recorder| {
                if fills {
                    fill_neutral(&mut recorder, &self.neutral, has_layouts(self.form.api))?;
                }
                if let Some(first) = first {
                    recorder.cuts(&first.cuts);
                }
                let slice = if bytes > 0 {
                    let range = recorder.upload(bytes, &mut |_| {})?;
                    Some((range.offset, recorder.upload_span(&range)?))
                } else {
                    None
                };
                Ok((slice, recorder.finish()?))
            });
            let leaves = taken.is_ok();
            match taken {
                Ok((slice, tape)) => {
                    if let Some((base, shader)) = slice {
                        self.block_base.store(base, Ordering::Release);
                        self.block_index.store(shader.index.0, Ordering::Release);
                        self.block_start.store(shader.offset, Ordering::Release);
                    }
                    state.head = Some(tape);
                    state.fills_neutral = fills;
                }
                // Nothing of the image leaves: its region is given back with its claim, and the
                // ring grows for the blocks it refused.
                Err(_) => device.abandon_upload_region(region),
            }
            // The region this image seals, or just gave back, opens again at the point of service.
            if let Some(service) = self.service.get() {
                service.request();
            }
            if !leaves {
                return unclaim(ImageLoss::NoReserve);
            }
        }
        drop(device);
        let capacity = self.form.capacity();
        let asked = self.extent.read();
        let extent = [asked[0].min(capacity[0]), asked[1].min(capacity[1])];
        self.image.store(number, Ordering::Release);
        self.stage.store(stage_word(image), Ordering::Relaxed);
        self.real_extent
            .store(t3dd_base::word_of_pair(extent), Ordering::Release);
        let facts = self.facts();
        let switches = PlanSwitches {
            skip_unchanged: self.skip_unchanged.load(Ordering::Relaxed),
            kept: self.kept.load(Ordering::Relaxed),
            split: self.split.load(Ordering::Relaxed),
        };
        let ImageState {
            plan,
            reused,
            broken,
            unit_counts,
            planned,
            ..
        } = state;
        *planned = true;
        broken.fill(false);
        self.cut_units(unit_counts, switches.split);
        let slot = &self.slot;
        plan.plan(
            &self.form,
            &facts,
            switches,
            &self.switched_off,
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
        self.current.write(
            |resource| plan.current(resource),
            |resource| plan.first_running(&self.form, resource),
        );
        // The imports whose producer the plan found gone, read through the neutral texture at
        // this image.
        for &(at, resource) in &self.import_uses {
            if let Some(flag) = self.lost_uses.get(at) {
                flag.store(plan.lost(resource), Ordering::Relaxed);
            }
        }
        let units = plan.units();
        for (at, &unit) in units.iter().enumerate() {
            if let Some(word) = self.units.get(at) {
                word.store(unit, Ordering::Relaxed);
            }
            let (position, _, _) = ImagePlan::unit_of(unit);
            let position = usize::try_from(position).unwrap_or(usize::MAX);
            if let Some(words) = self.words.get(position) {
                words.store(0, Ordering::Relaxed);
            }
            if let Some(flag) = self.read_blocks.get(position) {
                flag.store(false, Ordering::Relaxed);
            }
        }
        for (position, (byte, stamp)) in self.decisions.iter().zip(&self.stamps).enumerate() {
            let decision = plan
                .decision(position)
                .map_or(PassDecision::NONE_BYTE, PassDecision::byte);
            byte.store(decision, Ordering::Relaxed);
            stamp.store(plan.stamp(position), Ordering::Relaxed);
        }
        let count = t3dd_base::saturated_u32(units.len());
        self.unit_count.store(count, Ordering::Release);
        if self.tapes.begin(count).is_err() || self.patches.begin(self.patches.capacity()).is_err()
        {
            self.give_region_back();
            return self.lose(ImageLoss::Interrupted);
        }
        let counts = plan.counts();
        let counters = &self.counts;
        counters.count_image(given);
        OutputCounts::add(&counters.recorded, u64::from(counts.recorded));
        OutputCounts::add(&counters.kept, u64::from(counts.kept));
        OutputCounts::add(&counters.skipped, u64::from(counts.skipped));
        OutputCounts::add(&counters.skipped_absent, u64::from(counts.absent));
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
    /// the words it recorded at its last recording; at most its most units; one when `split`
    /// (`render_graph.record.split`) is off or nothing was measured.
    fn cut_units(&self, counts: &mut [u32], split: bool) {
        if !split {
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
                t3dd_base::saturated_u32_of(words.div_ceil(target)).clamp(1, pass.max_units)
            } else {
                1
            };
        }
    }

    /// Records the unit `block` of the plan into its case of the output, on `device` (none: the
    /// device ends) for the image of `facts`.
    pub(crate) fn record(&self, block: u32, device: Option<&GpuDevice>, facts: ImageFacts) {
        let watch = t3dd_base::ThreadStopwatch::start();
        self.record_unit(block, device, facts);
        if let Some(slot) = self
            .unit_ns
            .get(usize::try_from(block).unwrap_or(usize::MAX))
        {
            slot.store(watch.elapsed().0, Ordering::Relaxed);
        }
    }

    /// `record`, untimed.
    fn record_unit(&self, block: u32, device: Option<&GpuDevice>, facts: ImageFacts) {
        let word = self
            .units
            .get(usize::try_from(block).unwrap_or(usize::MAX))
            .map_or(u64::MAX, |word| word.load(Ordering::Relaxed));
        let (position, unit, units) = ImagePlan::unit_of(word);
        let tape = device.ok_or(crate::codes::DEVICE_ENDED).and_then(|device| {
            let position = usize::try_from(position).unwrap_or(usize::MAX);
            let mut recorded = Err(crate::codes::PASS_PANICKED);
            // Its fault is the one written before its code runs.
            let _ = self.pass_panics.caught(
                crate::codes::PASS_PANICKED,
                format_args!("the recording of a pass"),
                &mut || recorded = self.record_pass(device, facts, position, unit, units),
            );
            recorded
        });
        if let (Ok(tape), Some(words)) = (
            tape.as_ref(),
            self.words
                .get(usize::try_from(position).unwrap_or(usize::MAX)),
        ) {
            words.fetch_add(tape.words(), Ordering::Relaxed);
        }
        let _ = self.tapes.write(block, |case| *case = Some(tape));
    }

    /// Records the unit `unit` of `units` of the pass at `position`, from the lists of its case;
    /// from lists of its own, the textures of this image in their places, when it touches a
    /// current import.
    fn record_pass(
        &self,
        device: &GpuDevice,
        facts: ImageFacts,
        position: usize,
        unit: u32,
        units: u32,
    ) -> Result<CommandTape, ErrorCode> {
        let pass = self
            .form
            .pass_at(position)
            .ok_or(crate::codes::PASS_UNBOUND)?;
        let case = self
            .bound
            .case(position, ImagePlan::case_of(pass, &facts))
            .ok_or(crate::codes::PASS_UNBOUND)?;
        let at = (position, unit, units);
        let Some(first) = self.patch_first.get(position).copied().flatten() else {
            return self.record_case(device, facts, at, pass, &case);
        };
        self.patches
            .write(first.saturating_add(unit), |patch| {
                let case = patch.fill(&case, &self.current, position);
                self.record_case(device, facts, at, pass, &case)
            })
            .unwrap_or_else(|error| Err(error.code()))
    }

    /// Records the unit `unit` of `units` of the pass `pass` at `position`: the cuts of its entry at
    /// its first unit, its code, the cuts of its exit at its last unit; a render pass cut into
    /// units suspended at the end of each unit but the last and resumed at the start of each but
    /// the first. The fault of its code first, then an image block no shader reads yet, then the refusal
    /// of the card, when it failed.
    fn record_case(
        &self,
        device: &GpuDevice,
        facts: ImageFacts,
        (position, unit, units): (usize, u32, u32),
        pass: &FormPass,
        case: &BoundCase<'_>,
    ) -> Result<CommandTape, ErrorCode> {
        let header = PassHeader {
            pass: t3dd_base::saturated_u32(position),
            queue: QueueRole::Main,
            region: PassRegion::image(facts.region),
            accesses: case.accesses(),
        };
        let first = unit == 0;
        let last = unit.saturating_add(1) >= units;
        let recorder = match pass.kind {
            PassKind::Render => device.begin_render(
                &RenderPassDesc {
                    colors: case.colors,
                    depth: case.depth,
                    resumes: !first,
                    suspends: !last,
                },
                &header,
            ),
            PassKind::Compute => device.begin_compute(&header),
            PassKind::Copy => device.begin_copy(&header),
        };
        let mut recorder = recorder.map_err(|error| error.code())?;
        if !first {
            recorder.continues_pass();
        } else {
            let taking_over = self
                .taking_over_flag(pass, position, &facts)
                .is_some_and(|flag| flag.load(Ordering::Relaxed));
            recorder.cuts(if taking_over {
                case.taking_over
            } else {
                case.entry()
            });
        }
        let label = self.labels.get(position).copied().flatten();
        if let Some(label) = label {
            recorder.begin_timing(label);
        }
        let mut ctx = PassContext {
            recorder,
            contribution: pass.contribution,
            pass: pass.local,
            name: pass.name,
            bound: case.bound,
            neutral: self.neutral,
            blocks: self.form.blocks_at(position),
            block_base: self.block_base.load(Ordering::Acquire),
            pipelines: &pass.pipelines,
            facts,
            read_block: Cell::new(false),
            block_fault: None,
            refused: Cell::new(0),
            bound_uses: self.bound_uses.get(pass.uses.clone()).unwrap_or(&[]),
            lost_uses: self.lost_uses.get(pass.uses.clone()).unwrap_or(&[]),
            uses: self.form.uses_at(position),
            current: &self.current,
        };
        // The items of the unit: an even share of the items of the pass, contiguous.
        let items = u64::from(pass.items.max(1));
        let share = |unit: u32| {
            t3dd_base::saturated_u32_of(items * u64::from(unit) / u64::from(units.max(1)))
        };
        let recorded = pass.record.record(&mut ctx, share(unit)..share(unit + 1));
        OutputCounts::add(&self.counts.tokens_refused, u64::from(ctx.refused.get()));
        if ctx.read_block.get()
            && let Some(flag) = self.read_blocks.get(position)
        {
            flag.store(true, Ordering::Relaxed);
        }
        // Read first: written once in the life of the form, never at each image.
        if let Some(flag) = self.recorded_once.get(position)
            && !flag.load(Ordering::Relaxed)
        {
            flag.store(true, Ordering::Relaxed);
        }
        let block_fault = ctx.block_fault;
        let mut recorder = ctx.recorder;
        if label.is_some() {
            recorder.end_timing();
        }
        if last {
            recorder.exit_cuts(case.exit());
        }
        let tape = recorder.finish().map_err(|error| error.code());
        recorded
            .map_err(|fault| fault.code)
            .and(block_fault.map_or(Ok(()), Err))
            .and(tape)
    }

    /// The node of the gathering: the tapes in the order of submission, the kept ones at their
    /// places; a fault skips its group, and loses the image when the group reaches what leaves
    /// the graph.
    pub(crate) fn gather(&self) -> ExclusiveOutcome {
        let watch = t3dd_base::ThreadStopwatch::start();
        let _held = RegionOfAPanic(self);
        self.with_state(|state| {
            let outcome = self.gather_with(state);
            if outcome == ExclusiveOutcome::Continue {
                self.note_times(state, watch.elapsed().0);
            } else {
                self.give_region_back();
            }
            outcome
        })
        .unwrap_or_else(|| self.lose(ImageLoss::Interrupted))
    }

    /// Gives back the region of the upload ring of an image lost once its cases were claimed, before
    /// anything of it was submitted: kept, a loss at each image would hold every region, and the ring
    /// would never grow for the upload a pass was refused. Asks the point of service, which opens it
    /// again.
    pub(crate) fn give_region_back(&self) {
        if let Some(device) = self.access.enter() {
            device.abandon_upload_region(self.region.load(Ordering::Acquire));
        }
        if let Some(service) = self.service.get() {
            service.request();
        }
    }

    /// Why an image is lost once a pass on which it depends failed: the device that ends; its
    /// passes, when one of its faults `blames` them; the upload ring, when one `waits` for room in
    /// it; what they read, replaced or not there yet, otherwise.
    fn fault_loss(&self, blames: bool, waits: bool) -> ImageLoss {
        if self.access.enter().is_none() {
            ImageLoss::DeviceEnded
        } else if blames {
            ImageLoss::PassFault
        } else if waits {
            ImageLoss::NoReserve
        } else {
            ImageLoss::Retaken
        }
    }

    /// What the upload ring has left in `region` for the pushed data of the tapes of this image, its
    /// passes ended. Once per image: a few loads.
    fn room_for_pushed(&self, region: u32) -> u64 {
        self.access
            .enter()
            .map_or(u64::MAX, |device| device.upload_room(region))
    }

    /// Asks the point of service that grows the upload ring when `region` refused anything to an image
    /// that leaves, to a pass that went on without its bytes included: no pass has to. An image lost
    /// asks it as it gives its region back. Once per image: a few atomic operations.
    fn ask_for_room(&self, region: u32) {
        if self
            .access
            .enter()
            .is_some_and(|device| device.upload_ring().has_refused(region))
            && let Some(service) = self.service.get()
        {
            service.request();
        }
    }

    /// Refuses the tape of a pass whose pushed data `region` has no room for: encoded, its commands
    /// would be skipped and the image shown without them. The ring grows for `bytes`, those of the tape
    /// and those the tapes before it are to take, of which the ring knows nothing yet.
    fn refuse_pushed(&self, region: u32, bytes: u64) -> ErrorCode {
        if let Some(device) = self.access.enter() {
            device.refuse_pushed(region, bytes);
        }
        t3dd_gpu::codes::UPLOAD_FULL
    }

    /// Whether a pass that failed by `code` was refused room in `region` while the upload ring is to
    /// grow: it is not at fault, whatever pass it is. `since`, the look for a larger ring at the first
    /// such fault in a row, is written by it. Asked of a fault only.
    fn waits_for_room(&self, region: u32, code: ErrorCode, since: &mut Option<RingLook>) -> bool {
        code == t3dd_gpu::codes::UPLOAD_FULL
            && self.access.enter().is_some_and(|device| {
                let ring = device.upload_ring();
                ring.makes_room(region, *since.get_or_insert_with(|| ring.look()))
            })
    }

    /// Whether a pass refused room in an upload ring that can grow no more is not at fault: a pass of
    /// the form sends by parts, and makes more room at the next image. Once it can send no less, a form
    /// on trial with the one proved before it kept behind gives its place back; any other keeps it: given
    /// up, nothing better would draw. Asked of a fault only.
    fn excuses_want_of_room(&self, can_send_less: bool) -> bool {
        self.sends_by_parts() && (can_send_less || !self.outcome.has_form_before())
    }

    /// Whether a pass of the form sends by parts what it has. Asked of a fault only.
    fn sends_by_parts(&self) -> bool {
        self.form
            .passes
            .iter()
            .any(|pass| !pass.record.blames(t3dd_gpu::codes::UPLOAD_FULL))
    }

    /// Whether the pass at `position` failed by `code` for a texture replaced during the image
    /// alone: the card says the object gone, or destroyed and not retired yet, and the pass
    /// itself touches a current import published again since the plan read it. Any other fault is
    /// its own, whatever its owner publishes meanwhile.
    fn failed_for_a_replacement(&self, position: usize, code: ErrorCode) -> bool {
        let gone = [
            t3dd_gpu::codes::STALE_HANDLE,
            t3dd_gpu::codes::USE_AFTER_DESTROY,
        ];
        gone.contains(&code)
            && self
                .form
                .uses_at(position)
                .iter()
                .any(|used| self.current.retaken(used.resource))
    }

    /// Writes the times of this image into the ring of the times, the oldest replaced, by the
    /// node of the gathering: the times of its units summed, each slot emptied for the next
    /// image.
    fn note_times(&self, state: &mut ImageState, gather_ns: u64) {
        let units = usize::try_from(self.unit_count.load(Ordering::Acquire)).unwrap_or(0);
        let record_ns = self
            .unit_ns
            .iter()
            .take(units)
            .map(|slot| slot.swap(0, Ordering::Relaxed))
            .fold(0u64, u64::saturating_add);
        let image = self.image.load(Ordering::Relaxed);
        state.timings.push(ImageTiming {
            image,
            numbered: numbered_of(self.stage.load(Ordering::Relaxed), image),
            at_ns: self.clock.now().0,
            plan_ns: self.plan_ns.load(Ordering::Relaxed),
            record_ns,
            gather_ns,
        });
    }

    /// The device its passes run on, held for a reading off the image; `None` once it ends.
    pub(crate) fn device(&self) -> Option<t3dd_gpu::ImageUse<'_>> {
        self.access.enter()
    }

    /// Visits the times of the last images kept, the newest first: at most `images`, none older
    /// than `window_ns` behind the newest, none overwritten while read. Off the image.
    pub fn timings(&self, images: usize, window_ns: u64, mut visit: impl FnMut(ImageTiming)) {
        let newest = self.timings.newest();
        let mut first = None;
        for sequence in (1..=newest).rev().take(images.min(self.timings.capacity())) {
            let RingRead::Record(timing) = self.timings.get(sequence) else {
                break;
            };
            let first = *first.get_or_insert(timing.at_ns);
            if first.saturating_sub(timing.at_ns) > window_ns {
                break;
            }
            visit(timing);
        }
    }

    /// The stamp the pass at `position` gave at the last image planned; `None` before, or for a
    /// pass without a stamp of its own (`Stamp::ALWAYS`).
    pub fn last_stamp(&self, position: usize) -> Option<u64> {
        self.decision(position)?;
        self.stamps
            .get(position)
            .map(|stamp| stamp.load(Ordering::Relaxed))
            .filter(|&stamp| stamp != crate::record::Stamp::ALWAYS.0)
    }

    /// The words the tape of the pass at `position` held at its last recording, its units
    /// together.
    pub fn tape_words(&self, position: usize) -> u64 {
        self.words
            .get(position)
            .map_or(0, |words| words.load(Ordering::Relaxed))
    }

    /// `held`, whether the list of the image held the tape of `pass`: a list full is a fault of the
    /// pass, as a tape refused (`gpu.tape_full`; `gpu.tape.tapes_per_image` is the one to raise).
    fn pushed(&self, pass: &FormPass, held: bool) -> bool {
        if !held {
            self.note_fault(pass.name, t3dd_gpu::codes::TAPE_FULL);
        }
        held
    }

    /// Counts the pass `pass` at fault, and notes why for the next point of service: the first
    /// since the last one, the count says the others.
    fn note_fault(&self, pass: NameKey, code: ErrorCode) {
        OutputCounts::add(&self.counts.faults, 1);
        let _ = self.fault.push(PassFault { pass, code });
    }

    /// What the point of service reads of its images.
    pub(crate) fn notes(&self) -> ImageNotes {
        ImageNotes {
            counts: Arc::clone(&self.counts),
            fault: Arc::clone(&self.fault),
        }
    }

    /// The gathering, its state held.
    fn gather_with(&self, state: &mut ImageState) -> ExclusiveOutcome {
        let Some(list) = self.slot.take_for_new_image() else {
            return self.lose(if self.access.enter().is_none() {
                ImageLoss::DeviceEnded
            } else {
                ImageLoss::TapesLost
            });
        };
        put_back(
            list,
            |list| self.gather_into(state, list),
            |list| self.slot.put(list),
        )
    }

    /// `gather_with`, into the list of the image.
    fn gather_into(&self, state: &mut ImageState, list: &mut ImageTapes) -> ExclusiveOutcome {
        let can_send_less = self.outcome.take_can_send_less();
        if let Some(head) = state.head.take()
            && list.push(ImageTape::Recorded(head)).is_err()
        {
            return self.lose(self.fault_loss(true, false));
        }
        let facts = self.facts();
        let kept_on = self.kept.load(Ordering::Relaxed);
        let mut block = 0u32;
        let mut lost = false;
        let mut blames = false;
        let mut room = self.room_for_pushed(facts.region);
        // The pushed data the tapes gathered are to take, which no refusal counted yet.
        let mut promised = 0u64;
        let mut waits = false;
        for position in 0..self.form.passes.len() {
            let Some(pass) = self.form.pass_at(position) else {
                continue;
            };
            let decision = state.plan.decision(position);
            if matches!(decision, Some(PassDecision::Skip(_)) | None) {
                continue;
            }
            if decision == Some(PassDecision::Record) {
                // The tapes of an older encoding give their places to the new ones: left there,
                // they would come back for the new encoding at the next image. Here, once the list
                // is taken: that of an image lost gave its kept tapes back to their places.
                for unit in 0..pass.max_units {
                    if let Some(place) = ImagePlan::kept_place(&self.form, position, &facts, unit) {
                        drop(self.slot.take_kept(place));
                    }
                }
            }
            for unit in 0..state.plan.units_of(position) {
                let place =
                    ImagePlan::kept_place(&self.form, position, &facts, unit).unwrap_or(u32::MAX);
                let broken = state.broken.get(position).copied().unwrap_or(false);
                // Why no tape comes: what its recording noted, or none where one was due.
                let mut refused = crate::codes::PASS_UNBOUND;
                let tape = if decision == Some(PassDecision::Record) {
                    let taken = self.tapes.write(block, Option::take).ok().flatten();
                    block += 1;
                    taken
                        .and_then(|taken| taken.map_err(|code| refused = code).ok())
                        .map(Gathered::Recorded)
                } else {
                    refused = crate::codes::KEPT_TAPE_MISSING;
                    state
                        .reused
                        .get_mut(usize::try_from(place).unwrap_or(usize::MAX))
                        .and_then(Option::take)
                        .map(Gathered::Kept)
                };
                // Its pushed data are taken from what the uploads of the image left.
                let tape = tape.filter(|_| !broken).filter(|tape| {
                    let bytes = tape.pushed_bytes();
                    promised = promised.saturating_add(bytes);
                    if let Some(left) = room.checked_sub(bytes) {
                        room = left;
                        return true;
                    }
                    refused = self.refuse_pushed(facts.region, core::mem::take(&mut promised));
                    false
                });
                let Some(tape) = tape else {
                    // A fault, or a pass that reads one: skipped with what reads it, recorded
                    // again at the next image.
                    if !broken {
                        self.note_fault(pass.name, refused);
                        let full = refused == t3dd_gpu::codes::UPLOAD_FULL;
                        if full {
                            self.outcome.note_short_of_room();
                        }
                        if self.waits_for_room(facts.region, refused, &mut state.refused_since) {
                            waits = true;
                        } else if full && self.excuses_want_of_room(can_send_less) {
                            waits = true;
                            self.outcome.note_without_room(pass.name);
                        } else {
                            blames |= (full || pass.record.blames(refused))
                                && !self.failed_for_a_replacement(position, refused);
                        }
                    }
                    state.plan.forget(&self.form, position);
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
                    Gathered::Kept(kept) => {
                        self.pushed(pass, self.slot.push_kept(list, place, kept).is_ok())
                    }
                    Gathered::Recorded(tape) => {
                        let reads_block = self
                            .read_blocks
                            .get(position)
                            .is_some_and(|flag| flag.load(Ordering::Relaxed));
                        // A tape that took heaps over, or the first entry of a texture, carries
                        // cuts its next images need not.
                        let keeps = kept_on
                            && state.plan.stamped(position)
                            && !reads_block
                            && !tape.writes_readback()
                            && !self.taking_over_at(pass, position, &facts)
                            && !self.current.takes_a_first_entry(position);
                        if keeps {
                            match tape.keep() {
                                Ok(kept) => self
                                    .pushed(pass, self.slot.push_kept(list, place, kept).is_ok()),
                                Err(error) => {
                                    OutputCounts::add(&self.counts.keep_refused, 1);
                                    self.note_fault(pass.name, error.code());
                                    state.plan.forget(&self.form, position);
                                    false
                                }
                            }
                        } else {
                            self.pushed(pass, list.push(ImageTape::Recorded(tape)).is_ok())
                        }
                    }
                };
                if !pushed {
                    blames = true;
                    lost |= pass.writes_root;
                    // Not submitted: what took heaps over is taken over again.
                    if let Some(flag) = state.broken.get_mut(position) {
                        *flag = true;
                    }
                }
            }
        }
        if lost {
            return self.lose(self.fault_loss(blames, waits));
        }
        state.refused_since = None;
        self.ask_for_room(facts.region);
        self.current.note_entries(self.outcome.image(), |position| {
            Self::submitted(state, position)
        });
        self.outcome.gathered();
        ExclusiveOutcome::Continue
    }

    /// Whether the pass `pass` at `position` takes, at the image `facts`, the heaps of the form
    /// before over: its case has not run yet.
    fn taking_over_at(&self, pass: &FormPass, position: usize, facts: &ImageFacts) -> bool {
        self.takes_over.load(Ordering::Relaxed) > 0
            && self
                .taking_over_flag(pass, position, facts)
                .is_some_and(|flag| flag.load(Ordering::Relaxed))
    }

    /// The flag of `taking_over` of the pass `pass` at `position` for the region of the image
    /// `facts`.
    fn taking_over_flag(
        &self,
        pass: &FormPass,
        position: usize,
        facts: &ImageFacts,
    ) -> Option<&AtomicBool> {
        let first = self.taking_first.get(position)?;
        let at = first.checked_add(facts.region % pass.turns())?;
        self.taking_over.get(usize::try_from(at).ok()?)
    }

    /// Whether the pass at `position` recorded at the image of `state` and its tapes are in its
    /// list.
    fn submitted(state: &ImageState, position: usize) -> bool {
        state.plan.decision(position) == Some(PassDecision::Record)
            && !state.broken.get(position).copied().unwrap_or(true)
    }

    /// Clears the cases that took the heaps of the form before over at the image `facts`, which left
    /// for the card: each pass recorded and not broken. By the plan of the next image, which reads
    /// how that one ended: lost after its gathering, its cuts never ran, and are due again. Off once
    /// none is left.
    fn took_over(&self, state: &ImageState, facts: &ImageFacts) {
        for (position, pass) in self.form.passes.iter().enumerate() {
            if Self::submitted(state, position)
                && self
                    .taking_over_flag(pass, position, facts)
                    .is_some_and(|flag| flag.swap(false, Ordering::Relaxed))
            {
                self.takes_over.fetch_sub(1, Ordering::Relaxed);
            }
        }
    }
}

/// The cuts `tape` poses.
#[cfg(test)]
fn cuts_of(tape: &CommandTape) -> Vec<t3dd_gpu::SyncCut> {
    tape.read()
        .filter(|(opcode, _)| *opcode == t3dd_gpu::Opcode::Cuts)
        .flat_map(|(_, words)| t3dd_gpu::read_cuts(words))
        .collect()
}

/// The region of the upload ring an image claimed, given back when a panic of the node that holds
/// this goes on past it: its image is lost, and nothing of it leaves.
struct RegionOfAPanic<'a>(&'a OutputImage);

impl Drop for RegionOfAPanic<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.give_region_back();
        }
    }
}

/// Runs `work` on `held`, then gives it back by `back`, whatever way `work` ends: a panic of a node
/// goes on after it, and costs its image, not what the next one needs.
fn put_back<T, R>(mut held: T, work: impl FnOnce(&mut T) -> R, back: impl FnOnce(T)) -> R {
    // Unwind safe: the next image starts what it reads of `held` again.
    let result = catch_unwind(AssertUnwindSafe(|| work(&mut held)));
    back(held);
    result.unwrap_or_else(|panic| resume_unwind(panic))
}

/// A tape of a pass on its way into the list.
enum Gathered {
    Recorded(CommandTape),
    Kept(KeptTape),
}

impl Gathered {
    /// What its pushed data take of the upload ring at the encoding. Kept for a tape that has a native
    /// form too, which takes none: found stale at the plan of the card, its tape is encoded in this
    /// image, and needs its room.
    fn pushed_bytes(&self) -> u64 {
        match self {
            Self::Recorded(tape) => tape.pushed_bytes(),
            Self::Kept(kept) => kept.tape().pushed_bytes(),
        }
    }
}

/// The node of the plan.
struct PlanImageTask(Arc<OutputImage>, NodeCatch);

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
            .map(|input| NumberedImage::of(input));
        self.0
            .node_caught(&self.1, NODE_NAMES[0], &mut || self.0.plan(image))
    }
}

/// The node of the recording: one block per unit to record, the longest first.
struct RecordPassesTask(Arc<OutputImage>);

impl FrameTask for RecordPassesTask {
    fn plan(&self, _input: &PlanInput) -> WorkPlan {
        self.0.pass_panics.begin();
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
struct GatherTapesTask(Arc<OutputImage>, NodeCatch);

impl ExclusiveTask for GatherTapesTask {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let _zone = t3dd_profiling::cpu_zone!("render_graph.gather");
        self.0
            .node_caught(&self.1, NODE_NAMES[2], &mut || self.0.gather())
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
    let mut nodes = hooks.head(image);
    nodes.push(exclusive(
        plan,
        Box::new(PlanImageTask(Arc::clone(image), NodeCatch::new())),
    ));
    nodes.push(NodeSpec::new(
        record,
        module,
        NodeKind::Parallel(Box::new(RecordPassesTask(Arc::clone(image)))),
    ));
    nodes.push(exclusive(
        gather,
        Box::new(GatherTapesTask(Arc::clone(image), NodeCatch::new())),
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
    nodes.extend(hooks.before_submit(image));
    nodes.push(exclusive(submit, Box::new(SubmitTask::new(&image.access))));
    nodes.push(exclusive(
        take_back,
        Box::new(TakeBackTapesTask::new(&image.access, &image.slot)),
    ));
    nodes.extend(hooks.after_submit(image));
    for (before, node) in nodes.iter_mut().skip(1).enumerate() {
        node.order.push(OrderConstraint::After(before));
    }
    let compiled = compiler
        .compile_graph(GraphSpec::new("render_graph.image", nodes))
        .map_err(|error| error.code())?;
    compiled.bind(&mut ()).map_err(|error| error.error.code)
}
