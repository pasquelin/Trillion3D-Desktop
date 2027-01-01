//! The names the command and the measured program both write, one file for both (`#[path]`).

/// The part: the steps of a track played again.
pub const BURSTS: &str = "bursts";

/// The parameter: the rounds timed, one burst of each length in a round.
pub const ROUNDS: &str = "rounds";
/// The parameter: the rounds played before, not kept.
pub const WARMUP_ROUNDS: &str = "warmup_rounds";
/// The parameter: the entities of the world.
pub const ENTITIES: &str = "entities";
/// The parameter: the entities marked `Predicted`, one world per count.
pub const PREDICTED: &str = "predicted";
/// The parameter: the steps of a burst.
pub const STEPS: &str = "steps";
/// The parameter: the steps the track plays a second.
pub const RATE_HZ: &str = "rate_hz";
/// The parameter: the workers of frame; 0 gives all the units of the machine but those of the
/// conductor and of the service.
pub const WORKERS: &str = "workers";
/// The parameter: the seed of the order of the lengths in each round.
pub const SEED: &str = "seed";

/// The bursts, one per world and length.
pub const CASES: &str = "cases";
/// The times of the bursts of a case, in microseconds.
pub const BURST_US: &str = "burst_us";
