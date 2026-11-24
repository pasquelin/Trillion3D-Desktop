//! The safe fallback of Windows (`docs/design/frame.md` §3.16 point 7, §10): helpers sleep
//! to the deadline by `std::thread::sleep`, which takes a high-resolution timer there, and
//! wake the conductor, which parks without a deadline and may be woken by anyone. No
//! `unsafe`, no spin: one wake of a thread more per deadline. Written and tested on every
//! system; the default under Windows and Xbox until the boundary crate of P2 exists.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::Thread;

use t3dd_base::{MonotonicClock, Nanos};
use t3dd_tasks::{
    CoreOccupancy, DedicatedContext, DedicatedRole, DedicatedSpec, DedicatedThread, Scheduler,
};

use super::waiter::{
    ConductorWaiter, LatenessWindow, WaitMethod, WaitPrecision, WakeCause, WakeHandle,
};
use crate::track::FrameError;

/// The deadline word when the conductor waits without one.
const NO_DEADLINE: u64 = u64::MAX;

/// One helper: its thread, once it started, and whether it sleeps without a deadline to
/// serve.
#[derive(Debug, Default)]
struct Helper {
    thread: OnceLock<Thread>,
    idle: AtomicBool,
}

/// What the conductor and its helpers share: the deadline of the current wait and its
/// number, which moves at each wait, so that a helper that slept toward an old deadline
/// wakes nobody; and the last wait a helper claimed, so that each wait has one helper and
/// the other stays free for a deadline brought forward.
#[derive(Debug)]
struct Shared {
    conductor: Thread,
    clock: MonotonicClock,
    deadline: AtomicU64,
    generation: AtomicU64,
    claimed: AtomicU64,
    stopping: AtomicBool,
    helpers: Vec<Helper>,
}

impl Shared {
    /// The deadline of wait `generation`, read whole: none when another wait began since.
    fn deadline_of(&self, generation: u64) -> Option<u64> {
        let deadline = self.deadline.load(Ordering::Acquire);
        (self.generation.load(Ordering::Acquire) == generation).then_some(deadline)
    }

    /// The loop of helper `rank`, until the waiter is dropped.
    fn serve(&self, rank: usize, context: &DedicatedContext) {
        let Some(me) = self.helpers.get(rank) else {
            return;
        };
        let _ = me.thread.set(std::thread::current());
        let mut seen = 0_u64;
        loop {
            if self.stopping.load(Ordering::Acquire) || context.should_stop() {
                return;
            }
            let generation = self.generation.load(Ordering::SeqCst);
            if generation == seen {
                // Nothing new: it sleeps without a deadline until the conductor gives it one.
                // Idle is posed before the generation is read again, and the conductor moves
                // the generation before it reads idle: one of the two sees the other.
                me.idle.store(true, Ordering::SeqCst);
                if self.generation.load(Ordering::SeqCst) == seen
                    && !self.stopping.load(Ordering::SeqCst)
                {
                    std::thread::park();
                }
                me.idle.store(false, Ordering::SeqCst);
                continue;
            }
            seen = generation;
            // One helper a wait: the first to claim it serves it.
            if self.claimed.fetch_max(generation, Ordering::AcqRel) >= generation {
                continue;
            }
            let Some(deadline) = self.deadline_of(generation) else {
                continue;
            };
            if deadline == NO_DEADLINE {
                continue;
            }
            let now = self.clock.now().0;
            if deadline > now {
                std::thread::sleep(core::time::Duration::from_nanos(deadline - now));
            }
            // Only the wait it slept for: a wait that began since has a helper of its own.
            if self.generation.load(Ordering::Acquire) == generation {
                self.conductor.unpark();
            }
        }
    }
}

/// Two helpers by default (`frame.wait.helper_threads`): one sleeps to the deadline of the
/// wait in progress, the other takes at once a deadline brought forward. The conductor
/// parks without a deadline and is woken by a helper at the deadline, or by anyone before.
pub struct HelperSleepWaiter {
    shared: Arc<Shared>,
    threads: Vec<DedicatedThread>,
    handle: WakeHandle,
    window: LatenessWindow,
}

