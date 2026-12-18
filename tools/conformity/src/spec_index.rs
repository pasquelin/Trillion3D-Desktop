//! The index of the specs, `docs/specs/000-etudes-generales/index-des-etudes.md`, and the head of
//! the specs of P1, `docs/specs/P1/001-core/etude-reference.md`, written from the specs themselves (`dev.spec_index.generate`): their
//! defects, how serious, the defaults D1 to D16 they cite. Their fixed texts are the templates
//! `templates/spec-index.md` and `templates/spec-head.md`, and the specs they list, in their
//! order, are those of `templates/spec-order.txt`: change the templates, never the files they
//! produce.

use std::collections::BTreeSet;
use std::path::Path;

use crate::crate_map::{GenerateError, fill, read};
use crate::layout::{REFERENCE_STUDY, SPECS_FOLDER};
use crate::text::numbered_lines;

/// The index, relative to the root of the repository.
pub const SPEC_INDEX: &str = "docs/specs/000-etudes-generales/index-des-etudes.md";

/// The head of the specs of P1, relative to the root of the repository.
pub const SPEC_HEAD: &str = "docs/specs/P1/001-core/etude-reference.md";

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

/// Fixed (format): the defaults of the brief, D1 to D16, the rows of
/// `docs/regles/02-defauts-a-eviter.md`: the specs cite them, each design answers them in a row
/// of its table (`| D<n> |`).
pub(crate) const DEFAULTS: usize = 16;
/// What starts the citation of a default in a cell, before its number.
const DEFAULT_MARK: u8 = b'D';

/// Fixed (format): the files [`generate`] writes, the index of the specs and their head.
pub const GENERATED_FILES: usize = 2;

/// Fixed (format): the field of the identifier of a defect in its row, counted from 1 as
/// [`Row::field`] counts them (the first field is empty, before the first `|`): the first cell
/// of the table of the defects of a spec (`docs/regles/gabarits/spec.md`, section 11).
const IDENTIFIER_FIELD: usize = 2;
/// Fixed (format): the field of the defect itself in its row, the second cell of that table.
const DEFECT_FIELD: usize = 3;
/// Fixed (format): the field of the defaults a defect cites, counted back from the last one:
/// the cell before the last one of that table, the last field being empty, after the last `|`.
const DEFAULTS_FIELD_FROM_END: usize = 2;
/// Fixed (format): the field of the severity of a defect, counted back from the last one: the
/// last cell of that table.
const SEVERITY_FIELD_FROM_END: usize = 1;
/// Fixed (format): the capitals of the prefix of the identifier of a defect (`<SYS>-F1`,
/// `docs/regles/gabarits/spec.md`, section 11).
const PREFIX_CAPITALS: usize = 3;

/// What a serious defect, and a defect outside the defaults of the brief, write in their cells.
const SERIOUS: &str = "haute";
const OUTSIDE_THE_LIST: &str = "hors liste";

/// What the identifiers of the requirements and of the questions start with.
const REQUIREMENT: &str = "EX-";
const QUESTION: &str = "Q-";
/// What marks an assertion not confirmed.
const TO_CHECK: &str = "à vérifier";

/// The specs the index lists, in their order, each with whether it is one of P1: the lines of
/// `templates/spec-order.txt`, its comments and its blank lines left out. Read here only, for
/// the generator and its tests.
pub fn ordered_specs() -> Vec<(&'static str, bool)> {
    ORDER
        .lines()
        .filter(|line| !line.starts_with(ORDER_COMMENT) && !line.trim().is_empty())
        .map(|line| match line.strip_prefix(OF_P1) {
            Some(name) => (name, true),
            None => (line, false),
        })
        .collect()
}

