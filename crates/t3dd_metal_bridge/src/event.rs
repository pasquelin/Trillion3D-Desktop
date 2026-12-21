//! The shared events of the native queues and their notifications (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/007-gpu-soumission-fil-de-veille-attent.md` §3.11;
//! P80, P81 of the audit; the mark P176 of the `unsafe` of structure).
//!
//! Each native queue has its shared event, signaled by each submission with the value the
//! boundary gives (P73); the processor reads it (`signaledValue`). Metal has no wait on "one of
//! several values": **the first queue that finishes wakes**. Arming a value sets a notification
//! of that queue's event at that value, with a block made **once per queue, at the opening**,
//! and taken again at each arming. The block runs on the dispatch queue of a listener the
//! boundary makes (a thread of the system, not ours); it only raises a flag and wakes the watch
//! thread, which sleeps on its own system wake with its fault delay. Its bell ([`WatchBell`]),
//! rung from any thread, ends that sleep at once: what cuts or wakes a wait from outside.
//!
//! **The life of the blocks and the listener (P81).** Each arming counts one notification in
//! flight; the block takes it back as the last thing it does. The watcher that dies with none in
//! flight lets them go; one that dies with a notification still armed (a value never reached)
//! keeps its listener and its blocks until the end of the process: Metal may still call them.
//!
//! The fallback (`gpu.watch.metal_mode = slices`): the bounded wait of the event of the oldest
//! armed queue (`waitUntilSignaledValue:timeoutMS:`), by slices ([`Watcher::wait_slice`]).

use core::ptr::NonNull;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use core::time::Duration;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{Thread, ThreadId};
use std::time::Instant;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::{MTLDevice, MTLSharedEvent, MTLSharedEventListener};

use crate::device::DeviceId;
use crate::queue::{NOTHING_SUBMITTED, NativeQueue};
use crate::{BridgeError, keep_forever};

std::thread_local! {
    /// The identity of the calling thread, read once per thread: a wait compares it to the thread
    /// bound without copying the handle of either (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 10 (c)).
    static THIS_THREAD: ThreadId = std::thread::current().id();
}

/// The identity of the calling thread: one read of a value of the thread once it is set; while
/// the values of the thread are torn down, read from its handle.
fn this_thread() -> ThreadId {
    THIS_THREAD
        .try_with(|id| *id)
        .unwrap_or_else(|_| std::thread::current().id())
}

/// The shared events of the native queues of a device, one per queue. `objc2-metal` marks the
/// events `Send` and `Sync` itself.
#[derive(Debug)]
pub(crate) struct QueueEvents {
    events: Box<[Retained<ProtocolObject<dyn MTLSharedEvent>>]>,
}

impl QueueEvents {
    /// One event per queue, `count` queues. Allocates once, at the opening.
    pub(crate) fn new(
        device: &ProtocolObject<dyn MTLDevice>,
        count: usize,
    ) -> Result<Self, BridgeError> {
        let events = (0..count)
            .map(|_| device.newSharedEvent().ok_or(BridgeError::NativeRefused))
            .collect::<Result<_, _>>()?;
        Ok(Self { events })
    }

    /// The event of `queue`. The queue is one of this device's: [`NativeQueue`] values are made
    /// by the timelines of the same count.
    #[inline]
    pub(crate) fn event(&self, queue: NativeQueue) -> Option<&ProtocolObject<dyn MTLSharedEvent>> {
        self.events.get(queue.index()).map(|event| &**event)
    }

    /// The value the GPU reached on `queue`: one message to its event.
    #[inline]
    pub(crate) fn completed(&self, queue: NativeQueue) -> u64 {
        // A queue past this device's has had nothing submitted.
        self.event(queue)
            .map_or(NOTHING_SUBMITTED, |event| event.signaledValue())
    }

    /// A count of the event of `queue`, for a pool of that queue.
    pub(crate) fn retained(
        &self,
        queue: NativeQueue,
    ) -> Option<Retained<ProtocolObject<dyn MTLSharedEvent>>> {
        self.events.get(queue.index()).cloned()
    }

    /// Keeps every event until the end of the process (P4).
    pub(crate) fn keep(&self) -> usize {
        for event in self.events.iter() {
            keep_forever(event);
        }
        self.events.len()
    }

