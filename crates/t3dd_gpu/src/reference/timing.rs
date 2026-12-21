//! The times of the card of a device of the reference backend (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/015-gpu-temps-gpu-marqueurs-diagnostic-en.md` §3.21):
//! an invented clock of the card, its calibration, and the timestamps its execution writes.
//!
//! **The invented clock.** The reference has no card: its clock of the card is the monotonic
//! clock of the system read from an origin of its own, taken at the opening, in ticks of a
//! period that is not a nanosecond, so that the layer must both align two origins and convert
//! two units, as with a card: a test that passes here proves the conversion, not a coincidence
//! of clocks.
//!
//! **The timestamps.** The execution of a `BeginTiming` or an `EndTiming`, in order in its
//! submission, reads the clock and puts the timestamp in the queue of its native queue,
//! `gpu.readback.slots` × `gpu.images_in_flight_capacity` places reserved at the opening; a full
//! queue never waits: it drops the timestamp **and every later one of the same submission**,
//! each counted (`timestamps_lost`), so that a lost end never pairs with the beginning of an
//! outer range; the layer drops the ranges the submission leaves open, counted too.
//! `take_timestamps` hands back only the timestamps whose submission's value the queue reached:
//! one taken early is kept aside, in the one place of its queue, until a later call.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicU64, Ordering};

use atomic_refcell::AtomicRefCell;
use t3dd_base::{MonotonicClock, Nanos};
use t3dd_collections::BoundedQueue;

use crate::backend::objects::NativeQueue;
use crate::reference::retire::ReferenceObjects;
use crate::retire::widen;
use crate::timing::{GpuTimestamp, TickPeriod, TimestampMark};

/// Fixed (structure): the ticks of the invented clock in three nanoseconds; its period is a
/// nanosecond and a half, never a nanosecond, so that the layer converts units.
const TICKS_PER_THREE_NANOS: u64 = 2;
/// Fixed (structure): three nanoseconds, the span the ticks above are counted on.
const THREE_NANOS: u64 = 3;
/// Fixed (structure): the period of a tick of the invented clock, in nanoseconds.
const TICK_NANOS: f64 = 1.5;

/// The times of the card of one device of the reference.
#[derive(Debug)]
pub(crate) struct ReferenceTiming {
    /// The origin of the invented clock of the card.
    clock: MonotonicClock,
    /// Per native queue, the timestamps executed, not handed back yet.
    written: Box<[BoundedQueue<GpuTimestamp>]>,
    /// Per native queue, a timestamp taken from its queue before its value was reached: handed
    /// back first, at a later call.
    aside: AtomicRefCell<Box<[Option<GpuTimestamp>]>>,
    /// Per native queue, the value of the submission that lost a timestamp, 0 for none: its
    /// later timestamps are dropped too.
    broken: Box<[AtomicU64]>,
    /// The timestamps lost since the opening.
    lost: AtomicU64,
    /// For the tests: the nanoseconds each sample of the two clocks is widened by.
    #[cfg(test)]
    widened: AtomicU64,
    /// For the tests: the samples of the two clocks taken.
    #[cfg(test)]
    samples: AtomicU64,
}

impl ReferenceTiming {
    /// The times of a device of `natives` native queues, `places` timestamps reserved per queue.
    pub(crate) fn new(natives: u32, places: NonZeroUsize) -> Self {
        Self {
            clock: MonotonicClock::start(),
            written: (0..natives).map(|_| BoundedQueue::new(places)).collect(),
            aside: AtomicRefCell::new(vec![None; widen(natives)].into_boxed_slice()),
            broken: (0..natives).map(|_| AtomicU64::new(0)).collect(),
            lost: AtomicU64::new(0),
            #[cfg(test)]
            widened: AtomicU64::new(0),
            #[cfg(test)]
            samples: AtomicU64::new(0),
        }
    }

    /// The invented clock of the card now, in its ticks.
    pub(crate) fn ticks(&self) -> u64 {
        self.clock.now().0 / THREE_NANOS * TICKS_PER_THREE_NANOS
    }

    /// The period of a tick of the invented clock.
    pub(crate) fn period() -> Option<TickPeriod> {
        TickPeriod::of_nanos(TICK_NANOS)
    }

