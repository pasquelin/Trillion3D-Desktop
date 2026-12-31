//! The names the command and its measured program both write: the keys of the parameters the
//! command gives and the fields of the results it reads back, each held by a constant of its
//! own name in capitals (`#[path]`): written once.

pub const BLOCKS: &str = "blocks";
pub const BOUND: &str = "bound";
pub const CHAIN: &str = "chain";
pub const FIRE: &str = "fire";
pub const GRAIN: &str = "grain";
pub const NODES: &str = "nodes";
pub const PART: &str = "part";
pub const PATH: &str = "path";
/// The key of the parameters that names the part the measured program plays, apart from `part`,
/// the bench's name of the part.
pub const PROGRAM_PART: &str = "program_part";
pub const PATHS: &str = "paths";
pub const PERIOD_NS: &str = "period_ns";
pub const POSTS: &str = "posts";
pub const PUMP_BUDGET_NS: &str = "pump_budget_ns";
pub const REFUSED: &str = "refused";
pub const RESOLUTION_NS: &str = "resolution_ns";
pub const RETAKE: &str = "retake";
pub const ROUNDS: &str = "rounds";
pub const SCHEDULER_CONFIG: &str = "scheduler_config";
pub const STEAL: &str = "steal";
pub const SWEEP_NS: &str = "sweep_ns";
pub const TABLE: &str = "table";
pub const TASKS: &str = "tasks";
pub const TIMERS: &str = "timers";
pub const TOLERANCE_NS: &str = "tolerance_ns";
pub const UNITS_PER_LOT: &str = "units_per_lot";
pub const WAIT_LIMIT_MS: &str = "wait_limit_ms";
pub const WORKERS: &str = "workers";

// The other names both sides write, each held by a constant of its own name in capitals.
pub const BURST_URGENT: &str = "burst-urgent";
pub const PERIODIC_DERIVED: &str = "periodic-derived";
pub const PERIODIC_GIVEN: &str = "periodic-given";
/// The path of `bound` whose lot is R runs of the graph.
pub const BOUND_NODES: &str = "bound-nodes";
/// The path of `steal` that holds the empty case, whose gain C1 is for.
pub const BURST_FRAME: &str = "burst-frame";
/// The path of `steal` whose burst is stolen from the own queue of a worker, every shelf empty:
/// the main case of C1.
pub const BURST_STOLEN: &str = "burst-stolen";
/// The one path of the part, by its name in the settings and the result.
pub const FINE_GRAIN: &str = "fine-grain";
/// The path of `bound` whose posts reach a conductor away.
pub const INBOX_AWAY: &str = "inbox-away";
/// The path of `bound` whose posts reach a conductor that waits.
pub const INBOX_WAITING: &str = "inbox-waiting";
/// The path of `fire` whose lot is one round: a timer of one due fires once.
pub const ONE_SHOT: &str = "one-shot";
/// The name of a path of `retake` before its posters (`timed/src/retake.rs`).
pub const RETAKE_PREFIX: &str = "retake-";
