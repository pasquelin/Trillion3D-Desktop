//! The names the command and its measured program both write: the keys of the parameters the
//! command gives and the fields of the results it reads back, each held by a constant of its
//! own name in capitals (`#[path]`): written once.

pub const BUILD: &str = "build";
pub const BYTES: &str = "bytes";
pub const CANDIDATE: &str = "candidate";
pub const CASES: &str = "cases";
pub const COUNT: &str = "count";
pub const DUPLICATE: &str = "duplicate";
pub const EDIT_CHECKS: &str = "edit_checks";
pub const EDIT_KEYS: &str = "edit_keys";
pub const ERROR: &str = "error";
pub const EXPECTED_KIND: &str = "expected_kind";
pub const FLAT_SIZES: &str = "flat_sizes";
pub const FORM: &str = "form";
pub const HOLDS_THE_NEW_VALUE: &str = "holds_the_new_value";
pub const ID: &str = "id";
pub const KDL_SPAN: &str = "kdl_span";
pub const KIND: &str = "kind";
pub const LINES_CHANGED: &str = "lines_changed";
pub const LOAD: &str = "load";
pub const NAME: &str = "name";
pub const ORDER_SEED: &str = "order_seed";
pub const PARSED: &str = "parsed";
pub const PART: &str = "part";
pub const PASSES_PER_SAMPLE: &str = "passes_per_sample";
pub const PROFILE_KEYS: &str = "profile_keys";
pub const PROFILES: &str = "profiles";
pub const SAMPLE_MS: &str = "sample_ms";
pub const SAMPLES: &str = "samples";
pub const SAMPLES_NS_PER_PASS: &str = "samples_ns_per_pass";
pub const SEED: &str = "seed";
pub const SERDE_JSON: &str = "serde_json";
pub const SETTING: &str = "setting";
pub const SIZE: &str = "size";
pub const TOML_PARSER_SIMD: &str = "toml_parser_simd";
pub const TRAILING_COMMENT: &str = "trailing_comment";
pub const TRAILING_COMMENT_KEPT: &str = "trailing_comment_kept";
pub const USER_KEYS: &str = "user_keys";
pub const VALUE_WRITTEN_IN_PLACE: &str = "value_written_in_place";
pub const WARMUP_SAMPLES: &str = "warmup_samples";
pub const WAY: &str = "way";
pub const BASE: &str = "base";
pub const FAULTS: &str = "faults";
// The parts of a launch of the measured program.
pub const LOADS: &str = "loads";
pub const MEASURE: &str = "measure";
pub const TOML_EDIT: &str = "toml_edit";
pub const JSON: &str = "json";
pub const KDL: &str = "kdl";
pub const RON: &str = "ron";
pub const TOML: &str = "toml";
pub const VALUES: &str = "values";

// The other names both sides write, each held by a constant of its own name in capitals.
pub const KDL_SPAN_OPTION: &str = "kdl-span";

// The other names both sides write, each held by a constant of its own name in capitals.
pub const F1: &str = "F1";
pub const F3: &str = "F3";
/// The word of the launch that names the folder of the loads (the part, its settings and the
/// output: `bench_runner`).
pub const FOLDER_OPTION: &str = "--folder";
