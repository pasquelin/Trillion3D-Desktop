//! The times of the card (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/015-gpu-temps-gpu-marqueurs-diagnostic-en.md`
//! §3.21): the ranges of timing of the tapes written by the card in the heap of timestamps of the
//! boundary, read back at the service point, and the clock of the card calibrated.
//!
//! **Where a mark is written.** Always between two encoders, by the command buffer: inside one, a
//! card by tiles gives no true time of a command (see the boundary, `counters.rs`). In a pass of
//! copies or of compute, the open encoder ends and the next command opens another. A render pass is
//! never cut for a mark, which would store and load its targets again: the marks recorded before
//! its first draw are written before it opens (without a draw, those before the first end of a
//! range); every other mark of it is kept, in its order, and written once its encoder ends. A range
//! that holds the first draw is so as long as the part of the pass it closes with; one ended before
//! that draw, or opened after a draw, is empty.
//!
//! **The places.** The heap has `gpu.readback.slots` × the images in flight places per native queue,
//! reserved at the opening and shared by the queues. A batch takes one per mark, without a lock, and
//! chains them in their order; its submission notes the chain with its value; the service point
//! reads it once the queue reached the value, and gives the places back. A batch thrown away gives
//! them back at once.
//!
//! **What is lost.** Without a free place, the mark and the rest of its submission are dropped, each
//! counted; so are a timestamp that reads zero, or the one its place held before (never written),
//! and the rest of its submission: a lost end never closes an outer range. That rest is read all the
//! same, so that each place knows what it held.
//!
//! Nothing here waits or locks, and no mark allocates once the device is open. The reading, off the
//! image, takes the bytes Metal gives for each run of places that follow each other, released at
//! once. Without a range recorded (`gpu.timing.scopes` `off`), nothing is written and nothing is read.

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use crossbeam_queue::ArrayQueue;
use t3dd_base::noise::real;
use t3dd_base::{MonotonicClock, NS_PER_SECOND, saturated_u32};
use t3dd_gpu::{
    ClockSample, GpuCapabilities, GpuError, GpuTimestamp, NativeQueue, PathId, Technique,
    TickPeriod, TimestampMark, TimingLabel,
};
use t3dd_metal_bridge as bridge;

use crate::device::{MetalDevice, refusal};
use crate::table::widen;

/// Fixed (format): the code of an end in the word of a mark, past every number of a name.
const END_OF_RANGE: u64 = u64::MAX;

/// Why a device without the heap of timestamps gives no time.
const NOT_CARRIED: GpuError = GpuError::PathBlocked {
    capability: "timing",
    reason: "the times of the card are carried by the heap of timestamps of Metal 4 alone",
};

/// `mark` in one word: the number of its label, or [`END_OF_RANGE`].
fn code_of(mark: TimestampMark) -> u64 {
    match mark {
        TimestampMark::Begin(label) => u64::from(label.0.raw()),
        TimestampMark::End => END_OF_RANGE,
    }
}

/// The mark of the word `code`; `None` for a number no name has, which no mark is written with.
fn mark_of(code: u64) -> Option<TimestampMark> {
    if code == END_OF_RANGE {
        return Some(TimestampMark::End);
    }
    let label = TimingLabel::from_word(u32::try_from(code).ok()?)?;
    Some(TimestampMark::Begin(label))
}

/// One place of the heap, as the realization follows it. Held by one at a time: the batch that took
/// it, its submission, then the service point, which each pass it on by a queue; so relaxed words.
#[derive(Debug, Default)]
struct MarkPlace {
    /// What its timestamp marks.
    mark: AtomicU64,
    /// The place of the next mark of its submission; meaningless on the last one.
    next: AtomicU32,
    /// The timestamp read from it last: read again, it was not written since.
    last: AtomicU64,
}

/// The marks of a batch, in their order: a chain of places.
#[derive(Debug, Default)]
pub(crate) struct BatchMarks {
    /// The first and the last place of the chain; meaningless when it holds none.
    first: u32,
    last: u32,
    /// The places of the chain.
    held: u32,
    /// The marks dropped after them for want of a place.
    lost: u32,
}

/// The marks of a submission, not read yet.
#[derive(Debug)]
struct SubmittedMarks {
    /// The value it signals on its queue.
    value: u64,
    /// The first place left to read.
    next: u32,
    /// The places left to read.
    left: u32,
    /// Whether a timestamp before them was lost: they are lost too.
    broken: bool,
}

