//! The names of the repository's layout that the check and the tooling both read, written once:
//! the tooling (`xtask`) takes them from here.

/// The manifest of a package of Cargo, or of the workspace, in its folder.
pub const MANIFEST: &str = "Cargo.toml";

/// The extension of a file of Rust, as a path gives it.
pub const RUST_EXTENSION: &str = "rs";

/// The end of the name of a file of Rust.
pub const RUST_FILE_SUFFIX: &str = ".rs";

/// The folder of the benches, relative to the root of the repository.
pub const BENCH_FOLDER: &str = "bench";

/// What opens the heading of a section of a document (a design, a study), and so ends the
/// section before it.
pub const SECTION_HEADING: &str = "## ";
