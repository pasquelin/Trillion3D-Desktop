//! How a test run on the main thread ended, written once (`docs/design/presentation.md`
//! amendment 32): the module `outcome` of the aids of the tests of this crate, and included by path
//! by the test programs that run without the standard harness where these aids do not exist (the
//! programs of the bridge to Metal, which do not depend on this crate, and any such program built
//! without the debug assertions), so that every such program and its runner speak of one result.

/// What a test gives when it does not fail: passed, or skipped with its reason.
pub enum Outcome {
    /// Passed.
    Passed,
    /// Skipped, with its reason.
    Skipped(&'static str),
}

/// The result of a test: its outcome, or the message of its failure.
pub type Ran = Result<Outcome, String>;

/// A failure of a test, with what came instead, unless `holds`: `what` is formed only on a
/// failure. Generic in its closure only, an aid of the tests (amendment 32).
pub fn check(holds: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if holds { Ok(()) } else { Err(what()) }
}
