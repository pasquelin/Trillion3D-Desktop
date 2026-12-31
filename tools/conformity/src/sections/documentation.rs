//! Section 3, documentation: no C, C++ or shader code block, no C directive and no name of a C, C++
//! or shader source file in `docs/`; no relative link of `docs/specs/` to what the repository does
//! not hold; no name of a document, in `docs/` or in a comment, that leads to no file, nor a number
//! of a point the spec named does not hold; an identifier with a one-letter prefix in a design is
//! a warning. And in every file the repository lists, no local path of a machine.

use std::path::Path;

use super::cited_points::{self, Gathered};
use super::{DOCS, Found, beside};
use crate::layout::spec_doc;
use crate::repository::{File, Repository};
use crate::text::{fence_language, is_fence, is_word_byte, numbered_lines};
use crate::vocabulary_patterns::{REFUSED_FILE_ENDINGS, is_listed};

/// The languages of a code block refused in the documentation: C, C++ and the shading
/// languages; the endings of file the project refuses are refused as languages too.
const CODE_BLOCK_LANGUAGES: &[&str] = &["c", "cc", "cpp", "c++", "cxx", "h", "hpp", "hlsl", "glsl"];

/// The directive of C that includes a file, before `<` or `"`.
const INCLUDE_DIRECTIVE: &str = "include";

/// The extensions of the source files a text of the documentation does not name, after a letter, a
/// digit or `_`; the endings of file the project refuses are added to them.
const SOURCE_EXTENSIONS: &[&str] = &["cpp", "hpp", "inl"];

/// The one-letter prefixes of a type a design does not write, before a name with a capital initial
/// (`FThing`): a name of ours says what the thing does, not its kind.
const TYPE_PREFIXES: &str = "FUAETSI";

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

/// The extension of a document a text or a comment names.
const DOCUMENT_EXTENSION: &str = ".md";
/// The words that, followed by a number, cite a former text of a design: its number names nothing
/// now. A text that lives is cited by its file or its section.
const FORMER_TEXT_WORDS: &[&str] = &["amendment", "amendement"];
/// The names of the designs and journals that have left the repository: each was split or
/// replaced, and a text names the file that holds the point now.
const RETIRED_DOCUMENTS: &[&str] = &[
    "core",
    "reglages",
    "frame",
    "ecs",
    "ordonnanceur",
    "scene",
    "commandes",
    "workspace",
    "gpu",
    "mires",
    "presentation",
    "render-graph",
    "shaders-et-pipelines",
    "renderer",
    "editeur-reglages",
    "editeur",
    "interface-de-jeu",
    "ETAT",
];
/// The folders of the documentation: a path under one of them names a file the repository holds.
const DOCUMENT_ROOTS: &[&str] = &["docs/specs/", "docs/design/", "amendements/"];
/// The folder of the rules: a path under it is judged in a repository that holds the folder; the
/// cases of the other sections name rules their trees do not hold.
const RULES: &str = "docs/regles";
/// Fixed (format): the fewest and the most digits of the number that opens the name of a part.
const PART_DIGITS: (usize, usize) = (2, 3);
/// Fixed (format): the digits of the number of a spec, which a short path writes alone
/// (`024/017-part`).
const SPEC_DIGITS: usize = 3;
/// The help pages: they alone name each other by the bare name a retired design had too.
const HELP_PAGES: &str = "docs/help";
/// The words by which a line says it names a help page.
const HELP_WORDS: &[&str] = &["help page", "page d'aide", "docs/help"];
/// The extensions of the files whose comments may name a document.
const COMMENTED_EXTENSIONS: &[&str] = &["rs", "toml", "sh", "yml", "slang"];
/// How a line of a comment starts in those files.
const COMMENT_STARTS: &[&str] = &["//", "#"];

/// Refuses what `text`, the text of `file`, holds: the section reads every file. A name is read
/// as a C header after `header_stem_chars` characters (`dev.conformity.header_stem_chars`).
pub fn file(
    repository: &Repository,
    file: &File,
    text: Option<&str>,
    header_stem_chars: usize,
    found: &mut Found,
    gathered: &mut Gathered,
) {
    let in_docs = file.under(DOCS);
    let doc = spec_doc(&file.path);
    let identifiers_warned = doc.is_some_and(|doc| doc.is_design_text());
    let Some(text) = text else {
        return;
    };
    local_paths(file, text, found);
    dead_references(repository, file, text, found, gathered);
    gathered.read(file, text);
    if !in_docs {
        return;
    }
    // Whether the line read lies in a code block: a link written there is none.
    let mut in_block = false;
    for (number, line) in numbered_lines(text) {
        documentation_line(file, number, line, header_stem_chars, found);
        in_block ^= is_fence(line);
        if doc.is_some() && !in_block {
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
            for identifier in prefixed_identifiers(line) {
                found.warning(
                    "prefixed-identifier",
                    &file.path,
                    number,
                    format!(
                        "an identifier with a one-letter prefix in a design: check by hand: \
                         `{identifier}`"
                    ),
                );
            }
        }
    }
}

