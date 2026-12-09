//! For the tests of the jobs of lot L4: a task that holds a worker until it is let go, and the
//! family of the thread that runs.

use core::sync::atomic::AtomicBool;
use std::sync::Arc;

use t3dd_tasks::{Band, Scheduler, TaskError, TaskHandle, TaskTraits};

use crate::l4_common::{LIMIT, until};

/// The family whose worker runs the calling thread: `frame`, `service`, or `other` (a thread
/// of the test, attached).
pub fn family_of_thread() -> &'static str {
    match std::thread::current().name() {
        Some(name) if name.starts_with("t3dd-frame-") => "frame",
        Some(name) if name.starts_with("t3dd-service-") => "service",
        _ => "other",
    }
}

/// Posts a task of `band` that holds its worker until `release`, and waits until it runs
/// (`held`, under the bounds of lot L4).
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
        LIMIT,
        |done| until(done),
    )
}
