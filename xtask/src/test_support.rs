//! What the tests of several modules share: a directory that lasts one test, git run in
//! it, the manifest of a small package, the tables of the manual of the tooling, and the wait
//! for a process to end.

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

/// The folder that holds the homes of the users on macOS, put together at run time: no file of
/// the repository writes a local path, which the conformity check refuses
/// (docs/design/workspace.md, §15.7).
pub fn users_folder() -> String {
    format!("/{}", "Users")
}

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

/// The manual of the tooling, relative to the root of the repository: where a person reads the
/// commands, the settings and the steps that the tests compare to what they describe.
pub const TOOLING_MANUAL: &str = "docs/manual/workspace-tools.md";

/// The cells of each row of the table of the manual of the tooling whose heading line is
/// `heading`, each cell trimmed; no row when the manual has no such heading.
pub fn manual_table(heading: &str) -> Result<Vec<Vec<String>>> {
    let manual = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(TOOLING_MANUAL);
    let text = fs::read_to_string(&manual).map_err(Error::io("read", &manual))?;
    Ok(text
        .lines()
        .skip_while(|line| *line != heading)
        .skip(2)
        .take_while(|line| line.starts_with('|'))
        .map(|line| {
            line.trim_matches('|')
                .split(" | ")
                .map(|cell| cell.trim().to_owned())
                .collect()
        })
        .collect())
}

/// The manifest of a package named `name`, followed by `tables`: the dependencies, the
/// metadata or the targets a test gives it.
pub fn package_manifest(name: &str, tables: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2024\"\n{tables}")
}

/// A shell script named `name` in `folder`, holding `body` after its first line, that the
/// system runs: the one fake program of the tests (a Cargo that records what it receives).
///
/// Written and made executable by a child process, never by this one: a file this process holds
/// open for writing while another thread of the tests starts a program would be inherited by
/// that program until it runs, and running the script then fails with « Text file busy » on
/// Linux (`ETXTBSY`). The child closes the file when it ends, before the script is run.
#[cfg(unix)]
pub fn executable_script(folder: &TemporaryDirectory, name: &str, body: &str) -> Result<PathBuf> {
    let script = folder.path().join(name);
    let mut writer = std::process::Command::new("sh");
    writer
        .args(["-c", "cat > \"$1\" && chmod 755 \"$1\"", "sh"])
        .arg(&script)
        .stdin(std::process::Stdio::piped());
    let mut child = writer.spawn().map_err(tool_process::spawn_error(&writer))?;
    let written = child
        .stdin
        .take()
        .ok_or_else(|| Error::Failed {
            message: format!("{} takes no input", tool_process::describe(&writer)),
        })
        .and_then(|mut input| {
            use std::io::Write as _;
            input
                .write_all(format!("#!/bin/sh\n{body}").as_bytes())
                .map_err(Error::io("write", &script))
        });
    let status = child
        .wait()
        .map_err(Error::io("wait for", tool_process::describe(&writer)))?;
    written?;
    if !status.success() {
        return Err(Error::Failed {
            message: format!(
                "{} did not write {}",
                tool_process::describe(&writer),
                script.display()
            ),
        });
    }
    Ok(script)
}

/// Fixed (test): how long a program a test leaves running sleeps, in seconds: past every bound of
/// the tests (`LAST_LIMIT_SECONDS` and `LEFT_RUNNING_END_WAIT` together, and the bound of a run
/// in `within`), so that still running it is one a stop missed or one that holds a stream, never
/// one that ended of itself. Stopped by its guard when the test ends, however it ends.
#[cfg(unix)]
pub const LEFT_RUNNING_SECONDS: u64 = 120;

/// Fixed (test): the longest a test waits for a program it left running, then stopped, to be
/// gone: only the bound of a defect, shorter than the sleep of that program, so that one the stop
/// missed is seen still running before it would end of itself.
#[cfg(unix)]
pub const LEFT_RUNNING_END_WAIT: std::time::Duration =
    std::time::Duration::from_secs(LEFT_RUNNING_SECONDS / 2);

