//! The thread that watches the counters of a device (§3.11): one per device opened by the
//! module, asleep in the system until a value armed is reached, and asleep without a deadline
//! when nothing is in flight. Once a value is reached, it asks the service of the module when a
//! service point armed it, and wakes each handle `arm_wake` armed on it. It is the one part of
//! the device that calls the realization from another thread: the device stops it, and waits
//! for its end, before the realization drops.
//!
//! **The closing.** The stop of the module gives the watcher the last share of the device: the
//! watcher closes it on its own thread (the realization waits there for the work in flight, at
//! most `gpu.device.close_wait_ms`), then ends, its share of the realization given back last.
//! On the watcher's own thread, the part that watches never waits for its own end.
//!
//! **The cut.** The stop never waits for the deadline of a hang: it takes a share of the
//! realization before it gives the device, sets the stop, cuts the wait of the watcher
//! (`SubmitBackend::cut_wait`), lets its share go, then says it to the watcher, which waits for
//! that word before it closes the device, so that its own share stays the last. The part that
//! watches holds a share of the realization from the start of the watcher: dropped on another
//! thread than the watcher's, it cuts through it, and lets it go after the end of the watcher.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering, fence};
use std::sync::{Arc, OnceLock};
use std::thread::{self, Thread};

use t3dd_base::NanoDuration;
use t3dd_collections::BoundedQueue;
use t3dd_frame::conductor::WakeHandle;
use t3dd_module::ServiceRequester;
use t3dd_tasks::{
    CoreOccupancy, DedicatedContext, DedicatedRole, DedicatedSpec, DedicatedThread, TaskError,
};
use t3dd_topology::ThreadClass;

use crate::backend::DeviceBackend;
use crate::backend::objects::{NativeQueue, NativeWait};
use crate::backend::submit::WaitOutcome;
use crate::device::GpuDevice;
use crate::queue::timeline::TimelinePoint;
use crate::retire::widen;
use crate::system::GpuSystem;

/// Fixed (format): the name of the thread that watches a device, `t3dd-gpu-watch-<n>`.
const WATCH_THREAD: &str = "t3dd-gpu-watch";

/// Fixed (format): the nanoseconds of a millisecond, the unit of `gpu.watch.hang_ms`.
const NANOS_PER_MS: u64 = 1_000_000;

/// A handle armed by `arm_wake`: woken once its value is reached on its queue.
struct WakeArm {
    wait: NativeWait,
    wake: WakeHandle,
}

/// What the device and its watcher share: atomics and a box, no lock.
struct WatchShared {
    /// Per native queue, the highest value submitted on it through the layer: what the watcher
    /// waits for, so that nothing in flight is left unwatched.
    submitted: Box<[AtomicU64]>,
    /// Per native queue, the value whose reach asks the service of the module; 0 for none.
    service: Box<[AtomicU64]>,
    /// The handles armed that the watcher has not taken yet.
    wakes: BoundedQueue<WakeArm>,
    /// `gpu.watch.hang_ms`: how long one wait of the watcher lasts at most.
    hang_ms: AtomicU32,
    /// The watcher sleeps without a deadline: an arm wakes it.
    idle: AtomicBool,
    /// The watcher was started.
    started: AtomicBool,
    /// The device drops: the watcher ends at its next return.
    stop: AtomicBool,
    /// The watcher ended, its share of the realization given back.
    done: AtomicBool,
    /// The watcher's thread, set as its body starts.
    watcher: OnceLock<Thread>,
    /// The thread that drops the device and waits for the end of the watcher.
    closer: OnceLock<Thread>,
    /// The last share of the device and its system, given by the stop of the module for the
    /// watcher to close: one place.
    closing: BoundedQueue<Closing>,
    /// The stop let its share of the realization go, after it cut the wait: the watcher closes
    /// the device it was given only then.
    let_go: AtomicBool,
    /// For the tests: how long the stop pauses between its cut and the letting go of its share
    /// of the realization, in milliseconds.
    #[cfg(test)]
    pause_after_cut: AtomicU64,
}

/// A device given to its watcher to close, and the system that made it: dropped in this order,
/// the device first.
struct Closing {
    device: Arc<GpuDevice>,
    system: GpuSystem,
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

