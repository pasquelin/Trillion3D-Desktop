//! The times of the card (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/015-gpu-temps-gpu-marqueurs-diagnostic-en.md` §3.21): the ranges of timing a tape opens and
//! closes (`PassRecorder::begin_timing`, `end_timing`), timed by the card itself.
//!
//! **The way of a timestamp.** At each `begin_timing` and `end_timing` the realization has the
//! card write its clock; once the batch is ended, never before, it hands the timestamps back
//! (`DeviceBackend::take_timestamps`), oldest first on each native queue, into a buffer of
//! `gpu.readback.slots` places the device reserved at its opening. Nothing waits for the card: a
//! timestamp of a batch not ended stays with the realization until a later service point.
//!
//! **At the service point** of the module (`GpuDevice::serve_timing`), off the image, on one
//! thread: the clock of the card is calibrated once per `gpu.timing.calibration_ms`
//! (`calibrate`); each begin is paired with its end on its queue, by a stack of
//! `gpu.readback.slots` open ranges per native queue, reserved at the opening; a range is brought
//! to the monotonic clock and, if `gpu.timing.scopes` keeps its depth, written in the history, a
//! ring of one writer read without lock (`SequencedRing`) of `gpu.timing.history_images` ×
//! `gpu.timing.ranges_per_image` places of 56 bytes: `gpu.timing.history_ms` of images at the
//! rate of the displays, whatever it is, resized at a service point when that rate moves, at
//! most `gpu.timing.range_history_bytes` (a ceiling of safety, its cuts counted). The tape
//! records no range `gpu.timing.scopes` drops (`PassRecorder::begin_timing`), and no
//! calibration is made while it is `off`: `off` costs nothing. The ranges of the outer depth on the main queue, summed by image, give the time of
//! the card of the last image of each output, one place per output (`gpu.timing.outputs`),
//! which the node of its next image deposits as `FrameLoad::gpu_ns`; the last image of any
//! output is the newest of those places. A range always lies in one
//! tape, so in one batch: a begin left open when its queue moves to another submission lost its
//! end, and is dropped and counted.
//!
//! **The image of a range.** The node that submits an image notes, for each native queue it
//! submitted on, the value of the submission and the image (its output for its whole life, the
//! place of its stage and the generation of that place, and the number the conductor gave it;
//! `note_image`); a list deposited behind a held token is noted by the drainer of its queue once
//! it has its value (`note_drained_image`). Each writer has its own ring of
//! `gpu.readback.slots` marks, of one writer each (the node's, and one per native queue for its
//! drainer), as a tracer keeps one ring per processor: no writer ever finds another's ring
//! borrowed. The service point reads the two rings of a queue when it moves to a new
//! submission, and again, only the marks noted since, at each range while the image is absent
//! (the node notes it once the realization took the submission, which may end first), so each
//! range carries the image it timed, and the time of an image sums its ranges by that number. A
//! submission outside an image (a background one) has no number.
//!
//! **The profiler.** One timeline per native queue, asked once, at the first calibration: taken
//! from those the process keeps by rank when one was made for the same interface and the same
//! stated period, else made; set again at each calibration; given back when the device drops,
//! never thrown (the profiler makes at most 255 timelines in a run and frees none). Each range
//! kept opens and closes its zone there, by its label, with the ticks of the card. Without the
//! option `instrumentation` of the profiler, all of it is nothing.
//!
//! Nothing here allocates once the device is open, nothing locks on the way of an image: the
//! part of the service point is borrowed without waiting (a second service point at once, which
//! the module never makes, would find it borrowed and leave); the timelines of the process are
//! locked at the first calibration and at the drop of a device only.

pub(crate) mod calibrate;
pub(crate) mod card;

use core::num::{NonZeroU32, NonZeroUsize};
use core::sync::atomic::{
    AtomicBool, AtomicI64, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering, fence,
};
use std::sync::Mutex;

use atomic_refcell::AtomicRefCell;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{
    FrameIndex, HasErrorCode, MonotonicClock, NS_PER_MS, Nanos, low_half, saturated_u32,
    saturated_u64,
};
use t3dd_collections::{FixedRecord, NameId, RingRead, RingReader, SequencedRing};
use t3dd_journal::journal;
use t3dd_profiling::{GpuApi, GpuClock, GpuTimeline};
use t3dd_reflect::Reflect;

pub use calibrate::{ClockSample, TickPeriod};
pub use card::{CardImage, CardPass, CardTimes};

use crate::backend::DeviceBackend;
use crate::backend::objects::NativeQueue;
use crate::device::GpuDevice;
use crate::model::error::GpuError;
use crate::model::identity::GpuApiLevel;
use crate::module::GPU_CHANNEL;
use crate::queue::QueueRole;
use crate::retire::widen;
use crate::settings::timing::{GpuTimingSettings, TimingScopes};
use crate::tape::format::TimingLabel;
use crate::timing::calibrate::Calibration;

/// What a timestamp of the card marks.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TimestampMark {
    /// The beginning of a range of timing, with its label.
    Begin(TimingLabel),
    /// The end of the last range opened on its queue.
    End,
    /// The same end, of a range the card did not time apart from its neighbours, and why. Its length
    /// says nothing.
    EndUntimed(Untimed),
}

/// Why the card did not time a range apart from its neighbours.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Reflect)]
#[reflect(name = "gpu.untimed")]
pub enum Untimed {
    /// It lies between two draws of a render pass, where a card by tiles dates nothing: its beginning
    /// and its end were written at the same place, once the pass ended. `gpu.timing.split_passes`
    /// has the pass cut there, for a measure.
    #[default]
    InsideRenderPass,
    /// The card gives the time of each submission alone (the range `gpu.commit`), never that of a
    /// pass inside it.
    WholeSubmission,
}

impl Untimed {
    /// It in a sentence, its word first, for a command that answers with a reason.
    pub const fn why(self) -> &'static str {
        match self {
            Self::InsideRenderPass => {
                "`inside_render_pass`: the graphics card times the render pass as a whole, not each \
                 effect inside it; `gpu.timing.split_passes` cuts the pass, for a measure"
            }
            Self::WholeSubmission => {
                "`whole_submission`: the graphics card gives the time of each whole submission, not \
                 that of a pass"
            }
        }
    }
}

/// One timestamp the card wrote, handed back by the realization once its batch ended.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct GpuTimestamp {
    /// The native queue of its batch.
    pub queue: NativeQueue,
    /// The value its batch's submission signals on that queue.
    pub value: u64,
    /// What it marks.
    pub mark: TimestampMark,
    /// The clock of the card, in its ticks.
    pub ticks: u64,
}

impl GpuTimestamp {
    /// A place of a buffer of timestamps, before a realization writes it.
    pub(crate) const EMPTY: Self = Self {
        queue: NativeQueue(0),
        value: 0,
        mark: TimestampMark::End,
        ticks: 0,
    };
}

/// An image of the conductor: its output for the whole life of the stage, and the number the
/// conductor gave the image, since each output numbers its own images.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct NumberedImage {
    /// The place of its output stage among the stages (`OutputId::to_raw`).
    pub output: u16,
    /// The generation of that place: a stage that takes the place again has a higher one, so
    /// that it never shares the images nor the time of the stage before.
    pub generation: u32,
    /// The number of the image.
    pub number: FrameIndex,
}

/// Fixed (format): the bits of the place of an output in the word of its identity, below its
/// generation.
const OUTPUT_PLACE_BITS: u32 = u16::BITS;

impl NumberedImage {
    /// The image of `input`, as its submission numbers it: who keeps this number finds its times.
    pub fn of(input: &t3dd_frame::conductor::ImageInput) -> Self {
        Self {
            output: input.output().to_raw(),
            generation: input.output_generation(),
            number: input.image,
        }
    }

    /// The identity of its output for its whole life, in one word: its generation above its
    /// place, never past 48 bits.
    pub fn output_key(&self) -> u64 {
        u64::from(self.generation) << OUTPUT_PLACE_BITS | u64::from(self.output)
    }

    /// The image `number` of the output of identity `key`.
    pub fn of_key(key: u64, number: FrameIndex) -> Self {
        Self {
            output: u16::try_from(key & SHORT_MASK).unwrap_or(0),
            generation: u32::try_from(key >> OUTPUT_PLACE_BITS).unwrap_or(0),
            number,
        }
    }
}

