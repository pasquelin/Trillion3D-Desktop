//! `dev.hardcoded.check`: no value of behaviour written in the code of the engine, of the
//! tooling or of the benches (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md §3.15, docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md §15.4).
//!
//! Reads, with `syn`, every file of Rust under the paths of the setting `dev.hardcoded.paths`
//! (by default the code of the engine, of the tooling, of the examples and of the benches), but
//! the folders of `dev.hardcoded.excluded_paths` (the sixteen preparatory benches), the code of
//! tests left out, and refuses
//! every numeric literal in the position of an expression that the rule does not admit
//! ([`reader`]). Each refusal carries its file, its line, its column, the literal and its
//! reason, a stable identifier. A file that does not read as Rust fails the check: it is never
//! read as « nothing found ».
//!
//! The files are read in waves along the tree of the modules, each wave in parallel on the
//! threads of `dev.hardcoded.threads` (one per core of the machine by default), threads of the
//! standard library: the tool runs outside any frame.
//! A module of tests declared in another file (`#[cfg(test)] mod tests;`), or written inline
//! with a module in another file within it (`#[cfg(test)] mod tests { mod helpers; }`), leaves
//! that file out, and the folder of its own modules, never opened. Each file is read once, in
//! one pass.

pub mod checks;
pub(crate) mod module_files;
pub mod reader;
#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::num::NonZeroUsize;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use conformity_check::toml_document::Document;

use crate::error::{Error, Result};
use crate::math_api::{RUST_EXTENSION, SOURCE_FOLDER};
use crate::words::action;

use module_files::{DeclaredModule, ModulePlace, Modules, declared_in, module_places};
pub use reader::{BuildSettingRead, Refused, SettingConstant};

/// What stands for any text within one part of a path of `dev.hardcoded.paths`.
const WILDCARD: char = '*';

/// The setting of the paths read, as a refusal names it.
const PATHS_SETTING: &str = "dev.hardcoded.paths";

/// The setting of the folders left out, as a refusal names it.
const EXCLUDED_SETTING: &str = "dev.hardcoded.excluded_paths";

/// The file of a module whose own modules lie in its folder.
pub(crate) const MODULE_FILE: &str = "mod.rs";

/// The root of a library, in `src`.
const LIBRARY_ROOT: &str = "lib.rs";

/// The root of a program, in `src`.
const PROGRAM_ROOT: &str = "main.rs";

/// The roots of a library and of a program, in `src`: no file declares them.
const CRATE_ROOT_FILES: &[&str] = &[LIBRARY_ROOT, PROGRAM_ROOT];

/// The names of the files whose modules lie in their own folder: a `mod.rs`, and the root of a
/// library and of a program.
const MODULE_FOLDER_FILES: &[&str] = &[MODULE_FILE, LIBRARY_ROOT, PROGRAM_ROOT];

/// What separates the parts of the path of an item of Rust.
pub const PATH_SEPARATOR: &str = "::";

/// Fixed (standard): the folders of a package that Cargo gives to its tests, its benches and its
/// examples, and the folder of builds that Cargo makes by default: none is the code of the
/// engine (reglages.md §3.15), so a package named by a path is read without them.
const PACKAGE_FOLDERS_LEFT_OUT: [&[&str]; 2] = [
    CRATE_ROOT_FOLDERS,
    &[crate::workspace::DEFAULT_BUILD_FOLDER],
];

/// The table of a manifest that declares a package.
const PACKAGE_TABLE: &str = "package";

/// The folder of the programs of a package, in its `src`, whose every file is the root of one.
const PROGRAMS_FOLDER: &str = "bin";

/// Fixed (standard): the folders directly in a package whose every file of Rust is the root of
/// a crate (a test, a bench, an example), as is the `main.rs` of each folder directly in them.
pub(crate) const CRATE_ROOT_FOLDERS: &[&str] = &["tests", "benches", "examples"];

/// Fixed (standard): the build script of a package, beside its manifest: the root of a crate.
pub(crate) const BUILD_SCRIPT: &str = "build.rs";

