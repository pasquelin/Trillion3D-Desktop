//! Section 7, clean code (DEC-042, DEC-083, DEC-086): no `unsafe` outside the boundary crates
//! the agent leading the work package lists in `tools/frontieres-autorisees.txt`, once the case
//! for it is made, and nothing that gets around the compiler, in all the Rust of the
//! repository; no lint level lowered by a configuration of Cargo; every member of the workspace
//! takes the workspace's lints and sets none of its own; no byte order mark in front of a
//! manifest.
//!
//! The handles a module opens and publishes through (`ModuleOpener`, `FactOutbox`) are not
//! `Sync`, so that no step holds them: a lock, a queue between threads, a cell set once or a
//! variable of a thread would make them shareable again, and that is refused outside the tests.
//!
//! The origin a setting declares (`origin = "…"`) names no document of `docs/` the repository
//! does not list: the reason of a default is read there. The boundary crates are held to it too.
//!
//! The list of the boundary crates is read before the pass. The pass gives the section each file
//! of Rust, each configuration of Cargo and each manifest. The files these files of
//! Rust bring in (`include!`, `#[path]`, `mod`) and the pass does not read, ignored by git or of a
//! boundary crate, are read once it is done, with those they bring in themselves: they are
//! compiled outside the boundary crates too. One that only a place outside the repository may hold
//! is refused.

use std::collections::BTreeSet;

use super::{CRATES, DOCS, Found, beside, in_bench_results, in_crate, is_manifest};
use crate::layout::{
    LINE_COMMENT, MARKDOWN_EXTENSION, RUST_EXTENSION, RUST_FILE_SUFFIX, has_extension,
};
use crate::repository::{File, Repository};
use crate::rust_source::{self, Brought, Unreadable, Way};
use crate::text::{is_blank_or_comment, numbered_lines};
use crate::toml_document::{Document, Value};
use crate::words::is_identifier_char;

/// The list of the boundary crates.
pub const BOUNDARY_LIST: &str = "tools/frontieres-autorisees.txt";
/// What starts a comment line of the list.
const LIST_COMMENT: &str = "#";
/// The manifest of the root, which sets the lints of the workspace.
const ROOT_MANIFEST: &str = crate::layout::MANIFEST;
/// The folder of the configuration of Cargo, and the names of its file.
const CARGO_FOLDER: &str = ".cargo";
const CARGO_CONFIGURATIONS: &[&str] = &["config", "config.toml"];
/// The options of the compiler that lower a lint level; `--cap-lints` and `--force-warn` lower
/// even a `forbid`. `-W` and `--warn` stay allowed: they also raise a lint.
const LOWERING_OPTIONS: &[&str] = &["-A", "--allow", "--cap-lints", "--force-warn"];
/// The levels of `unsafe_code` a project outside the workspace may keep.
const KEPT_LEVELS: &[&str] = &["forbid", "deny"];

/// The handles of a module that no step may hold (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md §3.7).
const MODULE_HANDLES: &[&str] = &["ModuleOpener", "FactOutbox"];
/// What makes a value that is `Send` shareable between threads, written on the same line as a
/// handle of a module.
const SHAREABLE: &[&str] = &[
    "Mutex<",
    "RwLock<",
    "OnceLock<",
    "LazyLock<",
    "thread_local!",
    "BoundedQueue<",
    "Sender<",
    "Receiver<",
];
/// What a path of the tests holds: a handle may be kept in a lock there, off any step.
const TESTS_FOLDER: &str = "/tests/";

/// What the section knows before the pass: the boundary crates.
pub struct Setup {
    boundaries: BTreeSet<String>,
}

/// What the pass gives the section: the files brought in that it does not read, by path.
#[derive(Default)]
pub struct Gathered {
    brought: BTreeSet<String>,
}

impl Gathered {
    /// Adds what a later run of files gave.
    pub fn merge(&mut self, later: Gathered) {
        self.brought.extend(later.brought);
    }
}

/// Reads the list of the boundary crates, `list` (`None`: absent, no crate is one); a crate it
/// names that does not exist is an error.
pub fn set_up(repository: &Repository, list: Option<&str>, found: &mut Found) -> Setup {
    let mut boundaries = BTreeSet::new();
    for (number, line) in numbered_lines(list.unwrap_or_default()) {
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
        boundaries.insert(name.to_owned());
    }
    Setup { boundaries }
}

impl Setup {
    /// Whether `file` lies outside the boundary crates.
    fn outside_boundaries(&self, file: &File) -> bool {
        in_crate(&file.path).is_none_or(|(name, _)| !self.boundaries.contains(name))
    }

    /// Whether `file` is a file of Rust the section holds to all its rules: outside the boundary
    /// crates.
    fn is_rust(&self, file: &File) -> bool {
        is_any_rust(file) && self.outside_boundaries(file)
    }

    /// Whether the section reads the text of `file`: Rust, a configuration of Cargo, a manifest
    /// outside the results of the benches.
    pub fn reads(&self, file: &File) -> bool {
        is_any_rust(file) || is_cargo_configuration(&file.path) || is_checked_manifest(file)
    }

