//! The configuration files Cargo merges for a build, found here once for the benches and for the
//! build-time tool (`xtask`): the one of the folder it starts in, those of the folders above, then
//! the one of its home (<https://doc.rust-lang.org/cargo/reference/config.html>). And what those
//! outside the repository say of a build. A bench gives its profile and
//! its level by `--config`, which pass before them all; a compiler, options of a target or a
//! profile of one package given there would still change its builds: the result says them.

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::toml_document::Document;

/// Fixed (format of Cargo): the tables and the keys of a configuration that change what a build
/// compiles.
const CHANGING_TABLES: &[&str] = &[
    "build",
    "env",
    "include",
    PATCH_TABLE,
    "paths",
    "profile",
    "target",
    "unstable",
];
/// Fixed (format of Cargo): the keys of those tables that choose only where a build writes and how
/// many of its jobs run at once.
const PLACING_KEYS: &[&str] = &["build.build-dir", "build.jobs", "build.target-dir"];
/// Fixed (format of Cargo): the table that puts a source of a package in place of another.
const PATCH_TABLE: &str = "patch";
/// Fixed (format of Cargo): directory, in the workspace root and in each directory above it, where
/// Cargo looks for configuration. In the home directory, it is also the default home of Cargo.
pub const CARGO_CONFIGURATION_DIRECTORY: &str = ".cargo";

/// Fixed (format of Cargo): the names Cargo accepts for a configuration file, the one it takes
/// first: when a directory holds both, Cargo reads the file without the extension, and only that
/// one.
const CARGO_CONFIGURATION_FILES: &[&str] = &["config", "config.toml"];

/// Fixed (format of Cargo): variable that names the home of Cargo, where its user-wide
/// configuration lives.
pub const CARGO_HOME_VARIABLE: &str = "CARGO_HOME";

/// Where a configuration file of Cargo lies, for a build started at a root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CargoConfigurationPlace {
    /// In the configuration directory of the root (`0`), or of the directory that many
    /// levels above it.
    Above(usize),
    /// In the home of Cargo.
    CargoHome,
}

/// A configuration file Cargo merges for a build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CargoConfigurationFile {
    /// The file.
    pub path: PathBuf,
    /// Its name in its directory: `config` or `config.toml`; for a file one of them includes,
    /// its path as the including file writes it.
    pub name: String,
    /// Where it lies, or where the file that includes it does.
    pub place: CargoConfigurationPlace,
}

/// The home of Cargo: the directory its variable names, or the configuration directory
/// of the home directory.
pub fn cargo_home() -> Option<PathBuf> {
    env::var_os(CARGO_HOME_VARIABLE)
        .map(PathBuf::from)
        .or_else(|| env::home_dir().as_deref().map(default_cargo_home))
}

/// Where Cargo makes its home when its variable is not set: the configuration directory
/// of the home directory `home`.
pub fn default_cargo_home(home: &Path) -> PathBuf {
    home.join(CARGO_CONFIGURATION_DIRECTORY)
}

/// The configuration files Cargo merges for a build started at `root`, as Cargo finds
/// them, the one that wins first: those of `root` and of every directory above it, nearest
/// first, then the one of `cargo_home`, the home of Cargo, the files they include left out. A home
/// that is itself one of those directories, by any name of it, is listed once, in its place, as the
/// home. A relative home is relative to `root`, where the build runs.
pub fn configuration_files(root: &Path, cargo_home: Option<&Path>) -> Vec<CargoConfigurationFile> {
    let resolved = |path: PathBuf| fs::canonicalize(&path).unwrap_or(path);
    let cargo_home = cargo_home.map(|home| root.join(home));
    let resolved_home = cargo_home.clone().map(resolved);
    let mut found = Vec::new();
    let mut list = |directory: &Path, place| {
        if let Some(name) = CARGO_CONFIGURATION_FILES
            .iter()
            .find(|name| directory.join(name).is_file())
        {
            let file = CargoConfigurationFile {
                path: directory.join(name),
                name: (*name).to_owned(),
                place,
            };
            found.push(file);
        }
    };
    let mut home_is_above = false;
    for (depth, directory) in root.ancestors().enumerate() {
        let directory = directory.join(CARGO_CONFIGURATION_DIRECTORY);
        if resolved_home
            .as_ref()
            .is_some_and(|home| resolved(directory.clone()) == *home)
        {
            home_is_above = true;
            list(&directory, CargoConfigurationPlace::CargoHome);
        } else {
            list(&directory, CargoConfigurationPlace::Above(depth));
        }
    }
    if let Some(home) = cargo_home.filter(|_| !home_is_above) {
        list(&home, CargoConfigurationPlace::CargoHome);
    }
    found
}

