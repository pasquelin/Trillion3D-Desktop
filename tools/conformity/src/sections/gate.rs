//! Section 5, validation gate: no crate holds code (Rust or shader) while its design is not
//! `Statut : VALIDÉ`. Only the crates of the fixed list of the maintainer are exempt (work
//! package P0, DEC-013). The work package and the design of a crate are those of
//! `tools/crates.tsv`: a missing table, a manifest that says otherwise, a crate listed twice,
//! or a crate moved to `P0` outside the fixed list are errors. A design whose head reads
//! `AMENDÉ` blocks the code of its crate until the maintainer validates it again (DEC-087).
//!
//! The table is read before the pass. The pass gives the section the code of the crates, their
//! manifests and the designs the table names; it keeps only which crates hold code, what each
//! manifest says and the status of each design, and concludes once the pass is done.
//!
//! Code placed outside `crates/` (examples, benches, tools) needs no design; the other
//! sections still read it.

use std::collections::{BTreeMap, BTreeSet};

use super::{Found, OWN_EXTENSIONS, in_crate, is_manifest};
use crate::crate_map::{CRATE_TABLE, table_rows};
use crate::maintainer_rules::GATE_EXEMPT;
use crate::repository::File;
use crate::text::{is_blank_or_comment, numbered_lines};
use crate::toml_document::Document;

/// The work package of the crates without a design.
const DESIGNLESS_WORK_PACKAGE: &str = "P0";
/// What the table writes for a crate without a design.
const NO_DESIGN: &str = "-";
/// The keys of a manifest that name the work package and the design of its crate.
const WORK_PACKAGE_KEY: &[&str] = &["package", "metadata", "t3dd", "chantier"];
const DESIGN_KEY: &[&str] = &["package", "metadata", "t3dd", "design"];
/// The line of the validation block of a validated design.
const VALIDATED: &str = "- Statut : VALIDÉ";
/// The line of the head of an amended design: `| **Statut** |`, blanks, `AMENDÉ`, blanks, `|`.
const STATUS_CELL: &str = "| **Statut** |";
const AMENDED: &str = "AMENDÉ";
/// What starts a comment line in Rust and in Slang.
const CODE_COMMENT: &str = "//";

/// The work package and the design a row of the table gives a crate.
struct Row {
    work_package: String,
    design: String,
}

/// What the gate knows before the pass: the rows of the table, and the designs they name.
pub struct Setup {
    rows: BTreeMap<String, Row>,
    designs: BTreeSet<String>,
}

/// What a manifest of a crate says, read in the pass.
enum Manifest {
    /// The table does not list its crate.
    NotListed { name: String },
    /// It is not TOML.
    Unreadable {
        name: String,
        line: u32,
        message: String,
    },
    /// It says another work package or another design than the table.
    Disagrees {
        name: String,
        line: u32,
        work_package: String,
        design: String,
    },
    /// It agrees with the table.
    Agrees { name: String },
}

/// What a design says of itself.
#[derive(Clone, Copy)]
struct Status {
    validated: bool,
    amended: bool,
}

/// What the pass gives the gate, from a run of files in their order.
#[derive(Default)]
pub struct Gathered {
    /// The crates that hold code: a line of Rust or shader that is neither blank nor a comment.
    with_code: BTreeSet<String>,
    /// Each manifest of a crate, with its path, in the order of the files.
    manifests: Vec<(String, Manifest)>,
    /// The status of each design the table names that the pass read.
    designs: BTreeMap<String, Status>,
}

impl Gathered {
    /// Adds what a later run of files gave.
    pub fn merge(&mut self, later: Gathered) {
        self.with_code.extend(later.with_code);
        self.manifests.extend(later.manifests);
        self.designs.extend(later.designs);
    }
}

