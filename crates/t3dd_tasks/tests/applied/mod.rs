//! A configuration applied to a scheduler in a test, a refusal failing the test, written once for
//! the test programs `l5_commands`, `l5_no_allocation`, `l5_panic_stack` and `priming`.

use t3dd_tasks::{Scheduler, SchedulerConfig};
use t3dd_topology::CpuTopology;

/// `config` applied to `scheduler` on `topology`; a refusal fails the test, said.
pub fn applied(scheduler: &Scheduler, config: &SchedulerConfig, topology: &CpuTopology) {
    if let Err(error) = scheduler.apply(config, topology) {
        panic!("{error}");
    }
}
