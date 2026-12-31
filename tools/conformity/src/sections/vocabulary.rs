//! Section 6, vocabulary: no name the project refuses, in any text file nor in any path of the
//! repository. A second list holds names that are general words of the trade in a text, and that
//! the code and the user documentation (`docs/help/`) do not write either. A third list holds names
//! that are common words in any text, and that no file, folder, package or crate bears.
//!
//! The check cuts each line into words (`crate::words`) and compares each word, and each run of
//! near words joined, with the fingerprints of `vocabulary_patterns.rs`. That file holds no name
//! in clear, and a refusal writes none: it says the file, the line and the column.

use std::borrow::Cow;

use super::{Found, MANIFEST, is_manifest};
use crate::crate_map::{CRATE_TABLE, table_rows};
use crate::maintainer_rules::OTHER_LANGUAGE_EXTENSIONS;
use crate::repository::File;
use crate::text::numbered_lines;
use crate::toml_document::{Document, Value};
use crate::vocabulary_patterns::{
    Fingerprint, REFUSED_NAME, REFUSED_NAMES, REFUSED_NAMES_IN_CODE, REFUSED_NAMES_OF_THINGS,
    is_listed,
};
use crate::words::Words;

/// The extensions of the code, written in lower case: Rust, Slang, TOML, with the languages the
/// section of the languages refuses.
const CODE_EXTENSIONS: &[&str] = &[
    crate::layout::RUST_EXTENSION,
    crate::layout::SLANG_EXTENSION,
    crate::layout::TOML_EXTENSION,
];

/// Fixed (format): the shortest run of text read between bytes that are no text. In the bytes of a
/// font, a word of a few letters comes up by chance; the texts a font holds are longer.
const LEAST_RUN_AMONG_BYTES: usize = 8;

/// The user documentation, part of the engine.
const MANUAL: &str = "docs/help";

/// Refuses the names `file` holds, in its path and in `text`, its text. `words` is the buffer the
/// lines are cut into, kept by the thread that reads.
pub fn file(file: &File, text: Option<&str>, found: &mut Found, words: &mut Words) {
    let lists: &[&[Fingerprint]] = if is_code(file) || file.under(MANUAL) {
        &[REFUSED_NAMES, REFUSED_NAMES_IN_CODE]
    } else {
        &[REFUSED_NAMES]
    };
    let mut column = |line: &str, lists: &[&[Fingerprint]]| {
        words.fill(line);
        words.column_of(|name| is_listed(name, lists))
    };
    let in_path = column(&file.path, lists);
    if let Some(column) = in_path.or_else(|| column(&file.path, &[REFUSED_NAMES_OF_THINGS])) {
        found.error(
            "refused-name-in-path",
            &file.path,
            0,
            format!("{REFUSED_NAME} (in the path, column {column})"),
        );
    }
    let text = text.unwrap_or_default();
    // The names of the other lists are refused below, in the text of the manifest or of the table.
    if is_manifest(file.name())
        && let Ok(document) = Document::read(text)
        && let Some(entry) = document.entry(&["package", "name"])
        && let Value::Text(name) = &entry.value
        && column(name, &[REFUSED_NAMES_OF_THINGS]).is_some()
    {
        found.error(
            "refused-name-in-package",
            &file.path,
            entry.line,
            format!("{REFUSED_NAME} (in the name of a package, {MANIFEST})"),
        );
    }
    if file.path == CRATE_TABLE {
        for row in table_rows(text) {
            if column(row.name, &[REFUSED_NAMES_OF_THINGS]).is_some() {
                found.error(
                    "refused-name-in-crate-table",
                    &file.path,
                    row.line,
                    format!("{REFUSED_NAME} (in the name of a crate)"),
                );
            }
        }
    }
    for (number, line) in numbered_lines(text) {
        if let Some(column) = column(&without_stray_runs(line), lists) {
            found.error(
                "refused-name",
                &file.path,
                number,
                format!("{REFUSED_NAME} (column {column})"),
            );
        }
    }
}

/// Whether `character` comes from bytes that are no text.
fn is_no_text(character: char) -> bool {
    character == char::REPLACEMENT_CHARACTER
        || (character.is_control() && !character.is_whitespace())
}

/// `line`, its runs of text shorter than [`LEAST_RUN_AMONG_BYTES`] blanked, each character at its
/// place, when it holds bytes that are no text; a line of text alone is given back as it is.
fn without_stray_runs(line: &str) -> Cow<'_, str> {
    if !line.chars().any(is_no_text) {
        return Cow::Borrowed(line);
    }
    let mut kept = String::with_capacity(line.len());
    for run in line.split_inclusive(is_no_text) {
        let text = run.trim_end_matches(is_no_text);
        if text.chars().count() < LEAST_RUN_AMONG_BYTES {
            kept.extend(run.chars().map(|_| char::REPLACEMENT_CHARACTER));
        } else {
            kept.push_str(run);
        }
    }
    Cow::Owned(kept)
}

/// Whether `file` is code.
fn is_code(file: &File) -> bool {
    file.extension().is_some_and(|extension| {
        CODE_EXTENSIONS.contains(&extension) || OTHER_LANGUAGE_EXTENSIONS.contains(&extension)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_text_is_read_whole() {
        assert!(matches!(
            without_stray_runs("a b\tc é"),
            Cow::Borrowed("a b\tc é")
        ));
    }

    /// Four letters between two bytes that are no text are blanked at their place; a longer text
    /// stays.
    #[test]
    fn a_short_run_among_bytes_is_no_word() {
        assert_eq!(
            without_stray_runs("\u{12}abcd\u{fffd}a longer text\u{fffd}"),
            "\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}a longer text\u{fffd}"
        );
    }
}
