//! The index of the specs, `docs/specs/README.md`, and the head of the specs of P1,
//! `docs/specs/core.md`, written from the specs themselves (`dev.spec_index.generate`): their
//! defects, how serious, the defaults D1 to D16 they cite. Their fixed texts are the templates
//! `templates/spec-index.md` and `templates/spec-head.md`, and the specs they list, in their
//! order, are those of `templates/spec-order.txt`: change the templates, never the files they
//! produce.

use std::collections::BTreeSet;
use std::path::Path;

use crate::crate_map::{GenerateError, fill, read};
use crate::text::numbered_lines;

/// The index, relative to the root of the repository.
pub const SPEC_INDEX: &str = "docs/specs/README.md";

/// The head of the specs of P1, relative to the root of the repository.
pub const SPEC_HEAD: &str = "docs/specs/core.md";

/// The folder of the specs.
const SPECS: &str = "docs/specs";

/// The fixed texts, with a line `@@<name>@@` where each generated part goes.
const INDEX_TEMPLATE: &str = include_str!("../templates/spec-index.md");
const HEAD_TEMPLATE: &str = include_str!("../templates/spec-head.md");

/// The specs, one a line, in their order; `*` before those of P1; `#` starts a comment.
const ORDER: &str = include_str!("../templates/spec-order.txt");
const ORDER_COMMENT: &str = "#";
const OF_P1: &str = "*";

/// The cell of the head of a spec that names its work package, and what follows a work package
/// shared by several.
const WORK_PACKAGE_CELL: &str = "| **Chantier**";
const SHARED_WORK_PACKAGE: &str = " (transverse)";

/// The number of defaults of the brief, D1 to D16.
const DEFAULTS: u32 = 16;

/// What a serious defect, and a defect outside the defaults of the brief, write in their cells.
const SERIOUS: &str = "haute";
const OUTSIDE_THE_LIST: &str = "hors liste";

/// What the identifiers of the requirements and of the questions start with.
const REQUIREMENT: &str = "EX-";
const QUESTION: &str = "Q-";
/// What marks an assertion not confirmed.
const TO_CHECK: &str = "à vérifier";

/// The index and the head of the specs of the repository at `root`: each file, relative to the
/// root, with its text.
pub fn generate(root: &Path) -> Result<[(&'static str, String); 2], GenerateError> {
    let order: Vec<(&str, bool)> = ORDER
        .lines()
        .filter(|line| !line.starts_with(ORDER_COMMENT) && !line.trim().is_empty())
        .map(|line| match line.strip_prefix(OF_P1) {
            Some(name) => (name, true),
            None => (line, false),
        })
        .collect();
    let mut specs = Vec::with_capacity(order.len());
    for (name, of_p1) in &order {
        let path = format!("{SPECS}/{name}.md");
        if !root.join(&path).is_file() {
            return Err(GenerateError {
                message: format!("spec absent: {path}"),
            });
        }
        specs.push((*name, *of_p1, read(root, &path)?));
    }
    let mut rows = String::new();
    let (mut defects, mut serious, mut words) = (0usize, 0usize, 0usize);
    for (name, _, text) in &specs {
        let spec = Spec::read(text);
        defects += spec.defects.len();
        serious += spec.serious();
        let word_count = word_count(text);
        words += word_count;
        rows.push_str(&format!(
            "| [`{name}`]({name}.md) | {} | `{}-F#` | {} | {} | {} | {} | {} | {word_count} |\n",
            work_package(text),
            prefix(&spec),
            spec.defects.len(),
            spec.serious(),
            distinct(text, REQUIREMENT),
            distinct(text, QUESTION),
            text.matches(TO_CHECK).count(),
        ));
    }
    rows.push_str(&format!(
        "| **Total : {} specs** | | | **{defects}** | **{serious}** | | | | **{words}** |\n",
        specs.len()
    ));
    let read_specs: Vec<Spec<'_>> = specs.iter().map(|(_, _, text)| Spec::read(text)).collect();
    let mut default_rows = String::new();
    for number in 1..=DEFAULTS {
        let citing: Vec<usize> = read_specs
            .iter()
            .map(|spec| {
                spec.defects
                    .iter()
                    .filter(|defect| cites_default(defect.field_from_end(2), number))
                    .count()
            })
            .collect();
        default_rows.push_str(&format!(
            "| D{number} | {} | {} |\n",
            citing.iter().sum::<usize>(),
            citing.iter().filter(|count| **count > 0).count()
        ));
    }
    let outside: usize = read_specs
        .iter()
        .map(|spec| {
            spec.defects
                .iter()
                .filter(|defect| {
                    defect
                        .field_from_end(2)
                        .to_ascii_lowercase()
                        .contains(OUTSIDE_THE_LIST)
                })
                .count()
        })
        .sum();
    default_rows.push_str(&format!("| hors liste | {outside} | |\n"));
    let mut serious_defects = String::new();
    for ((name, of_p1, _), spec) in specs.iter().zip(&read_specs) {
        if !of_p1 {
            continue;
        }
        for defect in spec.defects.iter().filter(|defect| defect.is_serious()) {
            let trim = |field: &str| field.trim_matches(' ').to_owned();
            let id = trim(defect.field(2)).replace('`', "");
            serious_defects.push_str(&format!(
                "| `{id}` | {} | {} | `{name}` |\n",
                trim(defect.field(3)),
                trim(defect.field_from_end(2)),
            ));
        }
    }
    Ok([
        (
            SPEC_INDEX,
            fill(
                INDEX_TEMPLATE,
                &[("spec-rows", rows), ("default-rows", default_rows)],
            )?,
        ),
        (
            SPEC_HEAD,
            fill(HEAD_TEMPLATE, &[("serious-defects", serious_defects)])?,
        ),
    ])
}

/// A spec read for its defects.
struct Spec<'t> {
    /// The rows of its defects, in order.
    defects: Vec<Row<'t>>,
}

