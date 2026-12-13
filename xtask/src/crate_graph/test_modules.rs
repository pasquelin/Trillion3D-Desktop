//! The modules behind a barrier of the tests (docs/design/workspace.md, amendment 46): every
//! module the sources of a shipped crate place under a barrier of the tests is a module of aids
//! of `tools/hors-livre.tsv`, in a file of its own, so that `dev.shipped_build.check` tells its
//! files; and every module of aids of the list still has a file, so that the list keeps nothing
//! dead.
//!
//! A barrier of the tests is a `cfg` true only with an option of the tests of the crate that no
//! exception of the list admits: `feature = "<option>"`, alone, among the terms of an `all(…)`,
//! or in every term of an `any(…)` but `test`. A module under `cfg(test)` alone is not read: it is
//! never compiled outside the tests. The sources read are those under the `src/` of each member
//! that is not of the tooling: the tests, benches and examples of a crate never enter a shipped
//! program.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use crate::error::{Error, Result};

use super::manifest::Package;
use super::test_options::TestOptionList;
use super::violation::Violation;

/// The folder of the sources of a member, beside its manifest.
pub const SOURCE_FOLDER: &str = "src";

/// What opens an outer attribute.
const OUTER_ATTRIBUTE: &str = "#[";

/// What opens an inner attribute, which gates the module of its file whole.
const INNER_ATTRIBUTE: &str = "#![";

/// What opens the predicate of a condition, within an attribute.
const CONDITION: &str = "cfg(";

/// What starts a comment line.
const COMMENT: &str = "//";

/// The keyword that declares a module.
const MODULE_KEYWORD: &str = "mod";

/// The keyword that opens a visibility.
const VISIBILITY_KEYWORD: &str = "pub";

/// The file that holds a module whose name its folder bears.
const FOLDER_MODULE_FILE: &str = "mod.rs";

/// The stems of the roots of a crate, at the top of its `src/`: no module of their own.
const CRATE_ROOTS: &[&str] = &["lib", "main"];

/// The term of a condition true when all its terms are.
const TERM_ALL: &str = "all";

/// The term of a condition true when one of its terms is.
const TERM_ANY: &str = "any";

/// The term of a condition that names a feature.
const TERM_FEATURE: &str = "feature";

/// The term of a condition true in the build of the tests.
const TERM_TEST: &str = "test";

/// Adds to `violations` every module the sources of `packages` place under a barrier of the tests
/// that `list` does not name (`test-module-unlisted`) or that is written within its parent's file
/// (`test-module-inline`), and every module of `list` no source file bears
/// (`test-list-unknown`). Reads the sources under the `src/` of each member that is not of
/// the tooling; `root`, the root of the workspace, only shortens the files named.
pub fn check(
    root: &Path,
    list: &TestOptionList,
    packages: &[Package],
    violations: &mut Vec<Violation>,
) -> Result<()> {
    let mut present = BTreeSet::new();
    for package in packages
        .iter()
        .filter(|package| !list.is_tool(&package.name))
    {
        let Some(sources) = package
            .manifest
            .parent()
            .map(|directory| directory.join(SOURCE_FOLDER))
            .filter(|sources| sources.is_dir())
        else {
            continue;
        };
        for file in crate::math_api::rust_files_except(&sources, &|_, _| false)? {
            let Ok(relative) = file.strip_prefix(&sources) else {
                continue;
            };
            present.extend(module_names(relative).map(|name| (package.name.clone(), name)));
            // A file of a module of aids holds aids: what it declares is told with it.
            if list.module_of(&package.name, relative).is_some() {
                continue;
            }
            let text = fs::read_to_string(&file).map_err(Error::io("read", &file))?;
            let barrier = |feature: &str| {
                list.is_test_option(&package.name, feature)
                    && !list.has_exception(&package.name, feature)
            };
            let shown = || {
                file.strip_prefix(root)
                    .unwrap_or(&file)
                    .display()
                    .to_string()
            };
            for (module, inline) in gated_modules(&text, own_name(relative), barrier) {
                if inline {
                    violations.push(Violation::TestModuleInline {
                        package: package.name.clone(),
                        file: shown(),
                        module,
                    });
                } else if !list.names_module(&package.name, &module) {
                    violations.push(Violation::TestModuleUnlisted {
                        package: package.name.clone(),
                        file: shown(),
                        module,
                    });
                }
            }
        }
    }
    list.check_modules(&present, violations);
    Ok(())
}

