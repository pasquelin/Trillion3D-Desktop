//! `dev.changed_crates.list`: the crates a change concerns, for the check of a lot,
//! `tools/check.sh --lot` (the rule of the maintainer of 2026-12-21, `AGENTS.md`, « Contrôle à
//! trois niveaux »).
//!
//! A change is every file that differs between a base commit and the working tree, files not
//! yet added included. Each file is read once:
//!
//! - a file under the folder of a member of the workspace touches that member; it enters the build
//!   of its dependents unless it is one of its tests, benches or examples;
//! - a file a member compiles or embeds from outside its folder, by a literal path of `#[path]`,
//!   `include!`, `include_str!` or `include_bytes!` in its code ([`borrowed_by`]), touches that
//!   member too, and so does a file that file borrows in turn: the code is read, never listed by
//!   hand, so that a new borrowing is seen at once;
//! - a file under a path of `dev.changed_crates.read_by`, or that matches it when the path holds a
//!   `*`, touches the member that entry names too: a crate whose tests read files outside its own
//!   folder at run time;
//! - any other file (the specs, the reports, a bench outside the workspace) touches no crate, and
//!   the check of a lot says where such files lie, the documents apart.
//!
//! The crates touched are tested. The crates reached are those touched and every member that
//! depends, directly or through other members, their tests included, on one whose build the change
//! enters ([`Workspace::dependents_with_tests_of`]): they are compiled, never tested. A file read
//! at run time enters no build, so it reaches its reader alone.
//!
//! A file under one of the common paths (`dev.changed_crates.common_paths`: the root manifest, the
//! lock, the rules of the licences, the configuration of Cargo and of the tools, the toolchain)
//! concerns every crate: the full check is needed before develop, which the check of a lot says.
//! A change whose every file lies under `dev.changed_crates.document_paths`
//! ([`holds_documents_alone`]) and touches no crate compiles nothing.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::error::{Error, Result};
use crate::process;
use crate::settings::{self, ChangedCratesSettings};
use crate::words::action;
use crate::workspace::{Member, Workspace};

/// Fixed (format): the kinds Cargo gives a target whose documentation tests `cargo test --doc`
/// runs: a library, in any of its forms, or a crate of procedural macros.
const LIBRARY_KINDS: &[&str] = &["lib", "rlib", "dylib", "staticlib", "proc-macro"];

/// Fixed (format): what separates the path from the member in an entry of
/// `dev.changed_crates.read_by`.
const READ_BY_SEPARATOR: char = ' ';

/// Fixed (format): what separates the parts of a path git gives, on every system.
const PATH_SEPARATOR: char = '/';

/// Fixed (format, Cargo): what separates the crate from its feature in `<crate>/<feature>`.
const CRATE_FEATURE_SEPARATOR: char = '/';

/// Fixed (format): the mark of a pattern in a path of `dev.changed_crates.read_by`: `*` stands for
/// any text within a part of the path, `**` for any number of parts.
const PATTERN_MARK: char = '*';

/// Fixed (format): the part of a pattern that stands for any number of parts of a path.
const ANY_PARTS: &str = "**";

/// Fixed (format, the language): what opens a literal path that Rust reads at compile time, the
/// path following up to the next `"`: a module placed by `#[path]`, and the three macros that
/// embed a file. A name written with its crate (`std::include_str!`) holds the same text.
const BORROWING_MARKS: &[&str] = &[
    "#[path = \"",
    "include!(\"",
    "include_str!(\"",
    "include_bytes!(\"",
];

/// Fixed (format, Cargo): the folders of a member whose files enter its own tests, benches and
/// examples, never the build of a member that depends on it.
const OWN_BUILD_FOLDERS: &[&str] = &["tests", "benches", "examples"];

/// The crates a change concerns, by name, sorted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reach {
    /// The members a file of the change lies under, or that compile or read one.
    pub touched: Vec<String>,
    /// The members touched and every member that depends on one whose build the change enters,
    /// tests included.
    pub reached: Vec<String>,
    /// The files of the change no member holds, compiles or reads: they touch no crate.
    pub outside: Vec<String>,
}