/// Reads the table, `table` (`None`: missing): its rows, by crate, the first row of each; a
/// crate listed twice (said at its second row), or declared in P0 outside the fixed list, is
/// an error. Without the table, no crate can be checked against it: one error, not one per
/// crate, and no setup.
pub fn set_up(table: Option<&str>, found: &mut Found) -> Option<Setup> {
    let Some(table) = table else {
        found.error(
            "crate-table-missing",
            CRATE_TABLE,
            0,
            "missing: the gate cannot tell the work package and the design of any crate".to_owned(),
        );
        return None;
    };
    let mut rows = BTreeMap::new();
    let mut counted: BTreeMap<&str, u32> = BTreeMap::new();
    for row in table_rows(table) {
        rows.entry(row.name.to_owned()).or_insert_with(|| Row {
            work_package: row.work_package.to_owned(),
            design: row.design.to_owned(),
        });
        // A row of its name alone says nothing of its crate.
        if row.fields <= 1 {
            continue;
        }
        let count = counted.entry(row.name).or_insert(0);
        let listed_before = *count;
        *count += 1;
        // Said once, at its second row.
        if listed_before == 1 {
            found.error(
                "crate-listed-twice",
                CRATE_TABLE,
                row.line,
                format!("crate \"{}\" is listed more than once", row.name),
            );
        }
        if row.work_package == DESIGNLESS_WORK_PACKAGE && !GATE_EXEMPT.contains(&row.name) {
            found.error(
                "p0-not-exempt",
                CRATE_TABLE,
                row.line,
                format!(
                    "crate \"{}\" is declared in P0 but is not in the list of crates exempt \
                     from the gate",
                    row.name
                ),
            );
        }
    }
    let designs = rows
        .values()
        .filter(|row| row.design != NO_DESIGN)
        .map(|row| row.design.clone())
        .collect();
    Some(Setup { rows, designs })
}

impl Setup {
    /// Whether the gate reads the text of `file`: code of a crate, a manifest of a crate, or a
    /// design the table names.
    pub fn reads(&self, file: &File) -> bool {
        code_crate(file).is_some()
            || manifest_crate(&file.path).is_some()
            || self.designs.contains(&file.path)
    }

    /// Takes what the gate needs of `text`, the text of `file` (`None`: unread).
    pub fn file(&self, file: &File, text: Option<&str>, gathered: &mut Gathered) {
        if let Some(name) = code_crate(file) {
            if !gathered.with_code.contains(name)
                && text.is_some_and(|text| {
                    numbered_lines(text).any(|(_, line)| !is_blank_or_comment(line, CODE_COMMENT))
                })
            {
                gathered.with_code.insert(name.to_owned());
            }
        } else if let Some(name) = manifest_crate(&file.path) {
            let manifest = self.manifest(name, text);
            gathered.manifests.push((file.path.clone(), manifest));
        }
        if self.designs.contains(&file.path)
            && let Some(text) = text
        {
            let lines = || numbered_lines(text).map(|(_, line)| line);
            let status = Status {
                validated: lines().any(|line| line.starts_with(VALIDATED)),
                amended: lines().any(is_amended_head),
            };
            gathered.designs.insert(file.path.clone(), status);
        }
    }

    /// What the manifest of the crate `name`, `text`, says against the table.
    fn manifest(&self, name: &str, text: Option<&str>) -> Manifest {
        let name = name.to_owned();
        // A row without its work package is no row of the crate.
        let Some(row) = self
            .rows
            .get(&name)
            .filter(|row| !row.work_package.is_empty())
        else {
            return Manifest::NotListed { name };
        };
        let ((work_package, work_package_line), (design, design_line)) =
            match text.map(Document::read) {
                Some(Ok(document)) => (
                    text_of(&document, WORK_PACKAGE_KEY),
                    text_of(&document, DESIGN_KEY),
                ),
                Some(Err(error)) => {
                    return Manifest::Unreadable {
                        name,
                        line: error.line,
                        message: error.message,
                    };
                }
                None => ((String::new(), 0), (String::new(), 0)),
            };
        // The table is authoritative: changing the work package or the design in a manifest
        // does not move the gate (a crate declared `P0` would escape it).
        if work_package != row.work_package || design != row.design {
            let line = if work_package == row.work_package {
                design_line
            } else {
                work_package_line
            };
            return Manifest::Disagrees {
                name,
                line,
                work_package,
                design,
            };
        }
        Manifest::Agrees { name }
    }
}

