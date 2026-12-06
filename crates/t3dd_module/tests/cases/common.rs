//! What the tests of the host of the modules share: a scheduler, a world, the frozen registry
//! of the commands, and witness modules that write what they do in a log.

use core::any::{Any, TypeId};
use core::num::NonZeroU32;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use core::time::Duration;
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{
    EngineError, HostKind, HostProfile, HostSet, KnownModule, ModuleName, MonotonicClock,
    NanoDuration, Nanos, SessionSeed, TickIndex, TrackId,
};
use t3dd_collections::ContentHash;
use t3dd_command::{
    AuthorKind, BoundaryBudget, BoundaryInput, BoundaryReads, CallOrigin, CallRequest, CallSource,
    CallTicket, Capabilities, CommandSettingsValues, EVENT_PAYLOAD_WORDS, Envelope, EventSorter,
    GlobalCommands, Grants, HistoryBounds, HistoryStore, HostFacts, JobPriority, JobStep,
    MAIN_TRACK, PlayLimits, PlayerTable, Registry, RegistryBuilder, ShippedOutput, SourceId,
    Status, TopicId, TrackCommands, WorldAccess, WorldRead,
};
use t3dd_ecs::AuthorityCheck;
use t3dd_ecs::{EcsFacts, EcsRules, SystemDecl, TypeRegistry, World};
use t3dd_frame::conductor::LotBudget;
use t3dd_frame::step::{OwnedStepSettings, OwnedStepTarget};
use t3dd_module::{
    ChangeCause, HeldResource, InitialState, LeftOver, LoadFingerprint, ModuleBoard,
    ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleHostValues, ModuleOpener, ModuleState,
    ModuleStateSettings, PrepareContext, PrepareInputs, PreparedModule, PresentModule,
    RunningModule, ServeLent, ServeReport, ServiceContext, StartOutput, StopContext, Switch,
    SwitchSense,
};
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{
    CommandLineSetting, DeclIndex, DeclaredKey, EntryValue, FactSet, SettingSetDecl, SettingTarget,
    SettingValue, SettingsBuilder, SettingsEntry, Source, WriteRequest,
};
use t3dd_tasks::{
    CoreOccupancy, Count, DedicatedContext, DedicatedRole, DedicatedSpec, DedicatedThread,
    JobTraits, NativeThreads, Scheduler, SchedulerConfig, SteppedJob, TaskContext, ThreadProvider,
};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

/// What a test gives back: a failure is said by its message.
pub type Outcome<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Fixed (structure): the bound of a wait for something that must come. Only a hang reaches
/// it: a slow machine does not change the result.
const WAIT_LIMIT: Duration = Duration::from_secs(60);

/// Fixed (structure): the pause between two looks of a wait: short against any wait, long
/// enough that a test waiting leaves its cores to the threads it waits for.
const LOOK_PAUSE: Duration = Duration::from_micros(100);

/// Waits until `done`, at most `WAIT_LIMIT`, pausing between two looks: whether it came.
pub fn until(mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while !done() {
        if start.elapsed() > WAIT_LIMIT {
            return false;
        }
        std::thread::sleep(LOOK_PAUSE);
    }
    true
}

/// Fixed (structure): the drains a search of the journal waits for, the second started once
/// the first ended, past any record written before the search.
const DRAINS_BEFORE_SEARCH: u32 = 2;

/// The count of the records of the journal that hold a text.
struct TextSearch<'a> {
    text: &'a str,
    found: usize,
}

impl t3dd_journal::JournalSink for TextSearch<'_> {
    fn record(&mut self, entry: &t3dd_journal::JournalEntry<'_>) {
        let mut message = String::new();
        if entry.write_message(&mut message).is_ok() && message.contains(self.text) {
            self.found += 1;
        }
    }

    fn gap(&mut self, _: &t3dd_journal::JournalGap) {}
}

/// The records of the channel `module` of the journal numbered past `after` that hold `text`,
/// once every record written before this call is in its history: waits for drains that found
/// no other at work, never for a time.
pub fn journal_lines_after(after: u64, text: &str) -> Outcome<usize> {
    let started = Instant::now();
    let mut drained = 0;
    while drained < DRAINS_BEFORE_SEARCH {
        if started.elapsed() > WAIT_LIMIT {
            return Err("the journal was never drained".into());
        }
        if t3dd_journal::drain().busy {
            std::thread::sleep(LOOK_PAUSE);
        } else {
            drained += 1;
        }
    }
    let filter = t3dd_journal::JournalFilter {
        channel: Some("module"),
        ..t3dd_journal::JournalFilter::ALL
    };
    let mut search = TextSearch { text, found: 0 };
    let read = t3dd_journal::read_after(after, &filter, &mut search);
    if read.missed > 0 {
        return Err(format!("{} records were lost before the search", read.missed).into());
    }
    Ok(search.found)
}

/// A step of a witness, as its log holds it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Prepare,
    Install,
    Trim,
    Stop,
}

/// The log of a set of witnesses: what each did, in order, and the seed of the lengths of
/// their preparations.
pub struct Log {
    events: Mutex<Vec<(Step, &'static str)>>,
    seed: AtomicU64,
}

impl Log {
    /// An empty log.
    pub const fn new() -> Self {
        Self {
            events: Mutex::new(Vec::new()),
            seed: AtomicU64::new(0),
        }
    }

    fn events(&self) -> MutexGuard<'_, Vec<(Step, &'static str)>> {
        self.events.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes `step` of `name`.
    pub fn write(&self, step: Step, name: &'static str) {
        self.events().push((step, name));
    }

    /// The names that did `step`, in order.
    pub fn of(&self, step: Step) -> Vec<&'static str> {
        self.events()
            .iter()
            .filter(|(done, _)| *done == step)
            .map(|(_, name)| *name)
            .collect()
    }

    /// Empties the log and sets the seed of the lengths of the next preparations.
    pub fn restart(&self, seed: u64) {
        self.events().clear();
        self.seed.store(seed, Ordering::Relaxed);
    }
}

/// What a witness does wrong, on purpose.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// Nothing.
    None,
    /// Its preparation fails.
    Prepare,
    /// Its preparation panics.
    PreparePanics,
    /// Its installation fails.
    Install,
    /// Its stop gives nothing back.
    Leaves,
}

