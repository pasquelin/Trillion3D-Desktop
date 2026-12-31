//! The values of the tests of the topology, part of the one table of the folder `values`:
//! the values the scheduler declares for the speed probe and the measure of the ratio of the
//! levels (`task.throttle.*`), written here once for the tests only, and kept equal to the
//! declarations by a test of `t3dd_tasks`
//! (`the_values_of_the_tests_of_the_topology_are_the_defaults`). Taken only by the programs
//! that read it.

/// The runs of a length of the probe (`task.throttle.calibration_runs`).
pub const CALIBRATION_RUNS: u32 = 5;

/// The steps of the clock a run of the loop lasts at least
/// (`task.throttle.min_resolution_multiple`).
pub const MIN_RESOLUTION_MULTIPLE: u32 = 100;

/// The shortest length of the loop, the low bound of `task.throttle.probe_iterations`.
pub const LEAST_ITERATIONS: u32 = 256;

/// The longest length of the loop, the high bound of `task.throttle.probe_iterations`.
pub const MOST_ITERATIONS: u32 = 1_048_576;

/// The margin of the factor above the ratio of the levels (`task.throttle.factor_margin`).
pub const FACTOR_MARGIN: f64 = 0.25;

/// Past this many times the duration expected, a loop of the measure was interrupted
/// (`task.throttle.level_interrupt_factor`).
pub const LEVEL_INTERRUPT_FACTOR: f64 = 2.0;

/// The fewest durations a participant keeps (`task.throttle.level_least_durations`).
pub const LEVEL_LEAST_DURATIONS: u32 = 64;

/// The length of the saturated measure, in milliseconds
/// (`task.throttle.level_calibration_ms`).
pub const LEVEL_CALIBRATION_MS: u32 = 20;
