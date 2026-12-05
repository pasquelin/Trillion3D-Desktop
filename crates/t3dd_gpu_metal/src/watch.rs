//! The watch of the queues (`docs/design/gpu.md` §3.11, F19): the watcher of the boundary arms
//! one notification per queue at the lowest value awaited, and sleeps until the first queue that
//! reaches its value wakes it, its bell rings, or the deadline passes.
//!
//! A cut and a wake are marks the wait reads before each sleep and after each end of one: each
//! is posed, then the bell of the watcher rung (`docs/design/gpu.md` amendment 20 line 6), which
//! ends the sleep of the watch thread at once. In the fallback by slices
//! (`gpu.watch.metal_mode = slices`), the wait sleeps on the oldest queue by slices of
//! `gpu.watch.metal_slice_us`, which nothing cuts, and reads the marks between them.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use core::time::Duration;
use std::time::Instant;

use crossbeam_queue::ArrayQueue;
use t3dd_base::NanoDuration;
use t3dd_gpu::{MetalWatchMode, NativeWait, WaitOutcome};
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
    /// The bell of the watcher, rung by a cut and a wake from any thread.
    bell: bridge::WatchBell,
    /// For each queue, the lowest value a notification is armed at and not yet come.
    armed: Box<[AtomicU64]>,
    /// The wait is cut, for good.
    cut: AtomicBool,
    /// A wake is posed, taken by the next wait that reads it.
    woken: AtomicBool,
    /// How the watcher waits, `gpu.watch.metal_mode`, read at the opening.
    mode: MetalWatchMode,
    /// The slice of a wait in the fallback by slices, in microseconds:
    /// `gpu.watch.metal_slice_us`, changed at a service point (`set_slice`).
    slice_us: AtomicU64,
}

impl Watch {
    /// The watch of `queues` queues by `watcher`, waiting in `mode`, its slices of `slice_us`
    /// microseconds in the fallback by slices.
    pub(crate) fn new(
        watcher: bridge::Watcher,
        queues: u32,
        mode: MetalWatchMode,
        slice_us: u32,
    ) -> Self {
        let bell = watcher.bell();
        let cell = ArrayQueue::new(1);
        // An empty queue of one place: the push never fails.
        let _ = cell.push(watcher);
        Self {
            watcher: cell,
            bell,
            armed: (0..queues).map(|_| AtomicU64::new(NOTHING_ARMED)).collect(),
            cut: AtomicBool::new(false),
            woken: AtomicBool::new(false),
            mode,
            slice_us: AtomicU64::new(u64::from(slice_us)),
        }
    }

    /// Takes `slice_us`, a new value of `gpu.watch.metal_slice_us`: the next slice reads it.
    pub(crate) fn set_slice(&self, slice_us: u32) {
        self.slice_us.store(u64::from(slice_us), Ordering::Relaxed);
    }

    /// The slice of a wait in the fallback by slices, in microseconds.
    pub(crate) fn slice_us(&self) -> u64 {
        self.slice_us.load(Ordering::Relaxed)
    }

    /// Cuts the wait, for good: the wait in progress returns at once, and every one after.
    pub(crate) fn cut(&self) {
        self.cut.store(true, Ordering::Release);
        self.bell.ring();
    }

    /// Wakes the wait once: the wait in progress returns at once, or the next one does.
    pub(crate) fn wake(&self) {
        self.woken.store(true, Ordering::Release);
        self.bell.ring();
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
            // The oldest queue not reached, the one the fallback by slices sleeps on.
            let mut oldest = None;
            for wait in armed {
                let Ok(queue) = device.native_queue(wait.queue) else {
                    continue;
                };
                if device.bridge.completed(queue) >= wait.value {
                    return WaitOutcome::Reached;
                }
                oldest.get_or_insert((queue, wait.value));
                if self.mode == MetalWatchMode::Slices {
                    continue;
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
            let slept = match self.mode {
                MetalWatchMode::Notify => self.sleep(device, watcher, left),
                MetalWatchMode::Slices => self.sleep_a_slice(watcher, oldest, left),
            };
            if slept.is_err() {
                return WaitOutcome::Woken;
            }
        }
    }

    /// Sleeps at most `left`, until a notification armed comes or the bell rings: the queues
    /// whose notification came are armed at nothing again. The marks are read by the loop.
    fn sleep(
        &self,
        device: &MetalDevice,
        watcher: &bridge::Watcher,
        left: Duration,
    ) -> Result<(), bridge::BridgeError> {
        if watcher.wait(left)? == bridge::WakeOutcome::Woken {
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
        Ok(())
    }

    /// Sleeps one slice, at most `left`, on the value of the oldest queue, if any; without one
    /// (no wait of a known queue), until the deadline or the bell.
    fn sleep_a_slice(
        &self,
        watcher: &bridge::Watcher,
        oldest: Option<(bridge::NativeQueue, u64)>,
        left: Duration,
    ) -> Result<(), bridge::BridgeError> {
        let slice = Duration::from_micros(self.slice_us.load(Ordering::Relaxed)).min(left);
        match oldest {
            Some((queue, value)) => watcher.wait_slice(queue, value, slice).map(|_| ()),
            None => watcher.wait(left).map(|_| ()),
        }
    }
}

#[cfg(test)]
impl Watch {
    /// Whether a wait holds the watcher now.
    pub(crate) fn is_waiting(&self) -> bool {
        self.watcher.is_empty()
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
