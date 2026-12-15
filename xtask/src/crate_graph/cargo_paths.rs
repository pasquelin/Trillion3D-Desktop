//! The `paths` key of the configuration of Cargo replaces a crate by the one of a local
//! directory, and neither the manifests nor the lock file show it: the check of the
//! layers cannot see such a crate. The key itself is refused, in every configuration file
//! Cargo merges for a build started at the workspace root.
//!
//! Limit: a value given by `--config` on the command line of a build is not seen; it does
//! not live in the repository.

use std::fs;
use std::path::Path;

use crate::error::{Error, Result};
use crate::words::action;
use crate::workspace::{cargo_configuration_files, cargo_home};

use super::violation::Violation;

/// The key refused.
const PATHS_KEY: &str = "paths";

/// Adds each configuration file that holds the `paths` key to `violations`: the files
/// Cargo merges for a build started at `root`, found as the measures of the build time
/// find them.
pub fn check(root: &Path, violations: &mut Vec<Violation>) -> Result<()> {
    check_files(root, cargo_home().as_deref(), violations)
}

/// [`check`], with the home of Cargo `cargo_home`.
fn check_files(
    root: &Path,
    cargo_home: Option<&Path>,
    violations: &mut Vec<Violation>,
) -> Result<()> {
    for file in cargo_configuration_files(root, cargo_home) {
        let text = fs::read_to_string(&file.path).map_err(Error::io(action::READ, &file.path))?;
        if has_paths_key(&text) {
            violations.push(Violation::CargoPathsOverride {
                file: file.path.display().to_string(),
            });
        }
    }
    Ok(())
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
    use std::path::PathBuf;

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
        let directory = TemporaryDirectory::create("cargo-paths");
        directory.write("w/.cargo/config.toml", "[alias]\nx = \"run\"\n");
        directory.write(".cargo/config", "paths = [\"vendor/serde\"]\n");
        directory.write("home/config.toml", "paths = [\"vendor/glam\"]\n");
        let root = directory.path().join("w");
        let home = directory.path().join("home");
        let mut violations = Vec::new();
        check_files(&root, Some(&home), &mut violations)?;
        let refused = |file: PathBuf| Violation::CargoPathsOverride {
            file: file.display().to_string(),
        };
        // The file of the root has no `paths` key: the one above it and the home's do.
        assert_eq!(
            violations,
            [
                refused(directory.path().join(".cargo/config")),
                refused(home.join("config.toml")),
            ]
        );
        // A home that is one of the directories above the root is read once.
        let mut once = Vec::new();
        check_files(&root, Some(&directory.path().join(".cargo")), &mut once)?;
        assert_eq!(once, [refused(directory.path().join(".cargo/config"))]);
        Ok(())
    }
}