/// What each configuration file outside the repository at `root` gives that changes a build, `home`
/// the home of Cargo: one text per file, where it lies then the keys; a file that gives none is left
/// out, one that cannot be read is said. A file they include is told by the key `include`. No text
/// names a folder of the person: a result publishes them.
pub(crate) fn outside_configurations(root: &Path, home: Option<&Path>) -> Vec<String> {
    configuration_files(root, home)
        .iter()
        .filter_map(|file| {
            let place = match file.place {
                // The repository's own file is the one of its commit.
                CargoConfigurationPlace::Above(0) => return None,
                CargoConfigurationPlace::Above(levels) => {
                    "../".repeat(levels) + CARGO_CONFIGURATION_DIRECTORY
                }
                CargoConfigurationPlace::CargoHome => format!("${CARGO_HOME_VARIABLE}"),
            };
            let keys = fs::read_to_string(&file.path)
                .map_err(|e| e.to_string())
                .and_then(|text| changing_keys(&text));
            let said = match keys {
                Ok(keys) => keys.into_iter().collect::<Vec<_>>().join(", "),
                Err(e) => format!("cannot be read ({e})"),
            };
            (!said.is_empty()).then(|| format!("{place}/{}: {said}", file.name))
        })
        .collect()
}

/// The keys of the configuration `text` that change a build, each with its table; `patch` alone for
/// what is under it, which names the address of a source, maybe a private one.
///
/// # Errors
///
/// `text` is not TOML: where, and why.
fn changing_keys(text: &str) -> Result<BTreeSet<String>, String> {
    let document = Document::read(text).map_err(|e| e.to_string())?;
    Ok(document
        .entries
        .iter()
        .filter_map(|entry| {
            let table = entry.path.first()?.as_str();
            let key = written_key(&entry.path);
            if !CHANGING_TABLES.contains(&table) || PLACING_KEYS.contains(&key.as_str()) {
                None
            } else if table == PATCH_TABLE {
                Some(table.to_owned())
            } else {
                Some(key)
            }
        })
        .collect())
}

