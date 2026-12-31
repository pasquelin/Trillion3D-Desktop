//! The names the command and its measured program both write: the keys of the parameters the
//! command gives and the fields of the results it reads back, each held by a constant of its
//! own name in capitals (`#[path]`): written once.

pub const AFTER_EACH_SAVE: &str = "after_each_save";
pub const BASE: &str = "base";
pub const BLOCKS: &str = "blocks";
pub const BYTES: &str = "bytes";
pub const BYTES_PER_FILE: &str = "bytes_per_file";
pub const CASE: &str = "case";
pub const CASES: &str = "cases";
pub const CHUNK: &str = "chunk";
pub const CHUNKS: &str = "chunks";
pub const COMPILED: &str = "compiled";
pub const DESCRIBE: &str = "describe";
pub const DURABLE: &str = "durable";
pub const EXACTNESS: &str = "exactness";
pub const EXACTNESS_SET: &str = "exactness_set";
pub const F32: &str = "f32";
pub const F64: &str = "f64";
pub const FILES: &str = "files";
pub const FLOATS: &str = "floats";
pub const FOLDER: &str = "folder";
pub const FOLDER_SYNC: &str = "folder_sync";
pub const FORMATTER: &str = "formatter";
pub const FULL: &str = "full";
pub const GENERATE: &str = "generate";
pub const GIT: &str = "git";
pub const ID: &str = "id";
pub const IN_CONFLICT: &str = "in_conflict";
pub const JSONL: &str = "jsonl";
pub const KDL: &str = "kdl";
pub const LAYOUT: &str = "layout";
pub const LAYOUTS: &str = "layouts";
pub const LINES: &str = "lines";
pub const MEMMEM: &str = "memmem";
pub const MERGE: &str = "merge";
pub const NAME: &str = "name";
pub const NEIGHBOURING_FIELDS: &str = "neighbouring_fields";
pub const NONE: &str = "none";
pub const NOT_READ_BACK: &str = "not_read_back";
pub const OBJECTS: &str = "objects";
pub const ON: &str = "on";
pub const ONCE: &str = "once";
pub const PARALLEL: &str = "parallel";
pub const PART: &str = "part";
pub const PEAK: &str = "peak";
pub const READ: &str = "read";
pub const READ_BACK: &str = "read_back";
pub const RESULT: &str = "result";
pub const RON: &str = "ron";
pub const RYU: &str = "ryu";
pub const SAME_BYTES_AS_STD_DEBUG: &str = "same_bytes_as_std_debug";
pub const SAMPLES: &str = "samples";
pub const SAMPLES_NS: &str = "samples_ns";
pub const SCENE: &str = "scene";
pub const SCRATCH: &str = "scratch";
pub const SEED: &str = "seed";
pub const SHARE_IN_CONFLICT: &str = "share_in_conflict";
pub const SHARE_IN_CONFLICT_95: &str = "share_in_conflict_95";
pub const SIMD: &str = "simd";
pub const SIZES: &str = "sizes";
pub const THREADS: &str = "threads";
pub const TIMINGS: &str = "timings";
pub const TIMING_SETS: &str = "timing_sets";
pub const TIMING_VALUES: &str = "timing_values";
pub const TOML: &str = "toml";
pub const TREE: &str = "tree";
pub const TYPE: &str = "type";
pub const VALUES_PER_PASS: &str = "values_per_pass";
pub const WARMUP_ROUNDS: &str = "warmup_rounds";
pub const WAY: &str = "way";
pub const WRITE: &str = "write";
pub const ZMIJ: &str = "zmij";

// The other names both sides write, each held by a constant of its own name in capitals.
pub const ANY_FINITE: &str = "any-finite";
pub const STD_DEBUG: &str = "std-debug";
pub const STD_DISPLAY: &str = "std-display";

// The other names both sides write, each held by a constant of its own name in capitals.
pub const FULL_FOLDER: &str = "full+folder";
pub const ONCE_FOLDER: &str = "once+folder";
