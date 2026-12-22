//! Section 3, documentation: no C, C++ or shader code block, no marker of the studied engine's
//! code and no path of its source in `docs/`; no code block in a spec; no relative link of
//! `docs/specs/` to what the repository does not hold; an identifier of the
//! studied engine's form in a spec or a design is a warning. And in every file the repository
//! lists, no local path of a machine: those live in `.ue-ref/`, never in the repository.

use super::{DOCS, Found, beside};
use crate::layout::{MARKDOWN_EXTENSION, SPECS_FOLDER, spec_doc};
use crate::repository::{File, Repository};
use crate::text::{fence_language, is_fence, is_word_byte, numbered_lines};
use crate::vocabulary_patterns::{
    ENGINE_CODE, ENGINE_CODE_MARKERS, ENGINE_IDENTIFIER_PREFIXES, ENGINE_IDENTIFIERS_ALLOWED,
    ENGINE_LIKE_IDENTIFIER, ENGINE_SHADER_LANGUAGES, ENGINE_SOURCE_EXTENSIONS,
    ENGINE_SOURCE_FOLDERS, ENGINE_SOURCE_PATH,
};

/// The languages of a code block refused in the documentation: C, C++ and the shading
/// languages; those of the studied engine are added from its patterns.
const CODE_BLOCK_LANGUAGES: &[&str] = &["c", "cc", "cpp", "c++", "cxx", "h", "hpp", "hlsl", "glsl"];

/// The directive of C that includes a file, before `<` or `"`.
const INCLUDE_DIRECTIVE: &str = "include";

/// The extension of a C header, refused in a text only after as many characters of a name as
/// the setting `dev.conformity.header_stem_chars` asks.
const HEADER_EXTENSION: &str = "h";

/// The folders under which a system keeps the home of each user, on macOS and Linux.
const HOME_FOLDERS: &[&str] = &["/Users/", "/home/"];
/// The home of a user on Windows, after the letter of a drive; and the same with its separator
/// doubled, as a text of Rust, JSON or TOML writes it.
const WINDOWS_HOMES: &[&str] = &[":\\Users", ":\\\\Users"];
/// What may follow the name of a user to end a path of macOS or Linux, besides a separator: a
/// quote, a backquote, the backslash of a quote escaped, a mark that closes or separates what a
/// text or a list of paths holds, or the end of the line, when the path is absolute (its first `/`
/// after no character of a path), so that a folder `home` inside a relative path is no home.
const NAME_ENDS: &[char] = &[
    '"', '\'', '’', '”', '»', '`', '\\', ')', ']', '}', '<', '>', ',', ';', ':', '|', '&', '!',
    '?', '*', '#', '=', '%', '\t',
];
/// The quotes a text puts around a path, each with the one that closes it. A name of several words
/// ends at a closing quote only when its opening one stands right before the path: the quote of a
/// sentence that goes on after a path ends no name.
const QUOTES: &[(char, char)] = &[
    ('"', '"'),
    ('\'', '\''),
    ('`', '`'),
    ('‘', '’'),
    ('“', '”'),
    ('«', '»'),
];
/// What follows a path of a list of paths (`PATH`) before the next one, an absolute path: it ends
/// a name of several words, where a `:` alone may be the one of a sentence. The two separators
/// after the scheme of an address (`https://`) are no next path.
const NEXT_OF_A_LIST: &str = ":/";

/// What stands between the text of a link of Markdown and its target.
const LINK_TARGET: &str = "](";

/// Refuses what `text`, the text of `file`, holds: the section reads every file. A name is read
/// as a C header after `header_stem_chars` characters (`dev.conformity.header_stem_chars`).
pub fn file(
    repository: &Repository,
    file: &File,
    text: Option<&str>,
    header_stem_chars: usize,
    found: &mut Found,
) {
    let in_docs = file.under(DOCS);
    let doc = spec_doc(&file.path);
    let in_specs = doc.is_some_and(|doc| doc.is_spec_text());
    let links_checked = file.under(SPECS_FOLDER) && file.extension() == Some(MARKDOWN_EXTENSION);
    let identifiers_warned = in_specs || doc.is_some_and(|doc| doc.is_design_text());
    let Some(text) = text else {
        return;
    };
    local_paths(file, text, found);
    if !in_docs {
        return;
    }
    // Whether the line read lies in a code block: a block is refused at its opening fence
    // only.
    let mut in_block = false;
    for (number, line) in numbered_lines(text) {
        documentation_line(file, number, line, header_stem_chars, found);
        let fence = is_fence(line);
        let opens = fence && !in_block;
        in_block ^= fence;
        if in_specs && opens {
            found.error(
                "spec-code-block",
                &file.path,
                number,
                "a code block in a study of the reference app: a spec describes behaviours"
                    .to_owned(),
            );
        }
        if links_checked && !in_block {
            for target in relative_links(line) {
                if !beside(&file.path, target).is_some_and(|path| repository.holds(&path)) {
                    found.error(
                        "dead-link",
                        &file.path,
                        number,
                        format!(
                            "a link to a file or a folder the repository does not hold ({target})"
                        ),
                    );
                }
            }
        }
        if identifiers_warned {
            for identifier in engine_like_identifiers(line) {
                found.warning(
                    "engine-like-identifier",
                    &file.path,
                    number,
                    format!("{ENGINE_LIKE_IDENTIFIER}: `{identifier}`"),
                );
            }
        }
    }
}