/// A module of the tests: it writes each of its steps in its log; its preparation lasts a
/// length drawn from the seed of the log; it declares one system, and its installation
/// registers one resource. The same value is its definition, its prepared value and its running module.
#[derive(Clone, Copy)]
pub struct Witness {
    pub name: &'static str,
    pub log: &'static Log,
    pub fault: Fault,
    /// How the resource its installation registers is taken out of the world.
    pub remove: fn(&mut World) -> bool,
    /// Whether it declares its system, which shapes the graphs of the step.
    pub shapes_graphs: bool,
}

/// A witness `name` writing in `log`, without fault, whose resource holds nothing.
pub const fn witness(name: &'static str, log: &'static Log) -> Witness {
    Witness {
        name,
        log,
        fault: Fault::None,
        remove: remove_nothing,
        shapes_graphs: true,
    }
}

/// The system every witness registers.
pub static WITNESS_SYSTEM: SystemDecl = SystemDecl {
    name: "witness.system",
    module: "witness",
    build: never_built,
    exclusive: false,
    always: false,
    order: &[],
    phase: None,
    classes: t3dd_ecs::SystemClasses {
        predicted: false,
        cosmetic: false,
        derived: false,
    },
    family: None,
    touches: None,
    destroys_with: None,
    passes: None,
};

fn never_built(
    _setup: &t3dd_ecs::SystemSetup<'_>,
) -> Result<t3dd_ecs::BuiltSystem, t3dd_ecs::EcsError> {
    Err(t3dd_ecs::EcsError::Busy)
}

/// The removal of the resource of a witness whose removals are not counted: it holds nothing
/// in the world of the tests.
pub fn remove_nothing(_world: &mut World) -> bool {
    true
}

/// The error of a witness made to fail.
fn witness_failure() -> EngineError {
    t3dd_base::error_code!(FAILED = "witness.failed");
    EngineError::new(FAILED, t3dd_base::message!("the witness fails on purpose"))
}

impl ModuleDefinition for Witness {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.journal_channel(self.name, t3dd_journal::JournalLevel::Info);
        if self.shapes_graphs {
            declared.system(&WITNESS_SYSTEM);
        }
        Ok(declared)
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        // A length drawn from the seed and the name: the order the preparations end in changes
        // from one launch to the next.
        let seed = self.log.seed.load(Ordering::Relaxed);
        let mut draw = seed ^ self.name.len() as u64 ^ u64::from(self.name.as_bytes()[0]);
        let mut turns = 0;
        for _ in 0..(seed % 7) * 1_000 + (draw % 5_000) {
            draw = draw.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            turns ^= draw;
        }
        core::hint::black_box(turns);
        self.log.write(Step::Prepare, self.name);
        if self.fault == Fault::Prepare {
            return Err(witness_failure());
        }
        assert!(
            self.fault != Fault::PreparePanics,
            "the witness panics on purpose"
        );
        Ok(Box::new(*self))
    }
}

impl PreparedModule for Witness {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        self.log.write(Step::Install, self.name);
        output.resource(HeldResource {
            name: self.name,
            remove: self.remove,
        });
        if self.fault == Fault::Install {
            return Err(witness_failure());
        }
        Ok(self)
    }
}

impl RunningModule for Witness {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {
        self.log.write(Step::Trim, self.name);
    }

    fn stop(self: Box<Self>, context: &mut StopContext<'_>) {
        self.log.write(Step::Stop, self.name);
        if self.fault != Fault::Leaves {
            context.remove_resource(self.name);
        }
    }
}

/// A prepared and running module that does nothing: what a module of the tests becomes once its
/// preparation did what the test watches.
pub struct Inert;

impl PreparedModule for Inert {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for Inert {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

/// The spec of a thread named `name` of a module of the tests: a thread of service, which
/// sleeps.
pub fn thread_spec(name: &'static str) -> DedicatedSpec {
    DedicatedSpec {
        name,
        role: DedicatedRole::Service,
        class: None,
        stack_bytes: None,
        occupancy: CoreOccupancy::Sleeping,
    }
}

/// Opens through `opener` the thread `name` of a module of the tests, running `body`: a refusal
/// is the error of the preparation that opened it.
pub fn open_thread(
    opener: &ModuleOpener,
    name: &'static str,
    body: Box<dyn FnOnce(&DedicatedContext) + Send>,
) -> Result<DedicatedThread, EngineError> {
    opener
        .spawn_dedicated(thread_spec(name), body)
        .map_err(|error| {
            EngineError::new(
                t3dd_base::HasErrorCode::code(&error),
                t3dd_base::message!("a thread of a module of the tests did not start"),
            )
        })
}

/// The opener the last preparation of a module of the tests was handed, kept until the test
/// takes it.
pub struct KeptOpener {
    opener: Mutex<Option<ModuleOpener>>,
}

impl KeptOpener {
    /// Nothing kept.
    pub const fn new() -> Self {
        Self {
            opener: Mutex::new(None),
        }
    }

    /// Keeps `opener`, in place of any kept before.
    pub fn keep(&self, opener: &ModuleOpener) {
        *self.opener.lock().unwrap_or_else(PoisonError::into_inner) = Some(opener.clone());
    }

    /// The opener kept, taken: nothing of a life stays held by the test past its use.
    pub fn take(&self) -> Outcome<ModuleOpener> {
        self.opener
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .ok_or_else(|| "the module kept no opener".into())
    }
}

/// What a latched module of the tests counts, and the latch its preparation waits for.
pub struct Latch {
    open: AtomicBool,
    prepared: AtomicUsize,
}

impl Latch {
    /// Shut, nothing prepared.
    pub const fn new() -> Self {
        Self {
            open: AtomicBool::new(false),
            prepared: AtomicUsize::new(0),
        }
    }

    /// Holds the latch shut for a test: it opens when the guard is opened or dropped, so that a
    /// test that fails before it opens it never keeps the worker of service waiting.
    pub fn held(&'static self) -> LatchHeld {
        assert!(
            !self.open.load(Ordering::Acquire),
            "a latch is held once, shut"
        );
        LatchHeld { latch: self }
    }

    /// The preparations that began.
    pub fn prepared(&self) -> usize {
        self.prepared.load(Ordering::Relaxed)
    }

    /// Opens the latch from the code it tells: what a module of the tests says it reached.
    pub fn signal(&self) {
        self.open.store(true, Ordering::Release);
    }

