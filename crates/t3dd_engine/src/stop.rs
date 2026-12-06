//! The stop of a host without a track: the server ended, its calls answered and its threads
//! asked to stop, then the files of the player that wait written, `Scheduler::stop_here`, the
//! registry of commands let go on the thread of the facade, and the file of the journal the
//! host opened closed after its last records.

use std::sync::{Arc, Mutex, PoisonError};

use t3dd_base::{NS_PER_MS, NanoDuration, Nanos};
use t3dd_tasks::DedicatedThread;

use crate::service_only::ServiceOnlyLoop;
use crate::settings::foundation::StopSettings;
use crate::settings::resolved;

/// What the stop did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StopReport {
    /// The files of the player written at the stop.
    pub user_files_written: usize,
    /// The files of the player not written at the stop: their write failed, or had not ended
    /// within `engine.stop.user_files_budget_ms`.
    pub user_files_failed: usize,
    /// The dedicated threads of the server still running once the stop is done, asked to stop.
    pub threads_left: usize,
    /// The workers of the scheduler still in place when its stop (`Scheduler::stop_here`)
    /// returned: workers of service at rest, which leave on their own, or — when the thread of
    /// the host does not wait, as it may not (`caller_may_block` false) or as another thread
    /// waits for that stop already — every worker still in place. `Some` in every report the
    /// stop of the host gives; `None` only in the report by default, before the stop.
    pub workers_left: Option<u32>,
    /// Whether the registry of commands ended on the thread of the facade.
    pub registry_ended_here: bool,
}

/// Writes the files of the player that wait, each once: their delay ends now. Lots run, asleep
/// between two, until every write started has ended or until `budget` has passed
/// (`engine.stop.user_files_budget_ms`): the loop sleeps until the end of a write or until that
/// due, never woken for nothing. Past it, each file not written is counted and named in the
/// journal; its former file stays whole, the write being atomic.
fn write_pending_user_files(
    service_loop: &mut ServiceOnlyLoop,
    budget: NanoDuration,
    report: &mut StopReport,
) {
    let waiting = service_loop.lent.service.user_saves().len();
    if waiting == 0 {
        return;
    }
    let deadline = Nanos(service_loop.now().0.saturating_add(budget.0));
    service_loop.flush_saves(deadline);
    service_loop.run_until(&|lot| lot.saves_settled() || lot.stop_due_past());
    let left = service_loop.lent.service.user_saves();
    for save in left {
        let file = save.profile.map_or_else(
            || String::from("of the user"),
            |profile| format!("of the profile {profile}"),
        );
        let why = if save.writing {
            "its write had not ended within engine.stop.user_files_budget_ms"
        } else {
            "its write failed"
        };
        t3dd_journal::journal!(
            warn,
            "engine",
            "the file of the player {} was not written at the stop, {}: its former file is kept whole",
            file,
            why
        );
    }
    report.user_files_written = waiting.saturating_sub(left.len());
    report.user_files_failed = left.len();
}

/// Stops the host: what `serve_without_track` does once its server ended. In this order: the
/// threads of the server asked to stop, then the files of the player that wait written, the
/// settings service let go, `Scheduler::stop_here`, the registry of commands let go here; a
/// thread of the server is counted as left only when it still runs once all this is done.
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
    let budget = resolved::<StopSettings>(service_loop.lent.service.registry(), StopSettings::DECL)
        .user_files_budget_ms;
    write_pending_user_files(
        &mut service_loop,
        NanoDuration(u64::from(budget).saturating_mul(NS_PER_MS)),
        &mut report,
    );
    let ServiceOnlyLoop {
        commands,
        scheduler,
        lent,
        socle,
        ..
    } = service_loop;
    // The settings service goes first: it holds the registry of settings, nothing of the
    // scheduler.
    drop(lent);
    // Stopped from this thread, whatever other handles of it live: the stop waits here, where
    // this thread may wait, then this handle is let go.
    report.workers_left = Some(scheduler.stop_here().workers_left);
    drop(scheduler);
    // The registry, or this hold of it, is let go here, on the thread of the facade.
    report.registry_ended_here = Arc::try_unwrap(commands).is_ok();
    report.threads_left = threads
        .iter()
        .filter(|thread| !thread.is_finished())
        .count();
    if socle.holds_journal_file() {
        // The last records of the stop go into the file while it is open; then it is closed,
        // by a second drain: nothing the host opened stays open after it.
        said_if_busy(t3dd_journal::drain(), "the last records of the stop");
        t3dd_journal::set_journal_file(None);
        said_if_busy(t3dd_journal::drain(), "the closing of its file");
    }
    report
}

/// Says on the standard error, the one place left once the host stops, a drain of the journal
/// that could not be made: another drain was at work.
fn said_if_busy(drained: t3dd_journal::DrainReport, what: &str) {
    if drained.busy {
        eprintln!("warning: the journal could not be drained at the stop: {what} wait");
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::NanoDuration;

    use super::{StopReport, write_pending_user_files};
    use crate::service_only::test_host::host;

    /// A storage that never answers a write (a folder of the network that froze, a disk that no
    /// longer answers): the stop ends past its budget, the file of the player not written
    /// counted, its write begun and never ended.
    #[test]
    fn the_stop_ends_past_its_budget_on_a_storage_that_never_answers() {
        let mut test = host(&[
            "--set=setting.user_save_delay_ms=60000",
            "--set=engine.stop.user_files_budget_ms=0",
        ]);
        test.host.service_loop().lot();
        test.host.settings_service().mark_user_changed(None);
        assert_eq!(test.host.settings_service().user_saves().len(), 1);
        // From now on, no operation of the storage answers.
        test.files.answer_later(true);
        // The step of the stop that writes the files of the player, past its budget: the write
        // retained is that of the file of the player, begun and not ended.
        let mut step = StopReport::default();
        write_pending_user_files(test.host.service_loop(), NanoDuration(0), &mut step);
        assert_eq!(step.user_files_failed, 1, "{step:?}");
        let saves = test.host.settings_service().user_saves();
        assert!(
            saves.len() == 1
                && saves
                    .iter()
                    .all(|save| save.writing && save.profile.is_none()),
            "the file of the player is still being written"
        );
        // The whole stop ends all the same.
        let (_code, report) = test.host.serve_and_report(Box::new(|_served| Ok(())));
        assert_eq!(report.user_files_failed, 1, "{report:?}");
        assert_eq!(report.user_files_written, 0, "{report:?}");
        assert!(test.files.held() >= 1, "the write began and never ended");
    }
}
