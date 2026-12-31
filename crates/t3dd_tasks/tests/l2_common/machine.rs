//! The machines given rather than read and the settings of a test with the probe off, apart
//! from the rest of `l2_common` so that a test program that needs only them — one that counts
//! the allocations of the process — takes only them.

use t3dd_tasks::SchedulerConfig;

/// A machine of `cores` cores of one level, given rather than read.
pub use t3dd_topology::test_support::one_level_machine as one_level;

/// The settings of a test: the probe off (its own tests turn it on).
pub fn quiet_config() -> SchedulerConfig {
    let mut config = SchedulerConfig::default();
    config.throttle.probe = false;
    config
}
