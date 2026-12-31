//! The files the crates of a package start from, as Cargo finds them, written once: no file
//! declares a root, and its modules lie beside it. The walk of the modules, the rule of the
//! sources of the crate graph and the check of the build settings read it here.
//!
//! The rule is Cargo's (the Cargo Book, « Package layout » and « Configuring a target »): the
//! places where it looks by itself, and the file the manifest gives a target by `path`, or the
//! build script by `build`, wherever it lies.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use conformity_check::toml_document::{Document, Value};

use super::MODULE_FOLDER_FILES;
use crate::bench_projects::plain_relative;
use crate::math_api::SOURCE_FOLDER;
use crate::workspace::MANIFEST;

/// The root of a library, in `src`.
pub(super) const LIBRARY_ROOT: &str = "lib.rs";

/// The root of a program, in `src`.
pub(super) const PROGRAM_ROOT: &str = "main.rs";

/// The folder of the programs of a package, in its `src`, whose every file is the root of one.
const PROGRAMS_FOLDER: &str = "bin";

/// Fixed (standard): the folders directly in a package whose every file of Rust is the root of
/// a crate (a test, a bench, an example), as is the `main.rs` of each folder directly in them.
pub(crate) const CRATE_ROOT_FOLDERS: &[&str] = &["tests", "benches", "examples"];

/// Fixed (standard): the build script of a package, beside its manifest: the root of a crate.
pub(crate) const BUILD_SCRIPT: &str = "build.rs";

/// The table of a manifest that declares a package, and its key that names the build script.
const PACKAGE_TABLE: &str = "package";
const BUILD_KEY: &str = "build";

/// The table of a manifest that configures the library, and those of its other targets, each
/// an array of tables.
const LIBRARY_TABLE: &str = "lib";
const TARGET_TABLES: &[&str] = &["bin", "example", "test", "bench"];

/// The key of a target that names the file it starts from.
const PATH_KEY: &str = "path";

/// The roots of the crates of some packages.
#[derive(Debug, Default)]
pub(crate) struct CrateRoots {
    /// The folders that hold the manifest of a package.
    packages: HashSet<PathBuf>,
    /// The files these manifests name.
    named: HashSet<PathBuf>,
}

impl CrateRoots {
    /// Those of the packages that hold `files`: for each file, the nearest manifest above it, each
    /// read once.
    pub(crate) fn around(files: &[PathBuf]) -> Self {
        let mut roots = Self::default();
        let mut seen: HashSet<&Path> = HashSet::new();
        for file in files {
            for folder in file.ancestors().skip(1) {
                if !seen.insert(folder) || roots.read(folder) {
                    break;
                }
            }
        }
        roots
    }

    /// Those of the package whose manifest lies in `folder`.
    pub(crate) fn of_package(folder: &Path) -> Self {
        let mut roots = Self::default();
        roots.read(folder);
        roots
    }

    /// Reads the manifest in `folder`, if it holds one, and says so. That of a workspace alone,
    /// without a `[package]`, gives Cargo nothing to build there. One that does not read is taken
    /// for a package: Cargo refuses it itself.
    fn read(&mut self, folder: &Path) -> bool {
        let Ok(text) = fs::read_to_string(folder.join(MANIFEST)) else {
            return false;
        };
        let manifest = Document::read(&text);
        if let Ok(manifest) = &manifest {
            if !manifest.holds(&[PACKAGE_TABLE]) {
                return true;
            }
            self.named.extend(named_by(manifest).iter().map(|named| {
                let place = folder.join(named);
                // Its `.` and `..` resolved as written: it is compared with the files read.
                plain_relative(Path::new(""), &place).unwrap_or(place)
            }));
        }
        self.packages.insert(folder.to_path_buf());
        true
    }

    /// The files the manifests name.
    pub(crate) fn named(&self) -> impl Iterator<Item = &PathBuf> {
        self.named.iter()
    }

    /// Whether `file` is the root of a crate: one a manifest names; the `lib.rs` or the `main.rs`
    /// of a `src`; a file directly in `src/bin`, or directly in the `tests`, `benches` or
    /// `examples` of a package; the `main.rs` of a folder directly in one of them; the `build.rs`
    /// beside the manifest of a package.
    pub(crate) fn holds(&self, file: &Path) -> bool {
        if self.named.contains(file) {
            return true;
        }
        let (Some(name), Some(folder)) = (file.file_name(), file.parent()) else {
            return false;
        };
        let is_named = |place: &Path, wanted: &str| place.file_name().is_some_and(|n| n == wanted);
        let is_package = |place: &Path| self.packages.contains(place);
        let roots_folder = |place: &Path| {
            (is_named(place, PROGRAMS_FOLDER)
                && place.parent().is_some_and(|up| is_named(up, SOURCE_FOLDER)))
                || (CRATE_ROOT_FOLDERS.iter().any(|held| is_named(place, held))
                    && place.parent().is_some_and(is_package))
        };
        roots_folder(folder)
            || (name == PROGRAM_ROOT && folder.parent().is_some_and(roots_folder))
            || ((name == LIBRARY_ROOT || name == PROGRAM_ROOT) && is_named(folder, SOURCE_FOLDER))
            || (name == BUILD_SCRIPT && is_package(folder))
    }