    /// Whether a watcher serves the arms: started, and not ended. A watcher whose body has not
    /// run yet serves them: it reads the box before it first sleeps.
    fn served(&self) -> bool {
        self.started.load(Ordering::SeqCst) && !self.done.load(Ordering::SeqCst)
    }

    /// Whether the current thread is the watcher, whose identity its body notes as it starts.
    fn on_watcher(&self) -> bool {
        self.watcher
            .get()
            .is_some_and(|watcher| watcher.id() == thread::current().id())
    }

    /// Closes the device the stop of the module gave, if one waits: on the watcher's thread, as
    /// it ends; or on the stop's, when the watcher ended before it took it. Its system, which
    /// whoever closes drops after the last share of the realization.
    fn close_given(&self) -> Option<GpuSystem> {
        let Closing { device, system } = self.closing.pop()?;
        // SeqCst: the watcher noted its thread before; the stop sets `let_go` before it reads
        // that thread to wake it, so one of the two sees the other. A wait of a few
        // instructions of the stop, off the image, on the watcher's thread.
        fence(Ordering::SeqCst);
        while !self.let_go.load(Ordering::SeqCst) {
            thread::park();
        }
        drop(device);
        Some(system)
    }

    /// For the tests: the pause of the stop between its cut and the letting go of its share.
    #[cfg(test)]
    fn pause_after_cut(&self) {
        let pause = self.pause_after_cut.load(Ordering::SeqCst);
        if pause > 0 {
            thread::sleep(core::time::Duration::from_millis(pause));
        }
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
}

impl DeviceWatch {
    /// The part of a device of `natives` native queues, whose box takes `wakes` handles armed
    /// at once, its watcher of class `class` waiting at most `hang_ms` each time. Everything is
    /// reserved here.
    pub(crate) fn new(natives: u32, wakes: NonZeroUsize, hang_ms: u32, class: ThreadClass) -> Self {
        let atomics = || {
            (0..natives)
                .map(|_| AtomicU64::new(0))
                .collect::<Box<[AtomicU64]>>()
        };
        Self {
            shared: Arc::new(WatchShared {
                submitted: atomics(),
                service: atomics(),
                wakes: BoundedQueue::new(wakes),
                hang_ms: AtomicU32::new(hang_ms),
                idle: AtomicBool::new(false),
                started: AtomicBool::new(false),
                stop: AtomicBool::new(false),
                done: AtomicBool::new(false),
                watcher: OnceLock::new(),
                closer: OnceLock::new(),
                closing: BoundedQueue::new(NonZeroUsize::MIN),
                let_go: AtomicBool::new(false),
                #[cfg(test)]
                pause_after_cut: AtomicU64::new(0),
            }),
            thread: OnceLock::new(),
            class,
            backend: OnceLock::new(),
        }
    }

    /// Takes a change of `gpu.watch.hang_ms`: the next wait of the watcher reads it.
    pub(crate) fn set_hang_ms(&self, hang_ms: u32) {
        // Relaxed: a value of a setting, read alone by the watcher.
        self.shared.hang_ms.store(hang_ms, Ordering::Relaxed);
    }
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

/// What ends the watcher, even by a panic: the device the stop gave closed first, then its share
/// of the realization given back, the last one, then the system of the device, then its end told
/// to the thread that waits for it.
struct Ending {
    backend: Option<Arc<dyn DeviceBackend>>,
    shared: Arc<WatchShared>,
}

impl Drop for Ending {
    fn drop(&mut self) {
        let system = self.shared.close_given();
        drop(self.backend.take());
        drop(system);
        self.shared.done.store(true, Ordering::SeqCst);
        // SeqCst: see the drop of `DeviceWatch`.
        fence(Ordering::SeqCst);
        if let Some(closer) = self.shared.closer.get() {
            closer.unpark();
        }
    }
}

impl GpuDevice {
    /// Starts the watcher of the device by `spawn` (the opener of the module, or a scheduler in
    /// the tests), as the dedicated thread `t3dd-gpu-watch-<index>`, of role `Service` and of the
    /// class `gpu.watch.thread_class`, asleep most of the time. Once only; a second call does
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
            name: WATCH_THREAD,
            role: DedicatedRole::Service,
            class: Some(self.watch.class),
            stack_bytes: None,
            occupancy: CoreOccupancy::Sleeping,
        };
        let shared = Arc::clone(&self.watch.shared);
        let backend = Arc::clone(&self.backend);
        let requester = self.objects.requester.clone();
        let capacity = self.watch.shared.wakes.capacity();
        let thread = spawn(
            spec,
            index,
            Box::new(move |_: &DedicatedContext| {
                watch(shared, backend, requester.as_ref(), capacity);
            }),
        )?;
        // Never taken: checked above, and only the module starts it, once.
        let _ = self.watch.thread.set(thread);
        let _ = self.watch.backend.set(Arc::clone(&self.backend));
        self.watch.shared.started.store(true, Ordering::SeqCst);
        Ok(())
    }

