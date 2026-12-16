//! What the tests make their repositories with: a folder of their own under the temporary
//! folder of the system, its files, and git run there without the configuration of whoever runs
//! the tests. Written once for the tests of this folder and those of the binary, which takes this
//! file by its path (`src/main.rs`).

use std::fs;
use std::path::{Path, PathBuf};

/// A folder that lasts as long as the value, under the temporary folder of the system.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(label: &str) -> Result<Self, String> {
        let path =
            std::env::temp_dir().join(format!("t3dd-conformity-{label}-{}", std::process::id()));
        let _cleared = fs::remove_dir_all(&path).is_ok();
        fs::create_dir_all(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _removed = fs::remove_dir_all(&self.0).is_ok();
    }
}

/// Writes `content` at `path`, its folders made.
pub fn write(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    fs::write(path, content).map_err(|error| format!("{}: {error}", path.display()))
}

/// Runs git in `root`, with none of the configuration or hooks of whoever runs the test.
pub fn git(root: &Path, arguments: &[&str]) -> Result<(), String> {
    let absent = root.join(".git-absent-configuration");
    let output = conformity_check::git_command(root)
        .env("GIT_CONFIG_GLOBAL", &absent)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(["-c", "init.defaultBranch=main", "-c", "core.hooksPath="])
        .args(arguments)
        .output()
        .map_err(|error| format!("git: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "git {}: {}",
            arguments.join(" "),
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}