/// One range of timing closed, on the monotonic clock of the engine.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TimedRange {
    /// Its label.
    pub label: TimingLabel,
    /// The native queue it ran on.
    pub queue: NativeQueue,
    /// The value of the submission of its batch on that queue.
    pub value: u64,
    /// The image it timed; `None` for a submission outside an image.
    pub image: Option<NumberedImage>,
    /// The ranges it was opened inside of.
    pub depth: u32,
    /// The instant the card began it.
    pub begin: Nanos,
    /// The instant the card ended it.
    pub end: Nanos,
    /// Why the card did not time it (`TimestampMark::EndUntimed`), its length then not a time;
    /// `None` when it did.
    pub untimed: Option<Untimed>,
}

impl TimedRange {
    /// Its length in nanoseconds; `None` when the card did not time it.
    pub(crate) fn nanos(&self) -> Option<u64> {
        self.untimed
            .is_none()
            .then(|| self.end.0.saturating_sub(self.begin.0))
    }

    /// What it adds to the time of the card of its image, `main` being the main queue: its length at
    /// the outer depth there; `None` for any other range, and for one the card did not time.
    pub(crate) fn image_nanos(&self, main: NativeQueue) -> Option<u64> {
        self.nanos()
            .filter(|_| self.depth == 0 && self.queue == main)
    }
}

/// Fixed (format): where the queue starts in the first word of a range kept in the history.
const QUEUE_SHIFT: u32 = 32;
/// Fixed (format): where the depth starts in the first word of a range kept in the history.
const DEPTH_SHIFT: u32 = 48;
/// Fixed (format): the bits of the queue in that word.
const SHORT_MASK: u64 = 0xFFFF;
/// Fixed (format): the bits of the depth in that word, below why it is not timed.
const DEPTH_MASK: u64 = 0x3FFF;
/// Fixed (format): where the reason of a range the card did not time starts in that word, its last
/// two bits: zero for a range timed.
const UNTIMED_SHIFT: u32 = 62;
/// Fixed (format): the code of [`Untimed::InsideRenderPass`] there.
const INSIDE_RENDER_PASS: u64 = 1;
/// Fixed (format): the code of [`Untimed::WholeSubmission`] there.
const WHOLE_SUBMISSION: u64 = 2;
/// Fixed (format): the number of the image of a range outside an image.
const NO_IMAGE: u64 = u64::MAX;

/// A range as the history keeps it: its label by its number, read back by `KeptRange::range`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct KeptRange {
    /// The number of its label.
    label: u32,
    /// Its native queue.
    queue: u32,
    /// The value of the submission of its batch.
    value: u64,
    /// The identity of the output of its image (`NumberedImage::output_key`).
    output: u64,
    /// The number of its image, `NO_IMAGE` outside an image.
    image: u64,
    /// Its depth.
    depth: u32,
    /// Its beginning, in nanoseconds.
    begin: u64,
    /// Its end, in nanoseconds.
    end: u64,
    /// Why the card did not time it.
    untimed: Option<Untimed>,
}

impl KeptRange {
    /// `range` as the history keeps it.
    fn of(range: &TimedRange) -> Self {
        Self {
            label: range.label.0.raw(),
            queue: range.queue.0,
            value: range.value,
            output: range.image.map_or(0, |image| image.output_key()),
            image: match range.image {
                Some(image) => image.number.0,
                None => NO_IMAGE,
            },
            depth: range.depth,
            begin: range.begin.0,
            end: range.end.0,
            untimed: range.untimed,
        }
    }

    /// The range kept, its label read back from the table of names, which only grows: `None`
    /// only for a number no name has, which a range written never carries.
    fn range(self) -> Option<TimedRange> {
        Some(TimedRange {
            label: TimingLabel(NameId::from_raw(self.label)?),
            queue: NativeQueue(self.queue),
            value: self.value,
            image: (self.image != NO_IMAGE)
                .then(|| NumberedImage::of_key(self.output, FrameIndex(self.image))),
            depth: self.depth,
            begin: Nanos(self.begin),
            end: Nanos(self.end),
            untimed: self.untimed,
        })
    }
}

/// Fixed (format): the words of a range kept: its head (label, queue, depth), value, beginning,
/// end, image, output.
const KEPT_RANGE_WORDS: usize = 6;

/// Fixed (format): the words of a mark of an image: its head (queue, output), value, image.
const IMAGE_MARK_WORDS: usize = 3;

/// The words of `words`, as many as `N`, missing ones zero.
fn words_of<const N: usize>(words: &[u64]) -> [u64; N] {
    let mut all = [0; N];
    for (to, from) in all.iter_mut().zip(words) {
        *to = *from;
    }
    all
}

impl FixedRecord for KeptRange {
    const WORDS: usize = KEPT_RANGE_WORDS;
    type Words = [u64; Self::WORDS];
    const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

    fn to_words(&self, out: &mut [u64]) {
        let queue = u64::from(self.queue) & SHORT_MASK;
        let depth = u64::from(self.depth) & DEPTH_MASK;
        let untimed = match self.untimed {
            None => 0,
            Some(Untimed::InsideRenderPass) => INSIDE_RENDER_PASS,
            Some(Untimed::WholeSubmission) => WHOLE_SUBMISSION,
        };
        let words = [
            u64::from(self.label)
                | queue << QUEUE_SHIFT
                | depth << DEPTH_SHIFT
                | untimed << UNTIMED_SHIFT,
            self.value,
            self.begin,
            self.end,
            self.image,
            self.output,
        ];
        for (out, word) in out.iter_mut().zip(words) {
            *out = word;
        }
    }

    fn from_words(words: &[u64]) -> Self {
        let [head, value, begin, end, image, output] = words_of::<KEPT_RANGE_WORDS>(words);
        let bits = |shift: u32, mask: u64| u32::try_from(head >> shift & mask).unwrap_or(0);
        Self {
            label: low_half(head),
            queue: bits(QUEUE_SHIFT, SHORT_MASK),
            value,
            output,
            image,
            depth: bits(DEPTH_SHIFT, DEPTH_MASK),
            begin,
            end,
            untimed: match head >> UNTIMED_SHIFT {
                INSIDE_RENDER_PASS => Some(Untimed::InsideRenderPass),
                WHOLE_SUBMISSION => Some(Untimed::WholeSubmission),
                _ => None,
            },
        }
    }
}

/// What the node that submits an image notes per native queue: the value of the submission and
/// the image it carries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct ImageMark {
    /// The native queue.
    queue: u32,
    /// The value of the submission on it.
    value: u64,
    /// The image.
    image: NumberedImage,
}

impl FixedRecord for ImageMark {
    const WORDS: usize = IMAGE_MARK_WORDS;
    type Words = [u64; Self::WORDS];
    const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

    fn to_words(&self, out: &mut [u64]) {
        // The identity of an output holds 48 bits: the queue takes the 16 below.
        let words = [
            u64::from(self.queue) & SHORT_MASK | self.image.output_key() << OUTPUT_PLACE_BITS,
            self.value,
            self.image.number.0,
        ];
        for (out, word) in out.iter_mut().zip(words) {
            *out = word;
        }
    }

    fn from_words(words: &[u64]) -> Self {
        let [head, value, number] = words_of::<IMAGE_MARK_WORDS>(words);
        Self {
            queue: u32::try_from(head & SHORT_MASK).unwrap_or(0),
            value,
            image: NumberedImage::of_key(head >> OUTPUT_PLACE_BITS, FrameIndex(number)),
        }
    }
}

/// Fixed (format): the name of the timeline of each native queue in the profiler, by its rank.
const TIMELINE_NAMES: [&str; QueueRole::COUNT] = [
    "gpu native queue 0",
    "gpu native queue 1",
    "gpu native queue 2",
    "gpu native queue 3",
];

/// The interface whose zones the profiler lays out like those of `api`.
const fn profiler_api(api: GpuApiLevel) -> GpuApi {
    match api {
        GpuApiLevel::Metal4 | GpuApiLevel::Metal3 => GpuApi::Metal,
        GpuApiLevel::D3d12Sm66 => GpuApi::Direct3D12,
        GpuApiLevel::Vulkan13 | GpuApiLevel::Vulkan14 | GpuApiLevel::Reference => GpuApi::Vulkan,
    }
}

