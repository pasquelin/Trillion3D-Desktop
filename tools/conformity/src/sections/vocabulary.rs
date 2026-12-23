//! Section 6, vocabulary: the studied engine is a subject of study and a point of comparison
//! (DEC-018). It may be named in `docs/` and in the sheets and results of the benches, never in
//! the engine: not in the code, wherever it is (crates, examples, benches, tools, manifests),
//! not in the user documentation (`docs/help/`), not in a file or folder name, not in the
//! name of a package nor in the table of the crates.
//!
//! The check compares words (`crate::words`): a root is refused where it starts inside a word,
//! the words glued to it by a capital joined (a plural, a word glued in front, a change of case
//! inside the root), never across `_` or `-`; where it starts a word, the words after it joined
//! across anything (words cut by `_`); and a leading root where a word starts. The roots, and
//! the rule of the one name that is also a unit, are in `vocabulary_patterns.rs`, the one file
//! this section does not read. What is refused wrongly is let through by the list of admitted
//! words, which only the maintainer extends.

use bench_runner::BENCH_FOLDER;

use super::{DOCS, Found, MANIFEST, in_bench_results, is_manifest};
use crate::crate_map::{CRATE_TABLE, table_rows};
use crate::layout::MARKDOWN_EXTENSION;
use crate::maintainer_rules::{ADMITTED_WORDS, OTHER_LANGUAGE_EXTENSIONS};
use crate::repository::File;
use crate::text::numbered_lines;
use crate::toml_document::{Document, Value};
use crate::vocabulary_patterns::{
    CONTAINED_ROOTS, LEADING_ROOTS, PATTERNS_FILE, REFUSED_NAME, SHARED_UNIT, SHARED_UNIT_PLURAL,
    SHARED_UNIT_SYSTEM_WORDS, SHOWN_NAME_LINE,
};
use crate::words::{Words, identifiers};

/// The extensions of the code the section reads, written in lower case: Rust, Slang, TOML,
/// and the languages the section of the languages refuses.
const CODE_EXTENSIONS: &[&str] = &[
    crate::layout::RUST_EXTENSION,
    crate::layout::SLANG_EXTENSION,
    crate::layout::TOML_EXTENSION,
];

/// The user documentation, part of the engine; the rest of `docs/` is the development
/// documentation, where the studied engine is studied and compared.
const MANUAL: &str = "docs/help";

/// How a text is read: as the text of a file, or as a name (of a file, a folder, a package,
/// a crate).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reading {
    Text,
    Name,
}

/// Whether the section reads the text of `file`: code, the user documentation, a manifest or
/// the table of the crates; never the file of the patterns.
pub fn reads(file: &File) -> bool {
    file.path != PATTERNS_FILE && (lines_read(file) || is_manifest(file.name()))
}

/// Whether the section reads each line of `file`: code outside the results of the benches, the
/// user documentation, the table of the crates.
fn lines_read(file: &File) -> bool {
    (is_code(file) && !in_bench_results(&file.path))
        || file.under(MANUAL)
        || file.path == CRATE_TABLE
}

/// Refuses the names `file` holds, in its path, and in `text`, its text, when the section reads
/// it. `words` is the buffer the identifiers are cut into, kept by the thread that reads.
pub fn file(file: &File, text: Option<&str>, found: &mut Found, words: &mut Words) {
    if file.path == PATTERNS_FILE {
        return;
    }
    let manual = file.under(MANUAL);
    if let Some(text) = text
        && lines_read(file)
    {
        text_of_file(file, text, found, words);
    }
    let named = !(file.under(DOCS)
        || (file.under(BENCH_FOLDER) && file.extension() == Some(MARKDOWN_EXTENSION))
        || in_bench_results(&file.path))
        || manual;
    if named && let Some(word) = refused(&file.path, Reading::Name, words) {
        found.error(
            "refused-name-in-path",
            &file.path,
            0,
            format!("{REFUSED_NAME}: `{word}` in a file or folder name"),
        );
    }
    if let Some(text) = text {
        if is_manifest(file.name()) {
            package_name(file, text, found, words);
        }
        if file.path == CRATE_TABLE {
            crate_names(file, text, found, words);
        }
    }
}

/// Whether `file` is code the section reads.
fn is_code(file: &File) -> bool {
    file.extension().is_some_and(|extension| {
        CODE_EXTENSIONS.contains(&extension) || OTHER_LANGUAGE_EXTENSIONS.contains(&extension)
    })
}

/// Refuses each line of `text`, the text of `file`, that holds a refused name.
fn text_of_file(file: &File, text: &str, found: &mut Found, words: &mut Words) {
    if !may_hold_a_name(text) {
        return;
    }
    let (granted_path, granted_line) = SHOWN_NAME_LINE;
    let mut granted = file.path == granted_path;
    for (number, line) in numbered_lines(text) {
        // The one line granted passes once.
        if granted && line == granted_line {
            granted = false;
            continue;
        }
        if let Some(word) = refused(line, Reading::Text, words) {
            found.error(
                "refused-name",
                &file.path,
                number,
                format!("{REFUSED_NAME}: `{word}`"),
            );
        }
    }
}

