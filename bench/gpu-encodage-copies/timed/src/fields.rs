//! The names the command and its measured program both write: the keys of the parameters the
//! command gives and the fields of the results it reads back, each held by a constant of its
//! own name in capitals (`#[path]`): written once.

pub const BANDS: &str = "bands";
pub const BUFFER: &str = "buffer";
pub const COMMANDS_PER_UNIT: &str = "commands_per_unit";
pub const COPIES: &str = "copies";
pub const COPY_BYTES: &str = "copy_bytes";
pub const LINK_LATENCY: &str = "link_latency";
pub const MOST_LINK_CALLS: &str = "most_link_calls";
pub const PARTS: &str = "parts";
pub const PATH: &str = "path";
pub const RATE_HZ: &str = "rate_hz";
pub const READINGS_PER_UNIT: &str = "readings_per_unit";
pub const REFUSED: &str = "refused";
pub const ROW_TEXELS: &str = "row_texels";
pub const ROWS: &str = "rows";
pub const SHAPES: &str = "shapes";
pub const SIDE: &str = "side";
pub const SURFACE: &str = "surface";
pub const TABLE: &str = "table";
pub const TURNS: &str = "turns";
pub const UNITS_PER_LOT: &str = "units_per_lot";
pub const UPDATE_LIMIT_MS: &str = "update_limit_ms";
pub const WAIT_LIMIT_MS: &str = "wait_limit_ms";

// The other names both sides write, each held by a constant of its own name in capitals.
pub const BUFFER_ENCODE: &str = "buffer-encode";
pub const ROWS_ENCODE: &str = "rows-encode";
pub const SURFACE_TURN: &str = "surface-turn";
