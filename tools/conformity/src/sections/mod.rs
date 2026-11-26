//! The sections of the check, one file each.

mod clean_code;
mod documentation;
mod gate;
mod languages;
mod provenance;
mod structure;
mod vocabulary;

use crate::repository::Repository;
use crate::{Finding, Section, Severity};

/// What `section` finds in `repository`.
pub fn run(section: Section, repository: &Repository) -> Vec<Finding> {
    let mut found = Found {
        section,
        list: Vec::new(),
    };
    match section {
        Section::Provenance => provenance::check(repository, &mut found),
        Section::Languages => languages::check(repository, &mut found),
        Section::Documentation => documentation::check(repository, &mut found),
        Section::Structure => structure::check(repository, &mut found),
        Section::Gate => gate::check(repository, &mut found),
        Section::Vocabulary => vocabulary::check(repository, &mut found),
        Section::CleanCode => clean_code::check(repository, &mut found),
    }
    found.list
}

/// The findings of one section.
pub struct Found {
    section: Section,
    list: Vec<Finding>,
}

impl Found {
    /// An error of `kind` in `file` (empty: none), at `line` (0: none).
    pub fn error(&mut self, kind: &'static str, file: &str, line: u32, message: String) {
        self.push(Severity::Error, kind, file, line, message);
    }

    /// A warning of `kind` in `file`, at `line`.
    pub fn warning(&mut self, kind: &'static str, file: &str, line: u32, message: String) {
        self.push(Severity::Warning, kind, file, line, message);
    }

    fn push(
        &mut self,
        severity: Severity,
        kind: &'static str,
        file: &str,
        line: u32,
        message: String,
    ) {
        self.list.push(Finding {
            section: self.section,
            severity,
            kind,
            file: file.to_owned(),
            line,
            message,
        });
    }
}

/// Whether `extension` is one of `list`, case left aside.
pub fn extension_in(extension: Option<&str>, list: &[&str]) -> bool {
    extension.is_some_and(|extension| {
        list.iter()
            .any(|listed| listed.eq_ignore_ascii_case(extension))
    })
}

/// Whether a file named `name` is a manifest of Cargo: `Cargo.toml`, case left aside (a disk
/// that ignores case reads `cargo.toml` as the manifest).
pub fn is_manifest(name: &str) -> bool {
    name.eq_ignore_ascii_case(MANIFEST)
}

/// The name of a manifest of Cargo.
pub const MANIFEST: &str = "Cargo.toml";

/// The folder of the results of the benches, under a project of `bench/`: data, not code.
pub fn in_bench_results(path: &str) -> bool {
    path.strip_prefix("bench/")
        .is_some_and(|rest| rest.contains("/resultats/"))
}

/// The folder of the documentation.
pub const DOCS: &str = "docs";
/// The folder of the specs.
pub const SPECS: &str = "docs/specs";
/// The folder of the designs.
pub const DESIGNS: &str = "docs/design";

/// The folder of the crates.
pub const CRATES: &str = "crates";

/// The extensions of Rust and Slang, written in lower case: the files that hold code.
pub const OWN_EXTENSIONS: [&str; 2] = ["rs", "slang"];

/// The crate a file under `crates/` belongs to, the folder right under it, with the path of
/// the file in that folder.
pub fn in_crate(path: &str) -> Option<(&str, &str)> {
    path.strip_prefix(CRATES)?
        .strip_prefix('/')?
        .split_once('/')
}
