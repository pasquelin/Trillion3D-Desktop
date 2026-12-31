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
//! that draw is empty; one opened after a draw and closed in the same encoder too, and its end says
//! that the card did not time it ([`TimestampMark::EndUntimed`]).
//!
//! **The places.** The heap has `gpu.readback.slots` × the images in flight places per native queue,
//! reserved at the opening and shared by the queues; past the places one heap of the card takes, the
//! boundary spreads them over several, which nothing here sees. A batch takes one per mark, without
//! a lock, and chains them in their order; its submission notes the chain with its value; the
//! service point reads it once the queue reached the value, and gives the places back. A batch
//! thrown away gives them back at once.
//!
//! **What is lost.** Without a free place, the mark and the rest of its submission are dropped, each
//! counted; so are a timestamp that reads zero, or the one its place held before (never written),
//! and the rest of its submission: a lost end never closes an outer range. That rest is read all the
//! same, so that each place knows what it held.
//!
//! **The fallback.** A card that gives no time between two passes, or whose fallback is forced
//! (`gpu.path.force.timing` `command_buffer`), times whole commits (`commit_times.rs` of the
//! boundary). So does a card whose heap of Metal 4, or whose samples of Metal 3, never gave a time: a
//! submission read whole as zeros switches the device to the fallback, said once; a heap that gave a
//! time once is known to work, and its zeros stay losses. Each commit of a submission that
//! recorded a range is then one range of its own, [`WHOLE_COMMIT`], cut where it overlaps the one
//! before it on its queue; the ranges recorded follow, said not timed: their places keep their marks,
//! and the card writes nothing in the batches.
//!
//! Nothing here waits or locks, and no mark allocates once the device is open. The reading, off the
//! image, takes the bytes Metal gives for each run of places that follow each other, released at
//! once. Without a range recorded (`gpu.timing.scopes` `off`), nothing is written and nothing is read.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use crossbeam_queue::ArrayQueue;
use t3dd_base::noise::real;
use t3dd_base::{HasErrorCode, MonotonicClock, NS_PER_SECOND, saturated_u32};
use t3dd_gpu::{
    ClockSample, GpuCapabilities, GpuError, GpuTimestamp, NativeQueue, PathId, Technique,
    TickPeriod, TimestampMark, TimingLabel, Untimed,
};
use t3dd_metal_bridge as bridge;

use crate::device::{MetalDevice, refusal};
use crate::table::widen;

/// Fixed (format): the code of an end in the word of a mark, past every number of a name.
const END_OF_RANGE: u64 = u64::MAX;
/// Fixed (format): the code of the end of a range not timed inside its render pass, past every number
/// of a name.
const END_INSIDE_PASS: u64 = u64::MAX - 1;
/// Fixed (format): the code of the end of a range not timed inside its submission, as well.
const END_INSIDE_SUBMISSION: u64 = u64::MAX - 2;

/// Fixed (format): the name of the range of a whole commit, the one range timed by the fallback.
pub(crate) const WHOLE_COMMIT: &str = "gpu.commit";

/// `mark` in one word: the number of its label, [`END_OF_RANGE`], [`END_INSIDE_PASS`] or
/// [`END_INSIDE_SUBMISSION`].
fn code_of(mark: TimestampMark) -> u64 {
    match mark {
        TimestampMark::Begin(label) => u64::from(label.0.raw()),
        TimestampMark::End => END_OF_RANGE,
        TimestampMark::EndUntimed(Untimed::InsideRenderPass) => END_INSIDE_PASS,
        TimestampMark::EndUntimed(Untimed::WholeSubmission) => END_INSIDE_SUBMISSION,
    }
}

