//! The safe fallback of Windows
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md` and
//! `001-frame-sommaire-et-validation.md` and `002-architecture-conducteur-et-lots.md` §3.16 point
//! 7, §10, A9.8, 15 and 25): helpers sleep to the deadline by the most precise
//! timer of the system and wake the conductor, which parks without a deadline and may be woken by
//! anyone; when no helper is free, the conductor keeps the deadline itself, never deaf to a wake
//! for longer than `ALONE_NAP`, and the first helper that ends its slice takes the wait. Under
//! Windows and Xbox, where a park waits in whole milliseconds, the sleep is `std::thread::sleep` (a
//! timer of high resolution) in slices of at most `frame.wait.helper_slice_ms`, the stop and the
//! end of the wait read between two slices; elsewhere it is a park (`std::thread::park_timeout`),
//! which the stop and an early end interrupt. Each wait ends once, by a compare-exchange: by the
//! helper at its deadline, or by the conductor; the conductor loops on its own flag and on the
//! clock, so that no token left by a helper ever ends a wait. No `unsafe`, no spin: one wake of a
//! thread more per deadline. Written and tested on every system; the default under Windows and Xbox
//! until the boundary crate of P2 exists.

use core::num::NonZeroUsize;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::Thread;

use t3dd_base::{MonotonicClock, NS_PER_MS, NanoDuration, Nanos};
use t3dd_tasks::{DedicatedContext, DedicatedSpec, DedicatedThread, Scheduler};

use super::config::within;
use super::waiter::{
    ConductorWaiter, LatenessReader, LatenessWindow, WaitMethod, WaitPrecision, WakeCause,
    WakeHandle,
};
use crate::settings::{FrameWaitHelperSettings, FrameWaitSettings};
use crate::track::FrameError;

/// The deadline word when the conductor waits without one.
const NO_DEADLINE: u64 = u64::MAX;

/// Fixed (standard): the coarsest step of the timer that ends a park under Windows and Xbox, 64
/// each second: a park to a deadline wakes up to one step after it.
const PARK_STEP: NanoDuration = NanoDuration::from_micros(15_625);

/// Fixed (structure): the longest sleep of the conductor alone within the last `PARK_STEP` of its
/// wait: a wake ends no sleep, it waits for the end of this one. Not a setting: shorter, the timer
/// of high resolution, whose step is half a millisecond, adds more than it cuts, and longer, a wake
/// waits for nothing.
const ALONE_NAP: NanoDuration = NanoDuration(NS_PER_MS);

/// How a helper sleeps to its deadline
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
/// A9.15).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum HelperSleep {
    /// A park to the deadline, which the stop interrupts: where a park is precise.
    Park,
    /// Sleeps of at most one slice, the stop read between two: under Windows and Xbox, whose
    /// park waits in whole milliseconds and whose sleep takes a timer of high resolution.
    Slices,
}

impl HelperSleep {
    /// The way of the platform: slices under Windows and Xbox, a park elsewhere.
    pub const PLATFORM: HelperSleep = if cfg!(windows) {
        HelperSleep::Slices
    } else {
        HelperSleep::Park
    };
}

/// One rest of the conductor that keeps its deadline alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum AloneRest {
    /// A park, which a wake ends at once.
    Park(NanoDuration),
    /// A sleep by the timer of high resolution, which no wake ends.
    Nap(NanoDuration),
}

impl AloneRest {
    /// The next rest, `left` before the deadline, on a platform whose helpers sleep by `sleep`.
    /// Where a park is precise, a park to the deadline. Where it is coarse, a park that ends one
    /// step before the deadline, then short sleeps up to it: on time without a helper, and a wake
    /// waits at most `ALONE_NAP`, only so near the deadline.
    fn next(sleep: HelperSleep, left: NanoDuration) -> Self {
        match sleep {
            HelperSleep::Park => Self::Park(left),
            HelperSleep::Slices if left > PARK_STEP => {
                Self::Park(NanoDuration(left.0 - PARK_STEP.0))
            }
            HelperSleep::Slices => Self::Nap(left.min(ALONE_NAP)),
        }
    }

    fn take(self) {
        match self {
            Self::Park(rest) => std::thread::park_timeout(core::time::Duration::from_nanos(rest.0)),
            Self::Nap(rest) => std::thread::sleep(core::time::Duration::from_nanos(rest.0)),
        }
    }
}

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
    /// The last wait that ended: a wait `g` ends once, from `g - 1` to `g`.
    ended: AtomicU64,
    /// Set by a wake of the conductor's handle, taken by its wait.
    woken: Arc<AtomicBool>,
    /// The waits a helper ended at their deadline.
    helper_wakes: AtomicU64,
    stopping: AtomicBool,
    helpers: Vec<Helper>,
    sleep: HelperSleep,
    slice_ns: u64,
}

impl Shared {
    /// The deadline of wait `generation`, read whole: none when another wait began since.
    fn deadline_of(&self, generation: u64) -> Option<u64> {
        let deadline = self.deadline.load(Ordering::Acquire);
        (self.generation.load(Ordering::Acquire) == generation).then_some(deadline)
    }

    /// A helper sleeps at most `left_ns` by the rule of the waiter: a park, or one slice.
    fn sleep_for(&self, left_ns: u64) {
        match self.sleep {
            HelperSleep::Park => {
                std::thread::park_timeout(core::time::Duration::from_nanos(left_ns));
            }
            HelperSleep::Slices => {
                std::thread::sleep(core::time::Duration::from_nanos(left_ns.min(self.slice_ns)));
            }
        }
    }

    /// Ends wait `generation`, if nobody ended it yet: whether this call did.
    fn end(&self, generation: u64) -> bool {
        self.ended
            .compare_exchange(
                generation.wrapping_sub(1),
                generation,
                Ordering::SeqCst,
                Ordering::SeqCst,
            )
            .is_ok()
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
            // To the deadline, the stop and the end of the wait read at each return: a park is
            // interrupted by the stop and by an early end, a slice ends within
            // `frame.wait.helper_slice_ms`. No longer idle before it reads the end, and the
            // conductor ends the wait before it reads idle (`release_busy`): one sees the other.
            loop {
                let now = self.clock.now().0;
                if now >= deadline
                    || self.stopping.load(Ordering::Acquire)
                    || self.ended.load(Ordering::SeqCst) >= generation
                {
                    break;
                }
                self.sleep_for(deadline - now);
            }
            // It ends the wait it slept for, if the conductor did not: one wake, never two.
            if !self.stopping.load(Ordering::Acquire) && self.end(generation) {
                self.helper_wakes.fetch_add(1, Ordering::Relaxed);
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
    /// that sleep the way of the platform, in slices of `slice` where they slice
    /// (`frame.wait.helper_slice_ms`); `window` the wakes its precision is measured over.
    ///
    /// # Errors
    ///
    /// A count of helpers outside the bounds of `frame.wait.helper_threads`
    /// (`setting.out_of_range`): a wait without a helper would never wake; a slice outside
    /// the bounds of `frame.wait.helper_slice_ms`. The scheduler refused a thread
    /// (`task.too_many_threads`, `task.thread_spawn_failed`).
    pub fn new(
        scheduler: &Scheduler,
        helpers: u32,
        slice: NanoDuration,
        window: NonZeroUsize,
    ) -> Result<Self, FrameError> {
        Self::with_sleep(scheduler, helpers, HelperSleep::PLATFORM, slice, window)
    }

    /// The same, the helpers sleeping by `sleep`: a test of one platform plays the way of
    /// another with it.
    ///
    /// # Errors
    ///
    /// A count of helpers outside the bounds of `frame.wait.helper_threads`, or a slice outside
    /// those of `frame.wait.helper_slice_ms` (`setting.out_of_range`, the key and its bounds
    /// cited), nothing raised; the scheduler
    /// refused a thread (`task.too_many_threads`, `task.thread_spawn_failed`).
    pub fn with_sleep(
        scheduler: &Scheduler,
        helpers: u32,
        sleep: HelperSleep,
        slice: NanoDuration,
        window: NonZeroUsize,
    ) -> Result<Self, FrameError> {
        let handle = WakeHandle::of_current_thread();
        Self::made(handle, scheduler, helpers, sleep, slice, window)
    }

    /// The waiter of `new`, woken by `handle`, the conductor's, and its flag: a wake given to it
    /// and not yet taken ends its first wait.
    ///
    /// # Errors
    ///
    /// Those of `new`.
    pub(crate) fn over(
        handle: WakeHandle,
        scheduler: &Scheduler,
        helpers: u32,
        slice: NanoDuration,
        window: NonZeroUsize,
    ) -> Result<Self, FrameError> {
        Self::made(
            handle,
            scheduler,
            helpers,
            HelperSleep::PLATFORM,
            slice,
            window,
        )
    }

    /// The waiter of `with_sleep`, over `handle`.
    fn made(
        handle: WakeHandle,
        scheduler: &Scheduler,
        helpers: u32,
        sleep: HelperSleep,
        slice: NanoDuration,
        window: NonZeroUsize,
    ) -> Result<Self, FrameError> {
        // No helper would never wake; more than the bounds of `frame.wait.helper_threads`
        // would hold threads for nothing: refused, the key and its bounds cited.
        let counts = FrameWaitHelperSettings::HELPER_THREADS_RANGE;
        within(FrameWaitHelperSettings::HELPER_THREADS, helpers, &counts)?;
        // Constructed by the host, before the conductor checks its values: a slice under the
        // bounds of `frame.wait.helper_slice_ms` would keep a helper awake on a whole core, one
        // above them would make closing the wait take as long. The slice in milliseconds, as
        // the setting counts it, exact for every slice within the bounds and written as given.
        let slices = FrameWaitSettings::HELPER_SLICE_MS_RANGE;
        let bounds = f64::from(*slices.start())..=f64::from(*slices.end());
        let slice_ms = slice.0 as f64 / NS_PER_MS as f64;
        within(FrameWaitSettings::HELPER_SLICE_MS, slice_ms, &bounds)?;
        // A count of 32 bits fits the index of every target the engine runs on (32 bits or
        // more).
        let count = usize::try_from(helpers).unwrap_or(usize::MAX);
        let shared = Arc::new(Shared {
            conductor: handle.thread().clone(),
            clock: scheduler.clock(),
            deadline: AtomicU64::new(NO_DEADLINE),
            generation: AtomicU64::new(0),
            claimed: AtomicU64::new(0),
            ended: AtomicU64::new(0),
            woken: Arc::clone(handle.woken()),
            helper_wakes: AtomicU64::new(0),
            stopping: AtomicBool::new(false),
            helpers: (0..count).map(|_| Helper::default()).collect(),
            sleep,
            slice_ns: slice.0,
        });
        let mut threads = Vec::with_capacity(count);
        for rank in 0..count {
            let serving = Arc::clone(&shared);
            let spec = DedicatedSpec::sleeping_service("t3dd-frame-wait-helper");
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
        // Made: from now on a wake unparks the thread; the flag is read by the first wait.
        #[cfg(any(target_os = "linux", target_os = "android"))]
        handle.sleeps_on_futex(false);
        #[cfg(target_vendor = "apple")]
        handle.sleep_on_thread();
        Ok(Self {
            shared,
            threads,
            handle,
            window: LatenessWindow::new(window),
        })
    }

    /// Asks the helpers to stop, as the drop of the waiter does: each ends within a slice, or
    /// at once where it parks. A wait after it keeps its deadline on the conductor's thread.
    pub fn stop(&self) {
        stop(&self.shared, &self.threads);
    }

    /// The helpers that sleep without a deadline to serve: free to take the next wait.
    pub fn helpers_idle(&self) -> usize {
        self.shared
            .helpers
            .iter()
            .filter(|helper| helper.idle.load(Ordering::SeqCst))
            .count()
    }

    /// The waits a helper ended at their deadline, since the start.
    pub fn helper_wakes(&self) -> u64 {
        self.shared.helper_wakes.load(Ordering::Relaxed)
    }

    /// Wakes the helpers that serve a wait: when it ended early, they leave it at once.
    fn release_busy(&self) {
        for helper in &self.shared.helpers {
            if !helper.idle.load(Ordering::SeqCst)
                && let Some(thread) = helper.thread.get()
            {
                thread.unpark();
            }
        }
    }

    /// Whether every helper ended: its place of dedicated thread is free again.
    pub fn helpers_ended(&self) -> bool {
        self.threads.iter().all(DedicatedThread::is_finished)
    }

    /// Gives the current wait to a helper that sleeps without a deadline, if one does: whether
    /// one took it. A helper read busy is passed over without the exchange, as if it failed;
    /// the read is in the single order too, after the move of the generation, so a helper that
    /// went idle before that move is seen idle.
    fn hand_over(&self) -> bool {
        for helper in &self.shared.helpers {
            if helper.idle.load(Ordering::SeqCst)
                && helper.idle.swap(false, Ordering::SeqCst)
                && let Some(thread) = helper.thread.get()
            {
                thread.unpark();
                return true;
            }
        }
        false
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
        let shared = &*self.shared;
        let now = shared.clock.now();
        if deadline.is_some_and(|deadline| now >= deadline) {
            // No wait took place: nothing to measure
            // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
            // A9.8).
            return WakeCause::Deadline;
        }
        if shared.woken.swap(false, Ordering::SeqCst) {
            // Woken while it was awake: the wait returns at once, no wake is lost.
            return WakeCause::Woken;
        }
        let word = deadline.map_or(NO_DEADLINE, |deadline| deadline.0.min(NO_DEADLINE - 1));
        shared.deadline.store(word, Ordering::Release);
        let generation = shared.generation.fetch_add(1, Ordering::SeqCst) + 1;
        // Once the helpers were asked to stop, the one handed the wait could leave without
        // ending it: the conductor keeps its deadline itself.
        let handed =
            deadline.is_some() && !shared.stopping.load(Ordering::Acquire) && self.hand_over();
        // It loops on its flag and on the clock: a token left by anyone costs one turn.
        let cause = loop {
            if shared.woken.swap(false, Ordering::SeqCst) {
                break WakeCause::Woken;
            }
            let now = shared.clock.now();
            match deadline {
                Some(deadline) if now >= deadline => break WakeCause::Deadline,
                // No helper free: it keeps the deadline itself, never in a slice of the helpers,
                // which no wake ends. A helper that ends the slice of a wait before this one
                // takes it all the same.
                Some(deadline) if !handed => {
                    AloneRest::next(shared.sleep, NanoDuration(deadline.0 - now.0)).take();
                }
                _ => std::thread::park(),
            }
        };
        shared.deadline.store(NO_DEADLINE, Ordering::Release);
        // Ended by the conductor, early: the helper that serves it leaves it at once, handed the
        // wait or not, for one that was busy takes the wait by itself once free.
        if shared.end(generation) && cause == WakeCause::Woken && deadline.is_some() {
            self.release_busy();
        }
        match cause {
            WakeCause::Deadline => self.window.outcome(shared.clock.now(), deadline),
            WakeCause::Woken => WakeCause::Woken,
        }
    }

    fn wake_handle(&self) -> WakeHandle {
        self.handle.clone()
    }

    fn precision(&self) -> WaitPrecision {
        self.window.precision(WaitMethod::HelperSleep)
    }

    fn lateness(&self) -> LatenessReader {
        self.window.reader(WaitMethod::HelperSleep)
    }

    fn window_mut(&mut self) -> Option<&mut LatenessWindow> {
        Some(&mut self.window)
    }
}

impl Drop for HelperSleepWaiter {
    fn drop(&mut self) {
        stop(&self.shared, &self.threads);
    }
}

#[cfg(test)]
mod tests {
    use super::{ALONE_NAP, AloneRest, HelperSleep, PARK_STEP};
    use t3dd_base::NanoDuration;

    /// Alone, the conductor never parks up to its deadline where a park is coarse: the last step
    /// of the timer is slept in short sleeps, and a wake far from the deadline ends its rest at
    /// once. Fault seen failing: the park to the deadline, up to 15.6 ms late under Windows.
    #[test]
    fn a_conductor_alone_keeps_its_last_step_out_of_a_coarse_park() {
        let far = NanoDuration::from_millis(40);
        let before = NanoDuration(far.0 - PARK_STEP.0);
        assert_eq!(
            AloneRest::next(HelperSleep::Slices, far),
            AloneRest::Park(before)
        );
        assert_eq!(
            AloneRest::next(HelperSleep::Slices, PARK_STEP),
            AloneRest::Nap(ALONE_NAP)
        );
        let last = NanoDuration(1_000);
        assert_eq!(
            AloneRest::next(HelperSleep::Slices, last),
            AloneRest::Nap(last)
        );
        // Where a park is precise, the whole wait, which a wake ends at once.
        assert_eq!(
            AloneRest::next(HelperSleep::Park, far),
            AloneRest::Park(far)
        );
    }
}
