//! What the tests of the crate share.

use t3dd_base::Nanos;
use t3dd_tasks::{Count, Scheduler, SchedulerConfig};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

use crate::record::InputRecord;
use crate::ring::InputRings;

/// What a test gives back: a failure is said by its message.
pub(crate) type Outcome<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Fixed (structure): the looks a test gives a thread to end. Only a thread that never ends
/// reaches it: a slow machine does not change the result.
pub(crate) const LOOKS: usize = 100_000_000;

/// A machine given rather than read: one level of `cores` cores.
pub(crate) fn given_machine(cores: u16) -> Outcome<CpuTopology> {
    let description = TopologyDescription::of_levels(
        vec![LevelDescription::cores("Performance", cores)],
        128,
        16_384,
    );
    Ok(CpuTopology::from_description(&description)?)
}

/// A scheduler that starts no worker, on a machine given rather than read: a trial that needs
/// only the dedicated threads of its producers.
pub(crate) fn threads_only_scheduler() -> Outcome<Scheduler> {
    let mut config = SchedulerConfig::default();
    config.throttle.probe = false;
    config.frame_workers = Count::Set(0);
    config.service_workers = Count::Set(0);
    config.max_participants = Count::Set(*t3dd_tasks::TaskSettings::MAX_PARTICIPANTS_RANGE.start());
    Ok(Scheduler::start(&config, &given_machine(2)?)?)
}

/// Every record a drain of `rings` at `now` hands over.
pub(crate) fn drained(rings: &mut InputRings, now: u64) -> Vec<InputRecord> {
    let mut seen = Vec::new();
    rings.drain(Nanos(now), &mut |record| seen.push(*record));
    seen
}
