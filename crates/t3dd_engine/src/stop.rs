//! The stop of a host, cut in two parts that both kinds of host call (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/006-core-demarrage-allumage-entretien-arr.md`
//! §3.7): the files of the player that wait written while what runs the
//! lots — the loop without a track, or the conductor — serves them until their end or until
//! `engine.stop.user_files_budget_ms`; the jobs of the commands ended, by lots too, within the same
//! due (`end_the_jobs`); then the common end: the settings service let go,
//! `Scheduler::stop_here`, the last stacks of panics written, the jobs left told cancelled, the
//! registry of commands let go on the thread of the facade, and the file of the journal the host opened closed after its last
//! records. A host without a track
//! first asks the threads of its server to stop; a host with a conductor stops its modules and
//! closes its conductor between the two parts. The common end looks a last time at the panics
//! of the workers, once the scheduler stopped: one read then fails the exit
//! (`stop_on_panic_taken`).

use std::sync::{Arc, Mutex};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{NanoDuration, Nanos};
use t3dd_command::Registry;
use t3dd_settings::SettingsRegistry;
use t3dd_settings::commands::UserSave;
use t3dd_tasks::{DedicatedThread, Scheduler};

use crate::ExitCause;
use crate::engine_commands::StopAsk;
use crate::events::HostSorter;
use crate::service_only::ServiceOnlyLoop;
use crate::settings::foundation::StopSettings;
use crate::settings::resolved;
use crate::tasks::upkeep::WorkerPanicWatch;

/// What the stop did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StopReport {
    /// The files of the player written at the stop.
    pub user_files_written: usize,
    /// The files of the player not written at the stop: their write failed, or had not ended
    /// within `engine.stop.user_files_budget_ms`.
    pub user_files_failed: usize,
    /// The dedicated threads of the server, or of the program beside a conductor, still running once the stop is done, asked to stop.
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

/// What still serves a host at its stop, while the files of the player that wait are written then
/// the jobs of the commands ended: the lots of the loop without a track, or the passes of the
/// conductor without a step.
pub(crate) trait LotsAtTheStop {
    /// Lifts for good the pause the energy of the machine asks of the background jobs: the write of
    /// a file of the player is one, and a job cancelled ends by a step.
    fn lift_the_energy_pause(&self);
    /// The files of the player that wait or are being written; none when the settings service is
    /// not at home.
    fn user_saves(&mut self) -> &[UserSave];
    /// Starts the write of every file of the player that waits, then serves until each was tried
    /// (`every_save_tried`) or `deadline` has passed.
    fn write_saves(&mut self, deadline: Nanos);
    /// Cancels each job that goes on, then serves until none is left or `deadline` has passed,
    /// starting no write of a file of the player, which is a job; each file left may then be tried
    /// once more.
    fn end_the_jobs(&mut self, deadline: Nanos);
}

impl LotsAtTheStop for ServiceOnlyLoop {
    fn lift_the_energy_pause(&self) {
        self.scheduler.lift_energy_pause_for_the_stop();
    }

    fn user_saves(&mut self) -> &[UserSave] {
        self.lent.service.user_saves()
    }

    fn write_saves(&mut self, deadline: Nanos) {
        self.flush_saves(deadline);
        self.run_at_the_stop(&|lot| {
            every_save_tried(lot.lent.service.user_saves()) || lot.stop_due_past()
        });
    }

    fn end_the_jobs(&mut self, deadline: Nanos) {
        self.lent.service.hold_user_saves();
        self.writes_saves = false;
        self.stop_due = Some(deadline);
        self.run_at_the_stop(&|lot| {
            lot.commands.cancel_jobs_for_the_stop() == 0 || lot.stop_due_past()
        });
        self.lent.service.try_user_saves_again();
    }
}

/// Whether no file of `saves` is being written, and none has a change the stop has not tried
/// once: written, or its write ended in failure.
pub(crate) fn every_save_tried(saves: &[UserSave]) -> bool {
    saves.iter().all(|save| !save.writing) && !a_save_waits(saves)
}

/// Whether a file of `saves` has a change the stop has still to try.
pub(crate) fn a_save_waits(saves: &[UserSave]) -> bool {
    saves.iter().any(UserSave::waits_for_the_stop)
}

/// The part of the stop both kinds of host make while `lots` still serves, all within `deadline`:
/// the files of the player that wait written first; then the jobs of the commands ended, no lot
/// when none goes on; then the files of the player that a call served meanwhile changed, answered
/// done. Each file left is named in the journal.
pub(crate) fn serve_the_stop(
    lots: &mut dyn LotsAtTheStop,
    commands: &Registry,
    deadline: Nanos,
    report: &mut StopReport,
) {
    lots.lift_the_energy_pause();
    write_pending_user_files(lots, deadline, report);
    if commands.cancel_jobs_for_the_stop() > 0 {
        lots.end_the_jobs(deadline);
        write_pending_user_files(lots, deadline, report);
    }
    say_files_left(lots.user_saves());
}