/// What the check is asked: the values of its settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// The paths read, relative to the root of the repository, `*` standing for any text
    /// within one part.
    pub paths: Vec<String>,
    /// The folders left out of the paths read, relative to the root of the repository, each
    /// named whole.
    pub excluded_paths: Vec<String>,
    /// The literals admitted.
    pub allowed_literals: Vec<i64>,
    /// Whether the constants the checks of the sets name are gathered, for the coverage of the
    /// settings, which alone reads them ([`Report::checked_bounds`]).
    pub bounds: bool,
    /// How many threads read the files: one per core read on the machine when 0.
    pub threads: usize,
}

/// One literal refused, in its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    /// The file, relative to the root, its parts separated by `/`.
    pub file: String,
    /// What the file holds there.
    pub refused: Refused,
}

/// What the check found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// The files read, the code of tests left out.
    pub files: usize,
    /// The files left out as modules of tests.
    pub test_files: usize,
    /// The literals refused, by file, then in their order in the file.
    pub findings: Vec<Finding>,
    /// The constants of a default or a bound of a setting seen as far as their kind asks, by
    /// file, then in their order in the file (reglages.md, amendment 19, points 7, 10 and 16).
    pub setting_constants: Vec<ListedConstant>,
    /// The numeric build settings declared, by file, then in their order in the file
    /// (reglages.md, amendment 19, point 34).
    pub build_settings: Vec<ListedBuildSetting>,
    /// The constants the checks of the sets name, for each of their settings (reglages.md,
    /// amendment 19, point 46).
    pub checked_bounds: Vec<checks::CheckedBound>,
}

/// A numeric build setting, in its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedBuildSetting {
    /// The file, relative to the root, its parts separated by `/`.
    pub file: String,
    /// What the file declares there.
    pub setting: BuildSettingRead,
}

/// A constant of a setting seen as far as its kind asks, in its file and its crate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedConstant {
    /// The file, relative to the root, its parts separated by `/`.
    pub file: String,
    /// Its path in its crate: `t3dd_alloc::budget::DEFAULT_BUDGET_BYTES`.
    pub path: String,
    /// What the file holds there.
    pub constant: SettingConstant,
}

/// The path of the constant `constant` of the file `file`, under `root`: the crate is the
/// folder that holds `src`, its modules the files and folders below it (the root of a library
/// or a program, and a `mod.rs`, add no part), then the inline modules, the type of its `impl`
/// and its name. A file outside a `src` starts its path with its own name.
pub fn constant_path(root: &Path, file: &Path, constant: &SettingConstant) -> String {
    let mut parts = module_parts(root, file);
    // The root of a library or a program, and a `mod.rs`, are their folder's module.
    if parts.len() > 1
        && parts.last().is_some_and(|last| {
            MODULE_FOLDER_FILES.iter().any(|name| {
                Path::new(name)
                    .file_stem()
                    .is_some_and(|stem| stem == std::ffi::OsStr::new(last))
            })
        })
    {
        parts.pop();
    }
    parts.extend(constant.within.iter().cloned());
    parts.extend(constant.owner.iter().cloned());
    parts.push(constant.name.clone());
    parts.join(PATH_SEPARATOR)
}

/// The root of the repository the check reads when the call names one, `given`: another
/// working tree, read by the check of this one. Refused unless it is absolute and the root of
/// its repository, so that the paths read stay relative to a root and never leave it; the
/// root as git writes it.
pub fn given_root(given: &Path) -> Result<PathBuf> {
    if !given.is_absolute() {
        return Err(Error::Usage(format!(
            "`root` takes an absolute path, the root of a repository: `{}` is relative",
            given.display()
        )));
    }
    let top = crate::process::repository_root(given).map_err(|_| {
        Error::Usage(format!(
            "`root` takes the root of a repository: `{}` is in none",
            given.display()
        ))
    })?;
    let real_top = fs::canonicalize(&top).ok();
    if real_top.is_none() || real_top != fs::canonicalize(given).ok() {
        return Err(Error::Usage(format!(
            "`root` takes the root of a repository: `{}` is inside `{}`, its root",
            given.display(),
            top.display()
        )));
    }
    Ok(top)
}