/// Fixed (test): the first limit of a test run again with a doubled limit, in seconds: enough, on
/// a machine at rest, for a stand-in build to say its group and start its child, and four times
/// what a cold build of the fixture of the measures takes to start the build script of `base`
/// (measured on the machine of measure on 2026-12-12: five builds, 455 to 504 ms, at a load near
/// 80, so at most that at rest). The test passes at its first run on a machine at rest.
#[cfg(unix)]
pub const FIRST_LIMIT_SECONDS: u64 = 2;

/// Fixed (test): the limit past which a test is not run again with a doubled one: only the bound
/// of a defect, far above what a loaded machine needs, below the sleep of a program left running.
#[cfg(unix)]
pub const LAST_LIMIT_SECONDS: u64 = 32;

/// Runs `attempt` with a limit in seconds, from `FIRST_LIMIT_SECONDS`, twice as long each time it
/// gives `None` (a run stopped by its limit before it showed what the test proves, which a loaded
/// machine can make slower than the limit), up to `LAST_LIMIT_SECONDS`: what the first attempt
/// that proves something gives. A test of a limit grows its limit rather than fails on a slow
/// machine; past the last one, it fails.
#[cfg(unix)]
pub fn with_doubling_limit<T>(mut attempt: impl FnMut(u64) -> Result<Option<T>>) -> Result<T> {
    let mut limit = FIRST_LIMIT_SECONDS;
    loop {
        if let Some(proved) = attempt(limit)? {
            return Ok(proved);
        }
        assert!(
            limit < LAST_LIMIT_SECONDS,
            "what the test proves did not show within a limit of {limit} s"
        );
        limit *= 2;
    }
}

/// Fixed (test): how long a test waits between two looks at a process it waits for. Short, so
/// that a wait ends soon after its condition holds; the wait is bounded by its own longest time.
#[cfg(unix)]
const PROCESS_LOOK_EVERY: std::time::Duration = std::time::Duration::from_millis(50);

