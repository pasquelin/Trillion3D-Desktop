//! The pause between two looks of the test programs of the crate, the one of the waits of the
//! tests of the scheduler (`t3dd_tasks::test_support::TEST_POLL`), given to the one wait for a
//! fact (`t3dd_base::test_support::until_within`) under the bound each program gives. The wait
//! under the bound of a wait of the tests is `tests/wait`.

use core::time::Duration;

use t3dd_tasks::test_support::TEST_POLL;

/// Waits until `done`, a pause between two looks, at most `limit`: whether it came.
pub fn until_within(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    t3dd_base::test_support::until_within(limit, TEST_POLL, &mut done)
}
