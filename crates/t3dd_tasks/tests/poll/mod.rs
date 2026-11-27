//! The one wait for a fact of the test programs of the crate: a pause between two looks,
//! under the bound each program gives. The commons of the lots (`l2_common`, `l4_common`) and
//! the programs without one wrap it with their own bound.

use core::time::Duration;
use std::time::Instant;

/// The pause between two looks of a wait: the test leaves the cores to what it waits for.
const POLL: Duration = Duration::from_millis(1);

/// Waits until `done`, a pause between two looks, at most `limit`: whether it came.
pub fn until_within(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let started = Instant::now();
    while !done() {
        if started.elapsed() > limit {
            return false;
        }
        std::thread::sleep(POLL);
    }
    true
}
