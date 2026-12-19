//! The thread that watches the counters of a device (§3.11): one per device opened by the
//! module, asleep in the system until a value armed is reached, and asleep without a deadline
//! when nothing is in flight. Once a value is reached, it asks the service of the module when a
//! service point armed it, and wakes each handle `arm_wake` armed on it. It is the one part of
//! the device that calls the realization from another thread: the device stops it, and waits
//! for its end, before the realization drops.
//!
//! **The closing.** The stop of the module gives the device its system back, then gives the
//! watcher its share of the device: the watcher gives its share of the realization back, then
//! lets that device go, so that the share the device holds is the last; when no one else holds
//! the device, it closes on the watcher's thread (the realization waits there for the work in
//! flight, at most `gpu.device.close_wait_ms`), its system after it, and the watcher ends. On
//! the watcher's own thread, the part that watches never waits for its own end.
//!
//! **The cut.** The stop never waits for the deadline of a hang: it takes a share of the
//! realization before it gives the device, sets the stop, cuts the wait of the watcher
//! (`SubmitBackend::cut_wait`), lets its share go, then says it to the watcher, which waits for
//! that word before it lets the device go, so that the share the device holds stays the last.
//! The part that watches holds a share of the realization from the start of the watcher:
//! dropped on another thread than the watcher's, it cuts through it, and lets it go after the
//! end of the watcher.

use core::iter;
use core::num::{NonZeroU32, NonZeroUsize};
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering, fence};
use core::time::Duration;
use std::sync::{Arc, OnceLock};
use std::thread::{self, Thread};
use std::time::Instant;

use t3dd_base::NanoDuration;
use t3dd_collections::BoundedQueue;
use t3dd_frame::conductor::WakeHandle;
use t3dd_module::ServiceRequester;
use t3dd_tasks::{
    CallingThread, DedicatedContext, DedicatedSpec, DedicatedThread, TaskError, calling_thread,
    on_conductor_thread,
};
use t3dd_topology::ThreadClass;

use crate::backend::DeviceBackend;
use crate::backend::objects::{NativeQueue, NativeWait};
use crate::backend::submit::WaitOutcome;
use crate::device::GpuDevice;
use crate::encode::queue_at;
use crate::image_gate::ImageGate;
use crate::model::error::GpuError;
use crate::queue::QueueRole;
use crate::queue::timeline::TimelinePoint;
use crate::retire::widen;
use crate::system::GpuSystem;

/// The reserves of the background reservoir of a family, read by
/// [`GpuDevice::count_background_reserves`] and by `gpu.status`: those free now, and its places,
/// the reserves the surfaces brought included. The places of a realization that grows its
/// reservoir (Metal) are its starting size and the growths made; those of the reference, which
/// does not grow it, its whole capacity from the start (the starting size × the growth allowed).
/// Exact at rest only: read while another thread takes or gives back, the two numbers are a
/// snapshot; either way, only `free == places` read at rest says every reserve came back. The
/// places counting the growths, a reserve lost that a growth replaced still reads one free fewer
/// than the places.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReserveCount {
    /// The reserves free now.
    pub free: u32,
    /// The reserves the reservoir holds when every one is back.
    pub places: u32,
}

/// Fixed (format): the name of the thread that watches a device, `t3dd-gpu-watch-<n>`.
const WATCH_THREAD: &str = "t3dd-gpu-watch";

/// Fixed (structure): the yields a wait of a service point gives an end that empties the box
/// before it sleeps: an emptying takes a few wakes, done within a few slices of the scheduler
/// unless the thread of the end is put aside, and then yielding without end only burns a core.
const SETTLE_YIELDS: u32 = 16;

/// Fixed (structure): one sleep of a wait of a service point while an end put aside empties
/// the box, bounded by the deadline of the wait: short beside a wake of the scheduler, so that
/// the wait sees the emptying done soon after, long enough not to burn a core.
const SETTLE_SLEEP: Duration = Duration::from_micros(100);

/// The delay a setting of milliseconds held in `millis` says now.
fn delay_of(millis: &AtomicU32) -> NanoDuration {
    // Relaxed: a value of a setting, read once per wait.
    NanoDuration::from_millis(u64::from(millis.load(Ordering::Relaxed)))
}

/// A handle armed by `arm_wake`: woken once its value is reached on its queue.
struct WakeArm {
    wait: NativeWait,
    wake: WakeHandle,
}

/// A tool that waits for a value of the card (`wait_until`): the native value awaited, the
/// deadline, the thread to wake. A `Thread` copies by its count, without allocation.
struct ValueWaiter {
    wait: NativeWait,
    until: Instant,
    thread: Thread,
}

/// The waits of the tools, apart from the arms of the image: a box of the waits for a value of
/// the card and a box of the waits for a service point, each of `gpu.wait.max_waiters` places,
/// reserved at the opening; the arms of the image never take a place of either.
struct ToolWaits {
    /// The waits for a value admitted: taken by a bounded compare-exchange, given back by the
    /// watcher once it woke the thread.
    admitted: AtomicU32,
    /// `gpu.wait.max_waiters`.
    places: u32,
    /// The waits for a value the watcher has not taken yet.
    values: BoundedQueue<ValueWaiter>,
    /// The waits for a value refused because every place was taken.
    values_refused: AtomicU64,
    /// The service points ended since the opening.
    service_points: AtomicU64,
    /// The threads that wait for the end of a service point.
    services: BoundedQueue<Thread>,
    /// The emptyings of `services` begun by the ends of the service points.
    emptyings_begun: AtomicU64,
    /// The emptyings of `services` done: behind `emptyings_begun` while an end empties it.
    emptyings_done: AtomicU64,
    /// The waits for a service point refused because the box was full.
    services_refused: AtomicU64,
    /// `gpu.wait.max_ms`: the longest delay of a wait.
    max_ms: AtomicU32,
    /// For the tests: the growths of the reservoir of chunks the last end of a service point
    /// found done, as a tool it wakes reads them.
    #[cfg(test)]
    grown_at_end: AtomicU32,
    /// For the tests: the end of a service point, its count raised, stops before it empties the
    /// box while this is set.
    #[cfg(test)]
    hold_before_wakes: AtomicBool,
    /// For the tests: the end of a service point stopped there.
    #[cfg(test)]
    held_before_wakes: AtomicBool,
    /// For the tests: the end of a service point, the threads in the box counted, stops before
    /// it takes them out while this is set.
    #[cfg(test)]
    hold_in_wakes: AtomicBool,
    /// For the tests: the end of a service point stopped there.
    #[cfg(test)]
    held_in_wakes: AtomicBool,
}

impl ToolWaits {
    /// The longest delay a wait of a tool may take now, `gpu.wait.max_ms`.
    fn wait_max(&self) -> NanoDuration {
        delay_of(&self.max_ms)
    }

    /// The emptyings of the box of the service waits done, read when none is in progress: it
    /// lets an end that empties the box now finish first, a loop of a few wakes. Read before a
    /// thread goes into the box, then again after it, it differs once an end took it out.
    /// `None` at `until`, the emptying not done: the wait ends at its deadline as at any other.
    /// A few yields first, then sleeps of `SETTLE_SLEEP` at most, so that an end put aside by
    /// the scheduler between its two counts never keeps a wait turning past its deadline. A
    /// sleep may take a wake an end left to the thread: the wait reads the counts again after
    /// this read, before it sleeps, so that no wake is lost.
    fn emptyings_settled(&self, until: Instant) -> Option<u64> {
        let mut yields = 0;
        loop {
            // SeqCst, the done read before the begun: equal, no emptying begun after the one this
            // count ends, so a thread put into the box after this read is taken out only by an
            // emptying that raises the count again, after it took the thread.
            let done = self.emptyings_done.load(Ordering::SeqCst);
            if self.emptyings_begun.load(Ordering::SeqCst) == done {
                return Some(done);
            }
            let left = until
                .checked_duration_since(Instant::now())
                .filter(|left| !left.is_zero())?;
            if yields < SETTLE_YIELDS {
                yields += 1;
                thread::yield_now();
            } else {
                thread::park_timeout(left.min(SETTLE_SLEEP));
            }
        }
    }

    /// Wakes the thread of a wait for a value the watcher let go, and gives its place back.
    fn give_back(&self, waiter: &ValueWaiter) {
        waiter.thread.unpark();
        self.admitted.fetch_sub(1, Ordering::SeqCst);
    }
}

/// What the device and its watcher share: atomics and a box, no lock.
struct WatchShared {
    /// Per native queue, the highest value submitted on it through the layer: what the watcher
    /// waits for, so that nothing in flight is left unwatched.
    submitted: Box<[AtomicU64]>,
    /// Per native queue, the value whose reach asks the service of the module; 0 for none.
    service: Box<[AtomicU64]>,
    /// Per native queue, the value the watcher awaits in its wait, `u64::MAX` for none: written
    /// before each wait, so that an arm or a wait of a tool for a lower value wakes it.
    awaited: Box<[AtomicU64]>,
    /// The deadline of the wait of the watcher, in nanoseconds of the monotonic clock since
    /// `origin`: written before each wait, so that a wait of a tool of a nearer deadline wakes it.
    awaited_until: AtomicU64,
    /// The instant the deadlines published count from.
    origin: Instant,
    /// The handles armed that the watcher has not taken yet.
    wakes: BoundedQueue<WakeArm>,
    /// The waits of the tools.
    tools: ToolWaits,
    /// `gpu.watch.hang_ms`: how long one wait of the watcher lasts at most.
    hang_ms: AtomicU32,
    /// `gpu.epoch.stall_ms`, as the layer keeps it: how far the watcher brings the deadline of
    /// service while images pass.
    stall_ms: AtomicU32,
    /// The deadline of service, in nanoseconds of the monotonic clock since `origin`, `u64::MAX`
    /// for none: passed, the watcher asks the service of the module once. Brought nearer only,
    /// by `fetch_min`: by the layer at the deadline of an epoch held, and by the watcher itself
    /// while the card reaches values submitted (`010-carte-graphique/amendements/026-ce-que-le-second-temps-de-metal-l1-attend-encore-instant.md` line 2 (e)).
    service_due: AtomicU64,
    /// The watcher sleeps without a deadline: an arm wakes it.
    idle: AtomicBool,
    /// The device drops: the watcher ends at its next return.
    stop: AtomicBool,
    /// The watcher serves no arm and no wait any more: written as it leaves its loop, before it
    /// lets go of what waits, or as it ends by a panic.
    ended: AtomicBool,
    /// The watcher ended, its share of the realization given back.
    done: AtomicBool,
    /// The watcher's thread, set as its body starts.
    watcher: OnceLock<Thread>,
    /// For the tests and the tests of the realizations: the watcher made what it keeps and
    /// entered its loop, past which it allocates nothing; for the graph of the images of the
    /// tests (`test_images`), which waits for it. Under the barrier of exception (4) of the rule
    /// of the test aids: the profile `bridge-alloc` builds `TestImages` without debug
    /// assertions.
    #[cfg(any(test, feature = "test-support"))]
    looping: AtomicBool,
    /// The thread that drops the device and waits for the end of the watcher.
    closer: OnceLock<Thread>,
    /// The share of the device the stop of the module gives the watcher to let go: one place.
    closing: BoundedQueue<Arc<GpuDevice>>,
    /// The stop let its share of the realization go, after it cut the wait: the watcher closes
    /// the device it was given only then.
    let_go: AtomicBool,
    /// For the tests: how long the stop pauses between its cut and the letting go of its share
    /// of the realization, in milliseconds.
    #[cfg(test)]
    pause_after_cut: AtomicU64,
    /// For the tests: the watcher, as it ends, stops between its first look at the share of the
    /// device the stop gives and `done`, while this is set.
    #[cfg(test)]
    hold_before_done: AtomicBool,
    /// For the tests: the watcher stopped there.
    #[cfg(test)]
    held_before_done: AtomicBool,
    /// For the tests: the watcher, found with nothing armed, stops before it says itself idle
    /// while this is set: between its read of the deadline of service and its sleep.
    #[cfg(test)]
    hold_before_idle: AtomicBool,
    /// For the tests: the watcher stopped there.
    #[cfg(test)]
    held_before_idle: AtomicBool,
    /// For the tests: the watcher, with a wait armed, stops before it publishes its deadline
    /// while this is set: between its read of the deadline of service and its publication.
    #[cfg(test)]
    hold_before_publish: AtomicBool,
    /// For the tests: the watcher stopped there.
    #[cfg(test)]
    held_before_publish: AtomicBool,
    /// For the tests: the times the watcher found nothing armed and went to sleep without a
    /// deadline; past this count, it reads nothing until a wake.
    #[cfg(test)]
    idle_parks: AtomicU64,
    /// For the tests: the hangs the watcher said, each a deadline of `gpu.watch.hang_ms` passed
    /// without a value reached.
    #[cfg(test)]
    hangs: AtomicU64,
    /// For the tests: the waits the watcher made.
    #[cfg(test)]
    waits: AtomicU64,
    /// For the tests: the services the watcher asked at a deadline of service.
    #[cfg(test)]
    service_asks: AtomicU64,
    /// For the tests: the deadlines of service the images brought, every deadline served, the
    /// deadline asked by each wait of the watcher, and the start of each of its turns, in order.
    /// A deadline set by the layer is not traced, only its service.
    #[cfg(test)]
    service_trace: ServiceTrace,
}

impl WatchShared {
    /// Wakes the watcher when it sleeps without a deadline: one atomic load otherwise. Called
    /// after the write of an arm (`SeqCst`): the watcher writes `idle` before it reads the arms
    /// again, so one of the two sees the other.
    fn nudge(&self) {
        if self.idle.load(Ordering::SeqCst)
            && let Some(watcher) = self.watcher.get()
        {
            watcher.unpark();
        }
    }

    /// Wakes the watcher for a wait just pushed into a box (`SeqCst` fence passed), or a value
    /// just armed (`SeqCst` write): asleep without a deadline, by `nudge`; in a wait, through
    /// the realization (`wake_wait`, not final) when `value` on `queue` is lower than what it
    /// published for that queue (`u64::MAX` for a queue it does not await), or when `until`
    /// (the deadline of a tool) is nearer than its own. Nothing more otherwise: two or three
    /// atomic loads. The watcher publishes before it reads the boxes and the values armed
    /// again, so one of the two sees the other.
    fn wake_if_sooner(
        &self,
        backend: &dyn DeviceBackend,
        queue: NativeQueue,
        value: u64,
        until: Option<Instant>,
    ) {
        if self.idle.load(Ordering::SeqCst) {
            self.nudge();
            return;
        }
        let awaited = self
            .awaited
            .get(widen(queue.0))
            .map_or(u64::MAX, |awaited| awaited.load(Ordering::SeqCst));
        let nearer = until.is_some_and(|until| {
            self.since_origin(until) < self.awaited_until.load(Ordering::SeqCst)
        });
        if value < awaited || nearer {
            backend.wake_wait();
        }
    }

    /// `instant` in nanoseconds of the monotonic clock since `origin`, 0 before it.
    fn since_origin(&self, instant: Instant) -> u64 {
        NanoDuration::from_duration(instant.saturating_duration_since(self.origin)).0
    }

    /// Publishes what the watcher is about to wait for: per native queue, the value of `armed`,
    /// `u64::MAX` for none, and the deadline `until`. Then a fence: the boxes are read after.
    fn publish(&self, armed: &[NativeWait], until: Instant) {
        for (queue, awaited) in self.awaited.iter().enumerate() {
            let queue = queue_at(queue);
            let value = armed
                .iter()
                .find(|wait| wait.queue == queue)
                .map_or(u64::MAX, |wait| wait.value);
            awaited.store(value, Ordering::SeqCst);
        }
        self.awaited_until
            .store(self.since_origin(until), Ordering::SeqCst);
        fence(Ordering::SeqCst);
    }

    /// Whether a handle or a wait of a tool waits in its box, not taken by the watcher yet, and
    /// the watcher's list of its kind has room to take it (`room`: for the handles, for the
    /// tools).
    fn boxes_hold_a_wait(&self, room: (bool, bool)) -> bool {
        (room.0 && !self.wakes.is_empty()) || (room.1 && !self.tools.values.is_empty())
    }

    /// Whether, on a native queue `armed` does not name, a value was armed for the service, or a
    /// value was submitted past `completed` (the values the watcher read as it looked): armed
    /// after the watcher looked, by a thread that may have read what was published before. Read
    /// after the publication, without a call of the realization. A value armed for the service
    /// counts even once reached: its request is made at the next look, which takes it.
    fn armed_unawaited(&self, armed: &[NativeWait], completed: &[u64]) -> bool {
        self.submitted
            .iter()
            .zip(&self.service)
            .zip(completed)
            .enumerate()
            .any(|(queue, ((submitted, service), completed))| {
                let queue = queue_at(queue);
                !armed.iter().any(|wait| wait.queue == queue)
                    && (service.load(Ordering::SeqCst) != 0
                        || submitted.load(Ordering::SeqCst) > *completed)
            })
    }