/// The targets of the relative links `line` writes (`[text](target)`), without the part of the
/// file they aim at (`#…`). An address (`https:`), a path from the root of a site (`/…`), a part of
/// the same file (`#…`) and what a code span holds are none.
fn relative_links(line: &str) -> impl Iterator<Item = &str> {
    line.match_indices(LINK_TARGET).filter_map(|(at, _)| {
        let (before, after) = line.split_at_checked(at)?;
        let in_code_span = before.matches('`').fold(false, |inside, _| !inside);
        if in_code_span {
            return None;
        }
        let target = after.strip_prefix(LINK_TARGET)?.trim_start();
        let target = match target.strip_prefix('<') {
            Some(target) => target.split('>').next(),
            None => target.split([')', ' ', '\t']).next(),
        }?;
        let path = target.split('#').next()?;
        let first = path.split('/').next()?;
        (!first.is_empty() && !first.contains(':')).then_some(path)
    })
}

/// What one line of the documentation holds that the documentation refuses.
fn documentation_line(
    file: &File,
    number: u32,
    line: &str,
    header_stem_chars: usize,
    found: &mut Found,
) {
    if let Some(language) = fence_language(line)
        && (CODE_BLOCK_LANGUAGES.contains(&language) || ENGINE_SHADER_LANGUAGES.contains(&language))
    {
        found.error(
            "cpp-code-block",
            &file.path,
            number,
            format!("a code block of `{language}` in docs/"),
        );
    }
    if holds_include(line)
        || ENGINE_CODE_MARKERS
            .iter()
            .any(|marker| line.contains(marker))
    {
        found.error(
            "engine-code-marker",
            &file.path,
            number,
            ENGINE_CODE.to_owned(),
        );
    }
    if names_engine_source(line, header_stem_chars) {
        found.error(
            "engine-source-path",
            &file.path,
            number,
            ENGINE_SOURCE_PATH.to_owned(),
        );
    }
}

/// Whether `line` holds the directive of C that includes a file: `#`, blanks, `include`,
/// blanks, then `<` or `"`.
fn holds_include(line: &str) -> bool {
    line.match_indices('#').any(|(at, _)| {
        let rest = line.get(at + 1..).unwrap_or_default().trim_start();
        rest.strip_prefix(INCLUDE_DIRECTIVE)
            .is_some_and(|rest| rest.trim_start().starts_with(['<', '"']))
    })
}

/// Whether `line` names a folder of the studied engine's source, or one of its source files: a C
/// header after `header_stem_chars` characters of a name.
fn names_engine_source(line: &str, header_stem_chars: usize) -> bool {
    if ENGINE_SOURCE_FOLDERS
        .iter()
        .any(|folder| line.contains(folder))
    {
        return true;
    }
    let bytes = line.as_bytes();
    line.match_indices('.').any(|(at, _)| {
        let before = |count: usize| {
            at >= count
                && bytes
                    .get(at - count..at)
                    .is_some_and(|stem| stem.iter().all(|byte| is_word_byte(*byte)))
        };
        let ends_word = |length: usize| {
            bytes
                .get(at + 1 + length)
                .is_none_or(|byte| !is_word_byte(*byte))
        };
        let rest = line.get(at + 1..).unwrap_or_default();
        let source = ENGINE_SOURCE_EXTENSIONS.iter().any(|extension| {
            rest.starts_with(extension) && ends_word(extension.len()) && before(1)
        });
        let header = rest.starts_with(HEADER_EXTENSION)
            && ends_word(HEADER_EXTENSION.len())
            && before(header_stem_chars);
        source || header
    })
}

