//! The times of the card of a device of the reference backend (`docs/design/gpu.md` §3.21):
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
//! queue drops the timestamp, never waits: the layer counts the range it leaves without a pair. `take_timestamps` hands back only the
//! timestamps whose submission's value the queue reached: one taken early is kept aside, in
//! the one place of its queue, until a later call.

use core::num::NonZeroUsize;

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
}

impl ReferenceTiming {
    /// The times of a device of `natives` native queues, `places` timestamps reserved per queue.
    pub(crate) fn new(natives: u32, places: NonZeroUsize) -> Self {
        Self {
            clock: MonotonicClock::start(),
            written: (0..natives).map(|_| BoundedQueue::new(places)).collect(),
            aside: AtomicRefCell::new(vec![None; widen(natives)].into_boxed_slice()),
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
    /// order in its submission. A full queue drops it.
    pub(crate) fn write(&self, queue: NativeQueue, value: u64, mark: TimestampMark) {
        let stamp = GpuTimestamp {
            queue,
            value,
            mark,
            ticks: self.ticks(),
        };
        if let Some(written) = self.written.get(widen(queue.0)) {
            // Full, the timestamp is dropped: the layer counts the range left without a pair.
            let _ = written.push(stamp);
        }
    }

    /// Moves into `out` the timestamps whose submission's value their queue reached, oldest
    /// first on each queue; their count.
    pub(crate) fn take(&self, objects: &ReferenceObjects, out: &mut [GpuTimestamp]) -> usize {
        let Ok(mut aside) = self.aside.try_borrow_mut() else {
            return 0;
        };
        let mut count = 0;
        for (rank, (written, kept)) in self.written.iter().zip(aside.iter_mut()).enumerate() {
            let queue = NativeQueue(u32::try_from(rank).unwrap_or(u32::MAX));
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
        (before, ticks, after)
    }
}