    /// Says a hang: a deadline of `gpu.watch.hang_ms` passed without a value reached. Only the
    /// tests count it for now: the diagnosis of the device (§3.21) does not read it yet.
    fn hang_said(&self) {
        #[cfg(test)]
        self.hangs.fetch_add(1, Ordering::SeqCst);
    }

    /// Whether the current thread is the watcher, whose identity its body notes as it starts.
    fn on_watcher(&self) -> bool {
        self.watcher
            .get()
            .is_some_and(|watcher| watcher.id() == thread::current().id())
    }

    /// Lets the share of the device the stop of the module gave go, if one waits: on the
    /// watcher's thread, as it ends, after its share of the realization; or on the stop's, when
    /// the watcher ended before it took it. The last share closes the device there, its system
    /// after its realization; kept instead when the watcher stopped waiting for a task of the
    /// image (`gate`).
    fn close_given(&self, gate: &ImageGate) {
        let Some(device) = self.closing.pop() else {
            return;
        };
        // SeqCst: the watcher noted its thread before; the stop sets `let_go` before it reads
        // that thread to wake it, so one of the two sees the other. A wait of a few
        // instructions of the stop, off the image, on the watcher's thread.
        fence(Ordering::SeqCst);
        while !self.let_go.load(Ordering::SeqCst) {
            thread::park();
        }
        gate.let_go(device);
    }

    /// Says that the watcher serves no arm and no wait any more, before it empties their boxes.
    fn end_service(&self) {
        self.ended.store(true, Ordering::SeqCst);
        // SeqCst: written before the boxes are read; a push is followed by a read of `ended`.
        fence(Ordering::SeqCst);
    }

    /// For the tests: the pause of the stop between its cut and the letting go of its share.
    #[cfg(test)]
    fn pause_after_cut(&self) {
        let pause = self.pause_after_cut.load(Ordering::SeqCst);
        if pause > 0 {
            thread::sleep(core::time::Duration::from_millis(pause));
        }
    }

    /// For the tests: a turn of the watcher begins, before it reads the card.
    #[cfg(test)]
    fn trace_turn(&self) {
        let now = self.since_origin(Instant::now());
        self.service_trace.write(SERVICE_TURN, now, now);
    }

    /// For the tests: a wait of the watcher from `now`, at most `timeout` (`u64::MAX` for none),
    /// written in its trace of the deadline of service.
    #[cfg(test)]
    fn trace_wait(&self, now: Instant, timeout: NanoDuration) {
        let now = self.since_origin(now);
        self.service_trace
            .write(SERVICE_WAIT, now, now.saturating_add(timeout.0));
    }

    /// For the tests: the watcher found with nothing armed stops here while a test holds it.
    #[cfg(test)]
    fn hold_before_idle(&self) {
        hold_while(&self.hold_before_idle, &self.held_before_idle);
    }

    /// For the tests: the watcher with a wait armed stops here, before it publishes its
    /// deadline, while a test holds it.
    #[cfg(test)]
    fn hold_before_publish(&self) {
        hold_while(&self.hold_before_publish, &self.held_before_publish);
    }

    /// For the tests: the watcher that ends stops here while a test holds it.
    #[cfg(test)]
    fn hold_before_done(&self) {
        hold_while(&self.hold_before_done, &self.held_before_done);
    }
}

/// For the tests: while `hold` is set, says `held` and waits by the one wait of a hold of the
/// tests (`t3dd_base::test_support::held_while`) until a test lets it go. A hold is
/// raised by a guard that lowers it as it falls (`WatcherHold`, or the tests' `Lift`), so a
/// test that fails, panics or returns early never leaves it raised; its bound of last resort is
/// `TEST_RUN_LIMIT`, above every wait of the tests (`test_support::TEST_DEVICE_WAIT_LIMIT`,
/// `TEST_WAIT_LIMIT`), so it never lets go by itself before the test saw what it must (core.md
/// `010-carte-graphique/amendements/070-le-canal-du-journal-du-module-gpu-cite-par-sa-constante.md` point 2).
#[cfg(test)]
fn hold_while(hold: &AtomicBool, held: &AtomicBool) {
    if hold.load(Ordering::SeqCst) {
        held.store(true, Ordering::SeqCst);
        t3dd_base::test_support::held_while(hold);
    }
}

/// For the tests: what holds the watcher of a device, as it ends, between its first look at the
/// share of the device the stop gives and `done`, and lets it go as it falls.
#[cfg(test)]
pub(crate) struct WatcherHold(Arc<WatchShared>);

#[cfg(test)]
impl WatcherHold {
    /// Whether the watcher stopped there.
    pub(crate) fn held(&self) -> bool {
        self.0.held_before_done.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
impl Drop for WatcherHold {
    /// Lets the watcher go on, whatever way the test ends.
    fn drop(&mut self) {
        self.0.hold_before_done.store(false, Ordering::SeqCst);
    }
}

/// For the tests: the steps of the deadline of service, written by the watcher alone, in order,
/// so that a test checks the rule of `010-carte-graphique/amendements/026-ce-que-le-second-temps-de-metal-l1-attend-encore-instant.md` line 2 (e) on the
/// instants of the watcher itself, whatever the load of the machine.
#[cfg(test)]
struct ServiceTrace {
    /// The steps written, each `[kind, now, at]`, `now` and `at` in nanoseconds since the origin
    /// of the watcher: `SERVICE_SET`, an image brought the deadline to `at` (not written when the
    /// layer set a nearer one meanwhile, which stays); `SERVICE_SERVED`, the
    /// deadline `at` served; `SERVICE_WAIT`, the watcher asks to wait until `at` (`u64::MAX` for
    /// no deadline); `SERVICE_TURN`, a turn begins at `now` (`at` the same), before it reads the
    /// card.
    steps: Box<[[AtomicU64; 3]]>,
    /// The steps the watcher took, those past `SERVICE_TRACE_STEPS` not written.
    taken: core::sync::atomic::AtomicUsize,
}

/// Fixed (test): the steps of the deadline of service a trace keeps, far above the few hundred
/// of the test that reads them (about two turns per image, each with a step of its start and
/// one of its wait, an image every two milliseconds), so that service points late by a few
/// hundred milliseconds under load still fit.
#[cfg(test)]
const SERVICE_TRACE_STEPS: usize = 8192;
/// For the tests: a step of the trace, the deadline an image brought.
#[cfg(test)]
const SERVICE_SET: u64 = 0;
/// For the tests: a step of the trace, the deadline served, the service of the module asked.
#[cfg(test)]
const SERVICE_SERVED: u64 = 1;
/// For the tests: a step of the trace, a wait of the watcher and its deadline.
#[cfg(test)]
const SERVICE_WAIT: u64 = 2;
/// For the tests: a step of the trace, a turn of the watcher begins, before it reads the card.
#[cfg(test)]
const SERVICE_TURN: u64 = 3;

#[cfg(test)]
impl ServiceTrace {
    fn new() -> Self {
        Self {
            steps: (0..SERVICE_TRACE_STEPS)
                .map(|_| core::array::from_fn(|_| AtomicU64::new(0)))
                .collect(),
            taken: core::sync::atomic::AtomicUsize::new(0),
        }
    }

    /// Writes a step, by the watcher alone; past the steps kept, only counts it.
    fn write(&self, kind: u64, now: u64, at: u64) {
        let taken = self.taken.load(Ordering::SeqCst);
        if let Some(step) = self.steps.get(taken) {
            for (word, value) in step.iter().zip([kind, now, at]) {
                word.store(value, Ordering::SeqCst);
            }
        }
        // SeqCst: published after its words, read first by the test.
        self.taken.store(taken.saturating_add(1), Ordering::SeqCst);
    }

    /// The steps the watcher took so far.
    fn taken(&self) -> usize {
        self.taken.load(Ordering::SeqCst)
    }

    /// The step `index`, `[kind, now, at]`, if it was written.
    fn step(&self, index: usize) -> Option<[u64; 3]> {
        if index >= self.taken() {
            return None;
        }
        let [kind, now, at] = self.steps.get(index)?;
        Some([kind, now, at].map(|word| word.load(Ordering::SeqCst)))
    }
}

/// The part of a device that watches its counters. Declared above the realization in the
/// device: it stops its thread and waits for its end as it drops, so that the realization drops
/// after the last call of the watcher, on the thread that drops the device.
pub(crate) struct DeviceWatch {
    shared: Arc<WatchShared>,
    /// The watcher, once the module started it; none for a device opened outside a module.
    thread: OnceLock<DedicatedThread>,
    /// The class the watcher takes, `gpu.watch.thread_class`.
    class: ThreadClass,
    /// A share of the realization, taken as the watcher starts: the drop cuts the wait of the
    /// watcher through it, and lets it go after the end of the watcher.
    backend: OnceLock<Arc<dyn DeviceBackend>>,
    /// The most bytes a read of a command brings back, `gpu.read.max_bytes`.
    read_max_bytes: AtomicU64,
    /// Whether a test withholds the watcher from the gate of the image: absent from a build
    /// without the option of the tests, which costs nothing then.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    withheld: core::sync::atomic::AtomicBool,
}

impl DeviceWatch {
    /// The part of a device of `natives` native queues, whose box takes `wakes` handles armed
    /// at once, its watcher of class `class` waiting at most `hang_ms` each time; each box of
    /// the waits of the tools takes `waiters` threads, each wait at most `wait_max_ms` long, and
    /// a read of a tool brings back at most `read_max_bytes`. Everything is reserved here.
    pub(crate) fn new(
        natives: u32,
        wakes: NonZeroUsize,
        hang_ms: u32,
        class: ThreadClass,
        (waiters, wait_max_ms, read_max_bytes): (NonZeroU32, u32, u64),
    ) -> Self {
        let atomics = |value: u64| {
            (0..natives)
                .map(|_| AtomicU64::new(value))
                .collect::<Box<[AtomicU64]>>()
        };
        let places = NonZeroUsize::new(widen(waiters.get())).unwrap_or(NonZeroUsize::MIN);
        Self {
            #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
            withheld: core::sync::atomic::AtomicBool::new(false),
            shared: Arc::new(WatchShared {
                submitted: atomics(0),
                service: atomics(0),
                awaited: atomics(u64::MAX),
                awaited_until: AtomicU64::new(u64::MAX),
                origin: Instant::now(),
                wakes: BoundedQueue::new(wakes),
                tools: ToolWaits {
                    admitted: AtomicU32::new(0),
                    places: waiters.get(),
                    values: BoundedQueue::new(places),
                    values_refused: AtomicU64::new(0),
                    service_points: AtomicU64::new(0),
                    services: BoundedQueue::new(places),
                    emptyings_begun: AtomicU64::new(0),
                    emptyings_done: AtomicU64::new(0),
                    services_refused: AtomicU64::new(0),
                    max_ms: AtomicU32::new(wait_max_ms),
                    #[cfg(test)]
                    grown_at_end: AtomicU32::new(0),
                    #[cfg(test)]
                    hold_before_wakes: AtomicBool::new(false),
                    #[cfg(test)]
                    held_before_wakes: AtomicBool::new(false),
                    #[cfg(test)]
                    hold_in_wakes: AtomicBool::new(false),
                    #[cfg(test)]
                    held_in_wakes: AtomicBool::new(false),
                },
                hang_ms: AtomicU32::new(hang_ms),
                stall_ms: AtomicU32::new(u32::MAX),
                service_due: AtomicU64::new(u64::MAX),
                #[cfg(test)]
                service_asks: AtomicU64::new(0),
                #[cfg(test)]
                service_trace: ServiceTrace::new(),
                idle: AtomicBool::new(false),
                stop: AtomicBool::new(false),
                ended: AtomicBool::new(false),
                done: AtomicBool::new(false),
                watcher: OnceLock::new(),
                #[cfg(any(test, feature = "test-support"))]
                looping: AtomicBool::new(false),
                closer: OnceLock::new(),
                closing: BoundedQueue::new(NonZeroUsize::MIN),
                let_go: AtomicBool::new(false),
                #[cfg(test)]
                pause_after_cut: AtomicU64::new(0),
                #[cfg(test)]
                hold_before_done: AtomicBool::new(false),
                #[cfg(test)]
                held_before_done: AtomicBool::new(false),
                #[cfg(test)]
                hold_before_idle: AtomicBool::new(false),
                #[cfg(test)]
                held_before_idle: AtomicBool::new(false),
                #[cfg(test)]
                hold_before_publish: AtomicBool::new(false),
                #[cfg(test)]
                held_before_publish: AtomicBool::new(false),
                #[cfg(test)]
                idle_parks: AtomicU64::new(0),
                #[cfg(test)]
                hangs: AtomicU64::new(0),
                #[cfg(test)]
                waits: AtomicU64::new(0),
            }),
            thread: OnceLock::new(),
            class,
            backend: OnceLock::new(),
            read_max_bytes: AtomicU64::new(read_max_bytes),
        }
    }

    /// Takes `gpu.epoch.stall_ms`, as the layer keeps it: how far the watcher brings the deadline
    /// of service while images pass, from its next turn.
    pub(crate) fn set_stall_ms(&self, stall_ms: u32) {
        // Relaxed: a value of a setting, read alone by the watcher.
        self.shared.stall_ms.store(stall_ms, Ordering::Relaxed);
    }

    /// Brings the deadline of service to `at` when it is nearer than the one set (`fetch_min`),
    /// and wakes the watcher when it sleeps past it: the service of the module is asked once at
    /// `at`. From any thread, off the frame; no allocation, no lock.
    pub(crate) fn ask_service_at(&self, at: Instant, backend: &dyn DeviceBackend) {
        let shared = &self.shared;
        let due = shared.since_origin(at);
        // SeqCst: as an arm, read by the watcher after it publishes its own deadline.
        if shared.service_due.fetch_min(due, Ordering::SeqCst) > due {
            shared.wake_if_sooner(backend, NativeQueue(0), u64::MAX, Some(at));
        }
    }

    /// For the tests: the services the watcher asked at a deadline of service.
    #[cfg(test)]
    pub(crate) fn service_asks(&self) -> u64 {
        self.shared.service_asks.load(Ordering::SeqCst)
    }

    /// For the tests: whether a deadline of service is set.
    #[cfg(test)]
    pub(crate) fn service_due_set(&self) -> bool {
        self.shared.service_due.load(Ordering::SeqCst) != u64::MAX
    }

    /// Takes a change of `gpu.read.max_bytes`: the next read of a command reads it.
    pub(crate) fn set_read_max_bytes(&self, max_bytes: u64) {
        // Relaxed: a value of a setting, read at the start of each read.
        self.read_max_bytes.store(max_bytes, Ordering::Relaxed);
    }

    /// The most bytes a read of a command brings back, `gpu.read.max_bytes`.
    pub(crate) fn read_max_bytes(&self) -> u64 {
        // Relaxed: see `set_read_max_bytes`.
        self.read_max_bytes.load(Ordering::Relaxed)
    }

    /// The longest delay a wait of a tool may take now, `gpu.wait.max_ms`.
    pub(crate) fn wait_max(&self) -> NanoDuration {
        self.shared.tools.wait_max()
    }

    /// Whether a watcher serves the arms and the waits: started, and not out of its loop. A
    /// watcher whose body has not run yet serves them: it reads the boxes before it first sleeps.
    fn served(&self) -> bool {
        // SeqCst: the watcher writes `ended` before it empties the boxes; read after a push, one
        // of the two sees the other.
        self.thread.get().is_some() && !self.shared.ended.load(Ordering::SeqCst)
    }

    /// Whether a test withholds the watcher from the gate of the image.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub(crate) fn withheld(&self) -> bool {
        self.withheld.load(Ordering::Acquire)
    }

    /// Withholds the watcher from the gate of the image, or gives it back, for a test.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub(crate) fn withhold(&self, on: bool) {
        self.withheld.store(on, Ordering::Release);
    }

    /// Whether a watcher was started and has not written its end yet: it still takes a share of
    /// the device given to it.
    pub(crate) fn running(&self) -> bool {
        self.thread.get().is_some() && !self.shared.done.load(Ordering::SeqCst)
    }

    /// Takes a change of `gpu.watch.hang_ms`: the watcher reads it at its next turn, and a
    /// deadline of a hang it keeps is brought back within it; a shorter one wakes the watcher in
    /// its wait (`wake_wait`, not final), so that it takes it at once.
    pub(crate) fn set_hang_ms(&self, hang_ms: u32) {
        // Relaxed: a value of a setting, read alone by the watcher; the wake orders the rest.
        let before = self.shared.hang_ms.swap(hang_ms, Ordering::Relaxed);
        if hang_ms < before
            && let Some(backend) = self.backend.get()
        {
            backend.wake_wait();
        }
    }

    /// Takes a change of `gpu.wait.max_ms`: the next wait of a tool reads it.
    pub(crate) fn set_wait_max_ms(&self, max_ms: u32) {
        // Relaxed: a value of a setting, read at the start of each wait.
        self.shared.tools.max_ms.store(max_ms, Ordering::Relaxed);
    }
}

/// What the calling thread is to the image, read once for the five calls that refuse a thread
/// of the image (§3.11): `Some` of its name for a frame worker, the conductor, or a thread that
/// runs a task of the frame bands; `None` for any other. Reads only, no lock, no allocation.
pub(crate) fn image_thread() -> Option<&'static str> {
    let thread = calling_thread();
    thread.holds_an_image().then(|| thread.name())
}

