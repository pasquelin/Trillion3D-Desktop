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
/// left out.
const FEATURE_CALL: &str = "feature(";

/// What starts an inner attribute, spaces left out: the only kind that turns on a feature.
const INNER_ATTRIBUTE: &str = "#!";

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
        for (index, line) in text.lines().enumerate() {
            if is_unstable_feature(line) {
                violations.push(Violation::UnstableFeatureAttribute {
                    name: (*member).to_owned(),
                    file: file.to_owned(),
                    line: index + 1,
                });
            }
        }
    }
    Ok(())
}

/// Whether a line turns on a feature of a nightly compiler: whether it starts with the
/// attribute, or with a conditional attribute that holds it, spaces aside. An inner
/// attribute starts its line; the same text further in a line, in a string or after a
/// comment mark, is not one.
fn is_unstable_feature(line: &str) -> bool {
    // Read for every line of every source: only a line that starts an inner attribute,
    // rare, is copied; an outer one, `#[test]` or `#[derive(…)]`, is not.
    let mut marks = line.chars().filter(|character| !character.is_whitespace());
    if !INNER_ATTRIBUTE
        .chars()
        .all(|expected| marks.next() == Some(expected))
    {
        return false;
    }
    let compact: String = line
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    compact.starts_with(UNSTABLE_FEATURE_ATTRIBUTE)
        || (compact.starts_with(CONDITIONAL_ATTRIBUTE) && compact.contains(FEATURE_CALL))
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
