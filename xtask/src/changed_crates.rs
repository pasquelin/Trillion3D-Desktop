//! `dev.changed_crates.list`: the crates a change reaches, for the check by change of
//! `tools/check.sh --changed` (the rule of the maintainer of 2026-12-21, `AGENTS.md`, « Contrôle
//! par changement »).
//!
//! A change is every file that differs between a base commit and the working tree, files not
//! yet added included. Each file is read once:
//!
//! - a file under one of the common paths (`dev.changed_crates.common_paths`: the root manifest,
//!   the lock, the rules of the licences, the configuration of Cargo and of the tools, the
//!   toolchain) reaches every crate: the check is the full one;
//! - a file under the folder of a member of the workspace touches that member;
//! - a file under a path of `dev.changed_crates.read_by` touches the member that entry names too:
//!   a crate whose tests read files outside its own folder;
//! - any other file (the specs, the reports, a bench outside the workspace) touches no crate.
//!
//! The crates reached are those touched and every member that depends on one of them, directly or
//! through other members, their tests included ([`Workspace::dependents_with_tests_of`]).

use std::collections::BTreeSet;
use std::path::Path;

use crate::error::{Error, Result};
use crate::process;
use crate::workspace::{BINARY_KIND, Member, Workspace};

/// Fixed (format): the kinds Cargo gives a target whose documentation tests `cargo test --doc`
/// runs: a library, in any of its forms, or a crate of procedural macros.
const LIBRARY_KINDS: &[&str] = &["lib", "rlib", "dylib", "staticlib", "proc-macro"];

/// Fixed (format): the kind Cargo gives a bench target.
const BENCH_KIND: &str = "bench";

/// Fixed (format): what separates the path from the member in an entry of
/// `dev.changed_crates.read_by`.
const READ_BY_SEPARATOR: char = ' ';

/// Fixed (format): what separates the parts of a path git gives, on every system.
const PATH_SEPARATOR: char = '/';

/// What the change reaches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reach {
    /// A file common to every crate changed: the check is the full one.
    Everything {
        /// The file.
        file: String,
        /// The common path it lies under.
        common: String,
    },
    /// The crates touched, and those that depend on them, by name, sorted.
    Crates {
        /// The members a file of the change lies under, or that read one.
        touched: Vec<String>,
        /// The members touched and every member that depends on one of them, tests included.
        reached: Vec<String>,
    },
}

/// One entry of `dev.changed_crates.read_by`: a path, and the member whose tests read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadBy {
    /// The path, relative to the root of the repository.
    pub path: String,
    /// The member.
    pub member: String,
}

impl ReadBy {
    /// Reads the entry `entry`, `<path> <member>`: refused when one is missing.
    pub fn parse(entry: &str) -> Result<Self> {
        match entry.trim().split_once(READ_BY_SEPARATOR) {
            Some((path, member)) if !path.is_empty() && !member.trim().is_empty() => Ok(Self {
                path: path.to_owned(),
                member: member.trim().to_owned(),
            }),
            _ => Err(Error::Usage(format!(
                "`{entry}` in dev.changed_crates.read_by is not `<path> <member>`"
            ))),
        }
    }
}

/// Whether `file` is `path` or lies under it, both relative to the root of the repository,
/// written with `/`.
fn lies_under(file: &str, path: &str) -> bool {
    let path = path.trim_end_matches(PATH_SEPARATOR);
    file == path
        || file
            .strip_prefix(path)
            .is_some_and(|rest| rest.starts_with(PATH_SEPARATOR))
}

/// The folder of `member`, relative to `root`, written with `/`; `None` for a member outside it.
fn relative_folder(root: &Path, member: &Member) -> Option<String> {
    let relative = member.directory().strip_prefix(root).ok()?;
    let parts: Vec<String> = relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    Some(parts.join(&PATH_SEPARATOR.to_string()))
}

