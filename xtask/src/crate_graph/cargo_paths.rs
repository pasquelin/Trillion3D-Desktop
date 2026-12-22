//! The `paths` key of the configuration of Cargo replaces a crate by the one of a local
//! directory, and neither the manifests nor the lock file show it: the check of the
//! layers cannot see such a crate. The key itself is refused, in every configuration file
//! Cargo merges for a build started at the workspace root.
//!
//! Limit: a value given by `--config` on the command line of a build is not seen; it does
//! not live in the repository.

use std::path::Path;

use crate::cargo_configuration::{cargo_configuration_files, cargo_home, read_document};
use crate::error::Result;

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
        if read_document(&file.path)?.holds(&[PATHS_KEY]) {
            violations.push(Violation::CargoPathsOverride {
                file: file.path.display().to_string(),
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::test_support::TemporaryDirectory;

    /// The key is found in every form TOML writes it, at the top level only.
    #[test]
    fn finds_the_key_at_the_top_level_only() -> Result<()> {
        for (text, replaced) in [
            ("# local crates\npaths = [\"../serde\"]\n", true),
            ("\"paths\" = [\"../serde\"]\n", true),
            ("'paths' = [\"../serde\"]\n", true),
            ("\"\\u0070aths\" = [\"../serde\"]\n", true),
            ("[alias]\npaths = \"run\"\n", false),
            ("# paths = [\"../serde\"]\nbuild.jobs = 2\n", false),
            ("paths_extra = 1\n", false),
            ("x = \"\"\"\npaths = []\n\"\"\"\n", false),
        ] {
            let directory = TemporaryDirectory::create("cargo-paths-key");
            directory.write(".cargo/config.toml", text);
            let mut violations = Vec::new();
            check_files(directory.path(), None, &mut violations)?;
            assert_eq!(violations.len(), usize::from(replaced), "{text}");
        }
        Ok(())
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
                refused(directory.path().join(".cargo").join("config")),
                refused(home.join("config.toml")),
            ]
        );
        // A home that is one of the directories above the root is read once.
        let mut once = Vec::new();
        check_files(&root, Some(&directory.path().join(".cargo")), &mut once)?;
        assert_eq!(
            once,
            [refused(directory.path().join(".cargo").join("config"))]
        );
        Ok(())
    }
}
