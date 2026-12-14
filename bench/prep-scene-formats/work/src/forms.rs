//! The file forms the bench reads and its reading cases, written once: read by the measured
//! program and by its command (`#[path]`).

use crate::fields;

/// The file forms, by extension, and the form each case reads.
pub const FORMS: [&str; 4] = [fields::TOML, fields::JSONL, fields::RON, fields::KDL];

// The reading cases, by their ids: the measured program reads each, the command lists them.
/// Toml_parser read whole, its direct events.
pub const DIRECT_WHOLE: &str = "toml_parser/direct/whole";
/// Toml_parser read by blocks, its direct events.
pub const DIRECT_BLOCKS: &str = "toml_parser/direct/blocks";
/// Toml_parser read whole, by events of values.
pub const VALUE_EVENTS_WHOLE: &str = "toml_parser/value-events/whole";
/// Toml_parser read by blocks, by events of values.
pub const VALUE_EVENTS_BLOCKS: &str = "toml_parser/value-events/blocks";
/// Toml read into its tree.
pub const TOML_TREE: &str = "toml/tree";
/// Serde_json read line by line.
pub const JSONL: &str = "serde_json/jsonl";
/// Ron read by serde.
pub const RON: &str = "ron/serde";
/// Kdl read into its tree.
pub const KDL_TREE: &str = "kdl/tree";

/// The reading cases, in the order the measured program reads them and the command lists them,
/// the toml_parser ones first: those are the only ones the `simd` build times.
pub const READ_CASES: [&str; 8] = [
    DIRECT_WHOLE,
    DIRECT_BLOCKS,
    VALUE_EVENTS_WHOLE,
    VALUE_EVENTS_BLOCKS,
    TOML_TREE,
    JSONL,
    RON,
    KDL_TREE,
];

/// The reading by events of values of toml_parser, as the parallel cases and the summary of Q-SC2
/// name it.
pub const VALUE_EVENTS: &str = "toml_parser/value-events";

/// The id of the parallel case of [`VALUE_EVENTS`] that cuts the file in slices of `chunk` bytes,
/// read on `threads` threads.
pub fn parallel_case(chunk: impl std::fmt::Display, threads: impl std::fmt::Display) -> String {
    format!("{VALUE_EVENTS}/parallel/{chunk}/{threads}")
}
