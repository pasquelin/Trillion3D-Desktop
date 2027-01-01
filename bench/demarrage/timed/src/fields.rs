//! The words the bench's command and its measured program share: the settings of a launch and the
//! fields of its result, one file for both.

/// The setting: what the launch measures, [`START`] or [`STOPWATCH`].
pub const PART: &str = "part";
/// The part: a game started, until its measures of the machine ended.
pub const START: &str = "start";
/// The part: the stopwatch alone, before and after its calibration.
pub const STOPWATCH: &str = "stopwatch";
/// The setting: the folder of cache given to the game.
pub const CACHE: &str = "cache";
/// The setting: the most the measures of the machine are waited for, in milliseconds.
pub const WAIT_LIMIT_MS: &str = "wait_limit_ms";
/// The setting: the calls of the stopwatch of a sample.
pub const CALLS: &str = "calls";
/// The setting: the samples of each way of calling the stopwatch.
pub const SAMPLES: &str = "samples";

/// The field: from the entry of the program to the declaration of its module, in milliseconds.
pub const DECLARED_MS: &str = "declared_ms";
/// The field: from the entry of the program to the installation of its module, in milliseconds.
pub const INSTALLED_MS: &str = "installed_ms";
/// The field: from the entry of the program to the first service of its module, in milliseconds.
pub const SERVED_MS: &str = "served_ms";
/// The field: from the entry of the program to the calibration seen done, in milliseconds.
pub const CALIBRATED_MS: &str = "calibrated_ms";
/// The field: from the entry of the program to the saturation of the copies told, in milliseconds.
pub const COPIES_MS: &str = "copies_ms";
/// The field: the threads past which a copy saturates, as told.
pub const COPIES_THREADS: &str = "copies_threads";

/// The field: how long the calibration holds the thread that makes it, in milliseconds.
pub const CALIBRATION_MS: &str = "calibration_ms";
/// The field: the samples on the clock of the system, before the calibration.
pub const BEFORE: &str = "before";
/// The field: the samples on the counter, after the calibration.
pub const AFTER: &str = "after";
/// The field: a start and a reading of the elapsed time, in nanoseconds a pair.
pub const START_ELAPSED_NS: &str = "start_elapsed_ns";
/// The field: a lap, in nanoseconds.
pub const LAP_NS: &str = "lap_ns";