    /// Waits at most `milliseconds` for the event of `queue` to reach `value` (P80: bounded);
    /// whether it did. Off the image: the destruction of the device.
    pub(crate) fn wait_for(&self, queue: NativeQueue, value: u64, milliseconds: u64) -> bool {
        self.event(queue)
            .is_some_and(|event| event.waitUntilSignaledValue_timeoutMS(value, milliseconds))
    }

    fn all_retained(&self) -> Box<[Retained<ProtocolObject<dyn MTLSharedEvent>>]> {
        self.events.iter().map(Retained::clone).collect()
    }
}

/// The type of the block of a notification, as Metal takes it.
type NotifyFn = dyn Fn(NonNull<ProtocolObject<dyn MTLSharedEvent>>, u64);

/// The block of the notifications of one queue (P176).
struct NotifyBlock(RcBlock<NotifyFn>);

// SAFETY: P176 — `block2` cannot yet say a block is safe between threads ("thread-safe blocks are
// not yet representable", docs.rs, read), and `RcBlock` is neither `Send` nor `Sync`. The block
// moves with the watcher, each time by ownership: from the opening to the thread that waits, the
// watch thread or a second thread, served one after the other by the queue of one place that
// holds the watcher; then, if the watcher dies with a notification in flight, to the thread that
// destroys the device, through the way back of the watcher (`WakeShared::returned`). While
// the watcher holds it, Metal calls it by its own reference, on the listener's dispatch queue:
// its closure, built below, holds only an `Arc` of atomics and an index, and is
// `Send + Sync + 'static`. Nothing of ours shares it by reference, so `Sync` is not asked.
unsafe impl Send for NotifyBlock {}

/// What the blocks, the bells and the watch thread share: one flag per queue, the mark of a bell,
/// and the thread to wake.
#[derive(Debug)]
struct WakeShared {
    woken: Box<[AtomicBool]>,
    /// Raised by a bell, taken once by the wait it ends.
    rung: AtomicBool,
    /// Set once, by the watch thread; read by the blocks on the listener's thread and by the
    /// bells, one atomic read, without a lock nor an allocation.
    sleeper: OnceLock<Thread>,
    /// The notifications armed whose block has not ended yet.
    in_flight: AtomicU64,
    /// Raised by the destruction of the device: nothing is armed any more (F3, step 1).
    stopped: AtomicBool,
    /// The listener and the blocks of a watcher that died with a notification in flight, given
    /// back to the device, which gives them back after its one wait, or keeps them. A lock taken
    /// only by the death of the watcher and of the device, never on the path of an image.
    returned: Mutex<Option<WatchParts>>,
}

/// The listener and the blocks of a watcher.
#[derive(Debug)]
struct WatchParts {
    /// `objc2-metal` marks it `Send` and `Sync`.
    listener: Retained<MTLSharedEventListener>,
    blocks: Box<[NotifyBlock]>,
}

impl WatchParts {
    /// Keeps them until the end of the process: Metal may still call them. Gives the count of
    /// what is kept.
    fn keep(&self) -> usize {
        keep_forever(&self.listener);
        for block in self.blocks.iter() {
            let _kept: *mut block2::Block<NotifyFn> = RcBlock::into_raw(RcBlock::clone(&block.0));
        }
        1 + self.blocks.len()
    }
}

impl core::fmt::Debug for NotifyBlock {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("NotifyBlock")
    }
}

/// The time and the sleep of the wait of the destruction ([`WatchHold::notifications_done_by`]):
/// the monotonic clock of the system and its sleep ([`SystemClock`]), or, in the tests, a clock
/// the test drives.
pub(crate) trait CloseClock {
    /// The time now.
    fn now(&mut self) -> Instant;

    /// Sleeps `duration`.
    fn sleep(&mut self, duration: Duration);
}

/// The monotonic clock of the system, and the sleep of the thread.
#[derive(Debug)]
pub(crate) struct SystemClock;

impl CloseClock for SystemClock {
    fn now(&mut self) -> Instant {
        Instant::now()
    }

