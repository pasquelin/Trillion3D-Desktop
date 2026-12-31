//! The words the bench's command and its measured program share: the settings of the launch and
//! the fields of its result, one file for both.

/// Fixed (structure): the shaders timed, in the order of the result.
pub const TIMED_CASES: [&str; 3] = ["alu", "memory", "lights"];
/// The shader compiled and never timed: it reads a texture.
pub const COMPILED_CASE: &str = "textured";

/// The setting: the elements a computation writes.
pub const ELEMENTS: &str = "elements";
/// The setting: the turns of the loop of `alu` and of `memory`.
pub const ROUNDS: &str = "rounds";
/// The setting: the lights `lights` reads.
pub const LIGHTS: &str = "lights";
/// The setting: the computations of one sample.
pub const DISPATCHES: &str = "dispatches";
/// The setting: the samples kept of each shader by each way.
pub const SAMPLES: &str = "samples";
/// The setting: the rounds played first and set aside.
pub const WARMUP: &str = "warmup";
/// The setting: the most a wait for the card or for a compiler lasts, in milliseconds.
pub const WAIT_LIMIT_MS: &str = "wait_limit_ms";
/// The setting: the seed of the orders.
pub const SEED: &str = "seed";
/// The setting: the folder the packages are made in.
pub const WORK: &str = "work";
/// The setting: the root of the repository.
pub const ROOT: &str = "root";

/// The field: the ways, one object each.
pub const WAYS: &str = "ways";
/// The field: the name of a way.
pub const WAY: &str = "way";
/// The field: whether the engine takes the way by default.
pub const BY_DEFAULT: &str = "by_default";
/// The field: why each shader refused by a way is, by shader.
pub const REFUSED: &str = "refused";
/// The field: the samples of each shader, in nanoseconds per computation.
pub const TIMES: &str = "times";
/// The field: the largest gap of each shader to the values of the first way, relative.
pub const GAPS: &str = "gaps";
/// The field: the samples of a submission that computes nearly nothing, in nanoseconds.
pub const EMPTY: &str = "empty_submission";
