//! The stable compiler stays the compiler of the workspace (DEC-118, DEC-212): no file
//! pins a compiler but the one of the root, and no source of a member turns on a feature
//! of a nightly compiler. The web export tool, which may need a nightly compiler for one
//! variant, lives outside the members with its own file: no member may depend on it, which
//! the check of the paths outside the workspace already refuses.
//!
//! The files read are those git tracks or would track: what git ignores, such as a build
//! directory or another working tree, is not part of the repository.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::workspace::repository_files;

use super::maintainer_rules::TOOLCHAIN_FILES;
use super::manifest::Package;
use super::violation::Violation;

/// The names of a file that pins a compiler.
const TOOLCHAIN_FILE_NAMES: [&str; 2] = ["rust-toolchain.toml", "rust-toolchain"];

/// Extension of a Rust source.
const RUST_EXTENSION: &str = "rs";

/// What starts an attribute that turns on a feature of a nightly compiler, spaces left
/// out.
const UNSTABLE_FEATURE_ATTRIBUTE: &str = "#![feature(";

/// What starts a conditional inner attribute, spaces left out: it may turn on a feature
/// of a nightly compiler too, `#![cfg_attr(<cfg>, feature(…))]`.
const CONDITIONAL_ATTRIBUTE: &str = "#![cfg_attr(";

/// What turns on a feature of a nightly compiler inside a conditional attribute, spaces
/// left out: one of the attributes it applies, after its condition.
const FEATURE_CALL: &str = "feature(";

/// A conditional attribute applied by another one, spaces removed.
const NESTED_CONDITIONAL: &str = "cfg_attr(";

/// What starts an inner attribute, spaces left out: the only kind that turns on a feature.
const INNER_ATTRIBUTE: &str = "#!";

/// What starts a line comment, outside a string.
const LINE_COMMENT: &str = "//";

/// What opens and closes a string, and what escapes a character in it.
const QUOTE: char = '"';
const ESCAPE: char = '\\';

/// What opens and closes a list of arguments, and what separates them.
const OPEN: char = '(';
const CLOSE: char = ')';
const SEPARATOR: char = ',';

/// Adds the files that pin a second compiler, and the sources of members that turn on a
/// nightly feature, to `violations`.
pub fn check(root: &Path, members: &[Package], violations: &mut Vec<Violation>) -> Result<()> {
    let listed = repository_files(root)?;
    let files: Vec<&str> = listed.split('\0').filter(|file| !file.is_empty()).collect();
    check_files(root, &files, members, violations)
}

/// Checks `files`, relative to `root`.
fn check_files(
    root: &Path,
    files: &[&str],
    members: &[Package],
    violations: &mut Vec<Violation>,
) -> Result<()> {
    // The directory of each member, relative to the root, deepest first: a source belongs
    // to the deepest member that holds it.
    let mut directories: Vec<(PathBuf, &str)> = members
        .iter()
        .filter_map(|member| {
            let directory = member.manifest.parent()?.strip_prefix(root).ok()?;
            Some((directory.to_path_buf(), member.name.as_str()))
        })
        .collect();
    directories.sort_by_key(|(directory, _)| std::cmp::Reverse(directory.components().count()));

    for &file in files {
        let path = Path::new(file);
        let name = path.file_name().and_then(|name| name.to_str());
        if name.is_some_and(|name| TOOLCHAIN_FILE_NAMES.contains(&name))
            && !TOOLCHAIN_FILES.contains(&file)
        {
            violations.push(Violation::SecondToolchainFile {
                file: file.to_owned(),
            });
        }
        if path
            .extension()
            .is_none_or(|extension| extension != RUST_EXTENSION)
        {
            continue;
        }
        let Some((_, member)) = directories
            .iter()
            .find(|(directory, _)| path.starts_with(directory))
        else {
            continue;
        };
        let full = root.join(path);
        let text = match fs::read_to_string(&full) {
            Ok(text) => text,
            // A file git still tracks may be gone from the working tree: nothing to read.
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(Error::io("read", &full)(error)),
        };
        for line in unstable_feature_lines(&text) {
            violations.push(Violation::UnstableFeatureAttribute {
                name: (*member).to_owned(),
                file: file.to_owned(),
                line,
            });
        }
    }
    Ok(())
}

