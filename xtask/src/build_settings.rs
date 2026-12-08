//! `dev.build_settings.check`: the tests of each crate that reads a numeric build setting,
//! played again with every one of its build settings at the least value it admits, then at the
//! most (docs/design/workspace.md, §15; docs/design/reglages.md §3.13). A build setting is
//! otherwise compiled at its default only, and the effect of another value seen by hand.
//!
//! The tool never knows the bounds: they are expressions of each crate. It gives the variable
//! of each setting one of the two words [`t3dd_base::BUILD_VALUE_LEAST`] and
//! [`t3dd_base::BUILD_VALUE_MOST`], which the reader of `t3dd_base` resolves to the bound at
//! compile time. Unless the range of a setting is one value, one of the two differs from its
//! default.
//!
//! The crates and their variables are read from the declarations, never written here: each
//! call of `build_setting!` that the check of the hard-coded values lists, its crate the member
//! of the workspace whose folder holds its file, and every member whose code compiles that file
//! as one of its own, by a `#[path]` on a module or an `include!` (docs/design/workspace.md,
//! amendment 22 point 3): such a member compiles the setting too, read from the same variable,
//! so its tests are played with the same variables. A crate is tested with its own features
//! permitted on this system on (`cargo test --package` takes no feature of another member), in a
//! build directory of its own, so that the build of the workspace is not compiled again after
//! the check.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{BufRead, Write};
use std::num::NonZeroUsize;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use syn::ext::IdentExt;
use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{Attribute, Meta, Token};

use crate::crate_graph::manifest::{MemberFolders, Package};
use crate::error::{Error, Result};
use crate::features::features_argument;
use crate::hardcoded::ListedBuildSetting;
use crate::process::{self, say};

/// The two bounds every build setting of a crate is set to in turn, as the words its variable
/// takes.
pub const BOUNDS: &[&str] = &[t3dd_base::BUILD_VALUE_LEAST, t3dd_base::BUILD_VALUE_MOST];

/// Where the builds of the check go, under the root of the repository.
pub const BUILD_SETTINGS_TARGET: &str = "target/build-settings";

/// What starts the line the test harness writes for a test.
const TEST_LINE_OPENING: &str = "test ";

/// What ends the line the test harness writes for a test that failed.
const FAILED_TEST_END: &str = " ... FAILED";

/// Fixed (format): the attribute that gives a module the file of its code, `#[path = "…"]`.
const PATH_ATTRIBUTE: &str = "path";

/// Fixed (format): the macro that compiles a file in place, `include!("…")`.
const INCLUDE_MACRO: &str = "include";

/// Fixed (format): what opens an outer attribute, before its name.
const ATTRIBUTE_OPENING: &str = "#[";

/// Fixed (format): the call of the macro that compiles a file in place, as its text starts.
const INCLUDE_CALL: &str = "include!";

/// Fixed (format): the attribute that gives another attribute under a condition,
/// `#[cfg_attr(<condition>, …)]`.
const CONDITIONAL_ATTRIBUTE: &str = "cfg_attr";

/// Fixed (format): the folders of a package where Cargo looks for its code.
const CODE_FOLDERS: &[&str] = &["src", "tests", "benches", "examples"];

/// Fixed (format): the build script of a package, beside its manifest.
const BUILD_SCRIPT: &str = "build.rs";

/// Fixed (format): the folder of the code of the library and of the programs of a package.
const SOURCE_FOLDER: &str = "src";

/// Fixed (format): the roots of the library and of the main program of a package, in `src`.
const CODE_ROOTS: &[&str] = &["lib.rs", "main.rs"];

/// Fixed (format): the root of a program held in a folder of its own.
const PROGRAM_ROOT: &str = "main.rs";

/// Fixed (format): the file of a module whose submodules lie beside it.
const MODULE_FOLDER_FILE: &str = "mod.rs";

/// Fixed (format): the folders of a package, below its own folder, whose every file of Rust
/// directly in them is the root of a crate, its modules in that folder.
const ROOTS_FOLDERS: &[&[&str]] = &[&["src", "bin"], &["tests"], &["benches"], &["examples"]];

/// A crate that reads numeric build settings, and the variables of the build that give them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reader {
    /// The package.
    pub package: String,
    /// The variables of its build settings, sorted, each once.
    pub variables: Vec<String>,
}

/// What the tests of a crate gave with its build settings at one bound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundRun {
    /// The bound, as the word its variables were given.
    pub bound: &'static str,
    /// Whether its tests built and passed.
    pub passed: bool,
    /// The tests that failed, as the test harness names them.
    pub failed_tests: Vec<String>,
}

