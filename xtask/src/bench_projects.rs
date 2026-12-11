//! The check of the projects of `bench/` (`dev.bench.check`): they are outside the workspace,
//! each with its own `[workspace]`, and no other step reaches them.
//!
//! For each project: its format; the lints its manifest declares, since a project outside the
//! workspace does not inherit them; its lints, warnings refused in its own code, not in its
//! path dependencies; its tests; its licences, with the `deny.toml` of the root. The library
//! of the machine side, `bench/shared`, is a member of the workspace: the steps of the
//! workspace check it, not this one.
//!
//! A project that lacks its link to a library the maintainer leaves out of the licences
//! ([`BENCH_LICENCE_EXCLUSIONS`], the maths library of Trillion3D, which the command of
//! `prep-maths` links) has its format checked, then is said not verified: it does not count as
//! verified and does not fail the check. Any other failure to read the dependencies fails it.
//!
//! Run only when named, on a machine of the maintainer, never by the CI.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

use conformity_check::layout::BENCH_FOLDER;
use conformity_check::toml_document::{Document, Value};
use proc_macro2::{Delimiter, TokenTree};
use syn::visit::{self, Visit};

use crate::crate_graph::maintainer_rules::BENCH_LICENCE_EXCLUSIONS;
use crate::error::{Error, Result};
use crate::process::{self, say};
use crate::workspace::{MANIFEST, METADATA_FORMAT_VERSION};

/// The folder of the projects, relative to the root of the repository.
const BENCH: &str = BENCH_FOLDER;
/// The library of the machine side: a member of the workspace, checked by its steps.
const MEMBER: &str = "bench/shared";
/// The folder under `bench/` of the build directories, which holds no project; the results of
/// the benches (`bench_runner::RESULTS`) hold none either.
const BUILD_FOLDER: &str = "target";
/// Where the builds of the check go, under the target directory of the root.
pub(crate) const CHECK_TARGET: &str = "target/bench/check";
/// The configuration of cargo-deny at the root, whose licences each project is checked with.
const DENY_CONFIGURATION: &str = "deny.toml";

/// The kind of the refusal of a project whose manifest does not refuse an unused dependency.
pub const LINT_MISSING: &str = "bench-lint-missing";
/// The kind of the refusal of a project whose lints are less strict than the workspace's.
pub const LINT_WEAKER: &str = "bench-lint-weaker";

/// The lint of Cargo every project refuses, and the level it refuses it at.
const UNUSED_DEPENDENCIES: (&str, &str) = ("unused_dependencies", "deny");

/// The levels of a lint, the least strict first.
const LEVELS: &[&str] = &["allow", "warn", "deny", "forbid"];

/// The tables of lints compared with the workspace's, lint by lint.
const COMPARED_TABLES: &[&str] = &["rust", "clippy"];

/// What became of one project: the event `dev.bench.project_done` says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Verified.
    Verified,
    /// Not verified, and not failed: a link the maintainer leaves out is missing.
    Unverified,
    /// Failed.
    Failed,
}

/// Fixed (format): the code of a project verified, in the payload of the event
/// `dev.bench.project_done`, as the manual writes it.
const VERIFIED_CODE: u64 = 0;

/// Fixed (format): the code of a project not verified, in the payload of the event.
const UNVERIFIED_CODE: u64 = 1;

/// Fixed (format): the code of a project that failed, in the payload of the event.
const FAILED_CODE: u64 = 2;

impl Verdict {
    /// The verdict as the event writes it: 0 verified, 1 not verified, 2 failed.
    pub fn code(self) -> u64 {
        match self {
            Self::Verified => VERIFIED_CODE,
            Self::Unverified => UNVERIFIED_CODE,
            Self::Failed => FAILED_CODE,
        }
    }
}

/// What a check of the projects found.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// The projects verified, relative to the root.
    pub verified: Vec<String>,
    /// The projects not verified, each with why.
    pub unverified: Vec<(String, String)>,
    /// The projects that failed, each with what failed.
    pub failed: Vec<(String, String)>,
}

impl Report {
    /// Fails when a project failed.
    pub fn outcome(&self) -> Result<()> {
        if self.failed.is_empty() {
            return Ok(());
        }
        Err(Error::BenchProjectsFailed {
            failed: self
                .failed
                .iter()
                .map(|(project, reason)| format!("{project} ({reason})"))
                .collect(),
        })
    }
}

/// The projects of `bench/` of the repository at `root` a check takes: those of `named`
/// (folders, relative to `start`), or every one; a folder named that is not a project of
/// `bench/` is refused. What a check and its dry run choose and refuse alike.
pub fn chosen_projects(root: &Path, start: &Path, named: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut projects = projects(root)?;
    if !named.is_empty() {
        let wanted: Vec<PathBuf> = named
            .iter()
            .map(|folder| relative_to(root, &start.join(folder)))
            .collect::<Result<_>>()?;
        if let Some(unknown) = wanted.iter().find(|folder| !projects.contains(folder)) {
            return Err(Error::Usage(format!(
                "`{}` is not a project of {BENCH}/",
                unknown.display()
            )));
        }
        projects.retain(|project| wanted.contains(project));
    }
    Ok(projects)
}

