//! What the tests of lot L4 share: the bound of time, the wait for a condition, and machines
//! given rather than read (the settings of the workers are in `workers`).

use core::time::Duration;
use std::sync::mpsc;

use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

/// The bound of time of a test: past it, the test fails instead of hanging.
pub const LIMIT: Duration = Duration::from_secs(120);

/// Runs `body` on a thread of its own, and fails if it does not end within `LIMIT`; failed
/// on that thread, it fails with the same message.
pub fn within<T: Send + 'static>(body: impl FnOnce() -> T + Send + 'static) -> T {
    let (sender, receiver) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        let _ = sender.send(body());
    });
    match receiver.recv_timeout(LIMIT) {
        Ok(value) => value,
        Err(mpsc::RecvTimeoutError::Disconnected) => match thread.join() {
            Err(payload) => std::panic::resume_unwind(payload),
            Ok(()) => panic!("the test ended without its result"),
        },
        Err(mpsc::RecvTimeoutError::Timeout) => panic!("the test did not end within {LIMIT:?}"),
    }
}

/// The bound of a wait for a condition: shorter than `LIMIT`, so that a condition never met
/// fails with its own message.
pub const UNTIL_LIMIT: Duration = Duration::from_secs(60);

/// Waits until `done`, at most `UNTIL_LIMIT` (`poll`): whether it came.
pub fn until(done: impl FnMut() -> bool) -> bool {
    crate::poll::until_within(UNTIL_LIMIT, done)
}

/// A machine of `cores` cores of one level, given rather than read.
pub fn one_level(cores: u16) -> CpuTopology {
    let description = TopologyDescription::of_levels(
        vec![LevelDescription::cores("Performance", cores)],
        128,
        16_384,
    );
    match CpuTopology::from_description(&description) {
        Ok(topology) => topology,
        Err(error) => panic!("a test topology: {error}"),
    }
}
