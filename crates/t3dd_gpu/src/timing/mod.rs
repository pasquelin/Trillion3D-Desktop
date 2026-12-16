//! The times of the card (`docs/design/gpu.md` §3.21): the ranges of timing a tape opens and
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
//! ring of one writer read without lock (`SequencedRing`), of `gpu.timing.history_images` ×
//! `gpu.timing.ranges_per_image` ranges. The tape records no range `gpu.timing.scopes` drops
//! (`PassRecorder::begin_timing`): `off` costs nothing on the card. The ranges of the outer
//! depth on the main queue, summed by image, give the time of the card of the last image
//! (`GpuDevice::last_image_gpu_time`), which `SubmitTask` deposits as `FrameLoad::gpu_ns`. A
//! range always lies in one tape, so in one batch: a begin left open when its queue moves to
//! another submission lost its end, and is dropped and counted.
//!
//! **The image of a range.** The node that submits an image notes, for each native queue it
//! submitted on, the value of the submission and the number of the image the conductor gave
//! (`note_image`, a ring of `gpu.readback.slots` marks of one writer); the service point reads
//! the mark when a queue moves to a new submission, so each range carries the image it timed,
//! and the time of an image sums its ranges by that number. A submission outside an image (a
//! background one) has no number.
//!
//! **The profiler.** One timeline per native queue, made at the first calibration and set again
//! at each one; each range kept opens and closes its zone there, by its label, with the ticks of
//! the card. Without the option `instrumentation` of the profiler, all of it is nothing.
//!
//! Nothing here allocates once the device is open, nothing locks: the part of the service point
//! is borrowed without waiting (a second service point at once, which the module never makes,
//! would find it borrowed and leave).

pub(crate) mod calibrate;

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicI64, AtomicU8, AtomicU32, AtomicU64, Ordering, fence};

use atomic_refcell::AtomicRefCell;
use t3dd_base::{FrameIndex, MonotonicClock, Nanos};
use t3dd_collections::{FixedRecord, NameId, RingReader, SequencedRing};
use t3dd_profiling::{GpuApi, GpuClock, GpuTimeline};

pub use calibrate::{ClockSample, TickPeriod};

use crate::backend::DeviceBackend;
use crate::backend::objects::NativeQueue;
use crate::device::GpuDevice;
use crate::model::error::GpuError;
use crate::model::identity::GpuApiLevel;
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
    pub const EMPTY: Self = Self {
        queue: NativeQueue(0),
        value: 0,
        mark: TimestampMark::End,
        ticks: 0,
    };
}

/// An image of the conductor, as the node that submitted it numbers it: the number the
/// conductor gave the image, and the node, since each output numbers its own images.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct NumberedImage {
    /// The node that submitted it (`SubmitTask`), one number per node.
    pub submitter: u32,
    /// The number of the image.
    pub number: FrameIndex,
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
}

impl TimedRange {
    /// Its length in nanoseconds.
    pub const fn nanos(&self) -> u64 {
        self.end.0.saturating_sub(self.begin.0)
    }
}

/// Fixed (format): where the queue starts in the first word of a range kept in the history.
const QUEUE_SHIFT: u32 = 32;
/// Fixed (format): where the depth starts in the first word of a range kept in the history.
const DEPTH_SHIFT: u32 = 48;
/// Fixed (format): the bits of the queue and of the depth in that word.
const SHORT_MASK: u64 = 0xFFFF;
/// Fixed (format): the bits of the label in that word.
const LABEL_MASK: u64 = 0xFFFF_FFFF;
/// Fixed (format): the number of the image of a range outside an image.
const NO_IMAGE: u64 = u64::MAX;

/// A range as the history keeps it: its label by its number, read back by `TimedRange::kept`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct KeptRange {
    /// The number of its label.
    label: u32,
    /// Its native queue.
    queue: u32,
    /// The value of the submission of its batch.
    value: u64,
    /// The node that submitted its image.
    submitter: u32,
    /// The number of its image, `NO_IMAGE` outside an image.
    image: u64,
    /// Its depth.
    depth: u32,
    /// Its beginning, in nanoseconds.
    begin: u64,
    /// Its end, in nanoseconds.
    end: u64,
}