/// Checks the projects of `bench/` of the repository at `root`: those of `named` (folders,
/// relative to `start`), or every one ([`chosen_projects`]). What each step says goes to
/// `progress`; each project
/// checked, to `done`, with its number from 1, the number of projects, and its verdict.
pub fn check(
    root: &Path,
    start: &Path,
    named: &[PathBuf],
    progress: &mut dyn Write,
    done: &mut dyn FnMut(usize, usize, Verdict),
) -> Result<Report> {
    let projects = chosen_projects(root, start, named)?;
    deny_installed()?;
    let workspace_lints = lints_of(&toml(&read(&root.join(MANIFEST))?), true);
    let mut report = Report::default();
    let total = projects.len();
    for (rank, project) in projects.into_iter().enumerate() {
        let shown = project.display().to_string();
        say(progress, &format!("-- {shown}"))?;
        let outcome = check_project(root, &project, &workspace_lints)?;
        let (verdict, said) = match &outcome {
            Outcome::Verified => {
                report.verified.push(shown.clone());
                (Verdict::Verified, "verified".to_owned())
            }
            Outcome::Unverified(why) => {
                report.unverified.push((shown.clone(), why.clone()));
                (Verdict::Unverified, format!("NOT VERIFIED: {why}"))
            }
            Outcome::Failed(why) => {
                report.failed.push((shown.clone(), why.join("; ")));
                (Verdict::Failed, format!("FAILED: {}", why.join("; ")))
            }
        };
        done(rank + 1, total, verdict);
        say(progress, &format!("{shown}: {said}"))?;
    }
    Ok(report)
}

/// What the check of one project found.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Verified,
    Unverified(String),
    Failed(Vec<String>),
}

/// Checks the project in the folder `project`, relative to `root`, whose workspace declares
/// `workspace_lints`.
fn check_project(root: &Path, project: &Path, workspace_lints: &[Lint]) -> Result<Outcome> {
    let folder = root.join(project);
    let text = read(&folder.join(MANIFEST))?;
    let mut failed = Vec::new();
    // The format needs no dependency: checked for every project, linked or not.
    if !succeeded(&mut cargo_in(&folder, &["fmt", "--check"]))? {
        failed.push("format".to_owned());
    }
    // Read once: every check of the manifest below asks this document.
    let manifest = match Document::read(&text) {
        Ok(manifest) => manifest,
        Err(error) => {
            failed.push(format!("manifest: not TOML, {error}"));
            return Ok(Outcome::Failed(failed));
        }
    };
    // Read from the manifest and the sources: a bench refused here is still built and tested.
    failed.extend(bench_refusals(project, &folder, &manifest)?);
    let mut refusals = lint_refusals(&declared_lints(root, &folder, &manifest)?, workspace_lints);
    // The members of its workspace are not projects of their own (`projects`): their lints
    // are read here, from their manifests, with no command more.
    for member in member_folders(&folder, &manifest)? {
        let member_manifest = toml(&read(&member.join(MANIFEST))?);
        let shown = member.strip_prefix(&folder).unwrap_or(&member).display();
        refusals.extend(
            lint_refusals(
                &declared_lints(root, &member, &member_manifest)?,
                workspace_lints,
            )
            .into_iter()
            .map(|refusal| format!("{shown}: {refusal}")),
        );
    }
    if !refusals.is_empty() {
        failed.extend(refusals);
        return Ok(Outcome::Failed(failed));
    }
    let reading = process::cargo()
        .args(["metadata", "--locked", "--format-version"])
        .arg(METADATA_FORMAT_VERSION)
        .current_dir(&folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .output()
        .map_err(Error::io("run cargo metadata in", &folder))?;
    let excluded = excluded_dependency(&manifest);
    if !reading.status.success() {
        if let Some(name) = excluded.filter(|name| !folder.join(name).join(MANIFEST).is_file()) {
            return Ok(if failed.is_empty() {
                Outcome::Unverified(format!("no link to {name}"))
            } else {
                Outcome::Failed(failed)
            });
        }
        let message = String::from_utf8_lossy(&reading.stderr);
        failed.push(format!("dependencies: {}", message.trim()));
        return Ok(Outcome::Failed(failed));
    }
    let target = root.join(CHECK_TARGET);
    let target = target.to_string_lossy();
    let mut lints = cargo_building_in(
        &folder,
        &[
            "clippy",
            "--locked",
            "--no-deps",
            "--all-targets",
            "--target-dir",
            &target,
            "--",
            "-D",
            "warnings",
        ],
    );
    if !succeeded(&mut lints)? {
        failed.push("lints".to_owned());
    }
    let mut tests = cargo_building_in(&folder, &["test", "--locked", "--target-dir", &target]);
    if !succeeded(&mut tests)? {
        failed.push("tests".to_owned());
    }
    let deny_config = root.join(DENY_CONFIGURATION);
    let mut licences = process::cargo();
    licences
        .arg("deny")
        .arg("--manifest-path")
        .arg(folder.join(MANIFEST))
        .arg("--config")
        .arg(&deny_config)
        .arg("--locked");
    if let Some(name) = excluded {
        licences.args(["--exclude", name]);
    }
    licences.args(["check", "bans", "licenses", "sources"]);
    if !succeeded(&mut licences)? {
        failed.push("licences".to_owned());
    }
    Ok(if failed.is_empty() {
        Outcome::Verified
    } else {
        Outcome::Failed(failed)
    })
}

/// What `dev.bench.run` holds of a bench of `bench/` (a folder of its own whose program runs
/// through the machine side), refused where the bench in `project`, in `folder`, its manifest
/// `manifest`, does not hold it: its package named as its folder ([`name_refusal`]), and its own
/// record of how it is launched written as the tool launches it ([`launch_refusal`]). Nothing for
/// another project.
fn bench_refusals(project: &Path, folder: &Path, manifest: &Document) -> Result<Vec<String>> {
    if project.parent() != Some(Path::new(BENCH))
        || !crate::bench_run::runs_through_the_machine_side(folder, manifest)
    {
        return Ok(Vec::new());
    }
    let package = manifest
        .value(&["package", "name"])
        .and_then(|name| name.as_text());
    Ok(name_refusal(project, package)
        .into_iter()
        .chain(launch_refusal(project, folder))
        .collect())
}

/// The refusal of the bench in `project`, in `folder`, none of whose sources writes, as a whole
/// string of its code, the line that launches it as `dev.bench.run` launches it
/// (`crate::bench_run::launch_text`): the bench writes that line in its result, to be replayed,
/// and a replay must build and run what the tool ran. The sources are read as Rust: a comment, of
/// a line, of its end or a block, and a documentation never count; a string in the body of a
/// macro does. Every source is read before the verdict, which never hangs on the order the
/// system lists them in: one that does not read, a folder among them that does not list, or a
/// source that does not read as Rust is a refusal of the project, never a failure of the whole
/// check; a link is not followed.
fn launch_refusal(project: &Path, folder: &Path) -> Option<String> {
    let name = project.file_name()?.to_string_lossy();
    let expected = crate::bench_run::launch_text(&name);
    let mut unreadable: Option<String> = None;
    let mut say_unreadable = |path: &Path, why: &dyn std::fmt::Display| {
        unreadable
            .get_or_insert_with(|| format!("sources: {} does not read: {why}", path.display()));
    };
    let mut found = false;
    let mut pending = vec![folder.join(SOURCES)];
    while let Some(place) = pending.pop() {
        let entries = match fs::read_dir(&place) {
            Ok(entries) => entries,
            Err(error) => {
                say_unreadable(&place, &error);
                continue;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    say_unreadable(&place, &error);
                    continue;
                }
            };
            let path = entry.path();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => pending.push(path),
                Ok(kind)
                    if kind.is_file()
                        && path
                            .extension()
                            .is_some_and(|extension| extension == RUST_EXTENSION) =>
                {
                    match fs::read_to_string(&path) {
                        Ok(text) => match writes_in_code(&text, &expected) {
                            Ok(writes) => found |= writes,
                            Err(error) => say_unreadable(&path, &error),
                        },
                        Err(error) => say_unreadable(&path, &error),
                    }
                }
                Ok(_) => {}
                Err(error) => say_unreadable(&path, &error),
            }
        }
    }
    if unreadable.is_some() {
        return unreadable;
    }
    (!found).then(|| {
        format!(
            "{LAUNCH_DIFFERS}: none of the sources of the bench writes how the tool launches it, \
             \"{expected}\""
        )
    })
}

