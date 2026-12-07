//! The run of a test body on a thread of its own under a bound of time, written once for the
//! commons of the lots (`l3_common`, `l4_common`, and `l5_common/bound.rs` by its path), each
//! of which gives its own bound.

use core::time::Duration;
use std::sync::mpsc;

/// Runs `body` on a thread of its own, and fails if it does not end within `limit`; failed on
/// that thread, it fails with the same message.
pub fn within_limit<T: Send + 'static>(
    limit: Duration,
    body: impl FnOnce() -> T + Send + 'static,
) -> T {
    let (sender, receiver) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        let _ = sender.send(body());
    });
    match receiver.recv_timeout(limit) {
        Ok(value) => value,
        Err(mpsc::RecvTimeoutError::Disconnected) => match thread.join() {
            Err(payload) => std::panic::resume_unwind(payload),
            Ok(()) => panic!("the test ended without its result"),
        },
        Err(mpsc::RecvTimeoutError::Timeout) => panic!("the test did not end within {limit:?}"),
    }
}