/// The identifiers of `line` in the studied engine's form: a one-letter prefix, a capital, at
/// least two small letters, then letters and digits; after the start of the line or a
/// character that is neither a letter, a digit nor `_`. The allowed ones are left out.
fn engine_like_identifiers(line: &str) -> Vec<&str> {
    let bytes = line.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let starts = (at == 0 || bytes.get(at - 1).is_some_and(|byte| !is_word_byte(*byte)))
            && bytes
                .get(at)
                .is_some_and(|byte| ENGINE_IDENTIFIER_PREFIXES.as_bytes().contains(byte))
            && matches!(
                bytes.get(at + 1..),
                Some([capital, small, next_small, ..])
                    if capital.is_ascii_uppercase()
                        && small.is_ascii_lowercase()
                        && next_small.is_ascii_lowercase()
            );
        if !starts {
            at += 1;
            continue;
        }
        // The capital and the small letters are letters: the identifier runs on from them.
        let mut end = at + 1;
        while bytes.get(end).is_some_and(u8::is_ascii_alphanumeric) {
            end += 1;
        }
        let identifier = line.get(at..end).unwrap_or_default();
        if !ENGINE_IDENTIFIERS_ALLOWED.contains(&identifier) {
            found.push(identifier);
        }
        // The search goes on after the match, and the character after it may start the next
        // one only if it could stand before one.
        at = end;
    }
    found
}

/// Refuses each local path of a machine in `text`: a folder under the home of a user, on macOS,
/// Linux or Windows.
fn local_paths(file: &File, text: &str, found: &mut Found) {
    // A text that holds no folder of the homes is read no further: most files.
    if !HOME_FOLDERS
        .iter()
        .chain(WINDOWS_HOMES.iter())
        .any(|folder| text.contains(folder))
    {
        return;
    }
    for (number, line) in numbered_lines(text) {
        if holds_local_path(line) {
            found.error(
                "local-path",
                &file.path,
                number,
                "a local path of a machine in a file of the repository: local paths live in \
                 .ue-ref/; a test makes the path it needs at run time"
                    .to_owned(),
            );
        }
    }
}

