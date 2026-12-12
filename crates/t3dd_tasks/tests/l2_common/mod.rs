//! What the tests of lot L2 share: the bound of time within which a test moves forward, the
//! wait for a condition under that bound, machines given rather than read, and the
//! settings of a test with the probe off (`machine`).

mod machine;

use core::cell::RefCell;
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use t3dd_base::test_support::TEST_WAIT_LIMIT;

// Whole: each program takes only the machines it needs.
pub use machine::*;

thread_local! {
    /// The steps the test of this thread made, read by the watch of `within`.
    static STEPS: RefCell<Option<Arc<AtomicU64>>> = const { RefCell::new(None) };
}

/// The test of this thread made a step: the watch of `within` gives it `TEST_WAIT_LIMIT` more.
pub fn progressed() {
    STEPS.with(|steps| {
        if let Some(steps) = &*steps.borrow() {
            steps.fetch_add(1, Ordering::Relaxed);
        }
    });
}

/// Runs `body` on a thread of its own, and fails if it makes no step (`progressed`, each wait of
/// `until` that came) within `TEST_WAIT_LIMIT`; failed on that thread, it fails with the same
/// message. The watch looks once per `TEST_WAIT_LIMIT`: a hang right after a step fails between
/// `TEST_WAIT_LIMIT` and twice `TEST_WAIT_LIMIT`; a test that moves forward on a loaded machine,
/// slower than alone, is never failed by the sum of its waits.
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
        match receiver.recv_timeout(TEST_WAIT_LIMIT) {
            Ok(value) => return value,
            Err(mpsc::RecvTimeoutError::Disconnected) => match thread.join() {
                Err(payload) => std::panic::resume_unwind(payload),
                Ok(()) => panic!("the test ended without its result"),
            },
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let now = steps.load(Ordering::Relaxed);
                assert!(
                    now != seen,
                    "the test made no step within {TEST_WAIT_LIMIT:?}"
                );
                seen = now;
            }
        }
    }
}

/// Waits until `done`, at most `TEST_WAIT_LIMIT` (`poll`): whether it came. A wait that came is a
/// step of the test.
pub fn until(done: impl FnMut() -> bool) -> bool {
    let came = crate::poll::until_within(TEST_WAIT_LIMIT, done);
    if came {
        progressed();
    }
    came
}
