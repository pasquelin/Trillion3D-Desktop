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
//! It reads the files git lists, in one pass, each file once, and compiles nothing of the
//! repository. The licences are the step `deny` of `tools/check.sh` (DEC-224, answer A2).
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
use std::num::NonZeroUsize;
use std::path::Path;

use repository::Repository;
pub use repository::{GIT_REDIRECTING_VARIABLES, git_command, root_of};
pub use rust_source::WEB_LIST_LINTS;

/// Fixed (format): a section of the check, each written with its number, from 1, as the
/// arguments, the answers and the manual name it (`--section 7`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Section {
    /// No C, C++ or file of the studied engine, no symbolic link git follows.
    Provenance = 1,
    /// Rust, and Slang for the shaders.
    Languages = 2,
    /// No C++ nor path of the studied engine in the documentation, no local path anywhere.
    Documentation = 3,
    /// The required sections of the specs, the designs and the studies.
    Structure = 4,
    /// No code in a crate without a validated design.
    Gate = 5,
    /// No name of the studied engine in the engine.
    Vocabulary = 6,
    /// No `unsafe`, nothing that gets around the compiler.
    CleanCode = 7,
}

impl Section {
    /// Every section, in its order.
    pub const ALL: &[Section] = &[
        Section::Provenance,
        Section::Languages,
        Section::Documentation,
        Section::Structure,
        Section::Gate,
        Section::Vocabulary,
        Section::CleanCode,
    ];

    /// Its number, from 1: the one its variant is written with.
    pub fn number(self) -> u8 {
        self as u8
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
            .iter()
            .copied()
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
    /// The fingerprints of the files asked for ([`check_and_fingerprint`]), by path.
    pub fingerprints: Vec<FileFingerprint>,
    /// How many threads read the files.
    pub threads: usize,
}

/// Setting default (dev.conformity.threads): how many threads read the files, 0, one per core
/// the machine has, read where it runs. Set it to 1 while a bench holds the machine
/// (`docs/design/workspace.md` §15.7). The program, which depends on nothing
/// of the engine, writes it here; the declaration of the setting in the tool reads it.
pub const DEFAULT_THREADS: usize = 0;

/// Setting default (dev.conformity.files_per_batch): how many files a thread takes from the list
/// at a time, 8: few enough that the threads end together, whatever the sizes of the files,
/// enough that taking them costs nothing. It changes how the work is shared, never what the
/// check finds. Of the type of the setting, which holds no batch of none: a default of none does
/// not compile.
pub const DEFAULT_FILES_PER_BATCH: NonZeroUsize = match NonZeroUsize::new(8) {
    Some(batch) => batch,
    None => panic!("the default of dev.conformity.files_per_batch takes at least one file"),
};

/// Setting bound (dev.conformity.files_per_batch): the fewest files a thread takes at a time,
/// one, the least the type of the setting holds (`NonZeroUsize`), which refuses a batch of none:
/// it would take nothing. Read from the type, so that the bound said and the bound kept are one.
pub const LEAST_FILES_PER_BATCH: usize = NonZeroUsize::MIN.get();

/// Setting default (dev.conformity.header_stem_chars): how many letters, digits or `_` a name
/// needs before `.h` for the documentation to read it as the name of a C header, 3: shorter
/// ones (`x.h`) are more often a variable or an abbreviation of a text than a header.
pub const DEFAULT_HEADER_STEM_CHARS: usize = 3;

/// The settings of the check, `dev.conformity.*`: what the tool resolves for
/// `dev.conformity.check`, or what the command line of the program gives, the defaults
/// otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// How many threads read the files (`dev.conformity.threads`): one per core when 0.
    pub threads: usize,
    /// How many files a thread takes from the list at a time (`dev.conformity.files_per_batch`).
    pub files_per_batch: NonZeroUsize,
    /// How many letters, digits or `_` a name needs before `.h` to be read as the name of a C
    /// header (`dev.conformity.header_stem_chars`).
    pub header_stem_chars: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            threads: DEFAULT_THREADS,
            files_per_batch: DEFAULT_FILES_PER_BATCH,
            header_stem_chars: DEFAULT_HEADER_STEM_CHARS,
        }
    }
}

