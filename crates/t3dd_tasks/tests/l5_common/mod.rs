//! What the test programs of lot L5 share: a bound of time on every test, a machine given
//! rather than read, a scheduler held as the facade holds it, and a
//! registry with the commands `task.*`, the scheduler published when given.

pub mod bound;

use std::sync::Arc;

use t3dd_command::Registry;
use t3dd_command::test_support::test_registry;
use t3dd_tasks::{Scheduler, SchedulerConfig, SchedulerHandle, TASK_SET};
use t3dd_topology::CpuTopology;

pub use t3dd_topology::test_support::one_level_machine as one_level;

/// A scheduler of `config` on `topology`, held as the facade holds it.
pub fn start(config: &SchedulerConfig, topology: &CpuTopology) -> Arc<Scheduler> {
    match Scheduler::start(config, topology) {
        Ok(scheduler) => Arc::new(scheduler),
        Err(error) => panic!("the scheduler starts: {error}"),
    }
}

/// A registry with the commands `task.*`, and the scheduler published when given.
pub fn registry(scheduler: Option<&Arc<Scheduler>>) -> Registry {
    let published: Vec<Box<dyn core::any::Any + Send + Sync>> = scheduler
        .map(|scheduler| Box::new(SchedulerHandle::new(scheduler)) as _)
        .into_iter()
        .collect();
    test_registry(&[&TASK_SET], published).unwrap_or_else(|said| panic!("{said}"))
}
