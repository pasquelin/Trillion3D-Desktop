//! What the tests of the crate share.

use t3dd_tasks::{Count, Scheduler, SchedulerConfig};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

/// A scheduler that starts no worker, on a machine given rather than read: a trial that needs
/// only the dedicated threads of its producers.
pub(crate) fn threads_only_scheduler() -> Result<Scheduler, Box<dyn std::error::Error>> {
    let mut config = SchedulerConfig::default();
    config.throttle.probe = false;
    config.frame_workers = Count::Set(0);
    config.service_workers = Count::Set(0);
    config.max_participants = Count::Set(*t3dd_tasks::TaskSettings::MAX_PARTICIPANTS_RANGE.start());
    let description = TopologyDescription::of_levels(
        vec![LevelDescription::cores("Performance", 2)],
        128,
        16_384,
    );
    let topology = CpuTopology::from_description(&description)?;
    Ok(Scheduler::start(&config, &topology)?)
}
