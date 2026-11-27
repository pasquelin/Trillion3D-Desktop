//! `dev.hardcoded.check`: no value of behaviour written in the code of the engine
//! (docs/design/reglages.md §3.15, docs/design/workspace.md §15.4).
//!
//! Reads, with `syn`, every file of Rust under the paths of the setting `dev.hardcoded.paths`
//! (by default `crates/*/src`: the code of the engine), the code of tests left out, and refuses
//! every numeric literal in the position of an expression that the rule does not admit
//! ([`reader`]). Each refusal carries its file, its line, its column, the literal and its
//! reason, a stable identifier. A file that does not read as Rust fails the check: it is never
//! read as « nothing found ».
//!
//! The files are read one by one, in parallel on the cores of the machine, by threads of the
//! standard library: the tool runs outside any frame. A module of tests declared in another file
//! (`#[cfg(test)] mod tests;`) leaves that file out, and the folder of its own modules.

pub mod checks;
pub mod reader;
#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::num::NonZeroUsize;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::error::{Error, Result};

pub use reader::{BuildSettingRead, Refused, SettingConstant, TestModule};

/// The extension of a file of Rust.
const RUST_EXTENSION: &str = "rs";

/// What stands for any text within one part of a path of `dev.hardcoded.paths`.
const WILDCARD: char = '*';

/// The names of the files whose modules lie in their own folder, as a `mod.rs` does: the root
/// of a library and of a program.
const MODULE_FOLDER_FILES: &[&str] = &["mod.rs", "lib.rs", "main.rs"];

/// The folder of the source of a package, under which the path of a module starts.
const SOURCE_FOLDER: &str = "src";

/// What separates the parts of the path of an item of Rust.
const PATH_SEPARATOR: &str = "::";

/// The manifest that makes a folder a package.
const PACKAGE_MANIFEST: &str = "Cargo.toml";

/// Fixed (standard): the folders of a package that Cargo gives to its tests, its benches, its
/// examples and its builds: none is the code of the engine (reglages.md §3.15), so a package
/// named by a path is read without them.
const PACKAGE_FOLDERS_LEFT_OUT: &[&str] = &["tests", "benches", "examples", "target"];

/// The folder of the programs of a package, whose every file is the root of one.
const PROGRAMS_FOLDER: &str = "bin";

/// What the check is asked: the values of its settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// The paths read, relative to the root of the repository, `*` standing for any text
    /// within one part.
    pub paths: Vec<String>,
    /// The literals admitted.
    pub allowed_literals: Vec<i64>,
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
    /// The public constants of a default or a bound of a setting, by file, then in their order
    /// in the file (reglages.md, amendment 19, points 7, 10 and 16).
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