/// The limit of the waits of the stop, all together — the writes of the files of the player first,
/// then a thread stuck in the hook of panics before the last stacks (`write_last_stacks`) —, as
/// `registry` resolves `engine.stop.user_files_budget_ms`.
pub(crate) fn user_files_budget(registry: &SettingsRegistry) -> NanoDuration {
    let budget = resolved::<StopSettings>(registry, StopSettings::DECL).user_files_budget_ms;
    NanoDuration::from_millis(u64::from(budget))
}

/// Writes the files of the player that wait, each once: their delay ends now. `lots` runs lots,
/// asleep between two, until every write started has ended or until `deadline` has passed
/// (`engine.stop.user_files_budget_ms` from the start of the stop): it sleeps until the end of a write or until that due,
/// never woken for nothing. Past it, each file not written is counted; its former file stays
/// whole, the write being atomic. Called again, it counts what the first call left once. No file
/// waits: no lot.
fn write_pending_user_files(
    lots: &mut dyn LotsAtTheStop,
    deadline: Nanos,
    report: &mut StopReport,
) {
    let waiting = lots.user_saves().len();
    if waiting > 0 {
        lots.write_saves(deadline);
    }
    let left = lots.user_saves().len();
    report.user_files_written = report
        .user_files_written
        .saturating_add(waiting.saturating_sub(left));
    report.user_files_failed = left;
}

/// Names in the journal each file of the player the stop did not write.
fn say_files_left(left: &[UserSave]) {
    for save in left {
        let file = save.profile.map_or_else(
            || String::from("of the user"),
            |profile| format!("of the profile {profile}"),
        );
        let why = if save.writing || save.waits_for_the_stop() {
            t3dd_base::joined_text!(
                "its write had not ended within ",
                StopSettings::USER_FILES_BUDGET_MS_NAME
            )
        } else {
            "its write failed"
        };
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the file of the player {} was not written at the stop, {}: its former file is kept whole",
            file,
            why
        );
    }
}

/// The end common to both stops, what holds the settings service let go before it (it holds the
/// registry of settings, nothing of the scheduler); in this order: `Scheduler::stop_here`, from
/// this thread whatever other handles of it live; the stacks of panics no service point wrote
/// (`write_last_stacks`, `stacks_limit` what is left then of the limit of the stop); the jobs of the
/// commands still not over told cancelled, each once (`Registry::end_jobs_left`); the last look at the panics of
/// the workers (`panics`, the watch of the host) and the stop on a panic taken; what these two told sorted,
/// when the host holds its sorter (`sorter`: the last emitter of the host, after its last lot,
/// `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`); the registry of commands, or
/// this hold of it, let go here, on the thread of the facade; then, when the host opened the file
/// of the journal (`journal_file`), its last records written and the file closed. Gives whether
/// a stop on a panic was asked during the stop: the exit fails for it.
pub(crate) fn finish(
    scheduler: Arc<Scheduler>,
    commands: Arc<Registry>,
    panics: &WorkerPanicWatch,
    sorter: Option<&mut HostSorter>,
    stacks_limit: impl FnOnce() -> NanoDuration,
    journal_file: bool,
    report: &mut StopReport,
) -> bool {
    // Stopped from this thread, whatever other handles of it live: the stop waits here, where
    // this thread may wait, then this handle is let go.
    report.workers_left = scheduler.stop_here().workers_left;
    write_last_stacks(&scheduler, stacks_limit());
    // No step runs any more: the jobs left, those the scheduler gave back included.
    let cancelled = commands.end_jobs_left();
    if cancelled > 0 {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the stop cancelled {} jobs that had not ended in time",
            cancelled
        );
    }
    // A panic of a worker since the last look of the host — during the stop of the threads of
    // the server, of the modules, of the conductor, or while the scheduler waited for its
    // workers —, under `task.panic.on_system = stop`, asks the stop on it now, the workers gone.
    panics.look(&commands, &scheduler);
    if let Some(sorter) = sorter {
        sorter.sort(&commands);
    }
    let stopped_on_panic = stop_on_panic_taken(&commands);
    drop(scheduler);
    report.registry_ended_here = Arc::try_unwrap(commands).is_ok();
    if journal_file {
        close_journal_file(core::time::Duration::ZERO);
    }
    stopped_on_panic
}

#[cfg(test)]
thread_local! {
    /// Tests only: the limit the last stop of this thread gave to the last stacks.
    pub(crate) static LAST_STACKS_LIMIT: core::cell::Cell<Option<NanoDuration>> =
        const { core::cell::Cell::new(None) };
}

/// Writes the stacks of panics that still wait, before the file of the journal is closed: no
/// service point comes after. A thread stuck inside the hook of panics holds them `limit` at
/// most; the stacks then left are counted in the journal.
fn write_last_stacks(scheduler: &Scheduler, limit: NanoDuration) {
    #[cfg(test)]
    LAST_STACKS_LIMIT.set(Some(limit));
    let left = scheduler.write_last_stacks(limit);
    if left > 0 {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            t3dd_base::joined_text!(
                "{} stacks of panics were not written at the stop: what held them had not ended within ",
                StopSettings::USER_FILES_BUDGET_MS_NAME
            ),
            left
        );
    }
}

/// Fixed (structure): the pause between two looks at a file another thread closes, on an exit that
/// ends the process. Not a setting: `engine.stop.last_drain_ms` bounds the whole wait.
const CLOSING_LOOK: core::time::Duration = core::time::Duration::from_millis(1);

