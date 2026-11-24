//! The wait of the conductor under Linux and Android, taken if the measure of the wait asks
//! for it (`docs/design/frame.md` §3.16 point 7, amendment 8 point 11): a futex wait with an
//! **absolute** deadline on the monotonic clock of the system (`FUTEX_WAIT_BITSET`, whose
//! timeout is absolute and read on `CLOCK_MONOTONIC`), woken by a futex wake. Safe functions
//! of `rustix` only; no thread more, no spin.
//!
//! The instants of the engine (`Nanos`) have their own origin: each wait converts its
//! deadline once, by one reading of each clock, to the clock of the system.

use core::num::NonZeroU32;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use rustix::thread::futex;
use rustix::thread::{Nsecs, Secs, Timespec};
use rustix::time::{ClockId, clock_gettime};
use t3dd_base::{MonotonicClock, Nanos};

use super::waiter::{
    ConductorWaiter, LatenessWindow, WaitMethod, WaitPrecision, WakeCause, WakeHandle,
};

/// Nanoseconds in a second: a unit, to split an instant of the system clock.
const NS_PER_SECOND: u128 = 1_000_000_000;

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
    handle: WakeHandle,
    window: LatenessWindow,
}

impl FutexDeadlineWaiter {
    /// A waiter: `clock` is the engine's, `window` the wakes its precision is measured over.
    /// Its handle wakes whichever thread waits on it: the conductor's.
    pub fn new(clock: MonotonicClock, window: usize) -> Self {
        let word = Arc::new(FutexWord::default());
        Self {
            clock,
            handle: WakeHandle::of_futex(Arc::clone(&word)),
            word,
            window: LatenessWindow::new(window),
        }
    }

    /// The instant of the system's monotonic clock at the engine's `deadline`: one reading
    /// of each clock, the gap carried over; at least the system's present.
    fn system_deadline(&self, deadline: Nanos) -> Timespec {
        let system = clock_gettime(ClockId::Monotonic);
        let engine = self.clock.now();
        let present = u128::try_from(system.tv_sec).unwrap_or(0) * NS_PER_SECOND
            + u128::try_from(system.tv_nsec).unwrap_or(0);
        let at = present + u128::from(deadline.0.saturating_sub(engine.0));
        Timespec {
            tv_sec: Secs::try_from(at / NS_PER_SECOND).unwrap_or(Secs::MAX),
            tv_nsec: Nsecs::try_from(at % NS_PER_SECOND).unwrap_or(0),
        }
    }
}

impl ConductorWaiter for FutexDeadlineWaiter {
    fn wait_until(&mut self, deadline: Option<Nanos>) -> WakeCause {
        if let Some(deadline) = deadline {
            let now = self.clock.now();
            if now >= deadline {
                self.window.record(now.0 - deadline.0);
                return WakeCause::Deadline;
            }
        }
        let seen = self.word.wakes.load(Ordering::SeqCst);
        self.word.sleeping.store(true, Ordering::SeqCst);
        let timeout = deadline.map(|deadline| self.system_deadline(deadline));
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
        let after = self.clock.now();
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
        self.window.precision(WaitMethod::FutexDeadline)
    }
}
