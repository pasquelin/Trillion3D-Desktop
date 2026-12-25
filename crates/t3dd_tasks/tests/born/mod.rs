//! The wait for the birth of the threads of a scheduler, before a window that counts what the
//! process allocates: a thread a loaded machine keeps off the cores is born later, and makes its
//! ring of the journal and its arena then — off the frame, never inside a window.

use t3dd_base::test_support::TEST_WAIT_LIMIT;
use t3dd_tasks::Scheduler;
use t3dd_tasks::test_support::{TEST_POLL, every_thread_provisioned};

/// Waits until each worker and each helper of preparation of `scheduler` made what it keeps.
pub fn wait_until_born(scheduler: &Scheduler) {
    let born = t3dd_base::test_support::until_within(TEST_WAIT_LIMIT, TEST_POLL, &mut || {
        every_thread_provisioned(scheduler)
    });
    assert!(born, "a thread of the scheduler was never born");
}
