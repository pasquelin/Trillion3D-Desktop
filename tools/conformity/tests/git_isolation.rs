//! git, as the check runs it, reads the repository of the folder it is given, even when the
//! caller points git elsewhere: a git hook, or the command of `git rebase --exec`, runs the
//! check with `GIT_DIR` and `GIT_INDEX_FILE` set to its own repository.

mod common;

use std::path::Path;
use std::process::Command;

use common::{Scratch, git, write};

/// The variable through which the test below gives the repository to read to the copy of this
/// test binary it runs.
const PROBED_REPOSITORY: &str = "T3DD_CONFORMITY_PROBED_REPOSITORY";

/// The probe, run by the test below in a copy of this binary whose environment points git at
/// another repository.
const PROBE: &str = "probe_lists_the_repository_it_is_given";

/// A repository at `folder` that follows one file, `name`.
fn repository_following(folder: &Path, name: &str) -> Result<(), String> {
    write(&folder.join(name), "# A file.\n")?;
    git(folder, &["init", "-q"])?;
    git(folder, &["add", name])
}

#[test]
fn git_reads_the_folder_it_is_given_whatever_the_environment_says() -> Result<(), String> {
    let scratch = Scratch::new("git-isolation")?;
    let read = scratch.0.join("read");
    let elsewhere = scratch.0.join("elsewhere");
    repository_following(&read, "read.md")?;
    repository_following(&elsewhere, "elsewhere.md")?;
    let binary = std::env::current_exe().map_err(|error| error.to_string())?;
    let output = Command::new(binary)
        .args(["--ignored", "--exact", PROBE])
        .env(PROBED_REPOSITORY, &read)
        .env("GIT_DIR", elsewhere.join(".git"))
        .env("GIT_INDEX_FILE", elsewhere.join(".git").join("index"))
        .output()
        .map_err(|error| error.to_string())?;
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    // The probe ran, and was not filtered out.
    assert!(said.contains("1 passed"), "{said}");
    Ok(())
}

#[test]
#[ignore = "run by the test above, in an environment that points git at another repository"]
fn probe_lists_the_repository_it_is_given() -> Result<(), String> {
    let folder = std::env::var_os(PROBED_REPOSITORY)
        .ok_or_else(|| format!("{PROBED_REPOSITORY} names no repository to probe"))?;
    let folder = Path::new(&folder);
    // None of the configuration of whoever runs the test, as the repositories were made.
    let output = conformity_check::git_command(folder)
        .map_err(|error| error.to_string())?
        .env(
            "GIT_CONFIG_GLOBAL",
            folder.join(".git-absent-configuration"),
        )
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .arg("ls-files")
        .output()
        .map_err(|error| error.to_string())?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "read.md\n");
    Ok(())
}