/// The index and the head of the specs of the repository at `root`: each file, relative to the
/// root, with its text.
pub fn generate(root: &Path) -> Result<[(&'static str, String); GENERATED_FILES], GenerateError> {
    let order = ordered_specs();
    let mut specs = Vec::with_capacity(order.len());
    for (name, of_p1) in &order {
        let Some(folder) = spec_folder(root, name) else {
            return Err(GenerateError {
                message: format!(
                    "spec absent: {SPECS_FOLDER}/<family>/<NNN>-{name}/{REFERENCE_STUDY}.md"
                ),
            });
        };
        let path = format!("{SPECS_FOLDER}/{folder}/{REFERENCE_STUDY}.md");
        specs.push((*name, *of_p1, read(root, &path)?, folder));
    }
    let read_specs: Vec<Spec<'_>> = specs
        .iter()
        .map(|(_, _, text, _)| Spec::read(text))
        .collect();
    let mut rows = String::new();
    let (mut defects, mut serious, mut words) = (0usize, 0usize, 0usize);
    for ((name, _, text, folder), spec) in specs.iter().zip(&read_specs) {
        defects += spec.defects.len();
        serious += spec.serious();
        let word_count = word_count(text);
        words += word_count;
        rows.push_str(&format!(
            "| [`{name}`](../{folder}/{REFERENCE_STUDY}.md) | {} | `{}-F#` | {} | {} | {} | {} | {} | {word_count} |\n",
            work_package(text),
            prefix(spec),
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
    let DefaultCounts {
        cited,
        citing_specs,
        outside,
    } = default_counts(&read_specs);
    let mut default_rows = String::new();
    for number in 1..=DEFAULTS {
        default_rows.push_str(&format!(
            "| D{number} | {} | {} |\n",
            cited.get(number).copied().unwrap_or_default(),
            citing_specs.get(number).copied().unwrap_or_default()
        ));
    }
    default_rows.push_str(&format!("| {OUTSIDE_THE_LIST} | {outside} | |\n"));
    let mut serious_defects = String::new();
    for ((name, of_p1, _, _), spec) in specs.iter().zip(&read_specs) {
        if !of_p1 {
            continue;
        }
        for defect in spec.defects.iter().filter(|defect| defect.is_serious()) {
            // The identifier, its backquotes left out, written straight into the head.
            serious_defects.push_str("| `");
            serious_defects.extend(
                defect
                    .field(IDENTIFIER_FIELD)
                    .trim_matches(' ')
                    .chars()
                    .filter(|character| *character != '`'),
            );
            serious_defects.push_str(&format!(
                "` | {} | {} | `{name}` |\n",
                defect.field(DEFECT_FIELD).trim_matches(' '),
                defect
                    .field_from_end(DEFAULTS_FIELD_FROM_END)
                    .trim_matches(' '),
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

/// The folder of the spec `name`, from the folder of the specs, as `<family>/<NNN>-<name>`: the
/// folder of a family that holds a folder of that name, after its number and its dash, with the
/// study of the reference app in it. The first in the order of the names.
fn spec_folder(root: &Path, name: &str) -> Option<String> {
    let mut families: Vec<_> = std::fs::read_dir(root.join(SPECS_FOLDER))
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .collect();
    families.sort_by_key(std::fs::DirEntry::file_name);
    for family in families {
        let Ok(entries) = std::fs::read_dir(family.path()) else {
            continue;
        };
        let mut folders: Vec<_> = entries.filter_map(Result::ok).collect();
        folders.sort_by_key(std::fs::DirEntry::file_name);
        for folder in folders {
            let folder_name = folder.file_name().to_string_lossy().into_owned();
            let named = folder_name.split_once('-').is_some_and(|(number, rest)| {
                rest == name
                    && !number.is_empty()
                    && number.bytes().all(|byte| byte.is_ascii_digit())
            });
            if named
                && folder
                    .path()
                    .join(format!("{REFERENCE_STUDY}.md"))
                    .is_file()
            {
                return Some(format!(
                    "{}/{folder_name}",
                    family.file_name().to_string_lossy()
                ));
            }
        }
    }
    None
}

/// How the defects of the specs cite the defaults of the brief, by the number of the default
/// (0 unused).
struct DefaultCounts {
    /// How many defects cite each default.
    cited: [usize; DEFAULTS + 1],
    /// How many specs have a defect that cites it.
    citing_specs: [usize; DEFAULTS + 1],
    /// How many defects say they are outside the list.
    outside: usize,
}

/// How the defects of `specs` cite the defaults. Each cell of the defaults is read once: the
/// defaults it cites, and whether it says it is outside the list.
fn default_counts(specs: &[Spec<'_>]) -> DefaultCounts {
    let mut counts = DefaultCounts {
        cited: [0; DEFAULTS + 1],
        citing_specs: [0; DEFAULTS + 1],
        outside: 0,
    };
    for spec in specs {
        let mut in_spec = [false; DEFAULTS + 1];
        for defect in &spec.defects {
            let cell = defect.field_from_end(DEFAULTS_FIELD_FROM_END);
            // A default the cell cites twice counts once for the defect.
            let mut in_cell = [false; DEFAULTS + 1];
            for number in cited_defaults(cell) {
                if let Some(seen) = in_cell.get_mut(number) {
                    *seen = true;
                }
            }
            for ((count, seen), cites) in counts.cited.iter_mut().zip(&mut in_spec).zip(in_cell) {
                *count += usize::from(cites);
                *seen |= cites;
            }
            if contains_ignoring_case(cell, OUTSIDE_THE_LIST) {
                counts.outside += 1;
            }
        }
        for (count, seen) in counts.citing_specs.iter_mut().zip(in_spec) {
            *count += usize::from(seen);
        }
    }
    counts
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

    /// Whether the defect is serious: its last cell, the field before the last one
    /// ([`SEVERITY_FIELD_FROM_END`]), says `haute`.
    fn is_serious(&self) -> bool {
        contains_ignoring_case(self.field_from_end(SEVERITY_FIELD_FROM_END), SERIOUS)
    }
}

/// The three capitals of the identifier of a defect a line opens: `|`, blanks, a backquote or
/// not, three capitals, `-F` and digits. `None` when the line opens none.
fn defect_prefix(line: &str) -> Option<&str> {
    let rest = line.strip_prefix('|')?.trim_start_matches(' ');
    let rest = rest.strip_prefix('`').unwrap_or(rest);
    let capitals = rest.get(..PREFIX_CAPITALS)?;
    let after = rest.get(PREFIX_CAPITALS..)?.strip_prefix("-F")?;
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
        .find_map(|line| line.strip_prefix(WORK_PACKAGE_CELL))
        // The end of the first cell, then the second.
        .and_then(|rest| rest.split('|').nth(1))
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
    /// Fixed (format): the byte the first generator of the index read as a blank, besides the
    /// blanks of ASCII.
    const BLANK_BYTE: u8 = 0xA0;
    /// Fixed (standard): the vertical tab of ASCII, a blank that `is_ascii_whitespace` leaves
    /// out.
    const VERTICAL_TAB: u8 = 0x0B;
    let blank =
        |byte: &u8| byte.is_ascii_whitespace() || *byte == VERTICAL_TAB || *byte == BLANK_BYTE;
    let bytes = text.as_bytes();
    bytes
        .iter()
        .enumerate()
        .filter(|(at, byte)| !blank(byte) && (*at == 0 || bytes.get(at - 1).is_some_and(blank)))
        .count()
}

/// The defaults a cell cites, each as often as it is cited: `D` then a number from 1 to
/// [`DEFAULTS`], written without a leading zero and not followed by a digit.
fn cited_defaults(cell: &str) -> impl Iterator<Item = usize> {
    let bytes = cell.as_bytes();
    bytes
        .iter()
        .enumerate()
        .filter(|(_, byte)| **byte == DEFAULT_MARK)
        .filter_map(move |(at, _)| {
            let digits = bytes.get(at + 1..)?;
            let count = digits
                .iter()
                .take_while(|byte| byte.is_ascii_digit())
                .count();
            let written = digits.get(..count)?;
            if written.first() == Some(&b'0') {
                return None;
            }
            // Digits only: a number too large for a count cites no default.
            let number: usize = std::str::from_utf8(written).ok()?.parse().ok()?;
            (1..=DEFAULTS).contains(&number).then_some(number)
        })
}

/// Whether `text` holds `wanted`, written in small letters, its ASCII letters compared without
/// case.
fn contains_ignoring_case(text: &str, wanted: &str) -> bool {
    text.as_bytes()
        .windows(wanted.len())
        .any(|window| window.eq_ignore_ascii_case(wanted.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_of_a_cell_are_read_once() {
        let cited = |cell: &str| cited_defaults(cell).collect::<Vec<_>>();
        assert_eq!(cited(" D1, D16 "), [1, 16]);
        assert_eq!(cited("D1D2 and D12"), [1, 2, 12]);
        // A number with a leading zero, or out of the defaults, cites none.
        assert_eq!(cited("D01 D0 D17 D123 D"), Vec::<usize>::new());
        assert!(contains_ignoring_case("Hors Liste", OUTSIDE_THE_LIST));
        assert!(!contains_ignoring_case("hors", OUTSIDE_THE_LIST));
    }

    /// A defect that cites a default twice counts once, as the index always counted it (second
    /// review of LT4, F1).
    #[test]
    fn a_defect_counts_once_for_each_default_it_cites() {
        let first = "| `ABC-F1` | x | D3, voir D3 | haute |\n| ABC-F2 | y | D3 | basse |\n";
        let second = "| `ABD-F1` | z | D3 (D3) | basse |\n";
        let specs = [Spec::read(first), Spec::read(second)];
        let counts = default_counts(&specs);
        assert_eq!(counts.cited.get(3), Some(&3));
        assert_eq!(counts.citing_specs.get(3), Some(&2));
    }
}
