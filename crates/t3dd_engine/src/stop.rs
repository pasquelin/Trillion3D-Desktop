//! The stop of a host without a track (docs/design/core.md amendment 25 points 10 and 19 (b)):
//! the server ended, its calls answered and its threads asked to stop, then the files of the
//! player that wait written, `Scheduler::stop`, and the registry of commands let go on the
//! thread of the facade.

use std::sync::{Arc, Mutex, PoisonError};

use t3dd_tasks::DedicatedThread;

use crate::service_only::ServiceOnlyLoop;

/// What the stop did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StopReport {
    /// The files of the player written at the stop.
    pub user_files_written: usize,
    /// The files of the player whose write did not end at the stop.
    pub user_files_failed: usize,
    /// The dedicated threads of the server still running once the stop is done, asked to stop.
    pub threads_left: usize,
    /// The workers of the scheduler left running; `None` when a handle still held it.
    pub workers_left: Option<u32>,
    /// Whether the registry of commands ended on the thread of the facade.
    pub registry_ended_here: bool,
}

/// Writes the files of the player that wait, each once: their delay ends now. Lots run, asleep
/// between two, until every write started has ended.
fn write_pending_user_files(service_loop: &mut ServiceOnlyLoop, report: &mut StopReport) {
    let waiting = service_loop.lent.service.user_saves().len();
    if waiting == 0 {
        return;
    }
    service_loop.flush_saves();
    service_loop.run_until(&ServiceOnlyLoop::saves_settled);
    let left = service_loop.lent.service.user_saves().len();
    report.user_files_written = waiting.saturating_sub(left);
    report.user_files_failed = left;
}

/// Stops the host: what `serve_without_track` does once its server ended. In the order of
/// docs/design/core.md amendment 25 points 10 and 19 (b): the threads of the server asked to
/// stop, then the files of the player that wait written, the settings service let go,
/// `Scheduler::stop`, the registry of commands let go here; a thread of the server is counted
/// as left only when it still runs once all this is done.
pub fn stop(
    mut service_loop: ServiceOnlyLoop,
    threads: &Arc<Mutex<Vec<DedicatedThread>>>,
) -> StopReport {
    let mut report = StopReport::default();
    let threads: Vec<DedicatedThread> = threads
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .drain(..)
        .collect();
    for thread in &threads {
        thread.request_stop();
    }
    write_pending_user_files(&mut service_loop, &mut report);
    let ServiceOnlyLoop {
        commands,
        scheduler,
        lent,
        ..
    } = service_loop;
    // The settings service goes first: it holds the registry of settings, nothing of the
    // scheduler.
    drop(lent);
    report.workers_left = Arc::try_unwrap(scheduler)
        .ok()
        .map(|scheduler| scheduler.stop().workers_left);
    // The registry, or this hold of it, is let go here, on the thread of the facade.
    report.registry_ended_here = Arc::try_unwrap(commands).is_ok();
    report.threads_left = threads
        .iter()
        .filter(|thread| !thread.is_finished())
        .count();
    report
}
