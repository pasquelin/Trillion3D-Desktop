//! What the tests share, and nothing the crate ships (docs/regles/07-conventions-rust.md, the
//! section on the test aids shared between crates; docs/design/core.md amendment 39 point 5 and
//! amendment 66): for the tests of every crate, the outcome of a test ([`Outcome`]), a generator
//! of scattered numbers, the same on every machine ([`Draws`]), the one wait for a fact, the list
//! of the Rust files of a folder, which the tests that read a crate's source walk, the check of a
//! crate's list of error codes, what a program of the system prints, a file written with its
//! folders, a folder of a test removed at its end ([`TestFolder`]), and the run of a test body on
//! a thread of its own under a bound.

#[cfg(test)]
use core::fmt::Debug;
use core::sync::atomic::{AtomicU64, Ordering};
use std::error::Error;
use std::path::{Path, PathBuf};

/// The outcome of a test, or of a step of one that gives a value: a failure says what went
/// wrong. Generic for that value alone, `()` by default: an alias makes no code (no
/// monomorphisation), so it costs nothing to the crates that name it (core.md amendment 66).
pub type Outcome<T = ()> = Result<T, Box<dyn Error>>;

/// Checks a list of values kept by hand next to the `match` of their texts.
///
/// What it holds: each value of `all` sits at the rank `rank_of` gives it; `all` holds
/// `variants` values; and the form named by a refused text quotes each value of `all`.
/// `rank_of` is a `match` without a wildcard, so a variant added to the type does not
/// compile until the test gives it a rank: that is the reminder to add it to the list.
///
/// What it does not hold: `variants` is typed by hand, beside the `match` but not tied to
/// it. A variant given a rank in the `match` and forgotten both in `all` and in
/// `variants` still passes: the test never meets that variant. Stable Rust cannot list a
/// type's variants by itself; only a macro declaring the type and its list together
/// would tie them, at the cost of declaring each public type of the interface through it.
#[cfg(test)]
pub(crate) fn check_keyword_list<T: Copy + Debug>(
    all: &[T],
    variants: usize,
    rank_of: fn(T) -> usize,
    text_of: fn(T) -> &'static str,
    refusal: Result<T, crate::BaseError>,
) -> Outcome {
    assert_eq!(all.len(), variants, "the list misses a value");
    for (at, value) in all.iter().enumerate() {
        assert_eq!(rank_of(*value), at, "{value:?} out of its place");
    }
    let expected = match refused(refusal)? {
        crate::BaseError::TextInvalid { expected } => expected,
        other => return Err(format!("refused, but not as unreadable text: {other:?}").into()),
    };
    for value in all {
        let quoted = format!("`{}`", text_of(*value));
        assert!(
            expected.contains(&quoted),
            "{quoted} missing from: {expected}"
        );
    }
    Ok(())
}

/// The error of `result`, or a failure when it was accepted.
#[cfg(test)]
pub(crate) fn refused<T: Debug, E>(result: Result<T, E>) -> Outcome<E> {
    match result {
        Ok(value) => Err(format!("accepted, should be refused: {value:?}").into()),
        Err(error) => Ok(error),
    }
}

/// The next number of the generator of the kind xorshift held in `state`: enough to scatter the
/// cases of a test, the same on every machine (its shifts are its definition). `state` is never
/// 0: from 0 it stays 0.
pub fn scattered(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

/// A generator of numbers for the tests, the same on every machine ([`scattered`]): the cases a
/// test draws (lengths, shapes, mutations of a text).
pub struct Draws(u64);

impl Draws {
    /// The generator seeded by `seed` (made odd: [`scattered`] stays at 0 from 0).
    pub fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    /// The next number.
    pub fn number(&mut self) -> u64 {
        scattered(&mut self.0)
    }

    /// A number below `bound` (below 1 when `bound` is 0), to index a list.
    pub fn below(&mut self, bound: usize) -> usize {
        let bound = u64::try_from(bound.max(1)).unwrap_or(u64::MAX);
        usize::try_from(self.number() % bound).unwrap_or(0)
    }

    /// A number in `low..=high` (`low` when `high` is below it).
    pub fn within(&mut self, low: u64, high: u64) -> u64 {
        match high.saturating_sub(low).checked_add(1) {
            Some(span) => low + self.number() % span,
            None => self.number(),
        }
    }
}

/// Waits until `done` says true, `pause` between two looks, at most `limit`: whether it came. The
/// one wait for a fact of the tests of every crate: each gives its bound, past which a fault is
/// said (never a time the test measures), and its pause.
pub fn until_within(
    limit: core::time::Duration,
    pause: core::time::Duration,
    done: &mut dyn FnMut() -> bool,
) -> bool {
    let started = std::time::Instant::now();
    while !done() {
        if started.elapsed() > limit {
            return false;
        }
        std::thread::sleep(pause);
    }
    true
}

/// Every Rust file under `folder`, sub-folders included, sorted: the source a test reads to check
/// what the compiler does not (a name refused, a type kept out of a signature).
pub fn rust_files(folder: &std::path::Path) -> std::io::Result<Vec<std::path::PathBuf>> {
    files_ending_in(folder, "rs")
}

/// Every file under `folder` whose extension is `extension`, sub-folders included, sorted.
pub fn files_ending_in(
    folder: &std::path::Path,
    extension: &str,
) -> std::io::Result<Vec<std::path::PathBuf>> {
    let mut found = Vec::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(&directory)? {
            let path = entry?.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|ending| ending == extension) {
                found.push(path);
            }
        }
    }
    found.sort();
    Ok(found)
}