impl<'t> Spec<'t> {
    fn read(text: &'t str) -> Self {
        Self {
            defects: numbered_lines(text)
                .map(|(_, line)| line)
                .filter(|line| defect_prefix(line).is_some())
                .map(|line| Row {
                    line,
                    fields: line.split('|').collect(),
                })
                .collect(),
        }
    }

    /// How many of its defects are serious.
    fn serious(&self) -> usize {
        self.defects
            .iter()
            .filter(|defect| defect.is_serious())
            .count()
    }
}

/// The row of a defect, cut at each `|` as `awk -F'|'` cuts it: the field 0 is the whole line,
/// the fields from 1 are the cells, the first one empty.
struct Row<'t> {
    line: &'t str,
    fields: Vec<&'t str>,
}

impl Row<'_> {
    /// The field `number`, from 1; 0 is the whole line.
    fn field(&self, number: usize) -> &str {
        match number {
            0 => self.line,
            number => self.fields.get(number - 1).copied().unwrap_or_default(),
        }
    }

    /// The field `back` places before the last one (`$(NF-back)`).
    fn field_from_end(&self, back: usize) -> &str {
        self.field(self.fields.len().saturating_sub(back))
    }

    /// Whether the defect is serious: its cell before the last one says `haute`.
    fn is_serious(&self) -> bool {
        self.field_from_end(1)
            .to_ascii_lowercase()
            .contains(SERIOUS)
    }
}

/// The three capitals of the identifier of a defect a line opens: `|`, blanks, a backquote or
/// not, three capitals, `-F` and digits. `None` when the line opens none.
fn defect_prefix(line: &str) -> Option<&str> {
    let rest = line.strip_prefix('|')?.trim_start_matches(' ');
    let rest = rest.strip_prefix('`').unwrap_or(rest);
    let capitals = rest.get(..3)?;
    let after = rest.get(3..)?.strip_prefix("-F")?;
    (capitals.bytes().all(|byte| byte.is_ascii_uppercase())
        && after
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_digit()))
    .then_some(capitals)
}

/// The work package of a spec: the second cell of the first line that opens with its cell, its
/// blanks and a mark of a shared work package left out.
fn work_package(text: &str) -> String {
    numbered_lines(text)
        .map(|(_, line)| line)
        .find(|line| line.starts_with(WORK_PACKAGE_CELL))
        .and_then(|line| line.split('|').nth(2))
        .map(|cell| cell.trim_matches(' ').replacen(SHARED_WORK_PACKAGE, "", 1))
        .unwrap_or_default()
}

/// The prefix of the identifiers of the defects of a spec: that of its first defect.
fn prefix<'s>(spec: &'s Spec<'_>) -> &'s str {
    spec.defects
        .first()
        .and_then(|row| defect_prefix(row.line))
        .unwrap_or_default()
}

/// How many distinct identifiers `start` followed by digits a text holds, each read whole.
fn distinct(text: &str, start: &str) -> usize {
    let mut seen = BTreeSet::new();
    let mut rest = text;
    while let Some(at) = rest.find(start) {
        let after = rest.get(at + start.len()..).unwrap_or_default();
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 {
            seen.insert(after.get(..digits).unwrap_or_default());
            rest = after.get(digits..).unwrap_or_default();
        } else {
            rest = after;
        }
    }
    seen.len()
}

/// The words of a text, counted as the index has always counted them: runs of bytes between
/// blanks, a blank being an ASCII space, tab, line feed, vertical tab, form feed or carriage
/// return, or the byte `0xA0`. That byte ends the encoding of `à` in UTF-8 (`vis-à-vis` counts
/// as two words): the index keeps the counts its first generator gave.
fn word_count(text: &str) -> usize {
    const BLANK_BYTE: u8 = 0xA0;
    let blank = |byte: &u8| byte.is_ascii_whitespace() || *byte == 0x0B || *byte == BLANK_BYTE;
    let bytes = text.as_bytes();
    bytes
        .iter()
        .enumerate()
        .filter(|(at, byte)| !blank(byte) && (*at == 0 || bytes.get(at - 1).is_some_and(blank)))
        .count()
}

/// Whether a cell cites the default `number`: `D<number>` not followed by a digit.
fn cites_default(cell: &str, number: u32) -> bool {
    let wanted = format!("D{number}");
    cell.match_indices(&wanted).any(|(at, _)| {
        !cell
            .as_bytes()
            .get(at + wanted.len())
            .is_some_and(u8::is_ascii_digit)
    })
}