/// The names a module of aids could bear in the source file `relative` to the `src/` of its
/// member: the stem of the file and the name of each folder above it.
fn module_names(relative: &Path) -> impl Iterator<Item = String> + '_ {
    let folders = relative
        .parent()
        .into_iter()
        .flat_map(Path::iter)
        .map(|name| name.to_string_lossy().into_owned());
    relative
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .into_iter()
        .chain(folders)
}

/// The name of the module the file `relative` to the `src/` of its member holds, which an inner
/// attribute gates whole: its folder's for a `mod.rs`, its stem's otherwise; `None` for a root of
/// the crate.
fn own_name(relative: &Path) -> Option<String> {
    let name = relative.file_name()?.to_str()?;
    if name == FOLDER_MODULE_FILE {
        return relative
            .parent()?
            .file_name()
            .map(|folder| folder.to_string_lossy().into_owned());
    }
    let stem = relative.file_stem()?.to_str()?;
    (!CRATE_ROOTS.contains(&stem) || relative.parent() != Some(Path::new("")))
        .then(|| stem.to_owned())
}

/// The modules the source `text` declares under a barrier, `barrier` telling each option that
/// makes one, each with whether it is written within the file (`mod name { … }`); with `own`, the
/// name of the module the file holds, when an inner attribute gates it whole.
fn gated_modules(
    text: &str,
    own: Option<String>,
    barrier: impl Fn(&str) -> bool,
) -> Vec<(String, bool)> {
    let mut found = Vec::new();
    let mut gated = false;
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        let inner = trimmed.starts_with(INNER_ATTRIBUTE);
        if inner || trimmed.starts_with(OUTER_ATTRIBUTE) {
            // An attribute may run over several lines: it ends where its brackets close.
            let mut whole = trimmed.to_owned();
            while depth(&whole) > 0 {
                let Some(next) = lines.next() else {
                    break;
                };
                whole.push(' ');
                whole.push_str(next.trim());
            }
            let is_barrier = condition(&whole)
                .and_then(|predicate| parse(&mut predicate.trim()))
                .is_some_and(|predicate| predicate.needs_option(&barrier));
            if is_barrier {
                match (inner, &own) {
                    (true, Some(name)) => found.push((name.clone(), false)),
                    (true, None) => {}
                    (false, _) => gated = true,
                }
            }
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with(COMMENT) {
            continue;
        }
        if gated && let Some((name, inline)) = declared_module(trimmed) {
            found.push((name.to_owned(), inline));
        }
        gated = false;
    }
    found
}

/// How many brackets `text` leaves open.
fn depth(text: &str) -> i64 {
    text.chars().fold(0, |depth, character| match character {
        '[' => depth + 1,
        ']' => depth - 1,
        _ => depth,
    })
}

/// The predicate of the attribute `attribute` when it is a condition, `#[cfg(…)]` or
/// `#![cfg(…)]`.
fn condition(attribute: &str) -> Option<&str> {
    attribute
        .strip_prefix(INNER_ATTRIBUTE)
        .or_else(|| attribute.strip_prefix(OUTER_ATTRIBUTE))?
        .trim()
        .strip_prefix(CONDITION)?
        .trim_end()
        .strip_suffix(']')?
        .trim_end()
        .strip_suffix(')')
}

