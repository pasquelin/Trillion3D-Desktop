//! The conformity check of the repository (`docs/design/workspace.md`, §15.7), in seven
//! sections:
//!
//! 1. provenance: no C, C++ or file of the studied engine, and no symbolic link git follows;
//! 2. languages: Rust, and Slang for the shaders; the extensions of Rust and Slang in lower
//!    case;
//! 3. documentation: no C++ and no path of the studied engine in `docs/`, no code block in a
//!    spec, no local path of a machine in any file;
//! 4. structure: the required sections of the specs and of the designs, the note and the
//!    references of the studies of Trillion3D;
//! 5. validation gate: no code in a crate while its design is not validated;
//! 6. vocabulary: no name of the studied engine in the engine;
//! 7. clean code: no `unsafe` outside an allowed boundary crate, nothing that gets around the
//!    compiler, the lints of the workspace in every member.
//!
//! It reads the files git lists and compiles nothing of the repository. The licences are the
//! step `deny` of `tools/check.sh` (DEC-224, answer A2).
//!
//! It catches mistakes a reading of the files can see; a disguised translation is left to
//! the review.

pub mod crate_map;
pub mod maintainer_rules;
mod repository;
mod rust_source;
mod sections;
pub mod spec_index;
mod text;
pub mod toml_document;
pub mod vocabulary_patterns;
mod words;

use std::fmt;
use std::path::Path;

use repository::Repository;
pub use repository::root_of;

/// A section of the check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Section {
    /// 1. No C, C++ or file of the studied engine, no symbolic link git follows.
    Provenance,
    /// 2. Rust, and Slang for the shaders.
    Languages,
    /// 3. No C++ nor path of the studied engine in the documentation, no local path anywhere.
    Documentation,
    /// 4. The required sections of the specs, the designs and the studies.
    Structure,
    /// 5. No code in a crate without a validated design.
    Gate,
    /// 6. No name of the studied engine in the engine.
    Vocabulary,
    /// 7. No `unsafe`, nothing that gets around the compiler.
    CleanCode,
}

impl Section {
    /// Every section, in its order.
    pub const ALL: [Section; 7] = [
        Section::Provenance,
        Section::Languages,
        Section::Documentation,
        Section::Structure,
        Section::Gate,
        Section::Vocabulary,
        Section::CleanCode,
    ];

    /// Its number, from 1.
    pub fn number(self) -> u8 {
        match self {
            Self::Provenance => 1,
            Self::Languages => 2,
            Self::Documentation => 3,
            Self::Structure => 4,
            Self::Gate => 5,
            Self::Vocabulary => 6,
            Self::CleanCode => 7,
        }
    }

    /// Its name, as an argument names it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Provenance => "provenance",
            Self::Languages => "languages",
            Self::Documentation => "documentation",
            Self::Structure => "structure",
            Self::Gate => "gate",
            Self::Vocabulary => "vocabulary",
            Self::CleanCode => "clean-code",
        }
    }

    /// Its title, as the text answer writes it.
    pub fn title(self) -> &'static str {
        match self {
            Self::Provenance => "Provenance: forbidden files",
            Self::Languages => "Languages: Rust, and Slang for shaders",
            Self::Documentation => "Documentation: no C++, no path of the studied engine",
            Self::Structure => "Spec and design structure",
            Self::Gate => "Validation gate: no code without a validated design",
            Self::Vocabulary => "Vocabulary: no name of the studied engine in the engine",
            Self::CleanCode => "Clean code: no unsafe, nothing that gets around the compiler",
        }
    }

    /// The section a word names: its name or its number.
    pub fn named(word: &str) -> Option<Section> {
        Self::ALL
            .into_iter()
            .find(|section| section.name() == word || section.number().to_string() == word)
    }
}

/// How much a finding weighs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    /// The repository does not conform.
    Error,
    /// To check by hand; the repository may conform.
    Warning,
}

/// One thing the check found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    /// The section that found it.
    pub section: Section,
    /// Error or warning.
    pub severity: Severity,
    /// Its stable identifier (`docs/manual/workspace-tools.md`).
    pub kind: &'static str,
    /// The file, relative to the root; empty when the finding is about no file.
    pub file: String,
    /// The line, from 1; 0 when the finding has no line.
    pub line: u32,
    /// What is wrong, for a person.
    pub message: String,
}

impl fmt::Display for Finding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.file.is_empty(), self.line) {
            (true, _) => write!(formatter, "{}", self.message)?,
            (false, 0) => write!(formatter, "{}: {}", self.file, self.message)?,
            (false, line) => write!(formatter, "{}:{line}: {}", self.file, self.message)?,
        }
        write!(formatter, " [{}]", self.kind)
    }
}

/// What a check found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// The sections checked, in their order.
    pub sections: Vec<Section>,
    /// The files the repository lists.
    pub files: usize,
    /// What was found, by section, then in the order of the files.
    pub findings: Vec<Finding>,
}

impl Report {
    /// Whether the repository conforms: no error (warnings allowed).
    pub fn passed(&self) -> bool {
        self.errors().next().is_none()
    }

    /// The errors.
    pub fn errors(&self) -> impl Iterator<Item = &Finding> {
        self.findings
            .iter()
            .filter(|finding| finding.severity == Severity::Error)
    }

    /// The warnings.
    pub fn warnings(&self) -> impl Iterator<Item = &Finding> {
        self.findings
            .iter()
            .filter(|finding| finding.severity == Severity::Warning)
    }

    /// The findings of `section`.
    pub fn of(&self, section: Section) -> impl Iterator<Item = &Finding> {
        self.findings
            .iter()
            .filter(move |finding| finding.section == section)
    }
}

/// Why the check could not run: the repository could not be listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckError {
    message: String,
}

impl CheckError {
    pub(crate) fn new(message: String) -> Self {
        Self { message }
    }
}

impl fmt::Display for CheckError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for CheckError {}

/// Checks the repository at `root` on `sections` (every section when empty), each section on
/// a thread of its own.
pub fn check(root: &Path, sections: &[Section]) -> Result<Report, CheckError> {
    let repository = Repository::open(root)?;
    let mut chosen: Vec<Section> = if sections.is_empty() {
        Section::ALL.to_vec()
    } else {
        sections.to_vec()
    };
    chosen.sort();
    chosen.dedup();
    let found: Vec<Vec<Finding>> = std::thread::scope(|scope| {
        let running: Vec<_> = chosen
            .iter()
            .map(|section| {
                let repository = &repository;
                scope.spawn(move || sections::run(*section, repository))
            })
            .collect();
        running
            .into_iter()
            .zip(&chosen)
            .map(|(handle, section)| {
                // A section that panicked is a defect of the tool: said as an error.
                handle.join().unwrap_or_else(|_| {
                    vec![Finding {
                        section: *section,
                        severity: Severity::Error,
                        kind: "check-defect",
                        file: String::new(),
                        line: 0,
                        message: "the section stopped on a defect of the tool".to_owned(),
                    }]
                })
            })
            .collect()
    });
    Ok(Report {
        sections: chosen,
        files: repository.files.len(),
        findings: found.into_iter().flatten().collect(),
    })
}