impl KeptRange {
    /// `range` as the history keeps it.
    const fn of(range: &TimedRange) -> Self {
        Self {
            label: range.label.0.raw(),
            queue: range.queue.0,
            value: range.value,
            submitter: match range.image {
                Some(image) => image.submitter,
                None => 0,
            },
            image: match range.image {
                Some(image) => image.number.0,
                None => NO_IMAGE,
            },
            depth: range.depth,
            begin: range.begin.0,
            end: range.end.0,
        }
    }

    /// The range kept, its label read back from the table of names, which only grows: `None`
    /// only for a number no name has, which a range written never carries.
    fn range(self) -> Option<TimedRange> {
        Some(TimedRange {
            label: TimingLabel(NameId::from_raw(self.label)?),
            queue: NativeQueue(self.queue),
            value: self.value,
            image: (self.image != NO_IMAGE).then_some(NumberedImage {
                submitter: self.submitter,
                number: FrameIndex(self.image),
            }),
            depth: self.depth,
            begin: Nanos(self.begin),
            end: Nanos(self.end),
        })
    }
}

/// Fixed (format): the words of a range kept: its head (label, queue, depth), value, beginning,
/// end, image, submitter.
const KEPT_RANGE_WORDS: usize = 6;

/// Fixed (format): the words of a mark of an image: its head (queue, submitter), value, image.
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
        let depth = u64::from(self.depth) & SHORT_MASK;
        let words = [
            u64::from(self.label) | queue << QUEUE_SHIFT | depth << DEPTH_SHIFT,
            self.value,
            self.begin,
            self.end,
            self.image,
            u64::from(self.submitter),
        ];
        for (out, word) in out.iter_mut().zip(words) {
            *out = word;
        }
    }

    fn from_words(words: &[u64]) -> Self {
        let [head, value, begin, end, image, submitter] = words_of::<KEPT_RANGE_WORDS>(words);
        let short = |shift: u32| u32::try_from(head >> shift & SHORT_MASK).unwrap_or(0);
        Self {
            label: u32::try_from(head & LABEL_MASK).unwrap_or(0),
            queue: short(QUEUE_SHIFT),
            value,
            submitter: u32::try_from(submitter).unwrap_or(0),
            image,
            depth: short(DEPTH_SHIFT),
            begin,
            end,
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
        let words = [
            u64::from(self.queue) | u64::from(self.image.submitter) << QUEUE_SHIFT,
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
            queue: u32::try_from(head & LABEL_MASK).unwrap_or(0),
            value,
            image: NumberedImage {
                submitter: u32::try_from(head >> QUEUE_SHIFT).unwrap_or(0),
                number: FrameIndex(number),
            },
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
    /// Whether the realization calibrates its clock; until it does, no range is read.
    pub calibration_carried: bool,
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
}

/// Fixed (structure): what `calibration_carried` holds before the first calibration.
const CARRIED_UNKNOWN: u8 = 0;
/// Fixed (structure): what `calibration_carried` holds once the realization calibrated.
const CARRIED: u8 = 1;
/// Fixed (structure): what `calibration_carried` holds once the realization refused.
const NOT_CARRIED: u8 = 2;

/// The open ranges of one native queue, and the submission they belong to.
struct QueueRanges {
    /// The begins not ended yet, outermost first: their label, ticks, and whether a zone of the
    /// profiler was opened for it. `gpu.readback.slots` places, reserved at the opening.
    open: Vec<OpenRange>,
    /// The begins past the places, ended by the next ends before any open one.
    beyond: u32,
    /// The value of the submission the open ranges belong to.
    value: u64,
    /// The image of that submission, read from the marks.
    image: Option<NumberedImage>,
    /// Its timeline in the profiler, made at the first calibration.
    timeline: Option<GpuTimeline>,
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
}

/// Ticks of the card as the profiler takes them; past its range, its highest.
fn ticks_of(ticks: u64) -> i64 {
    i64::try_from(ticks).unwrap_or(i64::MAX)
}

/// The part of the service point: borrowed by it alone, without waiting.
struct TimingServe {
    /// The timestamps the realization hands back, `gpu.readback.slots` places.
    taken: Box<[GpuTimestamp]>,
    /// One per native queue.
    queues: Box<[QueueRanges]>,
    /// The map from the ticks of the card, once calibrated.
    calibration: Option<Calibration>,
    /// The instant of the last calibration.
    calibrated_at: Option<Nanos>,
    /// The history, written here alone.
    history: SequencedRing<KeptRange>,
    /// The image being summed: the main queue's ranges of the outer depth of one submission.
    image: Option<GpuImageTime>,
    /// Whether it changed since it was published.
    image_changed: bool,
    /// The interface the profiler lays the timelines out as.
    api: GpuApi,
}

/// The times of the card of a device: made at its opening, served at the service point of the
/// module, read by `gpu.timing.get` and by the presentation.
pub(crate) struct DeviceTiming {
    /// The part of the service point.
    serve: AtomicRefCell<TimingServe>,
    /// The history, read without lock.
    history: RingReader<KeptRange>,
    /// The marks of the images, written by the node that submits an image, borrowed without
    /// waiting.
    marks: AtomicRefCell<SequencedRing<ImageMark>>,
    /// The marks, read by the service point.
    marks_read: RingReader<ImageMark>,
    /// The native queue of the main queue, whose ranges time an image.
    main: NativeQueue,
    /// `gpu.timing.history_images` at the opening: the images the history was made for.
    history_images: u32,
    /// `gpu.timing.scopes`, carried at each change.
    scopes: AtomicU8,
    /// `gpu.timing.calibration_ms`, carried at each change.
    calibration_ms: AtomicU32,
    /// The publications of the last image timed: odd while one is written, zero before the
    /// first (a sequence lock of one writer, the service point).
    last_sequence: AtomicU64,
    /// The last image timed: the value of its submission.
    last_value: AtomicU64,
    /// Its number.
    last_number: AtomicU64,
    /// The node that submitted it.
    last_submitter: AtomicU32,
    /// Its nanoseconds.
    last_gpu_ns: AtomicU64,
    /// The instant its last range ended.
    last_gpu_end: AtomicU64,
    /// Whether the realization calibrates its clock.
    calibration_carried: AtomicU8,
    /// The calibrations since the opening.
    calibrations: AtomicU64,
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
}

impl DeviceTiming {
    /// The times of a device of `natives` native queues whose main queue is `main`, spoken in
    /// `api`, with `slots` places of timestamps, of open ranges per queue and of marks of images
    /// (`gpu.readback.slots`) and `settings`: every place reserved now.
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
        let images = settings.history_images()?;
        let per_image = settings.ranges_per_image()?;
        let calibration_ms = settings.calibration_ms()?;
        let capacity = NonZeroUsize::new(widen(images.get()))
            .unwrap_or(NonZeroUsize::MIN)
            .saturating_mul(NonZeroUsize::new(widen(per_image.get())).unwrap_or(NonZeroUsize::MIN));
        let history = SequencedRing::new(capacity);
        let reader = history.reader();
        let marks = SequencedRing::new(slots);
        let marks_read = marks.reader();
        let queues = (0..natives)
            .map(|_| QueueRanges {
                open: Vec::with_capacity(slots.get()),
                beyond: 0,
                value: 0,
                image: None,
                timeline: None,
            })
            .collect();
        Ok(Self {
            serve: AtomicRefCell::new(TimingServe {
                taken: vec![GpuTimestamp::EMPTY; slots.get()].into_boxed_slice(),
                queues,
                calibration: None,
                calibrated_at: None,
                history,
                image: None,
                image_changed: false,
                api: profiler_api(api),
            }),
            history: reader,
            marks: AtomicRefCell::new(marks),
            marks_read,
            main,
            history_images: images.get(),
            scopes: AtomicU8::new(scopes_word(settings.scopes)),
            calibration_ms: AtomicU32::new(calibration_ms),
            last_sequence: AtomicU64::new(0),
            last_value: AtomicU64::new(0),
            last_number: AtomicU64::new(0),
            last_submitter: AtomicU32::new(0),
            last_gpu_ns: AtomicU64::new(0),
            last_gpu_end: AtomicU64::new(0),
            calibration_carried: AtomicU8::new(CARRIED_UNKNOWN),
            calibrations: AtomicU64::new(0),
            drift_ppb: AtomicI64::new(0),
            deviation_ns: AtomicU64::new(0),
            period_fixed: AtomicU64::new(0),
            ranges: AtomicU64::new(0),
            dropped: AtomicU64::new(0),
        })
    }

    /// Takes the new values of `gpu.timing.scopes` and `gpu.timing.calibration_ms`: read from
    /// the next service point. A value outside its range keeps the one before.
    pub(crate) fn carry(&self, settings: &GpuTimingSettings) {
        self.scopes
            .store(scopes_word(settings.scopes), Ordering::Relaxed);
        if let Ok(ms) = settings.calibration_ms() {
            self.calibration_ms.store(ms, Ordering::Relaxed);
        }
    }

    /// Notes that the submission of `value` on `queue` carries `image`: by the node that
    /// submits an image, once per native queue it submitted on. One push, no wait; a second
    /// writer at once, which the image never makes, finds the marks borrowed and notes nothing.
    pub(crate) fn note_image(&self, queue: NativeQueue, value: u64, image: NumberedImage) {
        if let Ok(mut marks) = self.marks.try_borrow_mut() {
            marks.push(ImageMark {
                queue: queue.0,
                value,
                image,
            });
        }
    }

    /// The image the submission of `value` on `queue` carries, if the marks still hold it.
    fn image_of(&self, queue: NativeQueue, value: u64) -> Option<NumberedImage> {
        let newest = self.marks_read.newest();
        let after = newest.saturating_sub(self.marks_read.capacity() as u64);
        let mut found = None;
        self.marks_read.read_after(after, |_, mark| {
            if mark.queue == queue.0 && mark.value == value {
                found = Some(mark.image);
            }
        });
        found
    }

    /// The images the history was made for, `gpu.timing.history_images` at the opening.
    pub(crate) const fn history_images(&self) -> u32 {
        self.history_images
    }

    /// `gpu.timing.scopes` as carried.
    pub(crate) fn scopes(&self) -> TimingScopes {
        match self.scopes.load(Ordering::Relaxed) {
            SCOPES_OFF => TimingScopes::Off,
            SCOPES_PASSES => TimingScopes::Passes,
            _ => TimingScopes::Labels,
        }
    }

    /// One service point: the clock calibrated when due, then every timestamp the realization
    /// hands back paired, brought to the monotonic clock and kept. Off the image; nothing
    /// allocates, nothing waits.
    pub(crate) fn serve(&self, backend: &dyn DeviceBackend, clock: &MonotonicClock) {
        let Ok(mut part) = self.serve.try_borrow_mut() else {
            return;
        };
        let part = &mut *part;
        self.calibrate_if_due(part, backend, clock);
        let scopes = self.scopes();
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
        if let Some(image) = part.image.filter(|_| part.image_changed) {
            part.image_changed = false;
            // A sequence lock: odd while written, the fence keeping every word after the odd
            // number, the even number published last.
            let sequence = self.last_sequence.load(Ordering::Relaxed);
            self.last_sequence
                .store(sequence + WRITING, Ordering::Relaxed);
            fence(Ordering::Release);
            self.last_value.store(image.value, Ordering::Relaxed);
            self.last_number
                .store(image.image.number.0, Ordering::Relaxed);
            self.last_submitter
                .store(image.image.submitter, Ordering::Relaxed);
            self.last_gpu_ns.store(image.gpu_ns, Ordering::Relaxed);
            self.last_gpu_end.store(image.end.0, Ordering::Relaxed);
            self.last_sequence
                .store(sequence + WRITING + WRITING, Ordering::Release);
        }
    }

    /// Calibrates the clock of the card when `gpu.timing.calibration_ms` passed since the last
    /// calibration, or before the first; a realization that refuses is asked no more.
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
        let every = u64::from(self.calibration_ms.load(Ordering::Relaxed)) * NANOS_PER_MS;
        if part
            .calibrated_at
            .is_some_and(|at| now.saturating_since(at).0 < every)
        {
            return;
        }
        match backend.calibrate_clocks(clock) {
            Ok(sample) => {
                let first = part.calibration.is_none();
                let calibration = part
                    .calibration
                    .map_or_else(|| Calibration::first(&sample), |last| last.next(&sample));
                set_timelines(part, &sample, &calibration, first);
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
            Err(_) => self
                .calibration_carried
                .store(NOT_CARRIED, Ordering::Relaxed),
        }
    }

    /// Pairs `stamp` with the ranges open on its queue; a range closed is kept when `scopes`
    /// keeps its depth, and summed into the image when it is of the outer depth on the main
    /// queue.
    fn pair(&self, part: &mut TimingServe, stamp: GpuTimestamp, scopes: TimingScopes) {
        let Some(queue) = part.queues.get_mut(widen(stamp.queue.0)) else {
            self.dropped.fetch_add(1, Ordering::Relaxed);
            return;
        };
        if stamp.value != queue.value {
            // A range lies in one batch: what stays open of the submission before lost its end;
            // its zones are closed where they began.
            let lost = queue.open.len() as u64 + u64::from(queue.beyond);
            if lost > 0 {
                self.dropped.fetch_add(lost, Ordering::Relaxed);
            }
            while let Some(open) = queue.open.pop() {
                if open.zone {
                    queue.close_zone(open.ticks);
                }
            }
            queue.beyond = 0;
            queue.value = stamp.value;
            queue.image = self.image_of(stamp.queue, stamp.value);
        }
        let begun = match stamp.mark {
            TimestampMark::Begin(label) => {
                if queue.open.len() < queue.open.capacity() {
                    let depth = u32::try_from(queue.open.len()).unwrap_or(u32::MAX);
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
            TimestampMark::End if queue.beyond > 0 => {
                queue.beyond -= 1;
                return;
            }
            TimestampMark::End => queue.open.pop(),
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
        let depth = u32::try_from(queue.open.len()).unwrap_or(u32::MAX);
        if !scopes.keeps(depth) {
            return;
        }
        let Some(calibration) = part.calibration else {
            self.dropped.fetch_add(1, Ordering::Relaxed);
            return;
        };
        let range = TimedRange {
            label,
            queue: stamp.queue,
            value: stamp.value,
            image: queue.image,
            depth,
            begin: calibration.nanos_of(begin),
            end: calibration.nanos_of(stamp.ticks),
        };
        part.history.push(KeptRange::of(&range));
        self.ranges.fetch_add(1, Ordering::Relaxed);
        // The time of an image: its outer ranges on the main queue, summed by its number.
        if let Some(numbered) = range
            .image
            .filter(|_| depth == 0 && stamp.queue == self.main)
        {
            let image = match part.image {
                Some(image) if image.image == numbered => image,
                _ => GpuImageTime {
                    image: numbered,
                    value: stamp.value,
                    gpu_ns: 0,
                    end: Nanos(0),
                },
            };
            part.image = Some(GpuImageTime {
                image: image.image,
                value: image.value,
                gpu_ns: image.gpu_ns.saturating_add(range.nanos()),
                end: Nanos(image.end.0.max(range.end.0)),
            });
            part.image_changed = true;
        }
    }

    /// The time of the card of the last image timed, `None` before the first: three words of
    /// one publication, never a mix of two. The service point writes them in a few
    /// nanoseconds once per image; a reading that meets it reads again.
    pub(crate) fn last_image(&self) -> Option<GpuImageTime> {
        loop {
            let sequence = self.last_sequence.load(Ordering::Acquire);
            if sequence == 0 {
                return None;
            }
            if sequence & WRITING == WRITING {
                core::hint::spin_loop();
                continue;
            }
            let image = GpuImageTime {
                image: NumberedImage {
                    submitter: self.last_submitter.load(Ordering::Relaxed),
                    number: FrameIndex(self.last_number.load(Ordering::Relaxed)),
                },
                value: self.last_value.load(Ordering::Relaxed),
                gpu_ns: self.last_gpu_ns.load(Ordering::Relaxed),
                end: Nanos(self.last_gpu_end.load(Ordering::Relaxed)),
            };
            fence(Ordering::Acquire);
            if self.last_sequence.load(Ordering::Relaxed) == sequence {
                return Some(image);
            }
        }
    }

    /// The counts of the clock and of the ranges.
    pub(crate) fn counts(&self) -> TimingCounts {
        TimingCounts {
            calibrations: self.calibrations.load(Ordering::Relaxed),
            calibration_carried: self.calibration_carried.load(Ordering::Relaxed) == CARRIED,
            drift_ppb: self.drift_ppb.load(Ordering::Relaxed),
            deviation_ns: self.deviation_ns.load(Ordering::Relaxed),
            period_fixed: self.period_fixed.load(Ordering::Relaxed),
            ranges: self.ranges.load(Ordering::Relaxed),
            dropped: self.dropped.load(Ordering::Relaxed),
        }
    }

    /// Visits the ranges the history holds, oldest first; one overwritten while it is read is
    /// skipped. Never waits for the service point.
    pub(crate) fn read_history(&self, mut visit: impl FnMut(TimedRange)) {
        let newest = self.history.newest();
        let after = newest.saturating_sub(self.history.capacity() as u64);
        self.history.read_after(after, |_, kept| {
            if let Some(range) = kept.range() {
                visit(range);
            }
        });
    }
}

impl GpuDevice {
    /// The time of the card of the last image timed: its ranges of the outer depth on the main
    /// queue, summed, and the instant the card ended the last; `None` before the first (while
    /// `gpu.timing.scopes` is `off`, the last one timed before). What feeds `FrameLoad::gpu_ns`
    /// and the end of the card's work of an image. A few loads; never waits for the card.
    pub fn last_image_gpu_time(&self) -> Option<GpuImageTime> {
        self.timing.last_image()
    }

    /// What the submission node `submitter` deposits in its image as `ImageInput::gpu_ns`, which
    /// held `held`: the time of the card of the last image of its own timed, else what it held;
    /// none while `gpu.timing.scopes` is `off`. A few loads.
    pub(crate) fn image_gpu_ns(&self, submitter: u32, held: Option<u64>) -> Option<u64> {
        if self.timing.scopes() == TimingScopes::Off {
            return None;
        }
        self.last_image_gpu_time()
            .filter(|last| last.image.submitter == submitter)
            .map_or(held, |last| Some(last.gpu_ns))
    }

    /// The counts of the clock of the card and of its ranges of timing.
    pub fn timing_counts(&self) -> TimingCounts {
        self.timing.counts()
    }

    /// Visits the ranges of timing the history holds, oldest first. Never waits.
    pub fn read_timed_ranges(&self, visit: impl FnMut(TimedRange)) {
        self.timing.read_history(visit);
    }

    /// The times of the card at the service point of the module: the clock calibrated when due,
    /// the timestamps handed back paired and kept. Off the image.
    pub(crate) fn serve_timing(&self) {
        self.timing.serve(self.backend.as_ref(), &self.clock);
    }
}

/// Makes the timelines of the profiler at the `first` calibration, one per native queue, on the
/// clock `sample` read; at the others, sets them again on it. Nothing without the option
/// `instrumentation` of the profiler; a timeline the profiler refuses (too many) stays absent.
fn set_timelines(
    part: &mut TimingServe,
    sample: &ClockSample,
    calibration: &Calibration,
    first: bool,
) {
    let ticks = ticks_of(sample.gpu_ticks);
    let api = part.api;
    for (queue, name) in part.queues.iter_mut().zip(TIMELINE_NAMES) {
        if first {
            let clock = GpuClock {
                now_ticks: ticks,
                // The profiler takes the period in single precision.
                nanoseconds_per_tick: calibration.period().nanos() as f32,
            };
            queue.timeline = GpuTimeline::new(name, api, clock).ok();
        } else if let Some(timeline) = queue.timeline.as_mut() {
            timeline.resynchronize(ticks);
        }
    }
}

/// Fixed (format): nanoseconds in a millisecond.
const NANOS_PER_MS: u64 = 1_000_000;

/// Fixed (structure): the bit of the sequence of the last image set while it is written.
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
