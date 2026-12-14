//! The names of the repository's layout that the check and the tooling both read, written once:
//! the tooling (`xtask`) takes them from here.

/// The manifest of a package of Cargo, or of the workspace, in its folder.
pub const MANIFEST: &str = "Cargo.toml";

/// The extension of a file of Rust, as a path gives it.
pub const RUST_EXTENSION: &str = "rs";

/// The extension of a file of Slang, the language of the shaders of the engine.
pub const SLANG_EXTENSION: &str = "slang";

/// The extension of a file of TOML, as a path gives it: the manifests and the configurations.
pub const TOML_EXTENSION: &str = "toml";

/// The extension of a file of Markdown, the documents of the repository, as a path gives it.
pub const MARKDOWN_EXTENSION: &str = "md";

/// Whether the name or the path `name` ends with the extension `extension`, written after its
/// last dot.
pub fn has_extension(name: &str, extension: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, last)| last == extension)
}

/// The end of the name of a file of Rust.
pub const RUST_FILE_SUFFIX: &str = ".rs";

/// What opens a comment to the end of its line, outside a string, in Rust and in the shading
/// languages (Slang, WGSL, GLSL) alike.
pub const LINE_COMMENT: &str = "//";

/// What opens the heading of a section of a document (a design, a study), and so ends the
/// section before it.
pub const SECTION_HEADING: &str = "## ";