/// The parts of the path of the module of the file `file`, under `root`, before the root of a
/// library or a `mod.rs` is taken for its folder: the crate, the folder that holds `src`, then
/// the files and folders below it; a file outside a `src` starts with its own name.
fn module_parts(root: &Path, file: &Path) -> Vec<String> {
    let relative: Vec<String> = file
        .strip_prefix(root)
        .unwrap_or(file)
        .with_extension("")
        .components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect();
    match relative.iter().position(|part| part == SOURCE_FOLDER) {
        Some(at) => {
            let crate_name = at
                .checked_sub(1)
                .and_then(|before| relative.get(before))
                .map(|name| name.replace('-', "_"))
                .unwrap_or_default();
            std::iter::once(crate_name)
                .chain(relative.iter().skip(at + 1).cloned())
                .collect()
        }
        None => relative,
    }
}

/// Checks the files of the repository at `root` that `options` name. The files are read in
/// waves along the tree of the modules ([`walk_modules`]), so that a module of tests in a file of
/// its own, and every file below it, is never opened.
pub fn check(root: &Path, options: &Options) -> Result<Report> {
    let files = listed_files(root, &options.paths, &options.excluded_paths)?;
    let outcomes = walk_modules(&files, options.threads, &|file| {
        let mut outcome = read_file(file, &options.allowed_literals, options.bounds)?;
        let modules = std::mem::take(&mut outcome.modules);
        Ok((outcome, modules))
    })?;
    let mut report = Report::default();
    let mut crates: Vec<(String, checks::Read)> = Vec::new();
    for (file, outcome) in files.iter().zip(outcomes) {
        let Some(outcome) = outcome else {
            report.test_files += 1;
            continue;
        };
        report.files += 1;
        if options.bounds {
            let crate_name = module_parts(root, file)
                .into_iter()
                .next()
                .unwrap_or_default();
            crates.push((crate_name, outcome.checks));
        }
        let shown = shown(root, file);
        report
            .setting_constants
            .extend(
                outcome
                    .setting_constants
                    .into_iter()
                    .map(|constant| ListedConstant {
                        file: shown.clone(),
                        path: constant_path(root, file, &constant),
                        constant,
                    }),
            );
        report
            .build_settings
            .extend(
                outcome
                    .build_settings
                    .into_iter()
                    .map(|setting| ListedBuildSetting {
                        file: shown.clone(),
                        setting,
                    }),
            );
        report
            .findings
            .extend(outcome.refused.into_iter().map(|refused| Finding {
                file: shown.clone(),
                refused,
            }));
    }
    report.checked_bounds = checks::checked_bounds(&crates);
    Ok(report)
}

/// What the reader of [`walk_modules`] draws from one file: its own outcome, and the modules the
/// file declares in other files that the walk follows.
type FileRead<U> = (U, Modules);

