//! The names the command and the measured program both write, one file for both (`#[path]`).

/// The part: a graph replaced while the conductor runs.
pub const GRAPH_REPLACED: &str = "graph-replaced";

/// The parameter: the rounds timed, one cycle of each kind in a round.
pub const ROUNDS: &str = "rounds";
/// The parameter: the rounds played before, not kept.
pub const WARMUP_ROUNDS: &str = "warmup_rounds";
/// The parameter: the nodes of the graph of an image.
pub const NODES: &str = "nodes";
/// The parameter: the seed of the order of the kinds in each round.
pub const SEED: &str = "seed";

/// The cycle that launches an image of a stage whose graph was never replaced.
pub const NEVER_REPLACED: &str = "never_replaced";
/// The cycle that launches an image of a stage whose graph was replaced before, none waiting.
pub const NONE_WAITING: &str = "none_waiting";
/// The cycle that exchanges a graph, then launches an image with it.
pub const EXCHANGE: &str = "exchange";
/// The times of the cycles, by kind, in nanoseconds.
pub const CYCLE_NS: &str = "cycle_ns";
/// The step of the clock, in nanoseconds.
pub const TICK_NS: &str = "tick_ns";
