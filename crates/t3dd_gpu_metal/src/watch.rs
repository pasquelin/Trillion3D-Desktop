//! The watch of the queues (`docs/design/gpu.md` §3.11, F19): the watcher of the boundary arms
//! one notification per queue at the lowest value awaited, and sleeps until the first queue that
//! reaches its value wakes it, or the deadline passes.
//!
//! A cut and a wake are marks the wait reads between its pieces: the watcher of the boundary has
//! no call that ends its sleep from another thread yet (its bell comes with `metal-pont-copies`,
//! `docs/design/gpu.md` amendment 20 line 6), so the wait sleeps by pieces of at most
//! `gpu.watch.metal_slice_us`, the bound the fallback by slices already accepts to see an end of
//! the card; a notification still ends a piece at once.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use core::time::Duration;
use std::time::Instant;

use crossbeam_queue::ArrayQueue;
use t3dd_base::NanoDuration;
use t3dd_gpu::{NativeWait, WaitOutcome};
use t3dd_metal_bridge as bridge;

use crate::device::MetalDevice;
use crate::table::widen;

/// Fixed (structure): no notification armed on a queue.
const NOTHING_ARMED: u64 = u64::MAX;

/// The watcher of a device and the marks of its wait.
#[derive(Debug)]
pub(crate) struct Watch {
    /// The watcher, taken by the wait of the watch thread and given back after it.
    watcher: ArrayQueue<bridge::Watcher>,
    /// For each queue, the lowest value a notification is armed at and not yet come.
    armed: Box<[AtomicU64]>,
    /// The wait is cut, for good.
    cut: AtomicBool,
    /// A wake is posed, taken by the next end of a piece.
    woken: AtomicBool,
    /// The longest piece of a wait.
    piece: Duration,
}

impl Watch {
    /// The watch of `queues` queues by `watcher`, its pieces of `piece_us` microseconds.
    pub(crate) fn new(watcher: bridge::Watcher, queues: u32, piece_us: u64) -> Self {
        let cell = ArrayQueue::new(1);
        // An empty queue of one place: the push never fails.
        let _ = cell.push(watcher);
        Self {
            watcher: cell,
            armed: (0..queues).map(|_| AtomicU64::new(NOTHING_ARMED)).collect(),
            cut: AtomicBool::new(false),
            woken: AtomicBool::new(false),
            piece: Duration::from_micros(piece_us),
        }
    }

    /// Cuts the wait, for good: the wait in progress returns at the end of its piece.
    pub(crate) fn cut(&self) {
        self.cut.store(true, Ordering::Release);
    }

    /// Wakes the wait once: the wait in progress returns at the end of its piece, or the next
    /// one at once.
    pub(crate) fn wake(&self) {
        self.woken.store(true, Ordering::Release);
    }

    /// The mark that ends a wait, if one is posed: a cut first, which stays; a wake, taken.
    fn mark(&self) -> Option<WaitOutcome> {
        if self.cut.load(Ordering::Acquire) {
            return Some(WaitOutcome::Cut);
        }
        self.woken
            .swap(false, Ordering::AcqRel)
            .then_some(WaitOutcome::Woken)
    }

    /// Waits until a value of `armed` is reached on `device`, a mark is posed, or `timeout`
    /// passed: the deadline computed once; never `TimedOut` before it. A value reached is said
    /// before a wake posed, which the next wait takes.
    pub(crate) fn wait_any(
        &self,
        device: &MetalDevice,
        armed: &[NativeWait],
        timeout: NanoDuration,
    ) -> WaitOutcome {
        if self.cut.load(Ordering::Acquire) {
            return WaitOutcome::Cut;
        }
        // Only the watch thread waits: the watcher is here, but for a second waiter, which a
        // wake sends back to its loop.
        let Some(watcher) = self.watcher.pop() else {
            return WaitOutcome::Woken;
        };
        // The first wait makes its thread the one the notifications wake; a wait from another
        // thread later is refused by the boundary, and sent back to its loop as a wake.
        let outcome = match watcher.bind_to_this_thread() {
            Ok(()) => self.wait_with(device, &watcher, armed, timeout),
            Err(_) => WaitOutcome::Woken,
        };
        // Taken from this queue of one place: it goes back.
        let _ = self.watcher.push(watcher);
        outcome
    }

    /// The body of `wait_any`, with the watcher held.
    fn wait_with(
        &self,
        device: &MetalDevice,
        watcher: &bridge::Watcher,
        armed: &[NativeWait],
        timeout: NanoDuration,
    ) -> WaitOutcome {
        let total = Duration::from_nanos(timeout.0);
        let deadline = Instant::now().checked_add(total);
        loop {
            for wait in armed {
                let Ok(queue) = device.native_queue(wait.queue) else {
                    continue;
                };
                if device.bridge.completed(queue) >= wait.value {
                    return WaitOutcome::Reached;
                }
                let Some(lowest) = self.armed.get(widen(wait.queue.0)) else {
                    continue;
                };
                if wait.value < lowest.load(Ordering::Acquire)
                    && watcher.arm(queue, wait.value).is_ok()
                {
                    lowest.store(wait.value, Ordering::Release);
                }
            }
            if let Some(mark) = self.mark() {
                return mark;
            }
            let left = deadline.map_or(total, |deadline| {
                deadline.saturating_duration_since(Instant::now())
            });
            if left.is_zero() {
                return WaitOutcome::TimedOut;
            }
            // The watch thread is the bound one: a refusal is the call of another thread, which
            // the layer never makes; it is read as a wake, never as a deadline passed.
            match watcher.wait(left.min(self.piece)) {
                Ok(bridge::WakeOutcome::Woken) => {
                    for (rank, lowest) in self.armed.iter().enumerate() {
                        if device
                            .queues
                            .get(rank)
                            .is_some_and(|queue| watcher.take_woken(*queue))
                        {
                            lowest.store(NOTHING_ARMED, Ordering::Release);
                        }
                    }
                }
                Ok(bridge::WakeOutcome::TimedOut) => {}
                Err(_) => return WaitOutcome::Woken,
            }
        }
    }
}

#[cfg(test)]
impl Watch {
    /// The watcher, taken out for a watch of other pieces in a test; dropped before its device.
    pub(crate) fn take_watcher(&self) -> Option<bridge::Watcher> {
        self.watcher.pop()
    }

    /// The lowest value a notification of `queue` is armed at and not yet come, if any: a
    /// notification armed comes even to a wait entered after it.
    pub(crate) fn armed_at(&self, queue: t3dd_gpu::NativeQueue) -> Option<u64> {
        self.armed
            .get(widen(queue.0))
            .map(|lowest| lowest.load(Ordering::Acquire))
            .filter(|value| *value != NOTHING_ARMED)
    }
}