/// What `read` draws from each of `files`, in their order, read on `threads` threads (one per
/// core of the machine when 0) in waves along the tree of the modules: a file once the file that
/// declares it is read, so that a module of tests declared in another file
/// (`#[cfg(test)] mod tests;`), alone or within an inline one (the modules of tests `read` gives
/// with each file, [`Modules::tests`]), and every file below it, is never
/// opened, but for one a `#[path]` names, read for its own modules, which lie beside it
/// ([`Places`]); `None` for such a file. A file given inside a crate is read after
/// the files that declare its modules, above it, read for their modules of tests only, as when
/// the whole crate is read. A file that does not read stops the walk, and fails it with the first
/// such file of a wave ([`in_parallel`]). The one walk of the modules of the tooling: this check,
/// and the rule of the sources of the crate graph.
pub(crate) fn walk_modules<U: Send>(
    files: &[PathBuf],
    threads: usize,
    read: &(dyn Fn(&Path) -> Result<FileRead<U>> + Sync),
) -> Result<Vec<Option<U>>> {
    let declaring = declaring_files(files);
    let all: Vec<&Path> = files
        .iter()
        .chain(&declaring)
        .map(PathBuf::as_path)
        .collect();
    let ranks: HashMap<&Path, usize> = all
        .iter()
        .enumerate()
        .map(|(at, file)| (*file, at))
        .collect();
    let declarers: Vec<Option<usize>> = all
        .iter()
        .map(|file| declarer(file).and_then(|by| ranks.get(by.as_path()).copied()))
        .collect();
    let mut outcomes: Vec<Option<U>> = std::iter::repeat_with(|| None).take(all.len()).collect();
    let mut settled = vec![false; all.len()];
    let mut declared: Vec<(PathBuf, Modules)> = Vec::new();
    let mut places = Places::default();
    loop {
        let waiting: Vec<usize> = (0..all.len())
            .filter(|&at| !settled.get(at).copied().unwrap_or(true))
            .collect();
        if waiting.is_empty() {
            // A file that a `#[path]` met later names may hold its modules elsewhere than its
            // place said: the places are taken again, and a file left out by mistake is read.
            places = Places::of(&declared);
            for (at, file) in all.iter().enumerate() {
                let unread = outcomes.get(at).is_some_and(Option::is_none);
                if unread
                    && !lies_in(&places.left_out, file)
                    && let Some(slot) = settled.get_mut(at)
                {
                    *slot = false;
                }
            }
            if settled.iter().all(|settled| *settled) {
                break;
            }
            continue;
        }
        let ready: Vec<usize> = waiting
            .iter()
            .copied()
            .filter(|&at| {
                declarers
                    .get(at)
                    .copied()
                    .flatten()
                    .is_none_or(|by| settled.get(by).copied().unwrap_or(true))
            })
            .collect();
        // A file whose declarer never settles (a loop of `#[path]`) is read with the rest.
        let ready = if ready.is_empty() { waiting } else { ready };
        let mut wave: Vec<usize> = Vec::new();
        for at in ready {
            if let Some(slot) = settled.get_mut(at) {
                *slot = true;
            }
            if all
                .get(at)
                .is_some_and(|file| !lies_in(&places.left_out, file))
            {
                wave.push(at);
            }
        }
        let wave_files: Vec<&Path> = wave.iter().filter_map(|&at| all.get(at).copied()).collect();
        let read = in_parallel(&wave_files, threads, &|file: &&Path| read(file))?;
        for ((&at, file), (outcome, modules)) in wave.iter().zip(&wave_files).zip(read) {
            places.leave_out(file, &modules);
            if modules != Modules::default() {
                declared.push((file.to_path_buf(), modules));
            }
            if let Some(slot) = outcomes.get_mut(at) {
                *slot = Some(outcome);
            }
        }
    }
    // A file read before the module of tests above it was known (a loop of `#[path]`) is left
    // out all the same.
    Ok(files
        .iter()
        .zip(outcomes)
        .map(|(file, outcome)| outcome.filter(|_| !lies_in(&places.left_out, file)))
        .collect())
}

/// Where the modules the files read declare lie, as far as the walk follows them.
#[derive(Default)]
struct Places {
    /// The files a `#[path]` names: their modules lie beside them.
    by_path: HashSet<PathBuf>,
    /// The files and the folders of the modules of tests, left out.
    left_out: HashSet<PathBuf>,
}

impl Places {
    /// The places of the modules `declared`, each with the file that declares it.
    fn of(declared: &[(PathBuf, Modules)]) -> Self {
        let mut places = Self::default();
        // Whether a file is named by a path changes where its own paths lead: taken again until
        // nothing changes, once more at most than there are files that declare modules.
        for _ in 0..=declared.len() {
            let named: HashSet<PathBuf> = declared
                .iter()
                .flat_map(|(file, modules)| {
                    modules
                        .by_path
                        .iter()
                        .flat_map(|module| places.of_module(file, module))
                })
                .filter(|place| place.by_path)
                .map(|place| place.file)
                .collect();
            if named == places.by_path {
                break;
            }
            places.by_path = named;
        }
        for (file, modules) in declared {
            places.leave_out(file, modules);
        }
        places
    }

    /// The places of the module `module`, declared in `file`.
    fn of_module(&self, file: &Path, module: &DeclaredModule) -> Vec<ModulePlace> {
        let beside = modules_beside(file) || self.by_path.contains(file);
        module_places(file, beside, module)
    }

