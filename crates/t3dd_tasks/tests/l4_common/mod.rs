//! What the tests of lot L4 share: the run under the bound of a test, the wait for a condition, and
//! machines given rather than read (the settings of the workers are `SchedulerConfig::for_tests`).

use t3dd_base::test_support::TEST_WAIT_LIMIT;

/// Runs `body` on a thread of its own, and fails if it does not end within the bound of a test
/// (`t3dd_base::test_support::TEST_RUN_LIMIT`).
pub fn within<T: Send + 'static>(body: impl FnOnce() -> T + Send + 'static) -> T {
    crate::bound::within_limit(body)
}

/// Waits until `done`, at most `TEST_WAIT_LIMIT` (`poll`): whether it came.
pub fn until(done: impl FnMut() -> bool) -> bool {
    crate::poll::until_within(TEST_WAIT_LIMIT, done)
}

pub use t3dd_topology::test_support::one_level_machine as one_level;