/// What the tests of a crate gave at each bound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrateRuns {
    /// The crate and its variables.
    pub reader: Reader,
    /// One run per bound, in the order of [`BOUNDS`].
    pub runs: Vec<BoundRun>,
}

impl CrateRuns {
    /// Whether every run passed.
    pub fn passed(&self) -> bool {
        self.runs.iter().all(|run| run.passed)
    }
}

/// A file that a member compiles as one of its own: its code names it by a `#[path]` on a module
/// or by an `include!`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BorrowedFile {
    /// The member whose code names the file.
    pub package: String,
    /// The file, relative to the root, its parts separated by `/`.
    pub file: String,
}

/// The crates of `members`, in the repository at `root`, that declare the build settings
/// `listed` or compile a file that declares one as one of their own (`borrowed`), by name, each
/// with its variables. A setting whose file lies in no member is refused: it would never be
/// checked.
pub fn readers(
    root: &Path,
    members: &[Package],
    listed: &[ListedBuildSetting],
    borrowed: &[BorrowedFile],
) -> Result<Vec<Reader>> {
    let folders = MemberFolders::of(root, members);
    let mut variables: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for declared in listed {
        let package = folders
            .member_of(Path::new(&declared.file))
            .ok_or_else(|| Error::Failed {
                message: format!(
                    "the build setting `{}` is declared in `{}`, outside every member of the \
                     workspace: no test of a crate would read it",
                    declared.setting.key, declared.file
                ),
            })?;
        variables
            .entry(package)
            .or_default()
            .push(declared.setting.variable.clone());
        for borrower in borrowed
            .iter()
            .filter(|borrower| borrower.file == declared.file)
        {
            variables
                .entry(&borrower.package)
                .or_default()
                .push(declared.setting.variable.clone());
        }
    }
    Ok(variables
        .into_iter()
        .map(|(package, mut variables)| {
            variables.sort();
            variables.dedup();
            Reader {
                package: package.to_owned(),
                variables,
            }
        })
        .collect())
}

/// The files among those of `listed` that a member of `members`, in the repository at `root`,
/// compiles as one of its own, by that member: each file of Rust where Cargo looks for the code
/// of a member (its folders `src`, `tests`, `benches` and `examples`, and its `build.rs`; a member
/// inside another read as itself) whose code names one by a `#[path]` on a module, written
/// plainly or under `cfg_attr`, or by an `include!` of a literal path. The files are read on one
/// thread per core. Only a file whose text holds such an attribute or such a call is parsed; one
/// that is not UTF-8 or not Rust compiles nothing and is passed over, as the files of a corpus of
/// tests are. An `include!` of anything but a literal path is refused, its file named: the
/// check could not say what it compiles.
pub fn borrowed_files(
    root: &Path,
    members: &[Package],
    listed: &[ListedBuildSetting],
) -> Result<Vec<BorrowedFile>> {
    let declaring: HashSet<&str> = listed
        .iter()
        .map(|declared| declared.file.as_str())
        .collect();
    if declaring.is_empty() {
        return Ok(Vec::new());
    }
    let member_folders: HashSet<&Path> = members
        .iter()
        .filter_map(|member| member.manifest.parent())
        .collect();
    let mut files: Vec<(&Package, &Path, PathBuf)> = Vec::new();
    for member in members {
        let Some(folder) = member.manifest.parent() else {
            continue;
        };
        for code in CODE_FOLDERS {
            let place = folder.join(code);
            if place.is_dir() {
                let found = crate::math_api::rust_files_except(&place, &|_, path| {
                    member_folders.contains(path)
                })?;
                files.extend(found.into_iter().map(|file| (member, folder, file)));
            }
        }
        let script = folder.join(BUILD_SCRIPT);
        if script.is_file() {
            files.push((member, folder, script));
        }
    }
    let named = in_parallel(&files, &|(_, folder, file)| named_files(file, folder))?;
    let mut borrowed = Vec::new();
    for ((member, _, _), targets) in files.iter().zip(named) {
        borrowed.extend(
            targets
                .iter()
                .filter_map(|target| shown(root, target))
                .filter(|shown| declaring.contains(shown.as_str()))
                .map(|file| BorrowedFile {
                    package: member.name.clone(),
                    file,
                }),
        );
    }
    Ok(borrowed)
}

