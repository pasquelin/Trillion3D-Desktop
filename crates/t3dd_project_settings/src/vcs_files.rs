//! The files a project prepared for git holds, `.gitignore` and `.gitattributes`: the lines each
//! must hold, and a text completed with those it lacks (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/010-core-le-temps-du-film-et-de-la-video-l.md
//! §3.15). Text alone, no input or output: `project.vcs.generate` writes them in a project that
//! exists ([`crate::NewProject`] in a new one).

use std::borrow::Cow;

use crate::vcs::{GIT_COMMENT_MARK, GIT_ESCAPE, PATTERN_END, VcsSettings};

/// Fixed (format): the documents a merge driver of the engine merges, wherever they are in
/// the project: the scenes, as one file or as a directory of parts, and the settings files
/// at the root (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/010-core-le-temps-du-film-et-de-la-video-l.md §3.15), the documents of the engine's formats that merge
/// field by field. A pattern of `.gitattributes` with a `/` in it is read from the root;
/// `**/` lets the directory of parts be anywhere.
pub const MERGED_DOCUMENT_PATTERNS: [&str; 3] =
    ["*.scene.toml", "**/*.scene/**/*.toml", "settings/**/*.toml"];

/// Fixed (format): the name of the merge driver of the engine.
pub const MERGE_DRIVER_NAME: &str = "t3dd";

/// The file of the ignored paths, at the root of the project.
pub const IGNORE_FILE: &str = ".gitignore";

/// The file of the attributes, at the root of the project.
pub const ATTRIBUTES_FILE: &str = ".gitattributes";

/// The first line of a file this crate writes from nothing, after [`GIT_COMMENT_MARK`].
const WRITTEN_FILE_HEADER: &str =
    " Written by `t3dd project.vcs.generate`: the lines it does not know are kept.";

/// The attributes of every file: text found by git, kept with LF line ends.
const TEXT_ATTRIBUTES: &str = "* text=auto eol=lf";

/// The attributes of a document of the merge driver, after its pattern.
const MERGED_DOCUMENT_ATTRIBUTES: &str = "eol=lf";

/// The attributes of a heavy file, after its pattern: in Git LFS, never merged as text,
/// lockable.
pub const LFS_ATTRIBUTES: &str = "filter=lfs diff=lfs merge=lfs -text lockable";

/// What opens and closes a pattern of `.gitattributes` quoted in the manner of C, as git
/// reads a pattern that starts with it.
const PATTERN_QUOTE: char = '"';

/// `pattern` as `.gitattributes` reads it: as it is, or, only where git needs it (a space,
/// which ends a pattern, or a double quote or the mark of a comment at its head), between
/// double quotes, the quote and the backslash escaped in the manner of C (git reads a
/// pattern that starts with a double quote so, `gitattributes(5)`, git 2.54). A backslash or a
/// double quote elsewhere is read as it is: such a pattern is written as before. A pattern holds no
/// control character: none other needs an escape.
fn attribute_pattern(pattern: &str) -> Cow<'_, str> {
    if !pattern.contains(PATTERN_END)
        && !pattern.starts_with(PATTERN_QUOTE)
        && !pattern.starts_with(GIT_COMMENT_MARK)
    {
        return Cow::Borrowed(pattern);
    }
    let mut quoted = String::with_capacity(pattern.len());
    quoted.push(PATTERN_QUOTE);
    for character in pattern.chars() {
        if character == PATTERN_QUOTE || character == GIT_ESCAPE {
            quoted.push(GIT_ESCAPE);
        }
        quoted.push(character);
    }
    quoted.push(PATTERN_QUOTE);
    Cow::Owned(quoted)
}

/// Fixed (structure): the files a preparation for git writes: the ignored paths and the
/// attributes.
const PREPARED_FILES: usize = 2;

/// The lines each file of the preparation must hold: first those that must come before any
/// other (in `.gitattributes`, the last line that matches a file wins, so the line for every
/// file goes first, and a line of the project for some files after it still counts), then
/// the others.
pub fn wanted_lines(
    settings: &VcsSettings,
) -> [(&'static str, Vec<String>, Vec<String>); PREPARED_FILES] {
    let mut attributes: Vec<String> = MERGED_DOCUMENT_PATTERNS
        .iter()
        .map(|pattern| format!("{pattern} merge={MERGE_DRIVER_NAME} {MERGED_DOCUMENT_ATTRIBUTES}"))
        .collect();
    // Read in place: a typed item would be a copy of each pattern before its line.
    attributes.extend(
        settings
            .lfs_patterns
            .values()
            .iter()
            .filter_map(|pattern| pattern.as_text())
            .map(|pattern| format!("{} {LFS_ATTRIBUTES}", attribute_pattern(pattern))),
    );
    [
        (
            IGNORE_FILE,
            Vec::new(),
            settings.ignore_patterns.iter().collect(),
        ),
        (
            ATTRIBUTES_FILE,
            vec![TEXT_ATTRIBUTES.to_owned()],
            attributes,
        ),
    ]
}

/// Each of `wanted` the text `current` (none when the file is missing) does not hold as a
/// line, the spaces around a line not counting.
pub fn lacking<'w>(
    current: Option<&str>,
    wanted: &'w [String],
) -> impl Iterator<Item = &'w String> {
    wanted.iter().filter(move |line| {
        !current.is_some_and(|text| text.lines().any(|known| known.trim() == line.trim()))
    })
}

/// The text `current` (none when the file is missing) with each line of `head` it lacks
/// put before its own lines (after its first comments), and each of `tail` it lacks added
/// at its end; none when it lacks nothing.
pub fn completed(current: Option<&str>, head: &[String], tail: &[String]) -> Option<String> {
    let head_missing: Vec<&String> = lacking(current, head).collect();
    let tail_missing: Vec<&String> = lacking(current, tail).collect();
    if head_missing.is_empty() && tail_missing.is_empty() {
        return None;
    }
    let own = current.unwrap_or_default();
    // The comments the file opens with stay first.
    let opening: usize = own
        .split_inclusive('\n')
        .take_while(|line| line.trim_start().starts_with(GIT_COMMENT_MARK))
        .map(str::len)
        .sum();
    let mut text = String::with_capacity(own.len());
    if current.is_none() {
        text.push(GIT_COMMENT_MARK);
        text.push_str(WRITTEN_FILE_HEADER);
        text.push('\n');
    }
    text.push_str(&own[..opening]);
    // A file made of comments alone may end without its line end.
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    for line in head_missing {
        text.push_str(line);
        text.push('\n');
    }
    text.push_str(&own[opening..]);
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    for line in tail_missing {
        text.push_str(line);
        text.push('\n');
    }
    Some(text)
}
