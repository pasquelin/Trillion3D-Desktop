//! git, as the check runs it, reads the repository of the folder it is given, even when the
//! caller points git elsewhere: a git hook, or the command of `git rebase --exec`, runs the
//! check with `GIT_DIR` and `GIT_INDEX_FILE` set to its own repository. Nor do the exclusions of
//! that person hide a file from it.

mod common;

use std::path::Path;
use std::process::Command;

use bench_runner::test_support::TestFolder;
use bench_runner::test_support::isolated_git;
use common::{git, write};
use conformity_check::{Section, check};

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
    let scratch = TestFolder::new("git-isolation");
    let read = scratch.join("read");
    let elsewhere = scratch.join("elsewhere");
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
    let output = isolated_git(folder)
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

/// A file that only the exclusions of whoever works on the machine hide is checked: nothing of
/// the repository says it is ignored, so git would follow it on another machine.
#[test]
fn a_file_only_personal_exclusions_hide_is_checked() -> Result<(), String> {
    let scratch = TestFolder::new("personal-exclusions");
    let root = scratch.join("repository");
    repository_following(&root, "read.md")?;
    write(&root.join(".gitignore"), "/built/\n")?;
    write(&root.join(".git/info/exclude"), "/kept/\n")?;
    write(&root.join("kept/x.cpp"), "int x;\n")?;
    write(&root.join("built/x.cpp"), "int x;\n")?;
    let report = check(&root, &[Section::Provenance]).map_err(|error| error.to_string())?;
    let files: Vec<&str> = report
        .errors()
        .map(|finding| finding.file.as_str())
        .collect();
    assert_eq!(files, ["kept/x.cpp"]);
    Ok(())
}
