//! The names the command and its measured program both write: the keys of the parameters the
//! command gives and the fields of the results it reads back, each held by a constant of its
//! own name in capitals (`#[path]`): written once.

pub const ALLOCATIONS: &str = "allocations";
pub const CLOCK_CHANGES: &str = "clock_changes";
pub const CLOCK_STEP_NS: &str = "clock_step_ns";
pub const COLUMN_LENGTH: &str = "column_length";
pub const CONTINUOUS: &str = "continuous";
pub const COUNT: &str = "count";
pub const CUT_SHORT: &str = "cut_short";
pub const FORM: &str = "form";
pub const FORMS: &str = "forms";
pub const IQR: &str = "iqr";
pub const KEPT_PASSES_PER_READER: &str = "kept_passes_per_reader";
pub const NONE: &str = "none";
pub const OWN_LINE_BYTES: &str = "own_line_bytes";
pub const P50: &str = "p50";
pub const PASS_NS: &str = "pass_ns";
pub const PASSES: &str = "passes";
pub const PASSES_WITH_ANY: &str = "passes_with_any";
pub const RATE: &str = "rate";
pub const RATE_HZ: &str = "rate_hz";
pub const READ_NS: &str = "read_ns";
pub const READERS: &str = "readers";
pub const ROUNDS: &str = "rounds";
pub const SEED: &str = "seed";
pub const SERIES: &str = "series";
pub const SERIES_LIMIT_MS: &str = "series_limit_ms";
pub const WARMUP_LIMIT_MS: &str = "warmup_limit_ms";
pub const WARMUP_PASSES: &str = "warmup_passes";
pub const WRITER: &str = "writer";
pub const WRITERS: &str = "writers";

// The other names both sides write, each held by a constant of its own name in capitals.
pub const RAW_OPTION: &str = "--raw";
pub const R0: &str = "R0";
pub const R1: &str = "R1";
pub const R2_ACQUIRE: &str = "R2-acquire";
pub const R2_RELAXED: &str = "R2-relaxed";
pub const R3: &str = "R3";
pub const R4: &str = "R4";