/// What the calling thread is to a blocking wait, read once by each call that waits for the
/// card or the surface: `image_thread`, and on the conductor's thread `Some` too, whatever task
/// it plays (`002-boucle-d-image` A34): a task of service it plays as its player submits as a
/// worker of service does, but never sleeps on the thread the next image depends on. Reads
/// only, no lock, no allocation.
pub(crate) fn wait_refused_thread() -> Option<&'static str> {
    image_thread().or_else(|| on_conductor_thread().then(|| CallingThread::Conductor.name()))
}

impl Drop for DeviceWatch {
    fn drop(&mut self) {
        let Some(thread) = self.thread.get() else {
            return;
        };
        self.shared.stop.store(true, Ordering::SeqCst);
        thread.request_stop();
        if self.shared.on_watcher() {
            // The watcher closes the device: it ends once this drop returns, never waiting for
            // itself.
            return;
        }
        if let Some(watcher) = self.shared.watcher.get() {
            watcher.unpark();
        }
        // After the stop: the watcher back from its wait finds it, and ends.
        if let Some(backend) = self.backend.get() {
            backend.cut_wait();
        }
        // Only the device drops it, once.
        let _ = self.shared.closer.set(thread::current());
        // SeqCst: `closer` set before `done` is read; the watcher writes `done` before it reads
        // `closer`: one of the two sees the other, so the end is never missed.
        fence(Ordering::SeqCst);
        // Bounded: the watcher returns from its wait once cut, at the latest at
        // `gpu.watch.hang_ms` on a realization that cannot cut.
        while !self.shared.done.load(Ordering::SeqCst) {
            thread::park();
        }
    }
}

/// What ends the watcher, even by a panic: first the gate of the image closed and emptied (no
/// task of an image holds the device past this point, or the device is kept), before anything
/// says the end; then its share of the realization given back, then the share of the device the
/// stop gave let go, so that the share of the realization the device holds is the last, and the
/// system the device keeps drops after it; then its end told to the thread that waits for it.
/// The share is looked for again once `done` is written: a stop that gave it after the first
/// look read `done` before it was written, and left it to the watcher.
struct Ending {
    backend: Option<Arc<dyn DeviceBackend>>,
    shared: Arc<WatchShared>,
    gate: Arc<ImageGate>,
}

impl Drop for Ending {
    fn drop(&mut self) {
        // Before `running()` turns false and `done` is written: an access given before sees the
        // gate closed at its first entry.
        self.gate.close_and_empty();
        // Already said as the watcher left its loop; said here when it ends by a panic.
        self.shared.end_service();
        drop(self.backend.take());
        self.shared.close_given(&self.gate);
        #[cfg(test)]
        self.shared.hold_before_done();
        self.shared.done.store(true, Ordering::SeqCst);
        // SeqCst: see the drop of `DeviceWatch`; and the stop pushes the share before it reads
        // `done`: a share this second look misses is one the stop sees `done` after, and lets go.
        fence(Ordering::SeqCst);
        self.shared.close_given(&self.gate);
        if let Some(closer) = self.shared.closer.get() {
            closer.unpark();
        }
    }
}

impl GpuDevice {
    /// Starts the watcher of the device by `spawn` (the opener of the module, or a scheduler:
    /// `start_watch_on`), as the dedicated thread `t3dd-gpu-watch-<index>`, of role `Service`
    /// and of the class `gpu.watch.thread_class`, asleep most of the time; `index`, the number of
    /// the device in its module, is the group of its images. Once only; a second call does
    /// nothing. Off the frame.
    ///
    /// # Errors
    ///
    /// What `spawn` refused: the device then has no watcher, and arms nothing.
    pub(crate) fn start_watch(
        &self,
        index: u32,
        spawn: impl FnOnce(
            DedicatedSpec,
            u32,
            Box<dyn FnOnce(&DedicatedContext) + Send>,
        ) -> Result<DedicatedThread, TaskError>,
    ) -> Result<(), TaskError> {
        if self.watch.thread.get().is_some() {
            return Ok(());
        }
        let spec = DedicatedSpec {
            class: Some(self.watch.class),
            ..DedicatedSpec::sleeping_service(WATCH_THREAD)
        };
        // The delay the watcher brings the deadline of service to while images pass.
        self.watch.set_stall_ms(self.objects.stall_ms());
        let shared = Arc::clone(&self.watch.shared);
        let backend = Arc::clone(&self.backend);
        let requester = self.objects.requester.clone();
        self.gate.note_group(index);
        let gate = Arc::clone(&self.gate);
        let thread = spawn(
            spec,
            index,
            Box::new(move |_: &DedicatedContext| {
                gate.note_watcher();
                watch(shared, backend, gate, requester.as_ref());
            }),
        )?;
        // Never taken: checked above, and only the module starts it, once. The share first: the
        // thread set says the watcher serves.
        let _ = self.watch.backend.set(Arc::clone(&self.backend));
        let _ = self.watch.thread.set(thread);
        Ok(())
    }

    /// Gives the device back `system`, which made it, then the share of the module to its
    /// watcher, which gives its share of the realization back, lets the device go, then ends:
    /// what the stop of the module calls, so that the wait of the closing never holds the node of
    /// the stop. Held by no one else, the device closes on the watcher's thread, its system after
    /// its realization; held, it closes with its last reference, wherever that drops. The stop
    /// sets the stop, cuts the wait of the watcher through a share of the realization taken
    /// before, lets that share go, then says it to the watcher. A device whose watcher never
    /// started, or wrote its end, is let go here (kept, when that watcher stopped waiting for a
    /// task of the image). Every end of the module passes here, the drop of its state of running
    /// too: one deposit, one wake, no wait. Off the frame.
    pub(crate) fn close_on_watcher(self: Arc<Self>, system: GpuSystem) {
        self.keep_system(system);
        let shared = Arc::clone(&self.watch.shared);
        let gate = Arc::clone(&self.gate);
        let Some(thread) = self.watch.thread.get().filter(|_| self.watch.running()) else {
            return gate.let_go(self);
        };
        thread.request_stop();
        // Taken before the device is given: the watcher may close it at once.
        let part = Arc::clone(&self.backend);
        if let Err(device) = shared.closing.push(self) {
            // One place, and the stop gives the device once: never.
            drop(part);
            return gate.let_go(device);
        }
        // SeqCst: the device pushed before the stop the watcher reads, then takes it.
        shared.stop.store(true, Ordering::SeqCst);
        // After the stop: the watcher back from its wait finds it, and ends.
        part.cut_wait();
        #[cfg(test)]
        shared.pause_after_cut();
        drop(part);
        shared.let_go.store(true, Ordering::SeqCst);
        // SeqCst: see `close_given`.
        fence(Ordering::SeqCst);
        if let Some(watcher) = shared.watcher.get() {
            watcher.unpark();
        }
        // SeqCst: the watcher writes `done` after it took what waits; read after the push, one
        // of the two sees the other, and a watcher ended before it took the device leaves it here.
        fence(Ordering::SeqCst);
        if shared.done.load(Ordering::SeqCst) {
            shared.close_given(&gate);
        }
    }

    /// For the tests: the stop pauses `millis` between its cut and the letting go of its share
    /// of the realization.
    #[cfg(test)]
    pub(crate) fn pause_stop_after_cut(&self, millis: u64) {
        self.watch
            .shared
            .pause_after_cut
            .store(millis, Ordering::SeqCst);
    }

    /// For the tests: the watcher, as it ends, stops between its first look at the share of the
    /// device the stop gives and `done`, until the hold given falls.
    #[cfg(test)]
    pub(crate) fn hold_watcher_before_done(&self) -> WatcherHold {
        self.watch
            .shared
            .hold_before_done
            .store(true, Ordering::SeqCst);
        WatcherHold(Arc::clone(&self.watch.shared))
    }

    /// Wakes `wake` once the GPU reached `point`: at once when it is reached already, or not
    /// submitted yet, or when the device has no watcher (a wake without cause, which every wait
    /// of the conductor admits), or when the box of the arms is full; otherwise by the watcher,
    /// once, at its value: a value lower than the one the watcher waits for wakes its wait
    /// (§3.11). No lock, no allocation: a load of the counter and of the last value submitted,
    /// a push, a load of the value the watcher awaits, and, for a value lower than the one the
    /// watcher awaits, a wake of its wait through the realization (`wake_wait`), on the thread
    /// of the caller.
    pub fn arm_wake(&self, point: TimelinePoint, wake: &WakeHandle) {
        let queue = self.queues().native(point.role);
        if self.reached(point) || point.value > self.last_submitted(queue) || !self.watch.served() {
            wake.wake();
            return;
        }
        let arm = WakeArm {
            wait: NativeWait {
                queue,
                value: point.value,
            },
            wake: wake.clone(),
        };
        if let Err(arm) = self.watch.shared.wakes.push(arm) {
            arm.wake.wake();
            return;
        }
        fence(Ordering::SeqCst);
        self.watch
            .shared
            .wake_if_sooner(self.backend_ref(), queue, point.value, None);
        // The watcher left its loop meanwhile, and may have emptied the box before the push: no
        // one would wake the handle. A wake without cause, which every wait admits.
        if !self.watch.served() {
            wake.wake();
        }
    }

    /// Arms `value`, submitted on `queue` by an image or a deposit: the watcher watches it.
    /// On the path of an image: one atomic maximum, two loads, and a wake of the watcher only
    /// when it sleeps without a deadline, or when it waits without awaiting `queue` (a queue
    /// with nothing in flight as its wait began) or awaits it higher: at most once per queue
    /// that goes from nothing in flight to work in flight (§3.11).
    pub(crate) fn arm_submitted(&self, queue: NativeQueue, value: u64) {
        let shared = &self.watch.shared;
        let Some(submitted) = shared.submitted.get(widen(queue.0)) else {
            return;
        };
        submitted.fetch_max(value, Ordering::SeqCst);
        shared.wake_if_sooner(self.backend_ref(), queue, value, None);
    }

    /// Arms the watcher on `value` submitted on `queue`, as `arm_submitted`, and the service of
    /// the module on it: once the card reached it, the watcher asks a service point, which gives
    /// back what waited for it (the background reserve of a present). A service point the image
    /// asked already takes it; never asked before the card reached the value. One wake, no
    /// allocation.
    pub(crate) fn arm_service_at(&self, queue: NativeQueue, value: u64) {
        let shared = &self.watch.shared;
        let (Some(submitted), Some(service)) = (
            shared.submitted.get(widen(queue.0)),
            shared.service.get(widen(queue.0)),
        ) else {
            return;
        };
        submitted.fetch_max(value, Ordering::SeqCst);
        service.fetch_max(value, Ordering::SeqCst);
        shared.wake_if_sooner(self.backend_ref(), queue, value, None);
    }

    /// The highest value the layer submitted on `queue` since the opening; 0 for none.
    pub(crate) fn last_submitted(&self, queue: NativeQueue) -> u64 {
        self.watch
            .shared
            .submitted
            .get(widen(queue.0))
            .map_or(0, |submitted| submitted.load(Ordering::SeqCst))
    }

    /// Arms on the watcher, for each native queue, the last value submitted that the GPU has
    /// not reached: once one is reached, the watcher asks the service of the module. What a
    /// service point calls when requests wait only for the card, so that the next service point
    /// comes when the card moves, and never in a loop before. Each value armed wakes the
    /// watcher as `arm_submitted` does. Returns whether a value was armed: none when the card
    /// reached every value submitted. Off the frame.
    pub(crate) fn arm_service_on_submitted(&self) -> bool {
        let shared = &self.watch.shared;
        let mut armed = false;
        for (queue, (submitted, service)) in
            shared.submitted.iter().zip(&shared.service).enumerate()
        {
            let queue = queue_at(queue);
            let value = submitted.load(Ordering::SeqCst);
            if value > self.backend_ref().completed(queue) {
                service.fetch_max(value, Ordering::SeqCst);
                shared.wake_if_sooner(self.backend_ref(), queue, value, None);
                armed = true;
            }
        }
        armed
    }

    /// Arms the service on the values submitted, or asks it at once when the card reached every
    /// one: what a path calls whose request waits for the card and may find nothing in flight
    /// to wait for. Off the frame.
    pub(crate) fn arm_or_ask_service(&self) {
        if !self.arm_service_on_submitted() {
            self.objects.ask_service();
        }
    }

    /// Waits, asleep, until the card reached `point`, at most `timeout`: for the tools, the
    /// tests and the stop only. A value reached already returns at once. Otherwise the wait
    /// takes a place of the box of the waits for a value, apart from the arms of the image, and
    /// the watcher wakes it once the value is reached or its deadline passed, then gives its
    /// place back; a wake without cause rereads the value. A device without a watcher that
    /// serves arms nothing: the wait looks at the value again at least every
    /// `gpu.watch.hang_ms`, and gives the value reached, or its deadline. Never on the path of an
    /// image.
    ///
    /// # Errors
    ///
    /// `gpu.wait_in_frame` on a thread of the image or the conductor's, before anything else;
    /// `gpu.out_of_bounds` for a delay longer than `gpu.wait.max_ms`, nothing waited for;
    /// `gpu.unknown_queue`; `gpu.wait_not_submitted` for a value past the last submitted on its
    /// queue; `gpu.table_full` at once, counted, when every place of `gpu.wait.max_waiters` is
    /// taken; `gpu.wait_timed_out` once the deadline passed without the value.
    pub fn wait_until(&self, point: TimelinePoint, timeout: NanoDuration) -> Result<(), GpuError> {
        if let Some(thread) = wait_refused_thread() {
            return Err(GpuError::WaitInFrame { thread });
        }
        let shared = &*self.watch.shared;
        let until = shared.deadline(timeout)?;
        let queue = self.queues().native(point.role);
        let Some(submitted) = shared.submitted.get(widen(queue.0)) else {
            return Err(GpuError::UnknownQueue { queue: queue.0 });
        };
        let submitted = submitted.load(Ordering::SeqCst);
        if point.value > submitted {
            return Err(GpuError::WaitNotSubmitted {
                value: point.value,
                submitted,
            });
        }
        let backend = self.backend_ref();
        if backend.completed(queue) >= point.value {
            return Ok(());
        }
        if self.watch.served() {
            shared.admit_value_wait()?;
            let waiter = ValueWaiter {
                wait: NativeWait {
                    queue,
                    value: point.value,
                },
                until,
                thread: thread::current(),
            };
            // Never full: the admitted waits bound what the box and the watcher's list hold.
            let _ = shared.tools.values.push(waiter);
            // SeqCst: the watcher writes `idle`, or publishes what it awaits, before it reads
            // the box again.
            fence(Ordering::SeqCst);
            shared.wake_if_sooner(backend, queue, point.value, Some(until));
        }
        loop {
            let reached = backend.completed(queue);
            if reached >= point.value {
                return Ok(());
            }
            let Some(left) = until
                .checked_duration_since(Instant::now())
                .filter(|left| !left.is_zero())
            else {
                return Err(GpuError::WaitTimedOut {
                    value: point.value,
                    reached,
                });
            };
            // Without a watcher that serves it, no one wakes the wait.
            thread::park_timeout(shared.sleep_slice(left, self.watch.served()));
        }
    }

    /// Asks the service of the module and waits, asleep, for the end of the next service
    /// point, at most `timeout`: for a tool only. `true` once a service point ended since the
    /// call, `false` at the deadline, which is not a failure, and nothing else. No lock, no
    /// allocation; nothing on the path of an image: the service point alone touches the box.
    /// A thread taken out of the box with no service point ended since the call, by the end
    /// whose count it read at the call, goes back into it before its deadline, and only then:
    /// only a thread in the box is woken by the next end, and a wait takes one place. The box
    /// full then, the wait looks at the count again at least every `gpu.watch.hang_ms`, and
    /// tries again to take a place.
    ///
    /// # Errors
    ///
    /// `gpu.wait_in_frame` on a thread of the image or the conductor's, before anything else;
    /// `gpu.out_of_bounds` for a delay longer than `gpu.wait.max_ms`, nothing waited for;
    /// `gpu.table_full` at once, counted, naming `gpu.wait.max_waiters`, when the box of the
    /// threads that wait is full.
    pub fn wait_service_point(&self, timeout: NanoDuration) -> Result<bool, GpuError> {
        if let Some(thread) = wait_refused_thread() {
            return Err(GpuError::WaitInFrame { thread });
        }
        let shared = &*self.watch.shared;
        let until = shared.deadline(timeout)?;
        let tools = &shared.tools;
        let start = tools.service_points.load(Ordering::SeqCst);
        self.objects.ask_service();
        // The emptyings done before the thread last went into the box. At the deadline before
        // that, no place taken.
        let Some(mut put) = tools.emptyings_settled(until) else {
            return Ok(false);
        };
        if tools.services.push(thread::current()).is_err() {
            // Relaxed: a count read by the tests and the commands.
            tools.services_refused.fetch_add(1, Ordering::Relaxed);
            return Err(GpuError::TableFull {
                table: "GPU service waits",
                capacity: tools.places,
                setting: crate::GpuWaitSettings::MAX_WAITERS_NAME,
            });
        }
        // SeqCst: the end of a service point raises the count before it empties the box.
        fence(Ordering::SeqCst);
        let mut in_box = true;
        loop {
            if tools.service_points.load(Ordering::SeqCst) != start {
                return Ok(true);
            }
            // At the deadline during an emptying, as at any deadline: no place taken again.
            let Some(emptied) = tools.emptyings_settled(until) else {
                return Ok(false);
            };
            // The deadline before a place is taken again: a wait that ends leaves no second one.
            let Some(left) = until
                .checked_duration_since(Instant::now())
                .filter(|left| !left.is_zero())
            else {
                return Ok(false);
            };
            if in_box && emptied == put {
                // In the box still: a wake without cause, one an end left to the thread before
                // the call, or none at all, keeps its place. Only a thread in the box is woken.
                thread::park_timeout(left);
                continue;
            }
            // Out of the box: taken out by the end whose count it read at the call, or refused a
            // place before, never counted as a refusal. A rare emptying that ended as the thread
            // went in without taking it leaves it twice in the box: a second place, held until
            // the next end, which may refuse another wait while the box is nearly full, and a
            // second wake, which rereads the count of a wait gone. One such double per wait at
            // most, never cumulated: the service points of a device run one at a time, so only
            // the end counted at the call can empty the box without a count the wait sees; any
            // later emptying follows a new end, and the wait returns.
            put = emptied;
            in_box = tools.services.push(thread::current()).is_ok();
            // SeqCst: the thread in the box before the count is read again, as above.
            fence(Ordering::SeqCst);
            if !in_box {
                // Out of the box, no end wakes the wait.
                thread::park_timeout(shared.sleep_slice(left, false));
            }
        }
    }