    fn sleep(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

/// A step of the one wait of the destruction: whether `done` holds by `deadline`, on the time of
/// `clock`. Reads `done`; false, sleeps the shorter of `step` and the time left, and reads again,
/// never past the deadline: no core spins, and at most one step past the moment it holds.
pub(crate) fn done_by(
    deadline: Instant,
    step: Duration,
    clock: &mut impl CloseClock,
    mut done: impl FnMut() -> bool,
) -> bool {
    loop {
        if done() {
            return true;
        }
        let left = deadline.saturating_duration_since(clock.now());
        if left.is_zero() {
            return false;
        }
        clock.sleep(step.min(left));
    }
}

/// What the device holds of its watcher, for its destruction (F3, P81).
#[derive(Debug)]
pub(crate) struct WatchHold(Arc<WakeShared>);

impl WatchHold {
    /// Step 1 of the destruction: the watcher arms nothing more. `SeqCst`, against the count of
    /// the arming: either the arming sees the stop, or the wait below sees its count.
    pub(crate) fn stop_arming(&self) {
        self.0.stopped.store(true, Ordering::SeqCst);
    }

    /// Part of the one wait of the destruction: whether every notification armed ran its block
    /// by `deadline`, on the time of `clock`. Reads the count of the notifications in flight; not
    /// zero, sleeps the shorter of `step` and the time left, and reads again, never past the
    /// deadline. Nothing wakes it, since a block gives its count back as its last act: no core
    /// spins. Nothing in flight (the ordinary case), one atomic read; blocks in flight, one wake
    /// per step, and at most one step past the end of the last.
    pub(crate) fn notifications_done_by(
        &self,
        deadline: Instant,
        step: Duration,
        clock: &mut impl CloseClock,
    ) -> bool {
        done_by(deadline, step, clock, || {
            self.0.in_flight.load(Ordering::SeqCst) == 0
        })
    }

    /// The listener and the blocks a watcher gave back, given back in turn once the wait is
    /// over (nothing in flight), or kept (`keep`). Gives the count of what is kept.
    pub(crate) fn release_returned(&self, keep: bool) -> usize {
        let Ok(mut returned) = self.0.returned.lock() else {
            return 0;
        };
        match returned.take() {
            Some(parts) if keep => parts.keep(),
            Some(parts) => {
                drop(parts);
                0
            }
            None => 0,
        }
    }
}

/// The watcher of a device: it arms the notifications of the queues and sleeps until one comes.
/// Owned by the watch thread; `Send`, not `Sync`.
pub struct Watcher {
    device: DeviceId,
    events: Box<[Retained<ProtocolObject<dyn MTLSharedEvent>>]>,
    /// Its listener and blocks; taken out only by its death.
    parts: Option<WatchParts>,
    shared: Arc<WakeShared>,
}

impl core::fmt::Debug for Watcher {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("Watcher")
            .field("device", &self.device)
            .field("queues", &self.events.len())
            .finish()
    }
}

/// What a wait of the watcher gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WakeOutcome {
    /// A notification came: [`Watcher::take_woken`] says which queues.
    Woken,
    /// The bell of the watcher was rung ([`WatchBell::ring`]), and no notification came.
    Rung,
    /// The deadline of the wait came with no notification: never before it.
    TimedOut,
}

/// The bell of a watcher (F19; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 6): rung from any thread, it
/// ends the wait of the watch thread at once, which says [`WakeOutcome::Rung`]; a ring before the
/// wait is kept for that one wait. `Send` and `Sync`; a clone rings the same bell.
#[derive(Clone, Debug)]
pub struct WatchBell(Arc<WakeShared>);

impl WatchBell {
    /// Rings the bell: raises its mark (`Release`), then wakes the watch thread, if one is bound.
    /// One atomic write and one atomic read, and a call to the system only if the thread sleeps.
    /// No wait, no allocation, from any thread.
    #[inline]
    pub fn ring(&self) {
        self.0.rung.store(true, Ordering::Release);
        if let Some(sleeper) = self.0.sleeper.get() {
            sleeper.unpark();
        }
    }
}

