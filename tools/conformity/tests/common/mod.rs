//! What the tests make their repositories with, besides their folder and git without the
//! configuration of whoever runs them (`bench_runner::test_support::{TestFolder, isolated_git}`):
//! their files, and git run there. Written once for the tests of this folder and those of the
//! binary, which takes this file by its path (`src/main.rs`).

use std::fs;
use std::path::Path;

use bench_runner::test_support::isolated_git;

/// Writes `content` at `path`, its folders made.
pub fn write(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    fs::write(path, content).map_err(|error| format!("{}: {error}", path.display()))
}

/// Runs git in `root`, with none of the configuration or hooks of whoever runs the test.
pub fn git(root: &Path, arguments: &[&str]) -> Result<(), String> {
    let output = isolated_git(root)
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
