//! A waiter written outside the crate, which the tests of the state of the loop and of the stages
//! in play share: it parks the thread until the deadline, is woken by its handle, and keeps its
//! own window of lateness. Included by the programs that use it, beside `l2_common`.

use t3dd_base::{MonotonicClock, Nanos};
use t3dd_frame::conductor::{
    ConductorWaiter, LatenessReader, LatenessWindow, WaitMethod, WaitPrecision, WakeCause,
    WakeHandle,
};

/// A waiter that parks the thread until its deadline and is woken by `handle`; it says through
/// its window how late it woke.
pub struct ParkedWaiter {
    /// The clock it reads.
    pub clock: MonotonicClock,
    /// What wakes it.
    pub handle: WakeHandle,
    /// Its window of lateness.
    pub window: LatenessWindow,
}

impl ConductorWaiter for ParkedWaiter {
    fn wait_until(&mut self, deadline: Option<Nanos>) -> WakeCause {
        let Some(deadline) = deadline else {
            std::thread::park();
            return WakeCause::Woken;
        };
        let now = self.clock.now();
        if now < deadline {
            std::thread::park_timeout(core::time::Duration::from_nanos(deadline.0 - now.0));
        }
        self.window.outcome(self.clock.now(), Some(deadline))
    }

    fn wake_handle(&self) -> WakeHandle {
        self.handle.clone()
    }

    fn precision(&self) -> WaitPrecision {
        self.window.precision(WaitMethod::Park)
    }

    fn lateness(&self) -> LatenessReader {
        self.window.reader(WaitMethod::Park)
    }
}
