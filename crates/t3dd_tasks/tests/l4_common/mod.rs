//! What the tests of lot L4 share: the bound of time, the wait for a condition, machines given
//! rather than read, and the settings of a test with the probe off.

use core::time::Duration;
use std::sync::mpsc;
use std::time::Instant;

use t3dd_tasks::SchedulerConfig;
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

/// The pause between two tries of `until`.
const POLL: Duration = Duration::from_millis(1);

/// The bound of a wait for a condition: shorter than `LIMIT`, so that a condition never met
/// fails with its own message.
pub const UNTIL_LIMIT: Duration = Duration::from_secs(60);

/// Waits until `done`, a millisecond between two tries, at most `UNTIL_LIMIT`: whether it came.
pub fn until(mut done: impl FnMut() -> bool) -> bool {
    let started = Instant::now();
    while !done() {
        if started.elapsed() > UNTIL_LIMIT {
            return false;
        }
        std::thread::sleep(POLL);
    }
    true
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

/// The settings of a test with `frame` workers of frame and `service` of service, the probe
/// off.
pub fn workers(frame: u32, service: u32) -> SchedulerConfig {
    let mut config = SchedulerConfig::default();
    config.throttle.probe = false;
    config.frame_workers = t3dd_tasks::Count::Set(frame);
    config.service_workers = t3dd_tasks::Count::Set(service);
    config
}