/// Whether the process numbered `pid` exists, as `kill -0` sees it: a process ended but not yet
/// collected by its parent still exists.
#[cfg(unix)]
pub fn process_exists(pid: &str) -> bool {
    process::Command::new("kill")
        .args(["-0", "--", pid])
        .stdout(process::Stdio::null())
        .stderr(process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Waits until the process numbered `pid` no longer exists, looking again and again, at most
/// `longest`: whether it ended.
///
/// A wait for a condition, not for a duration: it returns as soon as the process is gone, so
/// that a test proves what it waits for without depending on how fast a loaded machine is, and
/// `longest` is only the bound of a defect, set far above any wait a passing test makes.
#[cfg(unix)]
fn waits_for_end(pid: &str, longest: std::time::Duration) -> bool {
    waits_until(longest, PROCESS_LOOK_EVERY, || !process_exists(pid))
}

/// Waits until `holds` does, looking again every `every`, at most `longest`: whether it held.
#[cfg(unix)]
pub fn waits_until(
    longest: std::time::Duration,
    every: std::time::Duration,
    mut holds: impl FnMut() -> bool,
) -> bool {
    let started = std::time::Instant::now();
    while !holds() {
        if started.elapsed() >= longest {
            return false;
        }
        std::thread::sleep(every);
    }
    true
}

/// Stops, when it is dropped, however the test ends, the process whose number one of `files`
/// holds, the first that can be read: what a test started and a defect left running does not
/// outlive it. A process already ended, or a number never written, is nothing to stop. Disarmed
/// once seen gone ([`StopsWhenDropped::waits_gone`]): its number may then be another's.
#[cfg(unix)]
pub struct StopsWhenDropped(pub Vec<PathBuf>);

#[cfg(unix)]
impl StopsWhenDropped {
    /// Stops nothing when dropped: the process it named is gone, and its number may be given to
    /// another process.
    fn disarm(&mut self) {
        self.0.clear();
    }

    /// The number of the process it names, from the first of its files that can be read;
    /// `None` when none holds one.
    fn number(&self) -> Option<String> {
        self.0
            .iter()
            .find_map(|file| fs::read_to_string(file).ok())
            .map(|number| number.trim().to_owned())
            .filter(|number| !number.is_empty())
    }

    /// Waits, at most `longest`, until the process it names is gone: `Ok` once the process is
    /// gone (disarmed) or when no number was written (kept armed: a number written later still
    /// names a process of the test); the number still running otherwise, kept armed.
    pub fn waits_gone(&mut self, longest: std::time::Duration) -> std::result::Result<(), String> {
        match self.number() {
            Some(number) if !waits_for_end(&number, longest) => Err(number),
            Some(_) => {
                self.disarm();
                Ok(())
            }
            None => Ok(()),
        }
    }

    /// Stops the process it names now, and nothing when dropped.
    fn stop_now(&mut self) {
        if let Some(number) = self.number() {
            let _stopped = process::Command::new("kill")
                .args(["-KILL", "--", &number])
                .stdout(process::Stdio::null())
                .stderr(process::Stdio::null())
                .status();
        }
        self.disarm();
    }
}

#[cfg(unix)]
impl Drop for StopsWhenDropped {
    fn drop(&mut self) {
        self.stop_now();
    }
}

/// Runs `run` on a thread of its own, at most `longest`: past it, stops what `guard` names, the
/// program that holds what `run` waits for, so that `run` ends, then fails the test. A defect
/// that makes `run` wait for that program fails as soon as `longest` is past, not once the
/// program ends. The bound holds only when what blocks `run` is the process of the guard:
/// anything else that blocks it holds the test until it ends, since the thread is joined. A
/// panic of `run` is the panic of the test.
#[cfg(unix)]
pub fn within<T: Send>(
    longest: std::time::Duration,
    guard: &mut StopsWhenDropped,
    run: impl FnOnce() -> T + Send,
) -> T {
    std::thread::scope(|scope| {
        let (done, ended) = std::sync::mpsc::channel();
        let running = scope.spawn(move || {
            let _sent = done.send(run());
        });
        match ended.recv_timeout(longest) {
            Ok(given) => given,
            // The thread ended without its result: `run` panicked.
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => match running.join() {
                Err(panic) => std::panic::resume_unwind(panic),
                Ok(()) => panic!("what the test runs ended without its result"),
            },
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                guard.stop_now();
                panic!("what the test runs did not end within {longest:?}");
            }
        }
    })
}

/// The surroundings of a test: no variable set but those `is_set` names, the Cargo `cargo`, and
/// a lock of the machine in `tools`, never that of the machine the test runs on.
pub fn surroundings(
    tools: &TemporaryDirectory,
    cargo: &Path,
    is_set: bench_runner::VariableTest,
) -> tool_process::Surroundings {
    tool_process::Surroundings {
        is_set,
        cargo: cargo.as_os_str().to_owned(),
        machine_lock: machine_lock(tools),
    }
}

/// The lock of the machine of a test, in its folder `tools`.
pub fn machine_lock(tools: &TemporaryDirectory) -> PathBuf {
    tools.path().join("machine.flock")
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

    /// Writes the lock file of the workspace the directory holds, offline.
    pub fn generate_lock_file(&self) -> Result<()> {
        tool_process::capture(
            tool_process::cargo()
                .args(["generate-lockfile", "--offline"])
                .current_dir(&self.path),
        )
        .map(|_| ())
    }
}

impl Drop for TemporaryDirectory {
    fn drop(&mut self) {
        // A test directory that cannot be removed is left to the system's own cleaning of
        // its temporary directory: the outcome of the test does not depend on it.
        let _ = fs::remove_dir_all(&self.path);
    }
}