/// A file outside a member that the member reads: an entry of `dev.changed_crates.read_by`, or a
/// file its code borrows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadBy {
    /// The path, relative to the root of the repository.
    pub path: String,
    /// The member.
    pub member: String,
    /// Whether the member compiles or embeds the file, so that its dependents are built from it
    /// too; not when its tests read it at run time.
    pub compiled: bool,
}

impl ReadBy {
    /// Reads the entry `entry` of `dev.changed_crates.read_by`, `<path> <member>`: refused when
    /// one is missing.
    pub fn parse(entry: &str) -> Result<Self> {
        match entry.trim().split_once(READ_BY_SEPARATOR) {
            Some((path, member)) if !path.is_empty() && !member.trim().is_empty() => Ok(Self {
                path: path.to_owned(),
                member: member.trim().to_owned(),
                compiled: false,
            }),
            _ => Err(Error::Usage(format!(
                "`{entry}` in dev.changed_crates.read_by is not `<path> <member>`"
            ))),
        }
    }
}

/// Whether the file `file` falls under the path `path` of an entry of `dev.changed_crates.read_by`:
/// it matches `path` when `path` is a pattern (it holds a `*`), else it is `path` or lies under it.
fn read_through(file: &str, path: &str) -> bool {
    if path.contains(PATTERN_MARK) {
        let parts: Vec<&str> = path.split(PATH_SEPARATOR).collect();
        let names: Vec<&str> = file.split(PATH_SEPARATOR).collect();
        parts_match(&parts, &names)
    } else {
        lies_under(file, path)
    }
}

/// Whether the parts `names` of a path match the parts `parts` of a pattern: `**` takes any
/// number of parts, none included; any other part takes one ([`part_matches`]).
fn parts_match(parts: &[&str], names: &[&str]) -> bool {
    match parts.split_first() {
        None => names.is_empty(),
        Some((&ANY_PARTS, rest)) => {
            (0..=names.len()).any(|skipped| parts_match(rest, &names[skipped..]))
        }
        Some((part, rest)) => names
            .split_first()
            .is_some_and(|(name, others)| part_matches(part, name) && parts_match(rest, others)),
    }
}

/// Whether the part `name` of a path matches the part `part` of a pattern, where `*` takes any
/// text, none included.
fn part_matches(part: &str, name: &str) -> bool {
    match part.split_once(PATTERN_MARK) {
        None => part == name,
        Some((before, after)) => name.strip_prefix(before).is_some_and(|rest| {
            rest.char_indices()
                .map(|(at, _)| at)
                .chain(std::iter::once(rest.len()))
                .any(|at| part_matches(after, &rest[at..]))
        }),
    }
}

/// Whether `file` is `path` or lies under it, both relative to the root of the repository,
/// written with `/`.
fn lies_under(file: &str, path: &str) -> bool {
    let path = path.trim_end_matches(PATH_SEPARATOR);
    file == path || inside(file, path).is_some()
}

/// The path of `file` from the folder `folder` that holds it, both relative to the root of the
/// repository; `None` when it does not lie under it.
fn inside<'a>(file: &'a str, folder: &str) -> Option<&'a str> {
    file.strip_prefix(folder)?.strip_prefix(PATH_SEPARATOR)
}

/// The folder of `member`, relative to `root`, written with `/`; `None` for a member outside it.
fn relative_folder(root: &Path, member: &Member) -> Option<String> {
    let relative = member.directory().strip_prefix(root).ok()?;
    Some(crate::math_api::joined(relative))
}

/// The first file of `files` that is one of the common paths `common` or lies under it, with that
/// path: the full check is needed before develop.
pub fn common_file<'a>(files: &'a [String], common: &'a [String]) -> Option<(&'a str, &'a str)> {
    files.iter().find_map(|file| {
        common
            .iter()
            .find(|path| lies_under(file, path))
            .map(|path| (file.as_str(), path.as_str()))
    })
}

/// Whether the change `files`, which touches the members `touched`, holds documents alone: files, all
/// of them under the paths `documents`, none embedded nor read by a member.
pub fn holds_documents_alone(files: &[String], documents: &[String], touched: &[String]) -> bool {
    touched.is_empty()
        && !files.is_empty()
        && files
            .iter()
            .all(|file| documents.iter().any(|path| lies_under(file, path)))
}