/// Whether the Rust source `text` writes `expected` as a whole string of its code, in the body of
/// a macro too; a comment and a documentation never count. An error when it does not read as
/// Rust.
fn writes_in_code(text: &str, expected: &str) -> std::result::Result<bool, syn::Error> {
    crate::math_api::with_rust_text(text, |file| {
        let mut strings = Strings {
            expected,
            found: false,
        };
        strings.visit_file(file);
        strings.found
    })
}

/// The strings of the code of a source, as `syn` reads it, compared to `expected`.
struct Strings<'e> {
    expected: &'e str,
    found: bool,
}

impl<'ast> Visit<'ast> for Strings<'_> {
    /// An attribute is never read: a documentation, `///` or `//!`, is one.
    fn visit_attribute(&mut self, _attribute: &'ast syn::Attribute) {}

    fn visit_lit_str(&mut self, string: &'ast syn::LitStr) {
        self.found |= string.value() == self.expected;
    }

    fn visit_macro(&mut self, called: &'ast syn::Macro) {
        self.found |= tokens_write(called.tokens.clone(), self.expected);
        visit::visit_macro(self, called);
    }
}

/// Whether the tokens `tokens` of the body of a macro hold `expected` as a whole string, an
/// attribute among them (a documentation) left out.
fn tokens_write(tokens: proc_macro2::TokenStream, expected: &str) -> bool {
    let mut trees = tokens.into_iter().peekable();
    while let Some(tree) = trees.next() {
        match tree {
            TokenTree::Punct(mark) if mark.as_char() == ATTRIBUTE_MARK => {
                if matches!(trees.peek(), Some(TokenTree::Punct(inner)) if inner.as_char() == INNER_MARK)
                {
                    trees.next();
                }
                if matches!(trees.peek(), Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::Bracket)
                {
                    trees.next();
                }
            }
            TokenTree::Group(group) => {
                if tokens_write(group.stream(), expected) {
                    return true;
                }
            }
            TokenTree::Literal(literal) => {
                if matches!(syn::Lit::new(literal), syn::Lit::Str(string) if string.value() == expected)
                {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// What opens an attribute in the tokens of a macro, and what makes it inner: `#[…]`, `#![…]`.
const ATTRIBUTE_MARK: char = '#';
const INNER_MARK: char = '!';

/// The folder of the sources of a project, under its folder.
const SOURCES: &str = "src";

/// The extension of a source of Rust.
const RUST_EXTENSION: &str = "rs";

/// The kind of the refusal of a bench whose record of how it is launched is not the tool's.
const LAUNCH_DIFFERS: &str = "bench-launch-differs";

/// The refusal of the bench in `project` whose package, named `package` in its manifest, is not
/// named as its folder: its program bears the name of its package, which a bench takes as its
/// own (`bench_runner::main` refuses another), and `dev.bench.run` finds the lines it says of
/// itself, and builds, by the name of its folder.
fn name_refusal(project: &Path, package: Option<&str>) -> Option<String> {
    let folder = project.file_name()?.to_string_lossy();
    match package {
        Some(name) if name == folder => None,
        Some(name) => Some(format!(
            "{NAME_DIFFERS}: the package of the bench is `{name}`, its folder `{folder}`"
        )),
        None => Some(format!(
            "{NAME_DIFFERS}: the manifest of the bench names no package, its folder is `{folder}`"
        )),
    }
}

/// The kind of the refusal of a bench whose package is not named as its folder.
const NAME_DIFFERS: &str = "bench-name-differs";

/// Runs `command`, what it prints sent to the error stream (the standard output of the check
/// is its answer); whether it succeeded.
fn succeeded(command: &mut Command) -> Result<bool> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::from(io::stderr()))
        .status()
        .map(|status| status.success())
        .map_err(process::spawn_error(command))
}

/// `cargo` with `arguments`, run in `folder`.
fn cargo_in(folder: &Path, arguments: &[&str]) -> Command {
    let mut command = process::cargo();
    command.args(arguments).current_dir(folder);
    command
}

/// `cargo` with `arguments`, run in `folder`, for a command that builds: the warnings of the
/// path dependencies left as warnings, the project's own refused by its lints.
fn cargo_building_in(folder: &Path, arguments: &[&str]) -> Command {
    let mut command = cargo_in(folder, arguments);
    command.env("CARGO_BUILD_WARNINGS", "warn");
    command
}

/// Refuses to check when cargo-deny is missing, saying how to install it.
fn deny_installed() -> Result<()> {
    let found = process::cargo()
        .args(["deny", "--version"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if found {
        return Ok(());
    }
    Err(Error::Failed {
        message: "cargo-deny is missing; `tools/check.sh --cargo-deny-install` prints the command \
                  that installs the pinned version"
            .to_owned(),
    })
}

/// The folder of every project of `bench/`, relative to `root`, sorted: each folder that holds
/// a manifest, but the member of the workspace, the folders that hold no project, and a member of
/// a workspace of `bench/` (its nearest manifest above is a `[workspace]` that lists it in its
/// `members`), which the check of that workspace checks already.
fn projects(root: &Path) -> Result<Vec<PathBuf>> {
    let found = manifest_folders(root)?;
    // The member folders of each manifest above a project, read once for all the folders
    // below it.
    let mut members: BTreeMap<&Path, Vec<PathBuf>> = BTreeMap::new();
    let mut projects = Vec::with_capacity(found.len());
    for folder in &found {
        // The nearest folder above with a manifest, among those found under `bench/`.
        let above = folder.ancestors().skip(1).find(|ancestor| {
            found
                .binary_search_by(|f| f.as_path().cmp(ancestor))
                .is_ok()
        });
        let member = match above {
            Some(workspace) => {
                let listed = match members.entry(workspace) {
                    Entry::Occupied(entry) => entry.into_mut(),
                    Entry::Vacant(entry) => {
                        let place = root.join(workspace);
                        let manifest = toml(&read(&place.join(MANIFEST))?);
                        entry.insert(member_folders(&place, &manifest)?)
                    }
                };
                listed.binary_search(&root.join(folder)).is_ok()
            }
            None => false,
        };
        if !member {
            projects.push(folder.clone());
        }
    }
    Ok(projects)
}

/// The folders of the members the `[workspace]` of `manifest`, in `folder`, lists: each folder
/// it names that holds a manifest, and, for a pattern whose last part is `*`, each folder in
/// its parent that holds one; sorted.
fn member_folders(folder: &Path, manifest: &Document) -> Result<Vec<PathBuf>> {
    let mut members = Vec::new();
    for listed in workspace_members(manifest) {
        let listed = Path::new(&listed);
        match listed.parent() {
            Some(parent) if listed.file_name().is_some_and(|name| name == "*") => {
                let place = folder.join(parent);
                for entry in fs::read_dir(&place).map_err(Error::io("read directory", &place))? {
                    let path = entry.map_err(Error::io("read directory", &place))?.path();
                    if path.join(MANIFEST).is_file() {
                        members.push(path);
                    }
                }
            }
            _ => {
                let path = folder.join(listed);
                if path.join(MANIFEST).is_file() {
                    members.push(path);
                }
            }
        }
    }
    members.sort();
    members.dedup();
    Ok(members)
}

/// The `members` of the `[workspace]` table of `manifest`, as written: a list of strings.
fn workspace_members(manifest: &Document) -> Vec<String> {
    manifest
        .value(&["workspace", "members"])
        .map(|members| members.texts().into_iter().map(str::to_owned).collect())
        .unwrap_or_default()
}

/// A manifest read as TOML (`conformity_check::toml_document`, on `toml_parser`): every form of
/// a key is the same key. A manifest that is not TOML reads as an empty document; a project
/// whose own manifest is not TOML fails first (`check_project`).
fn toml(manifest: &str) -> Document {
    Document::read(manifest).unwrap_or_default()
}

/// Whether `folder`, relative to the root, is one under `bench/` that holds no project: a build
/// directory, or the results of the benches.
fn holds_no_project(folder: &Path) -> bool {
    folder.file_name().is_some_and(|name| name == BUILD_FOLDER)
        || folder == Path::new(bench_runner::RESULTS)
}

/// Every folder of `bench/` that holds a manifest, relative to `root`, sorted: but the member
/// of the workspace and the folders that hold no project ([`holds_no_project`]).
fn manifest_folders(root: &Path) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut pending = vec![PathBuf::from(BENCH)];
    while let Some(folder) = pending.pop() {
        let place = root.join(&folder);
        for entry in fs::read_dir(&place).map_err(Error::io("read directory", &place))? {
            let entry = entry.map_err(Error::io("read directory", &place))?;
            let kind = entry
                .file_type()
                .map_err(Error::io("inspect", entry.path()))?;
            let name = entry.file_name();
            if kind.is_dir() && !holds_no_project(&folder.join(&name)) {
                pending.push(folder.join(&name));
            } else if kind.is_file() && name == MANIFEST && folder != Path::new(MEMBER) {
                found.push(folder.clone());
            }
        }
    }
    found.sort();
    Ok(found)
}

/// `path` relative to `root`, its `.` and `..` resolved as written.
fn relative_to(root: &Path, path: &Path) -> Result<PathBuf> {
    plain_relative(root, path)
        .ok_or_else(|| Error::Usage(format!("`{}` is not under the repository", path.display())))
}

/// `path` relative to `root`, its `.` and `..` resolved as written, without the file system;
/// none when it lies outside.
pub(crate) fn plain_relative(root: &Path, path: &Path) -> Option<PathBuf> {
    let mut plain = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                plain.pop();
            }
            other => plain.push(other),
        }
    }
    plain.strip_prefix(root).ok().map(Path::to_path_buf)
}

fn read(file: &Path) -> Result<String> {
    fs::read_to_string(file).map_err(Error::io("read", file))
}

/// The dependency of the licence exclusions a manifest declares, if any: a key of that name, in
/// any table (`[dependencies]`, a table of a target, `[patch]`…).
fn excluded_dependency(manifest: &Document) -> Option<&'static str> {
    BENCH_LICENCE_EXCLUSIONS.iter().copied().find(|name| {
        let named = |path: &[String]| path.iter().any(|key| key == name);
        manifest.entries.iter().any(|entry| named(&entry.path))
            || manifest.tables.iter().any(|table| named(table))
    })
}

