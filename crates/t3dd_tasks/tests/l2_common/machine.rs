//! The machines given rather than read and the settings of a test with the probe off, apart
//! from the rest of `l2_common` so that a test program that needs only them — one that counts
//! the allocations of the process — takes only them.

use t3dd_tasks::SchedulerConfig;
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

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