/// The members of `workspace` the files `files` of a change concern, by the entries `read_by`. A
/// member an entry names that the workspace does not hold is refused: the list keeps nothing dead.
pub fn reach(workspace: &Workspace, files: &[String], read_by: &[ReadBy]) -> Result<Reach> {
    let read_by: Vec<(&ReadBy, usize)> = read_by
        .iter()
        .map(|entry| match workspace.member(&entry.member) {
            Some((index, _)) => Ok((entry, index)),
            None => Err(Error::Usage(format!(
                "dev.changed_crates.read_by names `{}`, which is no member of the workspace",
                entry.member
            ))),
        })
        .collect::<Result<_>>()?;
    let folders: Vec<(usize, String)> = workspace
        .members()
        .iter()
        .enumerate()
        .filter_map(|(index, member)| {
            relative_folder(&workspace.root, member).map(|folder| (index, folder))
        })
        .collect();
    let mut touched: BTreeSet<usize> = BTreeSet::new();
    // Those whose build the change enters.
    let mut built: BTreeSet<usize> = BTreeSet::new();
    let mut outside = Vec::new();
    for file in files {
        // The deepest folder holding the file: a member nested in another owns its files.
        let owner = folders
            .iter()
            .filter_map(|(index, folder)| Some((*index, inside(file, folder)?)))
            .min_by_key(|(_, inside)| inside.len());
        if let Some((index, inside)) = owner {
            touched.insert(index);
            if !enters_own_build_alone(inside) {
                built.insert(index);
            }
        }
        let mut concerned = owner.is_some();
        for (entry, index) in &read_by {
            if read_through(file, &entry.path) {
                concerned = true;
                touched.insert(*index);
                if entry.compiled {
                    built.insert(*index);
                }
            }
        }
        if !concerned {
            outside.push(file.clone());
        }
    }
    let mut reached: BTreeSet<usize> = touched.clone();
    for &index in &built {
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
    Ok(Reach {
        touched: names(&touched),
        reached: names(&reached),
        outside,
    })
}

/// The paths each literal of `BORROWING_MARKS` in the Rust text `text` names, as written.
fn borrowed_literals(text: &str) -> Vec<&str> {
    BORROWING_MARKS
        .iter()
        .flat_map(|mark| {
            text.match_indices(mark).filter_map(move |(at, _)| {
                let rest = &text[at + mark.len()..];
                rest.split_once('"').map(|(literal, _)| literal)
            })
        })
        .filter(|literal| !literal.is_empty())
        .collect()
}

/// `path` with its `.` and `..` parts resolved in its text alone, never through the file system;
/// `None` when a `..` would climb above its start.
fn resolved(path: &Path) -> Option<PathBuf> {
    let mut parts: Vec<Component<'_>> = Vec::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => match parts.last() {
                Some(Component::Normal(_)) => {
                    parts.pop();
                }
                _ => return None,
            },
            other => parts.push(other),
        }
    }
    Some(parts.iter().collect())
}

/// Whether the file `inside`, written from the folder of its member, enters the build of the tests,
/// the benches or the examples of that member alone, never what its dependents are built from.
fn enters_own_build_alone(inside: &str) -> bool {
    inside
        .split_once(PATH_SEPARATOR)
        .is_some_and(|(folder, _)| OWN_BUILD_FOLDERS.contains(&folder))
}

/// The files the Rust file `file` of `workspace` names by a literal path the compiler reads,
/// relative to the root, written with `/`; those outside the root are left out.
fn borrowed_in(workspace: &Workspace, file: &Path) -> Result<Vec<String>> {
    let bytes = fs::read(file).map_err(Error::io(action::READ, file))?;
    let text = String::from_utf8_lossy(&bytes);
    let beside = file.parent().unwrap_or(&workspace.root);
    Ok(borrowed_literals(&text)
        .into_iter()
        .filter_map(|literal| resolved(&beside.join(literal)))
        .filter_map(|target| {
            let relative = target.strip_prefix(&workspace.root).ok()?;
            Some(crate::math_api::joined(relative))
        })
        .collect())
}

