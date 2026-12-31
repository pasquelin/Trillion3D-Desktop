//! The values of the tests of the topology, part of the one table of the folder `values`:
//! the defaults the scheduler declares for `task.rule.*`. The crate is under the scheduler
//! and cannot read its declarations: they are written here once, for the tests only; a test of
//! `t3dd_tasks` keeps them equal to the declarations
//! (`the_values_of_the_tests_of_the_topology_are_the_defaults`). Each file of the folder is
//! taken only by the programs that read it; the program that takes this one names
//! `WorkerRules` at its root.

use crate::WorkerRules;

/// The values of the rule of the workers (`task.rule.*`).
pub const DESIGN_RULES: WorkerRules = WorkerRules {
    frame_min_share: 0.5,
    service_min_share: 1.0 / 16.0,
    fast_level_min_capacity: 0.6,
    blocking_share: 0.5,
    count_hardware_threads: false,
};
