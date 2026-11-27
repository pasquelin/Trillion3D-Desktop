//! The values of the tests of the topology: the defaults the scheduler declares for
//! `task.rule.*`, `task.topology.same_level_ratio` and `task.throttle.calibration_runs`. The
//! crate is under the scheduler and cannot read its declarations: they are written here once,
//! for the tests only, read by the unit tests (`fixture`) and the integration tests
//! (`tests/common`); a test of `t3dd_tasks` keeps them equal to the declarations
//! (`the_values_of_the_tests_of_the_topology_are_the_defaults`). The file that takes this one
//! names `WorkerRules` for it.

use super::WorkerRules;

/// The values of the rule of the workers (`task.rule.*`).
pub const DESIGN_RULES: WorkerRules = WorkerRules {
    frame_min_share: 0.5,
    service_min_share: 1.0 / 16.0,
    fast_level_min_capacity: 0.6,
    blocking_share: 0.5,
    count_hardware_threads: false,
};

/// The ratio of one level (`task.topology.same_level_ratio`).
pub const SAME_LEVEL_RATIO: f64 = 0.9;

/// The runs of a length of the probe (`task.throttle.calibration_runs`).
pub const CALIBRATION_RUNS: u32 = 5;

// Every value is read in each program that takes this file, whichever of them it uses.
const _: () = {
    let _ = (DESIGN_RULES, SAME_LEVEL_RATIO, CALIBRATION_RUNS);
};
