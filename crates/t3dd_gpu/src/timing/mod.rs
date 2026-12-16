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
//! `gpu.readback.slots` ranges. The ranges of the outer depth on the main queue, summed by
//! submission, give the time of the card of the last image (`GpuDevice::last_image_gpu_time`),
//! which feeds `FrameLoad::gpu_ns`. A range always lies in one tape, so in one batch: a begin
//! left open when its queue moves to another submission lost its end, and is dropped and
//! counted.
//!
//! Nothing here allocates once the device is open, nothing locks: the part of the service point
//! is borrowed without waiting (a second service point at once, which the module never makes,
//! would find it borrowed and leave).

pub(crate) mod calibrate;

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicI64, AtomicU8, AtomicU32, AtomicU64, Ordering, fence};

use atomic_refcell::AtomicRefCell;
use t3dd_base::{MonotonicClock, Nanos};
use t3dd_collections::{FixedRecord, NameId, RingReader, SequencedRing};

pub use calibrate::{ClockSample, TickPeriod};

use crate::backend::DeviceBackend;
use crate::backend::objects::NativeQueue;
use crate::device::GpuDevice;
use crate::model::error::GpuError;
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

/// One range of timing closed, on the monotonic clock of the engine.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TimedRange {
    /// Its label.
    pub label: TimingLabel,
    /// The native queue it ran on.
    pub queue: NativeQueue,
    /// The value of the submission of its batch on that queue.
    pub value: u64,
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

/// A range as the history keeps it: its label by its number, read back by `TimedRange::kept`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct KeptRange {
    /// The number of its label.
    label: u32,
    /// Its native queue.
    queue: u32,
    /// The value of the submission of its batch.
    value: u64,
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
            depth: self.depth,
            begin: Nanos(self.begin),
            end: Nanos(self.end),
        })
    }
}

impl FixedRecord for KeptRange {
    const WORDS: usize = 4;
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
        ];
        for (out, word) in out.iter_mut().zip(words) {
            *out = word;
        }
    }

    fn from_words(words: &[u64]) -> Self {
        let word = |at: usize| words.get(at).copied().unwrap_or(0);
        let head = word(0);
        let short = |shift: u32| u32::try_from(head >> shift & SHORT_MASK).unwrap_or(0);
        Self {
            label: u32::try_from(head & LABEL_MASK).unwrap_or(0),
            queue: short(QUEUE_SHIFT),
            value: word(1),
            depth: short(DEPTH_SHIFT),
            begin: word(2),
            end: word(3),
        }
    }
}

/// The time of the card of one image: its ranges of the outer depth on the main queue, summed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct GpuImageTime {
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
    /// The begins not ended yet, outermost first: their label and ticks. `gpu.readback.slots`
    /// places, reserved at the opening.
    open: Vec<(TimingLabel, u64)>,
    /// The begins past the places, ended by the next ends before any open one.
    beyond: u32,
    /// The value of the submission the open ranges belong to.
    value: u64,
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
}

/// The times of the card of a device: made at its opening, served at the service point of the
/// module, read by `gpu.timing.get` and by the presentation.
pub(crate) struct DeviceTiming {
    /// The part of the service point.
    serve: AtomicRefCell<TimingServe>,
    /// The history, read without lock.
    history: RingReader<KeptRange>,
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
    /// The times of a device of `natives` native queues whose main queue is `main`, with
    /// `slots` places of timestamps and of open ranges per queue (`gpu.readback.slots`) and
    /// `settings`: every place reserved now.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a setting outside its range.
    pub(crate) fn new(
        natives: u32,
        main: NativeQueue,
        slots: NonZeroUsize,
        settings: &GpuTimingSettings,
    ) -> Result<Self, GpuError> {
        let images = settings.history_images()?;
        let calibration_ms = settings.calibration_ms()?;
        let capacity = slots
            .saturating_mul(NonZeroUsize::new(widen(images.get())).unwrap_or(NonZeroUsize::MIN));
        let history = SequencedRing::new(capacity);
        let reader = history.reader();
        let queues = (0..natives)
            .map(|_| QueueRanges {
                open: Vec::with_capacity(slots.get()),
                beyond: 0,
                value: 0,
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
            }),
            history: reader,
            main,
            history_images: images.get(),
            scopes: AtomicU8::new(scopes_word(settings.scopes)),
            calibration_ms: AtomicU32::new(calibration_ms),
            last_sequence: AtomicU64::new(0),
            last_value: AtomicU64::new(0),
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

    /// The images the history was made for, `gpu.timing.history_images` at the opening.
    pub(crate) const fn history_images(&self) -> u32 {
        self.history_images
    }

    /// `gpu.timing.scopes` as carried.
    pub(crate) fn scopes(&self) -> TimingScopes {
        match self.scopes.load(Ordering::Relaxed) {
            0 => TimingScopes::Off,
            1 => TimingScopes::Passes,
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
            self.last_sequence.store(sequence + 1, Ordering::Relaxed);
            fence(Ordering::Release);
            self.last_value.store(image.value, Ordering::Relaxed);
            self.last_gpu_ns.store(image.gpu_ns, Ordering::Relaxed);
            self.last_gpu_end.store(image.end.0, Ordering::Relaxed);
            self.last_sequence.store(sequence + 2, Ordering::Release);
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
                let calibration = part
                    .calibration
                    .map_or_else(|| Calibration::first(&sample), |last| last.next(&sample));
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
            // A range lies in one batch: what stays open of the submission before lost its end.
            let lost = queue.open.len() as u64 + u64::from(queue.beyond);
            if lost > 0 {
                self.dropped.fetch_add(lost, Ordering::Relaxed);
            }
            queue.open.clear();
            queue.beyond = 0;
            queue.value = stamp.value;
        }
        let begun = match stamp.mark {
            TimestampMark::Begin(label) => {
                if queue.open.len() < queue.open.capacity() {
                    queue.open.push((label, stamp.ticks));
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
        let Some((label, begin)) = begun else {
            self.dropped.fetch_add(1, Ordering::Relaxed);
            return;
        };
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
            depth,
            begin: calibration.nanos_of(begin),
            end: calibration.nanos_of(stamp.ticks),
        };
        part.history.push(KeptRange::of(&range));
        self.ranges.fetch_add(1, Ordering::Relaxed);
        if depth == 0 && stamp.queue == self.main {
            let image = match part.image {
                Some(image) if image.value == stamp.value => image,
                _ => GpuImageTime {
                    value: stamp.value,
                    gpu_ns: 0,
                    end: Nanos(0),
                },
            };
            part.image = Some(GpuImageTime {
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
            if sequence % 2 == 1 {
                core::hint::spin_loop();
                continue;
            }
            let image = GpuImageTime {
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

/// Fixed (format): nanoseconds in a millisecond.
const NANOS_PER_MS: u64 = 1_000_000;

/// The word `scopes` is kept in.
const fn scopes_word(scopes: TimingScopes) -> u8 {
    match scopes {
        TimingScopes::Off => 0,
        TimingScopes::Passes => 1,
        TimingScopes::Labels => 2,
    }
}

#[cfg(test)]
mod tests;
