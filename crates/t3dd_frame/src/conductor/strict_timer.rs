//! The wait of the conductor on a strict timer, under the systems of Apple
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
//! A22.7, way A3; `docs/specs/P1-coeur-du-moteur/381-boucle-d-image-reveil-precis/`): a queue of
//! events of the kernel (`kqueue`) with two events, a timer of one shot asked without the margin
//! the system gives itself to group the wakes (`NOTE_CRITICAL`), and an event a wake triggers. Safe
//! functions of `nix` only; no thread more, no spin.
//!
//! The delay of the timer and the clock of the engine both stand still while the machine sleeps
//! (`NOTE_MACH_CONTINUOUS_TIME`, not asked, would make the timer go on): after a sleep of the
//! machine, a wait still ends at its deadline on that clock.
//!
//! Every other timed wait of these systems (a park, a sleep, a semaphore) is late by a part of the
//! wait that the class of the thread sets: up to an eighth of it, a millisecond at most, in the
//! highest class (`sysctl kern.timer_coalesce_tier0_scale`, `kern.timer_coalesce_tier0_ns_max`).

use core::num::NonZeroUsize;
use core::time::Duration;
use std::sync::atomic::{AtomicBool, Ordering};

use nix::errno::Errno;
use nix::sys::event::{EvFlags, EventFilter, FilterFlag, KEvent, Kqueue};
use t3dd_base::{MonotonicClock, Nanos};

use super::waiter::{
    ConductorWaiter, LatenessReader, LatenessWindow, WaitMethod, WaitPrecision, WakeCause,
    WakeHandle,
};

/// Fixed (format): the timer of the deadline, as the queue names it.
const DEADLINE_EVENT: usize = 0;
/// Fixed (format): the event a wake triggers, as the queue names it.
const WAKE_EVENT: usize = 1;

/// Not a setting: how long the wait rests before it asks the system again, when the system refused
/// the call that sleeps, or its timer (no memory left): a wake is then seen that late, never lost,
/// and the conductor does not spin.
const REFUSED_REST: Duration = Duration::from_millis(1);

/// The queue a strict wait sleeps on, and whether the conductor sleeps on it, so that a wake costs
/// a system call only when it does.
#[derive(Debug)]
pub(crate) struct WakeQueue {
    queue: Kqueue,
    sleeping: AtomicBool,
}

impl WakeQueue {
    /// A queue that holds the event of the wakes, or the refusal of the system (no descriptor
    /// left).
    pub(crate) fn open() -> Result<Self, Errno> {
        let queue = Kqueue::new()?;
        // Cleared as it is read, so that one trigger ends one sleep.
        let added = wake_event(EvFlags::EV_ADD | EvFlags::EV_CLEAR, FilterFlag::empty());
        until_not_interrupted(|| queue.kevent(&[added], &mut [], None))?;
        Ok(Self {
            queue,
            sleeping: AtomicBool::new(false),
        })
    }

    /// Ends the sleep of the conductor, if it sleeps. The flag of the wake is set before
    /// (`WakeTarget::wake_now`), and the wait says that it sleeps before it reads that flag: either
    /// the wait sees the flag, or this call sees it asleep.
    #[inline]
    pub(crate) fn wake(&self) {
        if self.sleeping.load(Ordering::SeqCst) {
            let triggered = wake_event(EvFlags::empty(), FilterFlag::NOTE_TRIGGER);
            // The event was added by `open` and is never taken out: nothing to refuse.
            let _ = until_not_interrupted(|| self.queue.kevent(&[triggered], &mut [], None));
        }
    }
}

/// The event of the wakes, with `flags` and `asked`.
fn wake_event(flags: EvFlags, asked: FilterFlag) -> KEvent {
    KEvent::new(WAKE_EVENT, EventFilter::EVFILT_USER, flags, asked, 0, 0)
}

/// `call` made again as long as a signal interrupts it.
fn until_not_interrupted(mut call: impl FnMut() -> Result<usize, Errno>) -> Result<(), Errno> {
    loop {
        match call() {
            Err(Errno::EINTR) => {}
            Err(refused) => return Err(refused),
            Ok(_) => return Ok(()),
        }
    }
}