/// The time of the card of one image: its ranges of the outer depth on the main queue, summed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct GpuImageTime {
    /// The image.
    pub image: NumberedImage,
    /// The value of the submission of the image on the main queue.
    pub value: u64,
    /// The nanoseconds the card spent in its ranges.
    pub gpu_ns: u64,
    /// The instant the card ended its last range.
    pub end: Nanos,
}

/// What `gpu.timing.get` says of the clock of the card and of the ranges, besides the ranges.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct TimingCounts {
    /// The calibrations done since the opening.
    pub calibrations: u64,
    /// The calibrations left because every sample, up to `gpu.timing.calibration_tries`, stayed
    /// wider than `gpu.timing.calibration_max_deviation_ns`: the calibration before kept, the
    /// next try `gpu.timing.calibration_ms` later.
    pub calibrations_refused: u64,
    /// The calibrations whose measured period drifted past `gpu.timing.drift_tolerance_ppm`:
    /// the stated period taken back.
    pub drift_fallbacks: u64,
    /// Whether the realization calibrates its clock; until it does, no range is read.
    pub calibration_carried: bool,
    /// Whether the realization refused to calibrate it: this card gives no time, and none is to
    /// come. False until it was asked.
    pub gives_no_time: bool,
    /// The drift of the clock of the card from its stated period, in parts per billion.
    pub drift_ppb: i64,
    /// The deviation of the last calibration, in nanoseconds.
    pub deviation_ns: u64,
    /// The period of a tick, in nanoseconds per tick in fixed point 32.32.
    pub period_fixed: u64,
    /// The ranges written in the history since the opening.
    pub ranges: u64,
    /// The timestamps dropped: an end without a begin, a begin whose end never came, a begin
    /// past the open ranges a queue holds, a timestamp read before any calibration.
    pub dropped: u64,
    /// The timestamps the realization could not keep (`DeviceBackend::timestamps_lost`): the
    /// rest of their submission dropped with them.
    pub lost_by_realization: u64,
    /// The marks of images not noted because their ring was found borrowed: each ring has one
    /// writer (the node of an image, or the drainer of one native queue), so only a writer
    /// that breaks that rule makes one; their ranges carry no image.
    pub marks_lost: u64,
    /// The places of outputs taken from another living output, `gpu.timing.outputs` full; the
    /// place of a stage whose place a later stage took (a generation higher) is taken again
    /// without being counted.
    pub outputs_replaced: u64,
    /// The places of the history of the ranges now.
    pub history_places: u64,
    /// The images the history of the ranges holds now.
    pub images_held: u32,
    /// Whether `gpu.timing.range_history_bytes` cut the size of the history the settings ask
    /// (`gpu.timing.history_images` × `gpu.timing.ranges_per_image`).
    pub history_capped: bool,
    /// The sizes of the history that ceiling cut since the opening.
    pub history_cuts: u64,
}

/// Fixed (structure): what `calibration_carried` holds before the first calibration.
const CARRIED_UNKNOWN: u8 = 0;
/// Fixed (structure): what `calibration_carried` holds once the realization calibrated.
const CARRIED: u8 = 1;
/// Fixed (structure): what `calibration_carried` holds once the realization refused.
const NOT_CARRIED: u8 = 2;

/// Fixed (structure): the readings of a publication the node of an image tries before it keeps
/// what its image held: the service point writes one in a few nanoseconds, a second reading
/// finds it whole.
const IMAGE_READ_TRIES: u32 = 2;

/// Fixed (format): the bytes of a place of the history of the ranges: the six words of a range
/// and the sequence word of its slot.
pub(crate) const RANGE_PLACE_BYTES: usize = (KEPT_RANGE_WORDS + 1) * size_of::<u64>();

/// Fixed (standard): the timelines the profiler makes in a run, at most (`tracy-client` 0.19,
/// `Client::new_gpu_context`: an error past 255 contexts made during the life of the process,
/// none ever freed). The stack of a rank holds as many, reserved once: a timeline given back
/// always finds its place.
const PROFILER_TIMELINES_MOST: usize = 255;

/// The timelines of the profiler of the process, by the rank of their native queue, each with
/// the interface and the stated period it was made for: a device takes, at its first
/// calibration, one of its rank made for the same two, and gives it back when it drops, so that
/// a device opened again makes none, and two devices open at once each keep theirs. Locked at
/// the first calibration and at the drop of a device only.
static TIMELINES: [Mutex<Vec<PooledTimeline>>; QueueRole::COUNT] =
    [const { Mutex::new(Vec::new()) }; QueueRole::COUNT];

/// A timeline of the profiler given back to the process.
struct PooledTimeline {
    /// The interface the profiler lays it out as.
    api: GpuApi,
    /// The stated period of a tick it was made with, in fixed point 32.32.
    period_fixed: u64,
    /// The timeline.
    timeline: GpuTimeline,
}

/// Fixed (structure): the ring of marks the node that submits an image writes; the ring of the
/// drainer of the deposits of the native queue of rank `q` follows, at `q + 1`.
const NODE_MARKS: usize = 0;

/// Fixed (structure): the rings of marks one native queue reads: the node's, and the one of
/// its drainer.
const MARK_RINGS_PER_QUEUE: usize = 2;

/// The ring of marks of the drainer of the deposits of `queue`.
fn drained_marks(queue: NativeQueue) -> usize {
    widen(queue.0) + 1
}

/// The open ranges of one native queue, and the submission they belong to.
struct QueueRanges {
    /// The begins not ended yet, outermost first: their label, ticks, and whether a zone of the
    /// profiler was opened for it. `gpu.readback.slots` places, reserved at the opening.
    open: Vec<OpenRange>,
    /// The begins past the places, ended by the next ends before any open one.
    beyond: u32,
    /// The value of the submission the open ranges belong to.
    value: u64,
    /// The image of that submission, read from the marks; looked for again while absent, among
    /// the marks noted since the last look only.
    image: Option<NumberedImage>,
    /// The newest mark the last look for `image` read, in the node's ring and in the ring of
    /// the drainer of the queue.
    marks_seen: [u64; MARK_RINGS_PER_QUEUE],
    /// Its timeline in the profiler, taken at the first calibration.
    timeline: Option<GpuTimeline>,
    /// The stated period its timeline was made with, in fixed point 32.32.
    timeline_period: u64,
}

/// A range begun and not ended yet.
#[derive(Clone, Copy)]
struct OpenRange {
    /// Its label.
    label: TimingLabel,
    /// The ticks of its beginning.
    ticks: u64,
    /// Whether a zone of the profiler is open for it.
    zone: bool,
}

impl QueueRanges {
    /// Opens a zone of the profiler for a range of `label` begun at `ticks`; whether one opened.
    fn open_zone(&mut self, label: TimingLabel, ticks: u64) -> bool {
        let Some(timeline) = self.timeline.as_mut() else {
            return false;
        };
        let Some(slot) = timeline.begin_named_zone(label.0.text()) else {
            return false;
        };
        let _ = timeline.resolve(slot, ticks_of(ticks));
        true
    }

    /// Closes the innermost zone of the profiler at `ticks`.
    fn close_zone(&mut self, ticks: u64) {
        if let Some(timeline) = self.timeline.as_mut()
            && let Some(slot) = timeline.end_zone()
        {
            let _ = timeline.resolve(slot, ticks_of(ticks));
        }
    }

    /// Drops the ranges left open, their zones closed where they began; their count.
    fn drop_open(&mut self) -> u64 {
        let lost = saturated_u64(self.open.len()).saturating_add(u64::from(self.beyond));
        while let Some(open) = self.open.pop() {
            if open.zone {
                self.close_zone(open.ticks);
            }
        }
        self.beyond = 0;
        lost
    }
}

/// Ticks of the card as the profiler takes them; past its range, its highest.
fn ticks_of(ticks: u64) -> i64 {
    i64::try_from(ticks).unwrap_or(i64::MAX)
}

/// The image being summed for one place of output, at the service point.
#[derive(Clone, Copy, Default)]
struct OutputSum {
    /// The image, once one range of it arrived.
    image: Option<GpuImageTime>,
    /// Whether it changed since it was published.
    changed: bool,
    /// The service point that last wrote it: the place written the longest ago is taken again.
    used: u64,
}