/// The files a member of `workspace` compiles or embeds from where its own build would not say so,
/// by a literal path of `#[path]`, `include!`, `include_str!` or `include_bytes!` in its Rust
/// files, each as an entry `<file> <member>`: a file outside its folder, or one of its tests its
/// library takes. A file borrowed that borrows another in turn gives both. An entry is `compiled`
/// when what borrows enters the build of the dependents, not when it is a test, a bench or an
/// example. A path is read from the folder of the file that writes it, as the compiler reads those
/// of the macros and of a `#[path]` outside an inline module; a `#[path]` inside an inline module,
/// or under `cfg_attr`, is not read (the repository has none). The files of a member inside another
/// are its own. Read in the code at each call: a borrowing added is seen at once.
pub fn borrowed_by(workspace: &Workspace) -> Result<Vec<ReadBy>> {
    let folders: HashSet<&Path> = workspace.members().iter().map(Member::directory).collect();
    // What each file that borrows names, and the members with their folder and such files.
    let mut named: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut borrowers: Vec<(&Member, String, Vec<String>)> = Vec::new();
    for member in workspace.members() {
        let own = member.directory();
        let Some(folder) = relative_folder(&workspace.root, member) else {
            continue;
        };
        let files = crate::math_api::rust_files_except(own, &|_, folder| {
            folder != own && folders.contains(folder)
        })?;
        let mut borrowing = Vec::new();
        for file in files {
            let targets = borrowed_in(workspace, &file)?;
            if let (false, Ok(relative)) = (targets.is_empty(), file.strip_prefix(&workspace.root))
            {
                let relative = crate::math_api::joined(relative);
                borrowing.push(relative.clone());
                named.insert(relative, targets);
            }
        }
        borrowers.push((member, folder, borrowing));
    }
    let mut borrowed: BTreeMap<(&str, &str), bool> = BTreeMap::new();
    for (member, folder, borrowing) in &borrowers {
        for file in borrowing {
            let compiled = !inside(file, folder).is_some_and(enters_own_build_alone);
            let mut met: HashSet<&str> = HashSet::new();
            let mut left: Vec<&str> = vec![file];
            while let Some(file) = left.pop() {
                for target in named.get(file).into_iter().flatten() {
                    if !met.insert(target) {
                        continue;
                    }
                    left.push(target);
                    if inside(target, folder)
                        .is_none_or(|own| compiled && enters_own_build_alone(own))
                    {
                        *borrowed.entry((target, &member.name)).or_default() |= compiled;
                    }
                }
            }
        }
    }
    Ok(borrowed
        .into_iter()
        .map(|((path, member), compiled)| ReadBy {
            path: path.to_owned(),
            member: member.to_owned(),
            compiled,
        })
        .collect())
}

/// Every entry a call reads: those of `dev.changed_crates.read_by` in `held`, then those the code
/// of `workspace` borrows ([`borrowed_by`]).
pub fn read_by_entries(held: &ChangedCratesSettings, workspace: &Workspace) -> Result<Vec<ReadBy>> {
    let mut read_by = settings::texts(&held.read_by)
        .iter()
        .map(|entry| ReadBy::parse(entry))
        .collect::<Result<Vec<ReadBy>>>()?;
    read_by.extend(borrowed_by(workspace)?);
    Ok(read_by)
}

/// The members among `names` with a library, whose documentation tests run.
pub fn libraries(workspace: &Workspace, names: &[String]) -> Vec<String> {
    names
        .iter()
        .filter(|name| {
            workspace.member(name).is_some_and(|(_, member)| {
                member.targets.iter().any(|target| {
                    target
                        .kinds
                        .iter()
                        .any(|kind| LIBRARY_KINDS.contains(&kind.as_str()))
                })
            })
        })
        .cloned()
        .collect()
}

/// The features among `permitted` (`<crate>/<feature>`) of the crates `names`.
pub fn features_of(permitted: &[String], names: &[String]) -> Vec<String> {
    permitted
        .iter()
        .filter(|feature| {
            feature
                .split_once(CRATE_FEATURE_SEPARATOR)
                .is_some_and(|(owner, _)| names.iter().any(|name| name == owner))
        })
        .cloned()
        .collect()
}

