//! The stop of a host without a track (docs/design/core.md amendment 25 point 10): the server
//! ended and its threads given back, its calls answered, the files of the player that wait
//! written, `Scheduler::stop`, and the registry of commands let go on the thread of the facade.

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
    /// The dedicated threads of the server still running at the stop, asked to stop.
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

/// Stops the host: what `serve_without_track` does once its server ended.
pub fn stop(
    mut service_loop: ServiceOnlyLoop,
    threads: &Arc<Mutex<Vec<DedicatedThread>>>,
) -> StopReport {
    let mut report = StopReport::default();
    write_pending_user_files(&mut service_loop, &mut report);
    for thread in threads
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .drain(..)
    {
        if !thread.is_finished() {
            thread.request_stop();
            report.threads_left += 1;
        }
    }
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
    report.registry_ended_here = match Arc::try_unwrap(commands) {
        Ok(registry) => {
            drop(registry);
            true
        }
        Err(shared) => {
            drop(shared);
            false
        }
    };
    report
}
