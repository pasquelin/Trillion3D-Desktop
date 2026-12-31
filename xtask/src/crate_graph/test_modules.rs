//! The modules behind a barrier of the tests (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, `045-preuve-que-test-support-n-entre-jamais-dans-le-livre.md`): every
//! module the sources of a shipped crate place under a barrier of the tests is a module of aids
//! of `tools/hors-livre.tsv`, in a file of its own that bears its name, so that
//! `dev.shipped_build.check` tells its files; and every module of aids of the list still has a
//! file, so that the list keeps nothing dead.
//!
//! A barrier of the tests is a `cfg` true only with an option of the tests of the crate that no
//! exception of the list admits: `feature = "<option>"`, alone, among the terms of an `all(…)`,
//! or in every term of an `any(…)` but `test`. The code of tests is not read: a module of tests
//! declared in another file (`#[cfg(test)] mod tests;`, `#[cfg(all(test, unix))]`…), or written
//! in its parent's file, and every file below it, is never opened: it is never compiled outside
//! the tests. The sources read are those under the `src/` of each member
//! that is not of the tooling: the tests, benches and examples of a crate never enter a shipped
//! program. They are read by the walk of the modules of `dev.hardcoded.check`
//! (`hardcoded::walk_modules`), in parallel on the threads of `dev.hardcoded.threads`, each file
//! once, as a tree of `syn` (`math_api::with_rust_file`); the conditions, by the one reader of the
//! conditions of the tooling (`hardcoded::reader::conditioned_only_with`). A link under a `src/`
//! is never followed: it is told (`test-source-link`).

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use syn::{Item, ItemMod};

use crate::error::Result;
use crate::hardcoded::crate_roots::CrateRoots;
use crate::hardcoded::module_files::{InlineModule, Modules, names_a_path};
use crate::hardcoded::reader::{conditioned_only_with, feature_named, is_test_term, test_only};
use crate::hardcoded::{MODULE_FILE, shown, walk_modules};
use crate::math_api::{SOURCE_FOLDER, rust_files_and_links, with_rust_file};

use super::manifest::Package;
use super::test_options::{TestOptionList, module_names};
use super::violation::Violation;

/// How a module under a barrier is written: what tells whether a file of a module of aids holds
/// it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Placement {
    /// In a file of its own, of its name: `mod name;`.
    OwnFile,
    /// Within its parent's file: `mod name { … }`.
    Inline,
    /// In a file `#[path = "…"]` names, whose name may be another.
    Path,
}

/// The member that owns a source file, and the folder of its sources.
struct Owner<'p> {
    package: &'p str,
    sources: PathBuf,
}