impl Watcher {
    /// The watcher of the queues of `events`, its listener and its blocks made once, here.
    pub(crate) fn new(device: DeviceId, events: &QueueEvents) -> Self {
        let shared = Arc::new(WakeShared {
            woken: (0..events.events.len())
                .map(|_| AtomicBool::new(false))
                .collect(),
            rung: AtomicBool::new(false),
            sleeper: OnceLock::new(),
            in_flight: AtomicU64::new(0),
            stopped: AtomicBool::new(false),
            returned: Mutex::new(None),
        });
        let blocks = (0..events.events.len())
            .map(|queue| {
                let shared = Arc::clone(&shared);
                let wake = move |_: NonNull<ProtocolObject<dyn MTLSharedEvent>>, _: u64| {
                    // `Release`: the watch thread, which reads the flag with `Acquire`, then
                    // reads the event's value, which the system has published.
                    if let Some(flag) = shared.woken.get(queue) {
                        flag.store(true, Ordering::Release);
                    }
                    if let Some(sleeper) = shared.sleeper.get() {
                        sleeper.unpark();
                    }
                    // The last thing the block does. `Release`: the block's work happens before
                    // the death of the watcher that reads the count with `Acquire`.
                    shared.in_flight.fetch_sub(1, Ordering::Release);
                };
                assert_send_sync_static(&wake);
                NotifyBlock(RcBlock::new(wake))
            })
            .collect();
        Self {
            device,
            events: events.all_retained(),
            parts: Some(WatchParts {
                listener: MTLSharedEventListener::new(),
                blocks,
            }),
            shared,
        }
    }

    /// What the device holds of its watcher.
    pub(crate) fn hold(&self) -> WatchHold {
        WatchHold(Arc::clone(&self.shared))
    }

    /// The device of the watcher.
    pub fn device(&self) -> DeviceId {
        self.device
    }

    /// The bell that ends its wait from another thread (F19). Off the image: it counts one holder
    /// more of what the watcher shares.
    pub fn bell(&self) -> WatchBell {
        WatchBell(Arc::clone(&self.shared))
    }

    /// Makes the calling thread the one the notifications wake: the watch thread, before its
    /// first wait. Refused if another thread is already the one. Once bound, one atomic read and
    /// a comparison of identities, the handle of the thread never copied.
    pub fn bind_to_this_thread(&self) -> Result<(), BridgeError> {
        // The first binding, off the image: the handle of the thread taken once; another thread
        // that bound first wins, and this one is refused.
        let bound = self.shared.sleeper.get_or_init(std::thread::current).id();
        if bound == this_thread() {
            Ok(())
        } else {
            Err(BridgeError::NotWatchThread)
        }
    }

    /// Arms a notification of `queue` at `value` (F19 `arm_notify`, P81): the block of that
    /// queue runs once the event reaches the value. A queue past the device's is refused.
    pub fn arm(&self, queue: NativeQueue, value: u64) -> Result<(), BridgeError> {
        let event = self
            .events
            .get(queue.index())
            .ok_or(BridgeError::UnknownQueue)?;
        let parts = self.parts.as_ref().ok_or(BridgeError::UnknownQueue)?;
        let block = parts
            .blocks
            .get(queue.index())
            .ok_or(BridgeError::UnknownQueue)?;
        // Counted before the arming, so that the block's taking back never comes first; `SeqCst`
        // against the stop of the destruction (`WatchHold::stop_arming`).
        self.shared.in_flight.fetch_add(1, Ordering::SeqCst);
        if self.shared.stopped.load(Ordering::SeqCst) {
            self.shared.in_flight.fetch_sub(1, Ordering::SeqCst);
            // The device is destroyed: nothing is armed any more (F3).
            return Err(BridgeError::NotLive);
        }
        // SAFETY: P81 — the listener and the block live as long as a notification can call
        // them: the watcher owns them and counts each arming until its block ends; a watcher that
        // dies with one in flight gives them to the device, which gives them back only after its
        // one wait saw none in flight, or keeps them until the end of the process. The page of
        // `notify(_:atValue:block:)` says neither that Metal copies the block nor that it retains
        // the listener: nothing here rests on it. The pointer is the block's, of the type Metal
        // takes.
        unsafe {
            event.notifyListener_atValue_block(&parts.listener, value, RcBlock::as_ptr(&block.0))
        };
        Ok(())
    }