/// `read` of each of `items`, in their order, on one thread per core at most; the first error
/// met stops the others.
fn in_parallel<T: Sync, U: Send>(
    items: &[T],
    read: &(dyn Fn(&T) -> Result<U> + Sync),
) -> Result<Vec<U>> {
    let cores = std::thread::available_parallelism().map_or(1, NonZeroUsize::get);
    let workers = cores.min(items.len());
    let next = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let finished: Vec<Result<Vec<(usize, U)>>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    while !stop.load(Ordering::Relaxed) {
                        let at = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(at) else {
                            break;
                        };
                        match read(item) {
                            Ok(one) => done.push((at, one)),
                            Err(error) => {
                                stop.store(true, Ordering::Relaxed);
                                return Err(error);
                            }
                        }
                    }
                    Ok(done)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| {
                handle.join().unwrap_or_else(|_| {
                    Err(Error::Failed {
                        message: "a thread of the check stopped on a defect of the tool".to_owned(),
                    })
                })
            })
            .collect()
    });
    let mut placed: Vec<(usize, U)> = Vec::with_capacity(items.len());
    for outcome in finished {
        placed.extend(outcome?);
    }
    placed.sort_unstable_by_key(|(at, _)| *at);
    Ok(placed.into_iter().map(|(_, one)| one).collect())
}

/// The files the code of `file`, in the member whose folder is `member`, names as code; none when
/// it is not UTF-8, not Rust, or names none in its text.
fn named_files(file: &Path, member: &Path) -> Result<Vec<PathBuf>> {
    let bytes = fs::read(file).map_err(Error::io("read", file))?;
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return Ok(Vec::new());
    };
    if !may_name_a_file(text) {
        return Ok(Vec::new());
    }
    let Ok(parsed) = syn::parse_file(text) else {
        return Ok(Vec::new());
    };
    let mut named = NamedFiles::of(file, member);
    named.visit_file(&parsed);
    match named.refused.first() {
        Some(refused) => Err(Error::Failed {
            message: format!(
                "`{}` calls `include!` with `{refused}`, not a literal path: the check of the \
                 build settings cannot say which file it compiles",
                file.display()
            ),
        }),
        None => Ok(named.files),
    }
}

/// Whether `text` may name a file of code: an attribute in it opens on `path` or `cfg_attr`, or
/// it calls `include!`. Cheap, so that only such a file is parsed.
fn may_name_a_file(text: &str) -> bool {
    text.contains(INCLUDE_CALL)
        || text.match_indices(ATTRIBUTE_OPENING).any(|(at, opening)| {
            let rest = text[at + opening.len()..].trim_start();
            rest.starts_with(PATH_ATTRIBUTE) || rest.starts_with(CONDITIONAL_ATTRIBUTE)
        })
}

/// The file `target`, relative to `root`, its parts separated by `/`, its `.` and `..` read
/// without the file system; none when it lies outside.
fn shown(root: &Path, target: &Path) -> Option<String> {
    let mut normal = PathBuf::new();
    for component in target.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normal.pop();
            }
            other => normal.push(other),
        }
    }
    let parts: Vec<String> = normal
        .strip_prefix(root)
        .ok()?
        .components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect();
    Some(parts.join("/"))
}

/// Whether the modules of `file`, in the member whose folder is `member`, hold their files in
/// its own folder, as a `mod.rs` does: a `mod.rs`; the root of a crate, which is the `lib.rs`
/// or the `main.rs` of `src`, the `build.rs` of the member, a file directly in `src/bin`,
/// `tests`, `benches` or `examples`, or the `main.rs` of a folder directly in one of them.
fn holds_its_modules_beside_it(file: &Path, member: &Path) -> bool {
    let Some(name) = file.file_name() else {
        return false;
    };
    let Some(folder) = file.parent() else {
        return false;
    };
    let roots: Vec<PathBuf> = ROOTS_FOLDERS
        .iter()
        .map(|parts| {
            parts
                .iter()
                .fold(member.to_path_buf(), |at, part| at.join(part))
        })
        .collect();
    let in_a_root = |place: &Path| roots.iter().any(|root| root == place);
    name == MODULE_FOLDER_FILE
        || in_a_root(folder)
        || (name == PROGRAM_ROOT && folder.parent().is_some_and(in_a_root))
        || (CODE_ROOTS.iter().any(|held| name == *held) && folder == member.join(SOURCE_FOLDER))
        || (name == BUILD_SCRIPT && folder == member)
}

/// The path that `#[path = "…"]` among `attrs` gives, written plainly or under
/// `#[cfg_attr(<condition>, …)]`, at any depth.
fn path_of(attrs: &[Attribute]) -> Option<String> {
    attrs.iter().find_map(|attr| path_in(&attr.meta))
}

/// The path that the attribute `meta` gives, plainly or under `cfg_attr`.
fn path_in(meta: &Meta) -> Option<String> {
    match meta {
        Meta::NameValue(pair) if pair.path.is_ident(PATH_ATTRIBUTE) => {
            crate::hardcoded::reader::text_of(&pair.value)
        }
        Meta::List(list) if list.path.is_ident(CONDITIONAL_ATTRIBUTE) => list
            .parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
            .ok()?
            .iter()
            .skip(1)
            .find_map(path_in),
        _ => None,
    }
}