/// The key `path`, with its tables, in the one form a text says it, whatever form the file wrote it
/// in: a part that TOML does not take bare is between quotes (`target.'cfg(unix)'.rustflags`).
fn written_key(path: &[String]) -> String {
    let parts: Vec<String> = path
        .iter()
        .map(|part| {
            let bare = !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
            if bare {
                part.clone()
            } else if part.contains('\'') || part.contains(char::is_control) {
                format!("{part:?}")
            } else {
                format!("'{part}'")
            }
        })
        .collect();
    parts.join(".")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestFolder;

    fn keys(text: &str) -> Vec<String> {
        changing_keys(text)
            .unwrap_or_else(|e| panic!("{e}: {text}"))
            .into_iter()
            .collect()
    }

    #[test]
    fn the_keys_that_change_a_build_are_found_and_the_others_left() {
        assert_eq!(
            keys(
                "[net] # rustc = 1\nretry = 3\n[build]\njobs = 4\ntarget-dir = \"x#y\"\n\
                 rustc = \"other\"\nrustflags = [\n  \"-C\",\n  \"target-cpu=native\",\n]\n\
                 [target.'cfg(unix)']\nlinker = \"ld\"\n[alias]\nb = [\"build\"]\n"
            ),
            [
                "build.rustc",
                "build.rustflags",
                "target.'cfg(unix)'.linker"
            ]
        );
        assert_eq!(
            keys(
                "build.rustc-wrapper = \"w\"\npaths = [\"/x\"]\n[profile.release.package.\"*\"]\nopt-level = 1"
            ),
            [
                "build.rustc-wrapper",
                "paths",
                "profile.release.package.'*'.opt-level"
            ]
        );
        assert!(keys("[term]\ncolor = \"always\"\n").is_empty());
        // The address of a source is not published.
        assert_eq!(
            keys("[patch.\"https://private.invalid/x\"]\na = { path = \"b\" }"),
            ["patch"]
        );
    }

    /// A key is found in every form TOML gives it, an `=` in the name of a table or an inline table
    /// included, and said in one form; a text that is not TOML is said, never read as empty.
    #[test]
    fn every_form_of_a_key_that_changes_a_build_is_found() {
        let condition = "target.'cfg(target_os = \"macos\")'.rustflags";
        for text in [
            "[target.'cfg(target_os = \"macos\")']\nrustflags = [\"-g\"]\n",
            "[target]\n'cfg(target_os = \"macos\")'.rustflags = [\"-g\"]\n",
            "[target]\n'cfg(target_os = \"macos\")' = { rustflags = [\"-g\"] }\n",
            "target = { \"cfg(target_os = \\\"macos\\\")\" = { rustflags = \"-g\" } }\n",
        ] {
            assert_eq!(keys(text), [condition], "{text}");
        }
        assert!(changing_keys("[build\nrustc = \"other\"\n").is_err_and(|e| e.contains("line 1")));
    }

    /// What Cargo reads is never refused: a byte order mark, the ends of line of Windows, comments,
    /// lists over several lines, lists of tables, dotted keys, inline tables, dates and floats.
    #[test]
    fn a_configuration_that_cargo_reads_is_never_refused() {
        let text = "\u{feff}# above\n\
                    include = [\"a.toml\", { path = \"b.toml\", optional = true }]\n\
                    build.jobs = 4 # beside\n\
                    [target.aarch64-apple-darwin]\n\
                    rustflags = [\n  \"-C\", # inside\n  \"target-cpu=x\",\n]\n\
                    [env]\nA = { value = \"a#b\", relative = true }\nB = \"\"\"\n[build]\n\"\"\"\n\
                    [[other.list]]\nat = 2026-12-20T05:00:00Z\n[[other.list]]\nx = 1e3\n";
        for text in [text.to_owned(), text.replace('\n', "\r\n")] {
            let wanted = [
                "env.A.relative",
                "env.A.value",
                "env.B",
                "include",
                "target.aarch64-apple-darwin.rustflags",
            ];
            let found = keys(&text);
            assert!(
                wanted.iter().all(|key| found.iter().any(|k| k == key)),
                "{found:?}"
            );
            let floor = crate::floor_cpu(&text, "aarch64-apple-darwin");
            assert_eq!(floor, Ok(Some("x".to_owned())));
        }
    }

    #[test]
    fn the_files_above_the_repository_and_of_the_home_are_said_once() {
        let folder = TestFolder::new("outside-configuration");
        let above: &Path = &folder;
        let root = above.join("repository");
        let write = |file: PathBuf, text: &str| {
            let made = file.parent().is_some_and(|f| fs::create_dir_all(f).is_ok());
            assert!(made && fs::write(file, text).is_ok());
        };
        // The repository's own file is the one of its commit: not said.
        write(
            root.join(".cargo/config.toml"),
            "[build]\nrustc = \"own\"\n",
        );
        write(
            above.join(".cargo/config.toml"),
            "[build]\nrustc = \"other\"\n",
        );
        let said = |home: &Path| outside_configurations(&root, Some(home));
        assert!(
            said(&above.join(".cargo"))
                .contains(&"$CARGO_HOME/config.toml: build.rustc".to_owned())
        );
        // Another home, whose file changes nothing.
        write(above.join("home/config.toml"), "[net]\nretry = 1\n");
        let lines = said(&above.join("home"));
        assert!(lines.contains(&"../.cargo/config.toml: build.rustc".to_owned()));
        // Where a file lies is told without the name of any folder of the person.
        let folder = above.display().to_string();
        assert!(
            lines
                .iter()
                .all(|line| !line.contains(&folder) && !line.contains("$CARGO_HOME")),
            "{lines:?}"
        );
    }
}
