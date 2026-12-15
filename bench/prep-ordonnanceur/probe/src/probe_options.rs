//! The options the command gives the probe, and the settings the probe's words name, which the
//! probe reads and the command writes (`#[path]`): written once.

/// The probes per phase; given, the probe plays its part.
pub const COUNT: &str = "probe-count";
/// The iterations of a probe's loop, as declared.
pub const ITERATIONS: &str = "probe-iterations";
/// The resolutions of the clock a probe lasts at least.
pub const RESOLUTION_MULTIPLE: &str = "probe-resolution-multiple";
/// The runs of the calibration.
pub const CALIBRATION_RUNS: &str = "probe-calibration-runs";
/// The most iterations the calibration may reach.
pub const MOST_ITERATIONS: &str = "probe-most-iterations";
/// The interval between two probes.
pub const INTERVAL_MS: &str = "probe-interval-ms";
/// The warm slice before a probe.
pub const WARM_US: &str = "probe-warm-us";
/// The confirmations of a verdict.
pub const CONFIRMATIONS: &str = "probe-confirmations";
/// The margin between the levels of cores.
pub const LEVELS_MARGIN: &str = "probe-levels-margin";
/// The duration of the saturated measure of the ratio of the levels.
pub const LEVEL_CALIBRATION_MS: &str = "probe-level-calibration-ms";
/// The rule that tells an interrupted loop of the saturated measure.
pub const INTERRUPT_FACTOR: &str = "probe-interrupt-factor";
/// The fewest durations a participant of the saturated measure keeps.
pub const LEVEL_LEAST_DURATIONS: &str = "probe-level-least-durations";
/// The most bytes the rooms of its participants take together.
pub const LEVEL_MOST_ROOM_BYTES: &str = "probe-level-most-room-bytes";
/// The ratio of the levels given by another run.
pub const LEVEL_RATIO: &str = "probe-level-ratio";
/// Where that ratio was read.
pub const LEVEL_RATIO_SOURCE: &str = "probe-level-ratio-source";
/// The iterations of the reference given by another run.
pub const REFERENCE_ITERATIONS: &str = "probe-reference-iterations";
/// The best duration of that reference.
pub const REFERENCE_NS: &str = "probe-reference-ns";
/// Where that reference was read.
pub const REFERENCE_SOURCE: &str = "probe-reference-source";
/// The starts of the comparison of the calm run.
pub const LEVEL_STARTS: &str = "probe-level-starts";
/// The long measure of that comparison.
pub const LEVEL_LONG_CALIBRATION_MS: &str = "probe-level-long-calibration-ms";
/// The pause between two starts.
pub const LEVEL_START_PAUSE_MS: &str = "probe-level-start-pause-ms";

/// The share of a period the waker of B4 spins, as the denominator of a fraction of it.
pub const SPIN_FRACTION_DENOMINATOR: &str = "spin-fraction-denominator";

/// The setting of the duration of the saturated measure, as the probe's words name it.
pub const LEVEL_CALIBRATION_SETTING: &str = "PROBE_LEVEL_CALIBRATION_MS";
/// The setting of the fewest durations a participant keeps.
pub const LEVEL_LEAST_DURATIONS_SETTING: &str = "PROBE_LEVEL_LEAST_DURATIONS";
/// The setting of the most bytes of the rooms.
pub const LEVEL_MOST_ROOM_BYTES_SETTING: &str = "PROBE_LEVEL_MOST_ROOM_BYTES";
