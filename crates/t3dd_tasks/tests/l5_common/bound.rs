//! The bound of time of every test of lot L5, apart from the rest of `l5_common` so that a
//! test program that needs only the bound takes only it.

use core::time::Duration;
use std::sync::mpsc;

/// The bound of time of a test: past it, the test fails instead of hanging.
pub const LIMIT: Duration = Duration::from_secs(60);

/// Runs `body` on a thread of its own, and fails if it does not end within `LIMIT`; what it
/// gives back.
pub fn within<T: Send + 'static>(body: impl FnOnce() -> T + Send + 'static) -> T {
    let (sender, receiver) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        let made = body();
        let _ = sender.send(());
        made
    });
    match receiver.recv_timeout(LIMIT) {
        Ok(()) => match thread.join() {
            Ok(made) => made,
            Err(payload) => std::panic::resume_unwind(payload),
        },
        Err(mpsc::RecvTimeoutError::Disconnected) => match thread.join() {
            Err(payload) => std::panic::resume_unwind(payload),
            Ok(_) => panic!("the test ended without its result"),
        },
        Err(mpsc::RecvTimeoutError::Timeout) => panic!("the test did not end within {LIMIT:?}"),
    }
}