/// The time of one image published by the service point and read without lock: a sequence lock
/// of one writer, odd while written.
#[derive(Default)]
struct PublishedImage {
    sequence: AtomicU64,
    output: AtomicU64,
    number: AtomicU64,
    value: AtomicU64,
    gpu_ns: AtomicU64,
    end: AtomicU64,
}

impl PublishedImage {
    /// Publishes `image`: by the service point alone.
    fn publish(&self, image: &GpuImageTime) {
        // Odd while written, the fence keeping every word after the odd number, the even number
        // published last.
        let sequence = self.sequence.load(Ordering::Relaxed);
        self.sequence.store(sequence + WRITING, Ordering::Relaxed);
        fence(Ordering::Release);
        self.output
            .store(image.image.output_key(), Ordering::Relaxed);
        self.number.store(image.image.number.0, Ordering::Relaxed);
        self.value.store(image.value, Ordering::Relaxed);
        self.gpu_ns.store(image.gpu_ns, Ordering::Relaxed);
        self.end.store(image.end.0, Ordering::Relaxed);
        self.sequence
            .store(sequence + WRITING + WRITING, Ordering::Release);
    }

    /// The image published, never a mix of two; `None` before the first. `tries` readings at
    /// most, then `None`: the node of an image never spins; `None` reads until a whole one,
    /// for a command off the image.
    fn read(&self, tries: Option<u32>) -> Option<GpuImageTime> {
        let mut left = tries;
        loop {
            let sequence = self.sequence.load(Ordering::Acquire);
            if sequence == 0 {
                return None;
            }
            if sequence & WRITING == 0 {
                let image = GpuImageTime {
                    image: NumberedImage::of_key(
                        self.output.load(Ordering::Relaxed),
                        FrameIndex(self.number.load(Ordering::Relaxed)),
                    ),
                    value: self.value.load(Ordering::Relaxed),
                    gpu_ns: self.gpu_ns.load(Ordering::Relaxed),
                    end: Nanos(self.end.load(Ordering::Relaxed)),
                };
                fence(Ordering::Acquire);
                if self.sequence.load(Ordering::Relaxed) == sequence {
                    return Some(image);
                }
            }
            match left.as_mut() {
                Some(left) if *left <= 1 => return None,
                Some(left) => *left -= 1,
                None => core::hint::spin_loop(),
            }
        }
    }
}

/// The part of the service point: borrowed by it alone, without waiting.
struct TimingServe {
    /// The timestamps the realization hands back, `gpu.readback.slots` places.
    taken: Box<[GpuTimestamp]>,
    /// One per native queue.
    queues: Box<[QueueRanges]>,
    /// The map from the ticks of the card, once calibrated.
    calibration: Option<Calibration>,
    /// The instant of the last calibration, or of the last one refused: the next is due
    /// `gpu.timing.calibration_ms` later.
    calibrated_at: Option<Nanos>,
    /// The history, written here alone.
    history: SequencedRing<KeptRange>,
    /// The size the history was last settled to (the places asked, `history_images` ×
    /// `ranges_per_image`, and those taken under its ceiling): a change of it, cut or not, is
    /// settled once.
    history_size: HistorySize,
    /// The history of the new size, made and filled at a service point whose swap a command
    /// reading the history put off: kept, filled again with what came since, swapped at a next
    /// one, never made again for the same size.
    history_ready: Option<ReadyHistory>,
    /// The images being summed, one per place of output (`gpu.timing.outputs`).
    sums: Box<[OutputSum]>,
    /// The service points served.
    serves: u64,
    /// Whether `gpu.timing.scopes` was `off` at the service point before: no calibration while
    /// it is, one at once when it is no more.
    was_off: bool,
    /// The interface the profiler lays the timelines out as.
    api: GpuApi,
    /// Whether the timelines were taken or made, at the first calibration: one the profiler
    /// refused is asked no more.
    timelines_asked: bool,
}

/// A history of a new size, waiting for its swap.
struct ReadyHistory {
    /// The ring, its places the new size.
    ring: SequencedRing<KeptRange>,
    /// The sequence of the newest range of the old history copied in it.
    copied: u64,
}

/// The size of the history of the ranges: `images` × `per_image` places asked, at most
/// `ceiling`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct HistorySize {
    /// The places asked, before the ceiling.
    asked: usize,
    /// The places taken: those asked, at most the ceiling, at least one.
    places: NonZeroUsize,
}

impl HistorySize {
    fn of(images: u32, per_image: NonZeroU32, ceiling: usize) -> Self {
        let asked = widen(images).saturating_mul(widen(per_image.get()));
        Self {
            asked,
            places: NonZeroUsize::new(asked.min(ceiling)).unwrap_or(NonZeroUsize::MIN),
        }
    }

    /// Whether the ceiling cut it.
    const fn capped(self) -> bool {
        self.asked > self.places.get()
    }
}

/// The times of the card of a device: made at its opening, served at the service point of the
/// module, read by `gpu.timing.get` and by the node of each image.
pub(crate) struct DeviceTiming {
    /// The part of the service point.
    serve: AtomicRefCell<TimingServe>,
    /// The history, read without lock; borrowed for the instant of a resize alone.
    history: AtomicRefCell<RingReader<KeptRange>>,
    /// The marks of the images, one ring per writer (`NODE_MARKS`, then one per native queue for
    /// the drainer of its deposits), each borrowed without waiting by its one writer.
    marks: Box<[AtomicRefCell<SequencedRing<ImageMark>>]>,
    /// The marks, read by the service point, ring by ring.
    marks_read: Box<[RingReader<ImageMark>]>,
    /// The native queue of the main queue, whose ranges time an image.
    main: NativeQueue,
    /// The images the history of the ranges holds: its places ÷ `gpu.timing.ranges_per_image`.
    images_held: AtomicU32,
    /// `gpu.timing.ranges_per_image` at the opening.
    ranges_per_image: NonZeroU32,
    /// `gpu.timing.history_images`, carried at each change.
    history_images: AtomicU32,
    /// `gpu.timing.range_history_bytes` ÷ 56, carried at each change: the most places.
    history_ceiling: AtomicUsize,
    /// Whether `gpu.timing.range_history_bytes` cut the size of the history now.
    history_capped: AtomicBool,
    /// The sizes of the history `gpu.timing.range_history_bytes` cut since the opening.
    history_cuts: AtomicU64,
    /// `gpu.timing.scopes`, carried at each change.
    scopes: AtomicU8,
    /// `gpu.timing.split_passes`, carried at each change.
    split_passes: AtomicBool,
    /// `gpu.timing.calibration_ms`, carried at each change.
    calibration_ms: AtomicU32,
    /// `gpu.timing.calibration_max_deviation_ns`, carried at each change.
    max_deviation_ns: AtomicU32,
    /// `gpu.timing.calibration_tries`, carried at each change.
    calibration_tries: AtomicU32,
    /// `gpu.timing.drift_tolerance_ppm`, carried at each change.
    drift_tolerance_ppm: AtomicU32,
    /// The last image timed of each output, one place per output (`gpu.timing.outputs`).
    outputs: Box<[PublishedImage]>,
    /// Whether the realization calibrates its clock.
    calibration_carried: AtomicU8,
    /// The calibrations since the opening.
    calibrations: AtomicU64,
    /// The calibrations left for a sample too wide.
    calibrations_refused: AtomicU64,
    /// The calibrations whose drift took the stated period back.
    drift_fallbacks: AtomicU64,
    /// The drift of the last calibration, in parts per billion.
    drift_ppb: AtomicI64,
    /// The deviation of the last calibration.
    deviation_ns: AtomicU64,
    /// The slope of the last calibration, in fixed point.
    period_fixed: AtomicU64,
    /// The ranges written in the history.
    ranges: AtomicU64,
    /// The timestamps dropped.
    dropped: AtomicU64,
    /// The marks of images not noted.
    marks_lost: AtomicU64,
    /// The places of outputs taken again.
    outputs_replaced: AtomicU64,
    /// For the tests: the rings of marks read.
    #[cfg(test)]
    pub(crate) rings_read: AtomicU64,
}

