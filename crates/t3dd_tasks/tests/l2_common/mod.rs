//! What the tests of lot L2 share: the bound of time within which a test moves forward, the
//! wait for a condition under that bound, machines given rather than read, and the
//! settings of a test with the probe off (`machine`).

mod machine;

use core::cell::RefCell;
use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::sync::{Arc, mpsc};

// Whole: each program takes only the machines it needs.
pub use machine::*;

/// The bound of time of one step of a test — a wait that came, a cycle done —, the bound of a
/// wait of the tests of every crate: past it without a step, the test fails instead of hanging.
pub const LIMIT: Duration = t3dd_base::test_support::TEST_WAIT_LIMIT;

thread_local! {
    /// The steps the test of this thread made, read by the watch of `within`.
    static STEPS: RefCell<Option<Arc<AtomicU64>>> = const { RefCell::new(None) };
}

/// The test of this thread made a step: the watch of `within` gives it `LIMIT` more.
pub fn progressed() {
    STEPS.with(|steps| {
        if let Some(steps) = &*steps.borrow() {
            steps.fetch_add(1, Ordering::Relaxed);
        }
    });
}

/// Runs `body` on a thread of its own, and fails if it makes no step (`progressed`, each
/// wait of `until` that came) within `LIMIT`; failed on that thread, it fails with the same
/// message. The watch looks once per `LIMIT`: a hang right after a step fails between `LIMIT`
/// and twice `LIMIT`; a test that moves forward on a loaded machine, slower than alone, is
/// never failed by the sum of its waits.
pub fn within<T: Send + 'static>(body: impl FnOnce() -> T + Send + 'static) -> T {
    let (sender, receiver) = mpsc::channel();
    let steps = Arc::new(AtomicU64::new(0));
    let counted = Arc::clone(&steps);
    let thread = std::thread::spawn(move || {
        STEPS.with(|steps| *steps.borrow_mut() = Some(counted));
        let _ = sender.send(body());
    });
    let mut seen = steps.load(Ordering::Relaxed);
    loop {
        match receiver.recv_timeout(LIMIT) {
            Ok(value) => return value,
            Err(mpsc::RecvTimeoutError::Disconnected) => match thread.join() {
                Err(payload) => std::panic::resume_unwind(payload),
                Ok(()) => panic!("the test ended without its result"),
            },
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let now = steps.load(Ordering::Relaxed);
                assert!(now != seen, "the test made no step within {LIMIT:?}");
                seen = now;
            }
        }
    }
}

/// Waits until `done`, at most `LIMIT` (`poll`): whether it came. A wait that came is a step
/// of the test.
pub fn until(done: impl FnMut() -> bool) -> bool {
    let came = crate::poll::until_within(LIMIT, done);
    if came {
        progressed();
    }
    came
}
