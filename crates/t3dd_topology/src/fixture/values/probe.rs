//! The values of the tests of the topology, part of the one table of the folder `values`:
//! the values the scheduler declares for the speed probe and the measure of the ratio of the
//! levels (`task.throttle.*`), written here once for the tests only, and kept equal to the
//! declarations by a test of `t3dd_tasks`
//! (`the_values_of_the_tests_of_the_topology_are_the_defaults`). Taken only by the programs
//! that read it.

/// The runs of a length of the probe (`task.throttle.calibration_runs`).
pub const CALIBRATION_RUNS: u32 = 5;
