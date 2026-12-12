//! The bound of time of every test of lot L5, apart from the rest of `l5_common` so that a
//! test program that needs only the bound takes only it. The run under a bound is the one of
//! `tests/bound`, written once.

use core::time::Duration;

#[path = "../bound/mod.rs"]
mod shared;

/// The bound of time of a test, the bound of a wait of the tests of every crate: past it, the
/// test fails instead of hanging.
pub const LIMIT: Duration = t3dd_base::test_support::TEST_WAIT_LIMIT;

/// Runs `body` on a thread of its own, and fails if it does not end within `LIMIT`; what it
/// gives back.
pub fn within<T: Send + 'static>(body: impl FnOnce() -> T + Send + 'static) -> T {
    shared::within_limit(LIMIT, body)
}