/// Closes the file of the journal the host opened: the last records go into the file while it is
/// open; then it is closed, by a second drain: nothing the host opened stays open after it. Called
/// by the end common to both stops, or, when the conductor runs on a thread of its own, by the
/// main thread once its loop left, so that what the loop said at its end is written. A thread that
/// still serves the file, a disk holding it or its host not stopped, closes it itself: awaited
/// `most` at most.
pub(crate) fn close_journal_file(most: core::time::Duration) {
    said_if_busy(t3dd_journal::drain(), "the last records of the stop");
    t3dd_journal::set_journal_file(None);
    said_if_busy(t3dd_journal::drain(), "the closing of its file");
    // The clock of the engine: the one of the system panics on the web.
    let clock = t3dd_base::MonotonicClock::start();
    let since = clock.now();
    while !t3dd_journal::file_request_applied() {
        if clock.now().saturating_since(since) >= NanoDuration::from_duration(most) {
            t3dd_base::say_error!(
                "warning: the file of the journal was not closed at the stop: its disk still holds it"
            );
            return;
        }
        std::thread::sleep(CLOSING_LOOK);
    }
}

/// Whether a stop on a panic was asked since the request was last taken — a panic read during a
/// stop, after the loop or the last run ended —: the request taken, the exit fails for it. Told
/// by `engine.stopped_on_panic` already, unless a panic was told before: never told twice.
fn stop_on_panic_taken(commands: &Registry) -> bool {
    t3dd_command::published::<StopAsk>(commands)
        .is_some_and(|ask| ask.take() == Some(ExitCause::StoppedOnPanic))
}

/// Takes the dedicated threads of the server, or of the program beside a conductor, each asked to
/// stop: the first step of both stops, which counts those left at its end (`threads_running`).
pub(crate) fn ask_threads_to_end(threads: &Mutex<Vec<DedicatedThread>>) -> Vec<DedicatedThread> {
    let threads: Vec<DedicatedThread> = threads.locked().drain(..).collect();
    for thread in &threads {
        thread.request_stop();
    }
    threads
}

/// How many of `threads` still run.
pub(crate) fn threads_running(threads: &[DedicatedThread]) -> usize {
    threads
        .iter()
        .filter(|thread| !thread.is_finished())
        .count()
}

/// Stops a host without a track: what `serve_without_track` does once its server ended. In
/// this order: the threads of the server asked to stop, then the files of the player that wait
/// written, the jobs of the commands ended and the files of the player changed meanwhile written
/// (`serve_the_stop`), then the common end (`finish`), with its last look at the panics of the
/// workers; a thread of the server is counted as left only when it still runs once all this is done.
/// Gives the report and the cause the host stopped by: the one its loop took, or a stop on a
/// panic read during this stop (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), which wins.
pub fn stop(
    mut service_loop: ServiceOnlyLoop,
    threads: &Arc<Mutex<Vec<DedicatedThread>>>,
) -> (StopReport, Option<ExitCause>) {
    let mut report = StopReport::default();
    // From now on a stop signal asks nothing more: it is a signal during a stop, which may still
    // end the process until the watch is let go once the stop is done.
    let budget = user_files_budget(service_loop.lent.service.registry());
    if let Some(signals) = &service_loop.signals {
        signals.stop_asking(budget);
    }
    let threads = ask_threads_to_end(threads);
    // Whether a lot is left to run or not: the end of the workers waits for the nudge.
    if let Some(trims) = service_loop.trims() {
        trims.close();
    }
    // One due for every wait of the stop: the files of the player first, the last stacks of
    // panics with what is left.
    let clock = service_loop.clock;
    let deadline = clock.now().saturating_add(budget);
    let commands = Arc::clone(&service_loop.commands);
    serve_the_stop(&mut service_loop, &commands, deadline, &mut report);
    drop(commands);
    let ServiceOnlyLoop {
        commands,
        scheduler,
        lent,
        socle,
        panics,
        stopped_by,
        signals,
        mut sorter,
        ..
    } = service_loop;
    // The settings service goes first.
    drop(lent);
    // A panic read by a lot of the stop, or by the last look of the common end, wins.
    let stopped_by = finish(
        scheduler,
        commands,
        &panics,
        Some(&mut sorter),
        || deadline.saturating_since(clock.now()),
        socle.holds_journal_file(),
        &mut report,
    )
    .then_some(ExitCause::StoppedOnPanic)
    .or(stopped_by);
    report.threads_left = threads_running(&threads);
    // The stop is done: the system's default comes back to the stop signals.
    drop(signals);
    (report, stopped_by)
}