/// Refuses each name of a document that leads to no file: in every line of a text of `docs/`, and
/// in the comments of the code and of its settings. The points cited after a name go to
/// `gathered`, judged once every spec is read.
fn dead_references(
    repository: &Repository,
    file: &File,
    text: &str,
    found: &mut Found,
    gathered: &mut Gathered,
) {
    let extension = file.extension().unwrap_or_default();
    let prose = file.under(DOCS) && file.name().ends_with(DOCUMENT_EXTENSION);
    if !prose && !COMMENTED_EXTENSIONS.contains(&extension) {
        return;
    }
    let is_comment = |line: &str| {
        let line = line.trim_start();
        COMMENT_STARTS.iter().any(|start| line.starts_with(start))
    };
    let mut lines = numbered_lines(text).peekable();
    while let Some((number, line)) = lines.next() {
        if !prose && !is_comment(line) {
            continue;
        }
        let next = lines
            .peek()
            .map(|(_, next)| *next)
            .filter(|next| prose || is_comment(next))
            .unwrap_or_default();
        if cites_a_former_number(line) {
            found.error(
                "dead-reference",
                &file.path,
                number,
                "a former text cited by its number: cite the file or the section that holds it"
                    .to_owned(),
            );
        }
        for (name, after) in named_documents(line) {
            if !leads_to_a_file(repository, file, line, name) {
                found.error(
                    "dead-reference",
                    &file.path,
                    number,
                    format!("a document the repository does not hold ({name})"),
                );
                continue;
            }
            let cited = cited_points::after_a_name(after, next);
            if !cited.is_empty() {
                let places = places_named(repository, file, name).collect();
                gathered.cite(file, number, name, places, cited);
            }
        }
    }
}

/// Whether `line` writes one of the words of the former texts, plural or not, then a number.
fn cites_a_former_number(line: &str) -> bool {
    let line = line.to_lowercase();
    FORMER_TEXT_WORDS.iter().any(|word| {
        line.split(word).skip(1).any(|after| {
            let after = after.strip_prefix('s').unwrap_or(after);
            after.starts_with(' ') && after.trim_start().starts_with(|c: char| c.is_ascii_digit())
        })
    })
}

/// The names of documents `line` writes: each run of the characters of a path that ends with the
/// extension of a document. The text of a link is none: its target is checked as a link. A path
/// of an address (`https://`) is none either. Each comes with what follows it on the line.
fn named_documents(line: &str) -> impl Iterator<Item = (&str, &str)> {
    let in_path = |character: char| character.is_alphanumeric() || "._-/".contains(character);
    line.match_indices(DOCUMENT_EXTENSION)
        .filter_map(move |(at, _)| {
            let (before, from) = line.split_at_checked(at)?;
            let after = from.strip_prefix(DOCUMENT_EXTENSION)?;
            // The dot that ends a sentence goes on with nothing of a path.
            if after.trim_start_matches('.').starts_with(in_path) {
                return None;
            }
            let start = before.trim_end_matches(in_path).len();
            let name = line.get(start..at + DOCUMENT_EXTENSION.len())?;
            let link_text = after.trim_start_matches('`').starts_with(LINK_TARGET);
            (!link_text && !name.starts_with("//")).then_some((name, after))
        })
}

/// Whether `name`, written on `line` of `file`, is no reference this check judges, or leads to a
/// file. Judged are the retired designs, the numbered files and the paths of the documentation.
fn leads_to_a_file(repository: &Repository, file: &File, line: &str, name: &str) -> bool {
    // A path cut by an ellipsis (`011-…/017-part`) is judged by what follows it.
    let name = name.trim_start_matches('/');
    let bare = !name.contains('/');
    let retired = bare
        && name
            .strip_suffix(DOCUMENT_EXTENSION)
            .is_some_and(|stem| RETIRED_DOCUMENTS.contains(&stem));
    let last = name.rsplit('/').next().unwrap_or(name);
    let digits = last.len() - last.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (fewest, most) = PART_DIGITS;
    let numbered = (fewest..=most).contains(&digits) && last.chars().nth(digits) == Some('-');
    let rooted = DOCUMENT_ROOTS.iter().any(|root| name.starts_with(root));
    let foreign_rule = Path::new(name).starts_with(RULES) && !repository.holds(RULES);
    if !(retired || numbered || rooted) || foreign_rule {
        return true;
    }
    if retired && !file.under(HELP_PAGES) {
        // A help page may bear the name of a retired design: only a line that says help names it.
        return HELP_WORDS.iter().any(|word| line.contains(word));
    }
    places_named(repository, file, name).next().is_some()
}