    /// Waits until the latch opens. Bounded: a test that fails before it opens the latch ends,
    /// the worker freed, the preparation failed.
    ///
    /// # Errors
    ///
    /// `witness.latch_shut`: the latch never opened.
    pub fn pass(&self) -> Result<(), EngineError> {
        if until(|| self.open.load(Ordering::Acquire)) {
            return Ok(());
        }
        t3dd_base::error_code!(SHUT = "witness.latch_shut");
        Err(EngineError::new(
            SHUT,
            t3dd_base::message!("the latch of the test never opened"),
        ))
    }
}

/// A latch held shut by a test: opened as it drops.
#[must_use = "a guard not kept opens its latch at once"]
pub struct LatchHeld {
    latch: &'static Latch,
}

impl LatchHeld {
    /// Lets the preparations waiting, and those to come, go.
    pub fn open(self) {
        drop(self);
    }
}

impl Drop for LatchHeld {
    fn drop(&mut self) {
        self.latch.signal();
    }
}

/// The step of a gated module of the tests that waits, on the thread of node S3.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HeldStep {
    /// Its installation.
    Install,
    /// Its stop.
    Stop,
}

/// Where a gated module of the tests waits: its step opens `entered`, then waits for
/// `released`.
#[derive(Clone, Copy)]
pub struct StepHold {
    pub at: HeldStep,
    pub entered: &'static Latch,
    pub released: &'static Latch,
}

/// A module of the tests held in one of its steps by its hold, if any, while node S3 runs it: a
/// command sent from another thread once the step is entered lands during that step, without a
/// delay. Under `trim_panics`, its trim panics. The same value is its definition, its prepared
/// value and its running module.
#[derive(Clone, Copy)]
pub struct Held {
    pub hold: Option<StepHold>,
    pub trim_panics: bool,
}

impl Held {
    /// Passes the hold of the step `at`, when it has one there: whatever the wait gives, the
    /// step goes on.
    fn pass(self, at: HeldStep) {
        if let Some(hold) = self.hold.filter(|hold| hold.at == at) {
            hold.entered.signal();
            // A test that failed before it let the step go: the step ends all the same.
            let _ = hold.released.pass();
        }
    }
}

impl ModuleDefinition for Held {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(*self))
    }
}

impl PreparedModule for Held {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        self.pass(HeldStep::Install);
        Ok(self)
    }
}

impl RunningModule for Held {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {
        assert!(!self.trim_panics, "the trim panics on purpose");
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {
        self.pass(HeldStep::Stop);
    }
}

/// Deposits, from a thread of `scope`, the switches `sent` of the module `name` on `board`, in
/// order, once `entered` opens, then lets `released` go — at once if the wait or a deposit
/// fails, so that the step held never outlives the test —: whether every request was
/// deposited.
pub fn switch_when_entered<'scope>(
    scope: &'scope std::thread::Scope<'scope, '_>,
    board: Arc<ModuleBoard>,
    (entered, released): (&'static Latch, LatchHeld),
    name: &'static str,
    sent: Vec<Switch>,
) -> std::thread::ScopedJoinHandle<'scope, Result<(), String>> {
    scope.spawn(move || {
        let deposited = entered
            .pass()
            .and_then(|()| {
                sent.into_iter()
                    .try_for_each(|switch| board.request(name, switch).map(drop))
            })
            .map_err(|error| error.to_string());
        released.open();
        deposited
    })
}

/// A module whose preparation waits until its latch opens: while it waits, its preparation is
/// in flight, whatever the speed of the machine. Under `shapes_graphs` it declares the system
/// of the witnesses.
pub struct Latched {
    pub latch: &'static Latch,
    pub shapes_graphs: bool,
}

impl ModuleDefinition for Latched {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        if self.shapes_graphs {
            declared.system(&WITNESS_SYSTEM);
        }
        Ok(declared)
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        self.latch.prepared.fetch_add(1, Ordering::Relaxed);
        self.latch.pass()?;
        Ok(Box::new(Inert))
    }
}

/// The entry of the generated list for `module`, requiring `requires`.
pub const fn present(
    name: &'static str,
    requires: &'static [&'static str],
    module: &'static dyn ModuleDefinition,
) -> PresentModule {
    PresentModule {
        name: ModuleName(name),
        extra_domains: &[],
        requires,
        hosts: HostSet::of(&[HostKind::Game]),
        switch_needs_admin: false,
        needs: &[],
        initial_state: InitialState {
            development: true,
            shipped: true,
        },
        module,
        reloadable: false,
        fingerprint: LoadFingerprint {
            toolchain: [0; t3dd_module::FINGERPRINT_PART_BYTES],
            build_options: [0; t3dd_module::FINGERPRINT_PART_BYTES],
            api_catalog: [0; t3dd_module::FINGERPRINT_PART_BYTES],
        },
    }
}

/// The directory of the tests: no module beyond those present.
pub static DIRECTORY: &[KnownModule] = &[];

/// The values of the host of the tests.
pub fn values() -> ModuleHostValues {
    ModuleHostValues {
        history_records: NonZeroUsize::MIN.saturating_add(255),
        install_budget_fraction: 0.25,
        prepare_warn: NanoDuration(100_000_000),
        max_dedicated_threads: 8,
        switch_requests_per_module: 4,
        switch_outcomes_kept: NonZeroUsize::MIN.saturating_add(1023),
        blocked_reasons_kept: 1024,
    }
}

/// A scheduler of two workers of frame and one of service, on a machine given rather than
/// read.
pub fn scheduler() -> Outcome<Scheduler> {
    scheduler_with(Box::new(NativeThreads))
}

/// The scheduler of `scheduler`, its threads started by `provider`.
pub fn scheduler_with(provider: Box<dyn ThreadProvider>) -> Outcome<Scheduler> {
    scheduler_of(provider, Count::Set(1), None)
}

/// A scheduler without a worker of service: it refuses every job that blocks in the system,
/// as a preparation does.
pub fn scheduler_refusing_preparations() -> Outcome<Scheduler> {
    scheduler_of(Box::new(NativeThreads), Count::Set(0), None)
}

/// A scheduler of `scheduler` with two workers of service, each free to block: two
/// preparations run at once.
pub fn scheduler_of_two_services() -> Outcome<Scheduler> {
    scheduler_of(Box::new(NativeThreads), Count::Set(2), Some(Count::Set(2)))
}