/// The lines of `text`, numbered from one, that start an attribute turning on a feature of
/// a nightly compiler: `#![feature(…)]`, or `#![cfg_attr(<condition>, …)]` with
/// `feature(…)` among the attributes it applies, written on one line or on several, spaces
/// aside. An inner attribute starts its line; the same text further in a line, in a string
/// or after a comment mark, is not one.
fn unstable_feature_lines(text: &str) -> Vec<usize> {
    let mut found = Vec::new();
    let mut lines = text.lines().enumerate();
    while let Some((index, line)) = lines.next() {
        // Read for every line of every source: only a line that starts an inner attribute,
        // rare, is copied; an outer one, `#[test]` or `#[derive(…)]`, is not.
        let mut marks = line.chars().filter(|character| !character.is_whitespace());
        if !INNER_ATTRIBUTE
            .chars()
            .all(|expected| marks.next() == Some(expected))
        {
            continue;
        }
        let mut attribute = compact_code(line);
        if attribute.starts_with(UNSTABLE_FEATURE_ATTRIBUTE) {
            found.push(index + 1);
            continue;
        }
        if !attribute.starts_with(CONDITIONAL_ATTRIBUTE) {
            continue;
        }
        // A conditional attribute rustfmt has cut over several lines: its next lines, until
        // its arguments close.
        let mut arguments = top_level_arguments(&attribute[CONDITIONAL_ATTRIBUTE.len()..]);
        while arguments.is_none() {
            let Some((_, next)) = lines.next() else {
                break;
            };
            attribute.push_str(&compact_code(next));
            arguments = top_level_arguments(&attribute[CONDITIONAL_ATTRIBUTE.len()..]);
        }
        if arguments.is_some_and(|arguments| applies_unstable_feature(&arguments)) {
            found.push(index + 1);
        }
    }
    found
}

/// Whether the arguments of a conditional attribute apply `feature(…)`: the first argument is
/// the condition, the others the attributes it applies, a conditional one read the same way.
fn applies_unstable_feature(arguments: &[&str]) -> bool {
    arguments.iter().skip(1).any(|argument| {
        argument.starts_with(FEATURE_CALL)
            || argument
                .strip_prefix(NESTED_CONDITIONAL)
                .and_then(top_level_arguments)
                .is_some_and(|inner| applies_unstable_feature(&inner))
    })
}

/// Follows the strings of a text, read character by character.
#[derive(Default)]
struct Strings {
    /// Whether the last character read is inside a string, before its closing quote.
    open: bool,
    /// Whether the last character read, inside a string, escapes the next.
    escaped: bool,
}

impl Strings {
    /// Whether `character`, the next of the text, belongs to a string, quotes included.
    fn holds(&mut self, character: char) -> bool {
        if self.open {
            if self.escaped {
                self.escaped = false;
            } else if character == ESCAPE {
                self.escaped = true;
            } else if character == QUOTE {
                self.open = false;
            }
            true
        } else {
            self.open = character == QUOTE;
            self.open
        }
    }
}

/// The code of `line`, before a line comment outside a string, without its spaces.
fn compact_code(line: &str) -> String {
    let mut strings = Strings::default();
    let end = line
        .char_indices()
        .find(|&(position, character)| {
            !strings.holds(character) && line[position..].starts_with(LINE_COMMENT)
        })
        .map_or(line.len(), |(position, _)| position);
    line[..end]
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect()
}