    /// Sleeps until a notification comes, the bell rings, or `timeout` passes (F19 `wait_any`,
    /// P80: bounded). A notification or a ring that came before the call ends it at once. A
    /// notification is said first ([`WakeOutcome::Woken`]), the mark of a ring then kept for the
    /// next wait; a ring alone is said once ([`WakeOutcome::Rung`]), its mark taken (`swap`,
    /// `AcqRel`) before each sleep and after each wake. A wake with neither (a wake left by a
    /// notification already taken, or one the system makes without a cause) sleeps again for what
    /// is left: [`WakeOutcome::TimedOut`] only at the deadline, `timeout` after the call, computed
    /// once on the monotonic clock. The calling thread must be the bound one.
    pub fn wait(&self, timeout: Duration) -> Result<WakeOutcome, BridgeError> {
        self.bind_to_this_thread()?;
        let deadline = Instant::now().checked_add(timeout);
        loop {
            if self.any_woken() {
                return Ok(WakeOutcome::Woken);
            }
            // `Acquire`: what the ringer did before it rang happens before this return.
            if self.shared.rung.swap(false, Ordering::AcqRel) {
                return Ok(WakeOutcome::Rung);
            }
            // A deadline past what the clock counts: no end, each sleep the whole `timeout`.
            let left = deadline.map_or(timeout, |deadline| {
                deadline.saturating_duration_since(Instant::now())
            });
            if left.is_zero() {
                return Ok(WakeOutcome::TimedOut);
            }
            std::thread::park_timeout(left);
        }
    }

    fn any_woken(&self) -> bool {
        self.shared
            .woken
            .iter()
            .any(|flag| flag.load(Ordering::Acquire))
    }

    /// Whether a notification of `queue` came since the last call, and clears it. `Acquire`:
    /// pairs with the block's `Release`.
    pub fn take_woken(&self, queue: NativeQueue) -> bool {
        self.shared
            .woken
            .get(queue.index())
            .is_some_and(|flag| flag.swap(false, Ordering::Acquire))
    }

    /// The fallback by slices: waits at most `slice` for the event of `queue` to reach `value`
    /// (P80, bounded). Whether it was reached. The calling thread must be the bound one, as for
    /// [`Watcher::wait`]: no other thread blocks on the watcher. The native wait counts whole
    /// milliseconds: the slice rounds up, and never to 0 ms, which would return at once and spin
    /// a core at the end of each wait run out.
    pub fn wait_slice(
        &self,
        queue: NativeQueue,
        value: u64,
        slice: Duration,
    ) -> Result<bool, BridgeError> {
        self.bind_to_this_thread()?;
        // The native wait counts whole milliseconds: the slice rounded up to one.
        let milliseconds =
            u64::try_from(slice.as_micros().div_ceil(u128::from(t3dd_base::US_PER_MS)))
                .unwrap_or(u64::MAX)
                .max(1);
        let event = self
            .events
            .get(queue.index())
            .ok_or(BridgeError::UnknownQueue)?;
        Ok(event.waitUntilSignaledValue_timeoutMS(value, milliseconds))
    }
}

impl Drop for Watcher {
    /// The watcher gives its listener and its blocks back only after the last notification it
    /// armed (P81): with one still in flight, they go back to the device, which gives them back
    /// after its one wait, or keeps them; once the device is gone, they are kept until the end of
    /// the process. Never a wait here. One atomic read.
    fn drop(&mut self) {
        let Some(parts) = self.parts.take() else {
            return;
        };
        if self.shared.in_flight.load(Ordering::Acquire) == 0 {
            return;
        }
        if self.shared.stopped.load(Ordering::SeqCst) {
            parts.keep();
            return;
        }
        match self.shared.returned.lock() {
            Ok(mut returned) => *returned = Some(parts),
            Err(_) => {
                parts.keep();
            }
        }
    }
}

#[cfg(test)]
impl WatchHold {
    /// Sets the count of the notifications in flight, as armings and blocks would.
    pub(crate) fn set_in_flight(&self, count: u64) {
        self.0.in_flight.store(count, Ordering::SeqCst);
    }
}

#[cfg(test)]
impl Watcher {
    /// The notifications armed whose block has not ended.
    pub(crate) fn in_flight(&self) -> u64 {
        self.shared.in_flight.load(Ordering::Acquire)
    }

