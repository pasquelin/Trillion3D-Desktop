//! The stop of a host, cut in two parts that both kinds of host call (`docs/design/core.md`
//! §3.7, amendment 28 point 4): the files of the player that wait written while what runs the
//! lots — the loop without a track, or the conductor — serves them until their end or until
//! `engine.stop.user_files_budget_ms`; then the common end: the settings service let go,
//! `Scheduler::stop_here`, the registry of commands let go on the thread of the facade, and the
//! file of the journal the host opened closed after its last records. A host without a track
//! first asks the threads of its server to stop; a host with a conductor closes its conductor
//! and stops its modules between the two parts.

use std::sync::{Arc, Mutex, PoisonError};

use t3dd_base::{NanoDuration, Nanos};
use t3dd_command::Registry;
use t3dd_settings::commands::{SettingsService, UserSave};
use t3dd_tasks::{DedicatedThread, Scheduler};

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
    /// waits for that stop already — every worker still in place. 0 in the report by default,
    /// before the stop.
    pub workers_left: u32,
    /// Whether the registry of commands ended on the thread of the facade.
    pub registry_ended_here: bool,
}

/// What runs the lots of a host while the files of the player that wait are written: the loop
/// without a track, or the conductor, which still serves the lots of the main track.
pub(crate) trait LotsAtTheStop {
    /// The settings service, where it is at home between two lots.
    fn settings_service(&mut self) -> &mut SettingsService;
    /// The instant of the clock of the engine.
    fn now(&self) -> Nanos;
    /// Writes every file of the player that waits at the next lot, the stop due at `deadline`.
    fn flush_saves(&mut self, deadline: Nanos);
    /// Runs lots until every write started has ended, or the stop due has passed.
    fn run_until_settled(&mut self);
}

impl LotsAtTheStop for ServiceOnlyLoop {
    fn settings_service(&mut self) -> &mut SettingsService {
        &mut self.lent.service
    }

    fn now(&self) -> Nanos {
        ServiceOnlyLoop::now(self)
    }

    fn flush_saves(&mut self, deadline: Nanos) {
        ServiceOnlyLoop::flush_saves(self, deadline);
    }

    fn run_until_settled(&mut self) {
        self.run_at_the_stop(&|lot| lot.saves_settled() || lot.stop_due_past());
    }
}

/// The budget of the writes of the files of the player at the stop, as `registry` resolves
/// `engine.stop.user_files_budget_ms`.
pub(crate) fn user_files_budget(service: &SettingsService) -> NanoDuration {
    let budget =
        resolved::<StopSettings>(service.registry(), StopSettings::DECL).user_files_budget_ms;
    NanoDuration::from_millis(u64::from(budget))
}

/// Writes the files of the player that wait, each once: their delay ends now. `lots` runs lots,
/// asleep between two, until every write started has ended or until `budget` has passed
/// (`engine.stop.user_files_budget_ms`): it sleeps until the end of a write or until that due,
/// never woken for nothing. Past it, each file not written is counted and named in the
/// journal; its former file stays whole, the write being atomic.
pub(crate) fn write_pending_user_files(
    lots: &mut dyn LotsAtTheStop,
    budget: NanoDuration,
    report: &mut StopReport,
) {
    let waiting = lots.settings_service().user_saves().len();
    if waiting == 0 {
        return;
    }
    let deadline = lots.now().saturating_add(budget);
    lots.flush_saves(deadline);
    lots.run_until_settled();
    let left: &[UserSave] = lots.settings_service().user_saves();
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

/// The end common to both stops, what holds the settings service let go before it (it holds the
/// registry of settings, nothing of the scheduler); in this order: `Scheduler::stop_here`, from
/// this thread whatever other handles of it live; the registry of commands, or this hold of it,
/// let go here, on the thread of the facade; then, when the host opened the file of the journal
/// (`journal_file`), its last records written and the file closed.
pub(crate) fn finish(
    scheduler: Arc<Scheduler>,
    commands: Arc<Registry>,
    journal_file: bool,
    report: &mut StopReport,
) {
    // Stopped from this thread, whatever other handles of it live: the stop waits here, where
    // this thread may wait, then this handle is let go.
    report.workers_left = scheduler.stop_here().workers_left;
    drop(scheduler);
    report.registry_ended_here = Arc::try_unwrap(commands).is_ok();
    if journal_file {
        close_journal_file();
    }
}

/// Closes the file of the journal the host opened: the last records go into the file while it is
/// open; then it is closed, by a second drain: nothing the host opened stays open after it. Called
/// by the end common to both stops, or, when the conductor runs on a thread of its own, by the
/// main thread once its loop left, so that what the loop said at its end is written.
pub(crate) fn close_journal_file() {
    said_if_busy(t3dd_journal::drain(), "the last records of the stop");
    t3dd_journal::set_journal_file(None);
    said_if_busy(t3dd_journal::drain(), "the closing of its file");
}

/// Stops a host without a track: what `serve_without_track` does once its server ended. In
/// this order: the threads of the server asked to stop, then the files of the player that wait
/// written, then the common end (`finish`); a thread of the server is counted as left only
/// when it still runs once all this is done.
pub fn stop(
    mut service_loop: ServiceOnlyLoop,
    threads: &Arc<Mutex<Vec<DedicatedThread>>>,
) -> StopReport {
    let mut report = StopReport::default();
    // From now on a stop signal asks nothing more: it is a signal during a stop, which may still
    // end the process until the watch is let go once the stop is done.
    if let Some(signals) = &service_loop.signals {
        signals.stop_asking();
    }
    let threads: Vec<DedicatedThread> = threads
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .drain(..)
        .collect();
    for thread in &threads {
        thread.request_stop();
    }
    let budget = user_files_budget(&service_loop.lent.service);
    write_pending_user_files(&mut service_loop, budget, &mut report);
    let ServiceOnlyLoop {
        commands,
        scheduler,
        lent,
        socle,
        signals,
        ..
    } = service_loop;
    // The settings service goes first.
    drop(lent);
    finish(scheduler, commands, socle.holds_journal_file(), &mut report);
    report.threads_left = threads
        .iter()
        .filter(|thread| !thread.is_finished())
        .count();
    // The stop is done: the system's default comes back to the stop signals.
    drop(signals);
    report
}

/// Says on the standard error, the one place left once the host stops, a drain of the journal
/// that could not be made: another drain was at work. A standard error that cannot be written (a
/// terminal gone) is passed over: this runs on the way to a forced exit too, which nothing may
/// stop with a panic.
fn said_if_busy(drained: t3dd_journal::DrainReport, what: &str) {
    if drained.busy {
        use std::io::Write as _;
        let _told = writeln!(
            std::io::stderr(),
            "warning: the journal could not be drained at the stop: {what} wait"
        );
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
