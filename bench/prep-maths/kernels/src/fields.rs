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

// The options of the measured program, each held by a constant named after it.
pub const EXACTNESS_OPTION: &str = "--exactness";
pub const LOOPS_OPTION: &str = "--loops";
pub const ORDER_SEED_OPTION: &str = "--order-seed";
pub const SAMPLE_MS_OPTION: &str = "--sample-ms";
pub const SAMPLES_OPTION: &str = "--samples";
pub const SEED_OPTION: &str = "--seed";
pub const SIZES_OPTION: &str = "--sizes";
pub const TIMED_OPTION: &str = "--timed";
pub const VARIANT_OPTION: &str = "--variant";
pub const WARMUP_MS_OPTION: &str = "--warmup-ms";

// The names of the loops, listed in their order by `LOOP_NAMES`.
pub const M1: &str = "M1";
pub const M10: &str = "M10";
pub const M11: &str = "M11";
pub const M2: &str = "M2";
pub const M3: &str = "M3";
pub const M4_SLERP: &str = "M4-slerp";
pub const M5: &str = "M5";
pub const M6: &str = "M6";
pub const M7: &str = "M7";
pub const M8: &str = "M8";
pub const M9: &str = "M9";
pub const M4_ROTATE: &str = "M4-rotate";

/// The loops, in the order the measured program runs them and the command lists them.
pub const LOOP_NAMES: [&str; 12] = [
    M1, M2, M3, M4_ROTATE, M4_SLERP, M5, M6, M7, M8, M9, M10, M11,
];
