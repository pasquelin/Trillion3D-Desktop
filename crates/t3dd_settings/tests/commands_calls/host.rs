//! The host of the tests of the commands `setting.*`: a registry of commands with the domain
//! `setting`, its catalogue and search published, a storage in memory, the main track and its
//! service batch (S1, the boundary, S2, the close of the pass), a runner of jobs the tests step
//! by hand. What the frame and the facade do, and nothing more.

use core::any::{Any, TypeId};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use t3dd_base::{HostKind, HostProfile, IdSource, ModuleName, Nanos, SessionSeed, TickIndex};
use t3dd_collections::SequencedRing;
use t3dd_command::persist::StorageLock;
use t3dd_command::{
    BackgroundRunner, BoundaryBudget, BoundaryInput, BoundaryReads, CallRecordEntry, CallRequest,
    CallSource, CallTicket, Capabilities, CommandSettingsValues, Envelope, GlobalInput,
    HistoryBounds, HistoryStore, HostFacts, InvocationId, JobPoll, JobTask, MAIN_TRACK,
    MemoryStorage, OpenDocuments, PlayLimits, PlayerTable, Registry, RegistryBuilder,
    ShippedOutput, SpawnRefused, StorageBackend, StorageError, StorageOp, StoragePath,
    StorageResult, StorageRoot, StorageStart, StorageTicket, StorageWake, TrackCommands,
    WorldAccess, WorldRead,
};
use t3dd_reflect::Reflect;
use t3dd_settings::commands::{
    SETTING_COMMANDS, SettingsCatalog, SettingsSearch, SettingsService, declare_sets,
};
use t3dd_settings::file::UserFilePlace;
use t3dd_settings::{FactView, SettingValue, Settings, SettingsBuilder};

pub type Outcome = Result<(), Box<dyn std::error::Error>>;

/// The settings of the tests: a count the player writes everywhere, a title of the author,
/// a step per world, workers by a rule on the machine.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "calls.settings", version = 1, default)]
#[settings(domain = "calls", group = none)]
pub struct CallSettings {
    /// A count.
    #[reflect(range(0..=100), unit = "count(items)")]
    #[setting(default = 4, machine = none, origin = "reasoning: a test",
              sources = "project, platform, user, session", writer = player)]
    pub count: u32,

    /// A title.
    #[reflect(length(1..=200))]
    #[setting(default = String::from("calls"), machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author)]
    pub title: String,

    /// A step per world.
    #[reflect(range(1..=8), unit = "count(steps)")]
    #[setting(default = 2, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene, session", writer = author)]
    pub steps: u8,

    /// Workers, a rule on the machine: half its units.
    #[reflect(range(1..=256), unit = "count(threads)")]
    #[setting(default = derived(half_units, reads = ["cpu.allowed_units"]),
              origin = "fact: cpu.allowed_units", sources = "project, session", writer = author)]
    pub workers: u32,
}

/// Half the units the machine allows, one at least.
fn half_units(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(
        view.unsigned("cpu.allowed_units")
            .map_or(1, |units| (units / 2).max(1)),
    )
}

/// The module of the settings of the tests.
pub const CALLS_MODULE: ModuleName = ModuleName("calls");

/// The file of the project.
#[cfg(feature = "author-files")]
pub const PROJECT_FILE: &str = "settings/project.toml";

/// A path of the project.
#[cfg(feature = "author-files")]
pub fn project_path(relative: &str) -> StoragePath {
    match StoragePath::new(StorageRoot::Project, relative) {
        Some(path) => path,
        None => panic!("{relative} is a path"),
    }
}

/// A storage in memory shared between the registry of commands and the test.
pub struct Shared(pub Arc<MemoryStorage>);

impl StorageBackend for Shared {
    fn begin(&self, op: StorageOp<'_>, wake: StorageWake) -> StorageStart {
        self.0.begin(op, wake)
    }
    fn take(&self, ticket: StorageTicket) -> Option<StorageResult> {
        self.0.take(ticket)
    }
    fn woken(&self, out: &mut dyn FnMut(StorageWake)) {
        self.0.woken(out);
    }
    fn answers_at_once(&self) -> bool {
        self.0.answers_at_once()
    }
    fn try_lock(&self, path: &StoragePath) -> Result<Option<StorageLock>, StorageError> {
        self.0.try_lock(path)
    }
    fn write_locked(
        &self,
        path: &StoragePath,
        bytes: &[u8],
        sync: bool,
    ) -> Result<Option<StorageLock>, StorageError> {
        self.0.write_locked(path, bytes, sync)
    }
    fn create_locked(&self, path: &StoragePath) -> Result<StorageLock, StorageError> {
        self.0.create_locked(path)
    }
}

