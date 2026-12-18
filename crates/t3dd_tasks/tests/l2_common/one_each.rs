//! The settings of a test with one worker of each family, apart from the rest of `l2_common` so
//! that only the test programs that start such a scheduler take them; a program that includes
//! it by `#[path]` declares `mod l2_common` too.

use crate::l2_common::quiet_config;
use t3dd_tasks::{Count, SchedulerConfig};

/// The settings of a test with one frame worker and one worker of service, the probe off
/// (`quiet_config`): the configuration, which a test may change further before its start.
pub fn one_each_config() -> SchedulerConfig {
    let mut config = quiet_config();
    config.frame_workers = Count::Set(1);
    config.service_workers = Count::Set(1);
    config
}
