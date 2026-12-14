//! The fields of a series that the measured program writes and the rules of the command read
//! (`#[path]`): written once.

/// The mean cost of a call of the waker, less the same mean of the empty clock pairs, in ns.
pub const WAKER_COST_MEAN: &str = "waker_cost_mean_less_clock_ns";
/// The mean of the lowest share of those calls, less the clock, in ns.
pub const WAKER_COST_LOWEST_MEAN: &str = "waker_cost_lowest_mean_less_clock_ns";
/// The CPU time of the process per second of the sleeper, in ns.
pub const PROCESS_CPU_PER_SECOND: &str = "process_cpu_ns_per_second";
/// The thermal pressure before a series.
pub const THERMAL_BEFORE: &str = "thermal_pressure_level_before";
/// The thermal pressure after it.
pub const THERMAL_AFTER: &str = "thermal_pressure_level_after";