/// The scheduler of `scheduler` with `service_workers`, `max_blocking` of them free to block at
/// once when given — the default otherwise —, its threads started by `provider`.
fn scheduler_of(
    provider: Box<dyn ThreadProvider>,
    service_workers: Count,
    max_blocking: Option<Count>,
) -> Outcome<Scheduler> {
    let description = TopologyDescription::of_levels(
        vec![LevelDescription::cores("Performance", 4)],
        128,
        16_384,
    );
    let topology = CpuTopology::from_description(&description)?;
    let defaults = SchedulerConfig::default();
    let config = SchedulerConfig {
        frame_workers: Count::Set(2),
        service_workers,
        max_blocking: max_blocking.unwrap_or(defaults.max_blocking),
        max_participants: Count::Set(4),
        stack_bytes_frame: 256 << 10,
        stack_bytes_service: 256 << 10,
        arena_initial_bytes: Some(64 << 10),
        ..defaults
    };
    Ok(Scheduler::start_with(&config, &topology, provider)?)
}

/// An empty world.
pub fn world() -> Outcome<World> {
    let types = TypeRegistry::new().freeze()?;
    let rules = EcsRules::with_rules(EcsFacts {
        l1d_bytes: Some(128 * 1024),
        page_bytes: 4 * 1024,
        allowed_bytes: 16 << 30,
        returns_to_system: true,
        memory_budget_bytes: 8 << 30,
        max_backlog_ticks: 16,
        step_nanos: 8_333_333,
    });
    Ok(World::new(&types, &rules)?)
}

/// The settings of the registries of the commands of the tests.
pub fn command_settings() -> CommandSettingsValues {
    CommandSettingsValues::with_rules(None, 1 << 30)
}

/// Fixed (structure): the steps per second of the host of the tests and of the main track of
/// `Gate`.
const STEPS_PER_SECOND: u32 = 120;

/// The host the registries of the commands of the tests serve.
pub fn host_facts() -> HostFacts {
    HostFacts {
        kind: HostKind::Game,
        profile: HostProfile::Development,
        output: ShippedOutput::Development,
        capabilities: Capabilities::NONE,
        caller_may_wait: true,
        session_seed: SessionSeed(0x5e),
        steps_per_second: STEPS_PER_SECOND,
        project_fingerprint: 0x5e7,
    }
}

/// The frozen registry of the commands of the tests: no command.
pub fn commands() -> Outcome<Arc<Registry>> {
    let settings = command_settings();
    Ok(Arc::new(
        RegistryBuilder::new(DIRECTORY, &settings, host_facts()).freeze()?,
    ))
}