/// The name of the module the line `line` declares, `mod name;` or `mod name {`, behind a
/// visibility or not, with whether it is written within the file (`{`).
fn declared_module(line: &str) -> Option<(&str, bool)> {
    let mut rest = line;
    if let Some(after) = rest.strip_prefix(VISIBILITY_KEYWORD) {
        rest = after.trim_start();
        if let Some(scope) = rest.strip_prefix('(') {
            rest = scope.split_once(')')?.1.trim_start();
        }
    }
    let rest = rest.strip_prefix(MODULE_KEYWORD)?;
    let rest = rest.strip_prefix(char::is_whitespace)?.trim_start();
    let end = rest
        .find(|character: char| !is_identifier(character))
        .unwrap_or(rest.len());
    let (name, after) = rest.split_at(end);
    let after = after.trim_start();
    let inline = after.starts_with('{');
    (!name.is_empty() && (inline || after.starts_with(';'))).then_some((name, inline))
}

/// Whether `character` may be part of an identifier.
fn is_identifier(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_'
}

/// A predicate of a condition, as far as the barrier reads it.
#[derive(Debug, PartialEq, Eq)]
enum Predicate {
    /// `feature = "<option>"`.
    Feature(String),
    /// `test`.
    Test,
    /// `all(…)`.
    All(Vec<Predicate>),
    /// `any(…)`.
    Any(Vec<Predicate>),
    /// Any other: `not(…)`, `unix`, `target_os = "…"`, `debug_assertions`…
    Other,
}

impl Predicate {
    /// Whether the predicate is true only with an option `barrier` tells.
    fn needs_option(&self, barrier: &impl Fn(&str) -> bool) -> bool {
        match self {
            Self::Feature(feature) => barrier(feature),
            Self::All(terms) => terms.iter().any(|term| term.needs_option(barrier)),
            Self::Any(terms) => {
                terms.iter().any(|term| term.needs_option(barrier))
                    && terms
                        .iter()
                        .all(|term| *term == Self::Test || term.needs_option(barrier))
            }
            Self::Test | Self::Other => false,
        }
    }
}