/// The places, in the list of the files, of those `name`, written in `file`, may name: the path
/// itself, from the root or beside `file`; else each file whose path ends with it.
fn places_named(repository: &Repository, file: &File, name: &str) -> impl Iterator<Item = usize> {
    let name = name.trim_start_matches('/');
    let exact = repository
        .place(name)
        .or_else(|| beside(&file.path, name).and_then(|path| repository.place(&path)));
    // A short path opens with the number of its spec, which stands before a `-` in the folder.
    let (spec, name) = name
        .split_once('/')
        .filter(|(head, _)| head.len() == SPEC_DIGITS && head.bytes().all(|b| b.is_ascii_digit()))
        .map_or((None, name), |(head, rest)| {
            (Some(format!("/{head}-")), rest)
        });
    let tail = format!("/{name}");
    let files = if exact.is_some() {
        &[]
    } else {
        repository.files.as_slice()
    };
    let by_tail = files.iter().enumerate().filter(move |(_, other)| {
        other.path.ends_with(&tail) && spec.as_ref().is_none_or(|spec| other.path.contains(spec))
    });
    exact.into_iter().chain(by_tail.map(|(place, _)| place))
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
        && (CODE_BLOCK_LANGUAGES.contains(&language)
            || is_listed(language, &[REFUSED_FILE_ENDINGS]))
    {
        found.error(
            "cpp-code-block",
            &file.path,
            number,
            format!("a code block of `{language}` in docs/"),
        );
    }
    if holds_include(line) {
        found.error(
            "c-include",
            &file.path,
            number,
            "a directive of C that includes a file, in docs/".to_owned(),
        );
    }
    if names_a_source_file(line, header_stem_chars) {
        found.error(
            "cpp-source-path",
            &file.path,
            number,
            "a name of a C, C++ or shader source file in docs/".to_owned(),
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

/// Whether `line` names a source file of C, of C++ or of a kind the project refuses: a C header
/// after `header_stem_chars` characters of a name.
fn names_a_source_file(line: &str, header_stem_chars: usize) -> bool {
    let bytes = line.as_bytes();
    line.match_indices('.').any(|(at, _)| {
        let before = |count: usize| {
            at >= count
                && bytes
                    .get(at - count..at)
                    .is_some_and(|stem| stem.iter().all(|byte| is_word_byte(*byte)))
        };
        let rest = line.get(at + 1..).unwrap_or_default();
        let length = rest.bytes().take_while(|byte| is_word_byte(*byte)).count();
        let extension = rest.get(..length).unwrap_or_default();
        if extension == HEADER_EXTENSION {
            return before(header_stem_chars);
        }
        before(1)
            && (SOURCE_EXTENSIONS.contains(&extension)
                || is_listed(extension, &[REFUSED_FILE_ENDINGS]))
    })
}

/// The identifiers of `line` with a one-letter prefix: the prefix, a capital, at
/// least two small letters, then letters and digits; after the start of the line or a
/// character that is neither a letter, a digit nor `_`.
fn prefixed_identifiers(line: &str) -> Vec<&str> {
    let bytes = line.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let starts = (at == 0 || bytes.get(at - 1).is_some_and(|byte| !is_word_byte(*byte)))
            && bytes
                .get(at)
                .is_some_and(|byte| TYPE_PREFIXES.as_bytes().contains(byte))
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
        found.push(line.get(at..end).unwrap_or_default());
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
                "a local path of a machine in a file of the repository: a test makes the path \
                 it needs at run time"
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
    fn identifiers_with_a_one_letter_prefix_are_found() {
        assert_eq!(
            prefixed_identifiers("a FAbcd, FABcd and xTAbcd, `SAbcd`."),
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
    fn the_names_of_documents_of_a_line_are_found() {
        let names = |line: &str| {
            named_documents(line)
                .map(|(name, _)| name.to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names("see `a/b.md` §2, c.md. and https://example.org/d.md, [e.md](f/g.md)"),
            ["a/b.md", "c.md", "f/g.md"]
        );
    }
    #[test]
    fn source_paths_are_found_after_a_name() {
        let names = |line: &str| names_a_source_file(line, crate::DEFAULT_HEADER_STEM_CHARS);
        assert!(names("see Name.cpp here"));
        assert!(names("see File.h"));
        assert!(!names("see x.h and .cpp"));
        assert!(!names("see File.hx"));
        // The setting sets the name a header needs: one character, and `x.h` is one.
        assert!(names_a_source_file("see x.h", 1));
        assert!(!names_a_source_file("see File.h", "File".len() + 1));
    }
}
