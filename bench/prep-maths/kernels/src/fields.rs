//! The names the command and its measured program both write: the keys of the parameters the
//! command gives and the fields of the results it reads back, each held by a constant of its
//! own name in capitals (`#[path]`): written once.

pub const ALL: &str = "all";
pub const CANDIDATE: &str = "candidate";
pub const CASES: &str = "cases";
pub const CHECK_FAILED: &str = "check_failed";
pub const COVERAGE: &str = "coverage";
pub const F32: &str = "f32";
pub const GLAM: &str = "glam";
pub const GLAM_SCALAR_MATH: &str = "glam_scalar_math";
pub const ID: &str = "id";
pub const LOOPS: &str = "loops";
pub const N: &str = "n";
pub const OP: &str = "op";
pub const PASSES_PER_SAMPLE: &str = "passes_per_sample";
pub const PRECISION: &str = "precision";
pub const PROTOCOL: &str = "protocol";
pub const SAMPLE_MS: &str = "sample_ms";
pub const SAMPLES: &str = "samples";
pub const SAMPLES_NS_PER_ELEMENT: &str = "samples_ns_per_element";
pub const SEED: &str = "seed";
pub const SIZES: &str = "sizes";
pub const TIMED: &str = "timed";
pub const TIMINGS: &str = "timings";
pub const ULTRAVIOLET: &str = "ultraviolet";
pub const VARIANT: &str = "variant";
pub const WARMUP_MS: &str = "warmup_ms";
pub const WIDE: &str = "wide";

// The other names both sides write, each held by a constant of its own name in capitals.
pub const TRILLION3D_MATH: &str = "trillion3d-math";