/// Whether `line` holds a path under the home of a user.
fn holds_local_path(line: &str) -> bool {
    let unix = HOME_FOLDERS.iter().any(|folder| {
        line.match_indices(folder).any(|(at, _)| {
            // A name may hold any letter, accented or not.
            let in_name =
                |character: char| character.is_alphanumeric() || "._-".contains(character);
            let rest = line.get(at + folder.len()..).unwrap_or_default();
            let after = rest.trim_start_matches(in_name);
            let before = line.get(..at).and_then(|head| head.chars().next_back());
            let absolute = before.is_none_or(|before| !in_name(before) && before != '~');
            // Whether `end`, after the words of a name, closes the quote that opens the path.
            let closes_its_quote = |end: &str| {
                let closing = end.strip_prefix('\\').unwrap_or(end).chars().next();
                QUOTES
                    .iter()
                    .any(|&(open, close)| before == Some(open) && closing == Some(close))
            };
            after.len() < rest.len()
                && match after.chars().next() {
                    Some('/') => true,
                    // A name of several words, which a separator, the quote that closes the path
                    // or the next path of a list ends.
                    Some(' ') => {
                        let end = after.trim_start_matches(|of| in_name(of) || of == ' ');
                        let words = after.strip_suffix(end).unwrap_or_default();
                        let next_of_a_list = end
                            .strip_prefix(NEXT_OF_A_LIST)
                            .is_some_and(|next| !next.starts_with('/'));
                        let ends = end.starts_with('/') || next_of_a_list || closes_its_quote(end);
                        absolute && ends && !words.ends_with(' ')
                    }
                    Some(after) => absolute && NAME_ENDS.contains(&after),
                    None => absolute,
                }
        })
    });
    unix || WINDOWS_HOMES.iter().any(|home| {
        line.match_indices(home).any(|(at, _)| {
            at > 0
                && line
                    .as_bytes()
                    .get(at - 1)
                    .is_some_and(u8::is_ascii_alphabetic)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_paths_are_found_in_their_three_forms() {
        let home = |folder: &str, name: &str| format!("see {folder}{name}/x");
        assert!(holds_local_path(&home(HOME_FOLDERS[0], "ann")));
        assert!(holds_local_path(&home(HOME_FOLDERS[1], "a.b-c")));
        assert!(holds_local_path(&format!("C{}\\ann", WINDOWS_HOMES[0])));
        assert!(holds_local_path(&format!(
            "\"C{}\\\\ann\"",
            WINDOWS_HOMES[1]
        )));
        // The name of the user ends the line, or a text.
        assert!(holds_local_path(&format!("{}ann", HOME_FOLDERS[0])));
        assert!(holds_local_path(&format!("\"{}ann\";", HOME_FOLDERS[1])));
        // A mark of a text, or of a list of paths, ends it too; a name may be accented.
        for end in [
            ")", ",", ";", "]", "}", "<br>", ">", ":/tmp", "»", "”", "\\\"", "%20x", "\tx",
        ] {
            assert!(
                holds_local_path(&format!("(see {}ann{end}", HOME_FOLDERS[0])),
                "{end}"
            );
        }
        assert!(holds_local_path(&format!("{}zoé/x", HOME_FOLDERS[0])));
        // A name may hold spaces: the separator after it tells it from a sentence.
        assert!(holds_local_path(&home(HOME_FOLDERS[0], "ann de la tour")));
        // So does the quote that opens the path, closed, or the next path of a list.
        for (open, close) in QUOTES {
            let quoted = format!("see {open}{}ann de la tour{close}", HOME_FOLDERS[0]);
            assert!(holds_local_path(&quoted), "{quoted}");
        }
        let escaped = format!("\\\"{}ann de la tour\\\"", HOME_FOLDERS[0]);
        assert!(holds_local_path(&escaped));
        let list = format!("PATH={}ann de la tour:/bin", HOME_FOLDERS[0]);
        assert!(holds_local_path(&list));
        // A route of several words with a separator after them is refused wrongly: nothing tells
        // it from a home (a limit the manual says).
        assert!(holds_local_path(&format!(
            "the route {}page or docs/x",
            HOME_FOLDERS[1]
        )));
        // So is a quoted sentence that starts with such a route.
        assert!(holds_local_path(&format!(
            "\"{}page is shown first\"",
            HOME_FOLDERS[1]
        )));
        for sentence in [
            "ann and more",
            "ann or https://example.org/x",
            "ann and /tmp/x",
            "ann and more / less",
            "ann and the \"rest\"",
            "ann and more: less",
        ] {
            assert!(
                !holds_local_path(&format!("{}{sentence}", HOME_FOLDERS[0])),
                "{sentence}"
            );
        }
        // A folder `home` inside a relative path is no home, but with a separator after the
        // name it is refused anywhere, as the former check refused it.
        assert!(!holds_local_path(&format!(
            "\"elsewhere{}config\"",
            HOME_FOLDERS[1]
        )));
        assert!(holds_local_path(&format!(
            "elsewhere{}ann/x",
            HOME_FOLDERS[1]
        )));
        assert!(!holds_local_path(&format!("{}[A-Z]+/", HOME_FOLDERS[0])));
        assert!(!holds_local_path(&format!("{}/", HOME_FOLDERS[0])));
        assert!(!holds_local_path(&format!("]{}", WINDOWS_HOMES[0])));
    }

    #[test]
    fn identifiers_of_the_studied_form_are_found() {
        let allowed = ENGINE_IDENTIFIERS_ALLOWED[0];
        assert_eq!(
            engine_like_identifiers(&format!("a FAbcd, {allowed} and xTAbcd, `SAbcd`.")),
            ["FAbcd", "SAbcd"]
        );
    }

    #[test]
    fn the_relative_links_of_a_line_are_found() {
        let links = |line: &str| relative_links(line).map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(
            links("[a](b.md), [`c`](../d.md#part), [e](<f g.md>), [h](i/ \"a title\")"),
            ["b.md", "../d.md", "f g.md", "i/"]
        );
        for none in [
            "[a](https://example.org/b.md)",
            "[a](mailto:b)",
            "[a](#part)",
            "[a](/b.md)",
            "write `[a](b.md)` so",
            "a call f(b.md)",
        ] {
            assert!(links(none).is_empty(), "{none}");
        }
    }

    #[test]
    fn source_paths_are_found_after_a_name() {
        let names = |line: &str| names_engine_source(line, crate::DEFAULT_HEADER_STEM_CHARS);
        assert!(names("see Name.cpp here"));
        assert!(names("see File.h"));
        assert!(!names("see x.h and .cpp"));
        assert!(!names("see File.hx"));
        // The setting sets the name a header needs: one character, and `x.h` is one.
        assert!(names_engine_source("see x.h", 1));
        assert!(!names_engine_source("see File.h", "File".len() + 1));
    }
}
