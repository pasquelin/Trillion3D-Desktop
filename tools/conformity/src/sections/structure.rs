//! Section 4, structure: the required sections of the specs and of the designs, the rows D1 to
//! D16 of the defaults a design avoids; and in each study of Trillion3D, the note that it gives
//! notions and no ceiling (DEC-057), with references to the rules under their current names.

use super::Found;
use crate::layout::{SECTION_HEADING, SpecDoc, after_number, spec_doc};
use crate::repository::File;
use crate::text::numbered_lines;

/// The files among the studies of the reference app that are no specs: the head of P1.
/// The sections every spec holds: a line that holds each text.
const SPEC_SECTIONS: &[&str] = &[
    "## 4. Flux de bout en bout",
    "## 11. Défauts identifiés",
    "## 13. Ce qu",
    "## 14. Exigences et questions",
    "## 16. Actions et états pilotables",
];

/// The sections every design holds.
const DESIGN_SECTIONS: &[&str] = &[
    "## 7. Défauts évités",
    "## 8. Techniques appliquées",
    "### État de l'art",
    "## 9. Surface de commande",
    "### Dans l'éditeur",
    "## 11. Alternatives rejetées",
    "## 16. Validation",
];

/// How the name of a study of Trillion3D starts; a study is a file of Markdown right in a folder
/// of studies (`etudes/` of a spec, or the general studies).
const STUDY_PREFIX: &str = "trillion3d-";
/// What precedes the name of a study in the folder of a system: `NNN-etudes-<name>.md`.
const STUDIES_WORD: &str = "etudes-";
/// Fixed (format): how many lines from the top of a part of a study hold the link to its first
/// file.
const PART_MARK_LINES: usize = 3;
/// What a part of a study carries in its head, a link to its first file: only the first file
/// carries the note.
const PART_MARK: &str = "Index : [";
/// Fixed (format): the defaults of the brief, D1 to D16, the rows of
/// `docs/regles/02-defauts-a-eviter.md`: each design answers them in a row of its table.
const DEFAULTS: usize = 16;
/// The note every study of Trillion3D carries (DEC-057).
const STUDY_NOTE: &str = "Notions, pas plafond (DEC-057)";
/// Former references a study must no longer hold: the former name of the rule on Trillion3D,
/// anywhere, and the former number of the duty to read it again, in the head of the study (its
/// lines before its first section).
const STALE_RULE: &str = "11-heritage-trillion3d.md";
const STALE_DUTY: &str = "T3D-14";

/// What a file is to the section.
enum Kind {
    Spec,
    Design,
    Study,
}

/// What `file` is to the section, if it is anything: the le fichier de la spec du lot of a lot, the indexes and
/// the parts of a spec or of a design are nothing to it.
fn kind(file: &File) -> Option<Kind> {
    match spec_doc(&file.path)? {
        SpecDoc::ReferenceStudy => Some(Kind::Spec),
        SpecDoc::Design => Some(Kind::Design),
        SpecDoc::Study { direct: true } => after_number(file.name())
            .filter(|name| {
                let name = name.strip_prefix(STUDIES_WORD).unwrap_or(name);
                name.starts_with(STUDY_PREFIX)
            })
            .map(|_| Kind::Study),
        _ => None,
    }
}

/// Whether the section reads the text of `file`: a spec, a design or a study of Trillion3D.
pub fn reads(file: &File) -> bool {
    kind(file).is_some()
}

/// Refuses what `text`, the text of `file`, lacks; a file that cannot be read lacks all.
pub fn file(file: &File, text: Option<&str>, found: &mut Found) {
    let text = text.unwrap_or_default();
    match kind(file) {
        Some(Kind::Spec) => sections_present(file, text, SPEC_SECTIONS, false, found),
        Some(Kind::Design) => sections_present(file, text, DESIGN_SECTIONS, true, found),
        Some(Kind::Study) => study(file, text, found),
        None => {}
    }
}

/// Refuses each section of `sections` that no line of `text`, the text of `file`, holds, and,
/// when `defaults`, each row D1 to D16 it lacks.
fn sections_present(file: &File, text: &str, sections: &[&str], defaults: bool, found: &mut Found) {
    let mut seen = vec![false; sections.len()];
    let mut rows = [false; DEFAULTS + 1];
    for (_, line) in numbered_lines(text) {
        for (seen, section) in seen.iter_mut().zip(sections) {
            if !*seen {
                *seen = line.contains(section);
            }
        }
        if defaults
            && let Some(number) = default_row(line)
            && let Some(row) = rows.get_mut(number)
        {
            *row = true;
        }
    }
    for (section, seen) in sections.iter().zip(&seen) {
        if !seen {
            found.error(
                "missing-section",
                &file.path,
                0,
                format!("missing section \"{section}\""),
            );
        }
    }
    if defaults {
        for number in 1..=DEFAULTS {
            if !rows.get(number).copied().unwrap_or(false) {
                found.error(
                    "missing-default-row",
                    &file.path,
                    0,
                    format!("row D{number} missing from \"Défauts évités\""),
                );
            }
        }
    }
}

/// The number of the row of a default a line opens: `|`, blanks, `D`, digits, blanks, `|`.
fn default_row(line: &str) -> Option<usize> {
    let rest = line.strip_prefix('|')?.trim_start_matches(' ');
    let rest = rest.strip_prefix('D')?;
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let after = rest.get(digits..)?.trim_start_matches(' ');
    if digits == 0 || !after.starts_with('|') {
        return None;
    }
    rest.get(..digits)?.parse().ok()
}

/// Refuses a study of Trillion3D without its note, or with a former reference.
fn study(file: &File, text: &str, found: &mut Found) {
    let is_part = text
        .lines()
        .take(PART_MARK_LINES)
        .any(|line| line.starts_with(PART_MARK));
    if !is_part && !text.contains(STUDY_NOTE) {
        found.error(
            "study-note-missing",
            &file.path,
            0,
            format!(
                "a study of Trillion3D without its note \"{STUDY_NOTE}\", right after its title"
            ),
        );
    }
    let mut in_head = true;
    for (number, line) in numbered_lines(text) {
        in_head &= !line.starts_with(SECTION_HEADING);
        if line.contains(STALE_RULE) || (in_head && line.contains(STALE_DUTY)) {
            found.error(
                "study-stale-reference",
                &file.path,
                number,
                "a former reference in a study: the rule is docs/regles/11-trillion3d.md, the \
                 duty to read it again T3D-11"
                    .to_owned(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_of_a_default_is_read() {
        assert_eq!(default_row("| D12 | x |"), Some(12));
        assert_eq!(default_row("|D3| x"), Some(3));
        assert_eq!(default_row("| D | x |"), None);
        assert_eq!(default_row("| D1x |"), None);
        assert_eq!(default_row(" | D1 |"), None);
    }
}
