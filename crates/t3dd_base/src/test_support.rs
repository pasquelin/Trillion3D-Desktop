//! What the tests share, and nothing the crate ships (docs/regles/07-conventions-rust.md, the
//! section on the test aids shared between crates; docs/design/core.md amendment 39 point 5 and
//! amendment 66): for the tests of every crate, the outcome of a test ([`Outcome`]), a generator
//! of scattered numbers, the same on every machine ([`Draws`]), the one wait for a fact, the list
//! of the Rust files of a folder, which the tests that read a crate's source walk, the check of a
//! crate's list of error codes, what a program of the system prints, a file written with its
//! folders, a folder of a test removed at its end ([`TestFolder`]), and the run of a test body on
//! a thread of its own under a bound.
//!
//! The module is opened by the option `test-support` alone, an exception of the rule of the two
//! barriers (core.md amendment 66 point 7): the outcome of a test (an alias, no code), the track
//! and the bound of a wait of the tests (constants), the folder of a test and the generator its
//! names are drawn from. The build of tests without the debug assertions is the profile
//! `bridge-alloc`, which turns them off to count the allocations: the tests of `t3dd_gpu_metal`
//! it builds take the bound of a wait ([`TEST_WAIT_LIMIT`]) outside them. The option is asked
//! only by a `[dev-dependencies]`, so no shipped build holds them. Every other aid stays behind
//! the debug assertions (`aids`): the tests run in an optimised build by the profile that keeps
//! them, `cargo test --profile test-optimized` (core.md amendment 66 point 9 (a)).

use core::sync::atomic::{AtomicU64, Ordering};
use std::error::Error;
use std::path::{Path, PathBuf};

/// The outcome of a test, or of a step of one that gives a value: a failure says what went
/// wrong. Generic for that value alone, `()` by default: an alias makes no code (no
/// monomorphisation), so it costs nothing to the crates that name it (core.md amendment 66).
pub type Outcome<T = ()> = Result<T, Box<dyn Error>>;

/// The next number of the generator of the kind xorshift held in `state`: enough to scatter the
/// cases of a test, the same on every machine (its shifts are its definition). `state` is never
/// 0: from 0 it stays 0.
pub fn scattered(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

/// The track of the tests of every crate: the main one, the track of a host of the tests.
pub const TEST_TRACK: crate::TrackId = crate::TrackId::MAIN;

/// Fixed (structure): the bound of a wait of a test for something that must come, a lot, a
/// service, a fact. Only a hang reaches it: a slow machine does not change the result.
pub const TEST_WAIT_LIMIT: core::time::Duration = core::time::Duration::from_secs(60);

/// Numbers the folders of the tests of a process apart, mixed into the name of each.
static FOLDERS: AtomicU64 = AtomicU64::new(0);

/// Fixed (structure): the names a new folder of a test tries before the test fails: each meets a
/// folder already there only when another process, or another test of this one, drew the same
/// name, or a folder was left by a process stopped short.
const NAME_TRIES: u32 = 64;

/// A folder of a test, its own, removed with what it holds when the test ends, failed or not. The
/// one writing of the folder of a test of every crate (core.md amendment 66): a tool without a
/// dependency on the engine (`tools/conformity`) keeps its own.
#[must_use = "the folder is removed when the value goes"]
pub struct TestFolder(PathBuf);

impl TestFolder {
    /// A new, empty folder of the temporary folder of the system, named after `label` and a token
    /// drawn from the instant, this process and a count of it, scattered, made only where
    /// nothing is: a name met already (two draws may meet), a folder of another test or one left
    /// by a process stopped short, is never taken, the next token is tried. A failure of the
    /// test, said, when it cannot be made.
    pub fn new(label: &str) -> Self {
        Self::new_in(&std::env::temp_dir(), label)
    }

    /// A new, empty folder of `base`, which exists, named as [`TestFolder::new`] names it.
    pub fn new_in(base: &Path, label: &str) -> Self {
        let instant = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos() as u64);
        let start = instant ^ (u64::from(std::process::id()) << 32);
        for _ in 0..NAME_TRIES {
            // Each name drawn from the start and the count of this try alone, the count above the
            // low bit, which `| 1` sets. Two tries may still draw one token (the token is a part
            // of the draw): the folder already there is refused by `create_dir`, and the next
            // count draws another name, at most `NAME_TRIES` times.
            let count = FOLDERS.fetch_add(1, Ordering::Relaxed);
            let token = scattered(&mut ((start ^ (count << 1)) | 1)) as u32;
            let path = base.join(format!("{label}-{token:08x}"));
            match std::fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("the folder of a test {} is made: {error}", path.display()),
            }
        }
        panic!(
            "no new folder of a test in {} after {NAME_TRIES} names",
            base.display()
        )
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

// The other aids, behind the two barriers.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
mod aids;
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub use aids::*;
