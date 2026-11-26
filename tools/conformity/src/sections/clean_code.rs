//! Section 7, clean code (DEC-042, DEC-083, DEC-086): no `unsafe` outside the boundary crates
//! the agent leading the work package lists in `tools/frontieres-autorisees.txt`, once the case
//! for it is made, and nothing that gets around the compiler, in all the Rust of the
//! repository; no lint level lowered by a configuration of Cargo; every member of the workspace
//! takes the workspace's lints and sets none of its own; no byte order mark in front of a
//! manifest.

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use super::{CRATES, Found, in_bench_results, in_crate, is_manifest};
use crate::repository::{File, Repository};
use crate::rust_source::{self, Unreadable};
use crate::text::{is_blank_or_comment, numbered_lines};
use crate::toml_document::{Document, Value};
use crate::words::is_identifier_char;

/// The list of the boundary crates.
const BOUNDARY_LIST: &str = "tools/frontieres-autorisees.txt";
/// What starts a comment line of the list.
const LIST_COMMENT: &str = "#";
/// The manifest of the root, which sets the lints of the workspace.
const ROOT_MANIFEST: &str = "Cargo.toml";
/// The extension of a file of Rust.
const RUST_EXTENSION: &str = "rs";
/// The folder of the configuration of Cargo, and the names of its file.
const CARGO_FOLDER: &str = ".cargo";
const CARGO_CONFIGURATIONS: [&str; 2] = ["config", "config.toml"];
/// The options of the compiler that lower a lint level; `--cap-lints` and `--force-warn` lower
/// even a `forbid`. `-W` and `--warn` stay allowed: they also raise a lint.
const LOWERING_OPTIONS: [&str; 4] = ["-A", "--allow", "--cap-lints", "--force-warn"];
/// The levels of `unsafe_code` a project outside the workspace may keep.
const KEPT_LEVELS: [&str; 2] = ["forbid", "deny"];

/// The fewest files of Rust one thread reads: below, a thread costs more than it saves.
const FEWEST_FILES_PER_THREAD: usize = 16;

/// How many files each thread reads, for `files` files on a machine of `cores` cores: as many
/// threads as cores, each with at least [`FEWEST_FILES_PER_THREAD`] files.
fn files_per_thread(files: usize, cores: usize) -> usize {
    files.div_ceil(cores.max(1)).max(FEWEST_FILES_PER_THREAD)
}

pub fn check(repository: &Repository, found: &mut Found) {
    let boundaries = boundary_crates(repository, found);
    let outside_boundaries =
        |file: &File| in_crate(&file.path).is_none_or(|(name, _)| !boundaries.contains(name));
    let rust: Vec<&File> = repository
        .files
        .iter()
        .filter(|file| file.extension() == Some(RUST_EXTENSION) && outside_boundaries(file))
        .collect();
    rust_files(repository, &rust, found);
    for file in &repository.files {
        if is_cargo_configuration(&file.path) {
            cargo_configuration(repository, file, found);
        }
        if is_manifest(file.name()) && !in_bench_results(&file.path) {
            let checked_lints = file.path != ROOT_MANIFEST && outside_boundaries(file);
            manifest(repository, file, checked_lints, found);
        }
    }
}

/// The crates of the list of boundary crates; a crate it names that does not exist is an error.
fn boundary_crates(repository: &Repository, found: &mut Found) -> BTreeSet<String> {
    let mut crates = BTreeSet::new();
    let Some(text) = repository
        .file(BOUNDARY_LIST)
        .and_then(|file| repository.text(file))
    else {
        return crates;
    };
    for (number, line) in numbered_lines(&text) {
        if is_blank_or_comment(line, LIST_COMMENT) {
            continue;
        }
        let Some(name) = line.split_whitespace().next() else {
            continue;
        };
        if !repository.root.join(CRATES).join(name).is_dir() {
            found.error(
                "unknown-boundary-crate",
                BOUNDARY_LIST,
                number,
                format!("unknown crate \"{name}\""),
            );
        }
        crates.insert(name.to_owned());
    }
    crates
}