/// Says on the standard error, the one place left once the host stops, a drain of the journal
/// that could not be made: another drain was at work. A standard error that cannot be written (a
/// terminal gone) is passed over: this runs on the way to a forced exit too, which nothing may
/// stop with a panic.
fn said_if_busy(drained: t3dd_journal::DrainReport, what: &str) {
    if drained.busy {
        t3dd_base::say_error!("warning: the journal could not be drained at the stop: {what} wait");
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use t3dd_base::NanoDuration;
    use t3dd_base::test_support::TEST_WAIT_LIMIT;
    use t3dd_command::test_support::Heard;
    use t3dd_command::{JobState, Registry};

    use super::{StopReport, write_pending_user_files};
    use crate::boot::ProgramCommands;
    use crate::engine_commands::{
        PANICS_READ_AT_MOST, a_worker_panics, a_worker_panics_in, wait_until,
    };
    use crate::service_only::test_host::{
        TRIAL_PROGRAM, TestHost, end_told, host, host_of, host_of_project, host_on_project,
        trial_job,
    };

    /// Fixed (test): the budget of the writes of the stop, in milliseconds, twice
    /// `TEST_WAIT_LIMIT`: the stop never gives up a write the test holds less than it.
    const STOP_BUDGET_MS: u128 = TEST_WAIT_LIMIT.as_millis() * 2;
    // The budget of the writes of the stop stays within its setting.
    const _: () = assert!(
        STOP_BUDGET_MS <= crate::settings::foundation::STOP_USER_FILES_BUDGET_MS_HIGHEST as u128
    );

    /// A host without a track under `task.panic.on_system = stop`, its first lot run, and what
    /// hears `engine.stopped_on_panic` on it.
    #[track_caller]
    fn panic_stop_heard() -> (TestHost, Arc<Registry>, Heard) {
        let mut test = host(&["--set=task.panic.on_system=stop"]);
        test.host.service_loop().lot();
        let commands = Arc::clone(test.host.commands());
        let heard = Heard::sorted_by_the_host(&commands, &["engine.stopped_on_panic"])
            .unwrap_or_else(|said| panic!("{said}"));
        (test, commands, heard)
    }

    /// A panic of a worker under `task.panic.on_system = stop` that comes during the stop of a
    /// host without a track — while the stop waits for a file of the player being written — is
    /// read by the stop, told once, and fails the exit, though the server ended well; the file
    /// is written all the same, though that worker was the only one of the service. Faults
    /// posed: the code of the exit decided by the loop alone, before the stop → a success; the
    /// last worker of service not replaced → the file never written.
    #[test]
    fn a_panic_during_the_stop_of_a_host_without_a_track_fails_the_exit() {
        let stop_budget = format!("--set=engine.stop.user_files_budget_ms={STOP_BUDGET_MS}");
        let mut test = host(&[
            "--set=task.panic.on_system=stop",
            "--set=setting.user_save_delay_ms=60000",
            // One worker of service, which panics and leaves: the write of the file ends on the
            // one that takes its place.
            "--set=task.service_workers=1",
            &stop_budget,
        ]);
        test.host.service_loop().lot();
        test.host.settings_service().mark_user_changed(None);
        test.files.answer_later(true);
        let commands = Arc::clone(test.host.commands());
        let mut heard = Heard::sorted_by_the_host(&commands, &["engine.stopped_on_panic"])
            .unwrap_or_else(|said| panic!("{said}"));
        let scheduler = Arc::clone(&test.host.service_loop().scheduler);
        let files = Arc::clone(&test.files);
        let waker = Arc::clone(test.host.service_loop().waker());
        // Once the stop writes the file of the player, held: a worker panics, then the write
        // ends and the loop is woken for it.
        let during = std::thread::spawn(move || {
            wait_until(
                || files.held() >= 1,
                "the stop writes the file of the player",
                TEST_WAIT_LIMIT,
            );
            a_worker_panics_in(t3dd_tasks::Band::Service, &scheduler, TEST_WAIT_LIMIT);
            drop(scheduler);
            files.answer_later(false);
            let _ended = files.release();
            waker.wake();
        });
        let (code, report) = test.host.serve_and_report(Box::new(|_served| Ok(())));
        assert!(during.join().is_ok(), "the thread of the test ends");
        assert_eq!(report.user_files_written, 1, "{report:?}");
        assert_eq!(code, std::process::ExitCode::FAILURE, "{report:?}");
        assert_eq!(
            heard.all(&commands, PANICS_READ_AT_MOST).len(),
            1,
            "engine.stopped_on_panic told once"
        );
    }

    /// The stop of a host without a track whose loop left: the end of a job deposited after the
    /// last lot is applied by a lot of the stop, told finished and once; a job that waits for
    /// something that never comes is told cancelled, once. Faults posed: no lot for the jobs and
    /// no last telling → neither end is told; the last telling alone → the job that had finished is
    /// told cancelled.
    #[test]
    fn the_stop_tells_the_end_of_each_job_once() {
        let mut test = host_of(TRIAL_PROGRAM, &[]);
        test.host.service_loop().lot();
        let commands = Arc::clone(test.host.commands());
        let mut heard = Heard::sorted_by_the_host(&commands, &["job.finished"])
            .unwrap_or_else(|said| panic!("{said}"));
        let waiting = trial_job(&commands, "session.trial.wait", JobState::Running);
        let ended = trial_job(&commands, "session.trial.run", JobState::Finishing);
        let threads = Arc::clone(&test.host.threads);
        let (report, _cause) = super::stop(test.host.service_loop, &threads);
        let told = |job, heard: &mut Heard| end_told(heard, &commands, job);
        assert_eq!(
            told(ended, &mut heard),
            (1, Some(JobState::Finished)),
            "{report:?}"
        );
        assert_eq!(
            told(waiting, &mut heard),
            (1, Some(JobState::Cancelled)),
            "{report:?}"
        );
    }

    /// A value of the player that a lot of the jobs applies at the stop, answered done, is written in
    /// its file. Fault posed: the files written before the jobs alone → the value is lost.
    #[test]
    fn a_value_of_the_player_applied_with_the_jobs_is_written() {
        let mut test = host_of(TRIAL_PROGRAM, &["--set=setting.user_save_delay_ms=60000"]);
        test.host.service_loop().lot();
        let commands = Arc::clone(test.host.commands());
        let _waiting = trial_job(&commands, "session.trial.wait", JobState::Running);
        let mut person = t3dd_command::test_support::interface_person();
        let set = commands.call(
            &mut person,
            t3dd_command::CallRequest::json(
                t3dd_settings::commands::commands::UserSetCommand::NAME,
                r#"{"name":"setting.list_page_size","value":"42"}"#,
            ),
        );
        assert!(
            matches!(set, t3dd_command::CallTicket::Queued(_)),
            "the value waits for a lot"
        );
        let threads = Arc::clone(&test.host.threads);
        let (report, _cause) = super::stop(test.host.service_loop, &threads);
        assert_eq!(
            (report.user_files_written, report.user_files_failed),
            (1, 0),
            "{report:?}"
        );
    }

    /// While the jobs are ended, no lot starts the write of a file of the player: a write is a job,
    /// cancelled at once and started again until the due. The file waits for the write after them.
    /// Fault posed: the lots go on starting the writes → the file is written, or being written.
    #[test]
    fn no_write_starts_while_the_jobs_end() {
        use super::LotsAtTheStop as _;
        let mut test = host_of(TRIAL_PROGRAM, &["--set=setting.user_save_delay_ms=60000"]);
        test.host.service_loop().lot();
        let commands = Arc::clone(test.host.commands());
        let _waiting = trial_job(&commands, "session.trial.wait", JobState::Running);
        let lots = test.host.service_loop();
        let deadline = far_due(lots);
        lots.flush_saves(deadline);
        lots.lent.service.mark_user_changed(None);
        lots.end_the_jobs(deadline);
        assert!(
            matches!(lots.user_saves(), [save] if !save.writing),
            "{:?}",
            lots.user_saves()
        );
        lots.write_saves(deadline);
        assert!(lots.user_saves().is_empty(), "{:?}", lots.user_saves());
    }

    /// The due the lots of `lots` write the files of the player by, far above what they take.
    fn far_due(lots: &crate::service_only::ServiceOnlyLoop) -> t3dd_base::Nanos {
        lots.now()
            .saturating_add(NanoDuration::from_duration(TEST_WAIT_LIMIT))
    }

    /// A file of the player changed again while the stop writes it is written again, its delay not
    /// awaited. Fault posed: a change after the first write taken for tried → the file is left.
    #[test]
    fn a_file_changed_during_its_write_at_the_stop_is_written_again() {
        use super::LotsAtTheStop as _;
        let mut test = host(&["--set=setting.user_save_delay_ms=60000"]);
        let files = Arc::clone(&test.files);
        let lots = test.host.service_loop();
        lots.lot();
        let deadline = far_due(lots);
        lots.flush_saves(deadline);
        files.answer_later(true);
        lots.lent.service.mark_user_changed(None);
        wait_until(
            || {
                lots.lot();
                files.held() > 0
            },
            "the write of the file of the player began",
            TEST_WAIT_LIMIT,
        );
        lots.lent.service.mark_user_changed(None);
        files.answer_later(false);
        files.release();
        lots.write_saves(deadline);
        assert!(lots.user_saves().is_empty(), "{:?}", lots.user_saves());
    }

    /// A save refused because the queue of the calls is full is tried again once a lot emptied it.
    /// Fault posed: the refusal taken for a write tried → the file is left.
    #[test]
    fn a_full_queue_never_loses_a_file_at_the_stop() {
        use super::LotsAtTheStop as _;
        /// Fixed (test): the places of the queue, few enough to fill it.
        const PLACES: usize = 16;
        // The project gives it: a file of the project may set it, never the command line.
        let project = format!(
            "format = \"t3dd.settings.v1\"\n[values]\n\"command.inbound_capacity\" = {PLACES}\n"
        );
        let mut test = host_on_project(
            &[(t3dd_settings::PROJECT_FILE, project.as_str())],
            &["--set=setting.user_save_delay_ms=60000"],
        );
        test.host.service_loop().lot();
        let commands = Arc::clone(test.host.commands());
        let mut person = t3dd_command::test_support::interface_person();
        // Dry runs: a call that changed the file would have it written again, and hide the loss.
        let full = (0..=PLACES).any(|_| {
            let asked = commands.call(
                &mut person,
                t3dd_command::CallRequest::json(
                    t3dd_settings::commands::commands::UserSetCommand::NAME,
                    r#"{"name":"setting.list_page_size","value":"42"}"#,
                )
                .dry_run(),
            );
            matches!(
                asked,
                t3dd_command::CallTicket::Ready(refused)
                    if refused.error_code() == Some(t3dd_command::codes::BUSY)
            )
        });
        assert!(full, "the queue of the calls is full");
        drop(commands);
        let lots = test.host.service_loop();
        let deadline = far_due(lots);
        lots.lent.service.mark_user_changed(None);
        lots.write_saves(deadline);
        assert!(!lots.stop_due_past(), "the stop waited for its due");
        assert!(lots.user_saves().is_empty(), "{:?}", lots.user_saves());
    }

    /// A write that fails at the stop is tried once, even without a delay between two writes
    /// (`setting.user_save_delay_ms = 0`), and never holds the stop until its due. Fault posed: a
    /// file tried as long as it is due → the stop waits for its due.
    #[test]
    fn a_write_that_fails_never_holds_the_stop() {
        use super::LotsAtTheStop as _;
        /// Fixed (test): more files written than the writes that succeed.
        const TRIES: usize = 4;
        let mut test = host(&["--set=setting.user_save_delay_ms=0"]);
        let files = Arc::clone(&test.files);
        let lots = test.host.service_loop();
        lots.lot();
        let deadline = far_due(lots);
        // The storage refuses every write but the first.
        files.fail_writes_after(1);
        for _ in 0..TRIES {
            lots.lent.service.mark_user_changed(None);
            lots.write_saves(deadline);
        }
        assert!(!lots.stop_due_past(), "the stop waited for its due");
        assert_eq!(lots.user_saves().len(), 1, "{:?}", lots.user_saves());
    }

    /// A machine that saves its energy pauses the background jobs, the write of a file of the
    /// player among them: the stop writes the file all the same. Fault posed: the pause not lifted
    /// → the stop waits its whole due and the file is left.
    #[test]
    fn the_stop_writes_the_file_of_the_player_while_the_machine_saves_energy() {
        let mut test = host_of(
            ProgramCommands::NONE,
            &["--set=setting.user_save_delay_ms=60000"],
        );
        let lots = test.host.service_loop();
        lots.lot();
        let saving =
            t3dd_topology::test_support::energy_state(true, t3dd_topology::ThermalLevel::Cool);
        lots.scheduler.set_energy_state(&saving);
        assert!(lots.scheduler.status().jobs.background_paused, "paused");
        lots.lent.service.mark_user_changed(None);
        let threads = Arc::clone(&test.host.threads);
        let (report, _cause) = super::stop(test.host.service_loop, &threads);
        assert_eq!(
            (report.user_files_written, report.user_files_failed),
            (1, 0),
            "{report:?}"
        );
    }

    /// The write of a file of the player refused because the jobs hold every place
    /// (`job.max_running`) is tried once more after the stop ended them. Fault posed: a change
    /// tried once in the whole stop → the file is left.
    #[test]
    fn a_file_refused_for_want_of_a_place_is_written_after_the_jobs() {
        let project = "format = \"t3dd.settings.v1\"\n[values]\n\"job.max_running\" = 1\n";
        let mut test = host_of_project(
            TRIAL_PROGRAM,
            &[(t3dd_settings::PROJECT_FILE, project)],
            &["--set=setting.user_save_delay_ms=60000"],
        );
        test.host.service_loop().lot();
        let commands = Arc::clone(test.host.commands());
        let _waiting = trial_job(&commands, "session.trial.wait", JobState::Running);
        drop(commands);
        test.host
            .service_loop()
            .lent
            .service
            .mark_user_changed(None);
        let threads = Arc::clone(&test.host.threads);
        let (report, _cause) = super::stop(test.host.service_loop, &threads);
        assert_eq!(
            (report.user_files_written, report.user_files_failed),
            (1, 0),
            "{report:?}"
        );
    }

    /// With no time at all for the waits of the stop (`engine.stop.user_files_budget_ms = 0`), a
    /// job still going on is told cancelled all the same, once. Fault posed: no last telling →
    /// its end is never told.
    #[test]
    fn a_job_left_at_the_due_of_the_stop_is_told_cancelled() {
        let mut test = host_of(
            TRIAL_PROGRAM,
            &[
                "--set=engine.stop.user_files_budget_ms=0",
                "--set=task.service_workers=0",
            ],
        );
        test.host.service_loop().lot();
        let commands = Arc::clone(test.host.commands());
        let mut heard = Heard::sorted_by_the_host(&commands, &["job.finished"])
            .unwrap_or_else(|said| panic!("{said}"));
        // Without a worker of service, and no lot run: its first step waits.
        let job = trial_job(&commands, "session.trial.wait", JobState::Running);
        let threads = Arc::clone(&test.host.threads);
        let (report, _cause) = super::stop(test.host.service_loop, &threads);
        assert_eq!(
            end_told(&mut heard, &commands, job),
            (1, Some(JobState::Cancelled)),
            "{report:?}"
        );
    }

    /// Without a worker of service (`task.service_workers = 0`), the loop of a host without a track
    /// plays the work of the service itself, the stop included: the file of the player is written.
    /// Fault posed: nobody plays it → the stop waits its whole budget and the file is not written.
    #[test]
    fn the_stop_without_a_worker_of_service_writes_the_file_of_the_player() {
        let mut test = host(&[
            "--set=setting.user_save_delay_ms=60000",
            "--set=task.service_workers=0",
        ]);
        test.host.service_loop().lot();
        test.host.settings_service().mark_user_changed(None);
        let (code, report) = test.host.serve_and_report(Box::new(|_served| Ok(())));
        assert_eq!(
            (report.user_files_written, report.user_files_failed),
            (1, 0),
            "{report:?}"
        );
        assert_eq!(code, std::process::ExitCode::SUCCESS, "{report:?}");
    }

    /// Without a worker of service, a task of the service that panics on the thread of the loop
    /// during the stop never ends the loop: the file of the player is written, and the exit fails
    /// only when the panic stops the engine (`task.panic.on_system = stop`), told once. Fault
    /// posed: the panic goes on through the loop → the host falls, its file never written.
    #[test]
    fn a_task_that_panics_on_the_loop_leaves_the_stop_whole() {
        for (policy, told, expected) in [
            ("suspend", 0, std::process::ExitCode::SUCCESS),
            ("stop", 1, std::process::ExitCode::FAILURE),
        ] {
            let on_system = format!("--set=task.panic.on_system={policy}");
            let mut test = host(&[
                "--set=setting.user_save_delay_ms=60000",
                "--set=task.service_workers=0",
                &on_system,
            ]);
            test.host.service_loop().lot();
            test.host.settings_service().mark_user_changed(None);
            let commands = Arc::clone(test.host.commands());
            let mut heard = Heard::sorted_by_the_host(&commands, &["engine.stopped_on_panic"])
                .unwrap_or_else(|said| panic!("{said}"));
            let posted = test.host.service_loop().scheduler.spawn_boxed(
                t3dd_tasks::Band::Service,
                t3dd_tasks::TaskTraits::default(),
                Box::new(|_context| panic!("the trial panic of a task played by the loop")),
            );
            assert!(posted.is_ok(), "the task that panics is posted");
            let (code, report) = test.host.serve_and_report(Box::new(|_served| Ok(())));
            assert_eq!(
                (report.user_files_written, report.user_files_failed),
                (1, 0),
                "{policy}: {report:?}"
            );
            assert_eq!(code, expected, "{policy}: {report:?}");
            assert_eq!(
                heard.all(&commands, PANICS_READ_AT_MOST).len(),
                told,
                "{policy}: engine.stopped_on_panic"
            );
        }
    }

    /// A panic of a worker that comes after the last lot of the loop of a host without a track,
    /// no file of the player waiting — the stop runs no lot —, is read by the last look of the
    /// stop, told once, and fails the exit. Fault posed: no look after the lots of the stop →
    /// nothing told, the exit a success.
    #[test]
    fn a_panic_after_the_last_lot_is_read_by_the_stop() {
        let (mut test, commands, mut heard) = panic_stop_heard();
        a_worker_panics(&test.host.service_loop().scheduler, TEST_WAIT_LIMIT);
        let crate::boot::RunningHost {
            service_loop,
            threads,
            _journal_wake,
            ..
        } = test.host;
        let (_report, stopped_by) = super::stop(service_loop, &threads);
        assert_eq!(
            stopped_by,
            Some(crate::ExitCause::StoppedOnPanic),
            "the exit fails"
        );
        assert_eq!(
            heard.all(&commands, PANICS_READ_AT_MOST).len(),
            1,
            "engine.stopped_on_panic told once"
        );
    }

    /// The lines of the stacks of panics of workers told in the journal past the record `after`.
    fn stacks_told(after: u64) -> usize {
        t3dd_journal::test_support::settle();
        t3dd_journal::test_support::messages_after(after, Some(t3dd_tasks::CHANNEL))
            .0
            .iter()
            .filter(|told| told.starts_with("the stack of the panic caught by the worker"))
            .count()
    }

    /// The records of the journal so far.
    fn told_so_far() -> u64 {
        t3dd_journal::test_support::settle();
        t3dd_journal::test_support::messages_after(0, None).1.last
    }

    /// A panic of a worker after the last lot of the loop: no service point comes any more, and
    /// its stack is in the journal once the host stopped. Fault posed: no last writing at the
    /// stop → no stack told.
    #[test]
    fn the_stop_writes_the_stacks_that_wait() {
        let mut test = host(&["--set=task.panic.on_system=stop"]);
        test.host.service_loop().lot();
        let before = told_so_far();
        a_worker_panics(&test.host.service_loop().scheduler, TEST_WAIT_LIMIT);
        let crate::boot::RunningHost {
            service_loop,
            threads,
            _journal_wake,
            ..
        } = test.host;
        let _stopped = super::stop(service_loop, &threads);
        assert!(stacks_told(before) > 0, "the stack of the panic is lost");
    }

    /// The files of the player and the last stacks of panics share one due: files never written
    /// spend it whole, and nothing is left to wait for a thread stuck in the hook of panics.
    /// Fault posed: a limit of its own for the stacks → the whole budget given again.
    #[test]
    fn the_files_of_the_player_and_the_last_stacks_share_one_due() {
        let mut test = host(&[
            "--set=setting.user_save_delay_ms=60000",
            "--set=engine.stop.user_files_budget_ms=20",
        ]);
        test.host.service_loop().lot();
        test.host.settings_service().mark_user_changed(None);
        test.files.answer_later(true);
        let (_code, report) = test.host.serve_and_report(Box::new(|_served| Ok(())));
        assert_eq!(report.user_files_failed, 1, "{report:?}");
        assert_eq!(
            super::LAST_STACKS_LIMIT.get(),
            Some(NanoDuration(0)),
            "the stop waits its limit twice"
        );
    }

    /// An image in flight holds the stack of a panic at a lot of the loop: neither the image nor
    /// its end wakes the loop, and its next lot writes the stack. Fault posed: the stacks said
    /// seen once refused → never written.
    #[test]
    fn a_stack_an_image_held_is_written_at_the_next_lot() {
        let mut test = host(&["--set=task.panic.on_system=stop"]);
        let service_loop = test.host.service_loop();
        service_loop.lot();
        let before = told_so_far();
        service_loop.scheduler.open_frame_run();
        a_worker_panics(&service_loop.scheduler, TEST_WAIT_LIMIT);
        service_loop.lot();
        let _taken = service_loop.waker().take();
        service_loop.lot();
        assert_eq!(stacks_told(before), 0, "written while the image runs");
        service_loop.scheduler.close_frame_run();
        assert!(!service_loop.waker().take(), "woken for a stack");
        // Another test of the program may be inside the hook of panics at this moment.
        wait_until(
            || {
                service_loop.lot();
                stacks_told(before) > 0
            },
            "the stack is written",
            TEST_WAIT_LIMIT,
        );
    }

    /// A panic of a worker that comes while the scheduler of a host without a track waits for
    /// its workers — a task that runs when the stop begins, and panics once the scheduler refuses
    /// a post, its stop asked — is read by the last look of the common end, told once, and fails
    /// the exit. Fault posed: the last look before `Scheduler::stop_here` → nothing told, the
    /// exit a success.
    #[test]
    fn a_panic_while_the_scheduler_stops_is_read_by_the_stop() {
        let (mut test, commands, mut heard) = panic_stop_heard();
        let scheduler = &test.host.service_loop().scheduler;
        // Held weakly: the task never keeps the scheduler past its stop.
        let held = Arc::downgrade(scheduler);
        let running = Arc::new(AtomicBool::new(false));
        let mark = Arc::clone(&running);
        // Set just before the panic meant: a panic of the bounded wait itself, past its bound
        // under a heavy load, is not the one awaited.
        let refused = Arc::new(AtomicBool::new(false));
        let refusal_seen = Arc::clone(&refused);
        let posted = scheduler.spawn_boxed(
            t3dd_tasks::Band::Frame,
            t3dd_tasks::TaskTraits::default(),
            Box::new(move |_context| {
                mark.store(true, Ordering::SeqCst);
                wait_until(
                    || {
                        held.upgrade().is_some_and(|scheduler| {
                            matches!(
                                scheduler.spawn_boxed(
                                    t3dd_tasks::Band::Frame,
                                    t3dd_tasks::TaskTraits::default(),
                                    Box::new(|_context| {}),
                                ),
                                Err(t3dd_tasks::TaskError::Stopping)
                            )
                        })
                    },
                    "the stop of the scheduler",
                    TEST_WAIT_LIMIT,
                );
                refusal_seen.store(true, Ordering::SeqCst);
                panic!("the trial panic of a worker while the scheduler stops");
            }),
        );
        assert!(posted.is_ok(), "the task that waits for the stop is posted");
        wait_until(
            || running.load(Ordering::SeqCst),
            "the task that waits for the stop runs",
            TEST_WAIT_LIMIT,
        );
        let crate::boot::RunningHost {
            service_loop,
            threads,
            _journal_wake,
            ..
        } = test.host;
        let (_report, stopped_by) = super::stop(service_loop, &threads);
        assert!(
            refused.load(Ordering::SeqCst),
            "the task saw the scheduler refuse its post before it panicked"
        );
        assert_eq!(
            stopped_by,
            Some(crate::ExitCause::StoppedOnPanic),
            "the exit fails"
        );
        assert_eq!(
            heard.all(&commands, PANICS_READ_AT_MOST).len(),
            1,
            "engine.stopped_on_panic told once"
        );
    }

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
        let now = test.host.service_loop().now();
        write_pending_user_files(test.host.service_loop(), now, &mut step);
        assert_eq!(step.user_files_failed, 1, "{step:?}");
        let saves = test.host.settings_service().user_saves();
        assert!(
            saves.len() == 1
                && saves
                    .iter()
                    .all(|save| save.writing && save.profile.is_none()),
            "the file of the player is still being written"
        );
        // A thread of the loop writes it: the stop asked before it begins would find none held.
        wait_until(
            || test.files.held() >= 1,
            "the write of the file of the player began",
            TEST_WAIT_LIMIT,
        );
        // The whole stop ends all the same.
        let (_code, report) = test.host.serve_and_report(Box::new(|_served| Ok(())));
        assert_eq!(report.user_files_failed, 1, "{report:?}");
        assert_eq!(report.user_files_written, 0, "{report:?}");
        assert!(test.files.held() >= 1, "the write began and never ended");
    }
}
