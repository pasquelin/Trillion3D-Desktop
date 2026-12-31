//! The counts of a round trip that the measured program writes and the rules of the command read
//! (`#[path]`): written once.

/// The keys read back differing from those written.
pub const KEYS_DIFFERING: &str = "keys_differing";
/// The curves read back differing from those written.
pub const CURVES_DIFFERING: &str = "curves_differing";
/// The keys read back at another place.
pub const MISPLACED: &str = "misplaced";
/// The keys read back on another image, exactly.
pub const KEYS_ON_ANOTHER_IMAGE_EXACT: &str = "keys_on_another_image_exact";

// The other names both sides write, each held by a constant of its own name in capitals.
pub const AGREEMENT: &str = "agreement";
pub const BEZIER: &str = "bezier";
pub const BEZIER_STEPS: &str = "bezier_steps";
pub const CASES: &str = "cases";
pub const CHECK_FRAMES: &str = "check_frames";
pub const CLOCK_STEP_CHANGES: &str = "clock_step_changes";
pub const CLOCK_STEP_NS: &str = "clock_step_ns";
pub const CURVE_RATE: &str = "curve_rate";
pub const CURVE_RATES: &str = "curve_rates";
pub const CURVES: &str = "curves";
pub const DATA_RANGES: &str = "data_ranges";
pub const DURATIONS: &str = "durations";
pub const EVALUATE: &str = "evaluate";
pub const FORM: &str = "form";
pub const FRAME_RATE: &str = "frame_rate";
pub const GROUPS: &str = "groups";
pub const HERMITE: &str = "hermite";
pub const KEYS: &str = "keys";
pub const KIND: &str = "kind";
pub const KINDS: &str = "kinds";
pub const LAST_TICK: &str = "last_tick";
pub const LINEAR: &str = "linear";
pub const RANDOM: &str = "random";
pub const READING: &str = "reading";
pub const READINGS: &str = "readings";
pub const ROUNDTRIP: &str = "roundtrip";
pub const RYU: &str = "ryu";
pub const SAMPLE_MS: &str = "sample_ms";
pub const SAMPLES: &str = "samples";
pub const SECONDS: &str = "seconds";
pub const SEED: &str = "seed";
pub const SEQUENTIAL: &str = "sequential";
pub const SEQUENTIAL_EQUALS_RANDOM: &str = "sequential_equals_random";
pub const STEP: &str = "step";
pub const VALUE: &str = "value";
pub const VALUES_DIFFERING: &str = "values_differing";
pub const WARMUP_MS: &str = "warmup_ms";
pub const ZMIJ: &str = "zmij";
/// The name of the mixed case.
pub const MIXED: &str = "mixed";
/// The forms of the time, as the timed program names them: (a) first, the one read against the
/// others.
pub const TICKS: &str = "ticks";

// The other names both sides write, each held by a constant of its own name in capitals.
pub const F32_SECONDS: &str = "f32-seconds";
pub const F64_SECONDS: &str = "f64-seconds";