/// Refuses, manifest by manifest in the order of the files, what the pass gathered.
pub fn conclude(setup: &Setup, gathered: &Gathered, found: &mut Found) {
    for (path, manifest) in &gathered.manifests {
        let name = match manifest {
            Manifest::NotListed { name } => {
                found.error(
                    "crate-not-listed",
                    path,
                    0,
                    format!("{name}: crate missing from {CRATE_TABLE}"),
                );
                continue;
            }
            Manifest::Unreadable {
                name,
                line,
                message,
            } => {
                found.error(
                    "manifest-unreadable",
                    path,
                    *line,
                    format!("{name}: the manifest is not TOML: {message}"),
                );
                continue;
            }
            Manifest::Disagrees {
                name,
                line,
                work_package,
                design,
            } => {
                let (row_work_package, row_design) = setup
                    .rows
                    .get(name)
                    .map(|row| (row.work_package.as_str(), row.design.as_str()))
                    .unwrap_or_default();
                found.error(
                    "manifest-disagrees",
                    path,
                    *line,
                    format!(
                        "{name}: the manifest says ({work_package}, {design}), {CRATE_TABLE} \
                         says ({row_work_package}, {row_design})"
                    ),
                );
                continue;
            }
            Manifest::Agrees { name } => name,
        };
        if GATE_EXEMPT.contains(&name.as_str()) || !gathered.with_code.contains(name) {
            continue;
        }
        let design = setup
            .rows
            .get(name)
            .map(|row| row.design.as_str())
            .unwrap_or_default();
        let Some(status) = gathered.designs.get(design) else {
            found.error(
                "design-missing",
                path,
                0,
                format!("{name}: contains code, but its design is missing ({design})"),
            );
            continue;
        };
        if !status.validated {
            found.error(
                "design-not-validated",
                path,
                0,
                format!("{name}: contains code, but {design} is not \"Statut : VALIDÉ\""),
            );
        } else if status.amended {
            // Blocking (DEC-087): no code proceeds on an amendment the maintainer has not
            // validated.
            found.error(
                "design-amended",
                path,
                0,
                format!(
                    "{name}: {design} is marked \"AMENDÉ\": the amendment awaits the \
                     maintainer's validation"
                ),
            );
        }
    }
}

/// The crate whose code `file` is: a file of Rust or of Slang under `crates/<name>/`.
fn code_crate(file: &File) -> Option<&str> {
    let (name, _) = in_crate(&file.path)?;
    file.extension()
        .is_some_and(|extension| OWN_EXTENSIONS.contains(&extension))
        .then_some(name)
}

/// The crate whose manifest is at `path`: `crates/<name>/Cargo.toml`, the name of the
/// manifest compared without case.
fn manifest_crate(path: &str) -> Option<&str> {
    let (name, file) = in_crate(path)?;
    is_manifest(file).then_some(name)
}

/// The text at `path` in `document`, with its line; empty, and line 0, when it holds none.
fn text_of(document: &Document, path: &[&str]) -> (String, u32) {
    document
        .entry(path)
        .and_then(|entry| {
            entry
                .value
                .as_text()
                .map(|text| (text.to_owned(), entry.line))
        })
        .unwrap_or_default()
}

/// Whether `line` is the head line of a design marked `AMENDÉ`.
fn is_amended_head(line: &str) -> bool {
    line.strip_prefix(STATUS_CELL).is_some_and(|rest| {
        rest.trim_start_matches(' ')
            .strip_prefix(AMENDED)
            .is_some_and(|rest| rest.trim_start_matches(' ').starts_with('|'))
    })
}