    /// Refuses what `text`, the text of `file` (`None`: unread), holds; notes the files it
    /// brings in that the pass does not read.
    pub fn file(
        &self,
        repository: &Repository,
        file: &File,
        text: Option<&str>,
        found: &mut Found,
        gathered: &mut Gathered,
    ) {
        if self.is_rust(file) {
            gathered
                .brought
                .extend(self.rust(repository, &file.path, text, found));
        }
        let Some(text) = text else {
            return;
        };
        if is_any_rust(file)
            && !self.is_rust(file)
            && let Ok(reading) = rust_source::read(text)
        {
            missing_documents(repository, &file.path, &reading, found);
        }
        if is_cargo_configuration(&file.path) {
            cargo_configuration(file, text, found);
        }
        if is_checked_manifest(file) {
            let checked_lints = file.path != ROOT_MANIFEST && self.outside_boundaries(file);
            manifest(file, text, checked_lints, found);
        }
    }

    /// Refuses what `text`, the text of the file of Rust at `path` (`None`: unread), holds: the
    /// paths of the files it brings in that the pass does not read. The origins of a boundary crate
    /// are left to the pass, which reads them (`file`).
    fn rust(
        &self,
        repository: &Repository,
        path: &str,
        text: Option<&str>,
        found: &mut Found,
    ) -> Vec<String> {
        let reading = text.map_or_else(
            || {
                Err(Unreadable {
                    line: 0,
                    why: "the file does not read".to_owned(),
                })
            },
            rust_source::read,
        );
        report(path, &reading, found);
        let of_a_boundary = listed(repository, path).is_some_and(|file| !self.is_rust(file));
        if let Ok(reading) = &reading
            && !of_a_boundary
        {
            missing_documents(repository, path, reading, found);
        }
        if let Some(text) = text
            && !path.contains(TESTS_FOLDER)
        {
            shared_handles(path, text, found);
        }
        let mut unread = Vec::new();
        for brought in reading.iter().flat_map(|reading| &reading.brought) {
            let places = places_of(path, brought);
            let inside: Vec<&String> = places.iter().flatten().collect();
            let is_file = |place: &str| repository.root.join(place).is_file();
            if inside.len() < places.len() && !inside.iter().any(|place| is_file(place)) {
                found.error(
                    "rust-outside-repository",
                    path,
                    brought.line,
                    format!(
                        "`{}`, a file outside the repository, is brought in: the check cannot \
                         clear it",
                        brought.target
                    ),
                );
            }
            unread.extend(places.into_iter().flatten().filter(|place| {
                let read_by_the_pass =
                    listed(repository, place).is_some_and(|file| self.is_rust(file));
                !read_by_the_pass && is_file(place)
            }));
        }
        unread
    }
}

/// Reads, once the pass is done, the files brought in that it did not read, then those they bring
/// in: they are code too, wherever they lie.
pub fn conclude(setup: &Setup, repository: &Repository, gathered: &Gathered, found: &mut Found) {
    let mut seen = gathered.brought.clone();
    let mut pending: Vec<String> = gathered.brought.iter().rev().cloned().collect();
    while let Some(path) = pending.pop() {
        let text = std::fs::read_to_string(repository.root.join(&path)).ok();
        for brought in setup.rust(repository, &path, text.as_deref(), found) {
            if seen.insert(brought.clone()) {
                pending.push(brought);
            }
        }
    }
}

/// The file the repository lists at `path`.
fn listed<'r>(repository: &'r Repository, path: &str) -> Option<&'r File> {
    repository.files.get(repository.place(path)?)
}

/// Whether `file` is a file of Rust, of a boundary crate or not.
fn is_any_rust(file: &File) -> bool {
    file.extension() == Some(RUST_EXTENSION)
}

/// Refuses each document of `docs/` an origin of `reading`, the file of Rust at `path`, names and
/// the repository does not list.
fn missing_documents(
    repository: &Repository,
    path: &str,
    reading: &rust_source::Reading,
    found: &mut Found,
) {
    for origin in &reading.origins {
        for document in documents_named(&origin.text) {
            if repository.place(document).is_none() {
                found.error(
                    "origin-document-missing",
                    path,
                    origin.line,
                    format!(
                        "the origin of a setting names a document the repository does not hold \
                         ({document})"
                    ),
                );
            }
        }
    }
}

