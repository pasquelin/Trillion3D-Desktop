//! What the tests make their repositories with, besides their folder
//! (`bench_runner::test_support::TestFolder`): its files, and git run there without the
//! configuration of whoever runs the tests. Written once for the tests of this folder and those of the binary, which takes this
//! file by its path (`src/main.rs`).

use std::fs;
use std::path::Path;
use std::process::Command;

/// Writes `content` at `path`, its folders made.
pub fn write(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    fs::write(path, content).map_err(|error| format!("{}: {error}", path.display()))
}

/// git, as the check runs it, in `root`, with none of the configuration of whoever runs the test:
/// the one writing of that isolation for the tests.
pub fn isolated_git(root: &Path) -> Command {
    let mut command = conformity_check::git_command(root);
    command
        .env("GIT_CONFIG_GLOBAL", root.join(".git-absent-configuration"))
        .env("GIT_CONFIG_NOSYSTEM", "1");
    command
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