    /// Whether the watcher of the device made what it keeps and entered its loop: its thread
    /// started asynchronously, what it makes once is made only then. For the graph of the images
    /// of the tests (`test_images`), which waits for it before its first image, so that a test
    /// of the allocations never counts the start of the watcher. One atomic read. Under the
    /// barrier of exception (4) of the rule of the test aids: the profile `bridge-alloc` builds
    /// `TestImages` without debug assertions.
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) fn watcher_looping(&self) -> bool {
        self.watch.shared.looping.load(Ordering::SeqCst)
    }

    /// The service points ended since the opening: one atomic read, no allocation, off the
    /// image.
    pub fn count_service_points(&self) -> u64 {
        // SeqCst: the same order as the end of a service point, which raises it.
        self.watch
            .shared
            .tools
            .service_points
            .load(Ordering::SeqCst)
    }

    /// The reserves of the background reservoir of the family of the main queue: those free now
    /// and its places, read by the realization (`SubmitBackend::count_background_reserves`).
    /// Exact at rest only ([`ReserveCount`]). No allocation, off the image.
    pub fn count_background_reserves(&self) -> ReserveCount {
        self.backend_ref()
            .count_background_reserves(self.queues().native(QueueRole::Main))
    }

    /// The end of a service point: raises the count of the service points, then wakes each
    /// thread it finds in the box; a thread put in as it empties it waits for the next end. At
    /// the service point only, off the image.
    pub(crate) fn end_service_point(&self) {
        let tools = &self.watch.shared.tools;
        #[cfg(test)]
        tools
            .grown_at_end
            .store(self.tape_chunks().grown, Ordering::SeqCst);
        tools.service_points.fetch_add(1, Ordering::SeqCst);
        // SeqCst: a waiter put its thread in the box before it reads the count again.
        fence(Ordering::SeqCst);
        #[cfg(test)]
        hold_while(&tools.hold_before_wakes, &tools.held_before_wakes);
        // SeqCst: begun before any thread is taken out, done after the last, so that a thread
        // taken out reads them apart, then the done raised, before it goes back into the box.
        tools.emptyings_begun.fetch_add(1, Ordering::SeqCst);
        // At most the threads found, so that the emptying ends: a thread woken may go back.
        let found = tools.services.len();
        #[cfg(test)]
        hold_while(&tools.hold_in_wakes, &tools.held_in_wakes);
        for thread in iter::from_fn(|| tools.services.pop()).take(found) {
            thread.unpark();
        }
        tools.emptyings_done.fetch_add(1, Ordering::SeqCst);
    }

    /// For the tests: the growths of the reservoir of chunks the last end of a service point
    /// found done.
    #[cfg(test)]
    pub(crate) fn grown_at_end_of_service(&self) -> u32 {
        self.watch.shared.tools.grown_at_end.load(Ordering::SeqCst)
    }

    /// The value whose reach asks the service of the module on `queue`; 0 for none.
    #[cfg(test)]
    pub(crate) fn service_armed(&self, queue: NativeQueue) -> u64 {
        self.watch
            .shared
            .service
            .get(widen(queue.0))
            .map_or(0, |service| service.load(Ordering::SeqCst))
    }

    /// The waits for a value refused since the opening because every place was taken.
    #[cfg(test)]
    pub(crate) fn value_waits_refused(&self) -> u64 {
        self.watch
            .shared
            .tools
            .values_refused
            .load(Ordering::Relaxed)
    }

    /// The waits for a service point refused since the opening because the box was full.
    #[cfg(test)]
    pub(crate) fn service_waits_refused(&self) -> u64 {
        self.watch
            .shared
            .tools
            .services_refused
            .load(Ordering::Relaxed)
    }
}

impl WatchShared {
    /// How long one wait of the watcher lasts at most now, `gpu.watch.hang_ms`; and one sleep of
    /// a wait of a tool no watcher serves.
    fn hang(&self) -> NanoDuration {
        delay_of(&self.hang_ms)
    }

    /// One sleep of a wait of a tool with `left` before its deadline: all of it when something
    /// wakes it, else at most `gpu.watch.hang_ms`, so that it looks again.
    fn sleep_slice(&self, left: Duration, woken: bool) -> Duration {
        if woken {
            left
        } else {
            left.min(Duration::from_nanos(self.hang().0))
        }
    }

    /// The deadline of a wait of `timeout` from now, on the monotonic clock of the standard
    /// library.
    ///
    /// # Errors
    ///
    /// `gpu.out_of_bounds` for a delay longer than `gpu.wait.max_ms`: never brought back in
    /// silence.
    fn deadline(&self, timeout: NanoDuration) -> Result<Instant, GpuError> {
        if timeout > self.tools.wait_max() {
            return Err(GpuError::OutOfBounds {
                what: t3dd_base::joined_text!(
                    "a GPU wait longer than ",
                    crate::GpuWaitSettings::MAX_MS_NAME
                ),
            });
        }
        let now = Instant::now();
        Ok(now
            .checked_add(Duration::from_nanos(timeout.0))
            .unwrap_or(now))
    }

    /// Takes a place of the box of the waits for a value: read the count; at
    /// `gpu.wait.max_waiters`, refuse; else pass it from n to n + 1, again when another thread
    /// changed it meanwhile. Never "add, then take back".
    ///
    /// # Errors
    ///
    /// `gpu.table_full` naming `gpu.wait.max_waiters`, counted, nothing taken.
    fn admit_value_wait(&self) -> Result<(), GpuError> {
        let tools = &self.tools;
        let mut admitted = tools.admitted.load(Ordering::SeqCst);
        loop {
            if admitted >= tools.places {
                // Relaxed: a count read by the tests and the commands.
                tools.values_refused.fetch_add(1, Ordering::Relaxed);
                return Err(GpuError::TableFull {
                    table: "GPU value waits",
                    capacity: tools.places,
                    setting: crate::GpuWaitSettings::MAX_WAITERS_NAME,
                });
            }
            match tools.admitted.compare_exchange_weak(
                admitted,
                admitted + 1,
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => return Ok(()),
                Err(now) => admitted = now,
            }
        }
    }
}

/// The body of the watcher, until the device drops.
fn watch(
    shared: Arc<WatchShared>,
    backend: Arc<dyn DeviceBackend>,
    gate: Arc<ImageGate>,
    requester: Option<&ServiceRequester>,
) {
    let ending = Ending {
        backend: Some(backend),
        shared,
        gate,
    };
    let Some(backend) = ending.backend.as_deref() else {
        return;
    };
    let shared = &*ending.shared;
    // Never taken: the body runs once.
    let _ = shared.watcher.set(thread::current());
    let mut wakes: Vec<WakeArm> = Vec::with_capacity(shared.wakes.capacity());
    let mut tools: Vec<ValueWaiter> = Vec::with_capacity(widen(shared.tools.places));
    let mut armed: Vec<NativeWait> = Vec::with_capacity(shared.submitted.len());
    // Per native queue, the value the card reached as the watcher last looked: read once per
    // turn.
    let mut completed: Vec<u64> = vec![0; shared.submitted.len()];
    // The same, as the watcher looked the turn before: a value reached since says an image
    // passed.
    let mut before: Vec<u64> = vec![0; shared.submitted.len()];
    // The deadline of a hang: set at the first wait for a value, set again once a value is
    // reached or once it passed; never moved later by a wake nor by the nearer deadline of a
    // tool, and brought back at each turn within `gpu.watch.hang_ms` as it reads then.
    let mut hang_at: Option<Instant> = None;
    #[cfg(any(test, feature = "test-support"))]
    shared.looping.store(true, Ordering::SeqCst);
    while !shared.stop.load(Ordering::SeqCst) {
        #[cfg(test)]
        shared.trace_turn();
        read_card(backend, &mut completed);
        let reached = completed.iter().zip(&before).any(|(now, was)| now > was);
        before.copy_from_slice(&completed);
        let due = serve_due(shared, reached, requester);
        refill(&shared.wakes, &mut wakes);
        wakes.retain(|arm| {
            let reached = reached_of(&completed, arm.wait.queue) >= arm.wait.value;
            if reached {
                arm.wake.wake();
            }
            !reached
        });
        let nearest = serve_tools(shared, &completed, &mut tools);
        if collect(shared, (&wakes, &tools), &mut armed, &completed)
            && let Some(requester) = requester
        {
            requester.request();
        }
        if armed.is_empty() {
            hang_at = None;
            #[cfg(test)]
            shared.hold_before_idle();
            shared.idle.store(true, Ordering::SeqCst);
            if !anything_armed(shared, &completed) {
                #[cfg(test)]
                shared.idle_parks.fetch_add(1, Ordering::SeqCst);
                // Asleep until an arm, or until the deadline of service when one is set: read
                // again after `idle` (SeqCst both sides), for a deadline asked since `serve_due`
                // by a caller that found the watcher not idle yet, so did not nudge it.
                match due_read_again(shared) {
                    Some(due) => {
                        let now = Instant::now();
                        let sleep = due.saturating_duration_since(now);
                        #[cfg(test)]
                        shared.trace_wait(now, NanoDuration::from_duration(sleep));
                        thread::park_timeout(sleep);
                    }
                    None => {
                        #[cfg(test)]
                        shared.trace_wait(Instant::now(), NanoDuration(u64::MAX));
                        thread::park();
                    }
                }
            }
            shared.idle.store(false, Ordering::SeqCst);
            continue;
        }
        // A deadline passed is a hang: the watcher says it, looks again, and waits again a
        // whole deadline. No wait leaves with a deadline passed already; a deadline kept never
        // lies further than `gpu.watch.hang_ms` as it reads now.
        let now = Instant::now();
        let latest = now
            .checked_add(Duration::from_nanos(shared.hang().0))
            .unwrap_or(now);
        let deadline = match hang_at {
            Some(at) if at > now => at.min(latest),
            passed => {
                if passed.is_some() {
                    shared.hang_said();
                }
                latest
            }
        };
        hang_at = Some(deadline);
        // At most until the nearest deadline of a wait of a tool: its place is given back at
        // its deadline, never later.
        let until = nearest.map_or(deadline, |nearest| nearest.min(deadline));
        // And at most until the deadline of service.
        let until = due.map_or(until, |due| due.min(until));
        #[cfg(test)]
        shared.hold_before_publish();
        shared.publish(&armed, until);
        // A deadline of service asked since `serve_due` by a caller that read the deadline
        // published before, not later than its own, so did not wake the watcher: read again after
        // the publication (SeqCst both sides), and taken at once when nearer.
        if due_read_again(shared).is_some_and(|due| due < until) {
            continue;
        }
        // A handle or a tool pushed before the publication, which the watcher has room to take,
        // or a value armed on a queue it does not await: its pusher may have read what was
        // published before, so the watcher takes it now, without waiting.
        let room = (
            wakes.len() < wakes.capacity(),
            tools.len() < tools.capacity(),
        );
        if shared.boxes_hold_a_wait(room) || shared.armed_unawaited(&armed, &completed) {
            continue;
        }
        let timeout = NanoDuration::from_duration(until.saturating_duration_since(now));
        #[cfg(test)]
        {
            shared.waits.fetch_add(1, Ordering::SeqCst);
            shared.trace_wait(now, timeout);
        }
        // A cut follows the stop and is final: the watcher ends. A wake is not: the watcher
        // takes what was armed, its deadline of a hang kept.
        match backend.wait_any(&armed, timeout) {
            WaitOutcome::Lost => {
                lost(shared, &mut wakes, &mut tools, requester);
                break;
            }
            WaitOutcome::Cut => break,
            WaitOutcome::Reached => hang_at = None,
            WaitOutcome::Woken | WaitOutcome::TimedOut => {}
        }
    }
    // Ended: nothing serves them any more, so each handle armed is woken and each tool that
    // waits is woken, its place given back; a tool rereads its value, then waits alone. Said
    // first: a tool woken here reads it, and what is pushed after the boxes are emptied is
    // woken by the one that pushed it.
    shared.end_service();
    let_go_of_waits(shared, &mut wakes, &mut tools);
}

/// The deadline of service at this turn of the watcher (`010-carte-graphique/amendements/026-ce-que-le-second-temps-de-metal-l1-attend-encore-instant.md` line 2
/// (e)): passed, it is cleared from the value read (a deadline set meanwhile is kept) and the
/// service of the module is asked, once; then `reached`, a value submitted reached since the turn
/// before, brings it to `stall_ms` from now when it lies further or is not set, so that the last
/// image is always followed by one service point. The deadline left, as an instant. One atomic
/// load per turn, and a write at most once per `stall_ms` while images pass.
fn serve_due(
    shared: &WatchShared,
    reached: bool,
    requester: Option<&ServiceRequester>,
) -> Option<Instant> {
    let now = Instant::now();
    let now_ns = shared.since_origin(now);
    // SeqCst: as the arms, against the layer that sets it then reads what the watcher published.
    let mut due = shared.service_due.load(Ordering::SeqCst);
    if due != u64::MAX && due <= now_ns {
        let cleared =
            shared
                .service_due
                .compare_exchange(due, u64::MAX, Ordering::SeqCst, Ordering::SeqCst);
        match cleared {
            Ok(_) => {
                #[cfg(test)]
                {
                    shared.service_asks.fetch_add(1, Ordering::SeqCst);
                    shared.service_trace.write(SERVICE_SERVED, now_ns, due);
                }
                if let Some(requester) = requester {
                    requester.request();
                }
                due = u64::MAX;
            }
            // Set nearer meanwhile: kept, served at the next turn, at once.
            Err(now_set) => due = now_set,
        }
    }
    if reached {
        // Relaxed: a value of a setting, read alone.
        let stall = NanoDuration::from_millis(u64::from(shared.stall_ms.load(Ordering::Relaxed))).0;
        let next = now_ns.saturating_add(stall);
        if due > next {
            let held = shared.service_due.fetch_min(next, Ordering::SeqCst);
            #[cfg(test)]
            if held > next {
                shared.service_trace.write(SERVICE_SET, now_ns, next);
            }
            due = held.min(next);
        }
    }
    due_instant(shared, due)
}

/// The deadline of service `due`, in nanoseconds since the origin, as an instant; `None` for none.
fn due_instant(shared: &WatchShared, due: u64) -> Option<Instant> {
    (due != u64::MAX)
        .then(|| shared.origin.checked_add(Duration::from_nanos(due)))
        .flatten()
}

/// The deadline of service as an instant, read again after the watcher wrote `idle` or published
/// its deadline: never later than the one `serve_due` left, which it holds or lowered since
/// (`fetch_min`). One atomic load.
fn due_read_again(shared: &WatchShared) -> Option<Instant> {
    // SeqCst: against `ask_service_at`, which sets it then reads `idle` and what was published.
    due_instant(shared, shared.service_due.load(Ordering::SeqCst))
}

/// Wakes every handle armed and every tool that waits, those the watcher took and those still
/// in their boxes, and gives each place back: when the device is lost, and as the watcher ends.
fn let_go_of_waits(shared: &WatchShared, wakes: &mut Vec<WakeArm>, tools: &mut Vec<ValueWaiter>) {
    for arm in wakes.drain(..) {
        arm.wake.wake();
    }
    for waiter in tools.drain(..) {
        shared.tools.give_back(&waiter);
    }
    while let Some(arm) = shared.wakes.pop() {
        arm.wake.wake();
    }
    while let Some(waiter) = shared.tools.values.pop() {
        shared.tools.give_back(&waiter);
    }
}