/// A host of `present`, declared and prepared on `scheduler`: every module asked on under
/// `all_on`, none otherwise; on the clock of `commands`, as in the facade, so that node S3 and
/// the trim compare the end of the budget of a lot on the clock it is dated on.
pub fn prepared_host(
    present: &[&'static PresentModule],
    all_on: bool,
    scheduler: &Scheduler,
    commands: &Arc<Registry>,
) -> Result<ModuleHost, EngineError> {
    host_of(
        present,
        all_on,
        scheduler,
        commands,
        values(),
        commands.clock(),
    )
}

/// The host of `prepared_host`, running with `values`.
pub fn prepared_host_with(
    present: &[&'static PresentModule],
    all_on: bool,
    scheduler: &Scheduler,
    commands: &Arc<Registry>,
    values: ModuleHostValues,
) -> Result<ModuleHost, EngineError> {
    host_of(
        present,
        all_on,
        scheduler,
        commands,
        values,
        commands.clock(),
    )
}

/// The host of `prepared_host`, on the clock of the engine `clock`.
pub fn prepared_host_on(
    present: &[&'static PresentModule],
    all_on: bool,
    scheduler: &Scheduler,
    commands: &Arc<Registry>,
    clock: MonotonicClock,
) -> Result<ModuleHost, EngineError> {
    host_of(present, all_on, scheduler, commands, values(), clock)
}

/// The host of `prepared_host`, running with `values` on the clock of the engine `clock`.
fn host_of(
    present: &[&'static PresentModule],
    all_on: bool,
    scheduler: &Scheduler,
    commands: &Arc<Registry>,
    values: ModuleHostValues,
    clock: MonotonicClock,
) -> Result<ModuleHost, EngineError> {
    let mut host = ModuleHost::declare(present, DIRECTORY, values, clock)?;
    prepare_and_attach(&mut host, all_on, scheduler, commands, clock)?;
    Ok(host)
}

/// Prepares every module of `host` on `scheduler`, each asked on under `all_on`, its inputs
/// reading the clock of the engine `clock`; then attaches `commands`.
pub fn prepare_and_attach(
    host: &mut ModuleHost,
    all_on: bool,
    scheduler: &Scheduler,
    commands: &Arc<Registry>,
    clock: MonotonicClock,
) -> Result<(), EngineError> {
    prepare_on(host, all_on, scheduler, commands, clock)?;
    host.attach_commands(Arc::clone(commands));
    Ok(())
}

/// Prepares every module of `host` on `scheduler`, each asked on under `all_on`, its inputs
/// reading the clock of the engine `clock`: what the launch gives back, nothing attached.
pub fn prepare_on(
    host: &mut ModuleHost,
    all_on: bool,
    scheduler: &Scheduler,
    commands: &Arc<Registry>,
    clock: MonotonicClock,
) -> Result<(), EngineError> {
    host.prepare_all(
        &scheduler.job_spawner(),
        &scheduler.task_opener(),
        &|_| all_on,
        &mut |_| PrepareInputs::new(Arc::clone(commands), FactSet::default(), clock),
        &mut |_| {},
    )
}

/// A frozen registry of the commands of the directory `directory` that holds the set `module.*`,
/// the board of `host` published.
pub fn board_registry(host: &ModuleHost, directory: &'static [KnownModule]) -> Outcome<Registry> {
    registry_of_board(host, directory, None)
}

/// The registry of `board_registry`, reading its deadlines on `clock` when given.
fn registry_of_board(
    host: &ModuleHost,
    directory: &'static [KnownModule],
    clock: Option<MonotonicClock>,
) -> Outcome<Registry> {
    let settings = command_settings();
    let mut builder = RegistryBuilder::new(directory, &settings, host_facts());
    if let Some(clock) = clock {
        builder.with_clock(clock);
    }
    builder.add_set(&t3dd_module::commands::SET)?;
    builder.publish(Box::new(host.board()))?;
    Ok(builder.freeze()?)
}

/// A host of `present` whose board is published with a registry of the commands that holds the
/// set `module.*`, so that its events are said: declared, prepared on `scheduler` — every module
/// asked on under `all_on`, none otherwise —, the registry attached.
pub fn said_host(
    present: &[&'static PresentModule],
    all_on: bool,
    scheduler: &Scheduler,
) -> Outcome<(ModuleHost, Arc<Registry>)> {
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(present, DIRECTORY, values(), clock)?;
    // The registry on the clock of the host, as in the facade.
    let commands = Arc::new(registry_of_board(&host, DIRECTORY, Some(clock))?);
    prepare_and_attach(&mut host, all_on, scheduler, &commands, clock)?;
    Ok((host, commands))
}

/// The switch on or off — under `cascade` too — of a test, for the invocation `invocation`, the
/// scope `admin` held: a direct caller of the board.
pub fn switch_of(on: bool, cascade: bool, invocation: u64) -> Switch {
    Switch {
        sense: if on {
            SwitchSense::On
        } else {
            SwitchSense::Off { cascade }
        },
        admin: true,
        invocation,
    }
}

/// Asks `name` on or off by the board, without the cascade, for the invocation `invocation`:
/// the request deposited, nobody waiting for its answer.
pub fn ask(host: &ModuleHost, name: &str, on: bool, invocation: u64) -> Outcome {
    drop(
        host.board()
            .request(name, switch_of(on, false, invocation))?,
    );
    Ok(())
}

/// The place of `name` on the board of `host`, as an event carries it.
pub fn place(host: &ModuleHost, name: &str) -> Outcome<u64> {
    let at = host
        .board()
        .place_of(name)
        .ok_or_else(|| format!("{name} is not on the board"))?;
    Ok(u64::try_from(at)?)
}

/// Serves until nothing is pending: the rest of the host. Whether it came.
pub fn rest(host: &mut ModuleHost, ctx: &mut ServiceContext<'_>) -> bool {
    until(|| {
        serve(host, ctx);
        !host.board().pending()
    })
}

/// Serves until `name` is in `state`: whether it came.
pub fn serve_until(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    name: &str,
    state: ModuleState,
) -> bool {
    serve_until_lent(host, ctx, None, name, state)
}

/// Serves, lent `service`, until `name` is in `state`: whether it came.
pub fn serve_until_with(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    service: &mut SettingsService,
    name: &str,
    state: ModuleState,
) -> bool {
    serve_until_lent(host, ctx, Some(service), name, state)
}

/// Serves, lent `settings` when given, until `name` is in `state`: whether it came.
fn serve_until_lent(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    mut settings: Option<&mut SettingsService>,
    name: &str,
    state: ModuleState,
) -> bool {
    until(|| {
        serve_settings(host, ctx, settings.as_deref_mut());
        host.board().state_of(name) == Some(state)
    })
}

/// Fixed (structure): the invocation of the switches `switch_and_serve` asks, which no test
/// reads.
const SWITCH_INVOCATION: u64 = 7;

/// Asks `name` on or off by the board, then serves until it is there, its preparation running
/// in the background: what the host had to remove after a stop.
pub fn switch_and_serve(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    name: &str,
    on: bool,
) -> Outcome<LeftOver> {
    switch_and_serve_lent(host, ctx, None, name, on)
}

/// The switch of `switch_and_serve`, each service point lent `service`.
pub fn switch_and_serve_with(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    service: &mut SettingsService,
    name: &str,
    on: bool,
) -> Outcome<LeftOver> {
    switch_and_serve_lent(host, ctx, Some(service), name, on)
}

/// The switch of `switch_and_serve`, each service point lent `settings` when given.
fn switch_and_serve_lent(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    mut settings: Option<&mut SettingsService>,
    name: &str,
    on: bool,
) -> Outcome<LeftOver> {
    ask(host, name, on, SWITCH_INVOCATION)?;
    let wanted = Some(if on {
        ModuleState::On
    } else {
        ModuleState::Off
    });
    let mut left = LeftOver::default();
    let reached = until(|| {
        left = left.with(serve_settings(host, ctx, settings.as_deref_mut()).left_over);
        host.board().state_of(name) == wanted
    });
    if !reached {
        return Err(format!("{name} never reached {wanted:?}").into());
    }
    Ok(left)
}

/// Whether the systems of the module `name` play: its flag of presence, which each of its nodes
/// carries.
pub fn present_now(host: &ModuleHost, name: &str) -> bool {
    host.presence(name)
        .is_some_and(t3dd_tasks::ModulePresence::is_present)
}

/// The changes the history holds, oldest first: the place of each module and its cause.
pub fn history(host: &ModuleHost) -> Vec<(u32, ChangeCause)> {
    let mut changes = Vec::new();
    host.board()
        .history()
        .read_after(0, |_, change| changes.push((change.place, change.cause)));
    changes
}

/// Fixed (structure): the events a test reads at most at once, far more than any test says.
const EVENTS_READ_AT_MOST: usize = 64;

/// The topics whose words say a switch failed or cancelled: the place, the head of the name,
/// the invocation, the head of the code — no cause.
const CODE_FOURTH_TOPICS: [&str; 2] = ["module.start_failed", "module.stop_cancelled"];

/// One event of a switch heard, its words named: `module.start_failed`,
/// `module.stop_cancelled`, or a change (`module.started`, `module.stopped`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SwitchSaid {
    /// The rank of its topic among the names heard.
    pub topic: usize,
    /// The place of the module.
    pub place: u64,
    /// The invocation it answers, 0 for none.
    pub invocation: u64,
    /// The kind of the cause, with the bit `UNCHANGED`: 0 for `module.start_failed` and
    /// `module.stop_cancelled`, which say none.
    pub cause: u64,
    /// The head of its code, 0 for none.
    pub code: u64,
}

/// The events of some topics of a registry, heard from the moment of `Heard::of`.
pub struct Heard {
    topics: Vec<TopicId>,
    /// Whether the topic of each rank says its code in its fourth word, and no cause.
    code_fourth: Vec<bool>,
    sorter: EventSorter,
}

impl Heard {
    /// Subscribes to the topics `names` of `commands`, and takes its one sorter of events.
    pub fn of(commands: &Registry, names: &[&str]) -> Outcome<Self> {
        let topics = names
            .iter()
            .map(|name| {
                commands
                    .topic(name)
                    .ok_or_else(|| format!("no topic {name}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        commands
            .subscribe(SourceId::live(1), &topics)
            .ok_or("the subscription was refused")?;
        let sorter = commands.event_sorter().ok_or("the sorter was taken")?;
        let code_fourth = names
            .iter()
            .map(|name| CODE_FOURTH_TOPICS.contains(name))
            .collect();
        Ok(Self {
            topics,
            code_fourth,
            sorter,
        })
    }

    /// Every event of a switch heard so far, in order, its words named: the topics heard are
    /// `module.start_failed`, `module.stop_cancelled`, `module.started` or `module.stopped`.
    pub fn switches(&mut self, commands: &Registry) -> Vec<SwitchSaid> {
        self.said(commands)
            .iter()
            .map(|&(topic, words)| {
                let (cause, code) = if self.code_fourth.get(topic).copied().unwrap_or(false) {
                    (0, words[3])
                } else {
                    (words[4], words[5])
                };
                SwitchSaid {
                    topic,
                    place: words[0],
                    invocation: words[2],
                    cause,
                    code,
                }
            })
            .collect()
    }

    /// Every event heard so far, in order: the rank of its topic among the names heard, and
    /// its words. More than `EVENTS_READ_AT_MOST` fails the test, never cut in silence.
    pub fn said(&mut self, commands: &Registry) -> Vec<(usize, [u64; EVENT_PAYLOAD_WORDS])> {
        commands.sort_events(&mut self.sorter);
        let read = commands.read_events(&self.topics, 0, EVENTS_READ_AT_MOST + 1);
        assert!(
            read.events.len() <= EVENTS_READ_AT_MOST,
            "a test heard more than {EVENTS_READ_AT_MOST} events: they would be cut"
        );
        read.events
            .iter()
            .filter_map(|event| {
                let rank = self
                    .topics
                    .iter()
                    .position(|topic| topic.0 == event.topic)?;
                Some((rank, event.payload))
            })
            .collect()
    }
}

/// The source of the calls of the tests: a person granted every class.
fn person_source() -> CallSource {
    CallSource::new(
        1,
        CallOrigin::Local,
        Grants::NONE.grant_all(),
        (AuthorKind::Person, 0),
        true,
    )
}

/// Makes `request` as a person granted every class; the envelope, at once.
pub fn call(registry: &Registry, request: CallRequest<'_>) -> Outcome<Box<Envelope>> {
    let mut source = person_source();
    let name = request.name.to_owned();
    registry
        .call(&mut source, request)
        .ready()
        .ok_or_else(|| format!("{name} answers at once").into())
}

/// The result of `name` called with `args`, read as `T`.
pub fn result<T: t3dd_reflect::Reflect + Clone>(
    registry: &Registry,
    name: &str,
    args: &str,
) -> Outcome<T> {
    let envelope = call(registry, CallRequest::json(name, args))?;
    if envelope.status != Status::Done {
        return Err(format!("{name}: {:?}", envelope.error).into());
    }
    envelope
        .result_as::<T>()
        .cloned()
        .ok_or_else(|| format!("{name} answers its result").into())
}

/// Fixed (structure): the service lots `Gate::answer` plays at most for one call, far more than
/// a call accepted at the boundary and applied by node S2 waits for.
const GATE_LOTS_AT_MOST: usize = 8;

/// What a world of `Gate` holds: the resources its boundary reads, none for what a lot lends.
struct GateWorld {
    resources: Vec<Box<dyn Any + Send + Sync>>,
}

impl WorldRead for GateWorld {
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

impl WorldAccess for GateWorld {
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

/// The gate of a registry with its main track open, and service lots that run its boundary
/// then node S2, as the conductor does: what a command accepted at the boundary needs to be
/// answered.
pub struct Gate {
    registry: Registry,
    main: TrackCommands,
    global: GlobalCommands,
    world: GateWorld,
    lent: GateWorld,
    history: HistoryStore,
    limits: PlayLimits,
    tick: u64,
}

impl Gate {
    /// The gate of `registry`, its main track opened.
    pub fn open(registry: Registry) -> Outcome<Self> {
        let limits =
            PlayLimits::with_rules(NonZeroU32::new(STEPS_PER_SECOND).ok_or("a rate of steps")?);
        let main = registry.open_track(MAIN_TRACK, &limits)?;
        let global = registry.open_global().ok_or("a range of identities")?;
        let mut players = PlayerTable::new(&limits)?;
        players.add(true);
        let world = GateWorld {
            resources: vec![Box::new(BoundaryReads::new(&main)), Box::new(players)],
        };
        Ok(Self {
            registry,
            main,
            global,
            world,
            lent: GateWorld {
                resources: Vec::new(),
            },
            // The least history its settings admit: the calls of the tests make none.
            history: HistoryStore::new(HistoryBounds {
                max_steps: t3dd_command::settings::bounds::HISTORY_MAX_STEPS_LEAST,
                max_bytes: t3dd_command::settings::bounds::HISTORY_MAX_BYTES_LEAST,
            }),
            limits,
            tick: 0,
        })
    }

    /// Makes `request` as a person granted every class, then plays service lots until it is
    /// answered: its envelope.
    pub fn answer(&mut self, request: CallRequest<'_>) -> Outcome<Box<Envelope>> {
        let mut source = person_source();
        let invocation = match self.registry.call(&mut source, request) {
            CallTicket::Ready(envelope) => return Ok(envelope),
            CallTicket::Queued(invocation) => invocation,
        };
        for _ in 0..GATE_LOTS_AT_MOST {
            self.lot();
            while let Some(envelope) = self.registry.take_outbound() {
                if envelope.invocation == invocation {
                    return Ok(envelope);
                }
            }
        }
        Err("the call was never answered".into())
    }

    /// One service lot of the main track: its boundary, then node S2.
    fn lot(&mut self) {
        let step_ns = 1_000_000_000 / u64::from(STEPS_PER_SECOND);
        t3dd_command::apply_surface_writes(
            &self.registry,
            BoundaryInput {
                world: &mut self.world,
                steps: &mut self.history,
                tick: TickIndex(self.tick),
                opens_step: true,
                track: MAIN_TRACK,
                budget: BoundaryBudget::with_defaults(step_ns),
                play_limits: self.limits,
                commands: &mut self.main,
                hook: None,
            },
        );
        t3dd_command::apply_global_writes(
            &self.registry,
            self.global.input(
                &mut self.lent,
                &mut self.history,
                TickIndex(self.tick),
                None,
                None,
            ),
        );
        self.tick += 1;
    }
}

/// The first eight bytes of the hash of `text`, as an event carries a name or a code.
pub fn head_of(text: &str) -> u64 {
    let hash = ContentHash::of(text.as_bytes());
    let mut head = [0_u8; size_of::<u64>()];
    head.copy_from_slice(&hash.0[..size_of::<u64>()]);
    u64::from_le_bytes(head)
}

/// A service point of the tests, as the facade and node S3 make it without a scheduled graph:
/// the graphs of the generation wanted said in force, then the host served with no settings
/// service and no budget.
pub fn serve(host: &mut ModuleHost, ctx: &mut ServiceContext<'_>) -> ServeReport {
    serve_settings(host, ctx, None)
}

/// A service point without the facade: nothing said in force, the host served with no settings
/// service and no budget.
pub fn serve_only(host: &mut ModuleHost, ctx: &mut ServiceContext<'_>) -> ServeReport {
    host.serve(
        ctx,
        ServeLent {
            settings: None,
            budget: None,
        },
    )
}

/// A service point of the tests lent `lent`: the graphs of the generation wanted said in
/// force, then the host served.
fn serve_lent(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    lent: ServeLent<'_>,
) -> ServeReport {
    let wanted = host.board().wanted_generation();
    host.graphs_in_force(wanted);
    host.serve(ctx, lent)
}

/// A service point lent the budget `budget` and no settings service.
pub fn serve_in(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    budget: LotBudget,
) -> ServeReport {
    serve_lent(
        host,
        ctx,
        ServeLent {
            settings: None,
            budget: Some(budget),
        },
    )
}

/// A lot whose budget ended long before node S3: it began at the origin of the clock and
/// lasted one nanosecond. A pass under it does one unit of work, and puts off the rest.
pub const SPENT_LOT: LotBudget = LotBudget {
    started: Nanos(0),
    duration: NanoDuration(1),
};

/// A service point of the tests lent the settings service `service`, without a budget.
pub fn serve_with(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    service: &mut SettingsService,
) -> ServeReport {
    serve_settings(host, ctx, Some(service))
}

/// A service point of the tests lent `settings` when given, without a budget.
fn serve_settings(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    settings: Option<&mut SettingsService>,
) -> ServeReport {
    serve_lent(
        host,
        ctx,
        ServeLent {
            settings,
            budget: None,
        },
    )
}

/// Fixed (structure): the number of the source of calls the settings service of the tests
/// keeps for its saves, which no test makes.
const SAVES_SOURCE: u32 = 7;

/// The settings service of the tests: a registry of the sets `sets`, each declared by its
/// module, of the keys of its keyed sets `keys`, of the facts `facts` and of the values `given`
/// on the command line, frozen.
pub fn settings_service(
    sets: &[(&'static str, &'static SettingSetDecl)],
    keys: &[(&'static str, &[DeclaredKey])],
    facts: FactSet,
    given: &[CommandLineSetting],
) -> Outcome<SettingsService> {
    let mut builder = SettingsBuilder::new(DIRECTORY, HostKind::Game, HostProfile::Development);
    // The keys first: a keyed set is refused before its keys.
    for &(name, declared) in keys {
        builder.declare_keys(name, declared);
    }
    for &(module, set) in sets {
        builder.add_set(ModuleName(module), set)?;
    }
    builder.add_facts(facts);
    builder.add_command_line(given);
    let (registry, _) = builder.freeze()?;
    let compiler = registry.profile_compiler();
    Ok(SettingsService::new(
        registry,
        compiler,
        CallSource::interface(SAVES_SOURCE).id(),
    ))
}

/// The bounds `module.thread_stop_grace_ms` admits, read from its declaration: the least and
/// the most.
fn grace_bounds() -> Outcome<(u64, u64)> {
    let desc = t3dd_reflect::Reflect::type_desc(&ModuleStateSettings::default());
    let range = desc
        .field_rank("thread_stop_grace_ms")
        .and_then(|rank| desc.fields.get(rank))
        .and_then(|field| field.range);
    match range {
        Some(t3dd_reflect::NumericRange::Unsigned { min, max }) => Ok((min, max)),
        _ => Err("module.thread_stop_grace_ms declares no bounds of its own".into()),
    }
}

/// The margin of the tests where a thread must outlive it: the least the setting admits.
pub fn short_grace_ms() -> Outcome<u64> {
    Ok(grace_bounds()?.0)
}

/// The margin of the tests where no thread may outlive it: the most the setting admits.
pub fn long_grace_ms() -> Outcome<u64> {
    Ok(grace_bounds()?.1)
}

/// Waits until `margin_ms` has passed since `since`: whether it did.
pub fn past(since: Instant, margin_ms: u64) -> bool {
    until(|| since.elapsed() > Duration::from_millis(margin_ms))
}

/// The settings service of modules of the tests whose threads outlive their stop: their sets
/// `sets` and the host's, the margin `grace_ms` given on the command line as the launch gives
/// it.
pub fn grace_service(
    grace_ms: u64,
    sets: &[(&'static str, &'static SettingSetDecl)],
) -> Outcome<SettingsService> {
    let mut all = sets.to_vec();
    all.push(("module", ModuleStateSettings::DECL));
    let grace = CommandLineSetting {
        target: Box::from("module.thread_stop_grace_ms"),
        value: EntryValue::Value(SettingValue::Unsigned(grace_ms)),
        argument: 0,
    };
    // No module of the tests is switched on by its key: the keys of `module.*` are none.
    settings_service(&all, &[("modules", &[])], FactSet::new(), &[grace])
}

/// Fixed (structure): the invocation of the writes of the tests, which no command makes.
const WRITE_INVOCATION: u64 = 1;

/// Writes `value` to the setting `name` from the session in a pass of `service`, then closes
/// the pass: what node S3 takes next is the set it changed.
pub fn write_setting(
    service: &mut SettingsService,
    commands: &Registry,
    name: &str,
    value: SettingValue,
) {
    service.apply(
        WRITE_INVOCATION,
        SettingsEntry::Write(WriteRequest {
            target: SettingTarget::Name(Box::from(name)),
            value: EntryValue::Value(value),
            source: Source::Session,
            dry_run: false,
        }),
    );
    service.close_pass(commands);
}

/// Puts the facts `facts` in the registry of `service` in a pass, then closes it.
pub fn put_facts(service: &mut SettingsService, commands: &Registry, facts: FactSet) {
    service.apply(WRITE_INVOCATION, SettingsEntry::Facts(facts));
    service.close_pass(commands);
}

/// The owned target of the recipes of a host for the world `world`, of no setting of passes:
/// what the facade gives at the launch.
pub fn launch_target(world: &World) -> Outcome<OwnedStepTarget> {
    Ok(OwnedStepTarget {
        world: world.id(),
        types: Arc::new(TypeRegistry::new().freeze()?),
        authority: AuthorityCheck::Off,
        settings: OwnedStepSettings {
            index: Arc::new(DeclIndex::default()),
            counts: Vec::new(),
        },
    })
}

/// The recipe of the launch of `host` for `world`, its graphs said in force, then given back,
/// compiled, as the facade does.
pub fn launch_in_force(host: &mut ModuleHost, world: &World) -> Outcome {
    let launch = host.launch_recipe(launch_target(world)?, 0)?;
    host.graphs_in_force(launch.generation());
    host.board().give_recipe_back(launch);
    Ok(())
}

/// A host of `present` and the world that reads the sets of `service`: every module asked on
/// under `all_on`, none otherwise, and the recipe of the launch taken with those sets.
pub fn launched(
    present: &[&'static PresentModule],
    all_on: bool,
    service: &mut SettingsService,
    scheduler: &Scheduler,
    commands: &Arc<Registry>,
) -> Outcome<(ModuleHost, World)> {
    let mut world = world()?;
    world.install_settings(service.registry_mut().track_born(TRACK, None, None))?;
    let mut host = prepared_host(present, all_on, scheduler, commands)?;
    let set_count = service.registry().set_count();
    host.launch_recipe(launch_target(&world)?, set_count)?;
    Ok((host, world))
}

/// The host of `launched`, every module asked on and installed with the service lent.
pub fn installed(
    present: &[&'static PresentModule],
    service: &mut SettingsService,
    scheduler: &Scheduler,
    commands: &Arc<Registry>,
) -> Outcome<(ModuleHost, World)> {
    let (mut host, mut world) = launched(present, true, service, scheduler, commands)?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let report = serve_with(&mut host, &mut ctx, service);
    if report.installed != u32::try_from(present.len())? {
        return Err(format!("the launch is not installed: {report:?}").into());
    }
    Ok((host, world))
}

/// The modules of the launch installed by the first service point, once the graphs of their
/// generation are in force: an installation that failed is the error.
pub fn install_launch(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
) -> Result<(), EngineError> {
    let report = serve(host, ctx);
    if report.failed == 0 {
        Ok(())
    } else {
        Err(EngineError::new(
            t3dd_module::codes::STEP_FAILED,
            t3dd_base::message!("an installation of the launch failed"),
        ))
    }
}

/// Drops `host`: whether its board goes with it, nothing left holding it. What a worker or a
/// thread lets go after the fact the test waited for — the box of a job that gave its outcome, a
/// graph the scheduler retires, the body of a thread that said it ended — is waited for, within
/// the bound of a wait: only a hold that stays fails.
pub fn closed(host: ModuleHost) -> bool {
    let board = Arc::downgrade(&host.board());
    drop(host);
    until(|| board.upgrade().is_none())
}

/// The track of the tests.
pub const TRACK: TrackId = TrackId::from_raw(0);

/// Fixed (format): the kind of the cause « command » in the fifth word of an event of a change.
pub const CAUSE_COMMAND: u64 = 1;
/// Fixed (format): the kind of the cause « failure » in the fifth word of an event of a change.
pub const CAUSE_FAILURE: u64 = 2;
/// Fixed (format): the kind of the cause « stop of the host » in the fifth word of an event of
/// a change.
pub const CAUSE_HOST_STOP: u64 = 3;
/// Fixed (format): the bit of the fifth word of an event of a change that says the state did
/// not change.
pub const UNCHANGED: u64 = 1 << 8;

/// Fixed (structure): the service points a test of the rest looks at, far more than any work
/// left would take.
const SERVICE_POINTS_AT_REST: usize = 100;

/// Of `SERVICE_POINTS_AT_REST` service points, each made by `point`, those that found work: the
/// word of work raised before it, or a report other than the one of a point at rest.
pub fn points_with_work(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    point: fn(&mut ModuleHost, &mut ServiceContext<'_>) -> ServeReport,
) -> usize {
    let mut with_work = 0;
    for _ in 0..SERVICE_POINTS_AT_REST {
        let raised = host.board().pending();
        if point(host, ctx) != ServeReport::default() || raised {
            with_work += 1;
        }
    }
    with_work
}

/// A job of the background that says it ran.
struct Behind {
    ran: Arc<AtomicBool>,
}

impl SteppedJob for Behind {
    fn step(&mut self, _ctx: &TaskContext<'_>) -> JobStep {
        self.ran.store(true, Ordering::Release);
        JobStep::Done
    }
}

/// Posts a job of the background where a preparation goes, after anything posted before, and
/// waits until it ran: on the one worker of service of the tests, any preparation posted before
/// it ran first. Whether it ran.
pub fn behind(scheduler: &Scheduler) -> Outcome<bool> {
    let ran = Arc::new(AtomicBool::new(false));
    scheduler.job_spawner().spawn_job(
        Box::new(Behind {
            ran: Arc::clone(&ran),
        }),
        JobTraits {
            priority: JobPriority::Normal,
            blocking: true,
        },
    )?;
    Ok(until(|| ran.load(Ordering::Acquire)))
}

/// A job of the background that holds its place of the table of the jobs until it is let go.
struct Holder {
    go: Arc<AtomicBool>,
}

impl SteppedJob for Holder {
    fn step(&mut self, _ctx: &TaskContext<'_>) -> JobStep {
        // Bounded: a test that fails before it lets go ends, its worker freed.
        let _ = until(|| self.go.load(Ordering::Acquire));
        JobStep::Done
    }
}

/// Places of the table of the jobs held: let go when the guard drops, so that a test that fails
/// before it lets them go never keeps the worker of service waiting.
#[must_use = "a guard not kept lets its places go at once"]
pub struct HeldPlaces {
    go: Arc<AtomicBool>,
}

impl Drop for HeldPlaces {
    fn drop(&mut self) {
        self.go.store(true, Ordering::Release);
    }
}

/// Holds `places` places of the table of the jobs of `scheduler`, behind the one worker of
/// service, once every job before has given its place back: the guard that lets them go.
pub fn hold_job_places(scheduler: &Scheduler, places: u32) -> Outcome<HeldPlaces> {
    if !until(|| scheduler.status().jobs.in_use == 0) {
        return Err("the table of the jobs never emptied".into());
    }
    let held = HeldPlaces {
        go: Arc::new(AtomicBool::new(false)),
    };
    let spawner = scheduler.job_spawner();
    let traits = JobTraits {
        priority: JobPriority::Normal,
        blocking: true,
    };
    for _ in 0..places {
        spawner.spawn_job(
            Box::new(Holder {
                go: Arc::clone(&held.go),
            }),
            traits,
        )?;
    }
    Ok(held)
}