    /// A count of what the blocks share, whose number of holders says which blocks live.
    pub(crate) fn shared_count(&self) -> Arc<impl Sized + use<>> {
        Arc::clone(&self.shared)
    }
}

/// Checks, at compile time, that the closure of a block is `Send + Sync + 'static`, as Metal
/// calling it on another thread asks (P176, P209).
pub(crate) fn assert_send_sync_static<F: Send + Sync + 'static>(_: &F) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::{NO_ADAPTER_AT_THE_FLOOR, allocations, floor_adapter, options};
    use crate::device::{OpenedDevice, open};
    use crate::queue::ApiPath;
    use crate::test_support::Must;
    use std::sync::mpsc;

    /// A device of the Metal 3 path, or `None`, said, on a machine without an adapter at the
    /// floor.
    fn opened() -> Option<OpenedDevice> {
        let Some(adapter) = floor_adapter() else {
            eprintln!("skipped: {NO_ADAPTER_AT_THE_FLOOR}");
            return None;
        };
        Some(open(adapter.registry_id, &options(ApiPath::Metal3)).must())
    }

    /// Rings the bell of `opened`, bound to this thread, `rounds` times, each once the wait of
    /// this thread, with a deadline of 10 s, has begun: each wait says `Rung`, none above `bound`
    /// from the ring to the return. Gives the delays, sorted.
    fn ring_rounds(opened: &OpenedDevice, rounds: usize, bound: Duration) -> Vec<Duration> {
        const DEADLINE: Duration = Duration::from_secs(10);
        /// How long the ringer lets the waiter fall asleep: never a condition of success.
        const LET_SLEEP: Duration = Duration::from_millis(1);
        opened.watcher.bind_to_this_thread().must();
        let bell = opened.watcher.bell();
        let (ready, asked) = mpsc::channel::<()>();
        let (rang, heard) = mpsc::channel::<Instant>();
        let ringer = std::thread::spawn(move || {
            for () in asked {
                std::thread::sleep(LET_SLEEP);
                let at = Instant::now();
                bell.ring();
                if rang.send(at).is_err() {
                    return;
                }
            }
        });
        let mut delays = Vec::with_capacity(rounds);
        for round in 0..rounds {
            ready.send(()).must();
            let outcome = opened.watcher.wait(DEADLINE).must();
            let returned = Instant::now();
            let at = heard.recv().must();
            let delay = returned.saturating_duration_since(at);
            assert_eq!(outcome, WakeOutcome::Rung, "round {round}");
            assert!(delay < bound, "round {round}: {delay:?}");
            delays.push(delay);
        }
        drop(ready);
        ringer.join().must();
        delays.sort_unstable();
        delays
    }

    /// `a_rung_wait_ends_at_the_ring` (F19; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 6): the watch
    /// thread waits with a deadline of 10 s, another thread rings the bell once the wait has
    /// begun, ten times: each wait says `Rung`, none above 1 s, a bound that tells a ring lost
    /// (the wait then lasts its 10 s) from the delays the load of the whole suite gives; the
    /// promptness is measured by `a_rung_wait_returns_at_once`. Fault seen failing: the mark
    /// raised without `unpark`, the wait lasts its 10 s.
    #[test]
    fn a_rung_wait_ends_at_the_ring() {
        /// The rounds: enough to see a ring lost, few enough under the load of the suite.
        const ROUNDS: usize = 10;
        /// The longest a ring may take to end the wait, under the load of the whole suite.
        const BOUND: Duration = Duration::from_secs(1);
        let Some(opened) = opened() else {
            return;
        };
        assert_eq!(ring_rounds(&opened, ROUNDS, BOUND).len(), ROUNDS);
    }

    /// `a_rung_wait_returns_at_once` (F19; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 6): as
    /// `a_rung_wait_ends_at_the_ring`, a hundred times, none above 100 ms, and the median from the
    /// ring to the return under 1 ms. A median of time, run in the step `bridge-alloc` of
    /// `tools/check.sh`, by its few tests, not under the load of the whole suite. The median and
    /// the worst are said, for the report. Fault seen failing: the mark raised without `unpark`,
    /// the wait lasts its 10 s.
    #[test]
    #[ignore = "run by the step bridge-alloc of tools/check.sh: a median of time, off load"]
    fn a_rung_wait_returns_at_once() {
        const ROUNDS: usize = 100;
        /// The longest a ring may take to end the wait, off the load of the suite.
        const BOUND: Duration = Duration::from_millis(100);
        let Some(opened) = opened() else {
            return;
        };
        let delays = ring_rounds(&opened, ROUNDS, BOUND);
        let (median, worst) = (delays[ROUNDS / 2], delays[ROUNDS - 1]);
        eprintln!("a ring to the return of the wait: median {median:?}, worst {worst:?}");
        assert!(median < Duration::from_millis(1), "median {median:?}");
    }

    /// `a_ring_before_the_wait_is_kept_once` (F19): a ring before any wait ends the next wait at
    /// once (`Rung`), and that one alone: the wait after it times out at its deadline. Fault seen
    /// failing: the mark read by `load`, the second wait says `Rung` too.
    #[test]
    fn a_ring_before_the_wait_is_kept_once() {
        const DEADLINE: Duration = Duration::from_secs(10);
        const SHORT: Duration = Duration::from_millis(20);
        let Some(opened) = opened() else {
            return;
        };
        opened.watcher.bind_to_this_thread().must();
        opened.watcher.bell().ring();
        let began = Instant::now();
        assert_eq!(opened.watcher.wait(DEADLINE), Ok(WakeOutcome::Rung));
        assert!(began.elapsed() < DEADLINE, "the ring was not kept");
        assert_eq!(opened.watcher.wait(SHORT), Ok(WakeOutcome::TimedOut));
    }

    /// `a_watcher_is_bound_once` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 10 (c)): the first
    /// thread that binds the watcher is the one: binding again from it, or waiting on it, is
    /// accepted, by its identity read once; another thread is refused, its binding and its wait,
    /// and the bound thread keeps the watcher. Faults posed, seen failing: the identity of the
    /// thread not compared (another thread accepted); the identity of the thread bound read as
    /// another (the bound thread refused).
    #[test]
    fn a_watcher_is_bound_once() {
        let Some(opened) = opened() else {
            return;
        };
        // The device and its service point stay in `opened`, until the end of the test.
        let OpenedDevice { watcher, .. } = opened;
        watcher.bind_to_this_thread().must();
        watcher.bind_to_this_thread().must();
        assert_eq!(watcher.wait(Duration::ZERO), Ok(WakeOutcome::TimedOut));
        // The watcher lent to another thread, and given back.
        let (watcher, bound, waited) = std::thread::spawn(move || {
            let bound = watcher.bind_to_this_thread();
            let waited = watcher.wait(Duration::ZERO);
            (watcher, bound, waited)
        })
        .join()
        .must();
        assert_eq!(bound, Err(BridgeError::NotWatchThread));
        assert_eq!(waited, Err(BridgeError::NotWatchThread));
        watcher.bind_to_this_thread().must();
    }

    /// `a_ring_allocates_nothing` (F19, C-2): ringing the bell, its watch thread bound, allocates
    /// nothing, from the watch thread or another. Run in the step `bridge-alloc` of
    /// `tools/check.sh`, without debug assertions, as the test of the path of an image.
    #[test]
    #[ignore = "run by the step bridge-alloc of tools/check.sh, without debug assertions"]
    fn a_ring_allocates_nothing() {
        if cfg!(debug_assertions) {
            eprintln!(
                "skipped: objc2 checks every message under debug assertions, which allocates"
            );
            return;
        }
        let Some(opened) = opened() else {
            return;
        };
        opened.watcher.bind_to_this_thread().must();
        let bell = opened.watcher.bell();
        let (count, ()) = allocations(|| bell.ring());
        assert_eq!(count, 0, "a ring on the watch thread allocates");
        let other = bell.clone();
        let (count, ()) = std::thread::spawn(move || allocations(|| other.ring()))
            .join()
            .must();
        assert_eq!(count, 0, "a ring from another thread allocates");
        assert_eq!(
            opened.watcher.wait(Duration::ZERO),
            Ok(WakeOutcome::Rung),
            "the rings are kept"
        );
    }
}