/// Whether `text` may hold a refused name: once in lower case and without its `_` and `-`, it
/// holds a root, or the name shared with a unit. Every name the words find is found so (a word
/// that holds a root, or words joined from one of them), so a text that holds none is read no
/// further: most files of the repository, at the cost of one pass over each.
fn may_hold_a_name(text: &str) -> bool {
    let folded: String = text
        .chars()
        .filter(|character| *character != '_' && *character != '-')
        .map(|character| character.to_ascii_lowercase())
        .collect();
    CONTAINED_ROOTS
        .iter()
        .chain(LEADING_ROOTS.iter())
        .chain(std::iter::once(&SHARED_UNIT))
        .any(|root| folded.contains(root))
}

/// Refuses the name of the package of a manifest, `text`, read as a name.
fn package_name(file: &File, text: &str, found: &mut Found, words: &mut Words) {
    let Ok(document) = Document::read(text) else {
        return;
    };
    if let Some(entry) = document.entry(&["package", "name"])
        && let Value::Text(name) = &entry.value
        && let Some(word) = refused(name, Reading::Name, words)
    {
        found.error(
            "refused-name-in-package",
            &file.path,
            entry.line,
            format!("{REFUSED_NAME}: `{word}` in the name of a package ({MANIFEST})"),
        );
    }
}

/// Refuses the name of each crate of the table, `text`, its first column, read as a name.
fn crate_names(file: &File, text: &str, found: &mut Found, words: &mut Words) {
    for row in table_rows(text) {
        if let Some(word) = refused(row.name, Reading::Name, words) {
            found.error(
                "refused-name-in-crate-table",
                &file.path,
                row.line,
                format!("{REFUSED_NAME}: `{word}` in the name of a crate"),
            );
        }
    }
}

/// The first refused identifier of `text`, if any; each identifier is cut into `words`.
fn refused(text: &str, reading: Reading, words: &mut Words) -> Option<String> {
    if reading == Reading::Name
        && let Some(found) = refused_unit_name(text)
    {
        return Some(found);
    }
    identifiers(text)
        .map(|(_, identifier)| identifier)
        .find(|identifier| refused_identifier(identifier, reading, words))
        .map(str::to_owned)
}

/// Whether `identifier` holds a refused root, or names the system that shares its name with a
/// unit.
fn refused_identifier(identifier: &str, reading: Reading, words: &mut Words) -> bool {
    // The words are cut once for the identifier, into buffers that keep their room; each place
    // reads a slice of them.
    words.fill(identifier);
    let words = &*words;
    (0..words.count()).any(|at| {
        let joined = words.after_word(at);
        let word = words.word(at);
        // A contained root is refused where it starts inside the word, the words glued to it by
        // a capital joined (`GU` + `Object`), never across `_` or `-` (`menu_class` is two
        // words); and where it starts the word, the words after it joined across anything (a
        // root cut by `_`). Its first place in the glued words suffices: if it starts past the
        // word, none starts within it.
        let glued = words.glued(at);
        let contained = CONTAINED_ROOTS.iter().any(|root| {
            glued.find(root).is_some_and(|start| start < word.len()) || joined.starts_with(root)
        });
        let leading = LEADING_ROOTS.iter().any(|root| joined.starts_with(root));
        let refused =
            contained || leading || (reading == Reading::Text && system_of_unit(words, at));
        refused && !admitted(word, joined)
    })
}

/// Whether the word at `at` of `words` names, in a text, the system that shares its name with
/// a unit: the name followed by more letters in the word, the name or its plural followed by a
/// word of the system, or the name followed by a word joined by its capital.
fn system_of_unit(words: &Words, at: usize) -> bool {
    // Past the last word, the word is empty: it names nothing.
    let text = words.word(at);
    let glued = text.starts_with(SHARED_UNIT) && text != SHARED_UNIT && text != SHARED_UNIT_PLURAL;
    let ends_with_name = text.ends_with(SHARED_UNIT) || text.ends_with(SHARED_UNIT_PLURAL);
    let followed_by_system = ends_with_name && {
        let rest = words.after_word(at + 1);
        SHARED_UNIT_SYSTEM_WORDS
            .iter()
            .any(|system| rest.starts_with(system))
    };
    let next = words.word(at + 1);
    let joined_by_capital = text == SHARED_UNIT
        && words.joined_by_case(at + 1)
        && next.bytes().all(|byte| byte.is_ascii_alphabetic());
    glued || followed_by_system || joined_by_capital
}

