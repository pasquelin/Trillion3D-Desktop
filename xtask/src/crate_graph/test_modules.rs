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
//! program. Each is read once, as a tree of `syn` (`math_api::with_rust_file`).

use std::collections::BTreeSet;
use std::path::Path;

use syn::punctuated::Punctuated;
use syn::{Attribute, Expr, ExprLit, Item, Lit, Meta, MetaList, Token};

use crate::error::Result;
use crate::math_api::{SOURCE_FOLDER, for_tests, rust_files, with_rust_file};

use super::manifest::Package;
use super::test_options::{TestOptionList, module_names};
use super::violation::Violation;

/// The file that holds a module whose name its folder bears.
const FOLDER_MODULE_FILE: &str = "mod.rs";

/// The stems of the roots of a crate, at the top of its `src/`: no module of their own.
const CRATE_ROOTS: &[&str] = &["lib", "main"];

/// The attribute of a condition.
const CONDITION_ATTRIBUTE: &str = "cfg";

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
        let barrier = |feature: &str| {
            list.is_test_option(&package.name, feature)
                && !list.has_exception(&package.name, feature)
        };
        for file in rust_files(&sources)? {
            let Ok(relative) = file.strip_prefix(&sources) else {
                continue;
            };
            present.extend(
                module_names(relative)
                    .map(|name| (package.name.clone(), name.to_string_lossy().into_owned())),
            );
            // A file of a module of aids holds aids: what it declares is told with it.
            if list.module_of(&package.name, relative).is_some() {
                continue;
            }
            let found = with_rust_file(&file, |parsed| {
                gated_modules(parsed, own_name(relative), &barrier)
            })?;
            if found.is_empty() {
                continue;
            }
            let shown = file
                .strip_prefix(root)
                .unwrap_or(&file)
                .display()
                .to_string();
            for (module, inline) in found {
                if inline {
                    violations.push(Violation::TestModuleInline {
                        package: package.name.clone(),
                        file: shown.clone(),
                        module,
                    });
                } else if !list.names_module(&package.name, &module) {
                    violations.push(Violation::TestModuleUnlisted {
                        package: package.name.clone(),
                        file: shown.clone(),
                        module,
                    });
                }
            }
        }
    }
    list.check_modules(&present, violations);
    Ok(())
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

/// The modules the source `file` declares under a barrier, `barrier` telling each option that
/// makes one, each with whether it is written within the file (`mod name { … }`); with `own`, the
/// name of the module the file holds, when an inner attribute gates it whole.
fn gated_modules(
    file: &syn::File,
    own: Option<String>,
    barrier: &impl Fn(&str) -> bool,
) -> Vec<(String, bool)> {
    let mut found = Vec::new();
    if let Some(name) = own
        && behind_barrier(&file.attrs, barrier)
    {
        found.push((name, false));
    }
    modules_in(&file.items, barrier, &mut found);
    found
}

/// Adds to `found` the modules among `items` under a barrier, and those under a barrier within a
/// module written in the file that is not one, but for a module of the tests alone.
fn modules_in(items: &[Item], barrier: &impl Fn(&str) -> bool, found: &mut Vec<(String, bool)>) {
    for item in items {
        let Item::Mod(module) = item else {
            continue;
        };
        if behind_barrier(&module.attrs, barrier) {
            found.push((module.ident.to_string(), module.content.is_some()));
        } else if let Some((_, inner)) = &module.content
            && !for_tests(&module.attrs)
        {
            modules_in(inner, barrier, found);
        }
    }
}

/// Whether one of `attributes` is a condition true only with an option `barrier` tells.
fn behind_barrier(attributes: &[Attribute], barrier: &impl Fn(&str) -> bool) -> bool {
    attributes.iter().any(|attribute| {
        attribute.path().is_ident(CONDITION_ATTRIBUTE)
            && attribute
                .parse_args::<Meta>()
                .is_ok_and(|predicate| needs_option(&predicate, barrier))
    })
}

/// Whether the predicate `predicate` of a condition is true only with an option `barrier` tells.
fn needs_option(predicate: &Meta, barrier: &impl Fn(&str) -> bool) -> bool {
    match predicate {
        Meta::NameValue(pair) if pair.path.is_ident(TERM_FEATURE) => match &pair.value {
            Expr::Lit(ExprLit {
                lit: Lit::Str(feature),
                ..
            }) => barrier(&feature.value()),
            _ => false,
        },
        Meta::List(list) if list.path.is_ident(TERM_ALL) => {
            terms(list).iter().any(|term| needs_option(term, barrier))
        }
        Meta::List(list) if list.path.is_ident(TERM_ANY) => {
            let terms = terms(list);
            terms.iter().any(|term| needs_option(term, barrier))
                && terms
                    .iter()
                    .all(|term| term.path().is_ident(TERM_TEST) || needs_option(term, barrier))
        }
        _ => false,
    }
}

/// The terms of `all(…)` or `any(…)`; none when they cannot be read.
fn terms(list: &MetaList) -> Punctuated<Meta, Token![,]> {
    list.parse_args_with(Punctuated::parse_terminated)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math_api::with_rust_text;

    fn option(feature: &str) -> bool {
        matches!(feature, "test-support" | "probe")
    }

    fn gated(text: &str) -> Vec<(String, bool)> {
        match with_rust_text(text, |parsed| {
            gated_modules(parsed, Some("own".to_owned()), &option)
        }) {
            Ok(found) => found,
            Err(error) => panic!("{error}"),
        }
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
mod tests {
    #[cfg(feature = \"probe\")]
    mod only_tested;
}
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
mod outer {
    #[cfg(feature = \"probe\")]
    mod nested;
}
";
        assert_eq!(
            gated(text),
            named(&[
                ("test_kit", false),
                ("test_waits", true),
                ("probe", false),
                ("nested", false)
            ])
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
}