/// Whether `file` is a manifest the section reads: outside the results of the benches.
fn is_checked_manifest(file: &File) -> bool {
    is_manifest(file.name()) && !in_bench_results(&file.path)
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

/// Refuses each line of `text` that puts a handle of a module in what makes it shareable.
fn shared_handles(path: &str, text: &str, found: &mut Found) {
    for (number, line) in numbered_lines(text) {
        if shares_a_handle(line) {
            found.error(
                "module-handle-shared",
                path,
                number,
                "a handle of a module (ModuleOpener, FactOutbox) in a lock, a queue, a cell set \
                 once or a variable of a thread: a step could reach it; keep it in the module's \
                 own value, or on one of its threads"
                    .to_owned(),
            );
        }
    }
}

/// Whether `line`, outside a comment, names a handle of a module and what makes it shareable.
fn shares_a_handle(line: &str) -> bool {
    let code = line.trim_start();
    !code.starts_with(LINE_COMMENT)
        && MODULE_HANDLES.iter().any(|handle| code.contains(handle))
        && SHAREABLE.iter().any(|shareable| code.contains(shareable))
}

/// The places, relative to the root, where the compiler may look for what the file at `path`
/// brings in as `brought`, `None` for one outside the repository. A module, and a path written
/// inside modules of the file, start from its folder when the file is the root of a crate, a
/// `mod.rs` or itself reached by a `#[path]`, from the folder of its own name otherwise: which it
/// is, the file does not say, so both are looked at.
fn places_of(path: &str, brought: &Brought) -> Vec<Option<String>> {
    let names = match brought.way {
        Way::Include | Way::Path => vec![brought.target.clone()],
        Way::Module => vec![
            format!("{}{RUST_FILE_SUFFIX}", brought.target),
            format!("{}/mod{RUST_FILE_SUFFIX}", brought.target),
        ],
    };
    let beside_the_file = match brought.way {
        Way::Include => true,
        Way::Path => brought.inside.is_empty(),
        Way::Module => false,
    };
    if beside_the_file {
        return names.iter().map(|name| beside(path, name)).collect();
    }
    let own_name = path.strip_suffix(RUST_FILE_SUFFIX).unwrap_or(path);
    let own_name = own_name.rsplit('/').next().unwrap_or(own_name);
    let inside: String = brought
        .inside
        .iter()
        .map(|module| format!("{module}/"))
        .collect();
    names
        .iter()
        .flat_map(|name| {
            [
                format!("{inside}{name}"),
                format!("{own_name}/{inside}{name}"),
            ]
        })
        .map(|target| beside(path, &target))
        .collect()
}

/// The files of Markdown under `docs/` that `text` names by their path from the root: a path runs
/// over letters, digits, `.`, `_`, `-` and `/`, without the `.` that ends a sentence. The path of
/// a folder, or the end of a longer path, is none.
fn documents_named(text: &str) -> impl Iterator<Item = &str> {
    let in_path = |character: char| character.is_alphanumeric() || "._-/".contains(character);
    text.split(move |character: char| !in_path(character))
        .map(|word| word.trim_end_matches('.'))
        .filter(|word| {
            has_extension(word, MARKDOWN_EXTENSION)
                && word
                    .strip_prefix(DOCS)
                    .is_some_and(|rest| rest.starts_with('/'))
        })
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
/// `--cap-lints` or `--force-warn`, at the start of the text or after a character that cannot
/// stand in an option.
fn cargo_configuration(file: &File, text: &str, found: &mut Found) {
    let document = match Document::read(text) {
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
                "a lint level lowered in a configuration of Cargo (-A, --allow, --cap-lints or \
                 --force-warn)"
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
fn manifest(file: &File, text: &str, checked_lints: bool, found: &mut Found) {
    let document = match Document::read(text) {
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
        // Any key but `lints.workspace` itself.
        !matches!(entry.path.as_slice(), [_, key] if key == "workspace")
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
    fn a_lowered_lint_is_seen_in_a_text() {
        assert!(lowers_lints("-Awarnings"));
        assert!(lowers_lints("-C opt-level=3 --cap-lints warn"));
        assert!(!lowers_lints("-Ctarget-cpu=native"));
        assert!(!lowers_lints("x-A"));
    }

    #[test]
    fn a_module_handle_made_shareable_is_seen() {
        // The lines are made here, so that this file never holds one the check refuses.
        let &[opener, outbox] = MODULE_HANDLES else {
            panic!("the two handles of a module");
        };
        let locked = format!("static KEPT: {}Option<{opener}>> = None;", SHAREABLE[0]);
        assert!(shares_a_handle(&locked));
        assert!(shares_a_handle(&format!(
            "    outbox: {}{outbox}>,",
            SHAREABLE[2]
        )));
        assert!(!shares_a_handle(&format!("    opener: {opener},")));
        assert!(!shares_a_handle(&format!(
            "    table: {}Vec<u32>>,",
            SHAREABLE[0]
        )));
        assert!(!shares_a_handle(&format!("// {locked}")));
    }

    #[test]
    fn the_documents_an_origin_names_are_read() {
        let named = |text: &str| documents_named(text).map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(
            named("reasoning: the rule (docs/a/001-b.md §3), then docs/c.md. See docs/d_é.md; end"),
            ["docs/a/001-b.md", "docs/c.md", "docs/d_é.md"]
        );
        for none in [
            "reasoning: docs/a, docs/a.rs and a.md",
            "trillion3d: web/docs/a.md, or docsa/b.md",
            "to_measure: docs/a.mdx",
        ] {
            assert!(named(none).is_empty(), "{none}");
        }
    }
}