impl DeviceTiming {
    /// The times of a device of `natives` native queues whose main queue is `main`, spoken in
    /// `api`, with `slots` places of timestamps, of open ranges per queue and of marks of images
    /// (`gpu.readback.slots`) and `settings`: every place reserved now; the history of the
    /// ranges of `gpu.timing.range_history_bytes`, never more.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a setting outside its range.
    pub(crate) fn new(
        (natives, main): (u32, NativeQueue),
        api: GpuApiLevel,
        slots: NonZeroUsize,
        settings: &GpuTimingSettings,
    ) -> Result<Self, GpuError> {
        let per_image = settings.ranges_per_image()?;
        let history_images = settings.history_images()?;
        let ceiling = settings.range_history_ceiling()?;
        let size = HistorySize::of(history_images.get(), per_image, ceiling);
        let calibration_ms = settings.calibration_ms()?;
        let max_deviation_ns = settings.calibration_max_deviation_ns()?;
        let calibration_tries = settings.calibration_tries()?;
        let drift_tolerance_ppm = settings.drift_tolerance_ppm()?;
        let outputs = settings.outputs()?;
        let history = SequencedRing::new(size.places);
        let reader = history.reader();
        let rings: Vec<SequencedRing<ImageMark>> =
            (0..=natives).map(|_| SequencedRing::new(slots)).collect();
        let marks_read = rings.iter().map(SequencedRing::reader).collect();
        let marks = rings.into_iter().map(AtomicRefCell::new).collect();
        let queues = (0..natives)
            .map(|_| QueueRanges {
                open: Vec::with_capacity(slots.get()),
                beyond: 0,
                value: 0,
                image: None,
                marks_seen: [0; MARK_RINGS_PER_QUEUE],
                timeline: None,
                timeline_period: 0,
            })
            .collect();
        Ok(Self {
            serve: AtomicRefCell::new(TimingServe {
                taken: vec![GpuTimestamp::EMPTY; slots.get()].into_boxed_slice(),
                queues,
                calibration: None,
                calibrated_at: None,
                history,
                history_size: size,
                history_ready: None,
                sums: vec![OutputSum::default(); widen(outputs)].into_boxed_slice(),
                serves: 0,
                was_off: false,
                api: profiler_api(api),
                timelines_asked: false,
            }),
            history: AtomicRefCell::new(reader),
            marks,
            marks_read,
            main,
            images_held: AtomicU32::new(images_in(size.places.get(), per_image)),
            ranges_per_image: per_image,
            history_images: AtomicU32::new(history_images.get()),
            history_ceiling: AtomicUsize::new(ceiling),
            history_capped: AtomicBool::new(size.capped()),
            history_cuts: AtomicU64::new(u64::from(size.capped())),
            scopes: AtomicU8::new(scopes_word(settings.scopes)),
            split_passes: AtomicBool::new(settings.split_passes),
            calibration_ms: AtomicU32::new(calibration_ms),
            max_deviation_ns: AtomicU32::new(max_deviation_ns),
            calibration_tries: AtomicU32::new(calibration_tries),
            drift_tolerance_ppm: AtomicU32::new(drift_tolerance_ppm),
            outputs: (0..outputs).map(|_| PublishedImage::default()).collect(),
            calibration_carried: AtomicU8::new(CARRIED_UNKNOWN),
            calibrations: AtomicU64::new(0),
            calibrations_refused: AtomicU64::new(0),
            drift_fallbacks: AtomicU64::new(0),
            drift_ppb: AtomicI64::new(0),
            deviation_ns: AtomicU64::new(0),
            period_fixed: AtomicU64::new(0),
            ranges: AtomicU64::new(0),
            dropped: AtomicU64::new(0),
            marks_lost: AtomicU64::new(0),
            outputs_replaced: AtomicU64::new(0),
            #[cfg(test)]
            rings_read: AtomicU64::new(0),
        })
    }

    /// Takes the new values of `gpu.timing.scopes`, `gpu.timing.split_passes`, `gpu.timing.calibration_ms`,
    /// `gpu.timing.calibration_max_deviation_ns`, `gpu.timing.calibration_tries`,
    /// `gpu.timing.drift_tolerance_ppm`, and the size of the history of the ranges
    /// (`gpu.timing.history_images`, `gpu.timing.range_history_bytes`): read from the next
    /// service point, which resizes the history. A value outside its range keeps the one before.
    /// Whether the size asked of the history changed: the caller then asks a service point, so
    /// that the history, its images held and its cut follow the new size without waiting for
    /// other work.
    #[must_use = "a size asked anew needs a service point to be taken"]
    pub(crate) fn carry(&self, settings: &GpuTimingSettings) -> bool {
        let mut resized = false;
        if let Ok(images) = settings.history_images() {
            resized |= self.history_images.swap(images.get(), Ordering::Relaxed) != images.get();
        }
        if let Ok(ceiling) = settings.range_history_ceiling() {
            resized |= self.history_ceiling.swap(ceiling, Ordering::Relaxed) != ceiling;
        }
        self.scopes
            .store(scopes_word(settings.scopes), Ordering::Relaxed);
        self.split_passes
            .store(settings.split_passes, Ordering::Relaxed);
        if let Ok(ms) = settings.calibration_ms() {
            self.calibration_ms.store(ms, Ordering::Relaxed);
        }
        if let Ok(ns) = settings.calibration_max_deviation_ns() {
            self.max_deviation_ns.store(ns, Ordering::Relaxed);
        }
        if let Ok(tries) = settings.calibration_tries() {
            self.calibration_tries.store(tries, Ordering::Relaxed);
        }
        if let Ok(ppm) = settings.drift_tolerance_ppm() {
            self.drift_tolerance_ppm.store(ppm, Ordering::Relaxed);
        }
        resized
    }

    /// Notes that the submission of `value` on `queue` carries `image`: by the node that
    /// submits an image, once per native queue it submitted on, in its own ring. One push, no
    /// wait.
    pub(crate) fn note_image(&self, queue: NativeQueue, value: u64, image: NumberedImage) {
        self.note_in(NODE_MARKS, queue, value, image);
    }

    /// Notes that the deposit of `value` on `queue` carries `image`: by the drainer of the
    /// deposits of `queue`, once the deposit has its value, in the ring of that drainer, never
    /// the node's. One push, no wait.
    pub(crate) fn note_drained_image(&self, queue: NativeQueue, value: u64, image: NumberedImage) {
        self.note_in(drained_marks(queue), queue, value, image);
    }