    /// Gives the last share of the device and `system`, which made it, to its watcher, which
    /// closes the device on its own thread, drops the system after it, then ends: what the stop
    /// of the module calls, so that the wait of the closing never holds the node of the stop. The
    /// stop sets the stop, cuts the wait of the watcher through a share of the realization taken
    /// before, lets that share go, then says it to the watcher. A device whose watcher does not
    /// serve closes here, its system after it. Off the frame.
    pub(crate) fn close_on_watcher(self: Arc<Self>, system: GpuSystem) {
        let shared = Arc::clone(&self.watch.shared);
        let Some(thread) = self.watch.thread.get().filter(|_| shared.served()) else {
            drop(self);
            return drop(system);
        };
        thread.request_stop();
        // Taken before the device is given: the watcher may close it at once.
        let part = Arc::clone(&self.backend);
        let closing = Closing {
            device: self,
            system,
        };
        if let Err(Closing { device, system }) = shared.closing.push(closing) {
            // One place, and the stop gives the device once: never.
            drop(part);
            drop(device);
            return drop(system);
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
            drop(shared.close_given());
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

    /// Wakes `wake` once the GPU reached `point`: at once when it is reached already, or when
    /// the device has no watcher (a wake without cause, which every wait of the conductor
    /// admits), or when the box of the arms is full; otherwise by the watcher, once. No lock,
    /// no allocation: a load of the counter, a push, a load.
    pub fn arm_wake(&self, point: TimelinePoint, wake: &WakeHandle) {
        if self.reached(point) || !self.watch.shared.served() {
            wake.wake();
            return;
        }
        let arm = WakeArm {
            wait: NativeWait {
                queue: self.queues().native(point.role),
                value: point.value,
            },
            wake: wake.clone(),
        };
        if let Err(arm) = self.watch.shared.wakes.push(arm) {
            arm.wake.wake();
            return;
        }
        fence(Ordering::SeqCst);
        self.watch.shared.nudge();
    }

    /// Arms `value`, submitted on `queue` by an image or a deposit: the watcher watches it.
    /// On the path of an image: one atomic maximum, one load, and a wake of the watcher only
    /// when it sleeps without a deadline.
    pub(crate) fn arm_submitted(&self, queue: NativeQueue, value: u64) {
        let Some(submitted) = self.watch.shared.submitted.get(widen(queue.0)) else {
            return;
        };
        submitted.fetch_max(value, Ordering::SeqCst);
        self.watch.shared.nudge();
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
    /// comes when the card moves, and never in a loop before. Returns whether a value was armed:
    /// none when the card reached every value submitted. Off the frame.
    pub(crate) fn arm_service_on_submitted(&self) -> bool {
        let shared = &self.watch.shared;
        let mut armed = false;
        for (queue, (submitted, service)) in
            shared.submitted.iter().zip(&shared.service).enumerate()
        {
            let value = submitted.load(Ordering::SeqCst);
            let queue = NativeQueue(u32::try_from(queue).unwrap_or(u32::MAX));
            if value > self.backend_ref().completed(queue) {
                service.fetch_max(value, Ordering::SeqCst);
                armed = true;
            }
        }
        if armed {
            shared.nudge();
        }
        armed
    }
}

/// The body of the watcher, until the device drops.
fn watch(
    shared: Arc<WatchShared>,
    backend: Arc<dyn DeviceBackend>,
    requester: Option<&ServiceRequester>,
    capacity: usize,
) {
    let ending = Ending {
        backend: Some(backend),
        shared,
    };
    let Some(backend) = ending.backend.as_deref() else {
        return;
    };
    let shared = &*ending.shared;
    // Never taken: the body runs once.
    let _ = shared.watcher.set(thread::current());
    let mut wakes: Vec<WakeArm> = Vec::with_capacity(capacity);
    let mut armed: Vec<NativeWait> = Vec::with_capacity(shared.submitted.len());
    while !shared.stop.load(Ordering::SeqCst) {
        while wakes.len() < capacity {
            let Some(arm) = shared.wakes.pop() else {
                break;
            };
            wakes.push(arm);
        }
        wakes.retain(|arm| {
            let reached = backend.completed(arm.wait.queue) >= arm.wait.value;
            if reached {
                arm.wake.wake();
            }
            !reached
        });
        if collect(shared, backend, &wakes, &mut armed)
            && let Some(requester) = requester
        {
            requester.request();
        }
        if armed.is_empty() {
            shared.idle.store(true, Ordering::SeqCst);
            if !anything_armed(shared, backend) {
                thread::park();
            }
            shared.idle.store(false, Ordering::SeqCst);
            continue;
        }
        // Relaxed: a value of a setting, read alone.
        let hang = u64::from(shared.hang_ms.load(Ordering::Relaxed));
        let timeout = NanoDuration(hang.saturating_mul(NANOS_PER_MS));
        // A deadline passed is a hang, which the diagnosis of the device reads (§3.21): the
        // watcher looks again, and waits again. A cut follows the stop and is final: the
        // watcher ends.
        match backend.wait_any(&armed, timeout) {
            WaitOutcome::Lost => {
                lost(shared, &mut wakes, requester);
                return;
            }
            WaitOutcome::Cut => return,
            WaitOutcome::Reached | WaitOutcome::TimedOut => {}
        }
    }
}

/// Asks the service once for each value armed by a service point that is reached, and writes
/// into `armed`, per native queue, the lowest value still awaited: by a service point, by a
/// handle, or submitted. Whether the service is to be asked.
fn collect(
    shared: &WatchShared,
    backend: &dyn DeviceBackend,
    wakes: &[WakeArm],
    armed: &mut Vec<NativeWait>,
) -> bool {
    armed.clear();
    let mut ask = false;
    for (queue, (submitted, service)) in shared.submitted.iter().zip(&shared.service).enumerate() {
        let queue = NativeQueue(u32::try_from(queue).unwrap_or(u32::MAX));
        let completed = backend.completed(queue);
        let mut value = service.load(Ordering::SeqCst);
        // A higher value armed meanwhile fails the exchange: it is read at the next turn.
        if value != 0
            && completed >= value
            && service
                .compare_exchange(value, 0, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
        {
            ask = true;
            value = 0;
        }
        let mut lowest = if value > completed { value } else { u64::MAX };
        for arm in wakes.iter().filter(|arm| arm.wait.queue == queue) {
            lowest = lowest.min(arm.wait.value);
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
/// stop, a handle in the box, a value a service point armed, or a value submitted not reached.
fn anything_armed(shared: &WatchShared, backend: &dyn DeviceBackend) -> bool {
    shared.stop.load(Ordering::SeqCst)
        || !shared.wakes.is_empty()
        || shared
            .submitted
            .iter()
            .zip(&shared.service)
            .enumerate()
            .any(|(queue, (submitted, service))| {
                let queue = NativeQueue(u32::try_from(queue).unwrap_or(u32::MAX));
                service.load(Ordering::SeqCst) != 0
                    || submitted.load(Ordering::SeqCst) > backend.completed(queue)
            })
}

/// The device is lost: every handle armed is woken and the service asked, once; then the
/// watcher sleeps until the device drops, the counters never moving again.
fn lost(shared: &WatchShared, wakes: &mut Vec<WakeArm>, requester: Option<&ServiceRequester>) {
    for arm in wakes.drain(..) {
        arm.wake.wake();
    }
    while let Some(arm) = shared.wakes.pop() {
        arm.wake.wake();
    }
    if let Some(requester) = requester {
        requester.request();
    }
    // Idle from now on: each arm wakes it, and its handle is woken at once.
    shared.idle.store(true, Ordering::SeqCst);
    while !shared.stop.load(Ordering::SeqCst) {
        while let Some(arm) = shared.wakes.pop() {
            arm.wake.wake();
        }
        thread::park();
    }
}
