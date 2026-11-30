//! What the programs of the rest of the loop share: the waker the journal is given, which
//! counts its wakes, and the drain of every ring. Each of these programs holds one test: the
//! waker of the log, and its mark "wake armed", are the process's.

use core::sync::atomic::{AtomicU32, Ordering};
use core::time::Duration;
use std::sync::Arc;
use std::task::{Wake, Waker};
use std::time::Instant;

/// The waker the journal is given: counts each wake, then passes it on to the loop's waker,
/// if there is one.
pub struct CountedWakes {
    wakes: AtomicU32,
    then: Option<Waker>,
}

impl CountedWakes {
    /// A waker that counts, and passes each wake on to `then`.
    pub fn new(then: Option<Waker>) -> Arc<Self> {
        Arc::new(Self {
            wakes: AtomicU32::new(0),
            then,
        })
    }

    /// The wakes so far.
    pub fn count(&self) -> u32 {
        self.wakes.load(Ordering::Acquire)
    }
}

impl Wake for CountedWakes {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.wakes.fetch_add(1, Ordering::AcqRel);
        if let Some(then) = &self.then {
            then.wake_by_ref();
        }
    }
}

/// Gives the journal `wakes` as its waker: once in a program.
pub fn give_waker(wakes: &Arc<CountedWakes>) {
    assert_eq!(
        t3dd_journal::set_idle_waker(Waker::from(Arc::clone(wakes))),
        Ok(())
    );
}

/// Drains the rings until none holds a record, failing once `bound` passed since `started`.
pub fn drain_everything(started: Instant, bound: Duration) {
    while t3dd_journal::any_ring_pending() {
        assert!(started.elapsed() < bound, "the rings were never drained");
        t3dd_journal::drain();
    }
}
