//! The one task that holds its worker until it is let go: `tests/l2_threads.rs` and
//! `tests/l4_jobs.rs` share it, each with its own wait under its bound.

use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::sync::Arc;

use t3dd_tasks::{Band, Scheduler, TaskError, TaskHandle, TaskTraits};

/// Posts a task of `band` and `traits` that holds its worker until `release`, at most `limit`
/// (`poll`), and waits, by `until`, until it runs.
///
/// # Errors
///
/// What the post refused.
pub fn hold_with(
    scheduler: &Scheduler,
    band: Band,
    traits: TaskTraits,
    release: &Arc<AtomicBool>,
    limit: Duration,
    until: fn(&mut dyn FnMut() -> bool) -> bool,
) -> Result<TaskHandle, TaskError> {
    let started = Arc::new(AtomicBool::new(false));
    let (running, held) = (Arc::clone(&started), Arc::clone(release));
    let handle = scheduler.spawn_boxed(
        band,
        traits,
        Box::new(move |_| {
            running.store(true, Ordering::Release);
            let _ = crate::poll::until_within(limit, || held.load(Ordering::Acquire));
        }),
    )?;
    assert!(
        until(&mut || started.load(Ordering::Acquire)),
        "the holding task never ran"
    );
    Ok(handle)
}
