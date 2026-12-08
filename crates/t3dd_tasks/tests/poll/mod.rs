//! The pause between two looks of the test programs of the crate, given to the one wait for a
//! fact (`t3dd_base::test_support::until_within`) under the bound each program gives. The
//! commons of the lots (`l2_common`, `l4_common`) and the programs without one wrap it with their
//! own bound.

use core::time::Duration;

/// The pause between two looks of a wait: the test leaves the cores to what it waits for.
const POLL: Duration = Duration::from_millis(1);

/// Waits until `done`, a pause between two looks, at most `limit`: whether it came.
pub fn until_within(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    t3dd_base::test_support::until_within(limit, POLL, &mut done)
}
