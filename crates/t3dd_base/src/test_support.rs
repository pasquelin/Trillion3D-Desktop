//! What the tests share, and nothing the crate ships (docs/regles/07-conventions-rust.md, the
//! section on the test aids shared between crates; docs/design/core.md amendment 39 point 5):
//! for the tests of this crate, a test returns its failure instead of unwrapping; for the tests
//! of every crate, a generator of scattered numbers, the same on every machine ([`Draws`]), the one wait for
//! a fact, the list of the Rust files of a folder, which the tests that read a crate's source
//! walk, the check of a crate's list of error codes, what a program of the system prints, a file
//! written with its folders, the run of a test body on a thread of its own under a bound, and
//! the check that the `ALL` of an enumeration lists every variant.

use core::fmt::Debug;
#[cfg(test)]
use std::error::Error;

/// The outcome of a test: a failure says what went wrong.
#[cfg(test)]
pub(crate) type Outcome = Result<(), Box<dyn Error>>;

/// Checks a list of values kept by hand next to the `match` of their texts: `all` lists every
/// variant, in order, by the chain of `next` (`lists_every_variant`), and the form named by a
/// refused text quotes each value of `all`.
#[cfg(test)]
pub(crate) fn check_keyword_list<T: Copy + PartialEq + Debug>(
    first: T,
    all: &[T],
    next: fn(T) -> Option<T>,
    text_of: fn(T) -> &'static str,
    refusal: Result<T, crate::BaseError>,
) -> Outcome {
    lists_every_variant(first, all, next);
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
pub(crate) fn refused<T: Debug, E>(result: Result<T, E>) -> Result<E, Box<dyn Error>> {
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

/// Checks that `all`, the `ALL` of an enumeration, lists every variant once, in order: the
/// chain from `first`, the first variant the test names, through `next` gives `all` back. `next`
/// is a `match` without a wildcard, written by the test, that gives each variant the one that
/// follows it and the last `None`: a variant added stops the compilation there until it is
/// given an arm. The guard of the `ALL` of a set of members (`define_flags!`,
/// `docs/design/core.md` amendment 66 point 1 (b)), the one writing of that chain for every
/// enumeration that has one.
///
/// What it does not hold: a variant added whose arm says `None` while the last before it still
/// says `None` too is out of the chain, so out of `all` without a failure. Stable Rust cannot
/// list the variants of a type by itself; only a macro that declares the type and its list
/// together would tie them, at the cost of declaring each enumeration through it.
pub fn lists_every_variant<T: Copy + PartialEq + Debug>(
    first: T,
    all: &[T],
    next: fn(T) -> Option<T>,
) {
    let mut chain = Vec::with_capacity(all.len());
    let mut at = Some(first);
    while let Some(variant) = at {
        assert!(
            chain.len() < all.len(),
            "the chain runs past the {} variants of ALL: {variant:?}",
            all.len()
        );
        chain.push(variant);
        at = next(variant);
    }
    assert_eq!(chain, all, "ALL does not follow the chain of the variants");
}