/// Whether the system refused the sleep `slept`, which gave `returned`: the call itself, or the
/// change of the timer, which the system says by an event of error while the list has room for one.
/// A signal, or a timer taken out that had fired already, is no refusal.
fn was_refused(slept: Result<usize, Errno>, returned: &[KEvent]) -> bool {
    match slept {
        Err(refused) => refused != Errno::EINTR,
        Ok(count) => returned.iter().take(count).any(|event| {
            event.flags().contains(EvFlags::EV_ERROR)
                && ![0, Errno::ENOENT as isize].contains(&event.data())
        }),
    }
}

/// The strict wait of the conductor: a timer of the kernel asked without a margin, woken by its
/// handle.
#[derive(Debug)]
pub struct StrictTimerWaiter {
    clock: MonotonicClock,
    handle: WakeHandle,
    /// The last sleep set the timer, which stays set when a wake ended it: a wait without a
    /// deadline takes it out first, so that it never wakes a loop at rest.
    timer_set: bool,
    window: LatenessWindow,
}

impl StrictTimerWaiter {
    /// A waiter for the calling thread, which must be the conductor's: `clock` is the engine's,
    /// `window` the wakes its precision is measured over.
    ///
    /// # Errors
    ///
    /// What the system said when it refused the queue of events (no descriptor left).
    pub fn new(clock: MonotonicClock, window: NonZeroUsize) -> std::io::Result<Self> {
        Self::over(WakeHandle::of_current_thread(), clock, window)
    }

    /// The same, woken by `handle`, the conductor's: a wake given to it and not yet taken ends its
    /// first wait. Refused, the handle goes on waking the wait it woke.
    pub(crate) fn over(
        handle: WakeHandle,
        clock: MonotonicClock,
        window: NonZeroUsize,
    ) -> std::io::Result<Self> {
        // From now on a wake moves the queue; the flag is read by the first wait, after.
        handle.sleep_on_queue()?;
        Ok(Self {
            clock,
            handle,
            // A strict wait this one replaces may have left its timer in the queue.
            timer_set: true,
            window: LatenessWindow::new(window),
        })
    }

    /// Sleeps on the queue for `left`, or without end, unless a wake came: until the timer, a wake,
    /// or a return of the system for nothing, which the caller reads on the flag and on the clock.
    fn sleep(&mut self, left: Option<u64>) {
        // Always there: `over` opened it.
        let Some(target) = self.handle.queue() else {
            return;
        };
        let change = match left {
            Some(left) => Some(KEvent::new(
                DEADLINE_EVENT,
                EventFilter::EVFILT_TIMER,
                EvFlags::EV_ADD | EvFlags::EV_ONESHOT,
                // `nix` does not name `NOTE_CRITICAL`: its bit is the one `libc` gives.
                FilterFlag::NOTE_NSECONDS | FilterFlag::from_bits_retain(nix::libc::NOTE_CRITICAL),
                isize::try_from(left).unwrap_or(isize::MAX),
                0,
            )),
            // Already gone, the system says so by a return: the caller waits again.
            None if self.timer_set => Some(KEvent::new(
                DEADLINE_EVENT,
                EventFilter::EVFILT_TIMER,
                EvFlags::EV_DELETE,
                FilterFlag::empty(),
                0,
                0,
            )),
            None => None,
        };
        let mut returned = [wake_event(EvFlags::empty(), FilterFlag::empty())];
        target.sleeping.store(true, Ordering::SeqCst);
        // Said asleep, then the flag read: a wake that set it before is seen here, one that sets it
        // after sees the sleep and triggers the event (`WakeQueue::wake`).
        let slept = if self.handle.woken().load(Ordering::SeqCst) {
            Ok(0)
        } else {
            self.timer_set = left.is_some();
            target.queue.kevent(change.as_slice(), &mut returned, None)
        };
        target.sleeping.store(false, Ordering::SeqCst);
        if was_refused(slept, &returned) {
            std::thread::sleep(left.map_or(REFUSED_REST, |left| {
                REFUSED_REST.min(Duration::from_nanos(left))
            }));
        }
    }
}