    /// Writes a timestamp of `mark` for the submission of `value` on `queue`, now: executed in
    /// order in its submission. A full queue drops it and every later one of its submission,
    /// each counted.
    pub(crate) fn write(&self, queue: NativeQueue, value: u64, mark: TimestampMark) {
        let stamp = GpuTimestamp {
            queue,
            value,
            mark,
            ticks: self.ticks(),
        };
        let (Some(written), Some(broken)) = (
            self.written.get(widen(queue.0)),
            self.broken.get(widen(queue.0)),
        ) else {
            return;
        };
        // One submission at a time per queue executes: relaxed is enough.
        if broken.load(Ordering::Relaxed) == value || written.push(stamp).is_err() {
            broken.store(value, Ordering::Relaxed);
            self.lost.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// The timestamps lost since the opening.
    pub(crate) fn lost(&self) -> u64 {
        self.lost.load(Ordering::Relaxed)
    }

    /// Moves into `out` the timestamps whose submission's value their queue reached, oldest
    /// first on each queue; their count.
    pub(crate) fn take(&self, objects: &ReferenceObjects, out: &mut [GpuTimestamp]) -> usize {
        let Ok(mut aside) = self.aside.try_borrow_mut() else {
            return 0;
        };
        let mut count = 0;
        for (rank, (written, kept)) in self.written.iter().zip(aside.iter_mut()).enumerate() {
            let queue = NativeQueue(t3dd_base::saturated_u32(rank));
            let reached = objects.completed(queue);
            while count < out.len() {
                let Some(stamp) = kept.take().or_else(|| written.pop()) else {
                    break;
                };
                if stamp.value > reached {
                    *kept = Some(stamp);
                    break;
                }
                if let Some(place) = out.get_mut(count) {
                    *place = stamp;
                }
                count += 1;
            }
        }
        count
    }

    /// The monotonic clock and the invented clock of the card, read together.
    pub(crate) fn sample(&self, engine: &MonotonicClock) -> (Nanos, u64, Nanos) {
        let before = engine.now();
        let ticks = self.ticks();
        let after = engine.now();
        #[cfg(test)]
        let after = Nanos(after.0 + self.widened.load(Ordering::Relaxed));
        #[cfg(test)]
        self.samples.fetch_add(1, Ordering::Relaxed);
        (before, ticks, after)
    }

    /// For the tests: widens each later sample by `nanos`.
    #[cfg(test)]
    pub(crate) fn widen_samples(&self, nanos: u64) {
        self.widened.store(nanos, Ordering::Relaxed);
    }

    /// For the tests: the samples of the two clocks taken since the opening.
    #[cfg(test)]
    pub(crate) fn samples(&self) -> u64 {
        self.samples.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;

    use super::ReferenceTiming;
    use crate::backend::objects::NativeQueue;
    use crate::timing::TimestampMark;

    #[test]
    fn a_lost_timestamp_drops_the_rest_of_its_submission() {
        let places = NonZeroUsize::new(2).unwrap_or(NonZeroUsize::MIN);
        let timing = ReferenceTiming::new(1, places);
        let queue = NativeQueue(0);
        let label = crate::tape::format::TimingLabel(
            t3dd_collections::intern("gpu.test.lost")
                .unwrap_or_else(|error| panic!("a label: {error:?}")),
        );
        // An outer range and an inner one: the queue holds two timestamps, the third is lost.
        timing.write(queue, 1, TimestampMark::Begin(label));
        timing.write(queue, 1, TimestampMark::Begin(label));
        timing.write(queue, 1, TimestampMark::End);
        assert_eq!(timing.lost(), 1);
        // A place frees: the end of the outer range is lost all the same, never paired with
        // the inner beginning.
        let freed = timing.written.first().and_then(|written| written.pop());
        assert!(freed.is_some());
        timing.write(queue, 1, TimestampMark::End);
        assert_eq!(timing.lost(), 2);
        // The next submission is whole again.
        timing.write(queue, 2, TimestampMark::Begin(label));
        assert_eq!(timing.lost(), 2);
    }
}