/// The files the code of one file names as code: the target of each `#[path]` on a module and of
/// each `include!` of a literal path.
struct NamedFiles {
    /// The folder of the file, where an `include!`, and a `#[path]` outside any inline module,
    /// start from.
    folder: PathBuf,
    /// The folder its modules hold their files in: its own folder for a `mod.rs` or the root of
    /// a crate, else the folder named after it.
    modules_folder: PathBuf,
    /// The folders the inline modules around the item add, by their names or their `#[path]`.
    within: Vec<String>,
    /// The files named.
    files: Vec<PathBuf>,
    /// What each `include!` that is not a literal path gives, as written.
    refused: Vec<String>,
}

impl NamedFiles {
    /// What the code of `file`, in the member whose folder is `member`, names, nothing read yet.
    fn of(file: &Path, member: &Path) -> Self {
        let folder = file.parent().map(Path::to_path_buf).unwrap_or_default();
        let modules_folder = match file.file_stem() {
            Some(stem) if !holds_its_modules_beside_it(file, member) => folder.join(stem),
            _ => folder.clone(),
        };
        Self {
            folder,
            modules_folder,
            within: Vec::new(),
            files: Vec::new(),
            refused: Vec::new(),
        }
    }
}

impl<'ast> Visit<'ast> for NamedFiles {
    fn visit_item_mod(&mut self, module: &'ast syn::ItemMod) {
        let path = path_of(&module.attrs);
        if module.content.is_none() {
            if let Some(path) = path {
                // Outside any inline module, the path starts from the folder of the file;
                // inside, from the folder its modules hold their files in, then theirs.
                let start = if self.within.is_empty() {
                    self.folder.clone()
                } else {
                    self.within
                        .iter()
                        .fold(self.modules_folder.clone(), |folder, part| {
                            folder.join(part)
                        })
                };
                self.files.push(start.join(path));
            }
            return;
        }
        self.within
            .push(path.unwrap_or_else(|| module.ident.unraw().to_string()));
        visit::visit_item_mod(self, module);
        self.within.pop();
    }

    fn visit_macro(&mut self, called: &'ast syn::Macro) {
        if crate::hardcoded::reader::last_name(&called.path).as_deref() == Some(INCLUDE_MACRO) {
            match called.parse_body::<syn::LitStr>() {
                Ok(path) => self.files.push(self.folder.join(path.value())),
                Err(_) => self.refused.push(called.tokens.to_string()),
            }
        }
        visit::visit_macro(self, called);
    }
}

/// The command that runs the tests of `reader`, in the repository at `root`, with the
/// `features` given and each of its variables set to `bound`: every test, past a failure,
/// against the lock file, in [`BUILD_SETTINGS_TARGET`].
pub fn test_command(root: &Path, reader: &Reader, bound: &str, features: &[String]) -> Command {
    let mut command = process::cargo();
    command
        .current_dir(root)
        .args(["test", "--locked", "--no-fail-fast", "--package"])
        .arg(&reader.package)
        .arg("--target-dir")
        .arg(root.join(BUILD_SETTINGS_TARGET));
    let argument = features_argument(features);
    if !argument.is_empty() {
        command.arg(argument);
    }
    for variable in &reader.variables {
        command.env(variable, bound);
    }
    command
}

/// Runs the tests of each of `readers`, in the repository at `root`, at each bound of
/// [`BOUNDS`] in turn, with the features `features_of` gives its package. What Cargo and the
/// tests say goes to `progress` as it comes, each run announced before it starts and said once
/// it ends.
pub fn check(
    root: &Path,
    readers: &[Reader],
    features_of: &dyn Fn(&str) -> Vec<String>,
    progress: &mut dyn Write,
) -> Result<Vec<CrateRuns>> {
    let mut checked = Vec::with_capacity(readers.len());
    for reader in readers {
        let features = features_of(&reader.package);
        let mut runs = Vec::with_capacity(BOUNDS.len());
        for &bound in BOUNDS {
            say(
                progress,
                &format!(
                    "-- {} with {} at `{bound}`",
                    reader.package,
                    reader.variables.join(", ")
                ),
            )?;
            let run = run_tests(
                &mut test_command(root, reader, bound, &features),
                bound,
                progress,
            )?;
            say(progress, &Said(&reader.package, &run).to_string())?;
            runs.push(run);
        }
        checked.push(CrateRuns {
            reader: reader.clone(),
            runs,
        });
    }
    Ok(checked)
}