    /// Leaves out the modules of tests of `modules`, declared in `file`: the file of each, and
    /// the folder of its own modules; for one a `#[path]` names, the files it declares.
    fn leave_out(&mut self, file: &Path, modules: &Modules) {
        for module in &modules.tests {
            for place in self.of_module(file, module) {
                self.leave_out_file(place);
            }
        }
    }

    /// Leaves out the file `place` of a module of tests and its own modules. One a `#[path]`
    /// names, whose modules lie beside it among files of any kind, is read for them; one that
    /// does not read declares none.
    fn leave_out_file(&mut self, place: ModulePlace) {
        if !place.by_path {
            self.left_out.insert(place.file.with_extension(""));
            self.left_out.insert(place.file);
            return;
        }
        if !self.left_out.insert(place.file.clone()) {
            return;
        }
        let modules = crate::math_api::with_rust_file(&place.file, declared_in).unwrap_or_default();
        for module in &modules {
            for below in module_places(&place.file, true, module) {
                self.leave_out_file(below);
            }
        }
    }
}

/// Whether `file` is the root of a crate, as Cargo finds it: the `lib.rs` or the `main.rs` of a
/// `src`; a file directly in `src/bin`, or directly in the `tests`, `benches` or `examples` of a
/// package (the folder beside its manifest); the `main.rs` of a folder directly in one of them;
/// the `build.rs` beside a manifest.
pub(crate) fn crate_root(file: &Path) -> bool {
    let (Some(name), Some(folder)) = (file.file_name(), file.parent()) else {
        return false;
    };
    let named = |place: &Path, wanted: &str| place.file_name().is_some_and(|held| held == wanted);
    let roots_folder = |place: &Path| {
        (named(place, PROGRAMS_FOLDER) && place.parent().is_some_and(|up| named(up, SOURCE_FOLDER)))
            || (CRATE_ROOT_FOLDERS.iter().any(|held| named(place, held))
                && place.parent().is_some_and(is_package))
    };
    roots_folder(folder)
        || (name == PROGRAM_ROOT && folder.parent().is_some_and(roots_folder))
        || (CRATE_ROOT_FILES.iter().any(|root| name == *root) && named(folder, SOURCE_FOLDER))
        || (name == BUILD_SCRIPT && is_package(folder))
}

/// Whether `folder` holds the manifest of a package; that of a workspace alone, without a
/// `[package]`, gives Cargo nothing to build there. One that does not read is taken for a
/// package: Cargo refuses it itself.
fn is_package(folder: &Path) -> bool {
    fs::read_to_string(folder.join(crate::workspace::MANIFEST)).is_ok_and(|text| {
        Document::read(&text).map_or(true, |manifest| manifest.holds(&[PACKAGE_TABLE]))
    })
}

/// Whether the modules of `file` lie in its own folder, not in a folder of its name beside it:
/// a `mod.rs`, a `lib.rs` or a `main.rs` wherever it lies (a file read alone, outside a
/// package, is taken for a root), or the root of a crate ([`crate_root`]).
pub(crate) fn modules_beside(file: &Path) -> bool {
    file.file_name()
        .is_some_and(|name| MODULE_FOLDER_FILES.iter().any(|held| name == *held))
        || crate_root(file)
}

/// Whether `file` is one of `places`, or lies below one: a walk up its folders, each looked up
/// once.
fn lies_in(places: &HashSet<PathBuf>, file: &Path) -> bool {
    file.ancestors().any(|place| places.contains(place))
}