    /// Pushes a mark in the ring `ring`, whose one writer is the caller; found borrowed (never,
    /// unless a writer breaks its rule), the mark is counted lost.
    fn note_in(&self, ring: usize, queue: NativeQueue, value: u64, image: NumberedImage) {
        let borrowed = self.marks.get(ring).map(AtomicRefCell::try_borrow_mut);
        if let Some(Ok(mut marks)) = borrowed {
            marks.push(ImageMark {
                queue: queue.0,
                value,
                image,
            });
        } else {
            self.marks_lost.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Looks for the image of the submission open on `ranges` among the marks of the node and
    /// of the drainer of `queue` noted after `ranges.marks_seen`, if the rings still hold it:
    /// read newest first, the mark of a submission just ended is found in a few reads, and a
    /// submission without image (background work) reads only the marks noted since its last
    /// look.
    ///
    /// The ring of the drainer is read only when the node's holds no mark of the submission.
    fn look_for_image(&self, queue: NativeQueue, ranges: &mut QueueRanges) {
        let value = ranges.value;
        let [node_seen, drained_seen] = &mut ranges.marks_seen;
        let read = |ring: usize, seen: &mut u64| {
            #[cfg(test)]
            self.rings_read.fetch_add(1, Ordering::Relaxed);
            self.marks_read
                .get(ring)
                .and_then(|reader| mark_of(reader, seen, queue, value))
        };
        ranges.image =
            read(NODE_MARKS, node_seen).or_else(|| read(drained_marks(queue), drained_seen));
    }

    /// For the tests: the marks noted, as (queue, image), ring by ring, oldest first in each.
    #[cfg(test)]
    pub(crate) fn marks(&self) -> Vec<(NativeQueue, NumberedImage)> {
        let mut marks = Vec::new();
        for reader in &self.marks_read {
            reader.read_after(0, |_, mark| {
                marks.push((NativeQueue(mark.queue), mark.image));
            });
        }
        marks
    }

    /// For the tests: runs `during` while the ring of marks of the node is borrowed, as its
    /// writer holds it while it writes.
    #[cfg(test)]
    pub(crate) fn with_node_marks_held(&self, during: impl FnOnce()) {
        let held = self.marks.get(NODE_MARKS).map(AtomicRefCell::borrow_mut);
        assert!(held.is_some(), "the ring of the node");
        during();
    }

    /// The images the history of the ranges holds: its places ÷ `gpu.timing.ranges_per_image`.
    pub(crate) fn images_held(&self) -> u32 {
        self.images_held.load(Ordering::Relaxed)
    }

    /// `gpu.timing.history_images` as carried: the images the history follows, and the most
    /// images `gpu.timing.get` is asked.
    pub(crate) fn history_images(&self) -> u32 {
        self.history_images.load(Ordering::Relaxed)
    }

    /// The ranges an image counts in the history, `gpu.timing.ranges_per_image` at the opening.
    pub(crate) const fn ranges_per_image(&self) -> u32 {
        self.ranges_per_image.get()
    }

    /// The places of the history of the ranges now.
    pub(crate) fn history_places(&self) -> usize {
        self.reader().capacity()
    }

    /// The reader of the history, borrowed: a resize holds it for the instant of a swap only,
    /// so a reader off the image tries again at once.
    fn reader(&self) -> atomic_refcell::AtomicRef<'_, RingReader<KeptRange>> {
        loop {
            if let Ok(reader) = self.history.try_borrow() {
                return reader;
            }
            core::hint::spin_loop();
        }
    }

    /// Resizes the history of the ranges to the places the settings ask, at the service point,
    /// off the image: a new ring, made once per size, the newest ranges copied into it from the
    /// writer, then swapped for the old one. The new ring numbers its ranges anew: the oldest image is
    /// left out of the copy when some of its ranges may be gone, for nothing would say it is cut. A
    /// command reading the history at that instant puts the swap off: the ring stays ready, and the
    /// next service point copies what came since and tries the swap again, without making it again. Nothing when the size asked did not
    /// change: no allocation at a service point of the steady state. A change the ceiling cuts
    /// is counted once it is settled, the size taken or not.
    fn resize_history(&self, part: &mut TimingServe) {
        let size = HistorySize::of(
            self.history_images(),
            self.ranges_per_image,
            self.history_ceiling.load(Ordering::Relaxed),
        );
        if size.places.get() == part.history.capacity() {
            part.history_ready = None;
            self.settle_history(part, size);
            return;
        }
        let ready = match part.history_ready.take() {
            Some(ready) if ready.ring.capacity() == size.places.get() => ready,
            _ => ReadyHistory {
                ring: SequencedRing::new(size.places),
                copied: 0,
            },
        };
        let ReadyHistory { mut ring, copied } = ready;
        let source = part.history.reader();
        let newest = source.newest();
        let after = newest
            .saturating_sub(saturated_u64(size.places.get().min(source.capacity())))
            .max(copied);
        let lost_some = after > copied;
        let mut oldest = None;
        source.read_after(after, |_, kept| {
            let image = kept.range().and_then(|range| range.image);
            if lost_some && image.is_some() && *oldest.get_or_insert(image) == image {
                return;
            }
            ring.push(kept);
        });
        let Ok(mut reader) = self.history.try_borrow_mut() else {
            part.history_ready = Some(ReadyHistory {
                ring,
                copied: newest,
            });
            return;
        };
        *reader = ring.reader();
        drop(reader);
        // The lock of the reader given back first, then the old ring let go as it is replaced.
        part.history = ring;
        self.images_held.store(
            images_in(size.places.get(), self.ranges_per_image),
            Ordering::Relaxed,
        );
        self.settle_history(part, size);
    }

    /// Notes that the history has the size `size` asks: whether its ceiling cut it, and, for a
    /// size asked or cut anew that it cuts, one cut more.
    fn settle_history(&self, part: &mut TimingServe, size: HistorySize) {
        if part.history_size == size {
            return;
        }
        part.history_size = size;
        self.history_capped.store(size.capped(), Ordering::Relaxed);
        if size.capped() {
            self.history_cuts.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// `gpu.timing.split_passes` as carried.
    pub(crate) fn split_passes(&self) -> bool {
        self.split_passes.load(Ordering::Relaxed)
    }

    /// `gpu.timing.scopes` as carried.
    pub(crate) fn scopes(&self) -> TimingScopes {
        match self.scopes.load(Ordering::Relaxed) {
            SCOPES_OFF => TimingScopes::Off,
            SCOPES_PASSES => TimingScopes::Passes,
            _ => TimingScopes::Labels,
        }
    }

    /// One service point: the clock calibrated when due (never while `gpu.timing.scopes` is
    /// `off`, at once when it is no more), then every timestamp the realization hands back
    /// paired, brought to the monotonic clock and kept, then the images ended published. Off the
    /// image; nothing allocates, nothing waits.
    ///
    /// An image is published at the end of the service point that read its ranges: the
    /// contract of `DeviceBackend::take_timestamps` hands every timestamp of an ended
    /// submission within the calls of one service point, so the image is whole.
    pub(crate) fn serve(&self, backend: &dyn DeviceBackend, clock: &MonotonicClock) {
        let Ok(mut part) = self.serve.try_borrow_mut() else {
            return;
        };
        let part = &mut *part;
        part.serves += 1;
        self.resize_history(part);
        let scopes = self.scopes();
        if scopes == TimingScopes::Off {
            part.was_off = true;
        } else {
            if part.was_off {
                part.was_off = false;
                part.calibrated_at = None;
            }
            self.calibrate_if_due(part, backend, clock);
        }
        loop {
            let count = backend
                .take_timestamps(&mut part.taken)
                .min(part.taken.len());
            for at in 0..count {
                let stamp = part.taken.get(at).copied().unwrap_or(GpuTimestamp::EMPTY);
                self.pair(part, stamp, scopes);
            }
            if count < part.taken.len() {
                break;
            }
        }
        for (sum, place) in part.sums.iter_mut().zip(self.outputs.iter()) {
            let Some(image) = sum.image.filter(|_| sum.changed) else {
                continue;
            };
            sum.changed = false;
            place.publish(&image);
        }
    }

    /// Calibrates the clock of the card when `gpu.timing.calibration_ms` passed since the last
    /// calibration or the last refusal, or before the first; a realization that refuses is asked
    /// no more. A sample wider than `gpu.timing.calibration_max_deviation_ns` is taken again, up
    /// to `gpu.timing.calibration_tries` samples; still too wide, the calibration before is kept
    /// (none before the first), the refusal counted, and the next try is due
    /// `gpu.timing.calibration_ms` later: a service point never samples more than its tries.
    fn calibrate_if_due(
        &self,
        part: &mut TimingServe,
        backend: &dyn DeviceBackend,
        clock: &MonotonicClock,
    ) {
        if self.calibration_carried.load(Ordering::Relaxed) == NOT_CARRIED {
            return;
        }
        let now = clock.now();
        let every = u64::from(self.calibration_ms.load(Ordering::Relaxed)) * NS_PER_MS;
        if part
            .calibrated_at
            .is_some_and(|at| now.saturating_since(at).0 < every)
        {
            return;
        }
        let widest = u64::from(self.max_deviation_ns.load(Ordering::Relaxed));
        let tries = self.calibration_tries.load(Ordering::Relaxed);
        let mut taken = None;
        for _ in 0..tries {
            match backend.calibrate_clocks(clock) {
                Ok(sample) if sample.deviation_ns() <= widest => {
                    taken = Some(sample);
                    break;
                }
                Ok(_) => {}
                Err(error) => {
                    // Said once: a realization that refuses is asked no more.
                    journal!(
                        warn,
                        GPU_CHANNEL,
                        "the card gives no time of its passes: {}",
                        HasErrorCode::code(&error)
                    );
                    self.calibration_carried
                        .store(NOT_CARRIED, Ordering::Relaxed);
                    return;
                }
            }
        }
        let Some(sample) = taken else {
            self.calibrations_refused.fetch_add(1, Ordering::Relaxed);
            part.calibrated_at = Some(now);
            return;
        };
        let tolerance = self.drift_tolerance_ppm.load(Ordering::Relaxed);
        let (calibration, fell_back) = part.calibration.map_or_else(
            || (Calibration::first(&sample), false),
            |last| last.next(&sample, tolerance),
        );
        if fell_back {
            self.drift_fallbacks.fetch_add(1, Ordering::Relaxed);
        }
        set_timelines(part, &sample);
        part.calibration = Some(calibration);
        part.calibrated_at = Some(now);
        self.calibration_carried.store(CARRIED, Ordering::Relaxed);
        self.drift_ppb
            .store(calibration.drift_ppb(), Ordering::Relaxed);
        self.deviation_ns
            .store(calibration.deviation_ns(), Ordering::Relaxed);
        self.period_fixed
            .store(calibration.period().fixed(), Ordering::Relaxed);
        self.calibrations.fetch_add(1, Ordering::Relaxed);
    }

    /// Pairs `stamp` with the ranges open on its queue; a range closed is kept when `scopes`
    /// keeps its depth, and summed into the image of its output when it is of the outer depth
    /// on the main queue.
    fn pair(&self, part: &mut TimingServe, stamp: GpuTimestamp, scopes: TimingScopes) {
        let Some(queue) = part.queues.get_mut(widen(stamp.queue.0)) else {
            self.dropped.fetch_add(1, Ordering::Relaxed);
            return;
        };
        if stamp.value != queue.value {
            // A range lies in one batch: what stays open of the submission before lost its end.
            let lost = queue.drop_open();
            if lost > 0 {
                self.dropped.fetch_add(lost, Ordering::Relaxed);
            }
            queue.value = stamp.value;
            queue.marks_seen = [0; MARK_RINGS_PER_QUEUE];
            self.look_for_image(stamp.queue, queue);
        }
        let begun = match stamp.mark {
            TimestampMark::Begin(label) => {
                if queue.open.len() < queue.open.capacity() {
                    let depth = saturated_u32(queue.open.len());
                    let zone = scopes.keeps(depth) && queue.open_zone(label, stamp.ticks);
                    queue.open.push(OpenRange {
                        label,
                        ticks: stamp.ticks,
                        zone,
                    });
                } else {
                    queue.beyond += 1;
                    self.dropped.fetch_add(1, Ordering::Relaxed);
                }
                return;
            }
            TimestampMark::End | TimestampMark::EndUntimed(_) if queue.beyond > 0 => {
                queue.beyond -= 1;
                return;
            }
            TimestampMark::End | TimestampMark::EndUntimed(_) => queue.open.pop(),
        };
        let Some(OpenRange {
            label,
            ticks: begin,
            zone,
        }) = begun
        else {
            self.dropped.fetch_add(1, Ordering::Relaxed);
            return;
        };
        if zone {
            queue.close_zone(stamp.ticks);
        }
        let depth = saturated_u32(queue.open.len());
        if !scopes.keeps(depth) {
            return;
        }
        let Some(calibration) = part.calibration else {
            self.dropped.fetch_add(1, Ordering::Relaxed);
            return;
        };
        if queue.image.is_none() {
            // The node notes its mark once the realization took the submission: a batch that
            // ended before is read again for its mark until it is found.
            self.look_for_image(stamp.queue, queue);
        }
        let range = TimedRange {
            label,
            queue: stamp.queue,
            value: stamp.value,
            image: queue.image,
            depth,
            begin: calibration.nanos_of(begin),
            end: calibration.nanos_of(stamp.ticks),
            untimed: match stamp.mark {
                TimestampMark::EndUntimed(why) => Some(why),
                TimestampMark::Begin(_) | TimestampMark::End => None,
            },
        };
        part.history.push(KeptRange::of(&range));
        self.ranges.fetch_add(1, Ordering::Relaxed);
        // The time of an image: its outer ranges on the main queue that the card timed, summed by
        // its number, in the place of its output.
        if let Some((numbered, nanos)) = range.image.zip(range.image_nanos(self.main)) {
            let serves = part.serves;
            let Some(sum) = self.sum_of(&mut part.sums, numbered) else {
                return;
            };
            let image = sum
                .image
                .filter(|image| image.image == numbered)
                .unwrap_or(GpuImageTime {
                    image: numbered,
                    value: stamp.value,
                    gpu_ns: 0,
                    end: Nanos(0),
                });
            *sum = OutputSum {
                image: Some(GpuImageTime {
                    gpu_ns: image.gpu_ns.saturating_add(nanos),
                    end: image.end.max(range.end),
                    ..image
                }),
                changed: true,
                used: serves,
            };
        }
    }

    /// The place of the output of `image` among `sums`: its own, else a free one, else the one
    /// of a stage of an older generation on the same place of stage (gone: a later stage took
    /// its place), else the one written the longest ago, taken again and counted.
    fn sum_of<'s>(
        &self,
        sums: &'s mut [OutputSum],
        image: NumberedImage,
    ) -> Option<&'s mut OutputSum> {
        let output = image.output_key();
        let owner = |sum: &OutputSum| sum.image.map(|kept| kept.image);
        let place = sums
            .iter()
            .position(|sum| owner(sum).map(|kept| kept.output_key()) == Some(output))
            .or_else(|| sums.iter().position(|sum| sum.image.is_none()))
            .or_else(|| {
                sums.iter().position(|sum| {
                    owner(sum).is_some_and(|kept| {
                        kept.output == image.output && kept.generation < image.generation
                    })
                })
            })
            .or_else(|| {
                self.outputs_replaced.fetch_add(1, Ordering::Relaxed);
                sums.iter()
                    .enumerate()
                    .min_by_key(|(_, sum)| sum.used)
                    .map(|(place, _)| place)
            })?;
        sums.get_mut(place)
    }

    /// The time of the card of the last image timed, of any output: the publication of an
    /// output the card ended last; `None` before the first. Each place read until whole, for a
    /// command off the image.
    pub(crate) fn last_image(&self) -> Option<GpuImageTime> {
        self.outputs
            .iter()
            .filter_map(|place| place.read(None))
            .max_by_key(|image| image.end)
    }

    /// The time of the card of the last image of `output` timed: `None` before its first, or
    /// when its publication was being written at each of `IMAGE_READ_TRIES` readings. A scan of
    /// `gpu.timing.outputs` places of one load each, the place of `output` read whole; never a
    /// wait.
    fn last_image_of(&self, output: u64) -> Option<GpuImageTime> {
        self.outputs
            .iter()
            .filter(|place| place.output.load(Ordering::Relaxed) == output)
            .filter_map(|place| place.read(Some(IMAGE_READ_TRIES)))
            .find(|image| image.image.output_key() == output)
    }

    /// The counts of the clock and of the ranges, with `lost_by_realization`, what the
    /// realization says it lost.
    pub(crate) fn counts(&self, lost_by_realization: u64) -> TimingCounts {
        TimingCounts {
            calibrations: self.calibrations.load(Ordering::Relaxed),
            calibrations_refused: self.calibrations_refused.load(Ordering::Relaxed),
            drift_fallbacks: self.drift_fallbacks.load(Ordering::Relaxed),
            calibration_carried: self.calibration_carried.load(Ordering::Relaxed) == CARRIED,
            gives_no_time: self.calibration_carried.load(Ordering::Relaxed) == NOT_CARRIED,
            drift_ppb: self.drift_ppb.load(Ordering::Relaxed),
            deviation_ns: self.deviation_ns.load(Ordering::Relaxed),
            period_fixed: self.period_fixed.load(Ordering::Relaxed),
            ranges: self.ranges.load(Ordering::Relaxed),
            dropped: self.dropped.load(Ordering::Relaxed),
            lost_by_realization,
            marks_lost: self.marks_lost.load(Ordering::Relaxed),
            outputs_replaced: self.outputs_replaced.load(Ordering::Relaxed),
            history_places: saturated_u64(self.history_places()),
            images_held: self.images_held(),
            history_capped: self.history_capped.load(Ordering::Relaxed),
            history_cuts: self.history_cuts.load(Ordering::Relaxed),
        }
    }

    /// Visits the ranges the history holds numbered before `before` (every one when 0), oldest
    /// first, each with its number in the history, in one reading over a window fixed when it
    /// starts (the newest then, and as many before as the history holds); one overwritten while
    /// it is read is skipped, and the reading stops at the first numbered `before` or later.
    /// Waits only for the swap of a resize, never for the work of the service point.
    pub(crate) fn read_history(&self, before: u64, mut visit: impl FnMut(u64, TimedRange)) {
        let history = self.reader();
        let newest = history.newest();
        let after = newest.saturating_sub(saturated_u64(history.capacity()));
        history.read_after_while(after, |sequence, kept| {
            if before != 0 && sequence >= before {
                return core::ops::ControlFlow::Break(());
            }
            if let Some(range) = kept.range() {
                visit(sequence, range);
            }
            core::ops::ControlFlow::Continue(())
        });
    }
}

impl Drop for DeviceTiming {
    /// Gives the timelines of the profiler back to the process, their zones left open closed,
    /// each with its interface and its stated period: a later device made for the same two
    /// takes them again. None is ever thrown: the stack of a rank is reserved, once, for every
    /// timeline the profiler can make.
    fn drop(&mut self) {
        let part = self.serve.get_mut();
        let api = part.api;
        for (queue, pool) in part.queues.iter_mut().zip(TIMELINES.iter()) {
            queue.drop_open();
            let Some(timeline) = queue.timeline.take() else {
                continue;
            };
            give_back(pool, api, queue.timeline_period, timeline);
        }
    }
}

/// What the settings `gpu.timing.*` put in a tape as it is recorded, the same for every replay of a
/// tape kept: another value asks the tape anew.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RecordedTiming {
    /// `gpu.timing.scopes`.
    pub scopes: TimingScopes,
    /// `gpu.timing.split_passes`, off while the card times whole submissions alone
    /// (`DeviceBackend::passes_timed`): a cut would cost its store and its load, and give no time.
    pub split_passes: bool,
}

