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
//! barriers (core.md amendment 66 point 1): its outcome of a test is an alias that makes no code,
//! which the tests of a crate built without the debug assertions (`cargo test --release`) name
//! too. Every other aid stays behind the debug assertions (`aids`).

use std::error::Error;

/// The outcome of a test, or of a step of one that gives a value: a failure says what went
/// wrong. Generic for that value alone, `()` by default: an alias makes no code (no
/// monomorphisation), so it costs nothing to the crates that name it (core.md amendment 66).
pub type Outcome<T = ()> = Result<T, Box<dyn Error>>;

// The aids that make code, behind the two barriers.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
mod aids;
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub use aids::*;