/// The members among `touched` whose tests the features `permitted` change: those with one of
/// them, and those that depend on such a member of `touched`, tests included. The others would only
/// play again the tests they played without a feature.
pub fn tested_with_features(
    workspace: &Workspace,
    permitted: &[String],
    touched: &[String],
) -> Vec<String> {
    let mut changed: BTreeSet<usize> = BTreeSet::new();
    for name in touched {
        if let Some((index, _)) = workspace.member(name)
            && !features_of(permitted, std::slice::from_ref(name)).is_empty()
        {
            changed.insert(index);
            changed.extend(workspace.dependents_with_tests_of(index));
        }
    }
    touched
        .iter()
        .filter(|name| {
            workspace
                .member(name)
                .is_some_and(|(index, _)| changed.contains(&index))
        })
        .cloned()
        .collect()
}

/// What the root of the repository holds of the files `files`, but those under the paths
/// `documents`: a folder or a file, each once, sorted.
pub fn roots_of(files: &[String], documents: &[String]) -> Vec<String> {
    let roots: BTreeSet<&str> = files
        .iter()
        .filter(|file| !documents.iter().any(|path| lies_under(file, path)))
        .filter_map(|file| file.split(PATH_SEPARATOR).next())
        .collect();
    roots.into_iter().map(str::to_owned).collect()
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
    use std::path::{Path, PathBuf};

    use super::{
        Reach, ReadBy, base_commit, borrowed_by, borrowed_literals, changed_files, common_file,
        features_of, holds_documents_alone, libraries, lies_under, reach, read_by_entries,
        read_through, resolved, roots_of, tested_with_features,
    };
    use crate::settings::{self, ChangedCratesSettings};
    use crate::test_support::TemporaryDirectory;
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
            &[],
        )?;
        assert_eq!(
            reached,
            Reach {
                touched: files(&["middle"]),
                reached: files(&["middle", "tested", "top"]),
                outside: files(&["docs/specs/a.md"]),
            }
        );
        // A test of a crate enters no other build; a file no longer there touches its crate too.
        let own = reach(
            &workspace(),
            &files(&["crates/middle/tests/gone.rs", "crates/base/benches/a.rs"]),
            &[],
        )?;
        assert_eq!(own.touched, files(&["base", "middle"]));
        assert_eq!(own.reached, own.touched);
        Ok(())
    }

    #[test]
    fn a_common_file_is_named_with_its_path() {
        let common = files(&["Cargo.lock", ".cargo", "tools/"]);
        assert_eq!(
            common_file(
                &files(&["crates/alone/src/lib.rs", "tools/check.sh"]),
                &common
            ),
            Some(("tools/check.sh", "tools/"))
        );
        assert_eq!(
            common_file(&files(&["crates/alone/src/lib.rs"]), &common),
            None
        );
    }

    #[test]
    fn documents_alone_are_a_change_whose_every_file_is_one() {
        let documents = files(&["docs"]);
        assert!(holds_documents_alone(
            &files(&["docs/specs/a.md", "docs/help/en/a.md"]),
            &documents,
            &[]
        ));
        // A page a crate reads: that crate is tested.
        assert!(!holds_documents_alone(
            &files(&["docs/help/en/a.md"]),
            &documents,
            &files(&["alone"])
        ));
        assert!(!holds_documents_alone(
            &files(&["docs/specs/a.md", "bench/a/src/main.rs"]),
            &documents,
            &[]
        ));
        assert!(!holds_documents_alone(&[], &documents, &[]));
    }

    /// A file the tests of a crate read at run time touches that crate alone; a file it compiles
    /// reaches the crates built on it too.
    #[test]
    fn a_file_read_at_run_time_reaches_its_reader_alone_a_file_compiled_its_dependents()
    -> crate::error::Result<()> {
        let mut entry = ReadBy::parse("docs/help middle")?;
        let changed = files(&["docs/help/en/a.md"]);
        let unread = reach(
            &workspace(),
            &files(&["docs/specs/a.md"]),
            std::slice::from_ref(&entry),
        )?;
        assert_eq!(unread.reached, files(&[]));
        assert_eq!(unread.outside, files(&["docs/specs/a.md"]));
        let read = reach(&workspace(), &changed, std::slice::from_ref(&entry))?;
        assert_eq!(
            read,
            Reach {
                touched: files(&["middle"]),
                reached: files(&["middle"]),
                outside: Vec::new(),
            }
        );
        entry.compiled = true;
        let compiled = reach(&workspace(), &changed, &[entry])?;
        assert_eq!(
            compiled,
            Reach {
                touched: files(&["middle"]),
                reached: files(&["middle", "tested", "top"]),
                outside: Vec::new(),
            }
        );
        Ok(())
    }

    /// With every feature on, a crate plays its tests again when it has a feature, or uses, in its
    /// tests too, a crate touched that has one: the others would play the same tests.
    #[test]
    fn the_tests_with_features_are_those_a_feature_changes() {
        let permitted = files(&["middle/fast", "top/x"]);
        let tested =
            |touched: &[&str]| tested_with_features(&workspace(), &permitted, &files(touched));
        assert_eq!(
            tested(&["alone", "base", "middle", "tested"]),
            files(&["middle", "tested"])
        );
        assert_eq!(tested(&["alone", "base", "tested"]), files(&[]));
    }

    #[test]
    fn the_files_outside_every_crate_are_told_by_the_root_that_holds_them() {
        assert_eq!(
            roots_of(
                &files(&[
                    "bench/a/x.rs",
                    "README.md",
                    "bench/b/y.rs",
                    "docs/specs/a.md"
                ]),
                &files(&["docs"])
            ),
            files(&["README.md", "bench"])
        );
    }

    /// A file borrowed that borrows another gives both; what a test borrows enters no dependent;
    /// a test the library takes enters them.
    #[test]
    fn a_borrowing_is_followed_and_keeps_the_build_it_enters() -> crate::error::Result<()> {
        let directory = TemporaryDirectory::create("borrowed");
        let root = directory.path();
        directory.write(
            "crates/base/tests/common/runner.rs",
            "#[path = \"outcome.rs\"]\nmod outcome;\n",
        );
        directory.write(
            "crates/base/src/lib.rs",
            "#[path = \"../tests/aid.rs\"]\nmod aid;\n",
        );
        directory.write(
            "crates/top/tests/a.rs",
            "#[path = \"../../base/tests/common/runner.rs\"]\nmod runner;\n",
        );
        directory.write(
            "crates/top/src/lib.rs",
            "const T: &str = include_str!(\"../../../docs/t.md\");\n",
        );
        let member = |name: &str| Member {
            manifest: root.join(format!("crates/{name}/Cargo.toml")),
            ..member(name, &[])
        };
        let workspace = Workspace::new(
            root.to_path_buf(),
            root.join("target"),
            vec![member("base"), member("top")],
            Vec::new(),
        );
        let entry = |path: &str, member: &str, compiled| ReadBy {
            path: path.to_owned(),
            member: member.to_owned(),
            compiled,
        };
        assert_eq!(
            borrowed_by(&workspace)?,
            [
                entry("crates/base/tests/aid.rs", "base", true),
                entry("crates/base/tests/common/outcome.rs", "top", false),
                entry("crates/base/tests/common/runner.rs", "top", false),
                entry("docs/t.md", "top", true),
            ]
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
        assert!(reach(&workspace(), &files(&["a"]), &[dead]).is_err());
    }

    #[test]
    fn the_libraries_are_the_members_with_a_library_target() {
        let mut program = member("program", &[]);
        for target in &mut program.targets {
            target.kinds = files(&["bin"]);
        }
        let workspace = Workspace::new(
            PathBuf::from("/r"),
            PathBuf::from("/r/target"),
            vec![member("base", &[]), program],
            Vec::new(),
        );
        assert_eq!(
            libraries(&workspace, &files(&["base", "program"])),
            files(&["base"])
        );
    }

    #[test]
    fn the_features_kept_are_those_of_the_crates_named() {
        let permitted = files(&["top/fast", "alone/slow", "middle/x"]);
        assert_eq!(
            features_of(&permitted, &files(&["middle", "top"])),
            files(&["top/fast", "middle/x"])
        );
    }

    #[test]
    fn a_pattern_matches_whole_paths_and_a_plain_path_what_lies_under_it() {
        let toml = "**/settings/**/*.toml";
        assert!(read_through(
            "examples/p1-simulation/settings/project.toml",
            toml
        ));
        assert!(read_through("settings/a/b.toml", toml));
        assert!(read_through("a/settings/b.toml", toml));
        assert!(!read_through("a/settings/b.json", toml));
        assert!(!read_through("a/settings.toml", toml));
        assert!(!read_through("a/my-settings/b.toml", toml));
        assert!(read_through("docs/help/en/a.md", "docs/help"));
        assert!(!read_through("docs/helper.md", "docs/help"));
    }

    #[test]
    fn the_literal_paths_rust_reads_at_compile_time_are_found() {
        let text = "#[path = \"../../other/src/a.rs\"]\nmod a;\n\
                    const T: &str = include_str!(\"../data/t.txt\");\n\
                    const B: &[u8] = std::include_bytes!(\"b.bin\");\n\
                    include!(\"../../x/src/tables.rs\");\n\
                    include!(concat!(env!(\"OUT_DIR\"), \"/made.rs\"));\n\
                    let shown = \"include_str!(\\\"../in/a/text.rs\\\")\";\n";
        let mut found = borrowed_literals(text);
        found.sort_unstable();
        assert_eq!(
            found,
            [
                "../../other/src/a.rs",
                "../../x/src/tables.rs",
                "../data/t.txt",
                "b.bin"
            ]
        );
    }

    #[test]
    fn a_path_resolves_in_its_text_and_never_climbs_above_its_start() {
        assert_eq!(
            resolved(Path::new("/r/crates/a/tests/../../b/src/./c.rs")),
            Some(Path::new("/r/crates/b/src/c.rs").to_path_buf())
        );
        assert_eq!(resolved(Path::new("a/../../b")), None);
    }

    /// Each file below is read by the tests or the code of a crate that neither holds it nor
    /// depends on the crate that does: the check of a lot tests that crate all the same.
    #[test]
    fn in_this_repository_a_file_read_from_outside_its_crate_touches_its_reader()
    -> crate::error::Result<()> {
        // What the default settings reach in this repository, for the files `changed`.
        let workspace = Workspace::load(Path::new(env!("CARGO_MANIFEST_DIR")))?;
        let read_by = read_by_entries(&ChangedCratesSettings::default(), &workspace)?;
        let reached_here = |changed: &[&str]| reach(&workspace, &files(changed), &read_by);
        for (file, reader) in [
            // `#[path]` of the tests of the boundary of Metal, which depends on no crate of the GPU.
            (
                "crates/t3dd_gpu/src/conformance/no_adapter.rs",
                "t3dd_metal_bridge",
            ),
            // `include!` of a crate of macros, on which the crate that owns the file depends.
            (
                "crates/t3dd_reflect/src/pattern_tables.rs",
                "t3dd_reflect_macros",
            ),
            // The tests of the settings read every file of settings of the repository.
            (
                "examples/p1-simulation/settings/project.toml",
                "t3dd_settings",
            ),
            // The tests of the tooling read the script of the checks.
            ("tools/check.sh", "xtask"),
            // The synonyms of the command search, searched in the catalogue of the tooling and in
            // that of the editor.
            ("crates/t3dd_command/data/search_synonyms.tsv", "xtask"),
            (
                "crates/t3dd_command/data/synonyms_of_the_editor.tsv",
                "xtask",
            ),
            (
                "crates/t3dd_command/data/synonyms_of_the_editor.tsv",
                "t3dd_editor",
            ),
            // Borrowed by a file that `t3dd_metal_bridge` borrows itself.
            (
                "crates/t3dd_base/tests/common/outcome.rs",
                "t3dd_metal_bridge",
            ),
            // The tests of the settings of the frame look for their readers in the facade.
            ("crates/t3dd_engine/src/lib.rs", "t3dd_frame"),
            ("examples/p1-simulation/src/main.rs", "t3dd_frame"),
            // The pages of the manual three tests compare with the declarations.
            ("docs/help/en/tools/workspace-tools.md", "xtask"),
            ("docs/help/en/commands-and-automation/mcp.md", "t3dd_mcp"),
            ("docs/help/en/settings/settings.md", "t3dd_settings"),
            // The map of the crates and the table it is made from.
            ("tools/crates.tsv", "conformity-check"),
            ("docs/regles/16-decoupage-en-crates.md", "conformity-check"),
        ] {
            let touched = reached_here(&[file])?.touched;
            assert!(
                touched.iter().any(|name| name == reader),
                "`{file}` touches {touched:?}, without `{reader}`"
            );
        }
        // A crate on which no other depends reaches itself alone: neither the editor nor the
        // tooling, whose tests that read every crate belong to the full check.
        assert_eq!(
            reached_here(&["crates/t3dd_animation/src/lib.rs"])?,
            Reach {
                touched: files(&["t3dd_animation"]),
                reached: files(&["t3dd_animation"]),
                outside: Vec::new(),
            }
        );
        // A page a test embeds enters the build of its reader alone; any other touches no crate.
        let page = reached_here(&["docs/help/en/commands-and-automation/mcp.md"])?;
        assert_eq!(page.reached, files(&["t3dd_mcp"]));
        let page = reached_here(&["docs/help/README.md"])?;
        assert_eq!(page.touched, files(&[]));
        // The workflow of the CI, which names the steps and the versions of the tools, and the
        // rules of git, which the tests of the conformity read, need the full check.
        let common = settings::texts(&ChangedCratesSettings::default().common_paths);
        for file in ["Cargo.lock", ".github/workflows/ci.yml", ".gitignore"] {
            assert!(common_file(&files(&[file]), &common).is_some(), "{file}");
        }
        Ok(())
    }

    /// A file renamed is its two names, a file removed or not yet added is named, from the base
    /// to the working tree.
    #[test]
    fn the_change_holds_renamed_removed_and_untracked_files() -> crate::error::Result<()> {
        let directory = TemporaryDirectory::create("changed-files");
        let root = directory.path();
        let git = |arguments: &[&str]| -> crate::error::Result<String> {
            crate::process::capture(
                bench_runner::test_support::isolated_git(root)
                    .args([
                        "-c",
                        "user.name=t",
                        "-c",
                        "user.email=t@t",
                        "-c",
                        "commit.gpgsign=false",
                    ])
                    .args(arguments),
            )
        };
        git(&["init", "--quiet"])?;
        directory.write("crates/a/src/lib.rs", "a");
        directory.write("crates/b/src/lib.rs", "b");
        directory.write("crates/c/src/lib.rs", "c");
        git(&["add", "--all"])?;
        git(&["commit", "--quiet", "--message", "start"])?;
        let base = git(&["rev-parse", "HEAD"])?.trim().to_owned();
        git(&["mv", "crates/a/src/lib.rs", "crates/c/src/moved.rs"])?;
        git(&["rm", "--quiet", "crates/b/src/lib.rs"])?;
        directory.write("crates/c/src/lib.rs", "changed, not added");
        directory.write("crates/e/src/lib.rs", "never added");
        git(&["commit", "--quiet", "--message", "moved"])?;
        assert_eq!(
            changed_files(root, &base)?,
            files(&[
                "crates/a/src/lib.rs",
                "crates/b/src/lib.rs",
                "crates/c/src/lib.rs",
                "crates/c/src/moved.rs",
                "crates/e/src/lib.rs",
            ])
        );
        // The base named, or the commit left; a base git does not know is an error, never no change.
        assert_eq!(base_commit(root, Some("HEAD~1"), "gone")?, base);
        git(&["branch", "trunk", &base])?;
        assert_eq!(base_commit(root, None, "trunk")?, base);
        assert!(base_commit(root, Some("gone"), "trunk").is_err());
        assert!(base_commit(root, None, "gone").is_err());
        assert!(changed_files(root, "gone").is_err());
        Ok(())
    }
}
