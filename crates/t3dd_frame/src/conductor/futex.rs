//! The wait of the conductor under Linux and Android, taken if the measure of the wait asks
//! for it (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md` §3.16 point 7, `002-architecture-conducteur-et-lots.md` A8.11): a futex wait with
//! an **absolute** deadline on the monotonic clock of the system (`FUTEX_WAIT_BITSET`, whose
//! timeout is absolute and read on `CLOCK_MONOTONIC`), woken by a futex wake. Safe functions of
//! `rustix` only; no thread more, no spin.
//!
//! The instants of the engine (`Nanos`) have their own origin: each wait converts its
//! deadline once, by one reading of each clock, to the clock of the system.

use core::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use rustix::thread::futex;
use rustix::thread::{Nsecs, Secs, Timespec};
use rustix::time::{ClockId, clock_gettime};
use t3dd_base::{MonotonicClock, NS_PER_SECOND, Nanos};

use super::waiter::{
    ConductorWaiter, LatenessReader, LatenessWindow, WaitMethod, WaitPrecision, WakeCause,
    WakeHandle,
};

/// The word a futex wait sleeps on: a count of wakes, and whether the conductor sleeps, so
/// that a wake costs a system call only when it does.
#[derive(Debug, Default)]
pub(crate) struct FutexWord {
    wakes: AtomicU32,
    sleeping: AtomicBool,
}

impl FutexWord {
    /// Wakes the conductor: the count moves first, so that a wait about to begin sees it and
    /// returns at once; the system is called only when the conductor sleeps.
    #[inline]
    pub(crate) fn wake(&self) {
        self.wakes.fetch_add(1, Ordering::SeqCst);
        if self.sleeping.load(Ordering::SeqCst) {
            // An error (no waiter left) changes nothing: the count already moved.
            let _ = futex::wake(&self.wakes, futex::Flags::PRIVATE, 1);
        }
    }
}

/// The futex wait of the conductor: an absolute deadline on the monotonic clock of the
/// system, woken by its handle.
#[derive(Debug)]
pub struct FutexDeadlineWaiter {
    clock: MonotonicClock,
    word: Arc<FutexWord>,
    /// The count of wakes seen at the last return of a wait: a wake that came since, while
    /// the conductor was awake, makes the next wait return at once.
    seen: u32,
    handle: WakeHandle,
    window: LatenessWindow,
}

impl FutexDeadlineWaiter {
    /// A waiter: `clock` is the engine's, `window` the wakes its precision is measured over.
    /// Its handle wakes whichever thread waits on it: the conductor's.
    pub fn new(clock: MonotonicClock, window: NonZeroUsize) -> Self {
        Self::over(WakeHandle::of_current_thread(), clock, window)
    }

    /// The same, woken by `handle`, the conductor's, and its word: a wake given to the handle
    /// and not yet taken by the wait it replaces ends its first wait.
    pub(crate) fn over(handle: WakeHandle, clock: MonotonicClock, window: NonZeroUsize) -> Self {
        let word = Arc::clone(handle.futex_word());
        // The method written first: a wake that reads it moves the word from now on; one that
        // read the old method set the flag before, which the swap below sees
        // (`WakeTarget::wake_now`). Then the count read, then the flag taken: a wake whose count
        // came before the read set the flag before it, so that the swap sees it; one whose
        // count came after moves the word past `seen`. Either way the first wait returns at
        // once. Over a futex wait, a wake whose flag that wait took but whose count it had not
        // read yet would read here as seen: the method word raises the flag for it
        // (`sleeps_on_futex`, which raises it whenever the method was futex).
        handle.sleeps_on_futex(true);
        let mut seen = word.wakes.load(Ordering::SeqCst);
        if handle.woken().swap(false, Ordering::SeqCst) {
            seen = seen.wrapping_sub(1);
        }
        Self {
            clock,
            handle,
            word,
            seen,
            window: LatenessWindow::new(window),
        }
    }
}

impl FutexDeadlineWaiter {
    /// At each return of a wait: the wakes counted so far taken (`seen`), then the flag they
    /// set taken. The count read before the flag: a flag left set after the store was set by a
    /// wake whose count moves after the read, which the next futex wait sees anyway. A wake
    /// whose flag is taken here before its count moves stays in the word alone: a park made over
    /// the same handle after this wait never reads the word, so it raises the flag itself when it
    /// replaces this wait (`WakeHandle::sleeps_on_futex`), at the cost of one empty cycle at that
    /// change only.
    #[inline]
    fn take_wakes(&mut self) {
        self.seen = self.word.wakes.load(Ordering::SeqCst);
        self.handle.woken().store(false, Ordering::SeqCst);
    }
}

