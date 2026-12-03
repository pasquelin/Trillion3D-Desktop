//! The module `link` run by the host of the modules as a game runs it: declared, prepared in
//! the background on a scheduler, installed in a world, switched off and on, told of its
//! settings, stopped. Its settings are those a registry of settings derives for a folder of run
//! of the user of the test's own, which goes with the test.

use core::any::{Any, TypeId};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use t3dd_base::{HostSet, KnownModule, ModuleName, MonotonicClock, NanoDuration};
use t3dd_command::{CallSource, WorldAccess, WorldRead};
use t3dd_module::{
    ChangeCause, InitialState, LoadFingerprint, ModuleHost, ModuleHostValues, ModuleState,
    PrepareInputs, PresentModule, RecordedState, ServeLent, ServeReport, Switch, SwitchSense,
};
use t3dd_settings::commands::SettingsService;
use t3dd_settings::fact_names::USER_RUNTIME_DIR;
use t3dd_settings::{
    EntryValue, FactSet, FactValue, ReplyOutcome, SettingList, SettingTarget, SettingValue,
    SettingsBuilder, SettingsEntry, Source, WriteRequest,
};
use t3dd_tasks::{Count, DedicatedRole, NativeThreads, Scheduler, SchedulerConfig, ThreadKind};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

use super::*;
use crate::{LinkScope, MODULE, THREAD_NAME};

/// Fixed (structure): the source of calls the settings service of the tests keeps for its
/// saves, which no test makes.
const SAVES_SOURCE: u32 = 7;

/// Fixed (structure): the invocation of the writes of settings of the tests, which no command
/// makes.
const WRITE_INVOCATION: u64 = 1;

/// The directory of the tests: no module beyond the one present.
static DIRECTORY: &[KnownModule] = &[];

/// Fixed (structure): the dedicated threads the host of the tests admits, far more than the
/// module starts.
const DEDICATED_THREADS: usize = 8;

/// Fixed (structure): the invocation that asks the switches of the tests.
const SWITCH_INVOCATION: u64 = 7;

/// The module `link` of the game, as the generated list names it.
static P_LINK: PresentModule = PresentModule {
    name: ModuleName("link"),
    extra_domains: &[],
    requires: &[],
    hosts: HostSet::of(&[HostKind::Game]),
    switch_needs_admin: true,
    needs: &[],
    initial_state: InitialState {
        development: true,
        shipped: false,
    },
    module: &MODULE,
    reloadable: false,
    fingerprint: LoadFingerprint {
        toolchain: [0; t3dd_module::FINGERPRINT_PART_BYTES],
        build_options: [0; t3dd_module::FINGERPRINT_PART_BYTES],
        api_catalog: [0; t3dd_module::FINGERPRINT_PART_BYTES],
    },
};

/// The values of the host of the tests.
fn values() -> ModuleHostValues {
    ModuleHostValues {
        history_records: NonZeroUsize::MIN.saturating_add(255),
        install_budget_fraction: 0.25,
        prepare_warn: NanoDuration(100_000_000),
        max_dedicated_threads: DEDICATED_THREADS,
        switch_requests_per_module: 4,
        switch_outcomes_kept: NonZeroUsize::MIN.saturating_add(1023),
        blocked_reasons_kept: 1024,
    }
}

/// A scheduler of two workers of frame and one of service, on a machine given rather than
/// read.
fn scheduler() -> Result<Scheduler, Box<dyn Error>> {
    let description = TopologyDescription::of_levels(
        vec![LevelDescription::cores("Performance", 4)],
        128,
        16_384,
    );
    let topology = CpuTopology::from_description(&description)?;
    let config = SchedulerConfig {
        frame_workers: Count::Set(2),
        service_workers: Count::Set(1),
        max_participants: Count::Set(4),
        stack_bytes_frame: 256 << 10,
        stack_bytes_service: 256 << 10,
        arena_initial_bytes: Some(64 << 10),
        ..SchedulerConfig::default()
    };
    Ok(Scheduler::start_with(
        &config,
        &topology,
        Box::new(NativeThreads),
    )?)
}