    /// Whether the modules of `file` lie in its own folder, not in a folder of its name beside it:
    /// a `mod.rs`, a `lib.rs` or a `main.rs` wherever it lies (a file read alone, outside a
    /// package, is taken for a root), or the root of a crate ([`Self::holds`]).
    pub(crate) fn modules_beside(&self, file: &Path) -> bool {
        file.file_name()
            .is_some_and(|name| MODULE_FOLDER_FILES.iter().any(|held| name == *held))
            || self.holds(file)
    }

    /// The files that may be the module of `folder` from inside it: its `mod.rs`, its `lib.rs`,
    /// its `main.rs`, and the roots a manifest names there.
    pub(super) fn modules_of(&self, folder: &Path) -> Vec<PathBuf> {
        let mut named: Vec<PathBuf> = self
            .named
            .iter()
            .filter(|root| root.parent() == Some(folder))
            .cloned()
            .collect();
        named.sort_unstable();
        MODULE_FOLDER_FILES
            .iter()
            .map(|own| folder.join(own))
            .chain(named)
            .collect()
    }
}

/// The files `manifest` names for its targets and its build script, as it writes them, in every
/// form TOML has for them.
fn named_by(manifest: &Document) -> Vec<&str> {
    let mut named = Vec::new();
    for entry in &manifest.entries {
        let keys: Vec<&str> = entry.path.iter().map(String::as_str).collect();
        match keys.as_slice() {
            [LIBRARY_TABLE, PATH_KEY] | [PACKAGE_TABLE, BUILD_KEY] => {
                named.extend(entry.value.texts());
            }
            [table, _, PATH_KEY] if TARGET_TABLES.contains(table) => {
                named.extend(entry.value.as_text());
            }
            // `bin = [{ name = "a", path = "a.rs" }]`.
            [table] if TARGET_TABLES.contains(table) => {
                if let Value::List(targets) = &entry.value {
                    for target in targets {
                        if let Value::Table(entries) = target {
                            let path = entries.iter().find(|entry| entry.path == [PATH_KEY]);
                            named.extend(path.and_then(|entry| entry.value.as_text()));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    named
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TemporaryDirectory;

    /// The root of a target lies where the manifest says, in every form it is written in; the
    /// places where Cargo looks by itself stay roots.
    #[test]
    fn a_root_lies_where_the_manifest_says() {
        let directory = TemporaryDirectory::create("crate-roots-named");
        directory.write(
            "a/Cargo.toml",
            "bin = [{ name = \"b\", path = \"src/b.rs\" }]\n\
             [package]\nname = \"a\"\nbuild = \"make/script.rs\"\n\
             [lib]\npath = \"./src/start.rs\"\n\
             [[test]]\nname = \"t\"\npath = \"checks/t.rs\"\n\
             [[example]]\nname = \"e\"\npath = \"../shared/e.rs\"\n\
             [dependencies]\nc = { path = \"src/other.rs\" }\n",
        );
        let place = |file: &str| directory.path().join(file);
        let roots = CrateRoots::around(&[place("a/src/deep/x.rs")]);
        for root in [
            "a/src/b.rs",
            "a/make/script.rs",
            "a/src/start.rs",
            "a/checks/t.rs",
            "shared/e.rs",
            "a/src/lib.rs",
            "a/src/bin/p.rs",
            "a/tests/i.rs",
            "a/tests/i/main.rs",
            "a/build.rs",
        ] {
            assert!(roots.holds(&place(root)), "{root}");
            assert!(roots.modules_beside(&place(root)), "{root}");
        }
        for file in ["a/src/other.rs", "a/src/deep/x.rs", "a/tests/i/y.rs"] {
            assert!(!roots.holds(&place(file)), "{file}");
        }
        assert!(roots.modules_beside(&place("a/src/deep").join("mod.rs")));
    }

    /// The manifest of a workspace alone makes no package of its folder: the files of a `tests`
    /// beside it are the roots of no crate.
    #[test]
    fn a_folder_beside_the_manifest_of_a_workspace_alone_holds_no_root() {
        let directory = TemporaryDirectory::create("crate-roots-virtual");
        directory.write("group/Cargo.toml", "[workspace]\nmembers = []\n");
        directory.write("package/Cargo.toml", "[package]\nname = \"a\"\n");
        let place = |file: &str| directory.path().join(file);
        let files = ["group", "package"].map(|folder| place(folder).join("tests/one.rs"));
        let roots = CrateRoots::around(&files);
        assert!(!roots.holds(&files[0]) && !roots.holds(&place("group/build.rs")));
        assert!(roots.holds(&files[1]) && roots.holds(&place("package/build.rs")));
    }
}