/// The times of the card of a device.
#[derive(Debug)]
pub(crate) struct CardTimes {
    places: Box<[MarkPlace]>,
    /// The places no mark holds.
    free: ArrayQueue<u32>,
    /// Per native queue, the submissions that timed something, in their order. Each holds a place
    /// at least: as many as the places, so never full.
    submitted: Box<[ArrayQueue<SubmittedMarks>]>,
    /// Per native queue, the submission being read, taken before its value was reached or left
    /// when the buffer of the layer was full. Held by the one service point that reads.
    reading: ArrayQueue<Box<[Option<SubmittedMarks>]>>,
    /// The timestamps lost since the opening.
    lost: AtomicU64,
}

impl CardTimes {
    /// The times of a device of `natives` native queues, with `places` places in its heap. Off the
    /// image.
    fn new(natives: u32, places: u32) -> Self {
        // A heap has a place at least: the boundary refuses an empty one.
        let count = widen(places.max(1));
        let free = ArrayQueue::new(count);
        for place in 0..places {
            // The queue holds every place: none is refused.
            let _ = free.push(place);
        }
        let reading = ArrayQueue::new(1);
        // An empty queue of one place: the push never fails.
        let _ = reading.push((0..natives).map(|_| None).collect());
        Self {
            places: (0..places).map(|_| MarkPlace::default()).collect(),
            free,
            submitted: (0..natives).map(|_| ArrayQueue::new(count)).collect(),
            reading,
            lost: AtomicU64::new(0),
        }
    }

    /// Reserves the heap of `device` and what follows it: `slots` marks per image in flight of
    /// each of its `natives` native queues. Off the image.
    ///
    /// # Errors
    ///
    /// Why this device gives no time of the card: the device opens without them, and its
    /// calibration says it.
    pub(crate) fn open(
        device: &bridge::BridgeDevice,
        capabilities: &GpuCapabilities,
        natives: u32,
        images: u32,
        slots: u32,
    ) -> Result<Self, GpuError> {
        // Under Metal 3, or with the fallback forced (`gpu.path.force.timing`): neither is carried.
        if !capabilities.takes(Technique::Timing, PathId::COUNTER_HEAP) {
            return Err(NOT_CARRIED);
        }
        let places = natives.saturating_mul(images).saturating_mul(slots);
        device
            .reserve_timestamps(places)
            .map_err(|error| match error {
                bridge::BridgeError::PathBlocked => NOT_CARRIED,
                bridge::BridgeError::NativeRefused => GpuError::NativeRefused {
                    object: "the heap of the timestamps of the card",
                },
                other => refusal(other),
            })?;
        Ok(Self::new(natives, places))
    }

    /// The place after `place` in its chain.
    pub(crate) fn next_of(&self, place: u32) -> u32 {
        self.places
            .get(widen(place))
            .map_or(place, |held| held.next.load(Ordering::Relaxed))
    }

    /// Takes a place for `mark` at the end of `marks`: `None`, counted in `marks`, without a free
    /// one, and for every later mark of the batch. A pop of a queue and two or three words written.
    pub(crate) fn take_place(&self, marks: &mut BatchMarks, mark: TimestampMark) -> Option<u32> {
        let taken = if marks.lost == 0 {
            self.free.pop()
        } else {
            None
        };
        let Some(place) = taken else {
            marks.lost = marks.lost.saturating_add(1);
            return None;
        };
        if let Some(held) = self.places.get(widen(place)) {
            held.mark.store(code_of(mark), Ordering::Relaxed);
        }
        if marks.held == 0 {
            marks.first = place;
        } else {
            self.link(marks.last, place);
        }
        marks.last = place;
        marks.held += 1;
        Some(place)
    }

    /// Chains `next` after `place`.
    fn link(&self, place: u32, next: u32) {
        if let Some(held) = self.places.get(widen(place)) {
            held.next.store(next, Ordering::Relaxed);
        }
    }

    /// Gives back `count` places of a chain from `place`.
    fn free_chain(&self, mut place: u32, count: u32) {
        for _ in 0..count {
            // Read before the place goes: its next holder writes it.
            let next = self.next_of(place);
            // The queue holds every place: none is refused.
            let _ = self.free.push(place);
            place = next;
        }
    }

    /// Gives back the places of a batch thrown away, never submitted.
    pub(crate) fn give_back(&self, marks: &BatchMarks) {
        self.free_chain(marks.first, marks.held);
    }

    /// Joins the marks of the next batch of a submission, `batch`, to those of the batches before
    /// it, `whole`; dropped and counted if one before lost a mark.
    pub(crate) fn join(&self, whole: &mut BatchMarks, batch: &BatchMarks) {
        if whole.lost > 0 {
            self.give_back(batch);
            whole.lost = whole
                .lost
                .saturating_add(batch.held)
                .saturating_add(batch.lost);
            return;
        }
        if batch.held > 0 {
            if whole.held == 0 {
                whole.first = batch.first;
            } else {
                self.link(whole.last, batch.first);
            }
            whole.last = batch.last;
            whole.held += batch.held;
        }
        whole.lost = batch.lost;
    }