/// The settings service of a host whose settings `link.*` are those a registry of settings
/// derives when the folder of run of the user is `run` — its private folder is `run/t3dd` —,
/// and a world of the main track that reads them.
pub(super) fn world_reading_link(run: &Path) -> Result<(World, SettingsService), Box<dyn Error>> {
    let mut world = world()?;
    let mut builder = SettingsBuilder::new(DIRECTORY, HostKind::Game, HostProfile::Development);
    builder.add_set(ModuleName("link"), LinkSettings::DECL)?;
    let run = run.to_str().ok_or("the temporary folder is not text")?;
    builder.add_facts(FactSet::new().with(USER_RUNTIME_DIR, FactValue::Text(run.into())));
    let (registry, _) = builder.freeze()?;
    let compiler = registry.profile_compiler();
    let mut settings =
        SettingsService::new(registry, compiler, CallSource::interface(SAVES_SOURCE).id());
    world.install_settings(settings.registry_mut().track_born(TRACK, None, None))?;
    Ok((world, settings))
}

/// One resource of a host of the tests lent to a node as a service lot lends it — the settings
/// service to node S2, the table of reads to the boundary of the main track —: the one resource
/// it presents.
pub(super) struct Lent<T>(pub(super) T);

impl<T: Any + Send + Sync> WorldRead for Lent<T> {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        if id != TypeId::of::<T>() {
            return false;
        }
        f(&self.0);
        true
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl<T: Any + Send + Sync> WorldAccess for Lent<T> {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        if id != TypeId::of::<T>() {
            return false;
        }
        f(&mut self.0);
        true
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// The folder of run of a new host of the tests.
pub(super) fn run_folder() -> Result<Scratch, Box<dyn Error>> {
    new_folder("m")
}

/// A host of the module `link` alone, off at its launch, on a scheduler of its own, its world
/// reading the settings of a folder of run of its own.
pub(super) struct Hosted {
    host: ModuleHost,
    world: World,
    /// The settings service of the host, in which a test writes.
    pub(super) settings: Lent<SettingsService>,
    /// The registry of the commands of the host.
    pub(super) commands: Arc<Registry>,
    scheduler: Scheduler,
    // Declared last: the folder goes once the host and its threads are gone.
    run: Scratch,
}

impl Hosted {
    /// The host of `registry`, the module declared and off.
    fn new(registry: &Arc<Registry>) -> Result<Self, Box<dyn Error>> {
        let run = run_folder()?;
        let (world, settings) = world_reading_link(&run.0)?;
        Self::over(registry, run, world, settings)
    }

    /// The host of `registry`, the module declared and off, its world and its settings service
    /// those of the folder of run `run`.
    pub(super) fn over(
        registry: &Arc<Registry>,
        run: Scratch,
        world: World,
        settings: SettingsService,
    ) -> Result<Self, Box<dyn Error>> {
        let scheduler = scheduler()?;
        let clock = MonotonicClock::start();
        let mut host = ModuleHost::declare(&[&P_LINK], DIRECTORY, values(), clock)?;
        host.prepare_all(
            &scheduler.job_spawner(),
            &scheduler.task_opener(),
            &|_| false,
            &mut |_| PrepareInputs::new(Arc::clone(registry), FactSet::new(), clock),
            &mut |_| {},
        )?;
        host.attach_commands(Arc::clone(registry));
        Ok(Self {
            host,
            world,
            settings: Lent(settings),
            commands: Arc::clone(registry),
            scheduler,
            run,
        })
    }

    /// Writes `value` to the setting `name` from the session, then gives the pass to a service
    /// point of the host, as node S3 takes it: an error when the write is refused, or when the
    /// module is not told.
    fn write(&mut self, name: &str, value: SettingValue) -> Outcome {
        let written = self.settings.0.apply(
            WRITE_INVOCATION,
            SettingsEntry::Write(WriteRequest {
                target: SettingTarget::Name(Box::from(name)),
                value: EntryValue::Value(value),
                source: Source::Session,
                dry_run: false,
            }),
        );
        if !matches!(written, ReplyOutcome::Written(Ok(_))) {
            return Err(format!("{name}: {written:?}").into());
        }
        let report = self.close_pass();
        if report.settings_told == 0 {
            return Err(format!("{name}: the module was not told: {report:?}").into());
        }
        Ok(())
    }

    /// Closes the pass of the settings service, then gives it to a service point of the host,
    /// as node S3 takes it: what the service point did, the modules told of their sets changed.
    pub(super) fn close_pass(&mut self) -> ServeReport {
        // The version for the worlds goes with the pass: the module reads the registry.
        let _version = self.settings.0.close_pass(&self.commands);
        self.serve_lent(true)
    }

    /// The private folder of the module.
    fn private_dir(&self) -> PathBuf {
        private_dir(&self.run)
    }

    /// The files of the host in its private folder: none when the folder is not made.
    fn files(&self) -> Result<usize, Box<dyn Error>> {
        match std::fs::read_dir(self.private_dir()) {
            Ok(entries) => Ok(entries.count()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(0),
            Err(error) => Err(error.into()),
        }
    }

    /// The announcement the module wrote in its private folder.
    pub(super) fn announcement(&self) -> Result<HostAnnouncement, Box<dyn Error>> {
        announced_in(&self.private_dir())
    }

    /// A client of the endpoint the module serves, attached as `identity` with the token of
    /// its announcement.
    pub(super) fn attach(&self, identity: &ClientIdentity) -> Result<LinkClient, Box<dyn Error>> {
        let announcement = self.announcement()?;
        let token = announcement.read_token()?;
        Ok(attach_bounded(&announcement, &token, identity)?)
    }

    /// A client of the endpoint the module serves, which calls a command and reads its answer.
    fn answers(&self) -> Outcome {
        let mut client = self.attach(&ClientIdentity::default())?;
        let envelope = client.call(&ClientCall::new("command.status", "{}"))?;
        assert!(
            text(&envelope)?.contains(r#""status":"done""#),
            "{envelope:?}"
        );
        Ok(())
    }

    /// A client of the endpoint the module serves, whose call waits for a job of `jobs`, which
    /// the test ends: its answer goes out through the outbound queue of `registry` and its
    /// waker, the loop asleep until the waker rings it.
    fn answers_later(&self, registry: &Registry, jobs: &probe::HeldJobs) -> Outcome {
        let (mut client, id) = self.call_waiting_for_its_job(jobs)?;
        jobs.finish(registry);
        let answer = client.receive()?;
        assert_eq!(answer.id, Some(id));
        let envelope = answer.outcome?;
        assert!(
            text(&envelope)?.contains(r#""status":"done""#),
            "{envelope:?}"
        );
        Ok(())
    }

    /// A client of the endpoint the module serves, whose call waits for a job of `jobs`, given
    /// once this returns and held by the test; the number of the call.
    fn call_waiting_for_its_job(
        &self,
        jobs: &probe::HeldJobs,
    ) -> Result<(LinkClient, u64), Box<dyn Error>> {
        let mut client = self.attach(&ClientIdentity::default())?;
        let given = jobs.given();
        let id = client.send(&ClientCall {
            wait_ms: WAITS_FOR_ITS_JOB_MS,
            ..ClientCall::new("probe.text.run", r#"{"bytes":1}"#)
        })?;
        wait_while(|| jobs.given() == given, "the call never gave its job")?;
        Ok((client, id))
    }

    /// The threads of the module `link` the scheduler lists, and their kinds.
    fn link_threads(&self) -> Vec<ThreadKind> {
        self.scheduler
            .thread_list()
            .into_iter()
            .filter(|record| record.name == THREAD_NAME)
            .map(|record| record.kind)
            .collect()
    }

    /// One service point of the main track, its graphs in force.
    fn serve_once(&mut self) {
        self.serve_lent(false);
    }

    /// One service point of the main track, its graphs in force, lent the settings service
    /// when `settings`.
    fn serve_lent(&mut self, settings: bool) -> ServeReport {
        let wanted = self.host.board().wanted_generation();
        self.host.graphs_in_force(wanted);
        let mut ctx = ServiceContext {
            track: TRACK,
            world: &mut self.world,
        };
        self.host.serve(
            &mut ctx,
            ServeLent {
                settings: settings.then_some(&mut self.settings.0),
                budget: None,
            },
        )
    }

    /// The changes of the module the history of the host holds.
    fn changes(&self) -> Vec<(RecordedState, ChangeCause)> {
        let mut changes = Vec::new();
        self.host
            .board()
            .history()
            .read_after(0, |_, change| changes.push((change.state, change.cause)));
        changes
    }

    /// Asks the module on or off, then serves until `done` holds of the host: an error when it
    /// never does.
    fn switch(&mut self, on: bool, done: impl Fn(&Self) -> bool) -> Outcome {
        let sense = if on {
            SwitchSense::On
        } else {
            SwitchSense::Off { cascade: false }
        };
        drop(self.host.board().request(
            "link",
            Switch {
                sense,
                admin: true,
                invocation: SWITCH_INVOCATION,
            },
        )?);
        self.serve_until(done)
    }

    /// Serves until `done` holds of the host: an error when it never does.
    fn serve_until(&mut self, done: impl Fn(&Self) -> bool) -> Outcome {
        let give_up = Instant::now() + READ_GUARD;
        while !done(self) {
            if Instant::now() >= give_up {
                return Err("the host never came to what the test waits for".into());
            }
            self.serve_once();
            std::thread::yield_now();
        }
        Ok(())
    }

    /// Asks the module on, and serves until it runs.
    pub(super) fn switch_on(&mut self) -> Outcome {
        self.switch(true, |hosted| hosted.state() == Some(ModuleState::On))
    }

    /// Asks the module on, and serves until its switch-on failed: a change recorded off, of the
    /// cause `failure`, past the `before` the history held.
    fn switch_on_fails(&mut self) -> Outcome {
        let before = self.changes().len();
        self.switch(true, |hosted| {
            hosted
                .changes()
                .get(before..)
                .is_some_and(|after| after.contains(&(RecordedState::Off, ChangeCause::Failure)))
        })?;
        assert_eq!(self.state(), Some(ModuleState::Off));
        Ok(())
    }

    /// Asks the module off, and serves until it is off, its thread ended and its files removed.
    fn switch_off(&mut self) -> Outcome {
        self.switch(false, |hosted| {
            hosted.state() == Some(ModuleState::Off)
                && hosted.link_threads().is_empty()
                && hosted.files().is_ok_and(|files| files == 0)
        })
    }

    /// The state of the module on the board.
    fn state(&self) -> Option<ModuleState> {
        self.host.board().state_of("link")
    }

    /// Stops the host, then the scheduler.
    pub(super) fn end(mut self) -> Outcome {
        let mut ctx = ServiceContext {
            track: TRACK,
            world: &mut self.world,
        };
        self.host.stop_all(&mut ctx, ChangeCause::HostStop);
        wait_while(
            || !self.link_threads().is_empty(),
            "the thread of the link outlived the host",
        )?;
        self.scheduler.stop();
        Ok(())
    }
}

/// Fixed (structure): the drains of the journal a search waits for, the second started once the
/// first ended, past any record written before the search.
const DRAINS_BEFORE_SEARCH: u32 = 2;

/// The records of the channel of the link numbered past `after` that hold `text`, once every
/// record written before this call is in the history of the journal.
fn journal_lines_after(after: u64, text: &str) -> Result<usize, Box<dyn Error>> {
    struct Search<'a> {
        text: &'a str,
        found: usize,
    }

    impl t3dd_journal::JournalSink for Search<'_> {
        fn record(&mut self, entry: &t3dd_journal::JournalEntry<'_>) {
            let mut message = String::new();
            if entry.write_message(&mut message).is_ok() && message.contains(self.text) {
                self.found += 1;
            }
        }

        fn gap(&mut self, _: &t3dd_journal::JournalGap) {}
    }

    let give_up = Instant::now() + READ_GUARD;
    let mut drained = 0;
    while drained < DRAINS_BEFORE_SEARCH {
        if Instant::now() >= give_up {
            return Err("the journal was never drained".into());
        }
        if t3dd_journal::drain().busy {
            std::thread::yield_now();
        } else {
            drained += 1;
        }
    }
    let filter = t3dd_journal::JournalFilter {
        channel: Some(crate::CHANNEL),
        ..t3dd_journal::JournalFilter::ALL
    };
    let mut search = Search { text, found: 0 };
    let read = t3dd_journal::read_after(after, &filter, &mut search);
    if read.missed > 0 {
        return Err(format!("{} records were lost before the search", read.missed).into());
    }
    Ok(search.found)
}

/// Switched off — at its launch, or after it ran —, the module costs no thread and no file;
/// switched on, its one thread serves, and nothing is left once it is off again.
#[test]
fn no_link_thread_when_off() -> Outcome {
    let registry = registry()?;
    let mut hosted = Hosted::new(&registry)?;
    let threads = hosted.scheduler.thread_list().len();
    // Off at the launch: nothing made, not even its private folder.
    hosted.serve_once();
    assert_eq!(hosted.state(), Some(ModuleState::Off));
    assert!(hosted.link_threads().is_empty());
    assert_eq!(hosted.scheduler.thread_list().len(), threads);
    assert!(!hosted.private_dir().exists());
    hosted.switch_on()?;
    assert_eq!(hosted.link_threads().len(), 1);
    assert!(hosted.files()? > 0);
    // Off again: its thread ends, its files go.
    hosted.switch_off()?;
    assert_eq!(hosted.scheduler.thread_list().len(), threads);
    hosted.end()
}

/// Running, the module holds the threads of the form of its endpoint, and not one more: the
/// form B serves every connection on one thread, of the role of a service.
#[test]
fn link_threads_match_form() -> Outcome {
    let registry = registry()?;
    let mut hosted = Hosted::new(&registry)?;
    hosted.switch_on()?;
    assert_eq!(
        hosted.link_threads(),
        [ThreadKind::Dedicated(DedicatedRole::Service)]
    );
    // Connections and calls make no thread.
    hosted.answers()?;
    hosted.answers()?;
    assert_eq!(hosted.link_threads().len(), 1);
    hosted.end()
}

/// Switched off then on, the module answers again, an answer that comes later included: the
/// doorbell the host holds for it outlives each life, and the one waker the registry took rings
/// the loop of the life that serves now.
#[test]
fn a_link_switched_off_then_on_answers_again() -> Outcome {
    let (registry, jobs) = probe::registry()?;
    let mut hosted = Hosted::new(&registry)?;
    hosted.switch_on()?;
    hosted.answers()?;
    hosted.switch_off()?;
    hosted.switch_on()?;
    hosted.answers()?;
    hosted.answers_later(&registry, &jobs)?;
    hosted.end()
}

/// A preparation given no copy of `link.*` opens with the defaults and says so once, naming the
/// three settings of the restart; given its copy, it takes it and says nothing.
#[test]
fn a_preparation_without_its_settings_says_it_takes_the_defaults() -> Outcome {
    let said = "opens without the copy of its settings: link.socket_dir, link.local_transport and link.max_message_bytes take their defaults";
    let after = t3dd_journal::newest_sequence();
    assert_eq!(crate::module::settings_of(None), LinkSettings::default());
    assert_eq!(journal_lines_after(after, said)?, 1);
    let given = LinkSettings {
        max_connections: 1,
        ..LinkSettings::default()
    };
    let after = t3dd_journal::newest_sequence();
    assert_eq!(crate::module::settings_of(Some(&given)), given);
    assert_eq!(journal_lines_after(after, said)?, 0);
    Ok(())
}

/// Fixed (structure): the service points a test serves to see that a count read stays as it is.
const SERVES_TO_SEE_IT_STAY: usize = 64;

/// An answer put in the outbound queue while the module is off — the end of the job of a call of
/// the life before — is read as the next life starts, with no client come, no other answer and
/// no call through the gate: counted unclaimed by the new life, once. Its counters are read
/// through the handle of its endpoint: a call of `link.status` would ring the new life, which
/// would then read the queue even without the pass of its start.
#[test]
fn an_answer_come_while_off_is_read_as_the_next_life_starts() -> Outcome {
    let (registry, jobs) = probe::registry()?;
    let mut hosted = Hosted::new(&registry)?;
    hosted.switch_on()?;
    let (client, _) = hosted.call_waiting_for_its_job(&jobs)?;
    hosted.switch_off()?;
    // The job ends while the module is off: its answer waits in the queue, no thread of the
    // link runs to read it, and the waker rings no loop.
    jobs.finish(&registry);
    assert!(hosted.link_threads().is_empty());
    hosted.switch_on()?;
    let life = crate::module::lives::newest(&registry).ok_or("no life of the module")?;
    wait_while(
        || life.status().unclaimed == 0,
        "the new life never read the answer come while off",
    )?;
    for _ in 0..SERVES_TO_SEE_IT_STAY {
        hosted.serve_once();
        std::thread::yield_now();
    }
    assert_eq!(life.status().unclaimed, 1);
    drop(client);
    hosted.end()
}

/// A preparation that fails — its private folder not the user's alone — leaves the doorbell
/// with the host: the next preparation finds it, and the module answers.
#[test]
fn a_link_whose_preparation_failed_answers_after_the_next_one() -> Outcome {
    use std::os::unix::fs::PermissionsExt as _;

    let registry = registry()?;
    let mut hosted = Hosted::new(&registry)?;
    let dir = hosted.private_dir();
    std::fs::create_dir(&dir)?;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755))?;
    hosted.switch_on_fails()?;
    assert!(hosted.link_threads().is_empty());
    assert_eq!(hosted.files()?, 0);
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    hosted.switch_on()?;
    hosted.answers()?;
    hosted.end()
}

/// A registry that holds the waker of another entry point refuses the module: it stays off,
/// and nothing it opened stays — no thread, no file.
#[test]
fn a_link_refuses_to_start_when_the_waker_is_taken() -> Outcome {
    let registry = registry()?;
    let other = LinkDoorbell::new()?;
    other.install_in(&registry)?;
    let mut hosted = Hosted::new(&registry)?;
    let after = t3dd_journal::newest_sequence();
    hosted.switch_on_fails()?;
    // Refused for the waker taken, said in the journal of the link.
    assert_eq!(
        journal_lines_after(after, "holds the waker of another entry point")?,
        1
    );
    assert!(hosted.link_threads().is_empty());
    assert_eq!(hosted.files()?, 0);
    assert!(!hosted.private_dir().exists(), "nothing was opened");
    hosted.end()
}

/// Sends `sent` on `raw` while the endpoint turns at `start`, then reads `count` messages: what
/// each says (`answer_of`).
fn exchanged(
    stepped: &mut Stepped,
    raw: &UnixStream,
    sent: Vec<u8>,
    count: usize,
    start: Instant,
) -> Result<Vec<String>, Box<dyn Error>> {
    let messages = while_turning(stepped, raw, start, move |raw| {
        send_raw(raw, &sent)?;
        (0..count)
            .map(|_| read_raw(raw))
            .collect::<std::io::Result<Vec<_>>>()
    })?;
    messages
        .iter()
        .map(|message| answer_of(message).map(|(_, said)| said))
        .collect()
}

/// A connection of `stepped` that greeted, its welcome read.
fn greeted(stepped: &mut Stepped, start: Instant) -> Result<UnixStream, Box<dyn Error>> {
    let mut raw = stepped.raw()?;
    let before = stepped.endpoint.greeted();
    send_raw(&mut raw, &hello(&stepped.token))?;
    stepped.turn_until(start, |endpoint| endpoint.greeted() == before + 1)?;
    welcomed(&mut raw)?;
    Ok(raw)
}

/// `link.max_connections`, a setting that takes effect without a restart, changed through node
/// S3 of the host the module runs in while it serves, is seen at the next connection; the
/// connections open keep their places.
#[test]
fn a_hot_link_setting_takes_effect_without_a_restart() -> Outcome {
    let registry = registry()?;
    let mut hosted = Hosted::new(&registry)?;
    hosted.switch_on()?;
    let announcement = hosted.announcement()?;
    let token = announcement.read_token()?;
    let mut open = attach_bounded(&announcement, &token, &ClientIdentity::default())?;
    open.call(&ClientCall::new("command.status", "{}"))?;
    // One place written by the session while it serves: the next connection is refused at the
    // new bound, the open one is still served.
    hosted.write("link.max_connections", SettingValue::Unsigned(1))?;
    let mut next = raw(&announcement)?;
    assert!(matches!(
        wire::read_to_client(&read_raw(&mut next)?)?,
        ToClient::Refused { code, .. } if code == "command.busy"
    ));
    let envelope = open.call(&ClientCall::new("command.status", "{}"))?;
    assert!(
        text(&envelope)?.contains(r#""status":"done""#),
        "{envelope:?}"
    );
    drop((open, next));
    hosted.end()
}

/// `link.write_timeout_ms` lowered while a client takes nothing: the deadline of its answer is
/// the new one from the next turn, and it is cut there.
#[test]
fn a_hot_write_timeout_takes_effect_at_the_next_turn() -> Outcome {
    let settings = small_buffers(60_000);
    let (registry, _jobs) = probe::registry()?;
    let mut stepped = Stepped::open_on(registry, settings.clone())?;
    let mut told = Told::over(&stepped.endpoint)?;
    let mut raw = stepped.raw()?;
    let mut sent = hello(&stepped.token);
    let long = 16 * crate::SOCKET_BUFFER_LEAST;
    push_call(
        &mut sent,
        1,
        "probe.text.get",
        &format!(r#"{{"bytes":{long}}}"#),
    );
    send_raw(&mut raw, &sent)?;
    let start = Instant::now();
    let before = Duration::from_millis(u64::from(settings.write_timeout_ms));
    stepped.turn_until(start, |endpoint| {
        endpoint.next_timeout(start) == Some(before)
    })?;
    let lowered = LinkSettings {
        write_timeout_ms: 10,
        ..settings
    };
    told.tell(&lowered);
    stepped.turn_until(start, |endpoint| endpoint.hot_changes_read() == 1)?;
    let after = Duration::from_millis(u64::from(lowered.write_timeout_ms));
    assert_eq!(stepped.endpoint.next_timeout(start), Some(after));
    stepped.turn_now(start + after)?;
    let status = stepped.endpoint.handle().status();
    assert_eq!((status.cut_slow, status.open), (1, 0));
    drop(raw);
    Ok(())
}

/// `link.request_keys_kept` lowered to none while a source lives: a call again with its key is
/// applied again, where a key kept gave back the first answer.
#[test]
fn the_keys_kept_follow_their_count_set_live() -> Outcome {
    let settings = LinkSettings::default();
    let mut stepped = Stepped::open(settings.clone())?;
    let mut told = Told::over(&stepped.endpoint)?;
    let start = Instant::now();
    let raw = greeted(&mut stepped, start)?;
    let twice = |key: &'static str| {
        let mut sent = Vec::new();
        for id in 1..=2 {
            push_call_with(&mut sent, id, "command.status", "{}", |call| {
                call.request_key = Some(key);
            });
        }
        sent
    };
    let kept = exchanged(&mut stepped, &raw, twice("k-kept"), 2, start)?;
    assert_eq!(kept[0], kept[1]);
    told.tell(&LinkSettings {
        request_keys_kept: 0,
        ..settings
    });
    stepped.turn_until(start, |endpoint| endpoint.hot_changes_read() == 1)?;
    let applied = exchanged(&mut stepped, &raw, twice("k-applied"), 2, start)?;
    assert_ne!(applied[0], applied[1]);
    Ok(())
}

/// A change of `link.*` reaches the loop without an allocation: words written, and one ring.
/// That it takes no lock is not counted here: what the loop and its handles share holds none.
#[test]
fn a_link_setting_change_allocates_nothing() -> Outcome {
    let settings = LinkSettings::default();
    let mut stepped = Stepped::open(settings.clone())?;
    let mut told = Told::over(&stepped.endpoint)?;
    // Every value that takes effect without a restart changed, the lists of scopes included.
    let changed = LinkSettings {
        max_connections: 2,
        socket_buffer_bytes: crate::SOCKET_BUFFER_LEAST,
        request_keys_kept: 3,
        request_keys_bytes: crate::MESSAGE_BYTES_LEAST,
        write_timeout_ms: 20,
        greeting_timeout_ms: 30,
        greeting_max_bytes: 512,
        grants: SettingList::of(&[LinkScope::Observe]),
        terminal_grants: SettingList::of(&[crate::TerminalScope::Observe]),
        confirm_classes: SettingList::of(&[crate::LinkClass::External]),
        ..settings
    };
    let counted = allocation_counter::measure(|| told.tell(&changed));
    assert_eq!(counted.count_total, 0, "{counted:?}");
    assert_eq!(stepped.endpoint.hot_changes_written(), 1);
    // The loop reads them all, and they are those told.
    stepped.turn_until(Instant::now(), |endpoint| endpoint.hot_changes_read() == 1)?;
    assert!(stepped.endpoint.holds_hot(&changed));
    Ok(())
}

/// Each value that takes effect without a restart changed alone — each list of scopes alone
/// too —, then set back: each change is counted, rings the loop, and the loop holds it at its
/// next turn.
#[test]
fn each_hot_link_setting_changed_alone_rings_the_loop() -> Outcome {
    let settings = LinkSettings::default();
    let mut stepped = Stepped::open(settings.clone())?;
    let start = Instant::now();
    // What the opening left to read, taken.
    stepped.turn_now(start)?;
    let mut told = Told::over(&stepped.endpoint)?;
    let alone = [
        LinkSettings {
            max_connections: 2,
            ..settings.clone()
        },
        LinkSettings {
            socket_buffer_bytes: crate::SOCKET_BUFFER_LEAST,
            ..settings.clone()
        },
        LinkSettings {
            request_keys_kept: 3,
            ..settings.clone()
        },
        LinkSettings {
            request_keys_bytes: crate::MESSAGE_BYTES_LEAST,
            ..settings.clone()
        },
        LinkSettings {
            write_timeout_ms: 20,
            ..settings.clone()
        },
        LinkSettings {
            greeting_timeout_ms: 30,
            ..settings.clone()
        },
        LinkSettings {
            greeting_max_bytes: 512,
            ..settings.clone()
        },
        LinkSettings {
            grants: SettingList::of(&[LinkScope::Observe]),
            ..settings.clone()
        },
        LinkSettings {
            terminal_grants: SettingList::of(&[crate::TerminalScope::Observe]),
            ..settings.clone()
        },
        LinkSettings {
            confirm_classes: SettingList::of(&[crate::LinkClass::External]),
            ..settings.clone()
        },
    ];
    let mut written = 0;
    for told_now in alone.iter().flat_map(|changed| [changed, &settings]) {
        told.tell(told_now);
        written += 1;
        assert_eq!(stepped.endpoint.hot_changes_written(), written);
        stepped.turn_now(start)?;
        assert!(!stepped.events.is_empty(), "the loop was not rung");
        assert_eq!(stepped.endpoint.hot_changes_read(), written);
        assert!(stepped.endpoint.holds_hot(told_now), "{told_now:?}");
    }
    Ok(())
}

/// The call of the installation — every field marked, the values the endpoint opened with —, or
/// a set whose hot values did not change: nothing is written, nothing rings, the loop sleeps on.
#[test]
fn an_unchanged_link_set_rings_nothing() -> Outcome {
    let settings = LinkSettings::default();
    let mut stepped = Stepped::open(settings.clone())?;
    let start = Instant::now();
    // What the opening left to read, taken.
    stepped.turn_now(start)?;
    let mut told = Told::over(&stepped.endpoint)?;
    told.tell(&settings);
    assert_eq!(stepped.endpoint.hot_changes_written(), 0);
    stepped.turn_now(start)?;
    assert!(stepped.events.is_empty(), "the loop was rung");
    // A change rings it, once.
    told.tell(&LinkSettings {
        max_connections: 1,
        ..settings
    });
    assert_eq!(stepped.endpoint.hot_changes_written(), 1);
    stepped.turn_now(start)?;
    assert!(!stepped.events.is_empty(), "the loop was not rung");
    assert_eq!(stepped.endpoint.hot_changes_read(), 1);
    Ok(())
}

/// The announcement names the project the facade gave the registry; a registry never named
/// gives an empty name, written as it is, and the module starts all the same.
#[test]
fn the_announcement_names_the_project_of_the_registry() -> Outcome {
    for (given, said) in [(Some("demo"), "demo"), (None, "")] {
        let registry = registry_of(given)?;
        let mut hosted = Hosted::new(&registry)?;
        hosted.switch_on()?;
        assert_eq!(hosted.announcement()?.project, said);
        hosted.answers()?;
        hosted.end()?;
    }
    Ok(())
}