/// A public constant of a setting, in its file and its crate.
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
            MODULE_FOLDER_FILES
                .iter()
                .any(|name| name.strip_suffix(".rs") == Some(last.as_str()))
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
    let same = |path: &Path| fs::canonicalize(path).ok();
    if same(&top).is_none() || same(&top) != same(given) {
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

/// Checks the files of the repository at `root` that `options` name.
pub fn check(root: &Path, options: &Options) -> Result<Report> {
    let files = listed_files(root, &options.paths)?;
    let read = read_all(&files, &options.allowed_literals)?;
    // A path given by hand inside a crate: the files that declare its modules, above it, say
    // which of them are tests, as when the whole crate is read.
    let declaring = declaring_files(&files);
    let declared = read_all(&declaring, &options.allowed_literals)?;
    let mut left_out: Vec<PathBuf> = Vec::new();
    for (file, outcome) in files
        .iter()
        .zip(&read)
        .chain(declaring.iter().zip(&declared))
    {
        for module in &outcome.test_modules {
            left_out.extend(module_places(file, module));
        }
    }
    let excluded = |file: &Path| {
        left_out
            .iter()
            .any(|place| file == place || file.starts_with(place))
    };
    let mut report = Report::default();
    let mut crates: Vec<(String, checks::Read)> = Vec::new();
    for (file, mut outcome) in files.iter().zip(read) {
        if excluded(file) {
            report.test_files += 1;
            continue;
        }
        report.files += 1;
        let crate_name = module_parts(root, file)
            .into_iter()
            .next()
            .unwrap_or_default();
        crates.push((crate_name, std::mem::take(&mut outcome.checks)));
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
    let crates: Vec<(String, &checks::Read)> = crates
        .iter()
        .map(|(crate_name, read)| (crate_name.clone(), read))
        .collect();
    report.checked_bounds = checks::checked_bounds(&crates);
    Ok(report)
}

/// The files, not among `files`, that declare the modules of `files`: the root of a library or
/// a program and the `mod.rs` of each folder above them, and the file of the same name beside
/// each such folder, up to the `src` of the package or its manifest. Read for their modules of
/// tests only.
fn declaring_files(files: &[PathBuf]) -> Vec<PathBuf> {
    let listed: HashSet<&Path> = files.iter().map(PathBuf::as_path).collect();
    let mut seen: HashSet<&Path> = HashSet::new();
    let mut found: BTreeSet<PathBuf> = BTreeSet::new();
    let mut keep = |candidate: PathBuf| {
        if candidate.is_file() && !listed.contains(candidate.as_path()) {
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
            if current
                .file_name()
                .is_some_and(|name| name == SOURCE_FOLDER)
                || current.join(PACKAGE_MANIFEST).is_file()
            {
                break;
            }
            keep(current.with_extension(RUST_EXTENSION));
            folder = current.parent();
        }
    }
    found.into_iter().collect()
}

/// The file `file` as a report names it: relative to `root`, its parts separated by `/`.
fn shown(root: &Path, file: &Path) -> String {
    file.strip_prefix(root)
        .unwrap_or(file)
        .components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Reads every file of `files` against `allowed`, in parallel on the cores of the machine; the
/// outcome of each in the order of `files`. The first file that does not read fails them all.
fn read_all(files: &[PathBuf], allowed: &[i64]) -> Result<Vec<reader::Read>> {
    let cores = std::thread::available_parallelism().map_or(1, NonZeroUsize::get);
    let workers = cores.min(files.len()).max(1);
    let next = AtomicUsize::new(0);
    let finished: Vec<Result<Vec<(usize, reader::Read)>>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let at = next.fetch_add(1, Ordering::Relaxed);
                        let Some(file) = files.get(at) else {
                            return Ok(done);
                        };
                        done.push((at, read_file(file, allowed)?));
                    }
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
    let mut read: Vec<Option<reader::Read>> = vec![None; files.len()];
    for outcome in finished {
        for (at, one) in outcome? {
            if let Some(slot) = read.get_mut(at) {
                *slot = Some(one);
            }
        }
    }
    read.into_iter()
        .zip(files)
        .map(|(one, file)| {
            one.ok_or_else(|| Error::Failed {
                message: format!("`{}` was not read: a defect of the tool", file.display()),
            })
        })
        .collect()
}

/// Reads the file `file` against `allowed`. The positions `proc-macro2` keeps on this thread
/// for the tree are let go before this returns, read or not.
fn read_file(file: &Path, allowed: &[i64]) -> Result<reader::Read> {
    crate::math_api::with_rust_file(file, |parsed| reader::read(parsed, allowed))
}

/// The files of Rust under the paths `patterns`, relative to `root`, sorted and each once. A
/// path outside the repository, or one that names no file of Rust, is refused: a misspelt path
/// never checks nothing in silence.
pub fn listed_files(root: &Path, patterns: &[String]) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for pattern in patterns {
        let parts = pattern_parts(pattern)?;
        let mut found = Vec::new();
        for place in matching_places(root, &parts)? {
            if place.is_dir() {
                found.extend(engine_files(&place)?);
            } else if place
                .extension()
                .is_some_and(|extension| extension == RUST_EXTENSION)
            {
                found.push(place);
            }
        }
        if found.is_empty() {
            return Err(Error::Usage(format!(
                "`{pattern}` in dev.hardcoded.paths names no file of Rust under the root of the \
                 repository"
            )));
        }
        files.extend(found);
    }
    files.sort();
    files.dedup();
    Ok(files)
}

/// Every file of Rust under `folder`, sorted, the folders of tests, benches, examples and
/// builds of every package below it left out ([`PACKAGE_FOLDERS_LEFT_OUT`]): a path given by
/// hand reads what the default path reads.
fn engine_files(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(directory) = pending.pop() {
        let package = directory.join(PACKAGE_MANIFEST).is_file();
        for entry in fs::read_dir(&directory).map_err(Error::io("read directory", &directory))? {
            let path = entry
                .map_err(Error::io("read directory", &directory))?
                .path();
            if path.is_dir() {
                let left_out = package
                    && path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| PACKAGE_FOLDERS_LEFT_OUT.contains(&name));
                if !left_out {
                    pending.push(path);
                }
            } else if path
                .extension()
                .is_some_and(|extension| extension == RUST_EXTENSION)
            {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

/// The parts of the path `pattern`, relative to the root: never absolute, never above it.
fn pattern_parts(pattern: &str) -> Result<Vec<&str>> {
    let path = Path::new(pattern);
    let inside = !pattern.is_empty()
        && path
            .components()
            .all(|component| matches!(component, Component::Normal(_) | Component::CurDir));
    if !inside {
        return Err(Error::Usage(format!(
            "`{pattern}` in dev.hardcoded.paths is not a path inside the repository, relative to \
             its root"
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
                if named.exists() {
                    next.push(named);
                }
                continue;
            }
            if !place.is_dir() {
                continue;
            }
            let entries = fs::read_dir(place).map_err(Error::io("read directory", place))?;
            for entry in entries {
                let entry = entry.map_err(Error::io("read directory", place))?;
                if entry
                    .file_name()
                    .to_str()
                    .is_some_and(|name| matches_part(part, name))
                {
                    next.push(entry.path());
                }
            }
        }
        next.sort();
        places = next;
    }
    Ok(places)
}

/// Whether `name` matches `part`, where `*` stands for any text, empty included.
fn matches_part(part: &str, name: &str) -> bool {
    let mut pieces = part.split(WILDCARD);
    let Some(first) = pieces.next() else {
        return part == name;
    };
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

/// Where the module of tests `module`, declared in `file`, lies: its file, and the folder of its
/// own modules. The folder of the modules of `file` is its own folder for the root of a library
/// or a program and for a `mod.rs`, and a folder of its name beside it for any other file; a
/// `#[path]` names the file from the folder of `file`.
fn module_places(file: &Path, module: &TestModule) -> Vec<PathBuf> {
    let Some(folder) = file.parent() else {
        return Vec::new();
    };
    let name = file
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let in_programs = folder
        .file_name()
        .is_some_and(|parent| parent == PROGRAMS_FOLDER);
    let own_folder = MODULE_FOLDER_FILES.contains(&name.as_str()) || in_programs;
    let mut base = if own_folder {
        folder.to_path_buf()
    } else {
        file.with_extension("")
    };
    if let Some(path) = &module.path
        && module.within.is_empty()
    {
        let target = folder.join(path);
        let modules = target.with_extension("");
        return vec![target, modules];
    }
    for inline in &module.within {
        base.push(inline);
    }
    if let Some(path) = &module.path {
        let target = base.join(path);
        let modules = target.with_extension("");
        return vec![target, modules];
    }
    let mut module_file = base.join(&module.name);
    let folder = module_file.clone();
    module_file.set_extension(RUST_EXTENSION);
    vec![module_file, folder]
}
