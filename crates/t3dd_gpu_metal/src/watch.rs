//! The watch of the queues (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/007-gpu-soumission-fil-de-veille-attent.md` §3.11, F19): the watcher of the boundary arms
//! one notification per queue at the lowest value awaited, and sleeps until the first queue that
//! reaches its value wakes it, its bell rings, or the deadline passes.
//!
//! A cut and a wake are marks the wait reads before each sleep and after each end of one: each
//! is posed, then the bell of the watcher rung (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 6), which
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
    /// The wait of the closing, `gpu.device.close_wait_ms`, in microseconds, read at the opening
    /// (it takes effect at the next opening): no slice is longer, so that the slice in progress at
    /// a stop ends before the deadline of the closing (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 221).
    close_wait_us: u64,
    /// The turns of the loops of the waits, for the tests.
    #[cfg(test)]
    pub(crate) turns: AtomicU64,
    /// For the tests: the floor of the returns read by the wait is brought under this value,
    /// holding a return back (`u64::MAX`: nothing held; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2).
    #[cfg(test)]
    floor_hold: AtomicU64,
    /// For the tests: the last value the wait gave as awaited at a return (`NOTHING_ARMED` at
    /// first).
    #[cfg(test)]
    awaited: AtomicU64,
}

impl Watch {
    /// The watch of `queues` queues by `watcher`, waiting in `mode`, its slices of `slice_us`
    /// microseconds in the fallback by slices, none longer than `close_wait_ms`.
    pub(crate) fn new(
        watcher: bridge::Watcher,
        queues: u32,
        mode: MetalWatchMode,
        slice_us: u32,
        close_wait_ms: u32,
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
            close_wait_us: u64::from(close_wait_ms) * t3dd_base::US_PER_MS,
            #[cfg(test)]
            turns: AtomicU64::new(0),
            #[cfg(test)]
            floor_hold: AtomicU64::new(u64::MAX),
            #[cfg(test)]
            awaited: AtomicU64::new(NOTHING_ARMED),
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
        // The first sleep makes its thread the one the notifications wake (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
        // `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 10 (c)). A wait from another thread later reads the values reached,
        // may arm a notification and lower `armed` to its value, then is refused at its sleep by
        // the boundary and sent back to its loop as a wake: its notification wakes the bound
        // thread, at worst once more than it needed.
        let outcome = self.wait_with(device, &watcher, armed, timeout);
        // Taken from this queue of one place: it goes back.
        let _ = self.watcher.push(watcher);
        outcome
    }

    /// The body of `wait_any`, with the watcher held. A value the event of its queue reached
    /// before Metal returned its commit (Metal 4) is neither armed again on the event nor awaited
    /// by slices: the wait notes it as the value awaited at a return, reads the floor again, and
    /// sleeps on its bell, which that return rings (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 6).
    fn wait_with(
        &self,
        device: &MetalDevice,
        watcher: &bridge::Watcher,
        armed: &[NativeWait],
        timeout: NanoDuration,
    ) -> WaitOutcome {
        let total = Duration::from_nanos(timeout.0);
        let deadline = Instant::now().checked_add(total);
        // One bit per queue whose value awaited at a return this wait wrote.
        let mut awaiting = 0_u32;
        let outcome = loop {
            #[cfg(test)]
            self.turns.fetch_add(1, Ordering::Relaxed);
            // The oldest queue not reached, the one the fallback by slices sleeps on.
            let mut oldest = None;
            // Whether a value waits for the return of its commit alone.
            let mut late = false;
            let mut reached = false;
            for wait in armed {
                let Ok(queue) = device.native_queue(wait.queue) else {
                    continue;
                };
                let (event, floor) = self.completed_parts(device, queue);
                if event.min(floor) >= wait.value {
                    reached = true;
                    break;
                }
                if event >= wait.value {
                    // The value awaited at the return, then the floor read again: the return
                    // that raises it past the value rings the bell, or this read sees it.
                    self.await_return(device, queue, wait.value);
                    awaiting |= 1_u32.checked_shl(wait.queue.0).unwrap_or(0);
                    if self.completed_parts(device, queue).1 >= wait.value {
                        reached = true;
                        break;
                    }
                    late = true;
                    continue;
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
            if reached {
                break WaitOutcome::Reached;
            }
            if let Some(mark) = self.mark() {
                break mark;
            }
            let left = deadline.map_or(total, |deadline| {
                deadline.saturating_duration_since(Instant::now())
            });
            if left.is_zero() {
                break WaitOutcome::TimedOut;
            }
            // A refusal is the sleep of a thread other than the bound one (`wait_any`): it is
            // read as a wake, never as a deadline passed. A value late on its return sleeps on
            // the bell, in either mode.
            let slept = match self.mode {
                MetalWatchMode::Notify => self.sleep(device, watcher, left),
                MetalWatchMode::Slices if late => watcher.wait(left).map(|_| ()),
                MetalWatchMode::Slices => self.sleep_a_slice(watcher, oldest, left),
            };
            if slept.is_err() {
                break WaitOutcome::Woken;
            }
        };
        // Nothing awaited at a return any more: a ring left after it wakes the next sleep once.
        while awaiting != 0 {
            let rank = awaiting.trailing_zeros();
            awaiting &= awaiting - 1;
            if let Some(queue) = device.queues.get(widen(rank)) {
                self.await_return(device, *queue, NOTHING_ARMED);
            }
        }
        outcome
    }

    /// The event of `queue` and the floor of its returns, as the boundary gives them; in the
    /// tests, the floor brought under the value held back.
    #[inline]
    fn completed_parts(&self, device: &MetalDevice, queue: bridge::NativeQueue) -> (u64, u64) {
        let parts = device.bridge().completed_parts(queue);
        #[cfg(test)]
        let parts = (parts.0, parts.1.min(self.floor_hold.load(Ordering::SeqCst)));
        parts
    }

    /// Gives `value` to the boundary as the value awaited at a return on `queue`
    /// (`NOTHING_ARMED`: none); in the tests, kept as the last value given.
    #[inline]
    fn await_return(&self, device: &MetalDevice, queue: bridge::NativeQueue, value: u64) {
        device.bridge().await_return(queue, value);
        #[cfg(test)]
        self.awaited.store(value, Ordering::SeqCst);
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
        // Never longer than the wait of the closing: the slice in progress at a stop ends before
        // its deadline (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 221).
        let slice = Duration::from_micros(self.slice_us().min(self.close_wait_us)).min(left);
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

    /// Holds the floor of the returns the wait reads under `value`.
    pub(crate) fn hold_floor_under(&self, value: u64) {
        self.floor_hold
            .store(value.saturating_sub(1), Ordering::SeqCst);
    }

    /// Lets the floor held go, then rings the bell of the watcher, as the return does.
    pub(crate) fn let_the_floor_go(&self) {
        self.floor_hold.store(u64::MAX, Ordering::SeqCst);
        self.bell.ring();
    }

    /// The last value the wait gave as awaited at a return, if any.
    pub(crate) fn awaited(&self) -> Option<u64> {
        Some(self.awaited.load(Ordering::SeqCst)).filter(|value| *value != NOTHING_ARMED)
    }
}
