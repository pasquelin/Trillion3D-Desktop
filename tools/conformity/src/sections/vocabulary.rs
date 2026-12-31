//! Section 6, vocabulary: no name the project refuses, in any text file nor in any path of the
//! repository. A second list holds names that are general words of the trade in a text, and that
//! the code and the user documentation (`docs/help/`) do not write either. A third list holds names
//! that are common words in any text, and that no file, folder, package or crate bears.
//!
//! The check cuts each line into words (`crate::words`) and compares each word, and each run of
//! near words joined, with the fingerprints of `vocabulary_patterns.rs`. That file holds no name
//! in clear, and a refusal writes none: it says the file, the line and the column.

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

/// The extensions of the fonts shipped: bytes, not a text. Any short word can come up by chance in
/// them, so that only their path is read.
const FONT_EXTENSIONS: &[&str] = &["ttf", "otf"];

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
    if file
        .extension()
        .is_some_and(|extension| FONT_EXTENSIONS.contains(&extension))
    {
        return;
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
        if let Some(column) = column(line, lists) {
            found.error(
                "refused-name",
                &file.path,
                number,
                format!("{REFUSED_NAME} (column {column})"),
            );
        }
    }
}

/// Whether `file` is code.
fn is_code(file: &File) -> bool {
    file.extension().is_some_and(|extension| {
        CODE_EXTENSIONS.contains(&extension) || OTHER_LANGUAGE_EXTENSIONS.contains(&extension)
    })
}