    /// Notes that the submission of `value` on the native queue of rank `queue` writes `marks`. One
    /// push of a queue; nothing for a submission that times nothing.
    pub(crate) fn note_submitted(&self, queue: u32, value: u64, marks: &BatchMarks) {
        self.count_lost(marks.lost);
        if marks.held == 0 {
            return;
        }
        let noted = self.submitted.get(widen(queue)).is_some_and(|submitted| {
            submitted
                .push(SubmittedMarks {
                    value,
                    next: marks.first,
                    left: marks.held,
                    broken: false,
                })
                .is_ok()
        });
        if !noted {
            // Never: a queue of the device, with a place per place of the heap. The card may still
            // write these places: they stay taken.
            self.count_lost(marks.held);
        }
    }

    /// Counts `count` timestamps lost.
    fn count_lost(&self, count: u32) {
        if count > 0 {
            self.lost.fetch_add(u64::from(count), Ordering::Relaxed);
        }
    }

    /// The timestamps lost since the opening.
    pub(crate) fn lost(&self) -> u64 {
        self.lost.load(Ordering::Relaxed)
    }

    /// Moves into `out` the timestamps of the submissions the queues of `device` reached, oldest
    /// first on each; their count. A second reader at once, which the layer never makes, reads
    /// none.
    pub(crate) fn take(
        &self,
        device: &bridge::BridgeDevice,
        queues: &[bridge::NativeQueue],
        out: &mut [GpuTimestamp],
    ) -> usize {
        let Some(mut reading) = self.reading.pop() else {
            return 0;
        };
        let mut count = 0;
        let ranks = (0_u32..).zip(queues);
        for (((rank, queue), submitted), held) in
            ranks.zip(self.submitted.iter()).zip(reading.iter_mut())
        {
            while count < out.len() {
                let Some(mut marks) = held.take().or_else(|| submitted.pop()) else {
                    break;
                };
                if device.completed(*queue) < marks.value {
                    *held = Some(marks);
                    break;
                }
                let room = out.get_mut(count..).unwrap_or_default();
                count += self.read_some(device, (rank, *queue), &mut marks, room);
                if marks.left > 0 {
                    *held = Some(marks);
                }
            }
        }
        // Its queue of one place is empty: the push never fails.
        let _ = self.reading.push(reading);
        count
    }

    /// Reads into `out` as many timestamps of `marks`, whose value `queue` reached, as it holds;
    /// their count. The places that follow each other in the heap are read by one call.
    fn read_some(
        &self,
        device: &bridge::BridgeDevice,
        (rank, queue): (u32, bridge::NativeQueue),
        marks: &mut SubmittedMarks,
        out: &mut [GpuTimestamp],
    ) -> usize {
        let mut written = 0;
        while marks.left > 0 && written < out.len() {
            let first = marks.next;
            let most = marks.left.min(saturated_u32(out.len() - written));
            let mut count = 1;
            let mut next = self.next_of(first);
            while count < most && next == first + count {
                count += 1;
                next = self.next_of(next);
            }
            let before = written;
            let mut place = first;
            let read =
                device.read_timestamps(queue, marks.value, first..first + count, &mut |ticks| {
                    let stamp = self.stamp_of(place, ticks, &mut marks.broken);
                    place += 1;
                    if let (Some(mark), Some(into)) = (stamp, out.get_mut(written)) {
                        *into = GpuTimestamp {
                            queue: NativeQueue(rank),
                            value: marks.value,
                            mark,
                            ticks,
                        };
                        written += 1;
                    }
                });
            marks.broken |= read != Ok(true);
            for place in first..first + count {
                // The queue holds every place: none is refused.
                let _ = self.free.push(place);
            }
            marks.next = next;
            marks.left -= count;
            self.count_lost(count - saturated_u32(written - before));
        }
        written
    }

    /// What the timestamp `ticks` read from `place` marks; `None` when the card did not write it:
    /// zero, or what the place held at its last reading. `broken` says from then on that the
    /// submission lost one: `None` for each later one, noted all the same as what its place held.
    fn stamp_of(&self, place: u32, ticks: u64, broken: &mut bool) -> Option<TimestampMark> {
        let held = self.places.get(widen(place))?;
        let before = held.last.swap(ticks, Ordering::Relaxed);
        *broken |= ticks == 0 || ticks == before;
        if *broken {
            return None;
        }
        mark_of(held.mark.load(Ordering::Relaxed))
    }