/// The file that declares the module of `file`, as the compiler looks for it: for the root of
/// a crate ([`crate_root`]), none; for a `mod.rs`, the file of
/// the module of the folder above; for any other file, the file of the module of its folder
/// (its `mod.rs`, `lib.rs` or `main.rs`, or the file beside the folder, of its name). When the
/// folder has none, its module is written inline in a file further up (`mod a { mod tests; }`
/// in `lib.rs` for `src/a/tests.rs`): the file of the module of each folder above, up to the
/// `src` of the package or its manifest. The first that is a file on the disk, never a link;
/// [`check`] waits for it only when it is among the files read.
fn declarer(file: &Path) -> Option<PathBuf> {
    let folder = file.parent()?;
    let name = file.file_name()?;
    if crate_root(file) {
        return None;
    }
    let mut module_folder = if name == MODULE_FILE {
        folder.parent()?
    } else {
        folder
    };
    loop {
        let found = MODULE_FOLDER_FILES
            .iter()
            .map(|own| module_folder.join(own))
            .chain(std::iter::once(
                module_folder.with_extension(RUST_EXTENSION),
            ))
            .find(|candidate| candidate != file && plain_file(candidate));
        if found.is_some() {
            return found;
        }
        if module_folder.file_name().is_none() || modules_top(module_folder) {
            return None;
        }
        module_folder = module_folder.parent()?;
    }
}

/// Whether `path` is a file on the disk, never a link to one: the walk of the modules never
/// reads a link as a file.
fn plain_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file())
}

/// Whether `folder` is the last a walk up the modules looks in: the `src` of a package, or a
/// folder that holds a manifest.
fn modules_top(folder: &Path) -> bool {
    folder.file_name().is_some_and(|name| name == SOURCE_FOLDER)
        || folder.join(crate::workspace::MANIFEST).is_file()
}

/// The files, not among `files`, that declare the modules of `files`: the root of a library or
/// a program and the `mod.rs` of each folder above them, and the file of the same name beside
/// each such folder, up to the `src` of the package or its manifest, each a file and never a
/// link. Read for their modules of tests only.
fn declaring_files(files: &[PathBuf]) -> Vec<PathBuf> {
    let listed: HashSet<&Path> = files.iter().map(PathBuf::as_path).collect();
    let mut seen: HashSet<&Path> = HashSet::new();
    let mut found: BTreeSet<PathBuf> = BTreeSet::new();
    let mut keep = |candidate: PathBuf| {
        if plain_file(&candidate) && !listed.contains(candidate.as_path()) {
            found.insert(candidate);
        }
    };
    for file in files {
        let mut folder = file.parent();
        while let Some(current) = folder {
            if !seen.insert(current) {
                break;
            }
            for name in MODULE_FOLDER_FILES {
                keep(current.join(name));
            }
            if modules_top(current) {
                break;
            }
            keep(current.with_extension(RUST_EXTENSION));
            folder = current.parent();
        }
    }
    found.into_iter().collect()
}

/// The file `file` as a report names it: relative to `root`, its parts separated by `/`.
pub(crate) fn shown(root: &Path, file: &Path) -> String {
    crate::math_api::joined(file.strip_prefix(root).unwrap_or(file))
}

/// What one thread of [`in_parallel`] gives: each item it read, by its place in the items, or
/// the place of the item that did not read and why.
type WorkerOutcome<U> = std::result::Result<Vec<(usize, U)>, (usize, Error)>;

/// How many threads read `files` files when the setting asks `threads` on a machine of `cores`
/// cores: one per core when 0, never more than the cores nor than the files (a number set
/// beyond reason would ask the system for more threads than it gives).
fn worker_count(threads: usize, cores: usize, files: usize) -> usize {
    let asked = if threads == 0 { cores } else { threads };
    asked.min(cores).min(files)
}

/// `read` of each of `items`, in their order, on `threads` threads, one per core of the machine
/// when 0, never more than the cores read nor than the items ([`worker_count`]). An item that
/// does not read stops the reading, and fails it with the first such item in the order of
/// `items`: the items are handed out in that order, so each item before it was read.
pub(crate) fn in_parallel<T: Sync, U: Send>(
    items: &[T],
    threads: usize,
    read: &(dyn Fn(&T) -> Result<U> + Sync),
) -> Result<Vec<U>> {
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let cores = std::thread::available_parallelism().map_or(1, NonZeroUsize::get);
    let workers = worker_count(threads, cores, items.len());
    let next = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let finished: Vec<WorkerOutcome<U>> = std::thread::scope(|scope| {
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
                                return Err((at, error));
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
                    Err((
                        usize::MAX,
                        Error::Failed {
                            message: "a thread of the check stopped on a defect of the tool"
                                .to_owned(),
                        },
                    ))
                })
            })
            .collect()
    });
    let mut placed: Vec<(usize, U)> = Vec::with_capacity(items.len());
    let mut first_error: Option<(usize, Error)> = None;
    for outcome in finished {
        match outcome {
            Ok(done) => placed.extend(done),
            Err((at, error)) => {
                if first_error.as_ref().is_none_or(|(first, _)| at < *first) {
                    first_error = Some((at, error));
                }
            }
        }
    }
    if let Some((_, error)) = first_error {
        return Err(error);
    }
    placed.sort_unstable_by_key(|(at, _)| *at);
    Ok(placed.into_iter().map(|(_, one)| one).collect())
}