impl ConductorWaiter for StrictTimerWaiter {
    fn wait_until(&mut self, deadline: Option<Nanos>) -> WakeCause {
        let mut now = self.clock.now();
        if deadline.is_some_and(|deadline| now >= deadline) {
            // No wait took place: nothing to measure
            // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
            // A9.8).
            return WakeCause::Deadline;
        }
        loop {
            if self.handle.woken().swap(false, Ordering::SeqCst) {
                return WakeCause::Woken;
            }
            match deadline {
                Some(deadline) if now >= deadline => {
                    return self.window.outcome(now, Some(deadline));
                }
                Some(deadline) => self.sleep(Some(deadline.0 - now.0)),
                None => self.sleep(None),
            }
            now = self.clock.now();
        }
    }

    fn wake_handle(&self) -> WakeHandle {
        self.handle.clone()
    }

    fn precision(&self) -> WaitPrecision {
        self.window.precision(WaitMethod::StrictTimer)
    }

    fn lateness(&self) -> LatenessReader {
        self.window.reader(WaitMethod::StrictTimer)
    }

    fn window_mut(&mut self) -> Option<&mut LatenessWindow> {
        Some(&mut self.window)
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::NanoDuration;
    use t3dd_base::test_support::Outcome;

    use super::*;

    /// Fixed (test): the deadline of the wait that a wake ends first, whose timer stays set: far
    /// past the wake, so a thread a loaded or virtual machine holds back still wakes in time.
    const LEFT_SET: NanoDuration = NanoDuration(500_000_000);
    /// Fixed (test): how long after that wait the wait without a deadline is woken: past the
    /// deadline of the timer left set.
    const WOKEN_AFTER: Duration = Duration::from_millis(800);

    /// A waiter over a window of a few wakes.
    fn waiter(clock: MonotonicClock) -> Outcome<StrictTimerWaiter> {
        let window = NonZeroUsize::new(8).ok_or("a window of wakes")?;
        Ok(StrictTimerWaiter::new(clock, window)?)
    }

    /// A timer the system refuses comes back as an event of error, not as an error of the call: read
    /// as a wake, it would make the conductor spin to its deadline.
    #[test]
    fn a_change_the_system_refuses_is_seen() {
        let said = |flags, error: Errno| {
            [KEvent::new(
                DEADLINE_EVENT,
                EventFilter::EVFILT_TIMER,
                flags,
                FilterFlag::empty(),
                error as isize,
                0,
            )]
        };
        assert!(was_refused(Ok(1), &said(EvFlags::EV_ERROR, Errno::ENOMEM)));
        assert!(was_refused(Err(Errno::ENOMEM), &[]));
        // A timer already gone, a timer that fired once, a signal.
        assert!(!was_refused(Ok(1), &said(EvFlags::EV_ERROR, Errno::ENOENT)));
        assert!(!was_refused(Ok(1), &said(EvFlags::empty(), Errno::EPERM)));
        assert!(!was_refused(Err(Errno::EINTR), &[]));
        // Nothing returned: the list still holds what it was made with.
        assert!(!was_refused(Ok(0), &said(EvFlags::EV_ERROR, Errno::ENOMEM)));
    }

    /// The timer of a wait that a wake ended is taken out by the wait without a deadline that
    /// follows: the queue says nothing until the next wake, so a loop at rest is not woken for
    /// nothing.
    #[test]
    fn a_timer_left_set_never_wakes_a_wait_without_a_deadline() -> Outcome {
        let clock = MonotonicClock::start();
        let mut waiter = waiter(clock)?;
        let handle = waiter.wake_handle();
        let waker = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_nanos(LEFT_SET.0 / 50));
            handle.wake();
        });
        let deadline = clock.now().saturating_add(LEFT_SET);
        assert_eq!(waiter.wait_until(Some(deadline)), WakeCause::Woken);
        waker.join().map_err(|_| "the thread that wakes")?;
        let handle = waiter.wake_handle();
        let waker = std::thread::spawn(move || {
            std::thread::sleep(WOKEN_AFTER);
            handle.wake();
        });
        // The first sleep takes the timer out; what is left ends by the wake alone.
        let began = clock.now();
        let mut sleeps = 0;
        while !waiter.handle.woken().load(Ordering::SeqCst) {
            waiter.sleep(None);
            sleeps += 1;
        }
        let slept = clock.now().0 - began.0;
        waker.join().map_err(|_| "the thread that wakes")?;
        assert_eq!(
            sleeps, 1,
            "woken for nothing before the wake, in {slept} ns"
        );
        Ok(())
    }
}
