//! For the tests of the jobs of lot L4: a task that holds a worker until it is let go, and the
//! family of the thread that runs.

use core::sync::atomic::AtomicBool;
use std::sync::Arc;
use t3dd_base::test_support::TEST_RUN_LIMIT;

use t3dd_tasks::test_support::{WorkerRole, current_worker_role};
use t3dd_tasks::{Band, Scheduler, TaskError, TaskHandle, TaskTraits};

use crate::l4_common::until;

/// The family whose worker runs the calling thread: `frame`, `service`, or `other` (a thread
/// of the test, attached, or a waited worker).
pub fn family_of_thread() -> &'static str {
    match current_worker_role() {
        Some(role @ (WorkerRole::Frame | WorkerRole::Service)) => role.name(),
        _ => "other",
    }
}

/// Posts a task of `band` that holds its worker until `release`, at most the bound of a whole
/// test (a hold spans several waits of the test in a row), and waits until it runs (`held`, under
/// the bounds of lot L4).
///
/// # Errors
///
/// What the post refused.
pub fn hold(
    scheduler: &Scheduler,
    band: Band,
    release: &Arc<AtomicBool>,
) -> Result<TaskHandle, TaskError> {
    crate::held::hold_with(
        scheduler,
        band,
        TaskTraits::default(),
        release,
        TEST_RUN_LIMIT,
        |done| until(done),
    )
}
