//! The run of every test of lot L5 under the bound of a test, apart from the rest of `l5_common` so
//! that a test program that needs only the run takes only it. The run under a bound is the one of
//! `tests/bound`, written once.

#[path = "../bound/mod.rs"]
mod shared;

/// Runs `body` on a thread of its own, and fails if it does not end within the bound of a test
/// (`t3dd_base::test_support::TEST_RUN_LIMIT`); what it gives back.
pub fn within<T: Send + 'static>(body: impl FnOnce() -> T + Send + 'static) -> T {
    shared::within_limit(body)
}