/// Takes values out of `from` into `into`, up to the room `into` reserved: it never grows.
fn refill<T>(from: &BoundedQueue<T>, into: &mut Vec<T>) {
    while into.len() < into.capacity() {
        let Some(value) = from.pop() else {
            break;
        };
        into.push(value);
    }
}

/// Takes the waits of the tools out of their box into `tools` (both hold at most the places
/// admitted: neither overflows), then wakes and takes out each one whose value is reached or
/// whose deadline passed (the card as `completed` read it), and gives its place back. The
/// nearest deadline of those left.
fn serve_tools(
    shared: &WatchShared,
    completed: &[u64],
    tools: &mut Vec<ValueWaiter>,
) -> Option<Instant> {
    refill(&shared.tools.values, tools);
    let now = Instant::now();
    let mut nearest: Option<Instant> = None;
    tools.retain(|waiter| {
        let done =
            reached_of(completed, waiter.wait.queue) >= waiter.wait.value || waiter.until <= now;
        if done {
            shared.tools.give_back(waiter);
        } else {
            nearest = Some(nearest.map_or(waiter.until, |nearest| nearest.min(waiter.until)));
        }
        !done
    });
    nearest
}

/// Writes into `completed`, per native queue, the value the card reached: one call of the
/// realization per queue, once per turn of the watcher.
fn read_card(backend: &dyn DeviceBackend, completed: &mut [u64]) {
    for (rank, value) in completed.iter_mut().enumerate() {
        *value = backend.completed(queue_at(rank));
    }
}

/// The value the card reached on `queue`, as `completed` read it at this turn. A queue it does
/// not hold (none is armed: a wait on one is refused or woken before) counts as reached: its
/// wait is woken without cause, which every wait admits.
fn reached_of(completed: &[u64], queue: NativeQueue) -> u64 {
    completed.get(widen(queue.0)).copied().unwrap_or(u64::MAX)
}

/// Asks the service once for each value armed by a service point that is reached, and writes
/// into `armed`, per native queue, the lowest value still awaited: by a service point, by a
/// handle, by a tool, or submitted; the card as `completed` read it at this turn. Whether the
/// service is to be asked.
fn collect(
    shared: &WatchShared,
    (wakes, tools): (&[WakeArm], &[ValueWaiter]),
    armed: &mut Vec<NativeWait>,
    completed: &[u64],
) -> bool {
    armed.clear();
    let mut ask = false;
    let queues = shared.submitted.iter().zip(&shared.service).zip(completed);
    for (queue, ((submitted, service), &completed)) in queues.enumerate() {
        let queue = queue_at(queue);
        let mut value = service.load(Ordering::SeqCst);
        // A higher value armed meanwhile fails the exchange: it is armed at this turn.
        if value != 0 && completed >= value {
            match service.compare_exchange(value, 0, Ordering::SeqCst, Ordering::SeqCst) {
                Ok(_) => {
                    ask = true;
                    value = 0;
                }
                Err(now) => value = now,
            }
        }
        let mut lowest = if value > completed { value } else { u64::MAX };
        for arm in wakes.iter().filter(|arm| arm.wait.queue == queue) {
            lowest = lowest.min(arm.wait.value);
        }
        for waiter in tools.iter().filter(|waiter| waiter.wait.queue == queue) {
            lowest = lowest.min(waiter.wait.value);
        }
        let submitted = submitted.load(Ordering::SeqCst);
        if submitted > completed {
            lowest = lowest.min(submitted);
        }
        if lowest != u64::MAX {
            armed.push(NativeWait {
                queue,
                value: lowest,
            });
        }
    }
    ask
}

/// Whether something was armed since the watcher last looked, read after it wrote `idle`: the
/// stop, a handle in the box, a value a service point armed, or a value submitted past what
/// the card reached as `completed` read it (a value reached since costs one turn more, never a
/// wait missed).
fn anything_armed(shared: &WatchShared, completed: &[u64]) -> bool {
    shared.stop.load(Ordering::SeqCst)
        || !shared.wakes.is_empty()
        || !shared.tools.values.is_empty()
        || shared.armed_unawaited(&[], completed)
}