/// What the files `files` of a change reach in `workspace`, by the common paths `common` and the
/// entries `read_by`. A member an entry names that the workspace does not hold is refused: the
/// list keeps nothing dead.
pub fn reach(
    workspace: &Workspace,
    files: &[String],
    common: &[String],
    read_by: &[ReadBy],
) -> Result<Reach> {
    for entry in read_by {
        if workspace.member(&entry.member).is_none() {
            return Err(Error::Usage(format!(
                "dev.changed_crates.read_by names `{}`, which is no member of the workspace",
                entry.member
            )));
        }
    }
    if let Some((file, path)) = files.iter().find_map(|file| {
        common
            .iter()
            .find(|path| lies_under(file, path))
            .map(|path| (file, path))
    }) {
        return Ok(Reach::Everything {
            file: file.clone(),
            common: path.clone(),
        });
    }
    let folders: Vec<(usize, String)> = workspace
        .members()
        .iter()
        .enumerate()
        .filter_map(|(index, member)| {
            relative_folder(&workspace.root, member).map(|folder| (index, folder))
        })
        .collect();
    let mut touched: BTreeSet<usize> = BTreeSet::new();
    for file in files {
        // The deepest folder holding the file: a member nested in another owns its files.
        let owner = folders
            .iter()
            .filter(|(_, folder)| !folder.is_empty() && lies_under(file, folder))
            .max_by_key(|(_, folder)| folder.len());
        if let Some((index, _)) = owner {
            touched.insert(*index);
        }
        for entry in read_by.iter().filter(|entry| lies_under(file, &entry.path)) {
            if let Some((index, _)) = workspace.member(&entry.member) {
                touched.insert(index);
            }
        }
    }
    let mut reached: BTreeSet<usize> = touched.clone();
    for &index in &touched {
        reached.extend(workspace.dependents_with_tests_of(index));
    }
    let names = |indices: &BTreeSet<usize>| -> Vec<String> {
        let mut names: Vec<String> = indices
            .iter()
            .map(|&index| workspace.members()[index].name.clone())
            .collect();
        names.sort_unstable();
        names
    };
    Ok(Reach::Crates {
        touched: names(&touched),
        reached: names(&reached),
    })
}

/// The members among `names` that have a target of one of the kinds `kinds`, in their order.
pub fn with_target_of(workspace: &Workspace, names: &[String], kinds: &[&str]) -> Vec<String> {
    names
        .iter()
        .filter(|name| {
            workspace.member(name).is_some_and(|(_, member)| {
                member.targets.iter().any(|target| {
                    target
                        .kinds
                        .iter()
                        .any(|kind| kinds.contains(&kind.as_str()))
                })
            })
        })
        .cloned()
        .collect()
}

/// The members among `names` with a library, whose documentation tests run.
pub fn libraries(workspace: &Workspace, names: &[String]) -> Vec<String> {
    with_target_of(workspace, names, LIBRARY_KINDS)
}

/// The members among `names` that build a program.
pub fn programs(workspace: &Workspace, names: &[String]) -> Vec<String> {
    with_target_of(workspace, names, &[BINARY_KIND])
}

/// The members among `names` with a bench target.
pub fn benches(workspace: &Workspace, names: &[String]) -> Vec<String> {
    with_target_of(workspace, names, &[BENCH_KIND])
}

/// The features among `permitted` (`<crate>/<feature>`) of the crates `names`.
pub fn features_of(permitted: &[String], names: &[String]) -> Vec<String> {
    permitted
        .iter()
        .filter(|feature| {
            feature
                .split_once(PATH_SEPARATOR)
                .is_some_and(|(owner, _)| names.iter().any(|name| name == owner))
        })
        .cloned()
        .collect()
}

/// The commit the change is read from: `base` when the call names one, else the last commit the
/// branch `branch` and `HEAD` share, in the repository at `root`.
pub fn base_commit(root: &Path, base: Option<&str>, branch: &str) -> Result<String> {
    let mut command = process::git(root);
    match base {
        Some(base) => command
            .args(["rev-parse", "--verify", "--end-of-options"])
            .arg(format!("{base}^{{commit}}")),
        None => command.args(["merge-base", "HEAD", "--end-of-options", branch]),
    };
    process::capture(&mut command).map(|text| text.trim().to_owned())
}