impl HelperSleepWaiter {
    /// A waiter for the calling thread, which must be the conductor's: `helpers` threads
    /// (`frame.wait.helper_threads`, at least one), made by `scheduler` as dedicated threads
    /// that sleep; `window` the wakes its precision is measured over.
    ///
    /// # Errors
    ///
    /// The scheduler refused a thread (`task.too_many_threads`, `task.thread_spawn_failed`).
    pub fn new(scheduler: &Scheduler, helpers: u32, window: usize) -> Result<Self, FrameError> {
        let count = usize::try_from(helpers.max(1)).unwrap_or(1);
        let shared = Arc::new(Shared {
            conductor: std::thread::current(),
            clock: scheduler.clock(),
            deadline: AtomicU64::new(NO_DEADLINE),
            generation: AtomicU64::new(0),
            claimed: AtomicU64::new(0),
            stopping: AtomicBool::new(false),
            helpers: (0..count).map(|_| Helper::default()).collect(),
        });
        let mut threads = Vec::with_capacity(count);
        for rank in 0..count {
            let serving = Arc::clone(&shared);
            let spec = DedicatedSpec {
                name: "t3dd-frame-wait-helper",
                role: DedicatedRole::Service,
                class: None,
                stack_bytes: None,
                occupancy: CoreOccupancy::Sleeping,
            };
            let started = scheduler.spawn_dedicated(
                spec,
                Box::new(move |context: &DedicatedContext| serving.serve(rank, context)),
            );
            match started {
                Ok(thread) => threads.push(thread),
                Err(error) => {
                    stop(&shared, &threads);
                    return Err(super::errors::scheduler(&error));
                }
            }
        }
        Ok(Self {
            shared,
            threads,
            handle: WakeHandle::of_current_thread(),
            window: LatenessWindow::new(window),
        })
    }

    /// Gives the wait `generation` to a helper that sleeps without a deadline, if one does;
    /// otherwise the busy helpers take it when they wake.
    fn hand_over(&self) {
        for helper in &self.shared.helpers {
            if helper.idle.swap(false, Ordering::SeqCst)
                && let Some(thread) = helper.thread.get()
            {
                thread.unpark();
                return;
            }
        }
    }
}

/// Asks the helpers to stop, and wakes them so that they see it.
fn stop(shared: &Shared, threads: &[DedicatedThread]) {
    shared.stopping.store(true, Ordering::SeqCst);
    for thread in threads {
        thread.request_stop();
    }
    for helper in &shared.helpers {
        if let Some(thread) = helper.thread.get() {
            thread.unpark();
        }
    }
}

impl ConductorWaiter for HelperSleepWaiter {
    fn wait_until(&mut self, deadline: Option<Nanos>) -> WakeCause {
        let word = deadline.map_or(NO_DEADLINE, |deadline| deadline.0.min(NO_DEADLINE - 1));
        if deadline.is_some_and(|deadline| self.shared.clock.now() >= deadline) {
            self.window.record(0);
            return WakeCause::Deadline;
        }
        self.shared.deadline.store(word, Ordering::Release);
        self.shared.generation.fetch_add(1, Ordering::SeqCst);
        if deadline.is_some() {
            self.hand_over();
        }
        std::thread::park();
        let after = self.shared.clock.now();
        match deadline {
            Some(deadline) if after >= deadline => {
                self.window.record(after.0 - deadline.0);
                WakeCause::Deadline
            }
            _ => WakeCause::Woken,
        }
    }

    fn wake_handle(&self) -> WakeHandle {
        self.handle.clone()
    }

    fn precision(&self) -> WaitPrecision {
        self.window.precision(WaitMethod::HelperSleep)
    }
}

impl Drop for HelperSleepWaiter {
    fn drop(&mut self) {
        stop(&self.shared, &self.threads);
    }
}
