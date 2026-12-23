//! The wait of a test program for a fact under the bound of a wait of the tests, written once for
//! the programs of lot L4 (re-exported by `l4_common`), `l3_graph`, `l5_commands`,
//! `l5_panic_stack_background`, `priming` and `born_into_a_stop_no_allocation`; apart from
//! `poll`, which every program takes, so that a program that never waits under that bound does
//! not hold it.

use t3dd_base::test_support::TEST_WAIT_LIMIT;

/// Waits until `done`, a pause between two looks (`poll`), at most `TEST_WAIT_LIMIT`: whether it
/// came.
pub fn until(done: impl FnMut() -> bool) -> bool {
    crate::poll::until_within(TEST_WAIT_LIMIT, done)
}
