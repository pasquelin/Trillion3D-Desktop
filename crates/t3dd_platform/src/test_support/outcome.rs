//! How a test run on the main thread ended, written once (`docs/design/presentation.md`
//! amendment 32): the module `outcome` of the aids of the tests of this crate, and included by
//! path by the test programs that run without the standard harness where these aids do not exist
//! (the programs of the bridge to Metal, which the step `bridge-alloc` builds without them, and any
//! other such program built without the debug assertions), so that every such program and its
//! runner speak of one result.

/// The result of a test: passed (`None`), skipped with its reason (`Some`), or the message of its
/// failure.
pub type Ran = Result<Option<&'static str>, String>;