/// The instant `delay_ns` after `system`, an instant of the system's monotonic clock.
fn system_after(system: &Timespec, delay_ns: u64) -> Timespec {
    let second = u128::from(NS_PER_SECOND);
    let present = u128::try_from(system.tv_sec).unwrap_or(0) * second
        + u128::try_from(system.tv_nsec).unwrap_or(0);
    let at = present + u128::from(delay_ns);
    Timespec {
        tv_sec: Secs::try_from(at / second).unwrap_or(Secs::MAX),
        tv_nsec: Nsecs::try_from(at % second).unwrap_or(0),
    }
}

impl ConductorWaiter for FutexDeadlineWaiter {
    fn wait_until(&mut self, deadline: Option<Nanos>) -> WakeCause {
        // The deadline on the system's clock: one reading of each clock, back to back, the
        // gap carried over. The engine's is read first, so that the system's deadline is
        // never early: a wait never returns before the engine's deadline for that reason.
        let timeout = match deadline {
            Some(deadline) => {
                let now = self.clock.now();
                if now >= deadline {
                    // No wait took place: nothing to measure (`002-architecture-conducteur-et-lots.md` A9.8).
                    self.take_wakes();
                    return WakeCause::Deadline;
                }
                let system = clock_gettime(ClockId::Monotonic);
                Some(system_after(&system, deadline.0 - now.0))
            }
            None => None,
        };
        // Never read again here: a wake that came since the last return must end this wait
        // at once
        // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
        // A9.8).
        let seen = self.seen;
        self.word.sleeping.store(true, Ordering::SeqCst);
        // Returns at the deadline (timed out), on a wake, when the count moved before the
        // call (the system compares it with `seen`), or on a signal: each is a return of the
        // wait, said by the clock below, so the error itself is not read.
        let _ = futex::wait_bitset(
            &self.word.wakes,
            futex::Flags::PRIVATE,
            seen,
            timeout.as_ref(),
            NonZeroU32::MAX,
        );
        self.word.sleeping.store(false, Ordering::SeqCst);
        self.take_wakes();
        let after = self.clock.now();
        self.window.outcome(after, deadline)
    }

    fn wake_handle(&self) -> WakeHandle {
        self.handle.clone()
    }

    fn precision(&self) -> WaitPrecision {
        self.window.precision(WaitMethod::FutexDeadline)
    }

    fn lateness(&self) -> LatenessReader {
        self.window.reader(WaitMethod::FutexDeadline)
    }

    fn window_mut(&mut self) -> Option<&mut LatenessWindow> {
        Some(&mut self.window)
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::NanoDuration;

    use super::*;

    /// A wake that comes while the conductor is awake ends its next wait at once, with or
    /// without a deadline
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A9.8).
    #[test]
    fn futex_wake_before_wait_returns_at_once() {
        let clock = MonotonicClock::start();
        let Some(wakes) = NonZeroUsize::new(16) else {
            panic!("a window of wakes");
        };
        let mut waiter = FutexDeadlineWaiter::new(clock, wakes);
        let handle = waiter.wake_handle();
        // A far deadline, not none: a wait that missed the wake fails at it, never hangs.
        let far = clock.now().saturating_add(NanoDuration(10_000_000_000));
        handle.wake();
        assert_eq!(waiter.wait_until(Some(far)), WakeCause::Woken);
        assert!(clock.now() < far);
        handle.wake();
        assert_eq!(waiter.wait_until(Some(far)), WakeCause::Woken);
        assert!(clock.now() < far);
        // At a deadline, without a wake: on time, and measured (a signal may end a wait
        // early: it is waited again). A deadline already past when the wait begins, the thread
        // paused meanwhile, measures nothing: tried again until one is measured, a bounded
        // number of times, so that a measure that no longer counts fails rather than spins.
        for _ in 0..1_000 {
            if waiter.precision().samples > 0 {
                break;
            }
            let near = clock.now().saturating_add(NanoDuration(2_000_000));
            let mut cause = waiter.wait_until(Some(near));
            while cause == WakeCause::Woken && clock.now() < near {
                cause = waiter.wait_until(Some(near));
            }
            assert_eq!(cause, WakeCause::Deadline);
            assert!(clock.now() >= near);
        }
        assert_eq!(
            waiter.precision().samples,
            1,
            "a wait at a deadline measured, in 1 000 tries"
        );
        assert_eq!(waiter.precision().method, WaitMethod::FutexDeadline);
    }
}
