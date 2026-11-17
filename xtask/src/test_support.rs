//! What the tests of several modules share: a directory that lasts one test, git run in
//! it, and the manifest of a small package.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::error::{Error, Result};
use crate::process as tool_process;

/// A file that never exists, in the git directory of a test repository: what stands for
/// the user's git configuration and hooks, so that no test depends on them.
const ABSENT_GIT_FILE: &str = ".git/xtask-test-absent";

/// Numbers the directories of one test process, so that two tests never share one.
static NEXT_DIRECTORY: AtomicUsize = AtomicUsize::new(0);

/// Runs git in `directory`, with an identity of its own and none of the configuration or
/// hooks of whoever runs the test.
pub fn git(directory: &TemporaryDirectory, arguments: &[&str]) -> Result<String> {
    let absent = directory.path().join(ABSENT_GIT_FILE);
    let mut hooks = std::ffi::OsString::from("core.hooksPath=");
    hooks.push(&absent);
    tool_process::capture(
        tool_process::git(directory.path())
            .env("GIT_CONFIG_GLOBAL", &absent)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .arg("-c")
            .arg(hooks)
            .args(["-c", "user.name=xtask test"])
            .args(["-c", "user.email=xtask@test.invalid"])
            .args(["-c", "commit.gpgsign=false"])
            .args(["-c", "init.defaultBranch=main"])
            // No maintenance after a commit: it would go on writing in the repository,
            // racing the next command of the test and the removal of its directory.
            .args(["-c", "maintenance.auto=false", "-c", "gc.auto=0"])
            .args(arguments),
    )
}

/// Commits everything `directory` holds, making it a repository first if it is not one.
pub fn commit(directory: &TemporaryDirectory) -> Result<()> {
    if !directory.path().join(".git").exists() {
        git(directory, &["init", "--quiet"])?;
    }
    git(directory, &["add", "--all"])?;
    git(directory, &["commit", "--quiet", "--message", "fixture"]).map(|_| ())
}

/// The manifest of a package named `name`, followed by `tables`: the dependencies, the
/// metadata or the targets a test gives it.
pub fn package_manifest(name: &str, tables: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2024\"\n{tables}")
}

/// A directory of the system's temporary directory, removed with everything it holds
/// when the test that created it ends.
pub struct TemporaryDirectory {
    path: PathBuf,
}

impl TemporaryDirectory {
    /// Creates an empty directory whose name carries `label`.
    pub fn create(label: &str) -> Result<Self> {
        let number = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
        let name = format!("xtask-test-{label}-{}-{number}", process::id());
        let path = env::temp_dir().join(name);
        fs::create_dir(&path).map_err(Error::io("create directory", &path))?;
        Ok(Self { path })
    }

    /// The directory.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Writes a file under the directory, creating the directories that lead to it.
    pub fn write(&self, relative: &str, content: &str) -> Result<()> {
        let path = self.path.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(Error::io("create directory", parent))?;
        }
        fs::write(&path, content).map_err(Error::io("write", &path))
    }

    /// Reads a file under the directory.
    pub fn read(&self, relative: &str) -> Result<String> {
        let path = self.path.join(relative);
        fs::read_to_string(&path).map_err(Error::io("read", &path))
    }
}

impl Drop for TemporaryDirectory {
    fn drop(&mut self) {
        // A test directory that cannot be removed is left to the system's own cleaning of
        // its temporary directory: the outcome of the test does not depend on it.
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Splits a line the way a POSIX shell does, for the words `process::command_line` writes:
/// plain words, and single-quoted text with `'\''` for a quote. A redirection a shell would
/// read outside quotes, `<` or `>`, ends the word and stands as a word of its own.
pub fn shell_words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = None::<String>;
    let mut quoted = false;
    let mut characters = line.chars();
    while let Some(character) = characters.next() {
        match (character, quoted) {
            ('\'', _) => {
                quoted = !quoted;
                word.get_or_insert_with(String::new);
            }
            ('\\', false) => word
                .get_or_insert_with(String::new)
                .extend(characters.next()),
            (' ', false) => words.extend(word.take()),
            ('<' | '>', false) => {
                words.extend(word.take());
                words.push(character.to_string());
            }
            (character, _) => word.get_or_insert_with(String::new).push(character),
        }
    }
    words.extend(word);
    words
}