impl GpuDevice {
    /// What the settings of the times put in the tapes recorded from now: a few atomic loads. A
    /// holder of kept tapes records them again when it changes.
    pub fn recorded_timing(&self) -> RecordedTiming {
        RecordedTiming {
            scopes: self.timing.scopes(),
            split_passes: self.timing.split_passes() && self.backend_ref().passes_timed(),
        }
    }

    /// The time of the card of the last image timed, of any output: its ranges of the outer
    /// depth on the main queue, summed, and the instant the card ended the last; `None` before
    /// the first (while `gpu.timing.scopes` is `off`, the last one timed before). For the
    /// commands only (`gpu.timing.get`), off the frame: the read of each place is tried until it
    /// is whole, so it may loop while the service point writes, and the image is that of any
    /// output. Never for a reader of each image (the clock of presentation, the dispatcher, the
    /// budget of the effects): such a reader takes the image of its own output, read a bounded
    /// number of times, as `image_gpu_ns` does, written with the lot that calls it
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/015-gpu-temps-gpu-marqueurs-diagnostic-en.md`).
    pub(crate) fn last_image_gpu_time(&self) -> Option<GpuImageTime> {
        self.timing.last_image()
    }

    /// What the submission node of the output of identity `output`
    /// (`NumberedImage::output_key`) deposits in its image as `ImageInput::gpu_ns`: the time of
    /// the card of the last image of that output timed; empty before its first one, when its
    /// publication was being written at each reading, and while `gpu.timing.scopes` is `off`
    /// (the conductor empties `gpu_ns` at each image, so nothing of an image before survives).
    /// A few loads per place of output, at most `IMAGE_READ_TRIES` readings each: never a wait,
    /// never an allocation.
    pub(crate) fn image_gpu_ns(&self, output: u64) -> Option<u64> {
        if self.timing.scopes() == TimingScopes::Off {
            return None;
        }
        self.timing.last_image_of(output).map(|last| last.gpu_ns)
    }

    /// The counts of the clock of the card and of its ranges of timing.
    pub(crate) fn timing_counts(&self) -> TimingCounts {
        self.timing.counts(self.backend_ref().timestamps_lost())
    }

    /// Visits the ranges of timing the history holds numbered before `before` (every one when
    /// 0), oldest first, each with its number in the history. Waits only for the swap of a
    /// resize of the history.
    pub(crate) fn read_timed_ranges(&self, before: u64, visit: impl FnMut(u64, TimedRange)) {
        self.timing.read_history(before, visit);
    }

    /// The times of the card at the service point of the module: the clock calibrated when due,
    /// the timestamps handed back paired and kept. Off the image.
    pub(crate) fn serve_timing(&self) {
        self.timing.serve(self.backend.as_ref(), &self.clock);
    }
}

/// Takes, at the first calibration, the timeline of each native queue the process keeps for its
/// rank, made for the same interface and the same stated period, set on the clock `sample` read,
/// or makes it when the process has none; at the others, sets them again on it. Nothing without
/// the option `instrumentation` of the profiler; a timeline the profiler refuses (too many)
/// stays absent, asked no more.
fn set_timelines(part: &mut TimingServe, sample: &ClockSample) {
    let ticks = ticks_of(sample.gpu_ticks);
    let api = part.api;
    let period = sample.period.fixed();
    let first = !part.timelines_asked;
    part.timelines_asked = true;
    for ((queue, name), pool) in part
        .queues
        .iter_mut()
        .zip(TIMELINE_NAMES)
        .zip(TIMELINES.iter())
    {
        if let Some(timeline) = queue.timeline.as_mut() {
            timeline.resynchronize(ticks);
            continue;
        }
        if !first {
            continue;
        }
        queue.timeline_period = period;
        queue.timeline = match take_back(pool, api, period) {
            Some(mut timeline) => {
                timeline.resynchronize(ticks);
                Some(timeline)
            }
            None => {
                let clock = GpuClock {
                    now_ticks: ticks,
                    // The profiler takes the period in single precision.
                    nanoseconds_per_tick: sample.period.nanos() as f32,
                };
                GpuTimeline::new(name, api, clock).ok()
            }
        };
    }
}

/// Gives `timeline`, made for `api` and the stated period `period_fixed`, back to `pool`, the
/// stack of its rank: reserved once for every timeline the profiler can make, never thrown.
fn give_back(
    pool: &Mutex<Vec<PooledTimeline>>,
    api: GpuApi,
    period_fixed: u64,
    timeline: GpuTimeline,
) {
    let mut pooled = pool.locked();
    if pooled.capacity() == 0 {
        pooled.reserve_exact(PROFILER_TIMELINES_MOST);
    }
    pooled.push(PooledTimeline {
        api,
        period_fixed,
        timeline,
    });
}

/// A timeline of `pool` made for `api` and the stated period `period_fixed`, taken out of it.
fn take_back(
    pool: &Mutex<Vec<PooledTimeline>>,
    api: GpuApi,
    period_fixed: u64,
) -> Option<GpuTimeline> {
    let mut pooled = pool.locked();
    let at = pooled
        .iter()
        .position(|kept| kept.api == api && kept.period_fixed == period_fixed)?;
    Some(pooled.swap_remove(at).timeline)
}

/// The image of the submission of `value` on `queue` among the marks of `reader` noted after
/// `seen`, newest first, if the ring still holds it; `seen` moved to the newest mark.
fn mark_of(
    reader: &RingReader<ImageMark>,
    seen: &mut u64,
    queue: NativeQueue,
    value: u64,
) -> Option<NumberedImage> {
    let newest = reader.newest();
    let oldest = newest
        .saturating_sub(saturated_u64(reader.capacity()))
        .max(*seen);
    *seen = newest;
    ((oldest + 1)..=newest)
        .rev()
        .find_map(|sequence| match reader.get(sequence) {
            RingRead::Record(mark) if mark.queue == queue.0 && mark.value == value => {
                Some(mark.image)
            }
            _ => None,
        })
}

/// The images `places` hold at `per_image` ranges an image, at least one.
fn images_in(places: usize, per_image: NonZeroU32) -> u32 {
    saturated_u32(places / widen(per_image.get())).max(1)
}

/// Fixed (structure): the bit of the sequence of a publication set while it is written.
const WRITING: u64 = 1;

/// Fixed (structure): the word of `gpu.timing.scopes` = `off`.
const SCOPES_OFF: u8 = TimingScopes::Off as u8;
/// Fixed (structure): the word of `gpu.timing.scopes` = `passes`.
const SCOPES_PASSES: u8 = TimingScopes::Passes as u8;

/// The word `scopes` is kept in: its rank among the choices.
const fn scopes_word(scopes: TimingScopes) -> u8 {
    scopes as u8
}

#[cfg(test)]
mod tests;