/// Reads the file `file` against `allowed`, the sets and the functions with it when `bounds`
/// asks for them. The positions `proc-macro2` keeps on this thread for the tree are let go
/// before this returns, read or not.
fn read_file(file: &Path, allowed: &[i64], bounds: bool) -> Result<reader::Read> {
    crate::math_api::with_rust_file(file, |parsed| reader::read(parsed, allowed, bounds))
}

/// The files of Rust under the paths `patterns`, relative to `root`, sorted and each once, those
/// under a folder of `excluded`, or named by it, left out. A path outside the repository, or one
/// that names no file of Rust, is refused: a misspelt path never checks nothing in silence. A
/// folder or file of `excluded` is refused when it holds a `*`, when it is the root itself (`.`,
/// `./`), which would leave everything out, when it is not inside the repository, and when it
/// does not exist: the list keeps nothing dead.
pub fn listed_files(root: &Path, patterns: &[String], excluded: &[String]) -> Result<Vec<PathBuf>> {
    let left_out = excluded_folders(root, excluded)?;
    let mut files = Vec::new();
    for pattern in patterns {
        let parts = pattern_parts(pattern, PATHS_SETTING)?;
        let mut found = Vec::new();
        // A place left out is never walked; a path whose every place is left out still names
        // something.
        let mut named_left_out = false;
        for place in matching_places(root, &parts)? {
            if lies_in(&left_out, &place) {
                named_left_out = true;
            } else if place.is_dir() {
                found.extend(engine_files(&place)?);
            } else if place
                .extension()
                .is_some_and(|extension| extension == RUST_EXTENSION)
            {
                found.push(place);
            }
        }
        if found.is_empty() && !named_left_out {
            return Err(Error::Usage(format!(
                "`{pattern}` in {PATHS_SETTING} names no file of Rust under the root of the \
                 repository"
            )));
        }
        files.extend(found);
    }
    // A folder left out below a place read, as `bench/prep-ecs` under a path `bench`.
    files.retain(|file| !lies_in(&left_out, file));
    files.sort();
    files.dedup();
    Ok(files)
}

/// The folders and files of `excluded` under `root`, each checked: named whole, inside the
/// repository but never its root, present on the disk, never through a link.
fn excluded_folders(root: &Path, excluded: &[String]) -> Result<HashSet<PathBuf>> {
    let mut folders = HashSet::new();
    for folder in excluded {
        if folder.contains(WILDCARD) {
            return Err(Error::Usage(format!(
                "`{folder}` in {EXCLUDED_SETTING} holds `{WILDCARD}`: each folder left out is \
                 named whole"
            )));
        }
        let parts = pattern_parts(folder, EXCLUDED_SETTING)?;
        // `.` or `./` would leave the whole repository out, and the check would pass reading
        // nothing.
        if parts.is_empty() {
            return Err(Error::Usage(format!(
                "`{folder}` in {EXCLUDED_SETTING} names the root of the repository: each folder \
                 left out lies inside it"
            )));
        }
        let place = matching_places(root, &parts)?
            .into_iter()
            .next()
            .ok_or_else(|| {
                Error::Usage(format!(
                    "`{folder}` in {EXCLUDED_SETTING} names nothing under the root of the \
                     repository: take it out of the list"
                ))
            })?;
        folders.insert(place);
    }
    Ok(folders)
}