/// Checks a crate's list of error codes: each is in `domain` and none is declared twice; the
/// failure names the code.
pub fn codes_are_distinct_in(codes: &[&crate::ErrorCode], domain: &str) {
    for (at, code) in codes.iter().enumerate() {
        assert_eq!(code.domain(), domain, "{code}");
        assert!(
            codes[..at].iter().all(|earlier| earlier != code),
            "{code} declared twice"
        );
    }
}

/// What `program` run with `arguments` prints, trimmed; `None` when it cannot run or fails: a
/// trait of the machine a test reads from the system to compare with its own reading.
pub fn printed(program: &str, arguments: &[&str]) -> Option<String> {
    let output = std::process::Command::new(program)
        .args(arguments)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Writes `text` at `path`, its folders made; a failure of the test, said, when it cannot.
pub fn write_file(path: &std::path::Path, text: &str) {
    if let Some(folder) = path.parent()
        && let Err(error) = std::fs::create_dir_all(folder)
    {
        panic!("the folder of {} is made: {error}", path.display());
    }
    if let Err(error) = std::fs::write(path, text) {
        panic!("{} is written: {error}", path.display());
    }
}

/// Runs `body` on a thread of its own, and fails if it does not end within `limit`; failed on
/// that thread, it fails with the same message. The bound of a whole test, past which a fault is
/// said, never a time the test measures.
pub fn within_limit<T: Send + 'static>(
    limit: core::time::Duration,
    body: impl FnOnce() -> T + Send + 'static,
) -> T {
    let (sender, receiver) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        let _ = sender.send(body());
    });
    match receiver.recv_timeout(limit) {
        Ok(value) => value,
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => match thread.join() {
            Err(payload) => std::panic::resume_unwind(payload),
            Ok(()) => panic!("the test ended without its result"),
        },
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            panic!("the test did not end within {limit:?}")
        }
    }
}

/// Numbers the folders of the tests of a process apart.
static FOLDERS: AtomicU64 = AtomicU64::new(0);

/// A folder of a test, its own, removed with what it holds when the test ends, failed or not. The
/// one writing of the folder of a test of every crate (core.md amendment 66): a tool without a
/// dependency on the engine (`tools/conformity`) keeps its own.
pub struct TestFolder(PathBuf);

impl TestFolder {
    /// A new, empty folder of the temporary folder of the system, named after `label`, this
    /// process and a count of this process: no other test, here or in another process running
    /// at the same time, has it. A folder left there by a process stopped short under the same
    /// number is replaced. A failure of the test, said, when it cannot be made.
    pub fn new(label: &str) -> Self {
        Self::new_in(&std::env::temp_dir(), label)
    }

    /// A new, empty folder of `base`, named as [`TestFolder::new`] names it.
    pub fn new_in(base: &Path, label: &str) -> Self {
        let path = base.join(format!(
            "{label}-{}-{}",
            std::process::id(),
            FOLDERS.fetch_add(1, Ordering::Relaxed)
        ));
        // A folder left by a process stopped short under the same number: absent most often.
        let _left = std::fs::remove_dir_all(&path);
        if let Err(error) = std::fs::create_dir_all(&path) {
            panic!("the folder of a test {} is made: {error}", path.display());
        }
        Self(path)
    }

    /// The folder.
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        // A folder that cannot be removed is left to the cleaning of the temporary folder of the
        // system: the outcome of the test does not depend on it.
        let _removed = std::fs::remove_dir_all(&self.0);
    }
}
