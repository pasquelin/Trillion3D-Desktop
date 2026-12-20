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

/// Fixed (format of Cargo): the tables and the keys of a configuration that change what a build
/// compiles.
const CHANGING_TABLES: &[&str] = &[
    "build", "env", "include", "patch", "paths", "profile", "target", "unstable",
];
/// Fixed (format of Cargo): the keys of those tables that choose only where a build writes and how
/// many of its jobs run at once.
const PLACING_KEYS: &[&str] = &["build.build-dir", "build.jobs", "build.target-dir"];
/// Fixed (format of Cargo): directory, in the workspace root and in each directory above it, where Cargo looks
/// for configuration. In the home directory, it is also the default home of Cargo.
pub const CARGO_CONFIGURATION_DIRECTORY: &str = ".cargo";

/// Fixed (format of Cargo): the names Cargo accepts for a configuration file, the one it takes first: when a directory
/// holds both, Cargo reads the file without the extension, and only that one.
const CARGO_CONFIGURATION_FILES: &[&str] = &["config", "config.toml"];

/// Fixed (format of Cargo): variable that names the home of Cargo, where its user-wide configuration lives.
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
/// first, then the one of `cargo_home`, the home of Cargo, the files they include left out. A home that is itself one of those directories, by any name of it, is listed once,
/// in its place, as the home. A relative home is relative to `root`, where the build runs.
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
/// the home of Cargo: one text per file, its path then the keys; a file that gives none is left
/// out, one that cannot be read is said. A file they include is told by the key `include`.
pub(crate) fn outside_configurations(root: &Path, home: Option<&Path>) -> Vec<String> {
    configuration_files(root, home)
        .iter()
        // The repository's own file is the one of its commit.
        .filter(|file| file.place != CargoConfigurationPlace::Above(0))
        .filter_map(|file| {
            let path = file.path.display();
            let keys = match fs::read_to_string(&file.path) {
                Ok(text) => changing_keys(&text),
                Err(e) => return Some(format!("{path}: cannot be read ({e})")),
            };
            let keys: Vec<String> = keys.into_iter().collect();
            (!keys.is_empty()).then(|| format!("{path}: {}", keys.join(", ")))
        })
        .collect()
}

/// The keys of the configuration `text` that change a build, each with its table.
fn changing_keys(text: &str) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    let mut table = String::new();
    // How many brackets of a value over several lines are still open: its lines are no keys.
    let mut open = 0_i64;
    for line in text.lines() {
        let (line, brackets) = read_line(line);
        if open > 0 {
            open += brackets;
            continue;
        }
        let header = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
            .filter(|_| brackets == 0);
        if let Some(header) = header {
            // `[[name]]`, a list of tables, is read as `[name]`.
            table = header.trim_matches(['[', ']', ' ']).to_owned();
            continue;
        }
        let Some((key, _)) = line.split_once('=') else {
            continue;
        };
        open = brackets;
        let key = key.trim();
        let full = if table.is_empty() {
            key.to_owned()
        } else {
            format!("{table}.{key}")
        };
        let first = full
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_matches(['"', '\'', ' ']);
        if CHANGING_TABLES.contains(&first) && !PLACING_KEYS.contains(&full.as_str()) {
            keys.insert(full);
        }
    }
    keys
}

/// A line without its comment nor the spaces around it, and the brackets it opens less those it
/// closes, both read outside the texts between quotes.
fn read_line(line: &str) -> (&str, i64) {
    let mut quote = None;
    let mut brackets = 0;
    for (at, c) in line.char_indices() {
        match (quote, c) {
            (Some(open), _) if open == c => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '#') => return (line[..at].trim(), brackets),
            (None, '[' | '{') => brackets += 1,
            (None, ']' | '}') => brackets -= 1,
            (None, _) => {}
        }
    }
    (line.trim(), brackets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestFolder;

    fn keys(text: &str) -> Vec<String> {
        changing_keys(text).into_iter().collect()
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
                "profile.release.package.\"*\".opt-level"
            ]
        );
        assert!(keys("[term]\ncolor = \"always\"\n").is_empty());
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
        let mine = |home: &Path| -> Vec<String> {
            outside_configurations(&root, Some(home))
                .into_iter()
                .filter(|line| line.starts_with(&above.display().to_string()))
                .collect()
        };
        let said = [format!(
            "{}: build.rustc",
            above.join(".cargo/config.toml").display()
        )];
        assert_eq!(mine(&above.join(".cargo")), said);
        // Another home, whose file changes nothing.
        write(above.join("home/config.toml"), "[net]\nretry = 1\n");
        assert_eq!(mine(&above.join("home")), said);
    }
}
