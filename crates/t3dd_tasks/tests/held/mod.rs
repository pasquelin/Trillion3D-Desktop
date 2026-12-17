//! The one task that holds its worker until it is let go: `tests/l2_threads.rs` and
//! `tests/l4_jobs.rs` share it, each with its own wait under its bound.

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use t3dd_tasks::{Band, Scheduler, TaskError, TaskHandle, TaskTraits};

/// Posts a task of `band` and `traits` that holds its worker until `release` rises, raised by a
/// guard of the test (`Lift::releasing`) as it falls, at most the bound of a whole test
/// (`held_until`: a hold spans several waits of the test in a row), without waiting for it: its
/// handle, and the flag it raises once it runs.
///
/// # Errors
///
/// What the post refused.
pub fn post_held(
    scheduler: &Scheduler,
    band: Band,
    traits: TaskTraits,
    release: &Arc<AtomicBool>,
) -> Result<(TaskHandle, Arc<AtomicBool>), TaskError> {
    let started = Arc::new(AtomicBool::new(false));
    let (running, held) = (Arc::clone(&started), Arc::clone(release));
    let handle = scheduler.spawn_boxed(
        band,
        traits,
        Box::new(move |_| {
            running.store(true, Ordering::Release);
            t3dd_base::test_support::held_until(&held);
        }),
    )?;
    Ok((handle, started))
}

/// [`post_held`], then waits, by `until`, until the task runs.
///
/// # Errors
///
/// What the post refused.
pub fn hold_with(
    scheduler: &Scheduler,
    band: Band,
    traits: TaskTraits,
    release: &Arc<AtomicBool>,
    until: fn(&mut dyn FnMut() -> bool) -> bool,
) -> Result<TaskHandle, TaskError> {
    let (handle, started) = post_held(scheduler, band, traits, release)?;
    assert!(
        until(&mut || started.load(Ordering::Acquire)),
        "the holding task never ran"
    );
    Ok(handle)
}