/// Adds to `violations` every module the sources of `packages` place under a barrier of the tests
/// that `list` does not name (`test-module-unlisted`), that is written within its parent's file
/// (`test-module-inline`) or in a file a `#[path]` names (`test-module-path`), every link under
/// the `src/` of a member (`test-source-link`), and every module of `list` no source file bears
/// (`test-list-unknown`). Reads the sources under the `src/` of each member that is not of the
/// tooling, on `threads` threads (one per core of the machine when 0); `root`, the root of the
/// workspace, only shortens the files named.
pub fn check(
    root: &Path,
    list: &TestOptionList,
    packages: &[Package],
    threads: usize,
    violations: &mut Vec<Violation>,
) -> Result<()> {
    let mut present = BTreeSet::new();
    let mut owners: Vec<Owner<'_>> = Vec::new();
    let mut files: Vec<PathBuf> = Vec::new();
    let mut owner_of: Vec<usize> = Vec::new();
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
        let (found, links) = rust_files_and_links(&sources)?;
        violations.extend(links.iter().map(|link| Violation::TestSourceLink {
            package: package.name.clone(),
            file: shown(root, link),
        }));
        for file in &found {
            if let Ok(relative) = file.strip_prefix(&sources) {
                present.extend(
                    module_names(relative)
                        .map(|name| (package.name.clone(), name.to_string_lossy().into_owned())),
                );
            }
        }
        owner_of.extend(std::iter::repeat_n(owners.len(), found.len()));
        files.extend(found);
        owners.push(Owner {
            package: &package.name,
            sources,
        });
    }
    let places: HashMap<&Path, usize> = files
        .iter()
        .enumerate()
        .map(|(at, file)| (file.as_path(), at))
        .collect();
    let roots = CrateRoots::around(&files);
    let outcomes = walk_modules(&files, &roots, threads, &|file| {
        let owner = places
            .get(file)
            .and_then(|&at| owner_of.get(at))
            .and_then(|&owner| owners.get(owner));
        // A file of a module of aids holds aids: what it declares is told with it. Its modules of
        // tests are still left out.
        let read = owner.and_then(|owner| {
            let relative = file.strip_prefix(&owner.sources).ok()?;
            list.module_of(owner.package, relative)
                .is_none()
                .then_some((owner.package, relative))
        });
        with_rust_file(file, |parsed| {
            let mut found = Vec::new();
            let mut declared = Modules::default();
            match read {
                Some((package, relative)) => {
                    let barrier = |feature: &str| {
                        list.is_test_option(package, feature)
                            && !list.has_exception(package, feature)
                    };
                    if let Some(name) = own_name(file, relative, &roots)
                        && behind_barrier(&parsed.attrs, &barrier)
                    {
                        found.push((name, Placement::OwnFile));
                    }
                    modules_in(
                        &parsed.items,
                        &mut Vec::new(),
                        Some(&barrier),
                        &mut found,
                        &mut declared,
                    );
                }
                None => modules_in(
                    &parsed.items,
                    &mut Vec::new(),
                    None,
                    &mut found,
                    &mut declared,
                ),
            }
            (found, declared)
        })
    })?;
    for ((file, found), &owner) in files.iter().zip(outcomes).zip(&owner_of) {
        let (Some(found), Some(owner)) = (found, owners.get(owner)) else {
            continue;
        };
        let shown = shown(root, file);
        for (module, placement) in found {
            let package = owner.package.to_owned();
            let file = shown.clone();
            match placement {
                Placement::Inline => violations.push(Violation::TestModuleInline {
                    package,
                    file,
                    module,
                }),
                Placement::Path => violations.push(Violation::TestModulePath {
                    package,
                    file,
                    module,
                }),
                Placement::OwnFile if !list.names_module(owner.package, &module) => {
                    violations.push(Violation::TestModuleUnlisted {
                        package,
                        file,
                        module,
                    });
                }
                Placement::OwnFile => {}
            }
        }
    }
    list.check_modules(&present, violations);
    Ok(())
}

/// The name of the module the source `file`, at `relative` to the `src/` of its member, holds,
/// which an inner attribute gates whole: its folder's for a `mod.rs`, its stem's otherwise;
/// `None` for the root of a crate, one of `roots`.
fn own_name(file: &Path, relative: &Path, roots: &CrateRoots) -> Option<String> {
    if roots.holds(file) {
        return None;
    }
    let name = relative.file_name()?;
    let named = if name == MODULE_FILE {
        relative.parent()?.file_name()?
    } else {
        relative.file_stem()?
    };
    Some(named.to_string_lossy().into_owned())
}

/// Adds to `found` the modules among `items`, inside the inline modules `within`, under a barrier
/// `barrier` tells (none when the file is not read for them), each with how it is written, and
/// those under a barrier within a module written in the file that is not one; to `declared`, the
/// modules the walk follows ([`Modules`]). A module of tests written in
/// the file is not read.
fn modules_in(
    items: &[Item],
    within: &mut Vec<InlineModule>,
    barrier: Option<&dyn Fn(&str) -> bool>,
    found: &mut Vec<(String, Placement)>,
    declared: &mut Modules,
) {
    for item in items {
        let Item::Mod(module) = item else {
            continue;
        };
        let of_tests = test_only(&module.attrs);
        declared.add(module, within, of_tests);
        let gated = barrier.is_some_and(|barrier| behind_barrier(&module.attrs, barrier));
        if gated {
            found.push((module.ident.to_string(), placement(module)));
        }
        if let Some((_, inner)) = &module.content
            && !of_tests
        {
            // Within a module already told, its modules of tests only are read.
            within.push(InlineModule::of(module));
            modules_in(inner, within, barrier.filter(|_| !gated), found, declared);
            within.pop();
        }
    }
}

/// How `module` is written: inline first, as a `#[path]` on a module written inline names the
/// folder of its own modules, never a file of its own.
fn placement(module: &ItemMod) -> Placement {
    if module.content.is_some() {
        Placement::Inline
    } else if names_a_path(&module.attrs) {
        Placement::Path
    } else {
        Placement::OwnFile
    }
}