/// The failure of the check: each crate whose tests failed at a bound, with the tests that
/// failed; nothing when every run passed.
pub fn outcome(checked: &[CrateRuns]) -> Result<()> {
    let failed: Vec<String> = checked
        .iter()
        .flat_map(|crate_runs| {
            crate_runs
                .runs
                .iter()
                .filter(|run| !run.passed)
                .map(|run| Said(&crate_runs.reader.package, run).to_string())
        })
        .collect();
    if failed.is_empty() {
        return Ok(());
    }
    Err(Error::Failed {
        message: format!(
            "the tests of a crate failed with its build settings at a bound: {}",
            failed.join("; ")
        ),
    })
}

/// A run said in words: the crate, the bound, and what failed.
struct Said<'a>(&'a str, &'a BoundRun);

impl std::fmt::Display for Said<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self(package, run) = self;
        write!(formatter, "{package} at `{}`: ", run.bound)?;
        if run.passed {
            formatter.write_str("passed")
        } else if run.failed_tests.is_empty() {
            formatter.write_str(
                "FAILED, no test named: the build failed or a test program stopped, as Cargo says \
                 above",
            )
        } else {
            write!(formatter, "FAILED: {}", run.failed_tests.join(", "))
        }
    }
}

/// Runs `command` to its end, what it writes on its standard output passed on to `echo` line by
/// line as it comes, and read for the tests that failed; its error stream is the tool's. When
/// the output cannot be read, Cargo is stopped and waited for before the error
/// ([`process::run_reading`]).
fn run_tests(command: &mut Command, bound: &'static str, echo: &mut dyn Write) -> Result<BoundRun> {
    let mut failed_tests = Vec::new();
    let ((), status) = process::run_reading(command, |output| {
        read_tests(output, &mut failed_tests, echo)
    })?;
    Ok(BoundRun {
        bound,
        passed: status.success(),
        failed_tests,
    })
}

/// Reads the lines of `output`, each passed on to `echo`, and adds to `failed` each test the
/// harness says failed, by its name.
fn read_tests(output: impl BufRead, failed: &mut Vec<String>, echo: &mut dyn Write) -> Result<()> {
    for line in output.split(b'\n') {
        let line = line.map_err(Error::io("read", "the output of cargo test"))?;
        let line = String::from_utf8_lossy(&line);
        say(echo, &line)?;
        if let Some(name) = failed_test(&line) {
            failed.push(name.to_owned());
        }
    }
    Ok(())
}

