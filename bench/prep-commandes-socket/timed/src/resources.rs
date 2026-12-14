//! The counters of the host's resources over the timed round trips: written once, written by the
//! measured program and read by its command (`#[path]`).

/// The host's CPU time in user mode, in ns.
pub const USER_NS: &str = "host_user_ns";
/// Its CPU time in the system, in ns.
pub const SYSTEM_NS: &str = "host_system_ns";
/// Its voluntary context switches.
pub const VOLUNTARY_SWITCHES: &str = "host_voluntary_switches";
/// Its involuntary context switches.
pub const INVOLUNTARY_SWITCHES: &str = "host_involuntary_switches";
/// The wakes of its wait for events, counted by form B only.
pub const POLL_WAKES: &str = "host_poll_wakes";