/// Reads one predicate at the start of `text`, and moves `text` past it; `None` when it is not
/// one.
fn parse(text: &mut &str) -> Option<Predicate> {
    *text = text.trim_start();
    let end = text
        .find(|character: char| !is_identifier(character))
        .unwrap_or(text.len());
    let (name, rest) = text.split_at(end);
    if name.is_empty() {
        return None;
    }
    *text = rest.trim_start();
    if let Some(rest) = text.strip_prefix('(') {
        *text = rest;
        let mut terms = Vec::new();
        loop {
            *text = text.trim_start();
            if let Some(rest) = text.strip_prefix(')') {
                *text = rest;
                break;
            }
            terms.push(parse(text)?);
            *text = text.trim_start();
            if let Some(rest) = text.strip_prefix(',') {
                *text = rest;
            } else if !text.starts_with(')') {
                return None;
            }
        }
        return Some(match name {
            TERM_ALL => Predicate::All(terms),
            TERM_ANY => Predicate::Any(terms),
            _ => Predicate::Other,
        });
    }
    if let Some(rest) = text.strip_prefix('=') {
        let rest = rest.trim_start().strip_prefix('"')?;
        let (value, rest) = rest.split_once('"')?;
        *text = rest;
        return Some(if name == TERM_FEATURE {
            Predicate::Feature(value.to_owned())
        } else {
            Predicate::Other
        });
    }
    Some(if name == TERM_TEST {
        Predicate::Test
    } else {
        Predicate::Other
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn option(feature: &str) -> bool {
        matches!(feature, "test-support" | "probe")
    }

    fn gated(text: &str) -> Vec<(String, bool)> {
        gated_modules(text, Some("own".to_owned()), option)
    }

    fn named(found: &[(&str, bool)]) -> Vec<(String, bool)> {
        found
            .iter()
            .map(|&(name, inline)| (name.to_owned(), inline))
            .collect()
    }

    #[test]
    fn a_module_behind_a_barrier_is_found() {
        let text = "\
#[cfg(test)]
mod tests;
#[cfg(any(test, all(feature = \"test-support\", debug_assertions)))]
pub mod test_kit;
/// Its waits.
#[cfg(any(
    test,
    all(feature = \"test-support\", debug_assertions)
))]
#[doc(hidden)]
pub(crate) mod test_waits {
}
#[cfg(feature = \"probe\")]
mod probe;
#[cfg(feature = \"plain\")]
mod plain;
#[cfg(not(feature = \"probe\"))]
mod without;
#[cfg(any(unix, feature = \"probe\"))]
mod wide;
#[cfg(feature = \"probe\")]
use something;
mod after;
#[cfg_attr(feature = \"probe\", derive(Debug))]
mod derived;
";
        assert_eq!(
            gated(text),
            named(&[("test_kit", false), ("test_waits", true), ("probe", false)])
        );
    }

    #[test]
    fn a_file_gated_whole_is_found_by_its_name() {
        assert_eq!(
            gated("//! Head.\n#![cfg(feature = \"probe\")]\nfn aid() {}\n"),
            named(&[("own", false)])
        );
        assert_eq!(own_name(Path::new("aids/mod.rs")).as_deref(), Some("aids"));
        assert_eq!(own_name(Path::new("aids/kit.rs")).as_deref(), Some("kit"));
        assert_eq!(own_name(Path::new("lib.rs")), None);
        assert_eq!(own_name(Path::new("main.rs")), None);
        assert_eq!(
            own_name(Path::new("tools/main.rs")).as_deref(),
            Some("main")
        );
    }

    /// The whole check on sources written for the test: a module behind a barrier unlisted, one
    /// written within its parent, a file of aids whose own modules are its, a member of the
    /// tooling not read, and a module of the list without a file.
    #[test]
    fn the_sources_of_the_members_are_read() -> Result<()> {
        let directory = crate::test_support::TemporaryDirectory::create("crate-graph-test-modules");
        directory.write(
            "crates/owner/src/lib.rs",
            "#[cfg(any(test, all(feature = \"test-support\", debug_assertions)))]\n\
             pub mod test_support;\n\
             #[cfg(feature = \"probe\")]\nmod forgotten;\n\
             #[cfg(feature = \"probe\")]\nmod inline {}\n\
             #[cfg(feature = \"shown\")]\nmod shown;\n\
             #[cfg(test)]\nmod tests;\n",
        );
        directory.write(
            "crates/owner/src/test_support.rs",
            "#[cfg(feature = \"probe\")]\nmod within;\n",
        );
        directory.write(
            "tools/tool/src/main.rs",
            "#[cfg(feature = \"probe\")]\nmod anything;\n",
        );
        let list = TestOptionList::parse(
            "option\t*/test-support\ta\noption\towner/probe\tb\noption\towner/shown\tc\n\
             module\t*/test_support\td\nmodule\towner/gone\te\n\
             allowed\tpattern>owner/shown\tf\ntool\ttool\tg\n",
            Path::new("tools/list.tsv"),
        )?;
        let package = |name: &str, folder: &str| {
            Package::of_test(
                name,
                directory.path().join(folder).join("Cargo.toml"),
                &[],
                Vec::new(),
            )
        };
        let packages = [
            package("owner", "crates/owner"),
            package("tool", "tools/tool"),
            package("empty", "crates/empty"),
        ];
        let mut violations = Vec::new();
        check(directory.path(), &list, &packages, &mut violations)?;
        let file = "crates/owner/src/lib.rs".to_owned();
        assert_eq!(
            violations,
            [
                Violation::TestModuleUnlisted {
                    package: "owner".to_owned(),
                    file: file.clone(),
                    module: "forgotten".to_owned(),
                },
                Violation::TestModuleInline {
                    package: "owner".to_owned(),
                    file,
                    module: "inline".to_owned(),
                },
                Violation::TestListUnknown {
                    entry: "module owner/gone".to_owned(),
                },
            ]
        );
        Ok(())
    }

    #[test]
    fn reads_the_names_a_file_could_bear() {
        let names: Vec<String> = module_names(Path::new("a/b/c.rs")).collect();
        assert_eq!(names, ["c", "a", "b"]);
    }
}
