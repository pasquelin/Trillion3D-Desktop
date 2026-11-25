//! Section 2, languages: everything is written in Rust, the shaders in Slang or in Rust
//! (docs/regles/04-stack-imposee.md, "Langage"). C and C++ are refused by the provenance.

use super::{Found, extension_in};
use crate::maintainer_rules::{
    ADMITTED_SCRIPTS, OTHER_LANGUAGE_EXTENSIONS, SHADER_STAGE_EXTENSIONS,
};
use crate::repository::Repository;
use crate::text::is_blank_or_comment;

/// The extensions of Rust and Slang, written in lower case.
const OWN_EXTENSIONS: [&str; 2] = ["rs", "slang"];

/// What starts the version directive of a shading language.
const VERSION_DIRECTIVE: &str = "#version";

/// What starts a comment line in a shader.
const SHADER_COMMENT: &str = "//";

pub fn check(repository: &Repository, found: &mut Found) {
    for file in &repository.files {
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
        if extension_in(extension, &SHADER_STAGE_EXTENSIONS)
            && let Some(text) = repository.text(file)
            && let Some((number, line)) = crate::text::numbered_lines(&text)
                .find(|(_, line)| !is_blank_or_comment(line, SHADER_COMMENT))
            && line.trim_start().starts_with(VERSION_DIRECTIVE)
        {
            found.error(
                "shader-stage",
                &file.path,
                number,
                "a mesh or task stage of a shader in a language other than Slang: its first line \
                 is a version directive"
                    .to_owned(),
            );
        }
    }
}