/// A runner of jobs that keeps them for the test to step.
#[derive(Default)]
pub struct Jobs {
    pub waiting: Mutex<VecDeque<JobTask>>,
    pub spawned: Mutex<Vec<&'static str>>,
}

/// The runner, shared between the registry and the test.
pub struct SharedJobs(pub Arc<Jobs>);

impl BackgroundRunner for SharedJobs {
    fn spawn(&self, job: JobTask) -> Result<(), Box<SpawnRefused>> {
        if let Ok(mut spawned) = self.0.spawned.lock() {
            spawned.push(job.command());
        }
        if let Ok(mut waiting) = self.0.waiting.lock() {
            waiting.push_back(job);
        }
        Ok(())
    }
}

/// A world of the main track: what its boundary reads.
pub struct MainWorld {
    resources: Vec<Box<dyn Any + Send + Sync>>,
}

impl WorldRead for MainWorld {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        for resource in &self.resources {
            let any: &dyn Any = resource.as_ref();
            if any.type_id() == id {
                f(any);
                return true;
            }
        }
        false
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl WorldAccess for MainWorld {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        for resource in &mut self.resources {
            let any: &mut dyn Any = resource.as_mut();
            if (*any).type_id() == id {
                f(any);
                return true;
            }
        }
        false
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// What the service batch of the main track lends: the settings service, as `frame-L3` lends
/// it, shared with the threads that read it (`WorldRead: Sync`), without a lock.
pub struct Lent {
    service: SettingsService,
}

impl Lent {
    /// The service, to read or write between two batches.
    pub fn service(&mut self) -> &mut SettingsService {
        &mut self.service
    }
}

impl WorldRead for Lent {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        if id != TypeId::of::<SettingsService>() {
            return false;
        }
        f(&self.service);
        true
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl WorldAccess for Lent {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        if id != TypeId::of::<SettingsService>() {
            return false;
        }
        f(&mut self.service);
        true
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// The facts of the host of the tests.
fn host_facts() -> HostFacts {
    HostFacts {
        kind: HostKind::Game,
        profile: HostProfile::Development,
        output: ShippedOutput::Development,
        capabilities: Capabilities::NONE,
        caller_may_wait: true,
        session_seed: SessionSeed(0xca11),
        steps_per_second: STEPS_PER_SECOND,
        project_fingerprint: 0xca11,
    }
}

/// The steps per second of the main track.
const STEPS_PER_SECOND: u32 = 120;

/// The number of the source the service calls `setting.user.save` by.
pub const SAVES_SOURCE: u32 = 90;

/// The host of the tests.
pub struct Host {
    pub commands: Registry,
    pub storage: Arc<MemoryStorage>,
    pub jobs: Arc<Jobs>,
    pub lent: Lent,
    /// The local source the facade keeps for the writes of the player's files.
    saves: CallSource,
    main: TrackCommands,
    world: MainWorld,
    history: HistoryStore,
    limits: PlayLimits,
    budget: BoundaryBudget,
    tick: u64,
    waiting: VecDeque<Box<Envelope>>,
    ids: IdSource,
    record: SequencedRing<CallRecordEntry>,
    /// The envelopes answered so far, not yet read by the test.
    pub answers: Vec<Envelope>,
    pub now: Nanos,
    pub source: CallSource,
}

/// What a host starts from: the text of the project file, the place of the files of the
/// player.
#[derive(Default)]
pub struct Start {
    pub project: Option<&'static str>,
    pub user_place: bool,
    pub settings: Option<CommandSettingsValues>,
}

impl Host {
    /// A host with a project file when given, the place of the player's files published.
    pub fn new(start: Start) -> Self {
        match Self::try_new(start) {
            Ok(host) => host,
            Err(error) => panic!("the host of the tests starts: {error}"),
        }
    }

    fn try_new(start: Start) -> Result<Self, Box<dyn std::error::Error>> {
        let storage = Arc::new(MemoryStorage::new());
        let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
        declare_sets(&mut builder)?;
        builder.add_set(CALLS_MODULE, CallSettings::DECL)?;
        // The project file, read as the facade reads it at the start; a build without the
        // files of the author has none.
        #[cfg(feature = "author-files")]
        if let Some(text) = start.project {
            let path = project_path(PROJECT_FILE);
            storage
                .write(&path, text.as_bytes())
                .map_err(|error| error.path)?;
            let origin = t3dd_settings::FileOrigin {
                layer: t3dd_settings::FileLayer::Project,
                path: path.to_text().into_boxed_str(),
                content: t3dd_collections::ContentHash::of(text.as_bytes()),
            };
            let index = builder.decl_index().clone();
            let parsed = t3dd_settings::file::parse_settings_file(
                text,
                origin,
                &index,
                &t3dd_settings::RegistrySettings::default(),
            );
            builder.add_source_file(parsed);
        }
        #[cfg(not(feature = "author-files"))]
        let _ = start.project;
        let (registry, _) = builder.freeze()?;
        let catalog = SettingsCatalog::freeze(&registry);
        let settings = start
            .settings
            .unwrap_or_else(|| CommandSettingsValues::with_rules(None, 1 << 30));
        let search = SettingsSearch::freeze(&registry, &catalog, &settings.search);
        let mut commands = RegistryBuilder::new(super::order::DIRECTORY, &settings, host_facts());
        commands.add_set(&t3dd_command::CORE_SET)?;
        commands.add_set(&SETTING_COMMANDS)?;
        commands.add_set(&super::order::ORDER_SET)?;
        commands.with_storage(Box::new(Shared(Arc::clone(&storage))));
        commands.publish(Box::new(catalog))?;
        commands.publish(Box::new(search))?;
        if start.user_place
            && let Some(file) = StoragePath::new(StorageRoot::User, "player/settings.json")
        {
            commands.publish(Box::new(UserFilePlace::at(file)))?;
        }
        let commands = commands.freeze()?;
        let jobs = Arc::new(Jobs::default());
        commands.set_runner(Box::new(SharedJobs(Arc::clone(&jobs))));
        let limits = PlayLimits::with_rules(STEPS_PER_SECOND);
        let main = commands
            .open_track(MAIN_TRACK, &limits)
            .ok_or("the main track opens")?;
        let mut players = PlayerTable::new(&limits);
        players.add(true);
        let world = MainWorld {
            resources: vec![
                Box::new(BoundaryReads::new(settings.inbound_capacity)),
                Box::new(players),
                Box::new(OpenDocuments::default()),
            ],
        };
        let compiler = registry.profile_compiler();
        let mut saves = CallSource::interface(SAVES_SOURCE);
        saves.set_grants(t3dd_command::Grants::interface().grant_all());
        let service = SettingsService::new(registry, compiler, saves.id());
        let record = commands.open_global_record();
        let mut source = CallSource::interface(1);
        source.set_grants(t3dd_command::Grants::interface().grant_all());
        Ok(Self {
            commands,
            storage,
            jobs,
            lent: Lent { service },
            saves,
            main,
            world,
            history: HistoryStore::new(HistoryBounds {
                max_steps: 100,
                max_bytes: 1 << 20,
            }),
            limits,
            budget: BoundaryBudget::with_defaults(1_000_000_000 / u64::from(STEPS_PER_SECOND)),
            tick: 0,
            waiting: VecDeque::new(),
            ids: IdSource::new(SessionSeed(0xca11), 1)?,
            record,
            answers: Vec::new(),
            now: Nanos(1_000),
            source,
        })
    }

    /// Calls `name` with `args` from the source of the test; the call is queued, or answered.
    pub fn call(&mut self, name: &str, args: &str) -> CallTicket {
        self.commands
            .call(&mut self.source, CallRequest::json(name, args))
    }

    /// Calls `name` in a dry run.
    pub fn dry(&mut self, name: &str, args: &str) -> CallTicket {
        self.commands
            .call(&mut self.source, CallRequest::json(name, args).dry_run())
    }

    /// Calls `name` from `source`.
    pub fn call_from(&mut self, source: &mut CallSource, name: &str, args: &str) -> CallTicket {
        self.commands.call(source, CallRequest::json(name, args))
    }

    /// One service batch of the main track: S1, the boundary of the main track, S2, the close
    /// of the pass; the envelopes answered kept.
    pub fn lot(&mut self) {
        let service = self.lent.service();
        service.begin_lot(self.now, &self.commands);
        service.apply_waiting();
        service.start_due_saves(&self.commands, &mut self.saves, self.now);
        t3dd_command::apply_surface_writes(
            &self.commands,
            BoundaryInput {
                world: &mut self.world,
                steps: &mut self.history,
                tick: TickIndex(self.tick),
                track: MAIN_TRACK,
                budget: self.budget,
                play_limits: self.limits,
                commands: &mut self.main,
            },
        );
        self.tick += 1;
        t3dd_command::apply_global_writes(
            &self.commands,
            GlobalInput {
                lent: &mut self.lent,
                steps: &mut self.history,
                tick: TickIndex(self.tick),
                waiting: &mut self.waiting,
                ids: &mut self.ids,
                record: &mut self.record,
                deadline: Nanos(u64::MAX),
            },
        );
        let service = self.lent.service();
        if let Some(version) = service.close_pass(&self.commands) {
            service.give_back_version(version);
        }
        service.free_released();
        while let Some(envelope) = self.commands.take_outbound() {
            self.answers.push(*envelope);
        }
    }

    /// Steps every job that waits, once each; how many ran.
    pub fn run_jobs(&mut self) -> usize {
        let taken: Vec<JobTask> = self
            .jobs
            .waiting
            .lock()
            .map(|mut waiting| waiting.drain(..).collect())
            .unwrap_or_default();
        let ran = taken.len();
        for task in taken {
            if let JobPoll::Continue(task) = self.commands.step_job(task)
                && let Ok(mut waiting) = self.jobs.waiting.lock()
            {
                waiting.push_back(task);
            }
        }
        ran
    }

    /// Service batches and jobs until nothing moves: every call answered.
    pub fn settle(&mut self) {
        for _ in 0..16 {
            self.lot();
            if self.run_jobs() == 0 && !self.commands.global_work() {
                self.lot();
                return;
            }
        }
    }

    /// The final answer of `invocation`, taken from those kept.
    pub fn answer(&mut self, invocation: InvocationId) -> Envelope {
        let last = self.answers.iter().rposition(|envelope| {
            envelope.invocation == invocation && envelope.status != t3dd_command::Status::Pending
        });
        match last {
            Some(at) => self.answers.remove(at),
            None => panic!("no final answer for {invocation:?}: {:?}", self.answers),
        }
    }

    /// Calls, settles, and gives the final answer.
    pub fn run(&mut self, name: &str, args: &str) -> Envelope {
        let ticket = self.call(name, args);
        self.settled(ticket)
    }

    /// A dry run, settled, and its final answer.
    pub fn run_dry(&mut self, name: &str, args: &str) -> Envelope {
        let ticket = self.dry(name, args);
        self.settled(ticket)
    }

    /// The final answer of a call: at once, or once everything settled.
    fn settled(&mut self, ticket: CallTicket) -> Envelope {
        match ticket {
            CallTicket::Ready(envelope) => *envelope,
            CallTicket::Queued(invocation) => {
                self.settle();
                self.answer(invocation)
            }
        }
    }

    /// The text of a file of the storage, if it exists.
    pub fn file(&self, path: &StoragePath) -> Option<String> {
        self.storage
            .read(path)
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
    }

    /// Writes `text` at `path`, as a person editing the file by hand.
    #[cfg(feature = "author-files")]
    pub fn put(&self, path: &StoragePath, text: &str) {
        if let Err(error) = self.storage.write(path, text.as_bytes()) {
            panic!("{} written: {error:?}", path.to_text());
        }
    }

    /// The jobs spawned of `name`.
    pub fn spawned(&self, name: &str) -> usize {
        self.jobs
            .spawned
            .lock()
            .map(|spawned| spawned.iter().filter(|held| **held == name).count())
            .unwrap_or_default()
    }

    /// A source made from a script replayed: what replays a recorded call.
    pub fn replay_source(&self) -> CallSource {
        CallSource::replay(
            1,
            t3dd_command::SourceId::live(7),
            t3dd_command::Grants::interface().grant_all(),
        )
    }
}

/// The value of `name` the registry runs, as text: the first state `setting.get` answers.
pub fn value(host: &mut Host, name: &str) -> Result<String, Box<dyn std::error::Error>> {
    let envelope = host.run("setting.get", &format!(r#"{{"names":["{name}"]}}"#));
    let states = envelope
        .result_as::<t3dd_settings::commands::forms::GetResult>()
        .ok_or("a state")?;
    Ok(states.states.first().ok_or("one state")?.value.clone())
}

/// The invocation of a queued call.
pub fn queued(ticket: CallTicket) -> InvocationId {
    match ticket {
        CallTicket::Queued(invocation) => invocation,
        CallTicket::Ready(envelope) => panic!("answered at once: {envelope:?}"),
    }
}