    /// The places free now, for the tests.
    #[cfg(test)]
    pub(crate) fn free_places(&self) -> usize {
        self.free.len()
    }
}

impl MetalDevice {
    /// The clock of the card read between two readings of `clock` (F24, §3.21).
    ///
    /// # Errors
    ///
    /// Why this device gives no time of the card.
    pub(crate) fn sample_clocks(&self, clock: &MonotonicClock) -> Result<ClockSample, GpuError> {
        if let Err(refused) = &self.timing {
            return Err(*refused);
        }
        let before = clock.now();
        let read = self.bridge().sample_timestamp_clock().map_err(refusal)?;
        let after = clock.now();
        // Both far below 2^53: exact as floats.
        let period = real(NS_PER_SECOND) / real(read.frequency.get());
        Ok(ClockSample {
            gpu_ticks: read.ticks,
            before,
            after,
            period: TickPeriod::of_nanos(period).ok_or(GpuError::PathBlocked {
                capability: "timing",
                reason: "the card states a period of its clock out of range",
            })?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The marks written and read on the card are tried in `crate::tests::timing`.

    /// The marks `count` ends take in `times`.
    fn ends(times: &CardTimes, count: u32) -> BatchMarks {
        let mut marks = BatchMarks::default();
        for _ in 0..count {
            let _ = times.take_place(&mut marks, TimestampMark::End);
        }
        marks
    }

    #[test]
    fn a_mark_comes_back_from_its_word() {
        let label = TimingLabel(crate::tests::name());
        for mark in [TimestampMark::Begin(label), TimestampMark::End] {
            assert_eq!(mark_of(code_of(mark)), Some(mark));
        }
    }

    /// A batch without a free place drops the mark and every later one, even once a place is free;
    /// the batches after it in the submission are dropped with it, their places given back.
    #[test]
    fn a_lost_mark_drops_the_rest_of_its_submission() {
        let times = CardTimes::new(1, 4);
        let other = ends(&times, 1);
        let mut first = ends(&times, 4);
        assert_eq!((first.held, first.lost), (3, 1));
        times.give_back(&other);
        assert_eq!(times.take_place(&mut first, TimestampMark::End), None);
        let second = ends(&times, 1);
        assert_eq!((second.held, second.lost), (1, 0));
        let mut whole = BatchMarks::default();
        times.join(&mut whole, &first);
        times.join(&mut whole, &second);
        assert_eq!((whole.held, whole.lost), (3, 3));
        assert_eq!(times.free_places(), 1, "the place of the second batch");
        times.note_submitted(0, 1, &whole);
        assert_eq!(times.lost(), 3);
    }

    #[test]
    fn a_batch_thrown_away_gives_its_places_back() {
        let times = CardTimes::new(1, 4);
        let marks = ends(&times, 3);
        assert_eq!(times.free_places(), 1);
        times.give_back(&marks);
        assert_eq!(times.free_places(), 4);
        assert_eq!(times.lost(), 0);
    }

    /// What `place` marks, read as `ticks` in a submission that lost nothing before it.
    fn alone(times: &CardTimes, place: u32, ticks: u64) -> Option<TimestampMark> {
        times.stamp_of(place, ticks, &mut false)
    }

    /// A zero and the value read before are both a place the card did not write.
    #[test]
    fn a_place_never_written_marks_nothing() {
        let times = CardTimes::new(1, 1);
        let _ = ends(&times, 1);
        assert_eq!(alone(&times, 0, 0), None);
        assert_eq!(alone(&times, 0, 7), Some(TimestampMark::End));
        assert_eq!(alone(&times, 0, 7), None);
        assert_eq!(alone(&times, 0, 8), Some(TimestampMark::End));
        assert_eq!(alone(&times, 0, 0), None, "a zero after a time");
    }

    /// After a timestamp lost, the rest of the submission marks nothing, yet each place notes what
    /// it held: read again unwritten by a later submission, it gives no old time.
    #[test]
    fn a_place_read_after_a_loss_gives_no_old_time_later() {
        let times = CardTimes::new(1, 2);
        let _ = ends(&times, 2);
        let mut broken = false;
        assert_eq!(times.stamp_of(0, 0, &mut broken), None);
        assert_eq!(times.stamp_of(1, 7, &mut broken), None);
        assert!(broken);
        assert_eq!(alone(&times, 1, 7), None, "not written since");
        assert_eq!(alone(&times, 1, 8), Some(TimestampMark::End));
    }
}
