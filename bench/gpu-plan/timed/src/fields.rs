//! The names the command and its measured program both write: the keys of the parameters the
//! command gives and the fields of the results it reads back, each held by a constant of its
//! own name in capitals (`#[path]`): written once.

pub const BANDS: &str = "bands";
pub const KEPT: &str = "kept";
pub const PARTICIPANTS_SEEN: &str = "participants_seen";
pub const PARTS: &str = "parts";
pub const PLAIN: &str = "plain";
pub const PLAN: &str = "plan";
pub const READINGS_PER_UNIT: &str = "readings_per_unit";
pub const REFUSED: &str = "refused";
pub const SCHEDULER_CONFIG: &str = "scheduler_config";
pub const SHAPES: &str = "shapes";
pub const SUBMIT: &str = "submit";
pub const TABLE: &str = "table";
pub const UNITS_PER_LOT: &str = "units_per_lot";
pub const WAIT_LIMIT_MS: &str = "wait_limit_ms";