/// One lint a manifest declares: its table (`rust`, `clippy`, `cargo`), its name, its level.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Lint {
    table: String,
    name: String,
    level: String,
}

/// The lints a manifest declares: those of `workspace.lints.<table>` when `workspace`, those
/// of `lints.<table>` otherwise, in any form TOML writes them. A lint is `name = "level"` or
/// `name = { level = "level", … }`.
fn lints_of(manifest: &Document, workspace: bool) -> Vec<Lint> {
    let prefix: &[&str] = if workspace {
        &["workspace", "lints"]
    } else {
        &["lints"]
    };
    manifest
        .entries_under(prefix)
        .filter_map(|entry| {
            let rest = entry.path.get(prefix.len()..)?;
            let (table, name) = match rest {
                [table, name] => (table, name),
                [table, name, key] if key == LEVEL_KEY => (table, name),
                _ => return None,
            };
            let level = entry.value.as_text()?;
            Some(Lint {
                table: table.clone(),
                name: name.clone(),
                level: level.to_owned(),
            })
        })
        .collect()
}

/// The key of the level of a lint written as a table.
const LEVEL_KEY: &str = "level";

/// Whether a manifest takes the lints of its workspace: `lints.workspace = true`, in any form.
fn inherits_lints(manifest: &Document) -> bool {
    manifest.value(&["lints", "workspace"]) == Some(&Value::Boolean(true))
}

