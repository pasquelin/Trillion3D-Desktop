//! The file forms the bench reads, written once: read by the measured program and by its command
//! (`#[path]`).

/// The file forms, by extension, and the form each case reads.
pub const FORMS: [&str; 4] = ["toml", "jsonl", "ron", "kdl"];
