//! The one stop of a scheduler asked by a task: `tests/l2_task_ends.rs` and `tests/l4_jobs.rs`
//! share it, each with its own wait under its bound.

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use t3dd_base::NanoDuration;
use t3dd_tasks::{AttachedRole, Band, CoreOccupancy, Scheduler, TaskError, TaskTraits};

/// Attaches the calling thread as a participant, posts a task of a frame that stops `scheduler`
/// from inside it (`stop_here`) — run by the calling thread or by a worker of frame, whichever
/// takes it first —, and pumps the calling thread, by `until`, until the stop returned; then
/// lets the thread go.
///
/// # Errors
///
/// What the attach or the post refused.
pub fn stop_by_a_task(
    scheduler: &Arc<Scheduler>,
    until: fn(&mut dyn FnMut() -> bool) -> bool,
) -> Result<(), TaskError> {
    let mut me = scheduler.attach_current_thread(
        AttachedRole::Participant("stopper"),
        CoreOccupancy::Sleeping,
    )?;
    let stopper = Arc::clone(scheduler);
    let stopped = Arc::new(AtomicBool::new(false));
    let noted = Arc::clone(&stopped);
    scheduler.spawn_boxed(
        Band::Frame,
        TaskTraits::default(),
        Box::new(move |_| {
            let _ = stopper.stop_here();
            noted.store(true, Ordering::Release);
        }),
    )?;
    assert!(
        until(&mut || {
            assert!(
                me.pump(NanoDuration(u64::MAX)).is_ok(),
                "the pump was refused"
            );
            stopped.load(Ordering::Acquire)
        }),
        "the stop by a task never returned"
    );
    drop(me);
    Ok(())
}
