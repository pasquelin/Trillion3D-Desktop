//! For the tests of the jobs of lot L4: a task that holds a worker until it is let go, and the
//! family of the thread that runs.

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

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

/// Posts a task of `band` that holds its worker until `release`, and waits until it runs.
///
/// # Errors
///
/// What the post refused.
pub fn hold(
    scheduler: &Scheduler,
    band: Band,
    release: &Arc<AtomicBool>,
) -> Result<TaskHandle, TaskError> {
    let started = Arc::new(AtomicBool::new(false));
    let (running, held) = (Arc::clone(&started), Arc::clone(release));
    let handle = scheduler.spawn_boxed(
        band,
        TaskTraits::default(),
        Box::new(move |_| {
            running.store(true, Ordering::Release);
            let since = Instant::now();
            while !held.load(Ordering::Acquire) && since.elapsed() < LIMIT {
                std::thread::yield_now();
            }
        }),
    )?;
    assert!(
        until(|| started.load(Ordering::Acquire)),
        "the holding task never ran"
    );
    Ok(handle)
}

/// Lets the task held go when dropped — at the end of the test, or as it unwinds after a
/// failure, so that the failure is read, not a wait to the bound of time.
pub struct Released(pub Arc<AtomicBool>);

impl Drop for Released {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}
