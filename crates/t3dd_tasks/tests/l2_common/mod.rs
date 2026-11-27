//! What the tests of lot L2 share: the bound of time within which a test moves forward, the
//! wait for a condition under that bound, machines given rather than read, and the
//! settings of a test with the probe off.

use core::cell::RefCell;
use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::sync::{Arc, mpsc};
use std::time::Instant;

use t3dd_tasks::SchedulerConfig;
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

/// The bound of time of one step of a test — a wait that came, a cycle done: past it without
/// a step, the test fails instead of hanging.
pub const LIMIT: Duration = Duration::from_secs(60);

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

/// The pause between two tries of `until`: the test leaves the cores to what it waits for.
const POLL: Duration = Duration::from_millis(1);

/// Waits until `done`, a millisecond between two tries, at most `LIMIT`: whether it came.
/// A wait that came is a step of the test.
pub fn until(mut done: impl FnMut() -> bool) -> bool {
    let started = Instant::now();
    while !done() {
        if started.elapsed() > LIMIT {
            return false;
        }
        std::thread::sleep(POLL);
    }
    progressed();
    true
}

/// A machine given rather than read: one level per `(label, cores)`.
pub fn levels(levels: &[(&str, u16)]) -> CpuTopology {
    let levels = levels
        .iter()
        .map(|&(label, cores)| LevelDescription::cores(label, cores))
        .collect();
    let description = TopologyDescription::of_levels(levels, 128, 16_384);
    match CpuTopology::from_description(&description) {
        Ok(topology) => topology,
        Err(error) => panic!("a test topology: {error}"),
    }
}

/// A machine of `cores` cores of one level, given rather than read.
pub fn one_level(cores: u16) -> CpuTopology {
    levels(&[("Performance", cores)])
}

/// The settings of a test: the probe off (its own tests turn it on).
pub fn quiet_config() -> SchedulerConfig {
    let mut config = SchedulerConfig::default();
    config.throttle.probe = false;
    config
}