/// Whether a manifest declares a package: one that has no package is the root of a workspace
/// only, whose own lints are those it gives its members.
fn has_package(manifest: &Document) -> bool {
    manifest.holds(&["package"])
}

/// The lints the project in `folder`, whose manifest is `manifest`, compiles with: those its
/// workspace declares when it takes them (the nearest manifest above it, under `root`, that
/// holds a `[workspace]` table), those it declares for its members when it is only the root of
/// a workspace, its own otherwise.
fn declared_lints(root: &Path, folder: &Path, manifest: &Document) -> Result<Vec<Lint>> {
    if !has_package(manifest) {
        return Ok(lints_of(manifest, true));
    }
    if !inherits_lints(manifest) {
        return Ok(lints_of(manifest, false));
    }
    for above in folder.ancestors().skip(1) {
        if !above.starts_with(root) || above == root {
            break;
        }
        let candidate = above.join(MANIFEST);
        if candidate.is_file() {
            let above_manifest = toml(&read(&candidate)?);
            if above_manifest.holds(&["workspace"]) {
                return Ok(lints_of(&above_manifest, true));
            }
        }
    }
    Ok(Vec::new())
}

/// What the lints of a project lack: the refusal of an unused dependency, and each lint of the
/// workspace it declares at a lower level, or not at all.
fn lint_refusals(project: &[Lint], workspace: &[Lint]) -> Vec<String> {
    let level_of = |table: &str, name: &str| {
        project
            .iter()
            .find(|lint| lint.table == table && lint.name == name)
            .map(|lint| lint.level.as_str())
    };
    let strictness = |level: &str| LEVELS.iter().position(|known| *known == level);
    let mut refusals = Vec::new();
    let (unused, deny) = UNUSED_DEPENDENCIES;
    if level_of("cargo", unused) != Some(deny) {
        refusals.push(format!(
            "{LINT_MISSING}: [lints.cargo] does not hold {unused} = \"{deny}\""
        ));
    }
    let weaker: Vec<String> = workspace
        .iter()
        .filter(|lint| COMPARED_TABLES.contains(&lint.table.as_str()))
        .filter(|lint| {
            let ours = level_of(&lint.table, &lint.name).and_then(strictness);
            ours.is_none_or(|ours| strictness(&lint.level).is_some_and(|theirs| ours < theirs))
        })
        .map(|lint| {
            format!(
                "{}.{} (the workspace: {})",
                lint.table, lint.name, lint.level
            )
        })
        .collect();
    if !weaker.is_empty() {
        refusals.push(format!("{LINT_WEAKER}: {}", weaker.join(", ")));
    }
    refusals
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TemporaryDirectory;

    /// The check of a project of `bench/` refuses a bench whose package is not named as its
    /// folder and whose sources do not write how the tool launches it, from its manifest and its
    /// sources, before anything is built; another project is not held to it.
    #[test]
    fn the_check_of_a_project_holds_a_bench_to_its_name_and_its_launch() -> Result<()> {
        let root = TemporaryDirectory::create("bench-check-name")?;
        root.write(
            "bench/tiny/Cargo.toml",
            &crate::test_support::package_manifest(
                "other",
                "[dependencies]\nbench-runner = { path = \"../shared\" }\n",
            ),
        )?;
        root.write("bench/tiny/src/main.rs", "fn main() {}\n")?;
        let Outcome::Failed(failed) = check_project(root.path(), Path::new("bench/tiny"), &[])?
        else {
            panic!("a bench named otherwise than its folder fails");
        };
        for kind in [NAME_DIFFERS, LAUNCH_DIFFERS] {
            assert!(
                failed.iter().any(|refusal| refusal.starts_with(kind)),
                "{kind}: {failed:?}"
            );
        }
        // Its launch written as the tool's, the bench is no longer refused for it.
        root.write(
            "bench/tiny/src/main.rs",
            &format!(
                "const LAUNCH: &str = \"{}\";\nfn main() {{\n    let _ = LAUNCH;\n}}\n",
                crate::bench_run::launch_text("tiny")
            ),
        )?;
        let tiny = root.path().join("bench/tiny");
        assert_eq!(launch_refusal(Path::new("bench/tiny"), &tiny), None);
        // Written in a comment only, with a launch without `--locked` in the code: refused.
        let unlocked = crate::bench_run::launch_text("tiny").replace(" --locked", "");
        root.write(
            "bench/tiny/src/main.rs",
            &format!(
                "//! Launched by `\"{}\"`.\nfn launch() -> &'static str {{\n    \"{unlocked}\"\n}}\n",
                crate::bench_run::launch_text("tiny")
            ),
        )?;
        assert!(launch_refusal(Path::new("bench/tiny"), &tiny).is_some());
        // The launch followed by more words: refused.
        root.write(
            "bench/tiny/src/main.rs",
            &format!(
                "fn launch() -> &'static str {{\n    \"{} --more\"\n}}\n",
                crate::bench_run::launch_text("tiny")
            ),
        )?;
        assert!(launch_refusal(Path::new("bench/tiny"), &tiny).is_some());
        let launch = crate::bench_run::launch_text("tiny");
        let refused_with = |code: &str| -> Result<bool> {
            root.write("bench/tiny/src/main.rs", code)?;
            Ok(launch_refusal(Path::new("bench/tiny"), &tiny).is_some())
        };
        // Written in a block comment, of the outer or the inner kind, or at the end of a line of
        // code, only: refused.
        for comment in [
            format!("/* \"{launch}\" */\nfn main() {{}}\n"),
            format!("/*! \"{launch}\" */\nfn main() {{}}\n"),
            format!("fn main() {{\n    let _ = 1; // \"{launch}\"\n}}\n"),
        ] {
            assert!(refused_with(&comment)?, "{comment}");
        }
        // Written in the body of a macro, as a bench that writes its commands from one does: taken;
        // a documentation in that body is not.
        assert!(!refused_with(&format!(
            "macro_rules! launch {{\n    () => {{\n        concat!(\"\", \"{launch}\")\n    }};\n}}\nfn main() {{}}\n"
        ))?);
        assert!(refused_with(&format!(
            "macro_rules! launch {{\n    () => {{\n        /// {launch}\n        fn f() {{}}\n    }};\n}}\nfn main() {{}}\n"
        ))?);
        // A source that does not read is a refusal of the project, not a failure of the check,
        // even beside one that writes the launch: every source is read before the verdict.
        root.write(
            "bench/tiny/src/main.rs",
            &format!("const LAUNCH: &str = \"{launch}\";\nfn main() {{}}\n"),
        )?;
        for broken in ["a_first.rs", "z_last.rs"] {
            fs::write(tiny.join("src").join(broken), [0xff_u8, 0xfe])
                .map_err(Error::io("write", tiny.join("src").join(broken)))?;
            assert!(
                launch_refusal(Path::new("bench/tiny"), &tiny)
                    .is_some_and(|refusal| refusal.starts_with("sources:")),
                "{broken}"
            );
            fs::remove_file(tiny.join("src").join(broken))
                .map_err(Error::io("remove", tiny.join("src").join(broken)))?;
        }
        // Nor does a source that does not read as Rust.
        root.write("bench/tiny/src/half.rs", "fn half( {")?;
        assert!(
            launch_refusal(Path::new("bench/tiny"), &tiny)
                .is_some_and(|refusal| refusal.starts_with("sources:"))
        );
        // A folder of the sources that does not list: refused too.
        let sealed = tiny.join("src").join("sealed");
        fs::remove_file(tiny.join("src/half.rs"))
            .map_err(Error::io("remove", tiny.join("src/half.rs")))?;
        fs::create_dir(&sealed).map_err(Error::io("create directory", &sealed))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&sealed, fs::Permissions::from_mode(0o000))
                .map_err(Error::io("seal", &sealed))?;
            let refused = launch_refusal(Path::new("bench/tiny"), &tiny);
            fs::set_permissions(&sealed, fs::Permissions::from_mode(0o755))
                .map_err(Error::io("open", &sealed))?;
            assert!(
                refused.is_some_and(|refusal| refusal.starts_with("sources:")),
                "a folder that does not list"
            );
        }
        // A library is not a bench: nothing asked of it.
        assert!(
            bench_refusals(
                Path::new("bench/shared-thing"),
                &root.path().join("bench/absent"),
                &toml("[package]\nname = \"x\"\n")
            )?
            .is_empty()
        );
        Ok(())
    }

    /// A bench whose package is not named as its folder is refused, by kind and both names; one
    /// whose package bears the name of its folder is not.
    #[test]
    fn a_bench_named_otherwise_than_its_folder_is_refused() {
        let project = Path::new("bench/prep-ecs");
        assert_eq!(name_refusal(project, Some("prep-ecs")), None);
        assert!(name_refusal(project, None).is_some());
        let refused = name_refusal(project, Some("prep-ecs-2"));
        assert!(
            refused
                .as_deref()
                .is_some_and(|refusal| refusal.starts_with(NAME_DIFFERS)
                    && refusal.contains("`prep-ecs-2`")
                    && refusal.contains("`prep-ecs`")),
            "{refused:?}"
        );
    }

    const WORKSPACE: &str = "[workspace]\nmembers = []\n\n[workspace.lints.rust]\n\
         unsafe_code = \"forbid\"\nmissing_docs = \"warn\"\n\n[workspace.lints.clippy]\n\
         all = { level = \"warn\", priority = -1 }\ndbg_macro = \"deny\"\n\n\
         [workspace.lints.cargo]\nunused_workspace_dependencies = \"allow\"\n";

    /// The lints of a project that holds those of the workspace.
    const FULL_LINTS: &str = "[lints.rust]\nunsafe_code = \"forbid\"\nmissing_docs = \"warn\"\n\n\
         [lints.clippy]\nall = { level = \"warn\", priority = -1 }\ndbg_macro = \"deny\"\n\n\
         [lints.cargo]\nunused_dependencies = \"deny\"\n";

    /// A project of `bench/` named `name`, with its own workspace, `tables` and `lints`.
    fn project(root: &TemporaryDirectory, name: &str, tables: &str, lints: &str) -> Result<()> {
        root.write(
            &format!("bench/{name}/Cargo.toml"),
            &format!(
                "[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\
                 publish = false\n\n[workspace]\n\n{tables}\n{lints}"
            ),
        )?;
        root.write(
            &format!("bench/{name}/src/main.rs"),
            "//! A project.\n\nfn main() {}\n",
        )
    }

    fn outcome_of(root: &TemporaryDirectory, name: &str) -> Result<Outcome> {
        let lints = lints_of(&toml(WORKSPACE), true);
        check_project(root.path(), Path::new(&format!("bench/{name}")), &lints)
    }

    #[test]
    fn reads_the_lints_of_a_manifest() {
        let lints = lints_of(&toml(WORKSPACE), true);
        assert_eq!(lints.len(), 5, "{lints:?}");
        assert!(lints.contains(&Lint {
            table: "clippy".to_owned(),
            name: "all".to_owned(),
            level: "warn".to_owned(),
        }));
        assert!(lints_of(&toml(WORKSPACE), false).is_empty());
        assert_eq!(lints_of(&toml(FULL_LINTS), false).len(), 5);
    }

    #[test]
    fn refuses_lints_missing_or_weaker() {
        let workspace = lints_of(&toml(WORKSPACE), true);
        assert!(lint_refusals(&lints_of(&toml(FULL_LINTS), false), &workspace).is_empty());
        // Stricter is accepted.
        let stricter = FULL_LINTS.replace("missing_docs = \"warn\"", "missing_docs = \"deny\"");
        assert!(lint_refusals(&lints_of(&toml(&stricter), false), &workspace).is_empty());
        let without_cargo = FULL_LINTS.replace("unused_dependencies = \"deny\"", "");
        let refusals = lint_refusals(&lints_of(&toml(&without_cargo), false), &workspace);
        assert!(
            refusals.len() == 1 && refusals[0].starts_with(LINT_MISSING),
            "{refusals:?}"
        );
        let weaker = FULL_LINTS
            .replace("unsafe_code = \"forbid\"", "unsafe_code = \"deny\"")
            .replace("dbg_macro = \"deny\"\n", "");
        let refusals = lint_refusals(&lints_of(&toml(&weaker), false), &workspace);
        assert!(
            refusals.len() == 1
                && refusals[0].starts_with(LINT_WEAKER)
                && refusals[0].contains("rust.unsafe_code")
                && refusals[0].contains("clippy.dbg_macro"),
            "{refusals:?}"
        );
    }

    #[test]
    fn a_member_takes_the_lints_of_its_workspace() -> Result<()> {
        let root = TemporaryDirectory::create("bench-inherited")?;
        let workspace_of_leaves = FULL_LINTS.replace("[lints.", "[workspace.lints.");
        root.write(
            "bench/w/Cargo.toml",
            &format!("[workspace]\nmembers = [\"leaf\"]\n\n{workspace_of_leaves}"),
        )?;
        let leaf = "[package]\nname = \"leaf\"\n\n[lints]\nworkspace = true\n";
        root.write("bench/w/leaf/Cargo.toml", leaf)?;
        let expected = lints_of(&toml(FULL_LINTS), false);
        // The member, by its workspace; the root of the workspace, by what it gives.
        let member = declared_lints(root.path(), &root.path().join("bench/w/leaf"), &toml(leaf))?;
        let virtual_root = declared_lints(
            root.path(),
            &root.path().join("bench/w"),
            &toml(&root.read("bench/w/Cargo.toml")?),
        )?;
        assert_eq!((&member, &virtual_root), (&expected, &expected));
        assert!(lint_refusals(&member, &lints_of(&toml(WORKSPACE), true)).is_empty());
        // A member whose workspace is not found under the root declares nothing.
        let alone = declared_lints(root.path(), &root.path().join("bench/x"), &toml(leaf))?;
        assert!(alone.is_empty());
        Ok(())
    }

    /// A member of a workspace of `bench/` is checked with it, its lints too: one that declares
    /// weaker lints than the workspace's fails its workspace.
    #[test]
    fn a_member_with_weaker_lints_fails_its_workspace() -> Result<()> {
        let root = TemporaryDirectory::create("bench-weak-member")?;
        let workspace_of_leaves = FULL_LINTS.replace("[lints.", "[workspace.lints.");
        root.write(
            "bench/w/Cargo.toml",
            &format!(
                "[workspace]\nresolver = \"3\"\nmembers = [\"good\", \"many/*\"]\n\n\
                 {workspace_of_leaves}"
            ),
        )?;
        let member = |name: &str, lints: &str| {
            format!(
                "[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\
                 publish = false\n\n{lints}"
            )
        };
        let inherits = "[lints]\nworkspace = true\n";
        let weaker = FULL_LINTS.replace("unsafe_code = \"forbid\"", "unsafe_code = \"allow\"");
        root.write("bench/w/good/Cargo.toml", &member("good", inherits))?;
        root.write("bench/w/many/weak/Cargo.toml", &member("weak", &weaker))?;
        for name in ["good", "many/weak"] {
            root.write(&format!("bench/w/{name}/src/lib.rs"), "//! A member.\n")?;
        }
        assert_eq!(
            member_folders(
                &root.path().join("bench/w"),
                &toml(&root.read("bench/w/Cargo.toml")?)
            )?,
            [
                root.path().join("bench/w/good"),
                root.path().join("bench/w/many/weak")
            ]
        );
        match outcome_of(&root, "w")? {
            Outcome::Failed(why) => {
                assert!(
                    why.iter().any(|w| w.starts_with(&format!(
                        "{}: {LINT_WEAKER}",
                        Path::new("many").join("weak").display()
                    )) && w.contains("rust.unsafe_code")),
                    "{why:?}"
                );
                assert!(!why.iter().any(|w| w.starts_with("good")), "{why:?}");
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
        Ok(())
    }

    #[test]
    fn a_project_without_its_lints_is_refused() -> Result<()> {
        let root = TemporaryDirectory::create("bench-lints")?;
        project(
            &root,
            "missing",
            "",
            "[lints.rust]\nunsafe_code = \"forbid\"\n",
        )?;
        match outcome_of(&root, "missing")? {
            Outcome::Failed(why) => {
                assert!(why.iter().any(|w| w.starts_with(LINT_MISSING)), "{why:?}");
                assert!(why.iter().any(|w| w.starts_with(LINT_WEAKER)), "{why:?}");
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
        Ok(())
    }

    #[test]
    fn a_project_without_its_link_is_not_verified() -> Result<()> {
        let root = TemporaryDirectory::create("bench-unlinked")?;
        // As the loops of prep-maths: the link, ignored by git, is no member of their
        // workspace.
        let tables = "exclude = [\"trillion3d-math\"]\n\n[dependencies]\n\
                      trillion3d-math = { path = \"trillion3d-math\" }\n";
        project(&root, "unlinked", tables, FULL_LINTS)?;
        assert_eq!(
            outcome_of(&root, "unlinked")?,
            Outcome::Unverified("no link to trillion3d-math".to_owned())
        );
        Ok(())
    }

    #[test]
    fn a_project_whose_dependencies_cannot_be_read_fails() -> Result<()> {
        let root = TemporaryDirectory::create("bench-unreadable")?;
        let tables = "[dependencies]\nelsewhere = { path = \"../nowhere\" }\n";
        project(&root, "unreadable", tables, FULL_LINTS)?;
        match outcome_of(&root, "unreadable")? {
            Outcome::Failed(why) => {
                assert!(
                    why.iter().any(|w| w.starts_with("dependencies:")),
                    "{why:?}"
                );
            }
            other => panic!("expected a failure, got {other:?}"),
        }
        Ok(())
    }

    /// A project whose manifest is not TOML fails, and says so (review of LT4, zone D).
    #[test]
    fn a_project_whose_manifest_is_not_toml_fails() -> Result<()> {
        let root = TemporaryDirectory::create("bench-not-toml")?;
        root.write("bench/broken/Cargo.toml", "[package\nname = \"broken\"\n")?;
        root.write(
            "bench/broken/src/main.rs",
            "//! A project.\n\nfn main() {}\n",
        )?;
        match outcome_of(&root, "broken")? {
            Outcome::Failed(why) => {
                assert!(
                    why.iter().any(|w| w.starts_with("manifest: not TOML")),
                    "{why:?}"
                );
            }
            other => panic!("expected a failure, got {other:?}"),
        }
        Ok(())
    }

    #[test]
    fn lists_the_projects_but_the_member_and_the_results() -> Result<()> {
        let root = TemporaryDirectory::create("bench-projects")?;
        for manifest in [
            "bench/one/Cargo.toml",
            "bench/one/inner/Cargo.toml",
            "bench/shared/Cargo.toml",
            "bench/resultats/x/Cargo.toml",
            "bench/one/target/debug/Cargo.toml",
            "bench/w/leaves/a/Cargo.toml",
            "bench/w/leaves/b/Cargo.toml",
            "bench/w/leaves/unlisted/Cargo.toml",
            "bench/w/leaves/many/x/Cargo.toml",
            "bench/w/leaves/a/deeper/Cargo.toml",
        ] {
            root.write(manifest, "")?;
        }
        // A workspace that lists its members, on several lines, one of them by a pattern.
        root.write(
            "bench/w/leaves/Cargo.toml",
            "[workspace]\nresolver = \"3\"\nmembers = [\n    \"a\", # the first\n    \"b\",\n    \
             \"many/*\",\n]\nexclude = [\"unlisted\"]\n",
        )?;
        // Its members are checked with it, not once more on their own; a folder it does not
        // list, and one whose nearest manifest above is a member, are projects of their own.
        assert_eq!(
            projects(root.path())?,
            [
                "bench/one",
                "bench/one/inner",
                "bench/w/leaves",
                "bench/w/leaves/a/deeper",
                "bench/w/leaves/unlisted",
            ]
            .map(PathBuf::from)
        );
        assert_eq!(
            workspace_members(&toml(
                "[package]\nmembers = [\"x\"]\n[workspace]\nmembers = [\"y\", \"z\"]\n"
            )),
            ["y", "z"]
        );
        let named = relative_to(root.path(), &root.path().join("bench/./one/inner/.."))?;
        assert_eq!(named, Path::new("bench/one"));
        assert!(relative_to(root.path(), Path::new("/elsewhere")).is_err());
        Ok(())
    }

    #[test]
    fn reports_what_each_project_gave() {
        let report = Report {
            verified: vec!["bench/a".to_owned()],
            unverified: vec![("bench/b".to_owned(), "no link".to_owned())],
            failed: vec![("bench/c".to_owned(), "tests".to_owned())],
        };
        assert!(matches!(
            report.outcome(),
            Err(Error::BenchProjectsFailed { failed }) if failed == ["bench/c (tests)"]
        ));
        assert!(Report::default().outcome().is_ok());
    }
}
