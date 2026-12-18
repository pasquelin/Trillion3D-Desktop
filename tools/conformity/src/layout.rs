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

/// The extension of the name or the path `name`: what follows the last `.` of its last part,
/// if it has one (a name that starts with its only `.` has the rest as its extension: `.cpp`
/// is a C++ file). The one writing of that rule, for a file and for a name.
pub(crate) fn extension_of(name: &str) -> Option<&str> {
    let last = name.rsplit('/').next().unwrap_or(name);
    last.rfind('.').and_then(|at| last.get(at + 1..))
}

/// Whether the name or the path `name` ends with the extension `extension` (`extension_of`).
pub fn has_extension(name: &str, extension: &str) -> bool {
    extension_of(name) == Some(extension)
}

/// The end of the name of a file of Rust.
pub const RUST_FILE_SUFFIX: &str = ".rs";

/// What opens a comment to the end of its line, outside a string, in Rust and in the shading
/// languages (Slang, WGSL, GLSL) alike.
pub const LINE_COMMENT: &str = "//";

/// What opens the heading of a section of a document (a design, a study), and so ends the
/// section before it.
pub const SECTION_HEADING: &str = "## ";

/// The folder of the specs: one folder per family, in it one folder per spec
/// (`docs/specs/<family>/<NNN-spec>/`), and the folder of the general studies.
pub const SPECS_FOLDER: &str = "docs/specs";

/// The folder, under the specs, of the studies of the systems that have no written spec:
/// `000-etudes/<NNN>-<name>/`, flat, numbered files.
pub const GENERAL_STUDIES: &str = "000-etudes";

/// What the name of the reference study of a system holds, after its number: the file
/// `NNN-etude-reference.md`; its parts are `NNN-etude-reference-<part>.md`.
pub const REFERENCE_STUDY: &str = "etude-reference";

/// What ends the name of the head of a design, the file that holds its validation block, in the
/// folder of its spec: `NNN-<design>-sommaire-et-validation.md`.
pub const DESIGN_HEAD_SUFFIX: &str = "-sommaire-et-validation.md";

/// Fixed (structure): the folders of the specs of the systems hold the numbers 001 to this one;
/// the folders past it hold the specs of lots and of work packages, which are no designs.
pub const LAST_SYSTEM_SPEC: u32 = 32;

/// What a file of Markdown under `docs/specs/` is, from its path alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SpecDoc {
    /// The study of the reference app of a system, the file `NNN-etude-reference.md`.
    ReferenceStudy,
    /// A part of that study, the file `NNN-etude-reference-<part>.md`.
    ReferenceStudyPart,
    /// A design, the file `NN-<design>-sommaire-et-validation.md` of the folder of a spec.
    Design,
    /// A part or a later decision of a design, another numbered file of the folder of a spec.
    DesignPart,
    /// Any other study of the folder of a system in the studies.
    Study {
        /// Whether the file lies right in that folder, and not in a folder of its parts.
        direct: bool,
    },
    /// Anything else, such as the le fichier de la spec du lot of a lot.
    Other,
}

impl SpecDoc {
    /// Whether the document is, or belongs to, a spec (the study of the reference app).
    pub fn is_spec_text(self) -> bool {
        matches!(self, Self::ReferenceStudy | Self::ReferenceStudyPart)
    }

    /// Whether the document is, or belongs to, a design.
    pub fn is_design_text(self) -> bool {
        matches!(self, Self::Design | Self::DesignPart)
    }
}

/// What the file `path` (from the root of the repository) is among the specs; `None` for a path
/// outside `docs/specs/` or a file that is not Markdown.
pub fn spec_doc(path: &str) -> Option<SpecDoc> {
    if !has_extension(path, MARKDOWN_EXTENSION) {
        return None;
    }
    let rest = path.strip_prefix(SPECS_FOLDER)?.strip_prefix('/')?;
    let parts: Vec<&str> = rest.split('/').collect();
    let doc = match parts.as_slice() {
        [GENERAL_STUDIES, _] => SpecDoc::Study { direct: true },
        [GENERAL_STUDIES, _system, file] => match after_number(file) {
            Some(rest) if rest.strip_suffix(".md") == Some(REFERENCE_STUDY) => {
                SpecDoc::ReferenceStudy
            }
            Some(rest) if rest.starts_with(&format!("{REFERENCE_STUDY}-")) => {
                SpecDoc::ReferenceStudyPart
            }
            _ => SpecDoc::Study { direct: true },
        },
        [GENERAL_STUDIES, ..] => SpecDoc::Study { direct: false },
        [_family, folder, file] if is_system_spec(folder) => {
            if file.ends_with(DESIGN_HEAD_SUFFIX) {
                SpecDoc::Design
            } else {
                SpecDoc::DesignPart
            }
        }
        _ => SpecDoc::Other,
    };
    Some(doc)
}

/// The name of a numbered file without its number and its dash: `NNN-<rest>`.
pub fn after_number(file: &str) -> Option<&str> {
    let (number, rest) = file.split_once('-')?;
    (!number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())).then_some(rest)
}

/// Whether the folder `folder` (`NNN-<name>`) holds the spec of a system, by its number.
fn is_system_spec(folder: &str) -> bool {
    folder
        .split_once('-')
        .and_then(|(number, _)| number.parse::<u32>().ok())
        .is_some_and(|number| (1..=LAST_SYSTEM_SPEC).contains(&number))
}