/// The name of the test a line of the harness says failed: `test <name> ... FAILED`.
fn failed_test(line: &str) -> Option<&str> {
    line.trim_end()
        .strip_prefix(TEST_LINE_OPENING)?
        .strip_suffix(FAILED_TEST_END)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardcoded::BuildSettingRead;

    /// The build setting `key` of the variable `variable`, declared in `file`.
    fn declared(file: &str, key: &str, variable: &str) -> ListedBuildSetting {
        ListedBuildSetting {
            file: file.to_owned(),
            setting: BuildSettingRead {
                key: key.to_owned(),
                variable: variable.to_owned(),
                line: 1,
            },
        }
    }

    /// Each crate is the member whose folder holds the file, the deepest one when a member
    /// lies inside another; its variables sorted, each once, the crates by name.
    #[test]
    fn the_crates_and_their_variables_are_read_from_the_declarations() -> Result<()> {
        let root = Path::new("/repository");
        let members = [
            Package::member_of_test(root, "crates/t3dd_scene", "t3dd_scene"),
            Package::member_of_test(root, "crates/t3dd_reflect", "t3dd_reflect"),
            Package::member_of_test(root, "crates/t3dd_reflect/inner", "inner"),
            Package::member_of_test(root, "crates/t3dd_none", "t3dd_none"),
        ];
        let listed = [
            declared("crates/t3dd_scene/src/a.rs", "scene.a.b", "T3DD_SCENE_A_B"),
            declared(
                "crates/t3dd_reflect/src/p.rs",
                "reflect.p.z",
                "T3DD_REFLECT_P_Z",
            ),
            declared(
                "crates/t3dd_reflect/src/q.rs",
                "reflect.p.a",
                "T3DD_REFLECT_P_A",
            ),
            declared(
                "crates/t3dd_reflect/src/q.rs",
                "reflect.p.a",
                "T3DD_REFLECT_P_A",
            ),
            declared(
                "crates/t3dd_reflect/inner/src/lib.rs",
                "inner.a.b",
                "T3DD_INNER_A_B",
            ),
        ];
        let found = readers(root, &members, &listed, &[])?;
        let reader = |package: &str, variables: &[&str]| Reader {
            package: package.to_owned(),
            variables: variables
                .iter()
                .map(|&variable| variable.to_owned())
                .collect(),
        };
        assert_eq!(
            found,
            [
                reader("inner", &["T3DD_INNER_A_B"]),
                reader("t3dd_reflect", &["T3DD_REFLECT_P_A", "T3DD_REFLECT_P_Z"]),
                reader("t3dd_scene", &["T3DD_SCENE_A_B"]),
            ]
        );
        assert!(readers(root, &members, &[], &[])?.is_empty());
        Ok(())
    }

    /// A declaration in no member is refused, its key and its file named.
    #[test]
    fn a_setting_outside_every_member_is_refused() {
        let root = Path::new("/repository");
        let members = [Package::member_of_test(
            root,
            "crates/t3dd_scene",
            "t3dd_scene",
        )];
        let listed = [declared(
            "tools/loose/src/a.rs",
            "loose.a.b",
            "T3DD_LOOSE_A_B",
        )];
        let refused = readers(root, &members, &listed, &[]).map_err(|error| error.to_string());
        assert!(
            refused
                .as_ref()
                .is_err_and(|message| message.contains("`loose.a.b`")
                    && message.contains("`tools/loose/src/a.rs`")),
            "{refused:?}"
        );
    }

    /// A member that compiles the file of a declaration as one of its own reads its variables
    /// too, with its own, each once; a file borrowed that declares nothing adds nothing.
    #[test]
    fn a_crate_that_compiles_the_file_of_another_reads_its_variables() -> Result<()> {
        let root = Path::new("/repository");
        let members = [
            Package::member_of_test(root, "crates/t3dd_reflect", "t3dd_reflect"),
            Package::member_of_test(root, "crates/t3dd_macros", "t3dd_macros"),
        ];
        let listed = [
            declared(
                "crates/t3dd_reflect/src/tables.rs",
                "reflect.p.a",
                "T3DD_REFLECT_P_A",
            ),
            declared(
                "crates/t3dd_macros/src/lib.rs",
                "macros.p.b",
                "T3DD_MACROS_P_B",
            ),
        ];
        let borrowed = |file: &str| BorrowedFile {
            package: "t3dd_macros".to_owned(),
            file: file.to_owned(),
        };
        let found = readers(
            root,
            &members,
            &listed,
            &[
                borrowed("crates/t3dd_reflect/src/tables.rs"),
                borrowed("crates/t3dd_reflect/src/tables.rs"),
                borrowed("crates/t3dd_reflect/src/other.rs"),
            ],
        )?;
        let variables: Vec<(&str, Vec<&str>)> = found
            .iter()
            .map(|reader| {
                (
                    reader.package.as_str(),
                    reader.variables.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(
            variables,
            [
                ("t3dd_macros", vec!["T3DD_MACROS_P_B", "T3DD_REFLECT_P_A"]),
                ("t3dd_reflect", vec!["T3DD_REFLECT_P_A"]),
            ]
        );
        Ok(())
    }

    /// The files a member compiles as its own are found by a `#[path]` on a module, plain or
    /// under `cfg_attr`, at the top of a file or inside an inline module (a raw name read without
    /// its `r#`), and by an `include!`, its path written with or without `std::`; a file named
    /// that declares nothing, a member inside another read as itself, a folder where Cargo looks
    /// for no code, and a file that is not UTF-8 or not Rust are passed over.
    #[test]
    fn the_files_a_crate_compiles_as_its_own_are_found() -> Result<()> {
        let directory = crate::test_support::TemporaryDirectory::create("borrowed")?;
        let root = directory.path();
        let members = [
            Package::member_of_test(root, "crates/owner", "owner"),
            Package::member_of_test(root, "crates/borrower", "borrower"),
            Package::member_of_test(root, "crates/borrower/inner", "inner"),
        ];
        for name in [
            "tables", "deep", "kept", "plain", "chosen", "script", "tool",
        ] {
            directory.write(
                &format!("crates/owner/src/{name}.rs"),
                "pub const A: u32 = 1;\n",
            )?;
        }
        directory.write(
            "crates/borrower/src/lib.rs",
            "#[path = \"../../owner/src/tables.rs\"]\nmod tables;\n\
             #[path = \"../../owner/src/plain.rs\"]\nmod plain;\nmod nested;\n\
             #[cfg_attr(unix, path = \"../../owner/src/chosen.rs\")]\nmod chosen;\n",
        )?;
        // Inside an inline module of a file that is not a `mod.rs`, the path starts from the
        // folder named after the file, then the folder of the inline module, its raw name
        // without `r#`.
        directory.write(
            "crates/borrower/src/nested.rs",
            "mod r#type {\n    #[path = \"../../../../owner/src/deep.rs\"]\n    mod deep;\n}\n",
        )?;
        // A file directly in `src/bin` is the root of a program: its modules lie beside it.
        directory.write(
            "crates/borrower/src/bin/tool.rs",
            "mod inside {\n    #[path = \"../../../../owner/src/tool.rs\"]\n    mod tool;\n}\n",
        )?;
        directory.write(
            "crates/borrower/tests/kept.rs",
            "std::include!(\"../../owner/src/kept.rs\");\n",
        )?;
        directory.write(
            "crates/borrower/build.rs",
            "include!(\"../owner/src/script.rs\");\n",
        )?;
        // Read as `inner`, never as `borrower`.
        directory.write(
            "crates/borrower/inner/src/lib.rs",
            "include!(\"../../../owner/src/tables.rs\");\n",
        )?;
        // Where Cargo looks for no code, not UTF-8, not Rust: passed over.
        directory.write(
            "crates/borrower/target/debug/build/lib.rs",
            "include!(\"../../../../owner/src/tables.rs\");\n",
        )?;
        directory.write(
            "crates/borrower/tests/corpus/broken.rs",
            "include!(\"../../../owner/src/deep.rs\"); fn (\n",
        )?;
        let not_utf8 = root.join("crates/borrower/tests/latin.rs");
        fs::write(
            &not_utf8,
            b"include!(\"../../owner/src/deep.rs\"); // \xe9\n",
        )
        .map_err(Error::io("write", &not_utf8))?;
        let listed: Vec<ListedBuildSetting> =
            ["tables", "deep", "kept", "chosen", "script", "tool"]
                .into_iter()
                .map(|name| {
                    declared(
                        &format!("crates/owner/src/{name}.rs"),
                        "owner.a.a",
                        "T3DD_OWNER_A_A",
                    )
                })
                .collect();
        let mut found = borrowed_files(root, &members, &listed)?;
        found.sort_by(|one, other| (&one.package, &one.file).cmp(&(&other.package, &other.file)));
        let found: Vec<(&str, &str)> = found
            .iter()
            .map(|borrowed| (borrowed.package.as_str(), borrowed.file.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                ("borrower", "crates/owner/src/chosen.rs"),
                ("borrower", "crates/owner/src/deep.rs"),
                ("borrower", "crates/owner/src/kept.rs"),
                ("borrower", "crates/owner/src/script.rs"),
                ("borrower", "crates/owner/src/tables.rs"),
                ("borrower", "crates/owner/src/tool.rs"),
                ("inner", "crates/owner/src/tables.rs"),
            ]
        );
        assert!(borrowed_files(root, &members, &[])?.is_empty());
        Ok(())
    }

    /// An `include!` of anything but a literal path is refused, its file and what it gives
    /// named: the check could not say which file it compiles.
    #[test]
    fn an_include_of_no_literal_path_is_refused() -> Result<()> {
        let directory = crate::test_support::TemporaryDirectory::create("borrowed-refused")?;
        let root = directory.path();
        let members = [Package::member_of_test(root, "crates/borrower", "borrower")];
        directory.write(
            "crates/borrower/src/lib.rs",
            "include!(concat!(env!(\"OUT_DIR\"), \"/made.rs\"));\n",
        )?;
        let listed = [declared(
            "crates/owner/src/a.rs",
            "owner.a.a",
            "T3DD_OWNER_A_A",
        )];
        let refused = borrowed_files(root, &members, &listed).map_err(|error| error.to_string());
        assert!(
            refused
                .as_ref()
                .is_err_and(|message| message.contains("lib.rs")
                    && message.contains("concat !")
                    && message.contains("not a literal path")),
            "{refused:?}"
        );
        Ok(())
    }

    /// The workspace itself: the crate of the macros of the reflection compiles the file of the
    /// tables of the patterns, which declares a build setting, as one of its own; the setting is
    /// read from its declaration.
    #[test]
    fn the_macros_of_the_reflection_read_the_build_setting_of_its_patterns() -> Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .ok_or_else(|| Error::Failed {
                message: "the tool lies in no repository".to_owned(),
            })?;
        let (_, members) = crate::crate_graph::manifest::read_workspace(root)?;
        let tables = "crates/t3dd_reflect/src/pattern_tables.rs";
        let declared = crate::hardcoded::check(
            root,
            &crate::hardcoded::Options {
                paths: vec![tables.to_owned()],
                allowed_literals: Vec::new(),
                bounds: false,
                threads: 1,
            },
        )?
        .build_settings;
        assert!(!declared.is_empty(), "no build setting in `{tables}`");
        let found = borrowed_files(root, &members, &declared)?;
        assert!(
            found.iter().any(
                |borrowed| borrowed.package == "t3dd_reflect_macros" && borrowed.file == tables
            ),
            "{found:?}"
        );
        let readers = readers(root, &members, &declared, &found)?;
        let macros = readers
            .iter()
            .find(|reader| reader.package == "t3dd_reflect_macros");
        assert!(
            macros.is_some_and(|reader| declared
                .iter()
                .all(|one| reader.variables.contains(&one.setting.variable))),
            "{readers:?}"
        );
        Ok(())
    }

    /// The command tests the package alone, past a failure, in its own build directory, with
    /// the features of the package, every variable of the package set to the bound.
    #[test]
    fn the_tests_run_with_every_variable_at_the_bound() {
        let root = Path::new("/repository");
        let reader = Reader {
            package: "t3dd_reflect".to_owned(),
            variables: vec!["T3DD_A_B".to_owned(), "T3DD_C_D".to_owned()],
        };
        let command = test_command(
            root,
            &reader,
            t3dd_base::BUILD_VALUE_MOST,
            &["t3dd_reflect/fast".to_owned()],
        );
        let arguments: Vec<String> = command
            .get_args()
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            arguments,
            [
                "test",
                "--locked",
                "--no-fail-fast",
                "--package",
                "t3dd_reflect",
                "--target-dir",
                "/repository/target/build-settings",
                "--features=t3dd_reflect/fast",
            ]
        );
        let variables: Vec<(String, Option<String>)> = command
            .get_envs()
            .map(|(name, value)| {
                (
                    name.to_string_lossy().into_owned(),
                    value.map(|value| value.to_string_lossy().into_owned()),
                )
            })
            .collect();
        assert_eq!(
            variables,
            [
                ("T3DD_A_B".to_owned(), Some("most".to_owned())),
                ("T3DD_C_D".to_owned(), Some("most".to_owned())),
            ]
        );
        assert_eq!(BOUNDS, ["least", "most"]);
        let bare = test_command(root, &reader, t3dd_base::BUILD_VALUE_LEAST, &[]);
        assert!(
            bare.get_args()
                .all(|argument| !argument.to_string_lossy().starts_with("--features"))
        );
    }

    /// The tests the harness says failed are read, by their names, the unit tests and the
    /// examples of the documentation alike; every line is passed on.
    #[test]
    fn reads_the_tests_that_failed() -> Result<()> {
        let output = "\nrunning 3 tests\ntest a::passes ... ok\ntest a::fails ... FAILED\n\
                      test b::ignored ... ignored\n\nfailures:\n\n---- a::fails stdout ----\n\
                      test crates/x/src/lib.rs - item (line 12) ... FAILED\r\n\
                      test result: FAILED. 1 passed; 2 failed\n";
        let mut failed = Vec::new();
        let mut echoed = Vec::new();
        read_tests(output.as_bytes(), &mut failed, &mut echoed)?;
        assert_eq!(failed, ["a::fails", "crates/x/src/lib.rs - item (line 12)"]);
        assert_eq!(String::from_utf8_lossy(&echoed), output);
        Ok(())
    }

    /// A crate that failed at a bound is said with the bound and its tests; one that failed
    /// without a test failing is said not to have built; every run passing is no failure.
    #[test]
    fn the_failure_names_each_crate_its_bound_and_its_tests() {
        let run = |bound, passed, tests: &[&str]| BoundRun {
            bound,
            passed,
            failed_tests: tests.iter().map(|&test| test.to_owned()).collect(),
        };
        let crate_runs = |package: &str, runs| CrateRuns {
            reader: Reader {
                package: package.to_owned(),
                variables: Vec::new(),
            },
            runs,
        };
        let passing = crate_runs(
            "t3dd_a",
            vec![run("least", true, &[]), run("most", true, &[])],
        );
        assert!(passing.passed());
        assert!(outcome(std::slice::from_ref(&passing)).is_ok());
        let failing = [
            passing,
            crate_runs(
                "t3dd_b",
                vec![
                    run("least", false, &["x::y", "x::z"]),
                    run("most", false, &[]),
                ],
            ),
        ];
        assert!(!failing[1].passed());
        let said = outcome(&failing).map_err(|error| error.to_string());
        assert_eq!(
            said,
            Err(
                "the tests of a crate failed with its build settings at a bound: t3dd_b at \
                 `least`: FAILED: x::y, x::z; t3dd_b at `most`: FAILED, no test named: the \
                 build failed or a test program stopped, as Cargo says above"
                    .to_owned()
            )
        );
    }
}
