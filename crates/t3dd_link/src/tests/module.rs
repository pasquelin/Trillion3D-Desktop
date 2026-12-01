//! The module `link` run by the host of the modules as a game runs it: declared, prepared in
//! the background on a scheduler, installed in a world, switched off and on, stopped. Its
//! settings are those a registry of settings derives for a folder of run of the user of the
//! test's own, which goes with the test.

use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use t3dd_base::{HostSet, KnownModule, ModuleName, MonotonicClock, NanoDuration, TrackId};
use t3dd_ecs::{EcsFacts, EcsRules, TypeRegistry, World};
use t3dd_module::{
    ChangeCause, InitialState, LoadFingerprint, ModuleHost, ModuleHostValues, ModuleState,
    PrepareInputs, PresentModule, RecordedState, ServeLent, ServiceContext, Switch, SwitchSense,
};
use t3dd_settings::fact_names::USER_RUNTIME_DIR;
use t3dd_settings::{FactSet, FactValue, SettingsBuilder};
use t3dd_tasks::{Count, DedicatedRole, NativeThreads, Scheduler, SchedulerConfig, ThreadKind};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

use super::*;
use crate::{MODULE, THREAD_NAME};

/// The track of the tests.
const TRACK: TrackId = TrackId::from_raw(0);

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

/// A world of the main track that reads the settings `link.*` a registry of settings derives
/// when the folder of run of the user is `run`: its private folder is `run/t3dd`.
fn world_reading_link(run: &Path) -> Result<World, Box<dyn Error>> {
    let rules = EcsRules::with_rules(EcsFacts {
        l1d_bytes: Some(128 * 1024),
        page_bytes: 4 * 1024,
        allowed_bytes: 16 << 30,
        returns_to_system: true,
        memory_budget_bytes: 8 << 30,
        max_backlog_ticks: 16,
        step_nanos: 8_333_333,
    });
    let mut world = World::new(&TypeRegistry::new().freeze()?, &rules)?;
    let mut builder = SettingsBuilder::new(DIRECTORY, HostKind::Game, HostProfile::Development);
    builder.add_set(ModuleName("link"), LinkSettings::DECL)?;
    let run = run.to_str().ok_or("the temporary folder is not text")?;
    builder.add_facts(FactSet::new().with(USER_RUNTIME_DIR, FactValue::Text(run.into())));
    let (mut settings, _) = builder.freeze()?;
    world.install_settings(settings.track_born(TRACK, None, None))?;
    Ok(world)
}

/// A host of the module `link` alone, off at its launch, on a scheduler of its own, its world
/// reading the settings of a folder of run of its own.
struct Hosted {
    host: ModuleHost,
    world: World,
    scheduler: Scheduler,
    // Declared last: the folder goes once the host and its threads are gone.
    run: Scratch,
}

impl Hosted {
    /// The host of `registry`, the module declared and off.
    fn new(registry: &Arc<Registry>) -> Result<Self, Box<dyn Error>> {
        let run = Scratch::new(&format!("m{}", FOLDERS.fetch_add(1, Ordering::Relaxed)))?;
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
        let world = world_reading_link(&run.0)?;
        Ok(Self {
            host,
            world,
            scheduler,
            run,
        })
    }

    /// The private folder of the module.
    fn private_dir(&self) -> PathBuf {
        self.run.0.join(crate::ENGINE_SUBDIR)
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
    fn announcement(&self) -> Result<HostAnnouncement, Box<dyn Error>> {
        let path = self
            .private_dir()
            .join(format!("h{}.json", std::process::id()));
        Ok(HostAnnouncement::read(&path)?)
    }

    /// A client of the endpoint the module serves, which calls a command and reads its answer.
    fn answers(&self) -> Outcome {
        let announcement = self.announcement()?;
        let token = announcement.read_token()?;
        let mut client = attach_bounded(&announcement, &token, &ClientIdentity::default())?;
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
        let announcement = self.announcement()?;
        let token = announcement.read_token()?;
        let mut client = attach_bounded(&announcement, &token, &ClientIdentity::default())?;
        let given = jobs.given();
        let id = client.send(&ClientCall {
            wait_ms: WAITS_FOR_ITS_JOB_MS,
            ..ClientCall::new("probe.text.run", r#"{"bytes":1}"#)
        })?;
        let give_up = Instant::now() + READ_GUARD;
        while jobs.given() == given {
            if Instant::now() >= give_up {
                return Err("the call never gave its job".into());
            }
            std::thread::yield_now();
        }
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
        let wanted = self.host.board().wanted_generation();
        self.host.graphs_in_force(wanted);
        let mut ctx = ServiceContext {
            track: TRACK,
            world: &mut self.world,
        };
        self.host.serve(
            &mut ctx,
            ServeLent {
                settings: None,
                budget: None,
            },
        );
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
    fn switch_on(&mut self) -> Outcome {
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
    fn end(mut self) -> Outcome {
        let mut ctx = ServiceContext {
            track: TRACK,
            world: &mut self.world,
        };
        self.host.stop_all(&mut ctx, ChangeCause::HostStop);
        let give_up = Instant::now() + READ_GUARD;
        while !self.link_threads().is_empty() {
            if Instant::now() >= give_up {
                return Err("the thread of the link outlived the host".into());
            }
            std::thread::yield_now();
        }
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