/// The files of the repository at `root` that differ between the commit `base` and the working
/// tree, the files git does not track yet but would included, each once, relative to the root,
/// sorted. A file renamed is two files: the old name and the new one.
pub fn changed_files(root: &Path, base: &str) -> Result<Vec<String>> {
    let differing = process::capture(process::git(root).args([
        "diff",
        "--name-only",
        "--no-renames",
        "-z",
        "--end-of-options",
        base,
        "--",
    ]))?;
    let untracked = process::capture(process::git(root).args([
        "ls-files",
        "--others",
        "--exclude-standard",
        "-z",
    ]))?;
    let files: BTreeSet<String> = differing
        .split('\0')
        .chain(untracked.split('\0'))
        .filter(|file| !file.is_empty())
        .map(str::to_owned)
        .collect();
    Ok(files.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{Reach, ReadBy, features_of, lies_under, reach};
    use crate::workspace::{DependencyKind, Member, PathDependency, Target, Workspace};

    /// A member named `name` in `crates/<name>`, under the root `/r`, building a library, with
    /// the dependencies `on` of the kind `kind` on other members of `crates/`.
    fn member(name: &str, on: &[(&str, DependencyKind)]) -> Member {
        Member {
            name: name.to_owned(),
            manifest: PathBuf::from(format!("/r/crates/{name}/Cargo.toml")),
            declared_layer: None,
            targets: vec![Target {
                name: name.to_owned(),
                kinds: vec!["lib".to_owned()],
                source: PathBuf::from(format!("/r/crates/{name}/src/lib.rs")),
                required_features: Vec::new(),
            }],
            path_dependencies: on
                .iter()
                .map(|(other, kind)| PathDependency {
                    directory: PathBuf::from(format!("/r/crates/{other}")),
                    kind: *kind,
                })
                .collect(),
        }
    }

    /// `base` <- `middle` <- `top`; `tested` uses `middle` in its tests only; `alone` depends on
    /// nothing.
    fn workspace() -> Workspace {
        Workspace::new(
            PathBuf::from("/r"),
            PathBuf::from("/r/target"),
            vec![
                member("base", &[]),
                member("middle", &[("base", DependencyKind::Normal)]),
                member("top", &[("middle", DependencyKind::Normal)]),
                member("tested", &[("middle", DependencyKind::Development)]),
                member("alone", &[]),
            ],
            Vec::new(),
        )
    }

    fn files(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn common() -> Vec<String> {
        files(&["Cargo.lock", ".cargo", "tools/"])
    }

    #[test]
    fn a_path_holds_itself_and_what_lies_under_it_only() {
        assert!(lies_under("tools/check.sh", "tools"));
        assert!(lies_under("tools/check.sh", "tools/"));
        assert!(lies_under("Cargo.lock", "Cargo.lock"));
        assert!(!lies_under("toolsmith/a", "tools"));
        assert!(!lies_under("crates/Cargo.lock", "Cargo.lock"));
    }

    #[test]
    fn a_crate_touched_reaches_what_depends_on_it_tests_included() -> crate::error::Result<()> {
        let reached = reach(
            &workspace(),
            &files(&["crates/middle/src/lib.rs", "docs/specs/a.md"]),
            &common(),
            &[],
        )?;
        assert_eq!(
            reached,
            Reach::Crates {
                touched: files(&["middle"]),
                reached: files(&["middle", "tested", "top"]),
            }
        );
        Ok(())
    }

    #[test]
    fn a_common_file_reaches_everything() -> crate::error::Result<()> {
        let reached = reach(
            &workspace(),
            &files(&["crates/alone/src/lib.rs", "tools/check.sh"]),
            &common(),
            &[],
        )?;
        assert_eq!(
            reached,
            Reach::Everything {
                file: "tools/check.sh".to_owned(),
                common: "tools/".to_owned(),
            }
        );
        Ok(())
    }

    #[test]
    fn a_file_outside_every_crate_touches_none_but_the_crates_that_read_it()
    -> crate::error::Result<()> {
        let read_by = [ReadBy::parse("docs/help alone")?];
        let none = reach(
            &workspace(),
            &files(&["docs/specs/a.md"]),
            &common(),
            &read_by,
        )?;
        assert_eq!(
            none,
            Reach::Crates {
                touched: Vec::new(),
                reached: Vec::new(),
            }
        );
        let read = reach(
            &workspace(),
            &files(&["docs/help/en/a.md"]),
            &common(),
            &read_by,
        )?;
        assert_eq!(
            read,
            Reach::Crates {
                touched: files(&["alone"]),
                reached: files(&["alone"]),
            }
        );
        Ok(())
    }

    #[test]
    fn an_entry_without_a_member_or_naming_none_is_refused() {
        assert!(ReadBy::parse("docs/help").is_err());
        assert!(ReadBy::parse(" alone").is_err());
        let Ok(dead) = ReadBy::parse("docs/help gone") else {
            panic!("the entry reads");
        };
        assert!(reach(&workspace(), &files(&["a"]), &common(), &[dead]).is_err());
    }

    #[test]
    fn the_features_kept_are_those_of_the_crates_reached() {
        let permitted = files(&["top/fast", "alone/slow", "middle/x"]);
        assert_eq!(
            features_of(&permitted, &files(&["middle", "top"])),
            files(&["top/fast", "middle/x"])
        );
    }
}