/// In a name, any case: every occurrence of the name that is also a unit, but its plural, its `s`
/// in the case of the letter before it, that ends a word and is not followed by a word of the
/// system. The occurrence found, if any.
fn refused_unit_name(name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    lower.match_indices(SHARED_UNIT).find_map(|(at, _)| {
        let after = lower.get(at + SHARED_UNIT.len()..).unwrap_or_default();
        let plural_ends = after.strip_prefix('s').is_some_and(|rest| {
            !rest
                .bytes()
                .next()
                .is_some_and(|byte| byte.is_ascii_alphanumeric())
        }) && same_case_at(name, at + SHARED_UNIT.len());
        let system_follows = after
            .strip_prefix('s')
            .and_then(|rest| rest.strip_prefix(['_', '-']))
            .is_some_and(|rest| {
                SHARED_UNIT_SYSTEM_WORDS
                    .iter()
                    .any(|system| rest.starts_with(system))
            });
        let refused = !plural_ends || system_follows;
        (refused && !admitted(&lower, &lower)).then(|| name.to_owned())
    })
}

/// Whether the letters of `name` before and at `at` are both capitals or both small: the mark of
/// a plural is, where an `S` after a small letter starts a word of its own.
fn same_case_at(name: &str, at: usize) -> bool {
    let is_capital = |at: usize| name.as_bytes().get(at).map(u8::is_ascii_uppercase);
    at.checked_sub(1).and_then(is_capital) == is_capital(at)
}

/// Whether the maintainer admits the word `word`, or the words joined from it, `joined`.
fn admitted(word: &str, joined: &str) -> bool {
    ADMITTED_WORDS
        .iter()
        .any(|admitted| word == *admitted || joined.starts_with(admitted))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vocabulary_patterns::pattern;

    /// The first refused identifier of `text`, cut into buffers of its own.
    fn refused_alone(text: &str, reading: Reading) -> Option<String> {
        refused(text, reading, &mut Words::default())
    }

    /// The root at `index`, from the patterns.
    fn root(index: usize) -> &'static str {
        pattern("root", index).unwrap_or("absent")
    }

    #[test]
    fn a_root_is_found_in_every_form_of_a_word() {
        let first = root(0);
        let capital = |word: &str| {
            let mut letters = word.chars();
            letters
                .next()
                .map(|letter| letter.to_ascii_uppercase().to_string() + letters.as_str())
                .unwrap_or_default()
        };
        for text in [
            first.to_owned(),
            first.to_ascii_uppercase(),
            format!("x{first}s"),
            format!("my_{}", capital(first)),
        ] {
            assert!(refused_alone(&text, Reading::Text).is_some(), "{text}");
        }
        // A root split by separators is found by joining the words.
        let (head, tail) = first.split_at(2);
        assert!(refused_alone(&format!("{head}_{tail}"), Reading::Text).is_some());
        assert!(refused_alone("plain words, nothing refused", Reading::Text).is_none());
    }

    #[test]
    fn a_leading_root_is_found_only_where_a_word_starts() {
        let leading = root(CONTAINED_ROOTS.len());
        let (letters, digit) = leading.split_at(2);
        assert!(
            refused_alone(
                &format!("{}{digit}", letters.to_ascii_uppercase()),
                Reading::Text
            )
            .is_some()
        );
        assert!(refused_alone(&format!("{letters}_{digit}"), Reading::Text).is_some());
        assert!(refused_alone(&format!("bl{letters}{digit}"), Reading::Text).is_none());
    }

    #[test]
    fn the_unit_passes_and_the_system_does_not() {
        let (name, plural) = (SHARED_UNIT, SHARED_UNIT_PLURAL);
        let system = SHARED_UNIT_SYSTEM_WORDS[1];
        for text in [
            name.to_owned(),
            plural.to_owned(),
            format!("{plural}_per_watt"),
        ] {
            assert!(refused_alone(&text, Reading::Text).is_none(), "{text}");
        }
        for text in [
            format!("{name}_{system}"),
            format!("{plural}_{system}"),
            format!("{name}surface"),
            format!("L{}X", &name[1..]),
        ] {
            assert!(refused_alone(&text, Reading::Text).is_some(), "{text}");
        }
        for path in [
            format!("src/{plural}.rs"),
            format!("src/{plural}_per_watt.rs"),
            format!("src/{}.rs", plural.to_ascii_uppercase()),
        ] {
            assert!(refused_alone(&path, Reading::Name).is_none(), "{path}");
        }
        for path in [
            format!("src/{name}.rs"),
            format!("t3dd_{name}"),
            format!("{}-notes.txt", name.to_ascii_uppercase()),
            format!("src/{plural}_{system}.rs"),
            format!("vo{name}.rs"),
            // An `S` after a small letter is a word glued to the name, no plural.
            format!("src/L{}S.rs", &name[1..]),
            format!("src/{name}S.rs"),
        ] {
            assert!(refused_alone(&path, Reading::Name).is_some(), "{path}");
        }
    }
}