/// The arguments of a list whose opening parenthesis comes just before `text`, split at
/// its first level, outside strings; `None` while the list is not closed.
fn top_level_arguments(text: &str) -> Option<Vec<&str>> {
    let mut arguments = Vec::new();
    let mut depth = 1_usize;
    let mut start = 0;
    let mut strings = Strings::default();
    for (position, character) in text.char_indices() {
        if strings.holds(character) {
            continue;
        }
        match character {
            OPEN => depth += 1,
            CLOSE => {
                depth -= 1;
                if depth == 0 {
                    arguments.push(&text[start..position]);
                    return Some(arguments);
                }
            }
            SEPARATOR if depth == 1 => {
                arguments.push(&text[start..position]);
                start = position + SEPARATOR.len_utf8();
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TemporaryDirectory, commit};

    fn member(root: &Path, directory: &str, name: &str) -> Package {
        Package {
            name: name.to_owned(),
            manifest: root.join(directory).join("Cargo.toml"),
            kind: None,
            public_deps: Vec::new(),
            build_script: None,
            web_target: false,
            module: None,
            platform_features: Vec::new(),
            dependencies: Vec::new(),
            features: Vec::new(),
            has_build_script: false,
            malformed: Vec::new(),
        }
    }

    /// Whether a source of one line, or of several, turns on a feature of a nightly
    /// compiler.
    fn is_unstable_feature(text: &str) -> bool {
        !unstable_feature_lines(text).is_empty()
    }

    #[test]
    fn knows_an_attribute_of_a_nightly_feature() {
        assert!(is_unstable_feature("#![feature(portable_simd)]"));
        assert!(is_unstable_feature("  # ! [ feature ( never_type ) ]"));
        assert!(!is_unstable_feature("// #![feature(portable_simd)]"));
        assert!(!is_unstable_feature("#![forbid(unsafe_code)]"));
        assert!(!is_unstable_feature(
            "#[cfg(feature = \"instrumentation\")]"
        ));
        // Under a condition, the attribute turns the feature on all the same.
        assert!(is_unstable_feature(
            "#![cfg_attr(docsrs, feature(doc_cfg))]"
        ));
        assert!(is_unstable_feature(
            "  #![ cfg_attr ( nightly , feature ( never_type ) ) ]"
        ));
        assert!(!is_unstable_feature(
            "#![cfg_attr(feature = \"instrumentation\", deny(missing_docs))]"
        ));
        // The text of the attribute inside a line of code is not the attribute: the
        // sources of this very check hold it in strings.
        assert!(!is_unstable_feature(
            "const ATTRIBUTE: &str = \"#![feature(\";"
        ));
        assert!(!is_unstable_feature(
            "    assert!(is_unstable_feature(\"#![feature(x)]\"));"
        ));
        // `feature(…)` in a comment, or in a string the attribute applies, turns nothing on.
        assert!(!is_unstable_feature(
            "#![cfg_attr(docsrs, deny(missing_docs))] // not feature(doc_cfg)"
        ));
        assert!(!is_unstable_feature(
            "#![cfg_attr(docsrs, doc = \"needs feature(doc_cfg), \\\" then feature(x)\")]"
        ));
        // `feature = "…"` in the condition is a feature of Cargo, not of the compiler.
        assert!(!is_unstable_feature(
            "#![cfg_attr(all(feature = \"a\", docsrs), deny(missing_docs))]"
        ));
        assert!(is_unstable_feature(
            "#![cfg_attr(all(feature = \"a\", docsrs), deny(missing_docs), feature(doc_cfg))]"
        ));
    }

    /// A conditional attribute rustfmt cuts over several lines is read whole, and reported
    /// at its first line.
    #[test]
    fn reads_a_conditional_attribute_over_several_lines() {
        let cut = "//! A crate.\n\n#![cfg_attr(\n    docsrs, // the build of the documentation\n    \
                   feature(doc_cfg)\n)]\n\npub fn f() {}\n";
        assert_eq!(unstable_feature_lines(cut), [3]);
        let nested = "#![cfg_attr(docsrs, cfg_attr(nightly, feature(doc_cfg)))]\n";
        assert_eq!(unstable_feature_lines(nested), [1]);
        let nested_plain = "#![cfg_attr(docsrs, cfg_attr(feature = \"a\", deny(missing_docs)))]\n";
        assert_eq!(unstable_feature_lines(nested_plain), [] as [usize; 0]);
        let plain = "#![cfg_attr(\n    docsrs,\n    deny(missing_docs)\n)]\n// feature(x)\n";
        assert_eq!(unstable_feature_lines(plain), [] as [usize; 0]);
        // Never closed: nothing is refused, and the reading ends with the text.
        assert_eq!(
            unstable_feature_lines("#![cfg_attr(\n docsrs,\n"),
            [] as [usize; 0]
        );
    }

    #[test]
    fn refuses_a_second_compiler_and_a_nightly_feature() -> Result<()> {
        let directory = TemporaryDirectory::create("toolchain")?;
        directory.write(
            "rust-toolchain.toml",
            "[toolchain]\nchannel = \"1.100.0\"\n",
        )?;
        directory.write(
            "crates/fast/rust-toolchain.toml",
            "[toolchain]\nchannel = \"nightly\"\n",
        )?;
        directory.write("bench/old/rust-toolchain", "nightly\n")?;
        directory.write(
            "crates/fast/src/lib.rs",
            "//! Fast.\n\n#![feature(portable_simd)]\n",
        )?;
        directory.write("crates/plain/src/lib.rs", "#![forbid(unsafe_code)]\n")?;
        // Outside every member: a nightly feature there is not the workspace's.
        directory.write(
            "tools/web-export/src/main.rs",
            "#![feature(thread_local)]\n",
        )?;
        directory.write(".gitignore", "/ignored/\n")?;
        directory.write("ignored/rust-toolchain.toml", "")?;
        commit(&directory)?;
        let root = directory.path();
        let members = [
            member(root, "crates/fast", "fast"),
            member(root, "crates/plain", "plain"),
        ];
        let mut violations = Vec::new();
        check(root, &members, &mut violations)?;
        assert_eq!(
            violations,
            [
                Violation::SecondToolchainFile {
                    file: "bench/old/rust-toolchain".to_owned(),
                },
                Violation::SecondToolchainFile {
                    file: "crates/fast/rust-toolchain.toml".to_owned(),
                },
                Violation::UnstableFeatureAttribute {
                    name: "fast".to_owned(),
                    file: "crates/fast/src/lib.rs".to_owned(),
                    line: 3,
                },
            ]
        );
        Ok(())
    }
}