/// The mark of the word `code`; `None` for a number no name has, which no mark is written with.
fn mark_of(code: u64) -> Option<TimestampMark> {
    match code {
        END_OF_RANGE => return Some(TimestampMark::End),
        END_INSIDE_PASS => {
            return Some(TimestampMark::EndUntimed(Untimed::InsideRenderPass));
        }
        END_INSIDE_SUBMISSION => {
            return Some(TimestampMark::EndUntimed(Untimed::WholeSubmission));
        }
        _ => {}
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
    /// Whether whole commits are timed for it, not its marks.
    whole: bool,
    /// Whether one of its marks read as a time.
    answered: bool,
    /// The fallback: whether the card gave the times of its commits, once it answered.
    timed: Option<bool>,
}

/// What the service point is reading of one native queue.
#[derive(Debug, Default)]
struct Reading {
    /// The submission being read.
    marks: Option<SubmittedMarks>,
    /// The fallback: the times of the commits.
    commits: bridge::CommitReader,
    /// The fallback: the end of a range whose beginning is handed over.
    owed: Option<GpuTimestamp>,
    /// The fallback: the end of the last commit read, in ticks.
    end: u64,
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
    reading: ArrayQueue<Box<[Reading]>>,
    /// Whether whole commits are timed, not the passes: the fallback.
    whole: AtomicBool,
    /// Whether the card gave the time of a mark once.
    answers: AtomicBool,
    /// The label of the range of a whole commit.
    label: TimingLabel,
    /// For the tests: a heap whose timestamps read zero.
    #[cfg(test)]
    zeros: AtomicBool,
    /// The timestamps lost since the opening.
    lost: AtomicU64,
}

impl CardTimes {
    /// The times of a device of `natives` native queues, with `places` places in its heap. Off the
    /// image.
    fn new(natives: u32, places: u32, label: TimingLabel) -> Self {
        // A heap has a place at least: the boundary refuses an empty one.
        let count = widen(places.max(1));
        let free = ArrayQueue::new(count);
        for place in 0..places {
            // The queue holds every place: none is refused.
            let _ = free.push(place);
        }
        let reading = ArrayQueue::new(1);
        // An empty queue of one place: the push never fails.
        let _ = reading.push((0..natives).map(|_| Reading::default()).collect());
        Self {
            places: (0..places).map(|_| MarkPlace::default()).collect(),
            free,
            submitted: (0..natives).map(|_| ArrayQueue::new(count)).collect(),
            reading,
            whole: AtomicBool::new(false),
            answers: AtomicBool::new(false),
            label,
            #[cfg(test)]
            zeros: AtomicBool::new(false),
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
        let label = t3dd_collections::intern(WHOLE_COMMIT)
            .map(TimingLabel)
            .map_err(|_| GpuError::PathBlocked {
                capability: "timing",
                reason: "the table of the names is full",
            })?;
        let places = natives.saturating_mul(images).saturating_mul(slots);
        let times = Self::new(natives, places, label);
        let passes = [PathId::COUNTER_HEAP, PathId::STAGE_BOUNDARY_SAMPLES]
            .iter()
            .any(|path| capabilities.takes(Technique::Timing, *path));
        if !passes {
            times.time_commits(device)?;
        } else if let Err(refused) = device.reserve_timestamps(places) {
            times.fall_back(device, HasErrorCode::code(&refusal(refused)).as_str())?;
        }
        Ok(times)
    }

    /// Whether the card times the passes: the marks are written in the batches.
    pub(crate) fn passes_timed(&self) -> bool {
        !self.whole.load(Ordering::Relaxed)
    }

    /// Times whole commits from now on. Off the image.
    ///
    /// # Errors
    ///
    /// Why the boundary refuses them.
    pub(crate) fn time_commits(&self, device: &bridge::BridgeDevice) -> Result<(), GpuError> {
        // As many commits not read as marks: a submission read later than that had no place either.
        device
            .time_commits(saturated_u32(self.places.len()).max(1))
            .map_err(refusal)?;
        // After the boundary notes the commits: a submission said whole has its own.
        self.whole.store(true, Ordering::Release);
        Ok(())
    }

    /// The same, for a card whose passes have no time, for the reason `why`: said once.
    fn fall_back(&self, device: &bridge::BridgeDevice, why: &str) -> Result<(), GpuError> {
        self.time_commits(device)?;
        t3dd_journal::journal!(
            warn,
            t3dd_gpu::GPU_CHANNEL,
            "the card gives no time of its passes ({}): whole commits are timed",
            why
        );
        Ok(())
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
                    whole: self.whole.load(Ordering::Acquire),
                    answered: false,
                    timed: None,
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
                let Some(mut marks) = held.marks.take().or_else(|| submitted.pop()) else {
                    break;
                };
                if device.completed(*queue) < marks.value {
                    held.marks = Some(marks);
                    break;
                }
                let room = out.get_mut(count..).unwrap_or_default();
                if marks.whole {
                    let (written, read) =
                        self.read_whole(device, (rank, *queue), (&mut marks, held), room);
                    count += written;
                    if !read {
                        // A commit has not said its times yet, or `out` is full.
                        held.marks = Some(marks);
                        break;
                    }
                    continue;
                }
                count += self.read_some(device, (rank, *queue), &mut marks, room);
                if marks.left > 0 {
                    held.marks = Some(marks);
                } else {
                    self.judge(device, &marks);
                }
            }
        }
        // Its queue of one place is empty: the push never fails.
        let _ = self.reading.push(reading);
        count
    }

    /// Switches to the fallback when the card gave no time to any mark of `marks`, read whole, and
    /// never gave one before.
    fn judge(&self, device: &bridge::BridgeDevice, marks: &SubmittedMarks) {
        if marks.answered {
            if !self.answers.load(Ordering::Relaxed) {
                self.answers.store(true, Ordering::Relaxed);
            }
        } else if !self.answers.load(Ordering::Relaxed)
            && self.passes_timed()
            && let Err(refused) = self.fall_back(device, "its timestamps read zero")
        {
            t3dd_journal::journal!(
                warn,
                t3dd_gpu::GPU_CHANNEL,
                "the card gives no time at all: {}",
                HasErrorCode::code(&refused)
            );
        }
    }

    /// Reads into `out` the submission of `marks`, whose value `queue` reached, by the fallback: the
    /// range of each of its commits, then its own ranges, not timed, at the end of the last one.
    /// Nothing before each of its commits said its times: an image is never timed by a part of them;
    /// one without a time, all are lost. How many are written, and whether the submission is read
    /// whole.
    fn read_whole(
        &self,
        device: &bridge::BridgeDevice,
        (rank, queue): (u32, bridge::NativeQueue),
        (marks, held): (&mut SubmittedMarks, &mut Reading),
        out: &mut [GpuTimestamp],
    ) -> (usize, bool) {
        let value = marks.value;
        let stamp = |mark, ticks| GpuTimestamp {
            queue: NativeQueue(rank),
            value,
            mark,
            ticks,
        };
        let timed = match marks.timed {
            Some(timed) => timed,
            None => match device.read_commits(queue, value, &mut held.commits) {
                bridge::CommitTimes::NotYet => return (0, false),
                times => times == bridge::CommitTimes::Ready,
            },
        };
        marks.timed = Some(timed);
        let mut written = 0;
        while let Some(into) = out.get_mut(written) {
            if let Some(end) = held.owed.take() {
                *into = end;
                written += 1;
            } else if let Some((start, end)) = held.commits.next_commit() {
                let begin = start.max(held.end);
                held.end = end.max(begin);
                held.owed = Some(stamp(TimestampMark::End, held.end));
                *into = stamp(TimestampMark::Begin(self.label), begin);
                written += 1;
            } else if marks.left > 0 {
                let place = marks.next;
                // Read before the place goes: its next holder writes it.
                let next = self.next_of(place);
                let mark = self
                    .places
                    .get(widen(place))
                    .and_then(|held| mark_of(held.mark.load(Ordering::Relaxed)));
                // The queue holds every place: none is refused.
                let _ = self.free.push(place);
                marks.next = next;
                marks.left -= 1;
                match mark.filter(|_| timed) {
                    Some(mark) => {
                        let mark = match mark {
                            TimestampMark::End | TimestampMark::EndUntimed(_) => {
                                TimestampMark::EndUntimed(Untimed::WholeSubmission)
                            }
                            TimestampMark::Begin(_) => mark,
                        };
                        *into = stamp(mark, held.end);
                        written += 1;
                    }
                    None => self.count_lost(1),
                }
            } else {
                return (written, true);
            }
        }
        // `out` full: the next call says whether the submission is read whole.
        (written, false)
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
                    #[cfg(test)]
                    let ticks = if self.zeros.load(Ordering::Relaxed) {
                        0
                    } else {
                        ticks
                    };
                    marks.answered |= ticks != 0;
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

    /// Has every timestamp of the heap read zero, or no more, for the one test that needs the debug
    /// assertions.
    #[cfg(all(test, debug_assertions))]
    pub(crate) fn read_zeros(&self, zeros: bool) {
        self.zeros.store(zeros, Ordering::Relaxed);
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

    /// The times of a device of `natives` queues and `places` places, no card behind.
    fn card_times(natives: u32, places: u32) -> CardTimes {
        CardTimes::new(natives, places, TimingLabel(crate::tests::name()))
    }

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
        for mark in [
            TimestampMark::Begin(label),
            TimestampMark::End,
            TimestampMark::EndUntimed(Untimed::InsideRenderPass),
            TimestampMark::EndUntimed(Untimed::WholeSubmission),
        ] {
            assert_eq!(mark_of(code_of(mark)), Some(mark));
        }
    }

    /// A batch without a free place drops the mark and every later one, even once a place is free;
    /// the batches after it in the submission are dropped with it, their places given back.
    #[test]
    fn a_lost_mark_drops_the_rest_of_its_submission() {
        let times = card_times(1, 4);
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
        let times = card_times(1, 4);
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
        let times = card_times(1, 1);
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
        let times = card_times(1, 2);
        let _ = ends(&times, 2);
        let mut broken = false;
        assert_eq!(times.stamp_of(0, 0, &mut broken), None);
        assert_eq!(times.stamp_of(1, 7, &mut broken), None);
        assert!(broken);
        assert_eq!(alone(&times, 1, 7), None, "not written since");
        assert_eq!(alone(&times, 1, 8), Some(TimestampMark::End));
    }
}