/// Every file of Rust under `folder`, sorted, the folders of tests, benches, examples and
/// builds of every package below it left out ([`PACKAGE_FOLDERS_LEFT_OUT`]): a path given by
/// hand reads what the default path reads.
fn engine_files(folder: &Path) -> Result<Vec<PathBuf>> {
    // The name first: the manifest is looked for on the disk only beside a folder so named.
    crate::math_api::rust_files_except(folder, &|directory, path| {
        path.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| {
                PACKAGE_FOLDERS_LEFT_OUT
                    .iter()
                    .any(|folders| folders.contains(&name))
            })
            && directory.join(crate::workspace::MANIFEST).is_file()
    })
}

/// The parts of the path `pattern` of the setting `setting`, relative to the root: never
/// absolute, never above it.
fn pattern_parts<'a>(pattern: &'a str, setting: &str) -> Result<Vec<&'a str>> {
    let path = Path::new(pattern);
    let inside = !pattern.is_empty()
        && path
            .components()
            .all(|component| matches!(component, Component::Normal(_) | Component::CurDir));
    if !inside {
        return Err(Error::Usage(format!(
            "`{pattern}` in {setting} is not a path inside the repository, relative to its root"
        )));
    }
    Ok(pattern
        .split(['/', '\\'])
        .filter(|part| !part.is_empty() && *part != ".")
        .collect())
}

/// The files and folders under `root` whose path matches `parts`, each part matched against one
/// name, sorted.
fn matching_places(root: &Path, parts: &[&str]) -> Result<Vec<PathBuf>> {
    let mut places = vec![root.to_path_buf()];
    for part in parts {
        let mut next = Vec::new();
        for place in &places {
            if !part.contains(WILDCARD) {
                let named = place.join(part);
                if fs::symlink_metadata(&named).is_ok_and(|found| found.file_type().is_symlink()) {
                    return Err(crate::math_api::linked(&named));
                }
                if named.exists() {
                    refuse_another_case(place, part)?;
                    next.push(named);
                }
                continue;
            }
            if !place.is_dir() {
                continue;
            }
            let entries = fs::read_dir(place).map_err(Error::io(action::READ_DIRECTORY, place))?;
            for entry in entries {
                let entry = entry.map_err(Error::io(action::READ_DIRECTORY, place))?;
                if entry
                    .file_name()
                    .to_str()
                    .is_some_and(|name| matches_part(part, name))
                {
                    let path = entry.path();
                    if entry
                        .file_type()
                        .map_err(Error::io(action::READ_KIND, &path))?
                        .is_symlink()
                    {
                        return Err(crate::math_api::linked(&path));
                    }
                    next.push(path);
                }
            }
        }
        next.sort();
        places = next;
    }
    Ok(places)
}

/// Refuses the part `part` of a path when `place` holds what it names under another name only: a
/// disk that does not tell the case, or two ways to write an accent, opens it all the same, but
/// the files read below are compared with the path as the disk writes it, and would never match.
fn refuse_another_case(place: &Path, part: &str) -> Result<()> {
    let mut near = None;
    for entry in fs::read_dir(place).map_err(Error::io(action::READ_DIRECTORY, place))? {
        let name = entry
            .map_err(Error::io(action::READ_DIRECTORY, place))?
            .file_name();
        if name == part {
            return Ok(());
        }
        if name.to_string_lossy().to_lowercase() == part.to_lowercase() {
            near = Some(name.to_string_lossy().into_owned());
        }
    }
    Err(Error::Usage(format!(
        "`{part}` is not how the disk writes the name it finds in `{}`{}: write it as it is there",
        place.display(),
        near.map_or_else(String::new, |near| format!(" (`{near}`)"))
    )))
}

/// Whether `name` matches `part`, where `*` stands for any text, empty included.
fn matches_part(part: &str, name: &str) -> bool {
    let mut pieces = part.split(WILDCARD);
    // A split always gives a first piece, the whole part when it holds no wildcard.
    let first = pieces.next().unwrap_or_default();
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    let pieces: Vec<&str> = pieces.collect();
    let Some((last, middle)) = pieces.split_last() else {
        return rest.is_empty();
    };
    for piece in middle {
        match rest.find(piece) {
            Some(at) => rest = &rest[at + piece.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}