/// Reads the files of Rust, on several threads, then the files an `include!` brings in that the
/// repository does not list.
fn rust_files(repository: &Repository, files: &[&File], found: &mut Found) {
    // The cores of the machine, read where it runs; one when the system does not say.
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let per_thread = files_per_thread(files.len(), cores);
    let readings: Vec<(String, Result<rust_source::Reading, Unreadable>)> =
        std::thread::scope(|scope| {
            let running: Vec<_> = files
                .chunks(per_thread)
                .map(|chunk| {
                    scope.spawn(move || {
                        chunk
                            .iter()
                            .map(|file| {
                                let reading = repository.text(file).map_or_else(
                                    || {
                                        Err(Unreadable {
                                            line: 0,
                                            why: "the file does not read".to_owned(),
                                        })
                                    },
                                    |text| rust_source::read(&text),
                                );
                                (file.path.clone(), reading)
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            running
                .into_iter()
                .flat_map(|handle| handle.join().unwrap_or_default())
                .collect()
        });
    let mut included: BTreeSet<String> = BTreeSet::new();
    for (path, reading) in &readings {
        report(path, reading, found);
        if let Ok(reading) = reading {
            for target in &reading.included {
                if let Some(target) = beside(path, target)
                    && repository.file(&target).is_none()
                {
                    included.insert(target);
                }
            }
        }
    }
    // A file an `include!` brings in is code too, wherever it lies.
    for path in included {
        if let Ok(text) = std::fs::read_to_string(repository.root.join(&path)) {
            report(&path, &rust_source::read(&text), found);
        }
    }
}

/// Reports what the reading of `path` found: one error per finding, with its line.
fn report(path: &str, reading: &Result<rust_source::Reading, Unreadable>, found: &mut Found) {
    let reading = match reading {
        Ok(reading) => reading,
        Err(unreadable) => {
            found.error(
                "rust-unreadable",
                path,
                unreadable.line,
                format!(
                    "the file does not read as Rust, so the check cannot clear it: {}",
                    unreadable.why
                ),
            );
            return;
        }
    };
    for hatch in &reading.hatches {
        found.error(
            hatch.kind,
            path,
            hatch.line,
            format!(
                "{}: unsafe or an escape hatch outside an allowed boundary crate",
                hatch.what
            ),
        );
    }
}

/// The path, relative to the root, of `target` written in the file at `path`.
fn beside(path: &str, target: &str) -> Option<String> {
    let folder = Path::new(path).parent().unwrap_or(Path::new(""));
    let mut plain = PathBuf::new();
    for component in folder.join(target).components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !plain.pop() {
                    return None;
                }
            }
            Component::Normal(part) => plain.push(part),
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(
        plain
            .components()
            .map(|component| component.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/"),
    )
}

/// Whether `path` is a configuration of Cargo: `.cargo/config` or `.cargo/config.toml`,
/// anywhere, its names compared without case.
fn is_cargo_configuration(path: &str) -> bool {
    let mut parts = path.rsplit('/');
    let (Some(name), Some(folder)) = (parts.next(), parts.next()) else {
        return false;
    };
    folder.eq_ignore_ascii_case(CARGO_FOLDER)
        && CARGO_CONFIGURATIONS
            .iter()
            .any(|configuration| configuration.eq_ignore_ascii_case(name))
}

/// Refuses each text of a configuration of Cargo that lowers a lint level: `-A`, `--allow` or
/// `--cap-lints`, at the start of the text or after a character that cannot stand in an option.
fn cargo_configuration(repository: &Repository, file: &File, found: &mut Found) {
    let Some(text) = repository.text(file) else {
        return;
    };
    let document = match Document::read(&text) {
        Ok(document) => document,
        Err(error) => {
            found.error(
                "cargo-configuration-unreadable",
                &file.path,
                error.line,
                format!("the configuration of Cargo is not TOML: {}", error.message),
            );
            return;
        }
    };
    for entry in &document.entries {
        if entry.value.texts().into_iter().any(lowers_lints) {
            found.error(
                "lowered-lint",
                &file.path,
                entry.line,
                "a lint level lowered in a configuration of Cargo (-A, --allow or --cap-lints)"
                    .to_owned(),
            );
        }
    }
}

/// Whether `text` holds an option that lowers a lint level.
fn lowers_lints(text: &str) -> bool {
    LOWERING_OPTIONS.iter().any(|option| {
        text.match_indices(option).any(|(at, _)| {
            at == 0
                || text
                    .as_bytes()
                    .get(at - 1)
                    .is_some_and(|byte| !is_identifier_char(char::from(*byte)))
        })
    })
}

/// Refuses a byte order mark in front of a manifest, and, when `checked_lints`, lints that are
/// not the workspace's. A member of the workspace takes the workspace's lints and sets none of
/// its own: it has a table `lints` that holds `workspace = true` and nothing else. A project
/// with a workspace of its own (a bench outside the engine's) declares its lints, `unsafe_code`
/// at `forbid` or `deny`, in `lints.rust`, or in `workspace.lints.rust` with
/// `lints.workspace = true`; a virtual manifest (no package, no code of its own) needs only
/// `workspace.lints.rust`.
fn manifest(repository: &Repository, file: &File, checked_lints: bool, found: &mut Found) {
    let Some(text) = repository.text(file) else {
        return;
    };
    let document = match Document::read(&text) {
        Ok(document) => document,
        Err(error) => {
            found.error(
                "manifest-unreadable",
                &file.path,
                error.line,
                format!("the manifest is not TOML: {}", error.message),
            );
            return;
        }
    };
    if document.byte_order_mark {
        found.error(
            "bom-in-manifest",
            &file.path,
            1,
            "a byte order mark in front of the manifest: Cargo takes it, the checks must not \
             depend on it; save the file without it"
                .to_owned(),
        );
    }
    if !checked_lints {
        return;
    }
    if let Some((kind, message)) = lints_fault(&document) {
        found.error(kind, &file.path, 0, message.to_owned());
    }
}

/// What is wrong with the lints of a manifest, if anything.
fn lints_fault(document: &Document) -> Option<(&'static str, &'static str)> {
    let own_workspace = document.holds(&["workspace"]);
    // `project` is the former name of `package`.
    let package = document.holds(&["package"]) || document.holds(&["project"]);
    let lints_table = document.holds(&["lints"]);
    let inherits = document.value(&["lints", "workspace"]) == Some(&Value::Boolean(true));
    let own_keys = document.entries_under(&["lints"]).any(|entry| {
        entry.path.len() != 2 || entry.path.get(1).is_none_or(|key| key != "workspace")
    }) || document
        .tables
        .iter()
        .any(|table| table.len() > 1 && table.first().is_some_and(|key| key == "lints"));
    let kept_level = |path: &[&str]| {
        document.value(path).is_some_and(|value| match value {
            Value::Text(level) => KEPT_LEVELS.contains(&level.as_str()),
            _ => false,
        })
    };
    let kept_in = |prefix: &[&str]| {
        let mut level = prefix.to_vec();
        level.push("unsafe_code");
        let plain = kept_level(&level);
        level.push("level");
        plain || kept_level(&level)
    };
    let kept_by_workspace = kept_in(&["workspace", "lints", "rust"]);
    // The workspace's lints apply to the project's own code only through the inheritance; a
    // virtual manifest has no code of its own.
    let kept = kept_in(&["lints", "rust"]) || (kept_by_workspace && (inherits || !package));
    // The lints a workspace gives its members keep `unsafe_code` too, when they name it: its
    // members would take a lower level without a word.
    let members_weakened =
        document.holds(&["workspace", "lints", "rust", "unsafe_code"]) && !kept_by_workspace;
    if own_workspace {
        let declared = lints_table || document.holds(&["workspace", "lints"]);
        return (!(declared && kept) || members_weakened).then_some((
            "own-workspace-lints",
            "a project outside the workspace declares its lints, with unsafe_code at \"forbid\" \
             or \"deny\"",
        ));
    }
    if !lints_table {
        return Some((
            "lints-not-inherited",
            "no [lints] table: the crate does not take the workspace's lints (workspace = true)",
        ));
    }
    (!inherits || own_keys).then_some((
        "own-lints",
        "the crate sets lints of its own: its [lints] table holds workspace = true and nothing \
         else",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fault(text: &str) -> Option<&'static str> {
        Document::read(text)
            .map(|document| lints_fault(&document).map(|(kind, _)| kind))
            .unwrap_or(Some("unreadable"))
    }

    #[test]
    fn the_lints_of_a_manifest_are_read_in_every_form() {
        let member = "[package]\nname = \"probe\"\n";
        for lints in [
            "[lints]\nworkspace = true\n",
            "lints = { workspace = true }\n",
            "lints.workspace = true\n",
        ] {
            let text = if lints.starts_with('[') {
                format!("{member}{lints}")
            } else {
                format!("{lints}{member}")
            };
            assert_eq!(fault(&text), None, "{text}");
        }
        assert_eq!(fault(member), Some("lints-not-inherited"));
        assert_eq!(
            fault(&format!(
                "{member}[lints]\nworkspace = true\n[lints.rust]\nx = \"warn\"\n"
            )),
            Some("own-lints")
        );
        // A workspace declared only by its lints is a workspace of its own.
        assert_eq!(
            fault(&format!(
                "{member}[workspace.lints.rust]\nunsafe_code = \"allow\"\n"
            )),
            Some("own-workspace-lints")
        );
        assert_eq!(
            fault("[workspace]\n[workspace.lints.rust]\nunsafe_code = \"forbid\"\n"),
            None
        );
        assert_eq!(
            fault(&format!(
                "{member}[workspace]\n[workspace.lints.rust]\nunsafe_code = {{ level = \"deny\" }}\n\
                 [lints]\nworkspace = true\n"
            )),
            None
        );
        assert_eq!(
            fault(&format!(
                "{member}[workspace]\n[workspace.lints.rust]\nunsafe_code = \"forbid\"\n"
            )),
            Some("own-workspace-lints")
        );
    }

    #[test]
    fn the_files_of_rust_are_shared_among_the_cores() {
        assert_eq!(files_per_thread(900, 12), 75);
        assert_eq!(files_per_thread(900, 1), 900);
        // Never fewer files a thread than the floor, nor a division by no core.
        assert_eq!(files_per_thread(40, 12), FEWEST_FILES_PER_THREAD);
        assert_eq!(files_per_thread(40, 0), 40);
    }

    #[test]
    fn a_lowered_lint_is_seen_in_a_text() {
        assert!(lowers_lints("-Awarnings"));
        assert!(lowers_lints("-C opt-level=3 --cap-lints warn"));
        assert!(!lowers_lints("-Ctarget-cpu=native"));
        assert!(!lowers_lints("x-A"));
    }

    #[test]
    fn an_included_path_is_read_beside_its_file() {
        assert_eq!(beside("a/b/c.rs", "../d.rs").as_deref(), Some("a/d.rs"));
        assert_eq!(beside("c.rs", "../d.rs"), None);
    }
}