/// The device is lost: every handle armed and every tool that waits is woken, each place given
/// back, and the service asked, once; then the watcher sleeps until the device drops, the
/// counters never moving again.
fn lost(
    shared: &WatchShared,
    wakes: &mut Vec<WakeArm>,
    tools: &mut Vec<ValueWaiter>,
    requester: Option<&ServiceRequester>,
) {
    let_go_of_waits(shared, wakes, tools);
    if let Some(requester) = requester {
        requester.request();
    }
    // Idle from now on: each arm wakes it, and its handle is woken at once.
    shared.idle.store(true, Ordering::SeqCst);
    while !shared.stop.load(Ordering::SeqCst) {
        let_go_of_waits(shared, wakes, tools);
        thread::park();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Mutex;
    use std::sync::mpsc;

    use t3dd_base::{ErrorCode, HasErrorCode};
    use t3dd_tasks::{
        AttachedRole, Band, Choice, Count, NativeThreads, Scheduler, SchedulerConfig, TaskContext,
        TaskKind, TaskPayload, TaskTraits,
    };
    use t3dd_topology::CpuTopology;

    use super::*;
    use crate::backend::DeviceOptions;
    use crate::backend::objects::EpochHold;
    use crate::model::error::codes;
    use crate::retire::tests::{device, device_counting_completed, reference};
    use crate::settings::watch::{
        GpuWaitSettings, GpuWatchSettings, HANG_MS_HIGHEST, HANG_MS_LOWEST, WatchOptions,
    };
    use t3dd_tasks::CoreOccupancy;

    use t3dd_base::test_support::{Lift, Outcome, TEST_PAUSE};

    use crate::test_support::{TEST_DEVICE_WAIT, TEST_DEVICE_WAIT_LIMIT};

    /// Fixed (structure): a short wait, which a test lets pass.
    const SHORT: Duration = Duration::from_millis(50);

    /// A scheduler of one frame worker and one worker of service, which never helps the frame:
    /// a task of the frame band runs on the frame worker.
    pub(crate) fn scheduler() -> Outcome<Scheduler> {
        let topology = CpuTopology::given_one_level(t3dd_topology::test_support::TEST_CORES)?;
        let config = SchedulerConfig {
            max_participants: Count::Set(4),
            service_helps_frame: Choice::Off,
            ..SchedulerConfig::for_tests(1, 1)
        };
        Ok(Scheduler::start_with(
            &config,
            &topology,
            Box::new(NativeThreads),
        )?)
    }

    /// A device of `options` whose watcher runs on `scheduler`, as the module starts it.
    fn watched(options: &DeviceOptions, scheduler: &Scheduler) -> Outcome<Arc<GpuDevice>> {
        let device = Arc::new(device(options));
        device.start_watch(0, |spec, _index, body| {
            scheduler.spawn_dedicated(spec, body)
        })?;
        Ok(device)
    }

    /// Options whose boxes of the waits hold `max_waiters` threads, the watcher waiting at most
    /// `hang_ms` each time.
    fn options(max_waiters: u32, hang_ms: u32) -> DeviceOptions {
        DeviceOptions {
            watch: WatchOptions {
                wait: GpuWaitSettings {
                    max_waiters,
                    ..GpuWaitSettings::default()
                },
                watch: GpuWatchSettings {
                    hang_ms,
                    ..GpuWatchSettings::default()
                },
                ..WatchOptions::default()
            },
            ..DeviceOptions::default()
        }
    }

    /// A value submitted on the main queue as the layer submits one: the watcher watches it.
    fn submitted(device: &GpuDevice) -> TimelinePoint {
        let main = device.queues().native(QueueRole::Main);
        let value = reference(device).simulate_submission(main);
        device.arm_submitted(main, value);
        TimelinePoint {
            role: QueueRole::Main,
            value,
        }
    }

    /// The card reaches `point`.
    fn reach(device: &GpuDevice, point: TimelinePoint) {
        let main = device.queues().native(QueueRole::Main);
        reference(device).simulate_progress(main, point.value);
    }

    /// Whether `done` holds within the bound of a step.
    fn until(mut done: impl FnMut() -> bool) -> bool {
        t3dd_base::test_support::until_within(TEST_DEVICE_WAIT_LIMIT, TEST_PAUSE, &mut done)
    }

    /// A thread of a test and the failure it names if it panicked.
    struct OwnThread<T> {
        /// The thread.
        thread: thread::JoinHandle<T>,
        /// The failure of the thread that panicked.
        panicked: &'static str,
    }

    impl<T: Send + 'static> OwnThread<T> {
        /// `body` on a thread of its own, that fails with `panicked` if it panics.
        fn spawn(panicked: &'static str, body: impl FnOnce() -> T + Send + 'static) -> Self {
            Self {
                thread: thread::spawn(body),
                panicked,
            }
        }

        /// Whether the thread has ended.
        fn is_finished(&self) -> bool {
            self.thread.is_finished()
        }

        /// What the thread answered, or the failure of a thread that panicked.
        fn join(self) -> Outcome<T> {
            let panicked = self.panicked;
            Ok(self.thread.join().map_err(|_| panicked)?)
        }
    }

    /// `call` on `device`, on a thread of its own, that fails with `panicked` if it panics.
    fn spawned_on<T: Send + 'static>(
        device: &Arc<GpuDevice>,
        panicked: &'static str,
        call: impl FnOnce(&GpuDevice) -> T + Send + 'static,
    ) -> OwnThread<T> {
        let device = Arc::clone(device);
        OwnThread::spawn(panicked, move || call(&device))
    }

    /// `call` on `device`, as a tool on a thread of its own.
    fn on_own_thread<T: Send + 'static>(
        device: &Arc<GpuDevice>,
        call: impl FnOnce(&GpuDevice) -> T + Send + 'static,
    ) -> OwnThread<T> {
        spawned_on(device, "the tool panicked", call)
    }

    /// What `call` answers on `device` on a thread of the standard library of its own, or the
    /// failure of a thread that panicked.
    fn on_plain_thread<T: Send + 'static>(
        device: &Arc<GpuDevice>,
        call: impl FnOnce(&GpuDevice) -> T + Send + 'static,
    ) -> Outcome<T> {
        spawned_on(device, "the thread of the standard library panicked", call).join()
    }

    /// What `call` answers on `device` in a task of the frame band of `scheduler`, played by a
    /// frame worker, within the bound of a wait of the tests.
    fn on_frame_worker<T: Send + 'static>(
        scheduler: &Scheduler,
        device: &Arc<GpuDevice>,
        call: impl FnOnce(&GpuDevice) -> T + Send + 'static,
    ) -> Outcome<T> {
        let (sender, receiver) = mpsc::channel();
        let on_worker = Arc::clone(device);
        scheduler.spawn_boxed(
            Band::Frame,
            TaskTraits::default(),
            Box::new(move |_ctx| {
                let _ = sender.send(call(&on_worker));
            }),
        )?;
        Ok(receiver.recv_timeout(TEST_DEVICE_WAIT_LIMIT)?)
    }

    /// `call` on `device`, on a thread of its own, and the time it took.
    fn timed_on_own_thread<T: Send + 'static>(
        device: &Arc<GpuDevice>,
        call: impl FnOnce(&GpuDevice) -> T + Send + 'static,
    ) -> OwnThread<(T, Duration)> {
        on_own_thread(device, |device| {
            let start = Instant::now();
            (call(device), start.elapsed())
        })
    }

    /// An end of a service point on a thread of its own, held at `hold` while the guard lives:
    /// the guard and the thread, once the end says in `held` that it stops there, or the failure
    /// `stops` names.
    #[track_caller]
    fn end_held<'a>(
        device: &Arc<GpuDevice>,
        hold: &'a AtomicBool,
        held: &AtomicBool,
        stops: &str,
    ) -> (Lift<'a>, OwnThread<()>) {
        let holding = Lift::holding(hold);
        let end = spawned_on(device, "the end panicked", GpuDevice::end_service_point);
        assert!(until(|| held.load(Ordering::SeqCst)), "{stops}");
        (holding, end)
    }

    /// A thread asleep until its wake handle is woken.
    struct Sleeper {
        /// Raised once the thread is woken.
        woken: Arc<AtomicBool>,
        /// The thread.
        thread: OwnThread<()>,
    }

    impl Sleeper {
        /// Whether the thread is woken within the bound of a step.
        fn is_woken(&self) -> bool {
            until(|| self.woken.load(Ordering::SeqCst))
        }

        /// The end of the thread, or the failure of a thread that panicked.
        fn join(self) -> Outcome {
            self.thread.join()
        }
    }

    /// A thread that gives its wake handle, which `device` arms at `point`, then sleeps until
    /// it is woken: a park that ends without a wake of the handle sleeps again.
    fn armed_sleeper(device: &GpuDevice, point: TimelinePoint) -> Outcome<Sleeper> {
        let woken = Arc::new(AtomicBool::new(false));
        let (handle_out, handle_in) = mpsc::channel();
        let thread = {
            let woken = Arc::clone(&woken);
            OwnThread::spawn("the sleeper panicked", move || {
                let raised = Arc::new(AtomicBool::new(false));
                let handle = t3dd_frame::test_support::flagged_wake_handle(Arc::clone(&raised));
                let sent = handle_out.send(handle).is_ok();
                while sent && !raised.load(Ordering::SeqCst) {
                    thread::park();
                }
                woken.store(sent, Ordering::SeqCst);
            })
        };
        device.arm_wake(point, &handle_in.recv_timeout(TEST_DEVICE_WAIT_LIMIT)?);
        Ok(Sleeper { woken, thread })
    }

    /// The waits for a value admitted now.
    fn admitted(device: &GpuDevice) -> u32 {
        device.watch.shared.tools.admitted.load(Ordering::SeqCst)
    }

    /// The code of a refusal, and its text.
    fn refusal<T>(result: Result<T, GpuError>) -> Option<(ErrorCode, String)> {
        result.err().map(|error| (error.code(), error.to_string()))
    }

    /// What `wait_until` and `wait_service_point` answer: the code of each refusal, and its text.
    type Answers = [Option<(ErrorCode, String)>; 2];

    /// What the two waits answer on the calling thread.
    fn both_waits(device: &GpuDevice) -> Answers {
        let point = TimelinePoint {
            role: QueueRole::Main,
            value: 1,
        };
        [
            refusal(device.wait_until(point, NanoDuration::from_duration(TEST_PAUSE))),
            refusal(device.wait_service_point(NanoDuration::from_duration(TEST_PAUSE))),
        ]
    }

    /// The device a task of the frame band reads, and what it read.
    static FRAME_DEVICE: Mutex<Option<Arc<GpuDevice>>> = Mutex::new(None);
    static FRAME_READINGS: Mutex<Vec<Answers>> = Mutex::new(Vec::new());

    fn read_in_frame_task(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
        let device = FRAME_DEVICE.lock().ok().and_then(|held| held.clone());
        if let Some(device) = device
            && let Ok(mut readings) = FRAME_READINGS.lock()
        {
            readings.push(both_waits(&device));
        }
    }

    static READ_IN_FRAME_TASK: TaskKind = TaskKind {
        name: "gpu.test.read_in_frame_task",
        run: read_in_frame_task,
    };

    #[test]
    fn no_gpu_wait_on_frame_threads() -> Outcome {
        let scheduler = scheduler()?;
        let device = watched(&DeviceOptions::default(), &scheduler)?;
        let point = submitted(&device);
        let mut readings = Vec::new();
        // A frame worker.
        readings.push((
            "a frame worker",
            on_frame_worker(&scheduler, &device, both_waits)?,
        ));
        // The conductor.
        let conductor =
            scheduler.attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)?;
        readings.push(("the conductor", both_waits(&device)));
        drop(conductor);
        // A task of the frame band an attached participant plays at its pump.
        *FRAME_DEVICE.lock().map_err(|_| "poisoned")? = Some(Arc::clone(&device));
        let mut participant = scheduler.attach_current_thread(
            AttachedRole::Participant("gpu.test"),
            CoreOccupancy::Sleeping,
        )?;
        let to = participant.id().ok_or("the participant has no identity")?;
        scheduler.spawn_fixed_to(to, &READ_IN_FRAME_TASK, TaskPayload([0; 4]), Band::Frame)?;
        let mut taken = Vec::new();
        let played = until(|| {
            // A refusal cannot come (this thread is in no task); it never ends the wait, which
            // then fails at its bound.
            if participant
                .pump(NanoDuration::from_duration(TEST_PAUSE))
                .is_err()
            {
                return false;
            }
            if let Ok(mut held) = FRAME_READINGS.lock() {
                taken.append(&mut held);
            }
            !taken.is_empty()
        });
        drop(participant);
        *FRAME_DEVICE.lock().map_err(|_| "poisoned")? = None;
        assert!(played, "the task of the frame band did not run");
        for reading in taken {
            readings.push(("a task of the frame bands", reading));
        }
        for (thread, answers) in readings {
            for answer in answers {
                let (code, text) = answer.ok_or_else(|| format!("a wait passed on {thread}"))?;
                assert_eq!(code, codes::WAIT_IN_FRAME, "on {thread}");
                assert!(text.contains(thread), "{text} names {thread}");
            }
        }
        // On a thread of the standard library, a value reached returns at once.
        reach(&device, point);
        let plain = on_plain_thread(&device, move |device| {
            device.wait_until(point, TEST_DEVICE_WAIT)
        })?;
        assert_eq!(plain, Ok(()));
        drop(device);
        scheduler.stop();
        Ok(())
    }

    /// What the work outside an image answers on the calling thread: a background submission
    /// without a tape, a lease, the reread after a call that held a token, a wait for a service
    /// point.
    fn background_work(device: &GpuDevice) -> [Option<ErrorCode>; 4] {
        [
            device
                .submit_background(QueueRole::Main, &[], &[], None)
                .err(),
            device.begin_background_region().err(),
            device.after_queue_call(QueueRole::Main).err(),
            device
                .wait_service_point(NanoDuration::from_duration(TEST_PAUSE))
                .err(),
        ]
        .map(|refused| refused.map(|error| error.code()))
    }

    #[test]
    fn a_background_submission_is_refused_on_a_frame_thread() -> Outcome {
        let scheduler = scheduler()?;
        let device = watched(&DeviceOptions::default(), &scheduler)?;
        // The background region opened: a lease passes outside the threads of the image.
        let _ = device.serve_upload_ring(false);
        let before = device.last_submitted(device.queues().native(QueueRole::Main));
        let in_frame = on_frame_worker(&scheduler, &device, background_work)?;
        let refused = Some(codes::BACKGROUND_IN_FRAME);
        assert_eq!(
            in_frame,
            [refused, refused, refused, Some(codes::WAIT_IN_FRAME)],
            "on a frame worker"
        );
        let main = device.queues().native(QueueRole::Main);
        assert_eq!(device.last_submitted(main), before, "nothing encoded");
        // On a thread of the standard library, each passes; the wait for a service point ends
        // at its deadline, which is not a failure.
        let plain = on_plain_thread(&device, background_work)?;
        assert_eq!(plain, [None; 4]);
        drop(device);
        scheduler.stop();
        Ok(())
    }

    /// What a task of service the conductor's thread plays as its player read: its work outside
    /// an image, and the two waits.
    type PlayedReading = ([Option<ErrorCode>; 4], Answers);

    /// The device a task of service the conductor plays reads, and what it read.
    static PLAYED_DEVICE: Mutex<Option<Arc<GpuDevice>>> = Mutex::new(None);
    static PLAYED_READINGS: Mutex<Vec<PlayedReading>> = Mutex::new(Vec::new());

    fn read_played_by_conductor(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
        let device = PLAYED_DEVICE.lock().ok().and_then(|held| held.clone());
        if let Some(device) = device
            && let Ok(mut readings) = PLAYED_READINGS.lock()
        {
            readings.push((background_work(&device), both_waits(&device)));
        }
    }

    static READ_PLAYED_BY_CONDUCTOR: TaskKind = TaskKind {
        name: "gpu.test.read_played_by_conductor",
        run: read_played_by_conductor,
    };

    /// On the conductor's thread, no blocking wait is ever granted, whatever task it plays: a
    /// task of service it plays as its player while the service has no worker submits outside
    /// an image as a worker of service does, but its waits are refused, naming the conductor
    /// (`002-boucle-d-image` A34).
    #[test]
    fn a_task_of_service_the_conductor_plays_submits_but_never_waits() -> Outcome {
        let topology = CpuTopology::given_one_level(t3dd_topology::test_support::TEST_CORES)?;
        let config = SchedulerConfig {
            max_participants: Count::Set(4),
            service_helps_frame: Choice::Off,
            ..SchedulerConfig::for_tests(1, 0)
        };
        let scheduler = Scheduler::start_with(&config, &topology, Box::new(NativeThreads))?;
        let device = watched(&DeviceOptions::default(), &scheduler)?;
        // The background region opened: a lease passes outside the threads of the image.
        let _ = device.serve_upload_ring(false);
        *PLAYED_DEVICE.lock().map_err(|_| "poisoned")? = Some(Arc::clone(&device));
        let conductor =
            scheduler.attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)?;
        let mut player =
            scheduler.attach_conductor_player("gpu.test.player", CoreOccupancy::Sleeping)?;
        let to = player.id().ok_or("the player has no identity")?;
        scheduler.spawn_fixed_to(
            to,
            &READ_PLAYED_BY_CONDUCTOR,
            TaskPayload([0; 4]),
            Band::Service,
        )?;
        let mut taken = Vec::new();
        let played = until(|| {
            if player
                .pump(NanoDuration::from_duration(TEST_PAUSE))
                .is_err()
            {
                return false;
            }
            if let Ok(mut held) = PLAYED_READINGS.lock() {
                taken.append(&mut held);
            }
            !taken.is_empty()
        });
        drop(player);
        drop(conductor);
        *PLAYED_DEVICE.lock().map_err(|_| "poisoned")? = None;
        assert!(played, "the task of service did not run");
        for (work, waits) in taken {
            assert_eq!(
                work,
                [None, None, None, Some(codes::WAIT_IN_FRAME)],
                "the work outside an image passes, the wait is refused"
            );
            for answer in waits {
                let (code, text) = answer.ok_or("a wait passed on the conductor's thread")?;
                assert_eq!(code, codes::WAIT_IN_FRAME);
                assert!(text.contains("the conductor"), "{text} names the conductor");
            }
        }
        drop(device);
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn a_wait_until_times_out_only_at_its_deadline() -> Outcome {
        let scheduler = scheduler()?;
        let device = watched(&DeviceOptions::default(), &scheduler)?;
        // Reached on another thread before its deadline: it returns then.
        let point = submitted(&device);
        let tool = timed_on_own_thread(&device, move |device| {
            device.wait_until(point, TEST_DEVICE_WAIT)
        });
        assert!(until(|| admitted(&device) == 1), "the wait is admitted");
        reach(&device, point);
        let (result, took) = tool.join()?;
        assert_eq!(result, Ok(()));
        assert!(
            took < TEST_DEVICE_WAIT_LIMIT,
            "woken before its deadline: {took:?}"
        );
        // Never reached: at its deadline, never before, even with a wake given in advance.
        let later = submitted(&device);
        thread::current().unpark();
        let start = Instant::now();
        let result = device.wait_until(later, NanoDuration::from_duration(SHORT));
        assert!(
            start.elapsed() >= SHORT,
            "{:?} before its deadline",
            start.elapsed()
        );
        assert_eq!(
            refusal(result).map(|(code, _)| code),
            Some(codes::WAIT_TIMED_OUT)
        );
        // A value past the last submitted on its queue would never come: refused.
        let never = TimelinePoint {
            value: later.value + 1,
            ..later
        };
        assert_eq!(
            refusal(device.wait_until(never, NanoDuration::from_duration(SHORT)))
                .map(|(code, _)| code),
            Some(codes::WAIT_NOT_SUBMITTED)
        );
        // A delay past `gpu.wait.max_ms` is refused, nothing waited for.
        let max_ms = WatchOptions::default().wait_max_ms()?;
        let past = NanoDuration(NanoDuration::from_millis(u64::from(max_ms)).0 + 1);
        assert_eq!(
            refusal(device.wait_until(later, past)).map(|(code, _)| code),
            Some(codes::OUT_OF_BOUNDS)
        );
        drop(device);
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn a_full_wait_box_refuses_at_once_and_the_image_still_arms() -> Outcome {
        let scheduler = scheduler()?;
        let device = watched(&options(1, GpuWatchSettings::HANG_MS_DEFAULT), &scheduler)?;
        let first = submitted(&device);
        let tool = timed_on_own_thread(&device, move |device| {
            device.wait_until(first, TEST_DEVICE_WAIT)
        });
        assert!(
            until(|| admitted(&device) == 1),
            "the first wait is admitted"
        );
        // The only place is taken: a second wait is refused at once, counted.
        let start = Instant::now();
        let second = device.wait_until(first, TEST_DEVICE_WAIT);
        assert!(
            start.elapsed() < TEST_DEVICE_WAIT_LIMIT / 2,
            "refused at once"
        );
        let (code, text) = refusal(second).ok_or("the second wait was admitted")?;
        assert_eq!(code, codes::TABLE_FULL);
        assert!(
            text.contains(crate::GpuWaitSettings::MAX_WAITERS_NAME),
            "{text}"
        );
        assert_eq!(device.value_waits_refused(), 1);
        // An arm of the image takes no place of the box.
        let armed = submitted(&device);
        let sleeper = armed_sleeper(&device, armed)?;
        reach(&device, armed);
        assert!(sleeper.is_woken(), "the handle is woken");
        let (result, took) = tool.join()?;
        assert_eq!(result, Ok(()));
        assert!(
            took < TEST_DEVICE_WAIT_LIMIT,
            "woken before its deadline: {took:?}"
        );
        sleeper.join()?;
        // Its place given back: a third wait is admitted, and lapses at its deadline.
        let third = submitted(&device);
        let admitted_again = until(|| {
            refusal(device.wait_until(third, NanoDuration::from_duration(TEST_PAUSE)))
                .map(|(code, _)| code)
                == Some(codes::WAIT_TIMED_OUT)
        });
        assert!(admitted_again, "the place of the first wait is given back");
        drop(device);
        // A wait lapsed without progress gives its place back at its deadline, before any
        // progress, though the watcher waits for a hang far later.
        let device = watched(&options(1, HANG_MS_HIGHEST), &scheduler)?;
        let main = device.queues().native(QueueRole::Main);
        let value = reference(&device).simulate_submission(main);
        // Noted as submitted without arming the watcher, once it sleeps without a deadline,
        // past its last look: it sleeps until the wait arms it.
        assert!(
            until(|| device.watch.shared.idle_parks.load(Ordering::SeqCst) > 0),
            "the watcher sleeps without a deadline"
        );
        if let Some(noted) = device.watch.shared.submitted.get(widen(main.0)) {
            noted.store(value, Ordering::SeqCst);
        }
        let lapsing = TimelinePoint {
            role: QueueRole::Main,
            value,
        };
        assert_eq!(
            refusal(device.wait_until(lapsing, NanoDuration::from_duration(SHORT)))
                .map(|(code, _)| code),
            Some(codes::WAIT_TIMED_OUT)
        );
        let given_back = until(|| {
            refusal(device.wait_until(lapsing, NanoDuration::from_duration(TEST_PAUSE)))
                .map(|(code, _)| code)
                == Some(codes::WAIT_TIMED_OUT)
        });
        assert!(given_back, "the place of the lapsed wait is given back");
        drop(device);
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn a_watcher_that_ends_lets_go_of_its_waits() -> Outcome {
        let scheduler = scheduler()?;
        let device = watched(&options(1, HANG_MS_LOWEST), &scheduler)?;
        let point = submitted(&device);
        let tool = on_own_thread(&device, move |device| {
            device.wait_until(point, TEST_DEVICE_WAIT)
        });
        assert!(until(|| admitted(&device) == 1), "the wait is admitted");
        // The watcher ends, cut, its value not reached: it wakes the tool and gives its place
        // back, which no one would serve any more. Held before it writes its end, as when it
        // waits for the share the stop gives: the tool woken already waits alone.
        let hold = device.hold_watcher_before_done();
        device.backend_ref().cut_wait();
        let given_back = until(|| admitted(&device) == 0);
        let held = until(|| hold.held());
        let start = Instant::now();
        reach(&device, point);
        let joined = tool.join();
        let took = start.elapsed();
        drop(hold);
        assert!(
            given_back,
            "the place of the wait is given back as the watcher ends"
        );
        assert!(held, "the watcher stops before its end");
        assert_eq!(joined?, Ok(()));
        assert!(
            took < TEST_DEVICE_WAIT_LIMIT / 2,
            "seen within a hang: {took:?}"
        );
        drop(device);
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn a_wait_no_watcher_serves_sees_its_value_within_a_hang() -> Outcome {
        // No watcher: no one wakes the wait; it looks again every `gpu.watch.hang_ms`, and sees
        // its value reached long before its deadline.
        let device = Arc::new(device(&options(1, HANG_MS_LOWEST)));
        let point = submitted(&device);
        let tool = timed_on_own_thread(&device, move |device| {
            device.wait_until(point, TEST_DEVICE_WAIT)
        });
        thread::sleep(SHORT);
        reach(&device, point);
        let (result, took) = tool.join()?;
        assert_eq!(result, Ok(()));
        assert!(
            took < TEST_DEVICE_WAIT_LIMIT / 2,
            "seen within a hang: {took:?}"
        );
        Ok(())
    }

    #[test]
    fn a_tool_wakes_at_the_next_service_point() -> Outcome {
        let device = Arc::new(device(&DeviceOptions::default()));
        // A service point ends: the thread that waits for it returns `true` before its deadline.
        let tool = timed_on_own_thread(&device, move |device| {
            device.wait_service_point(TEST_DEVICE_WAIT)
        });
        let services = || !device.watch.shared.tools.services.is_empty();
        assert!(until(services), "the wait is in the box");
        device.end_service_point();
        let (result, took) = tool.join()?;
        assert_eq!(result, Ok(true));
        assert!(
            took < TEST_DEVICE_WAIT_LIMIT,
            "woken before its deadline: {took:?}"
        );
        // No service point: `false` at its deadline, never before.
        thread::current().unpark();
        let start = Instant::now();
        assert_eq!(
            device.wait_service_point(NanoDuration::from_duration(SHORT)),
            Ok(false)
        );
        assert!(
            start.elapsed() >= SHORT,
            "{:?} before its deadline",
            start.elapsed()
        );
        Ok(())
    }

    /// A tool that calls as a service point ends, after its count rose and before it empties the
    /// box, is taken out of the box and woken by that end, which it does not count: it goes back
    /// into the box, and the next end wakes it. Fault seen failing: the thread left out of the
    /// box, the next end wakes no one and the wait sleeps to its deadline.
    #[test]
    fn a_tool_woken_by_the_end_it_counted_waits_for_the_next() -> Outcome {
        let device = Arc::new(device(&DeviceOptions::default()));
        let tools = &device.watch.shared.tools;
        let (holding, first) = end_held(
            &device,
            &tools.hold_before_wakes,
            &tools.held_before_wakes,
            "the end stops with its count raised",
        );
        let tool = timed_on_own_thread(&device, move |device| {
            device.wait_service_point(TEST_DEVICE_WAIT)
        });
        assert!(
            until(|| !tools.services.is_empty()),
            "the wait is in the box"
        );
        drop(holding);
        // The end emptied the box: a thread in it now went back after its wake.
        first.join()?;
        assert!(
            until(|| !tools.services.is_empty()),
            "the wait woken by the end it counted goes back into the box"
        );
        device.end_service_point();
        let (result, took) = tool.join()?;
        assert_eq!(result, Ok(true));
        assert!(
            took < TEST_DEVICE_WAIT_LIMIT,
            "woken by the next end: {took:?}"
        );
        Ok(())
    }

    /// A wait that ends at its deadline leaves its one place in the box, never a second: no end
    /// took it out. So does a wait woken at once by the wake an end left to the thread before the
    /// call. Fault seen failing: the thread put back into the box at each wake with no service
    /// point ended, two places for one wait, three with the wake left.
    #[test]
    fn a_tool_wait_takes_one_place_of_the_box() {
        let device = device(&DeviceOptions::default());
        let tools = &device.watch.shared.tools;
        assert_eq!(
            device.wait_service_point(NanoDuration::from_duration(SHORT)),
            Ok(false)
        );
        assert_eq!(tools.services.len(), 1, "one place at the deadline");
        // The end empties the box and wakes this thread, which no longer waits: the wake stays.
        device.end_service_point();
        assert!(tools.services.is_empty());
        assert_eq!(
            device.wait_service_point(NanoDuration::from_duration(SHORT)),
            Ok(false)
        );
        assert_eq!(tools.services.len(), 1, "one place after a wake left");
    }

    /// An end of a service point takes out of the box no more threads than it found there as it
    /// began: a thread put into the box as it empties it waits for the next end. Fault seen
    /// failing: the end empties the box until it finds it empty, and takes them all.
    #[test]
    fn an_end_takes_out_only_the_threads_it_found() -> Outcome {
        let device = Arc::new(device(&DeviceOptions::default()));
        let tools = &device.watch.shared.tools;
        let (holding, end) = end_held(
            &device,
            &tools.hold_in_wakes,
            &tools.held_in_wakes,
            "the end stops with an empty box found",
        );
        for _ in 0..2 {
            assert!(tools.services.push(thread::current()).is_ok());
        }
        drop(holding);
        end.join()?;
        assert_eq!(
            tools.services.len(),
            2,
            "the threads put in wait for the next end"
        );
        Ok(())
    }

    /// A wait of a service point that finds an end emptying the box, held there past the
    /// deadline of the wait, returns `false` at its deadline without a place in the box. Fault
    /// seen failing: the wait turns until the emptying is done, past its deadline.
    #[test]
    fn a_tool_wait_ends_at_its_deadline_during_an_emptying() -> Outcome {
        let device = Arc::new(device(&DeviceOptions::default()));
        let tools = &device.watch.shared.tools;
        let (holding, end) = end_held(
            &device,
            &tools.hold_in_wakes,
            &tools.held_in_wakes,
            "the end stops as it empties the box",
        );
        let tool = timed_on_own_thread(&device, |device| {
            device.wait_service_point(NanoDuration::from_duration(SHORT))
        });
        assert!(
            until(|| tool.is_finished()),
            "the wait ends with the emptying held"
        );
        let (result, took) = tool.join()?;
        assert_eq!(result, Ok(false));
        assert!(took >= SHORT, "{took:?} before its deadline");
        assert!(tools.services.is_empty(), "no place taken at the deadline");
        drop(holding);
        end.join()?;
        Ok(())
    }

    #[test]
    fn a_full_service_wait_box_refuses() -> Outcome {
        // The box full: refused at once, never the answer of a deadline passed, counted.
        let device = Arc::new(device_of_one_waiter());
        let tool = on_own_thread(&device, |device| {
            device.wait_service_point(TEST_DEVICE_WAIT)
        });
        assert!(until(|| !device.watch.shared.tools.services.is_empty()));
        let start = Instant::now();
        let refused = refusal(device.wait_service_point(TEST_DEVICE_WAIT));
        assert!(
            start.elapsed() < TEST_DEVICE_WAIT_LIMIT / 2,
            "refused at once"
        );
        let (code, text) = refused.ok_or("the full box refuses")?;
        assert_eq!(code, codes::TABLE_FULL);
        assert!(
            text.contains(crate::GpuWaitSettings::MAX_WAITERS_NAME),
            "{text}"
        );
        assert_eq!(device.service_waits_refused(), 1);
        // A read of a command waiting for a service point ends on that refusal, at once.
        let start = Instant::now();
        let ended =
            crate::commands::read::next_service_point(&device, start + TEST_DEVICE_WAIT_LIMIT);
        assert!(
            start.elapsed() < TEST_DEVICE_WAIT_LIMIT / 2,
            "the read ends at once"
        );
        assert_eq!(ended.map_err(|error| error.code()), Err(codes::TABLE_FULL));
        device.end_service_point();
        assert_eq!(tool.join()?, Ok(true));
        Ok(())
    }

    /// Whether the watcher published `point`'s value as the one it awaits on its native queue.
    fn publishes(device: &GpuDevice, point: TimelinePoint) -> bool {
        let queue = device.queues().native(point.role);
        device
            .watch
            .shared
            .awaited
            .get(widen(queue.0))
            .is_some_and(|awaited| awaited.load(Ordering::SeqCst) == point.value)
    }

    /// Three values submitted on the main queue and held by the card; the watcher in its wait
    /// for the highest, which it publishes. The three are submitted before one arm of the
    /// highest: an arm of each would let the watcher take a lower one first, and wait for it
    /// until a hang.
    fn three_held(device: &GpuDevice) -> [TimelinePoint; 3] {
        let main = device.queues().native(QueueRole::Main);
        let submit = || TimelinePoint {
            role: QueueRole::Main,
            value: reference(device).simulate_submission(main),
        };
        let points = [submit(), submit(), submit()];
        device.arm_submitted(main, points[2].value);
        let awaits_highest =
            until(|| reference(device).is_waiting() && publishes(device, points[2]));
        assert!(awaits_highest, "the watcher waits for the highest value");
        points
    }

    #[test]
    fn an_attach_below_the_awaited_value_wakes_at_its_value() -> Outcome {
        let scheduler = scheduler()?;
        let device = watched(&options(1, HANG_MS_HIGHEST), &scheduler)?;
        let [first, second, _] = three_held(&device);
        let sleeper = armed_sleeper(&device, first)?;
        // The arm wakes the wait: the watcher takes the first value, long before a hang.
        let takes_the_first = until(|| publishes(&device, first));
        assert!(takes_the_first, "the watcher waits for the value armed");
        reach(&device, first);
        assert!(
            sleeper.is_woken(),
            "the handle is woken at its value, before the second and before a hang"
        );
        assert!(!device.reached(second), "the second is not reached");
        sleeper.join()?;
        drop(device);
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn a_tool_wait_is_served_at_its_value() -> Outcome {
        let scheduler = scheduler()?;
        let device = watched(&options(2, HANG_MS_HIGHEST), &scheduler)?;
        let [first, _, held] = three_held(&device);
        // A wait of a tool for a lower value: served at its value, long before a hang.
        let tool = timed_on_own_thread(&device, move |device| {
            device.wait_until(first, TEST_DEVICE_WAIT)
        });
        assert!(until(|| admitted(&device) == 1), "the wait is admitted");
        reach(&device, first);
        let (result, took) = tool.join()?;
        assert_eq!(result, Ok(()));
        assert!(
            took < TEST_DEVICE_WAIT_LIMIT,
            "served at its value: {took:?}"
        );
        assert!(
            until(|| admitted(&device) == 0),
            "its place is given back at its value"
        );
        // A wait of a tool of a short delay, for the value the watcher awaits again, which the
        // card holds: its place is given back at its deadline, never at the watcher's hang.
        let awaits_the_highest =
            until(|| reference(&device).is_waiting() && publishes(&device, held));
        assert!(
            awaits_the_highest,
            "the watcher waits for the highest again"
        );
        assert_eq!(
            refusal(device.wait_until(held, NanoDuration::from_duration(SHORT)))
                .map(|(code, _)| code),
            Some(codes::WAIT_TIMED_OUT)
        );
        assert!(
            until(|| admitted(&device) == 0),
            "the place of the short wait is given back at its deadline"
        );
        drop(device);
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn an_attach_beyond_the_values_submitted_wakes_at_once() -> Outcome {
        let scheduler = scheduler()?;
        let device = watched(&options(1, HANG_MS_HIGHEST), &scheduler)?;
        // The watcher in its wait for a value the card holds, far from a hang.
        let held = submitted(&device);
        let awaits_it = until(|| reference(&device).is_waiting() && publishes(&device, held));
        assert!(awaits_it, "the watcher waits for the value submitted");
        // A value not submitted yet: the handle is woken at once, by the attach itself.
        let beyond = TimelinePoint {
            role: QueueRole::Main,
            value: held.value + 1,
        };
        let sleeper = armed_sleeper(&device, beyond)?;
        assert!(
            sleeper.is_woken(),
            "the handle is woken at once, before its value is even submitted"
        );
        assert!(device.watch.served(), "the watcher still watches");
        assert!(!device.reached(held), "the card still holds the value");
        sleeper.join()?;
        reach(&device, held);
        drop(device);
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn a_woken_watcher_keeps_its_hang_deadline() -> Outcome {
        let scheduler = scheduler()?;
        let device = watched(&options(1, HANG_MS_LOWEST), &scheduler)?;
        let hang = Duration::from_millis(u64::from(HANG_MS_LOWEST));
        // A value that never comes; the watcher woken again and again, and short waits of a tool
        // ending at their deadlines: the hang is said at its deadline all the same.
        let never = submitted(&device);
        assert!(
            until(|| reference(&device).is_waiting()),
            "the watcher waits"
        );
        let hangs = || device.watch.shared.hangs.load(Ordering::SeqCst);
        let start = Instant::now();
        while start.elapsed() < hang * 3 && hangs() == 0 {
            device.backend_ref().wake_wait();
            let _ = device.wait_until(never, NanoDuration::from_duration(TEST_PAUSE));
        }
        assert!(
            hangs() > 0,
            "the hang is said at its first deadline, the wakes notwithstanding"
        );
        // Said, the deadline set again: the watcher sleeps a whole deadline at each wait, never
        // turning without a sleep.
        let waits_before = device.watch.shared.waits.load(Ordering::SeqCst);
        thread::sleep(hang * 4);
        let waits = device.watch.shared.waits.load(Ordering::SeqCst) - waits_before;
        // At most one wait per deadline, and the turn that the last wake or tool left.
        assert!(waits <= 4 + 2, "{waits} waits in four deadlines");
        reach(&device, never);
        drop(device);
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn a_lower_hang_is_taken_by_a_watcher_in_its_wait() -> Outcome {
        let scheduler = scheduler()?;
        let device = watched(&options(1, HANG_MS_HIGHEST), &scheduler)?;
        let never = submitted(&device);
        assert!(
            until(|| reference(&device).is_waiting() && publishes(&device, never)),
            "the watcher waits for its longest deadline"
        );
        // Lowered while the watcher waits: the hang is said within a few short deadlines, not
        // at the end of the long one.
        let hangs = || device.watch.shared.hangs.load(Ordering::SeqCst);
        device.watch.set_hang_ms(HANG_MS_LOWEST);
        assert!(until(|| hangs() > 0), "the lower hang is taken at once");
        reach(&device, never);
        drop(device);
        scheduler.stop();
        Ok(())
    }

    /// A value submitted on the main queue and held, the watcher in its wait for it alone: the
    /// queue of copies, which the reference keeps apart, is not awaited.
    fn main_held_alone(device: &GpuDevice) -> TimelinePoint {
        let held = submitted(device);
        let copy = device.queues().native(QueueRole::Copy);
        assert_ne!(copy, device.queues().native(QueueRole::Main));
        let awaits_main_alone = until(|| {
            reference(device).is_waiting()
                && publishes(device, held)
                && device
                    .watch
                    .shared
                    .awaited
                    .get(widen(copy.0))
                    .is_some_and(|awaited| awaited.load(Ordering::SeqCst) == u64::MAX)
        });
        assert!(awaits_main_alone, "the watcher awaits the main queue alone");
        held
    }

    #[test]
    fn a_submission_on_a_queue_not_awaited_is_watched_at_once() -> Outcome {
        let scheduler = scheduler()?;
        let device = watched(&options(1, HANG_MS_HIGHEST), &scheduler)?;
        let held = main_held_alone(&device);
        // A submission on the queue of copies, held too: the watcher takes it long before a
        // hang.
        let copy = device.queues().native(QueueRole::Copy);
        let point = TimelinePoint {
            role: QueueRole::Copy,
            value: reference(&device).simulate_submission(copy),
        };
        device.arm_submitted(copy, point.value);
        assert!(
            until(|| publishes(&device, point)),
            "the watcher awaits the queue of copies, before a hang"
        );
        reach(&device, held);
        reference(&device).simulate_progress(copy, point.value);
        drop(device);
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn a_service_armed_on_a_queue_not_awaited_is_asked_once_reached() -> Outcome {
        let scheduler = scheduler()?;
        let device = watched(&options(1, HANG_MS_HIGHEST), &scheduler)?;
        let held = main_held_alone(&device);
        // A value of the queue of copies that a retirement waits for, written as submitted
        // without a wake: only the service point that arms it tells the watcher.
        let copy = device.queues().native(QueueRole::Copy);
        let value = reference(&device).simulate_submission(copy);
        let shared = &device.watch.shared;
        let service = shared
            .service
            .get(widen(copy.0))
            .ok_or("a queue of copies")?;
        shared
            .submitted
            .get(widen(copy.0))
            .ok_or("a queue of copies")?
            .fetch_max(value, Ordering::SeqCst);
        assert!(device.arm_service_on_submitted(), "a value armed");
        assert_eq!(service.load(Ordering::SeqCst), value);
        // The queue of copies let go: the service is asked, its value taken, before a hang.
        reference(&device).simulate_progress(copy, value);
        assert!(
            until(|| service.load(Ordering::SeqCst) == 0),
            "the service is asked once the value is reached, before a hang"
        );
        reach(&device, held);
        drop(device);
        scheduler.stop();
        Ok(())
    }

    #[test]
    fn a_queue_out_of_the_reading_counts_as_reached() {
        let completed = [3, 5];
        assert_eq!(reached_of(&completed, queue_at(1)), 5, "a queue read");
        // A wait on it is woken without cause, never left waiting.
        assert_eq!(reached_of(&completed, queue_at(completed.len())), u64::MAX);
    }

    #[test]
    fn a_value_armed_after_the_look_is_seen_after_the_publication() -> Outcome {
        let device = device_of_one_waiter();
        let shared = &device.watch.shared;
        let backend = device.backend_ref();
        let (main, copy) = (
            device.queues().native(QueueRole::Main),
            device.queues().native(QueueRole::Copy),
        );
        let held = submitted(&device);
        let mut armed = Vec::with_capacity(shared.submitted.len());
        let mut completed = vec![0; shared.submitted.len()];
        // A look of the watcher: what it awaits, and what the card reached.
        let look = |armed: &mut Vec<NativeWait>, completed: &mut [u64]| {
            read_card(backend, completed);
            collect(shared, (&[], &[]), armed, completed)
        };
        look(&mut armed, &mut completed);
        assert_eq!(
            armed,
            [NativeWait {
                queue: main,
                value: held.value
            }]
        );
        assert!(!shared.armed_unawaited(&armed, &completed), "nothing else");
        // A submission on the queue of copies, armed after the watcher looked.
        let value = reference(&device).simulate_submission(copy);
        device.arm_submitted(copy, value);
        assert!(shared.armed_unawaited(&armed, &completed));
        look(&mut armed, &mut completed);
        assert!(
            !shared.armed_unawaited(&armed, &completed),
            "awaited already"
        );
        // Reached, it is nothing to take.
        reference(&device).simulate_progress(copy, value);
        look(&mut armed, &mut completed);
        assert!(!shared.armed_unawaited(&armed, &completed));
        // A value armed for the service after the look, reached before the publication: its
        // request is still to make.
        let value = reference(&device).simulate_submission(copy);
        device.arm_submitted(copy, value);
        let service = shared
            .service
            .get(widen(copy.0))
            .ok_or("a queue of copies")?;
        service.store(value, Ordering::SeqCst);
        reference(&device).simulate_progress(copy, value);
        assert!(
            shared.armed_unawaited(&armed, &completed),
            "a service armed and reached since the look"
        );
        // The next look asks it, once.
        assert!(look(&mut armed, &mut completed), "the service asked");
        assert!(!shared.armed_unawaited(&armed, &completed));
        // A value submitted and reached before the look, armed for the service after it by a
        // service point that read the card before: its request is still to make.
        let value = reference(&device).simulate_submission(copy);
        device.arm_submitted(copy, value);
        reference(&device).simulate_progress(copy, value);
        look(&mut armed, &mut completed);
        service.store(value, Ordering::SeqCst);
        assert!(
            shared.armed_unawaited(&armed, &completed),
            "a service armed since the look on a value reached before it"
        );
        assert!(look(&mut armed, &mut completed), "the service asked");
        // A queue not awaited, nothing submitted on it since the look: nothing found, no turn
        // more, and the realization read once per queue at the turn, never by the look.
        let (counted, calls) =
            device_counting_completed(&options(1, GpuWatchSettings::HANG_MS_DEFAULT));
        let shared = &counted.watch.shared;
        let queues = shared.submitted.len();
        let held = submitted(&counted);
        let mut armed = Vec::with_capacity(queues);
        let mut completed = vec![0; queues];
        let before = calls.load(Ordering::SeqCst);
        read_card(counted.backend_ref(), &mut completed);
        collect(shared, (&[], &[]), &mut armed, &completed);
        assert_eq!(armed.len(), 1, "the main queue alone, at {}", held.value);
        assert!(!shared.armed_unawaited(&armed, &completed), "nothing found");
        assert_eq!(
            calls.load(Ordering::SeqCst) - before,
            t3dd_base::saturated_u32(queues),
            "once per queue and per turn"
        );
        Ok(())
    }

    /// A device without a watcher whose boxes of the waits hold one thread.
    fn device_of_one_waiter() -> GpuDevice {
        device(&options(1, GpuWatchSettings::HANG_MS_DEFAULT))
    }

    /// Fixed (test): the delay of an epoch of an image in the tests of the deadline of service.
    const STALL_MS: u32 = 50;
    /// Fixed (test): the delay of the test of the images, short so that its service points come
    /// within a fraction of a second.
    const IMAGE_STALL_MS: u32 = 20;
    /// Fixed (test): the service points the images of the test bring before they stop.
    const IMAGE_SERVICE_POINTS: u64 = 8;
    /// Fixed (test): how many delays of the test of the images the watcher stays quiet after
    /// them (`REST`).
    const REST_STALLS: u64 = 10;
    /// Fixed (test): how long the watcher stays quiet after the images, nothing due, before the
    /// test reads its trace: `REST_STALLS` delays of the test, in which a fault that keeps setting
    /// the deadline at rest steps again.
    const REST: Duration = Duration::from_millis(IMAGE_STALL_MS as u64 * REST_STALLS);
    /// Fixed (test): the time between two images.
    const IMAGE_STEP: Duration = Duration::from_millis(2);
    /// Fixed (test): a turn of the watcher on a loaded machine, which a test lets pass before it
    /// holds the watcher.
    const TURN: Duration = Duration::from_millis(25);
    /// Fixed (test): how late after its deadline a service point may come on a machine loaded by
    /// the whole suite. Far under `gpu.watch.hang_ms` by default, two seconds, the delay after
    /// which a watcher waiting for a value turns anyway: a service point that comes by that way,
    /// not at its deadline, lies past the bound (`late_bound`).
    const LATE: Duration = Duration::from_millis(500);

    /// The latest a service point asked `STALL_MS` ahead may come, `LATE` past its deadline:
    /// checked under half the delay of a hang by default, so that a service point brought by the
    /// deadline of a hang instead of its own still fails.
    fn late_bound() -> Duration {
        let latest = Duration::from_millis(u64::from(STALL_MS)) + LATE;
        let hang = Duration::from_millis(u64::from(GpuWatchSettings::HANG_MS_DEFAULT));
        assert!(latest < hang / 2, "the bound {latest:?} lies near a hang");
        latest
    }

    /// Options whose delay of an epoch of an image is `stall_ms`.
    fn stall_options(stall_ms: u32) -> DeviceOptions {
        let mut options = DeviceOptions::default();
        options.watch.epoch.stall_ms = stall_ms;
        options
    }

    /// `a_held_epoch_wakes_the_service_at_its_deadline` (`010-carte-graphique/amendements/026-ce-que-le-second-temps-de-metal-l1-attend-encore-instant.md` line 2):
    /// a device of the reference with its watcher, an epoch held for 5 ms under a delay of 50 ms,
    /// no other service point asked: the watcher asks one no sooner than 45 ms later, at most
    /// `LATE` past 50 ms on a loaded machine, and that service point says the epoch. Fault seen
    /// failing: the deadline never counted by the watcher, no service point follows.
    #[test]
    fn a_held_epoch_wakes_the_service_at_its_deadline() -> Outcome {
        let scheduler = scheduler()?;
        let device = watched(&stall_options(STALL_MS), &scheduler)?;
        let asks = device.watch.service_asks();
        let began = Instant::now();
        reference(&device).hold_epochs(Some(EpochHold {
            epoch: 7,
            held: NanoDuration::from_duration(Duration::from_millis(5)),
            open_batches: 1,
            open_background: 0,
        }));
        assert_eq!(device.serve_objects().epoch_stalled, None);
        assert!(
            until(|| device.watch.service_asks() > asks),
            "no service point followed"
        );
        let after = began.elapsed();
        let earliest = Duration::from_millis(u64::from(STALL_MS) - 5);
        let latest = late_bound();
        assert!(
            (earliest..=latest).contains(&after),
            "the service point came {after:?} after the hold"
        );
        assert_eq!(
            device.serve_objects().epoch_stalled.map(|hold| hold.epoch),
            Some(7)
        );
        drop(device);
        scheduler.stop();
        Ok(())
    }

    /// A deadline of service asked between the watcher's read of it and its sleep, the watcher
    /// not idle yet, so not nudged, is served at its time: the watcher reads it again once it says
    /// itself idle. Fault seen failing: the watcher asleep without a deadline, no service point.
    #[test]
    fn a_deadline_asked_as_the_watcher_goes_idle_is_served() -> Outcome {
        let scheduler = scheduler()?;
        let device = watched(&DeviceOptions::default(), &scheduler)?;
        let shared = &device.watch.shared;
        let holding = Lift::holding(&shared.hold_before_idle);
        // A service at once: the watcher serves it, then stops before it goes idle, nothing due.
        device
            .watch
            .ask_service_at(Instant::now(), device.backend_ref());
        assert!(
            until(|| shared.held_before_idle.load(Ordering::SeqCst)),
            "the watcher stops before it goes idle"
        );
        assert!(!device.watch.service_due_set(), "nothing due at the hold");
        let asks = device.watch.service_asks();
        device.watch.ask_service_at(
            Instant::now() + Duration::from_millis(u64::from(STALL_MS)),
            device.backend_ref(),
        );
        drop(holding);
        assert!(
            until(|| device.watch.service_asks() > asks),
            "the deadline asked as the watcher went idle is served"
        );
        drop(device);
        scheduler.stop();
        Ok(())
    }

    /// A deadline of service asked while a wait is armed, between the watcher's read of it and its
    /// publication, by a caller that reads the deadline published the turn before (one passed and
    /// served, not later than the one asked) so does not wake the watcher, is served at its time:
    /// the watcher reads it again after its publication. Fault seen failing: no reading again, the
    /// watcher waits until its deadline of a hang, the service point comes late.
    #[test]
    fn a_deadline_asked_as_the_watcher_publishes_is_served() -> Outcome {
        let scheduler = scheduler()?;
        let device = watched(&stall_options(STALL_MS), &scheduler)?;
        let shared = &device.watch.shared;
        // A value never reached: a wait stays armed.
        let never = submitted(&device);
        let asks = device.watch.service_asks();
        // A first deadline, published, then served after the hold is set: the turn that serves it
        // stops before it publishes its deadline of a hang.
        let first = Instant::now() + TURN * 4;
        device.watch.ask_service_at(first, device.backend_ref());
        let published = shared.since_origin(first);
        assert!(
            until(|| shared.awaited_until.load(Ordering::SeqCst) == published),
            "the first deadline is published"
        );
        // A turn left by the wake of the ask passes first.
        thread::sleep(TURN);
        let holding = Lift::holding(&shared.hold_before_publish);
        assert!(
            until(|| shared.held_before_publish.load(Ordering::SeqCst)),
            "the watcher stops before it publishes"
        );
        assert_eq!(
            device.watch.service_asks(),
            asks + 1,
            "the hold is at the turn that served the first deadline"
        );
        let asked = Instant::now();
        let second = asked + Duration::from_millis(u64::from(STALL_MS));
        assert!(
            shared.since_origin(second) > shared.awaited_until.load(Ordering::SeqCst),
            "the deadline published before is not later: the ask wakes nothing"
        );
        device.watch.ask_service_at(second, device.backend_ref());
        drop(holding);
        assert!(
            until(|| device.watch.service_asks() > asks + 1),
            "the second deadline is served"
        );
        let after = asked.elapsed();
        let latest = late_bound();
        assert!(
            after <= latest,
            "the service point came {after:?} after the ask"
        );
        reach(&device, never);
        drop(device);
        scheduler.stop();
        Ok(())
    }

    /// `images_bring_a_service_point_every_stall_delay` (`010-carte-graphique/amendements/026-ce-que-le-second-temps-de-metal-l1-attend-encore-instant.md` line 2
    /// (e)): the reference and its watcher, `gpu.epoch.stall_ms` at 20, a deadline of a minute set
    /// first; images submitted and reached, without a destruction, until they brought 8 service
    /// points, then none; each image is reached once the watcher took a turn that began after its
    /// value was armed and waited, a turn without an image new to it between images. The rule is
    /// checked on the trace of the watcher's own instants, not on a count in a window of the
    /// test's clock, so a loaded machine only makes the test longer:
    /// - each deadline an image brings lies `stall_ms` ahead of the turn that saw it, and is never
    ///   brought again before it is served; the turns of the watcher follow one another on its one
    ///   thread, so a deadline is brought no sooner than the service point before it, and served
    ///   no sooner than `stall_ms` later (so at most one service point per `stall_ms`);
    /// - each deadline is brought by a turn that could see an image new to it, and an image
    ///   answers for one deadline only: each deadline, in the order of the trace, takes the oldest
    ///   image not taken yet whose reach began before the deadline was brought and ended after the
    ///   turn before began (each image is new to one turn only, so a right watcher always finds
    ///   one); so no deadline on a turn without an image, and one service point alone after the
    ///   last image;
    /// - after a service point, the first turn certain to see an image passed since brings the
    ///   next deadline: the first that begins once that image was reached (so one service point
    ///   per `stall_ms` and an image, not one every few turns);
    /// - no deadline is served before its time, and no wait of the watcher is asked past the
    ///   deadline set (so a service point comes at its deadline, not at the end of a longer wait);
    /// - the last image is followed by a service point, then the watcher sleeps without a deadline
    ///   and stays quiet.
    ///
    /// Faults seen failing: the watcher sets nothing, no service point; it sets a deadline only
    /// when none is set, no service point under the deadline of a minute; it brings the deadline
    /// again at every turn that sees an image, none served while images pass; it brings it at
    /// every turn, images or not, never quiet after them; it brings it twice the delay ahead; it
    /// brings it at one turn with an image out of two; it misses the image of one turn that sees
    /// one out of two; it sleeps a second, idle, with a deadline set; it brings a deadline at the
    /// turn after each service point, image or not; it brings one deadline more, once, at the turn
    /// that serves the last.
    #[test]
    fn images_bring_a_service_point_every_stall_delay() -> Outcome {
        let scheduler = scheduler()?;
        let device = watched(&stall_options(IMAGE_STALL_MS), &scheduler)?;
        let shared = &device.watch.shared;
        let trace = &shared.service_trace;
        let stall = NanoDuration::from_millis(u64::from(IMAGE_STALL_MS)).0;
        device.watch.ask_service_at(
            Instant::now() + Duration::from_secs(60),
            device.backend_ref(),
        );
        let asks = device.watch.service_asks();
        let began = Instant::now();
        // Each image as the test reaches it: when the reach begins and when it ended.
        let mut reaches: Vec<(u64, u64)> = Vec::new();
        // Images pass until they brought their service points, however slow the machine.
        let last_reach = loop {
            let point = submitted(&device);
            // The watcher takes a turn that begins after the value is armed and waits before it is
            // reached: a turn that reads the card between the two, so sees no image new to it,
            // where no deadline may be brought.
            let armed = shared.since_origin(Instant::now());
            assert!(
                until(|| {
                    let mut steps = (0..trace.taken())
                        .filter_map(|index| trace.step(index))
                        .skip_while(|[kind, now, _]| *kind != SERVICE_TURN || *now <= armed);
                    steps.next().is_some() && steps.any(|[kind, ..]| kind == SERVICE_WAIT)
                }),
                "the watcher never took a turn for the value armed"
            );
            let reach_began = shared.since_origin(Instant::now());
            reach(&device, point);
            reaches.push((reach_began, shared.since_origin(Instant::now())));
            let served = device.watch.service_asks() - asks;
            if served >= IMAGE_SERVICE_POINTS {
                break reach_began;
            }
            assert!(
                began.elapsed() < TEST_DEVICE_WAIT_LIMIT,
                "{served} service points while images passed for {TEST_DEVICE_WAIT_LIMIT:?}"
            );
            thread::sleep(IMAGE_STEP);
        };
        // Then the watcher serves what is due and stays quiet for `REST`: its last service point
        // after the last image, then asleep without a deadline, nothing armed nor due.
        let rest = NanoDuration::from_duration(REST).0;
        let last_service = || {
            (0..trace.taken())
                .rev()
                .filter_map(|index| trace.step(index))
                .find(|[kind, ..]| *kind == SERVICE_SERVED)
        };
        assert!(
            trace.taken() <= SERVICE_TRACE_STEPS,
            "{} steps, past those the trace keeps",
            trace.taken()
        );
        assert!(
            until(|| {
                let taken = trace.taken();
                let last = taken.checked_sub(1).and_then(|index| trace.step(index));
                shared.idle.load(Ordering::SeqCst)
                    && !device.watch.service_due_set()
                    && last_service().is_some_and(|[_, now, _]| now > last_reach)
                    && last.is_some_and(|[kind, now, at]| {
                        kind == SERVICE_WAIT
                            && at == u64::MAX
                            && shared.since_origin(Instant::now()) >= now.saturating_add(rest)
                    })
                    && trace.taken() == taken
            }),
            "no service point followed the last image, or the watcher never stayed quiet ({} steps \
             traced, {SERVICE_TRACE_STEPS} kept)",
            trace.taken()
        );
        let taken = trace.taken();
        let steps: Vec<[u64; 3]> = (0..taken).filter_map(|index| trace.step(index)).collect();
        assert_eq!(
            steps.len(),
            taken,
            "the trace lost steps past the {SERVICE_TRACE_STEPS} kept"
        );
        let began = shared.since_origin(began);
        let mut set: Option<u64> = None;
        // The starts of the turn before and of the current turn.
        let mut turns = (0, 0);
        // The first image no deadline took yet.
        let mut free = 0;
        for (index, &[kind, now, at]) in steps.iter().enumerate() {
            match kind {
                SERVICE_SET => {
                    assert_eq!(set, None, "step {index}: brought again before its service");
                    assert_eq!(at, now + stall, "step {index}: not `stall_ms` ahead");
                    assert!(now >= began, "step {index}: brought before the images");
                    let matched = reaches
                        .iter()
                        .skip(free)
                        .position(|&(reach_began, ended)| reach_began < now && ended > turns.0);
                    let Some(position) = matched else {
                        panic!("step {index}: brought by a turn that saw no image new to it");
                    };
                    free += position + 1;
                    set = Some(at);
                }
                SERVICE_SERVED => {
                    assert_eq!(set, Some(at), "step {index}: not the deadline brought");
                    assert!(now >= at, "step {index}: served before its deadline");
                    set = None;
                }
                SERVICE_WAIT => assert!(
                    set.is_none_or(|due| at <= due.max(now)),
                    "step {index}: a wait until {at} past the deadline {set:?}"
                ),
                SERVICE_TURN => turns = (turns.1, now),
                _ => panic!("step {index}: a step of kind {kind}"),
            }
        }
        // After each service point, the first image whose reach began after it was not seen by
        // the turn that served. The first turn that begins once that reach ended reads the card
        // after it, so it sees an image (that one, unless a turn before saw it) and brings the
        // next deadline if none was brought since: before the next turn begins, or the trace ends.
        let is_turn = |step: &[u64; 3]| step[0] == SERVICE_TURN;
        for (index, [_, served, _]) in steps
            .iter()
            .enumerate()
            .filter(|(_, [kind, ..])| *kind == SERVICE_SERVED)
        {
            let Some(&(_, seen)) = reaches.iter().find(|(reach_began, _)| reach_began > served)
            else {
                continue;
            };
            let after = &steps[index + 1..];
            let window = match after
                .iter()
                .position(|step| is_turn(step) && step[1] > seen)
            {
                Some(turn) => {
                    let rest = &after[turn + 1..];
                    &after[..turn + 1 + rest.iter().position(is_turn).unwrap_or(rest.len())]
                }
                None => after,
            };
            assert!(
                window.iter().any(|[kind, ..]| *kind == SERVICE_SET),
                "step {index}: no deadline brought by the first turn that saw the image after it"
            );
        }
        drop(device);
        scheduler.stop();
        Ok(())
    }

    /// `presents_alone_give_their_reserves_back` (`010-carte-graphique/amendements/027-la-surface-et-la-premiere-fenetre-de-metal-l1-coupure.md` line 3):
    /// presents without an image nor a service asked by the caller, the background reservoir of
    /// the family at 1 (`gpu.pools.background` and `gpu.pools.max_growth_factor` at 1), the card
    /// held; each present arms the service on its own value, never asked before the card reached
    /// it, then asked once it did, and the test plays the service point it asks, as the module
    /// does: every reserve is back once the card is at the last value, and the count of the
    /// service points of the watcher (`service_points`) rose by one at most per present. Fault
    /// seen failing: the arming taken off (`arm_service_at` not called by the present), no service
    /// is armed nor asked, the reserve of the last present is never given back.
    #[test]
    fn presents_alone_give_their_reserves_back() -> Outcome {
        use crate::surface::tests::{acquired, output, presented, surface};

        /// Fixed (test): the presents of the test.
        const PRESENTS: u64 = 8;
        let scheduler = scheduler()?;
        let mut options = options(1, HANG_MS_HIGHEST);
        options.tapes.pools.background = 1;
        options.tapes.pools.max_growth_factor = 1;
        let device = watched(&options, &scheduler)?;
        let target = output(&device, 7);
        let mut presenting = surface(&device);
        let main = device.queues().native(QueueRole::Main);
        let service = device
            .watch
            .shared
            .service
            .get(widen(main.0))
            .ok_or("the main queue")?;
        let before = device.count_service_points();
        reference(&device).hold_queue(main, true);
        for frame in 0..PRESENTS {
            let image = acquired(&mut presenting, &device);
            let value = presented(&mut presenting, &device, frame, target, image)
                .point
                .value;
            assert_eq!(
                service.load(Ordering::SeqCst),
                value,
                "the service armed on the present {frame}, not asked before the card"
            );
            assert!(
                reference(&device).background_reserves_held() > 0,
                "the reserve of the present {frame} waits for its value"
            );
            reference(&device).simulate_progress(main, value);
            assert!(
                until(|| service.load(Ordering::SeqCst) == 0),
                "the service asked once the card reached the present {frame}"
            );
            // The service point the watcher asked, played as the module plays it.
            crate::submit::tests::service_point(&device);
            assert_eq!(
                service.load(Ordering::SeqCst),
                0,
                "no second service armed for the present {frame}"
            );
        }
        assert_eq!(
            reference(&device).background_reserves_held(),
            0,
            "every reserve back once the card is at the last value"
        );
        let at_end = device.count_background_reserves();
        assert_eq!(
            at_end.free, at_end.places,
            "the readers say every reserve back: {at_end:?}"
        );
        let points = device.count_service_points() - before;
        assert!(
            points <= PRESENTS,
            "{points} service points for {PRESENTS} presents"
        );
        reference(&device).hold_queue(main, false);
        drop(presenting);
        drop(device);
        scheduler.stop();
        Ok(())
    }
}
