//! Section 5, validation gate: no crate holds code (Rust or shader) while its design is not
//! `Statut : VALIDÉ`. Only the crates of the fixed list of the maintainer are exempt (work
//! package P0, DEC-013). The work package and the design of a crate are those of
//! `tools/crates.tsv`: a missing table, a manifest that says otherwise, a crate listed twice,
//! or a crate moved to `P0` outside the fixed list are errors. A design whose head reads
//! `AMENDÉ` blocks the code of its crate until the maintainer validates it again (DEC-087).
//!
//! Code placed outside `crates/` (examples, benches, tools) needs no design; the other
//! sections still read it.

use std::collections::BTreeMap;

use super::{Found, OWN_EXTENSIONS, in_crate, is_manifest};
use crate::crate_map::CRATE_TABLE;
use crate::maintainer_rules::GATE_EXEMPT;
use crate::repository::Repository;
use crate::text::{is_blank_or_comment, numbered_lines};
use crate::toml_document::Document;

/// What starts a comment line of the table.
const TABLE_COMMENT: &str = "#";
/// The work package of the crates without a design.
const DESIGNLESS_WORK_PACKAGE: &str = "P0";
/// What the table writes for a crate without a design.
const NO_DESIGN: &str = "-";
/// The keys of a manifest that name the work package and the design of its crate.
const WORK_PACKAGE_KEY: [&str; 4] = ["package", "metadata", "t3dd", "chantier"];
const DESIGN_KEY: [&str; 4] = ["package", "metadata", "t3dd", "design"];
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

pub fn check(repository: &Repository, found: &mut Found) {
    let Some(table_text) = repository
        .file(CRATE_TABLE)
        .and_then(|file| repository.text(file))
    else {
        // Without the table, no crate can be checked against it: one error, not one per crate.
        found.error(
            "crate-table-missing",
            CRATE_TABLE,
            0,
            "missing: the gate cannot tell the work package and the design of any crate".to_owned(),
        );
        return;
    };
    let rows = read_table(&table_text, found);
    // The crates that hold code: a line of Rust or shader that is neither blank nor a comment.
    let mut with_code: BTreeMap<&str, bool> = BTreeMap::new();
    for file in &repository.files {
        let Some((crate_name, _)) = in_crate(&file.path) else {
            continue;
        };
        if !file
            .extension()
            .is_some_and(|extension| OWN_EXTENSIONS.contains(&extension))
        {
            continue;
        }
        let entry = with_code.entry(crate_name).or_insert(false);
        if !*entry && let Some(text) = repository.text(file) {
            *entry =
                numbered_lines(&text).any(|(_, line)| !is_blank_or_comment(line, CODE_COMMENT));
        }
    }
    for file in &repository.files {
        let Some(name) = manifest_crate(&file.path) else {
            continue;
        };
        // A row without its work package is no row of the crate.
        let Some(row) = rows.get(name).filter(|row| !row.work_package.is_empty()) else {
            found.error(
                "crate-not-listed",
                &file.path,
                0,
                format!("{name}: crate missing from {CRATE_TABLE}"),
            );
            continue;
        };
        let ((work_package, work_package_line), (design, design_line)) =
            match repository.text(file).map(|text| Document::read(&text)) {
                Some(Ok(document)) => (
                    text_of(&document, &WORK_PACKAGE_KEY),
                    text_of(&document, &DESIGN_KEY),
                ),
                Some(Err(error)) => {
                    found.error(
                        "manifest-unreadable",
                        &file.path,
                        error.line,
                        format!("{name}: the manifest is not TOML: {}", error.message),
                    );
                    continue;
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
            found.error(
                "manifest-disagrees",
                &file.path,
                line,
                format!(
                    "{name}: the manifest says ({work_package}, {design}), {CRATE_TABLE} says \
                     ({}, {})",
                    row.work_package, row.design
                ),
            );
            continue;
        }
        if GATE_EXEMPT.contains(&name) || !with_code.get(name).copied().unwrap_or(false) {
            continue;
        }
        let design_text = repository
            .file(&design)
            .filter(|_| design != NO_DESIGN)
            .and_then(|file| repository.text(file));
        let Some(design_text) = design_text else {
            found.error(
                "design-missing",
                &file.path,
                0,
                format!("{name}: contains code, but its design is missing ({design})"),
            );
            continue;
        };
        let lines = || numbered_lines(&design_text).map(|(_, line)| line);
        if !lines().any(|line| line.starts_with(VALIDATED)) {
            found.error(
                "design-not-validated",
                &file.path,
                0,
                format!("{name}: contains code, but {design} is not \"Statut : VALIDÉ\""),
            );
        } else if lines().any(is_amended_head) {
            // Blocking (DEC-087): no code proceeds on an amendment the maintainer has not
            // validated.
            found.error(
                "design-amended",
                &file.path,
                0,
                format!(
                    "{name}: {design} is marked \"AMENDÉ\": the amendment awaits the \
                     maintainer's validation"
                ),
            );
        }
    }
}

/// The rows of the table, by crate: the first row of each; a crate listed twice (said at its
/// second row), or declared in P0 outside the fixed list, is an error.
fn read_table<'t>(text: &'t str, found: &mut Found) -> BTreeMap<&'t str, Row> {
    let mut rows = BTreeMap::new();
    let mut counted: BTreeMap<&str, u32> = BTreeMap::new();
    for (number, line) in numbered_lines(text) {
        let fields: Vec<&str> = line.split('\t').collect();
        let name = fields.first().copied().unwrap_or_default();
        rows.entry(name).or_insert_with(|| Row {
            work_package: fields.get(1).copied().unwrap_or_default().to_owned(),
            design: fields.get(3).copied().unwrap_or_default().to_owned(),
        });
        if line.starts_with(TABLE_COMMENT) || fields.len() < 2 {
            continue;
        }
        let count = counted.entry(name).or_insert(0);
        *count += 1;
        if *count == 2 {
            found.error(
                "crate-listed-twice",
                CRATE_TABLE,
                number,
                format!("crate \"{name}\" is listed more than once"),
            );
        }
        if fields.get(1) == Some(&DESIGNLESS_WORK_PACKAGE) && !GATE_EXEMPT.contains(&name) {
            found.error(
                "p0-not-exempt",
                CRATE_TABLE,
                number,
                format!(
                    "crate \"{name}\" is declared in P0 but is not in the list of crates exempt \
                     from the gate"
                ),
            );
        }
    }
    rows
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
