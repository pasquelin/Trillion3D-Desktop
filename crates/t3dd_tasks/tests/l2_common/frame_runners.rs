//! The settings of a test that says who runs the frame bands, apart from the rest of `l2_common`
//! so that only the test programs that start such a scheduler take them; a program that includes
//! it by `#[path]` imports `quiet_config` at its root.

use crate::quiet_config;
use t3dd_tasks::{Choice, Count, SchedulerConfig};

/// The settings of a test with one frame worker the service never helps, the probe off
/// (`quiet_config`).
pub fn one_frame_worker_alone() -> SchedulerConfig {
    let mut config = quiet_config();
    config.frame_workers = Count::Set(1);
    config.service_helps_frame = Choice::Off;
    config
}

/// The settings of a test with no frame worker and one worker of service, which runs the frame
/// bands.
pub fn service_runs_the_frame() -> SchedulerConfig {
    let mut config = SchedulerConfig::for_tests(0, 1);
    config.service_helps_frame = Choice::On;
    config
}
