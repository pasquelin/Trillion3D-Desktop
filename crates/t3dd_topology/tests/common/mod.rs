//! What the tests of the crate share: the values of the rule the design declares, written
//! once. The crate is under the scheduler, which declares them (`task.rule.*`), and cannot
//! read them.

use t3dd_topology::WorkerRules;

/// The values of the rule the design declares (`task.rule.*`).
pub const RULES: WorkerRules = WorkerRules {
    frame_min_share: 0.5,
    service_min_share: 1.0 / 16.0,
    fast_level_min_capacity: 0.6,
    blocking_share: 0.5,
    count_hardware_threads: false,
};
