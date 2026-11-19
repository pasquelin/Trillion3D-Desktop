//! The `paths` key of the configuration of Cargo replaces a crate by the one of a local
//! directory, and neither the manifests nor the lock file show it: the check of the
//! layers cannot see such a crate. The key itself is refused, in every configuration file
//! Cargo merges for a build started at the workspace root.
//!
//! Limit: a value given by `--config` on the command line of a build is not seen; it does
//! not live in the repository.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

use super::violation::Violation;

/// The directory, in each directory from the root up, where Cargo looks for its
/// configuration; also the default home of Cargo, under the home directory.
const CONFIGURATION_DIRECTORY: &str = ".cargo";

/// The names a configuration file of Cargo takes, the current one first.
const CONFIGURATION_FILES: [&str; 2] = ["config.toml", "config"];

/// The variable that moves the home of Cargo.
const CARGO_HOME_VARIABLE: &str = "CARGO_HOME";

/// The key refused.
const PATHS_KEY: &str = "paths";

/// Adds each configuration file that holds the `paths` key to `violations`.
pub fn check(root: &Path, violations: &mut Vec<Violation>) -> Result<()> {
    let cargo_home = env::var_os(CARGO_HOME_VARIABLE)
        .map(PathBuf::from)
        .or_else(|| env::home_dir().map(|home| home.join(CONFIGURATION_DIRECTORY)));
    for file in configuration_files(root, cargo_home.as_deref()) {
        let text = fs::read_to_string(&file).map_err(Error::io("read", &file))?;
        if has_paths_key(&text) {
            violations.push(Violation::CargoPathsOverride {
                file: file.display().to_string(),
            });
        }
    }
    Ok(())
}

/// The configuration files Cargo merges for a build started at `root`: those of `root`
/// and of every directory above it, then the one of the home of Cargo, each once.
fn configuration_files(root: &Path, cargo_home: Option<&Path>) -> Vec<PathBuf> {
    let directories = root
        .ancestors()
        .map(|directory| directory.join(CONFIGURATION_DIRECTORY))
        .chain(cargo_home.map(Path::to_path_buf));
    let mut files: Vec<PathBuf> = Vec::new();
    for directory in directories {
        for name in CONFIGURATION_FILES {
            let file = directory.join(name);
            if file.is_file() && !files.contains(&file) {
                files.push(file);
            }
        }
    }
    files
}

/// Whether a configuration file sets the `paths` key, at its top level, before any table.
fn has_paths_key(text: &str) -> bool {
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            return false;
        }
        if let Some((key, _)) = line.split_once('=')
            && key.trim().trim_matches('"') == PATHS_KEY
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TemporaryDirectory;

    #[test]
    fn finds_the_key_at_the_top_level_only() {
        assert!(has_paths_key("# local crates\npaths = [\"../serde\"]\n"));
        assert!(has_paths_key("\"paths\" = [\"../serde\"]\n"));
        assert!(!has_paths_key("[alias]\npaths = \"run\"\n"));
        assert!(!has_paths_key("# paths = [\"../serde\"]\nbuild.jobs = 2\n"));
        assert!(!has_paths_key("paths_extra = 1\n"));
    }

    #[test]
    fn refuses_a_configuration_file_that_replaces_crates() -> Result<()> {
        let directory = TemporaryDirectory::create("cargo-paths")?;
        directory.write("w/.cargo/config.toml", "[alias]\nx = \"run\"\n")?;
        directory.write(".cargo/config", "paths = [\"vendor/serde\"]\n")?;
        directory.write("home/config.toml", "paths = [\"vendor/glam\"]\n")?;
        let root = directory.path().join("w");
        let home = directory.path().join("home");
        let files = configuration_files(&root, Some(&home));
        assert_eq!(
            files,
            [
                root.join(".cargo/config.toml"),
                directory.path().join(".cargo/config"),
                home.join("config.toml"),
            ]
        );
        let flagged: Vec<&PathBuf> = files
            .iter()
            .filter(|file| fs::read_to_string(file).is_ok_and(|text| has_paths_key(&text)))
            .collect();
        assert_eq!(flagged, [&files[1], &files[2]]);
        Ok(())
    }
}