/// Whether one of `attributes` is a condition true only with an option `barrier` tells, the term
/// `test` admitted beside it in an `any(…)`.
fn behind_barrier(attributes: &[syn::Attribute], barrier: &dyn Fn(&str) -> bool) -> bool {
    conditioned_only_with(
        attributes,
        &|term| feature_named(term).is_some_and(|feature| barrier(&feature)),
        &is_test_term,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math_api::with_rust_text;

    fn option(feature: &str) -> bool {
        matches!(feature, "test-support" | "probe")
    }

    /// The modules under a barrier of `text`, and the paths of its modules of tests declared in
    /// another file.
    fn gated(text: &str) -> (Vec<(String, Placement)>, Vec<String>) {
        match with_rust_text(text, |parsed| {
            let mut found = Vec::new();
            let mut declared = Modules::default();
            modules_in(
                &parsed.items,
                &mut Vec::new(),
                Some(&option),
                &mut found,
                &mut declared,
            );
            let tests = declared.tests.iter().map(|module| {
                let around = module.within.iter().map(|inline| inline.name.as_str());
                let parts: Vec<&str> = around.chain([module.name.as_str()]).collect();
                parts.join("::")
            });
            (found, tests.collect())
        }) {
            Ok(found) => found,
            Err(error) => panic!("{error}"),
        }
    }

    fn named(found: &[(&str, Placement)]) -> Vec<(String, Placement)> {
        found
            .iter()
            .map(|&(name, placement)| (name.to_owned(), placement))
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
#[cfg(all(test, unix))]
mod unix_tests {
    #[cfg(feature = \"probe\")]
    mod only_tested_on_unix;
}
#[cfg(all(test, unix))]
mod unix_file_tests;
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
#[cfg(feature = \"probe\")]
#[path = \"other_name.rs\"]
mod renamed;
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
    #[cfg(test)]
    mod outer_tests;
}
";
        let (found, tests) = gated(text);
        assert_eq!(
            found,
            named(&[
                ("test_kit", Placement::OwnFile),
                ("test_waits", Placement::Inline),
                ("probe", Placement::OwnFile),
                ("renamed", Placement::Path),
                ("nested", Placement::OwnFile)
            ])
        );
        // A module of tests written inline gives the one it declares in another file, left out
        // where it lies.
        assert_eq!(
            tests,
            [
                "tests::only_tested",
                "unix_tests::only_tested_on_unix",
                "unix_file_tests",
                "test_kit",
                "outer::outer_tests"
            ]
        );
    }

    #[test]
    fn a_file_gated_whole_is_found_by_its_name() {
        let gated_whole = with_rust_text(
            "//! Head.\n#![cfg(feature = \"probe\")]\nfn aid() {}\n",
            |parsed| behind_barrier(&parsed.attrs, &option),
        );
        assert!(matches!(gated_whole, Ok(true)));
        let own = |file: &str| {
            let sources = Path::new("/w/crates/a/src");
            own_name(&sources.join(file), Path::new(file), &CrateRoots::default())
        };
        assert_eq!(own("aids/mod.rs").as_deref(), Some("aids"));
        assert_eq!(own("aids/kit.rs").as_deref(), Some("kit"));
        assert_eq!(own("lib.rs"), None);
        assert_eq!(own("main.rs"), None);
        assert_eq!(own("bin/tool.rs"), None);
        assert_eq!(own("tools/main.rs").as_deref(), Some("main"));
    }

    fn owner(directory: &crate::test_support::TemporaryDirectory, name: &str) -> Package {
        Package::of_test(
            name,
            directory
                .path()
                .join("crates")
                .join(name)
                .join(crate::workspace::MANIFEST),
            &[],
            Vec::new(),
        )
    }

    /// The whole check on sources written for the test: a module behind a barrier unlisted, one
    /// written within its parent, one in a file a `#[path]` names, a file of aids whose own
    /// modules are its, modules of tests in files of their own never opened (`cfg(test)`, and
    /// `cfg(all(test, unix))`), a member of the tooling not read, and a module of the list
    /// without a file.
    #[test]
    fn the_sources_of_the_members_are_read() -> Result<()> {
        let directory = crate::test_support::TemporaryDirectory::create("crate-graph-test-modules");
        directory.write(
            "crates/owner/src/lib.rs",
            "#[cfg(any(test, all(feature = \"test-support\", debug_assertions)))]\n\
             pub mod test_support;\n\
             #[cfg(feature = \"probe\")]\nmod forgotten;\n\
             #[cfg(feature = \"probe\")]\nmod inline {}\n\
             #[cfg(feature = \"probe\")]\n#[path = \"elsewhere\"]\nmod inline_moved {}\n\
             #[cfg(feature = \"probe\")]\n#[path = \"kit.rs\"]\nmod renamed;\n\
             #[cfg(feature = \"shown\")]\nmod shown;\n\
             #[cfg(test)]\nmod tests;\n\
             #[cfg(all(test, unix))]\nmod unix_tests;\n\
             #[cfg(test)]\nmod inline_tests {\n    mod inner {\n        mod helpers;\n    }\n}\n",
        );
        directory.write(
            "crates/owner/src/inline_tests/inner/helpers.rs",
            "this is not Rust, and it is never opened",
        );
        directory.write(
            "crates/owner/src/test_support.rs",
            "#[cfg(feature = \"probe\")]\nmod within;\n",
        );
        for tests in ["tests", "unix_tests"] {
            directory.write(
                &format!("crates/owner/src/{tests}.rs"),
                "#[cfg(feature = \"probe\")]\nmod only_tested;\n",
            );
            directory.write(
                &format!("crates/owner/src/{tests}/deeper.rs"),
                "this is not Rust, and it is never opened",
            );
        }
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
        let packages = [
            owner(&directory, "owner"),
            Package::of_test(
                "tool",
                directory.path().join("tools/tool/Cargo.toml"),
                &[],
                Vec::new(),
            ),
            owner(&directory, "empty"),
        ];
        let mut violations = Vec::new();
        check(directory.path(), &list, &packages, 0, &mut violations)?;
        let file = "crates/owner/src/lib.rs".to_owned();
        let module = |name: &str| (String::from("owner"), file.clone(), name.to_owned());
        let (package, shown, forgotten) = module("forgotten");
        let (_, _, inline) = module("inline");
        let (_, _, inline_moved) = module("inline_moved");
        let (_, _, renamed) = module("renamed");
        assert_eq!(
            violations,
            [
                Violation::TestModuleUnlisted {
                    package: package.clone(),
                    file: shown.clone(),
                    module: forgotten,
                },
                Violation::TestModuleInline {
                    package: package.clone(),
                    file: shown.clone(),
                    module: inline,
                },
                Violation::TestModuleInline {
                    package: package.clone(),
                    file: shown.clone(),
                    module: inline_moved,
                },
                Violation::TestModulePath {
                    package,
                    file: shown,
                    module: renamed,
                },
                Violation::TestListUnknown {
                    entry: "module owner/gone".to_owned(),
                },
            ]
        );
        Ok(())
    }

    /// The modules of tests of a root the manifest names lie beside it, and are never opened.
    #[test]
    fn the_modules_of_a_root_the_manifest_names_are_followed() -> Result<()> {
        let directory = crate::test_support::TemporaryDirectory::create("crate-graph-named-root");
        directory.write(
            "crates/owner/Cargo.toml",
            "[package]\nname = \"owner\"\n[[bin]]\nname = \"o\"\npath = \"src/start.rs\"\n",
        );
        directory.write(
            "crates/owner/src/start.rs",
            "#![cfg(feature = \"probe\")]\n#[cfg(test)]\nmod tests;\n",
        );
        directory.write(
            "crates/owner/src/tests.rs",
            "this is not Rust, and it is never opened",
        );
        let list = TestOptionList::parse(
            "option\t*/test-support\ta\noption\towner/probe\tb\n",
            Path::new("tools/list.tsv"),
        )?;
        let mut violations = Vec::new();
        let packages = [owner(&directory, "owner")];
        check(directory.path(), &list, &packages, 0, &mut violations)?;
        assert_eq!(violations, []);
        Ok(())
    }

    /// A link under the sources of a member is told, never followed, and the rest still read.
    #[cfg(unix)]
    #[test]
    fn a_link_under_the_sources_is_told() -> Result<()> {
        let directory = crate::test_support::TemporaryDirectory::create("crate-graph-test-link");
        directory.write(
            "crates/owner/src/lib.rs",
            "#[cfg(feature = \"probe\")]\nmod forgotten;\n",
        );
        directory.write("elsewhere/aids.rs", "fn aid() {}\n");
        std::os::unix::fs::symlink(
            directory.path().join("elsewhere"),
            directory.path().join("crates/owner/src/linked"),
        )
        .map_err(crate::error::Error::io(
            crate::words::action::LINK,
            directory.path(),
        ))?;
        let list = TestOptionList::parse(
            "option\t*/test-support\ta\noption\towner/probe\tb\n",
            Path::new("tools/list.tsv"),
        )?;
        let mut violations = Vec::new();
        check(
            directory.path(),
            &list,
            &[owner(&directory, "owner")],
            0,
            &mut violations,
        )?;
        assert_eq!(
            violations,
            [
                Violation::TestSourceLink {
                    package: "owner".to_owned(),
                    file: "crates/owner/src/linked".to_owned(),
                },
                Violation::TestModuleUnlisted {
                    package: "owner".to_owned(),
                    file: "crates/owner/src/lib.rs".to_owned(),
                    module: "forgotten".to_owned(),
                },
            ]
        );
        Ok(())
    }
}
