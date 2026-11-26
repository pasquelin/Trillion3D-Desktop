//! Section 2, languages: everything is written in Rust, the shaders in Slang or in Rust
//! (docs/regles/04-stack-imposee.md, "Langage"). C and C++ are refused by the provenance.

use super::{Found, OWN_EXTENSIONS, extension_in};
use crate::maintainer_rules::{
    ADMITTED_SCRIPTS, OTHER_LANGUAGE_EXTENSIONS, SHADER_STAGE_EXTENSIONS,
};
use crate::repository::File;
use crate::text::numbered_lines;

/// What starts the version directive of a shading language.
const VERSION_DIRECTIVE: &str = "#version";

/// What starts a comment to the end of its line in a shader.
const LINE_COMMENT: &str = "//";
/// What opens and closes a block comment in a shader.
const BLOCK_OPENS: &str = "/*";
const BLOCK_CLOSES: &str = "*/";

/// Whether the section reads the text of `file`: a mesh or task stage of a shader.
pub fn reads(file: &File) -> bool {
    extension_in(file.extension(), &SHADER_STAGE_EXTENSIONS)
}

/// Refuses `file` by its name, and by its first useful line when it reads its `text`.
pub fn file(file: &File, text: Option<&str>, found: &mut Found) {
    let extension = file.extension();
    if extension_in(extension, &OTHER_LANGUAGE_EXTENSIONS)
        && !ADMITTED_SCRIPTS.contains(&file.path.as_str())
    {
        found.error(
            "other-language",
            &file.path,
            0,
            "a source file in a language other than Rust or Slang \
             (docs/regles/04-stack-imposee.md, \"Langage\")"
                .to_owned(),
        );
    }
    // A disk that ignores case compiles `b.RS` all the same, and the other checks look for
    // `.rs` and `.slang` only.
    if let Some(extension) = extension
        && extension_in(Some(extension), &OWN_EXTENSIONS)
        && !OWN_EXTENSIONS.contains(&extension)
    {
        found.error(
            "extension-case",
            &file.path,
            0,
            "the extension of a Rust or Slang file is not in lower case".to_owned(),
        );
    }
    // The pass gives the text of a file only when `reads` chooses it.
    if let Some(text) = text
        && let Some((number, line)) = first_useful_line(text)
        && line.starts_with(VERSION_DIRECTIVE)
    {
        found.error(
            "shader-stage",
            &file.path,
            number,
            "a mesh or task stage of a shader in a language other than Slang: its first line is \
             a version directive"
                .to_owned(),
        );
    }
}

/// The first useful line of a shader, with its number from 1: what is left of the first line
/// once its blanks and its comments are left out, a comment to the end of its line (`//`) or a
/// block comment (`/* … */`), which may span lines (a licence before the version directive).
fn first_useful_line(text: &str) -> Option<(u32, &str)> {
    let mut in_block = false;
    for (number, line) in numbered_lines(text) {
        let mut rest = line;
        loop {
            if in_block {
                match rest.find(BLOCK_CLOSES) {
                    Some(at) => {
                        rest = rest.get(at + BLOCK_CLOSES.len()..).unwrap_or_default();
                        in_block = false;
                    }
                    None => break,
                }
            }
            rest = rest.trim_start();
            if let Some(after) = rest.strip_prefix(BLOCK_OPENS) {
                rest = after;
                in_block = true;
            } else if rest.is_empty() || rest.starts_with(LINE_COMMENT) {
                break;
            } else {
                return Some((number, rest));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_useful_line_leaves_out_blanks_and_comments() {
        assert_eq!(
            first_useful_line("\n// a\n  #version 460\n"),
            Some((3, "#version 460"))
        );
        assert_eq!(
            first_useful_line("/* a\n b */\n/* c */ #version 460\n"),
            Some((3, "#version 460"))
        );
        assert_eq!(
            first_useful_line("vertices 3\n#version 460\n"),
            Some((1, "vertices 3"))
        );
        assert_eq!(first_useful_line("/* never closed\n#version 460\n"), None);
    }
}