/// The fingerprint of a file the pass read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileFingerprint {
    /// The file, relative to the root.
    pub path: String,
    /// The fingerprint of its bytes ([`fingerprint`]); `None` when it cannot be read.
    pub fingerprint: Option<u64>,
}

/// The fingerprint of `bytes`: FNV-1a, 64 bits, over their length then the bytes. Computed at
/// compile time as well, for the sources carved into the binary.
pub const fn fingerprint(bytes: &[u8]) -> u64 {
    /// Fixed (standard): the offset basis of FNV-1a on 64 bits, as the hash defines it.
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    let length = (bytes.len() as u64).to_le_bytes();
    fingerprint_more(fingerprint_more(OFFSET_BASIS, &length), bytes)
}

/// `hash`, FNV-1a, carried on over `bytes`.
const fn fingerprint_more(mut hash: u64, mut rest: &[u8]) -> u64 {
    /// Fixed (standard): the prime of FNV-1a on 64 bits, as the hash defines it.
    const PRIME: u64 = 0x0100_0000_01b3;
    while let Some((byte, after)) = rest.split_first() {
        hash = (hash ^ *byte as u64).wrapping_mul(PRIME);
        rest = after;
    }
    hash
}

/// The identifier of a finding that says the check stopped on a defect of the tool.
pub const CHECK_DEFECT: &str = "check-defect";

impl Report {
    /// Whether the repository conforms: no error (warnings allowed).
    pub fn passed(&self) -> bool {
        self.errors().next().is_none()
    }

    /// Whether the check stopped on a defect of the tool somewhere: a file, or the files of a
    /// thread lost outside a section, was left unchecked, so the verdict is a failure of the
    /// tool. Its fingerprints lack nothing unless a thread was lost ([`Report::lost_files`]).
    pub fn defective(&self) -> bool {
        self.findings
            .iter()
            .any(|finding| finding.kind == CHECK_DEFECT)
    }

    /// Whether a thread of the pass stopped outside a section (a defect that names no file):
    /// what it had gathered is lost, the fingerprints of the files it read included. A defect
    /// on a named file loses nothing but what that section would have found in that file.
    pub fn lost_files(&self) -> bool {
        self.findings
            .iter()
            .any(|finding| finding.kind == CHECK_DEFECT && finding.file.is_empty())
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

/// Checks the repository at `root` on `sections` (every section when empty), in one pass over
/// its files.
pub fn check(root: &Path, sections: &[Section]) -> Result<Report, CheckError> {
    check_with(root, sections, &Settings::default())
}

/// Checks the repository at `root` on `sections` (every section when empty), its files read by
/// `threads` threads (the setting `dev.conformity.threads`; 0, one per core).
pub fn check_with(
    root: &Path,
    sections: &[Section],
    settings: &Settings,
) -> Result<Report, CheckError> {
    check_and_fingerprint(root, sections, settings, |_| false)
}

/// Checks the repository at `root` on `sections` (every section when empty), and gives in the
/// same pass the fingerprint of each file whose path `fingerprinted` chooses: each file is
/// read once, for the sections and for its fingerprint.
pub fn check_and_fingerprint(
    root: &Path,
    sections: &[Section],
    settings: &Settings,
    fingerprinted: fn(&str) -> bool,
) -> Result<Report, CheckError> {
    let repository = Repository::open(root)?;
    let mut chosen: Vec<Section> = if sections.is_empty() {
        Section::ALL.to_vec()
    } else {
        sections.to_vec()
    };
    chosen.sort();
    chosen.dedup();
    let outcome = sections::run(&repository, &chosen, settings, fingerprinted);
    Ok(Report {
        sections: chosen,
        files: repository.files.len(),
        findings: outcome.findings,
        fingerprints: outcome.fingerprints,
        threads: outcome.threads,
    })
}
