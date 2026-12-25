//! The wait for the birth of the workers of a scheduler, before a window that counts what the
//! process allocates. The start waits for the workers of frame only: a worker of service that a
//! loaded machine keeps off the cores is born later, and makes its ring of the journal and its
//! arena then — off the frame, never inside a window.

use t3dd_base::test_support::TEST_WAIT_LIMIT;
use t3dd_tasks::Scheduler;
use t3dd_tasks::test_support::TEST_POLL;

/// Waits until each worker of the two families of `scheduler`, given no work yet, was born and
/// sleeps. A waited worker sleeps apart: a test that has one warms until it played.
pub fn wait_until_born(scheduler: &Scheduler) {
    let born = t3dd_base::test_support::until_within(TEST_WAIT_LIMIT, TEST_POLL, &mut || {
        let status = scheduler.status();
        status.asleep.iter().sum::<u32>() + status.counts.waited >= status.live_workers
    });
    assert!(born, "a worker of the scheduler was never born");
}
