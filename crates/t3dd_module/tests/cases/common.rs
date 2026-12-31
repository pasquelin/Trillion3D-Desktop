//! What the tests of the host of the modules share: a scheduler, a world, the frozen registry
//! of the commands, and witness modules that write what they do in a log.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use core::time::Duration;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::ThreadId;
use std::time::Instant;

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{Lift, TEST_PAUSE, TEST_WAIT_LIMIT, held_until, until_within};
use t3dd_base::{
    EngineError, HostKind, HostProfile, HostSet, KnownModule, ModuleName, MonotonicClock,
    NO_MODULES, NanoDuration, Nanos, TrackId,
};
/// The result of `name` called with `args`, read as `T`.
pub use t3dd_command::test_support::result_now as result;
use t3dd_command::test_support::{CommandGate, ResourceList, answered_now, local_person};
use t3dd_command::{
    CallRequest, Envelope, EventPayload, HostFacts, JobPriority, JobStep, Registry, RegistryBuilder,
};
use t3dd_ecs::AuthorityCheck;
use t3dd_ecs::test_support::system_by_hand;
use t3dd_ecs::{RoomToFree, SystemDecl, World};
use t3dd_frame::conductor::LotBudget;
use t3dd_frame::step::{OwnedStepSettings, OwnedStepTarget};
use t3dd_journal::test_support::{count_after, settle_within};
use t3dd_module::test_support::{TEST_DEDICATED_THREADS, host_values};
use t3dd_module::{
    ChangeCause, HeldResource, LeftOver, ModuleBoard, ModuleDeclarations, ModuleDefinition,
    ModuleHost, ModuleHostValues, ModuleOpener, ModuleState, ModuleStateSettings, PrepareContext,
    PrepareInputs, PreparedModule, PresentModule, RunningModule, ServeLent, ServeReport,
    ServiceContext, StartOutput, StopContext, Switch, SwitchSense,
};
use t3dd_settings::commands::SettingsService;
use t3dd_settings::test_support::{TEST_SAVES_SOURCE, test_settings_service};
use t3dd_settings::{
    CommandLineSetting, DeclIndex, DeclaredKey, EntryValue, FactSet, ReplyOutcome, SettingSetDecl,
    SettingValue, SettingsBuilder, SettingsEntry, SettingsRegistry, Source,
};
use t3dd_tasks::test_support::{start_with_service_held_before_its_class, test_config};
use t3dd_tasks::{
    Count, DedicatedContext, DedicatedSpec, DedicatedThread, JobTraits, NativeThreads, Scheduler,
    SchedulerConfig, SteppedJob, TaskContext, ThreadProvider,
};
use t3dd_topology::test_support::TEST_CORES;
use t3dd_topology::{CpuTopology, ThreadClass};

use t3dd_base::test_support::Outcome;

/// Waits until `done`, at most `TEST_WAIT_LIMIT`, the pause of the tests between two looks:
/// whether it came.
pub fn until(mut done: impl FnMut() -> bool) -> bool {
    until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut done)
}

/// The records of the channel `module` of the journal numbered past `after` that hold `text`,
/// once every record written before this call is in its history (`t3dd_journal::test_support`,
/// the one search the tests share); a record the history overwrote before the search fails it.
pub fn journal_lines_after(after: u64, text: &str) -> Outcome<usize> {
    if !settle_within(TEST_WAIT_LIMIT) {
        return Err("the journal was never drained".into());
    }
    let (found, read) = count_after(after, Some(t3dd_module::CHANNEL), text);
    if read.missed > 0 {
        return Err(format!("{} records were lost before the search", read.missed).into());
    }
    Ok(found)
}

/// A step of a witness, as its log holds it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Prepare,
    Install,
    Serve,
    Trim,
    Stop,
}

/// The log of a set of witnesses: what each did, in order, and the seed of the lengths of
/// their preparations.
pub struct Log {
    events: Mutex<Vec<(Step, &'static str, ThreadId)>>,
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

    fn events(&self) -> MutexGuard<'_, Vec<(Step, &'static str, ThreadId)>> {
        self.events.locked()
    }

    /// Writes `step` of `name`, on the calling thread.
    pub fn write(&self, step: Step, name: &'static str) {
        self.events()
            .push((step, name, std::thread::current().id()));
    }

    /// What `pick` reads of each event of `step`, in order.
    fn events_of<R>(&self, step: Step, pick: impl Fn(&'static str, ThreadId) -> R) -> Vec<R> {
        self.events()
            .iter()
            .filter(|(done, _, _)| *done == step)
            .map(|(_, name, thread)| pick(name, *thread))
            .collect()
    }

    /// The names that did `step`, in order.
    pub fn of(&self, step: Step) -> Vec<&'static str> {
        self.events_of(step, |name, _| name)
    }

    /// The threads that did `step`, in order.
    pub fn threads_of(&self, step: Step) -> Vec<ThreadId> {
        self.events_of(step, |_, thread| thread)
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

/// A module of the tests: it writes each of its steps in its log; its preparation lasts a length
/// drawn from the seed of the log; it declares one system, and its installation registers one
/// resource. The same value is its definition, its prepared value and its running module.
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
pub static WITNESS_SYSTEM: SystemDecl =
    system_by_hand(("witness.system", "witness"), false, None, None);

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

/// The level of the channel of a witness by default.
const WITNESS_CHANNEL_LEVEL: t3dd_journal::JournalLevel = t3dd_journal::JournalLevel::Info;

impl ModuleDefinition for Witness {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        // A name longer than a key names no channel (`module.channel_name_refused`).
        if t3dd_base::NameKey::new(self.name).is_ok() {
            declared.journal_channel(
                self.name,
                t3dd_module::channel_level!(WITNESS_CHANNEL_LEVEL),
            );
        }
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
        let mut draws = t3dd_base::test_support::Draws::new(
            seed ^ self.name.len() as u64 ^ u64::from(self.name.as_bytes()[0]),
        );
        let mut turns = 0;
        for _ in 0..(seed % 7) * 1_000 + draws.within(0, 4_999) {
            turns ^= draws.number();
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
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport, _gone: &mut RoomToFree) {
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
    t3dd_module::installs_as_is!();
}

impl RunningModule for Inert {
    t3dd_module::trims_nothing!();

    t3dd_module::stops_nothing!();
}

/// A module of the tests that only declares, by its function, and does nothing once prepared
/// ([`Inert`]): the one writing of a module whose code never runs in its test.
pub struct DeclaresOnly(pub fn(&mut ModuleDeclarations));

impl ModuleDefinition for DeclaresOnly {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        declaring(self.0)
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(Inert))
    }
}

/// A lingering module running: the channel of its thread, open while it lives, closed as it drops
/// — a flag, so that closing it allocates nothing —; under `trim_panics`, its trim panics.
pub struct Holding {
    pub closed: Arc<AtomicBool>,
    pub trim_panics: bool,
}

impl Drop for Holding {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
    }
}

impl PreparedModule for Holding {
    t3dd_module::installs_as_is!();
}

impl RunningModule for Holding {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport, _gone: &mut RoomToFree) {
        trim_panics_if(self.trim_panics);
    }

    t3dd_module::stops_nothing!();
}

/// Opens through `opener` the thread `name` of a module of the tests, running `body`: a refusal
/// is the error of the preparation that opened it.
pub fn open_thread(
    opener: &ModuleOpener,
    name: &'static str,
    body: Box<dyn FnOnce(&DedicatedContext) + Send>,
) -> Result<DedicatedThread, EngineError> {
    opener
        .spawn_dedicated(DedicatedSpec::sleeping_service(name), body)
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
        *self.opener.locked() = Some(opener.clone());
    }

    /// The opener kept, taken: nothing of a life stays held by the test past its use.
    pub fn take(&self) -> Outcome<ModuleOpener> {
        self.opener
            .locked()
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

    /// Holds the latch shut for a test: it opens when the guard falls (`drop`), at its place or
    /// as a test that failed unwinds, so that it never keeps the worker of service waiting.
    pub fn held(&'static self) -> Lift<'static> {
        assert!(
            !self.open.load(Ordering::Acquire),
            "a latch is held once, shut"
        );
        Lift::releasing(&self.open)
    }

    /// The preparations that began.
    pub fn prepared(&self) -> usize {
        self.prepared.load(Ordering::Relaxed)
    }

    /// Opens the latch from the code it tells: what a module of the tests says it reached.
    pub fn signal(&self) {
        self.open.store(true, Ordering::Release);
    }

    /// Waits until the code it tells opened the latch (`signal`): a fact, at most
    /// `TEST_WAIT_LIMIT`.
    ///
    /// # Errors
    ///
    /// `witness.latch_shut`: the latch never opened.
    pub fn reached(&self) -> Result<(), EngineError> {
        Self::opened(until(|| self.open.load(Ordering::Acquire)))
    }

    /// Waits, held, until the guard of the test opens the latch (`held`): at most the bound of
    /// last resort of a hold, so that a test that fails before it opens the latch ends, the
    /// worker freed, the preparation failed.
    ///
    /// # Errors
    ///
    /// `witness.latch_shut`: the latch never opened.
    pub fn pass(&self) -> Result<(), EngineError> {
        held_until(&self.open);
        Self::opened(self.open.load(Ordering::Acquire))
    }

    /// Whether the latch opened, as an error when it did not.
    fn opened(open: bool) -> Result<(), EngineError> {
        if open {
            return Ok(());
        }
        t3dd_base::error_code!(SHUT = "witness.latch_shut");
        Err(EngineError::new(
            SHUT,
            t3dd_base::message!("the latch of the test never opened"),
        ))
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
    t3dd_module::declares_nothing!();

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
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport, _gone: &mut RoomToFree) {
        trim_panics_if(self.trim_panics);
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {
        self.pass(HeldStep::Stop);
    }
}

/// The trim of a module of the tests that panics on purpose when `panics`.
pub fn trim_panics_if(panics: bool) {
    assert!(!panics, "the trim panics on purpose");
}

/// Deposits, from a thread of `scope`, the switches `sent` of the module `name` on `board`, in
/// order, once `entered` opens, then lets `released` go — at once if the wait or a deposit
/// fails, so that the step held never outlives the test —: whether every request was
/// deposited.
pub fn switch_when_entered<'scope>(
    scope: &'scope std::thread::Scope<'scope, '_>,
    board: Arc<ModuleBoard>,
    (entered, released): (&'static Latch, Lift<'static>),
    name: &'static str,
    sent: Vec<Switch>,
) -> std::thread::ScopedJoinHandle<'scope, Result<(), String>> {
    scope.spawn(move || {
        let deposited = entered
            .reached()
            .and_then(|()| {
                sent.into_iter()
                    .try_for_each(|switch| board.request(name, switch).map(drop))
            })
            .map_err(|error| error.to_string());
        drop(released);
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
    PresentModule::new(
        ModuleName(name),
        requires,
        HostSet::of(&[HostKind::Game]),
        module,
    )
}

/// The values of the host of the tests.
pub fn values() -> ModuleHostValues {
    host_values(TEST_DEDICATED_THREADS)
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

/// A scheduler of `scheduler` with one worker of service and one place for a blocking task: the
/// worker that holds it leaves no place, and a thread of the test that plays the work of the
/// service while it waits takes none.
pub fn scheduler_with_one_blocking_place() -> Outcome<Scheduler> {
    scheduler_of(Box::new(NativeThreads), Count::Set(1), Some(Count::Set(1)))
}

/// A scheduler of `scheduler` whose one worker of service is posed `service_class`, below
/// `task.waited_class` (`standard` by default), with one waited worker: what a game has under
/// macOS (`idle`), or a tool (`economy`) — the work a person waits for goes to the waited worker
/// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` and `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`). Its start returns once the worker of service made
/// what it keeps and the waited worker is in its turns (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), waiting for them up to
/// the top of `task.service.start_wait_ms`, read in its declared range, for a loaded machine.
/// The worker of service is held before it poses its class while `hold` is set
/// (`start_with_service_held_before_its_class`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): it searches nothing meanwhile.
pub fn scheduler_with_low_service(
    service_class: ThreadClass,
    hold: &Arc<AtomicBool>,
) -> Outcome<Scheduler> {
    let config = SchedulerConfig {
        service_class: Some(service_class),
        waited_workers: 1,
        service_start_wait: NanoDuration::from_millis(u64::from(
            *t3dd_tasks::TaskServiceSettings::START_WAIT_MS_RANGE.end(),
        )),
        ..test_config()
    };
    Ok(start_with_service_held_before_its_class(
        &config,
        &test_topology()?,
        Box::new(NativeThreads),
        hold,
    )?)
}

/// The scheduler of `scheduler` with `service_workers`, `max_blocking` of them free to block at
/// once when given — the default otherwise —, its threads started by `provider`.
fn scheduler_of(
    provider: Box<dyn ThreadProvider>,
    service_workers: Count,
    max_blocking: Option<Count>,
) -> Outcome<Scheduler> {
    let base = test_config();
    let config = SchedulerConfig {
        service_workers,
        max_blocking: max_blocking.unwrap_or(base.max_blocking),
        ..base
    };
    scheduler_from(&config, provider)
}

/// The scheduler of `config` on the cores of the tests, its threads started by `provider`.
fn scheduler_from(
    config: &SchedulerConfig,
    provider: Box<dyn ThreadProvider>,
) -> Outcome<Scheduler> {
    Ok(Scheduler::start_with(config, &test_topology()?, provider)?)
}

/// The machine the scheduler of the tests runs on: `TEST_CORES` cores of one level.
fn test_topology() -> Outcome<CpuTopology> {
    Ok(CpuTopology::given_one_level(TEST_CORES)?)
}

/// An empty world: the aid of the crate of the world, by the name these tests call it.
pub use t3dd_ecs::test_support::empty_world as world;

pub use t3dd_command::test_support::test_command_settings as command_settings;

/// The host the registries of the commands of the tests serve.
pub fn host_facts() -> HostFacts {
    HostFacts::for_tests()
}

/// The frozen registry of the commands of the tests: no command.
pub fn commands() -> Outcome<Arc<Registry>> {
    let settings = command_settings();
    Ok(Arc::new(
        RegistryBuilder::new(NO_MODULES, &settings, host_facts()).freeze()?,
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
    prepared_host_with(present, all_on, scheduler, commands, values())
}

/// The host of `prepared_host`, running with `values`.
fn prepared_host_with(
    present: &[&'static PresentModule],
    all_on: bool,
    scheduler: &Scheduler,
    commands: &Arc<Registry>,
    values: ModuleHostValues,
) -> Result<ModuleHost, EngineError> {
    let clock = commands.clock();
    let mut host = ModuleHost::declare(present, NO_MODULES, values, clock)?;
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
        // No attachment of its own to play the work on: it sleeps until each outcome.
        &mut || false,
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
    serve_until_holds(host, ctx, |host| !host.board().pending())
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
    heard: t3dd_command::test_support::Heard,
    /// Whether the topic of each rank says its code in its fourth word, and no cause.
    code_fourth: Vec<bool>,
}

impl Heard {
    /// Subscribes to the topics `names` of `commands`, and takes its one sorter of events.
    pub fn of(commands: &Registry, names: &[&str]) -> Outcome<Self> {
        let heard = t3dd_command::test_support::Heard::of(commands, names)?;
        let code_fourth = names
            .iter()
            .map(|name| CODE_FOURTH_TOPICS.contains(name))
            .collect();
        Ok(Self { heard, code_fourth })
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
    pub fn said(&mut self, commands: &Registry) -> Vec<(usize, EventPayload)> {
        self.heard.all(commands, EVENTS_READ_AT_MOST)
    }
}

/// Makes `request` as a person granted every class; the envelope, at once.
pub fn call(registry: &Registry, request: CallRequest<'_>) -> Outcome<Box<Envelope>> {
    Ok(answered_now(registry, &mut local_person(false), request)?)
}

/// The gate of the commands of the tests (`CommandGate`, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/010-commandes-api-publique.md §4), which lends node S2 an empty world: what a command accepted at the boundary
/// needs to be answered.
pub struct Gate {
    gate: CommandGate,
    lent: ResourceList,
}

impl Gate {
    /// The gate of `registry`, its main track opened.
    pub fn open(registry: Registry) -> Outcome<Self> {
        Ok(Self {
            gate: CommandGate::open(&Arc::new(registry))?,
            lent: ResourceList::default(),
        })
    }

    /// Makes `request` as a person granted every class, then plays service lots until it is
    /// answered: its envelope.
    pub fn answer(&mut self, request: CallRequest<'_>) -> Outcome<Box<Envelope>> {
        Ok(self.gate.answer(&mut self.lent, request)?)
    }
}

/// The head of the hash of `text`, as an event carries a name or a code.
pub use t3dd_collections::name_head as head_of;

/// The trim of every module of `host` under every scope, until `end`, what the modules give up
/// dropped once it returns: whether every module was trimmed.
pub fn trim_all(host: &mut ModuleHost, report: &mut TrimReport, end: Option<Nanos>) -> bool {
    host.trim(TrimScope::All, report, &mut RoomToFree::default(), end)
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

/// The settings service of the tests: a registry of the sets `sets`, each declared by its
/// module, of the keys of its keyed sets `keys`, of the facts `facts` and of the values `given`
/// on the command line, frozen.
pub fn settings_service(
    sets: &[(&'static str, &'static SettingSetDecl)],
    keys: &[(&'static str, &[DeclaredKey])],
    facts: FactSet,
    given: &[CommandLineSetting],
) -> Outcome<SettingsService> {
    let mut builder = SettingsBuilder::new(NO_MODULES, HostKind::Game, HostProfile::Development);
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
    Ok(test_settings_service(registry, TEST_SAVES_SOURCE))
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
        target: Box::from(ModuleStateSettings::THREAD_STOP_GRACE_MS_NAME),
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
        t3dd_settings::test_support::named_write(Source::Session, name, EntryValue::Value(value)),
    );
    service.close_pass(commands);
}

/// A lot of service of the settings up to node S3, at the instant `at`: node S1 applies what
/// waited, node S2 applies `write` when given, the pass closes. The count of the values each
/// `Reloaded` node S1 applied made running, in their order.
pub fn settings_lot(
    service: &mut SettingsService,
    commands: &t3dd_command::Registry,
    at: u64,
    write: Option<SettingsEntry>,
) -> Vec<u32> {
    service.begin_lot(Nanos(at), commands);
    // Node S1 opens a pass, which its answers are the answers of, only when entries wait.
    let waited = service.next_due() == Some(Nanos(at));
    service.apply_waiting();
    let replies = if waited { service.replies() } else { &[] };
    let reloaded = replies
        .iter()
        .filter_map(|reply| match reply.outcome {
            ReplyOutcome::Reloaded { applied } => Some(applied),
            _ => None,
        })
        .collect();
    if let Some(write) = write {
        let written = service.apply(0, write);
        assert!(
            matches!(
                written,
                ReplyOutcome::Written(Ok(_)) | ReplyOutcome::Swapped(_)
            ),
            "{written:?}"
        );
    }
    service.close_pass(commands);
    reloaded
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
        // The types of the world itself: the graph of service compiled for it binds to it.
        types: Arc::new(world.types().clone()),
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
            indivisible: false,
            preparation: false,
        },
    )?;
    Ok(until(|| ran.load(Ordering::Acquire)))
}

/// A job of the background that holds its place of the table of the jobs until it is let go.
struct Holder {
    go: Arc<AtomicBool>,
    started: Arc<AtomicU32>,
}

impl SteppedJob for Holder {
    fn step(&mut self, _ctx: &TaskContext<'_>) -> JobStep {
        self.started.fetch_add(1, Ordering::AcqRel);
        held_until(&self.go);
        JobStep::Done
    }
}

/// Places of the table of the jobs a test holds: the flag that lets them go, raised by the
/// guard `hold` gives before it holds them, so that a test that fails before it lets them go
/// never keeps the worker of service waiting; and the holders a worker took.
#[derive(Default)]
pub struct HeldPlaces {
    go: Arc<AtomicBool>,
    started: Arc<AtomicU32>,
}

impl HeldPlaces {
    /// The holders a worker took: begun, and holding it.
    pub fn started(&self) -> u32 {
        self.started.load(Ordering::Acquire)
    }

    /// Holds `places` places of the table of the jobs of `scheduler`, behind the one worker of
    /// service, once every job before has given its place back, until the guard it gives falls:
    /// taken before the first holder, it lets them go though the hold fails half-way.
    pub fn hold(&self, scheduler: &Scheduler, places: u32) -> Outcome<Lift<'_>> {
        let let_go = Lift::releasing(&self.go);
        if !until(|| scheduler.status().jobs.in_use == 0) {
            return Err("the table of the jobs never emptied".into());
        }
        let spawner = scheduler.job_spawner();
        let traits = JobTraits {
            priority: JobPriority::Normal,
            blocking: true,
            indivisible: false,
            preparation: false,
        };
        for _ in 0..places {
            spawner.spawn_job(
                Box::new(Holder {
                    go: Arc::clone(&self.go),
                    started: Arc::clone(&self.started),
                }),
                traits,
            )?;
        }
        Ok(let_go)
    }

    /// [`hold`](Self::hold) one place, once a worker took its holder.
    pub fn hold_one(&self, scheduler: &Scheduler) -> Outcome<Lift<'_>> {
        let let_go = self.hold(scheduler, 1)?;
        if !until(|| self.started() == 1) {
            return Err("the worker of service never took the holder".into());
        }
        Ok(let_go)
    }
}

/// The declarations of a module of the tests, made by `declare` on an empty set.
pub fn declaring(
    declare: impl FnOnce(&mut ModuleDeclarations),
) -> Result<ModuleDeclarations, EngineError> {
    let mut declared = ModuleDeclarations::new();
    declare(&mut declared);
    Ok(declared)
}

/// `world` reads the sets of `registry`, born for the track `track`.
pub fn reads_track(world: &mut World, registry: &mut SettingsRegistry, track: TrackId) -> Outcome {
    world.install_settings(
        registry.track_born(track, None, None),
        registry.decl_index(),
    )?;
    Ok(())
}

// --- The bench of a test: a host opened and closed in one writing -------------------------------

/// A host of a test on its own scheduler, with its world and the registry of its commands: said
/// (`said`, `said_off`), its board published with the commands `module.*` (`said_asking`) so
/// that its events are said; or prepared on the registry of the tests without a command
/// (`prepared`), its world reading the sets of a settings service (`launched`, `installed`,
/// through `reads_settings`); or prepared on the registry given (`prepared_by`), or running with
/// the values given (`prepared_with`).
/// Each takes the scheduler of the tests; its form ending in `_on` (`said_on`, `said_off_on`,
/// `prepared_on`) takes the scheduler given instead. The test serves it through
/// `ServiceContext::main(&mut bench.world)`. Its fields are dropped in their order when a test
/// stops early: the scheduler last, after the host.
pub struct Bench {
    pub world: World,
    pub commands: Arc<Registry>,
    pub host: ModuleHost,
    pub scheduler: Scheduler,
}

impl Bench {
    /// The bench of `present`, on the scheduler of the tests, with the values of the tests: every
    /// module asked on.
    pub fn said(present: &[&'static PresentModule]) -> Outcome<Self> {
        Self::said_on(present, scheduler()?, values())
    }

    /// The bench of `present`, on `scheduler`, running with `values`: every module asked on.
    pub fn said_on(
        present: &[&'static PresentModule],
        scheduler: Scheduler,
        values: ModuleHostValues,
    ) -> Outcome<Self> {
        Self::said_asking(present, true, scheduler, values, true)
    }

    /// The bench of `said_on`, its registry reading the deadlines of its commands on a clock of
    /// its own, not on the clock of the host.
    pub fn said_on_own_clock(
        present: &[&'static PresentModule],
        scheduler: Scheduler,
        values: ModuleHostValues,
    ) -> Outcome<Self> {
        Self::said_asking(present, true, scheduler, values, false)
    }

    /// The bench of `present` on the scheduler of the tests, no module asked on: each waits for
    /// its switch.
    pub fn said_off(present: &[&'static PresentModule]) -> Outcome<Self> {
        Self::said_off_on(present, scheduler()?)
    }

    /// The bench of `said_off`, on `scheduler`.
    pub fn said_off_on(present: &[&'static PresentModule], scheduler: Scheduler) -> Outcome<Self> {
        Self::said_asking(present, false, scheduler, values(), true)
    }

    /// The bench of `present` on `scheduler`, running with `values`, its board published with a
    /// registry of the commands that holds the set `module.*`, so that its events are said: every
    /// module asked on under `all_on`, none otherwise, the registry attached. The registry reads
    /// its deadlines on the clock of the host under `host_clock`, as in the facade, on a clock of
    /// its own otherwise.
    fn said_asking(
        present: &[&'static PresentModule],
        all_on: bool,
        scheduler: Scheduler,
        values: ModuleHostValues,
        host_clock: bool,
    ) -> Outcome<Self> {
        let clock = MonotonicClock::start();
        let mut host = ModuleHost::declare(present, NO_MODULES, values, clock)?;
        let commands = Arc::new(registry_of_board(
            &host,
            NO_MODULES,
            host_clock.then_some(clock),
        )?);
        prepare_and_attach(&mut host, all_on, &scheduler, &commands, clock)?;
        Ok(Self {
            scheduler,
            host,
            world: world()?,
            commands,
        })
    }

    /// The bench of `present` on the scheduler of the tests, its host prepared on the registry of
    /// the tests without a command (`prepared_host`): every module asked on under `all_on`, none
    /// otherwise; its events said to nobody.
    pub fn prepared(present: &[&'static PresentModule], all_on: bool) -> Outcome<Self> {
        Self::prepared_on(present, all_on, scheduler()?)
    }

    /// The bench of `prepared`, on `scheduler`.
    pub fn prepared_on(
        present: &[&'static PresentModule],
        all_on: bool,
        scheduler: Scheduler,
    ) -> Outcome<Self> {
        Self::prepared_of(present, all_on, scheduler, commands()?, values())
    }

    /// The bench of `prepared`, its host prepared on the registry `commands` and on its clock.
    pub fn prepared_by(
        present: &[&'static PresentModule],
        all_on: bool,
        commands: Arc<Registry>,
    ) -> Outcome<Self> {
        Self::prepared_of(present, all_on, scheduler()?, commands, values())
    }

    /// The bench of `prepared`, its host running with `values`.
    pub fn prepared_with(
        present: &[&'static PresentModule],
        all_on: bool,
        values: ModuleHostValues,
    ) -> Outcome<Self> {
        Self::prepared_of(present, all_on, scheduler()?, commands()?, values)
    }

    /// The bench of `present` on `scheduler`, its host prepared on the registry `commands` and on
    /// its clock, running with `values`: every module asked on under `all_on`, none otherwise.
    fn prepared_of(
        present: &[&'static PresentModule],
        all_on: bool,
        scheduler: Scheduler,
        commands: Arc<Registry>,
        values: ModuleHostValues,
    ) -> Outcome<Self> {
        let host = prepared_host_with(present, all_on, &scheduler, &commands, values)?;
        Ok(Self {
            scheduler,
            host,
            world: world()?,
            commands,
        })
    }

    /// The bench of `present` prepared on the scheduler and the registry of the tests, its world
    /// reading the sets of `service`: every module asked on under `all_on`, none otherwise, the
    /// recipe of the launch taken with those sets.
    pub fn launched(
        present: &[&'static PresentModule],
        all_on: bool,
        service: &mut SettingsService,
    ) -> Outcome<Self> {
        let mut bench = Self::prepared(present, all_on)?;
        bench.reads_settings(service)?;
        let set_count = service.registry().set_count();
        bench
            .host
            .launch_recipe(launch_target(&bench.world)?, set_count)?;
        Ok(bench)
    }

    /// The world of the bench reads the sets of `service`, born for the main track.
    pub fn reads_settings(&mut self, service: &mut SettingsService) -> Outcome {
        reads_track(&mut self.world, service.registry_mut(), TrackId::MAIN)
    }

    /// The bench of `launched`, every module asked on and installed with `service` lent.
    pub fn installed(
        present: &[&'static PresentModule],
        service: &mut SettingsService,
    ) -> Outcome<Self> {
        let mut bench = Self::launched(present, true, service)?;
        let mut ctx = ServiceContext::main(&mut bench.world);
        let report = serve_with(&mut bench.host, &mut ctx, service);
        if report.installed != u32::try_from(present.len())? {
            return Err(format!("the launch is not installed: {report:?}").into());
        }
        Ok(bench)
    }

    /// Ends the test: the host stopped, the openers `openers` kept by its modules let go, the
    /// scheduler stopped, then the registry let go; whether the board went with the host, nothing
    /// left holding it.
    pub fn end(self, openers: &[&KeptOpener]) -> bool {
        let Self {
            scheduler,
            mut host,
            mut world,
            commands,
        } = self;
        host.stop_all(&mut ServiceContext::main(&mut world), ChangeCause::HostStop);
        for opener in openers {
            drop(opener.take());
        }
        scheduler.stop();
        drop(commands);
        closed(host)
    }

    /// Drops the host without its stop, the registry let go before, then stops the scheduler:
    /// whether the board went with the host.
    pub fn close(self) -> bool {
        let Self {
            scheduler,
            host,
            commands,
            ..
        } = self;
        drop(commands);
        let gone = closed(host);
        scheduler.stop();
        gone
    }

    /// Stops the scheduler, then lets the registry go and drops the host without its stop: nothing
    /// of the scheduler runs as the host goes. Whether the board went with the host.
    pub fn close_idle(self) -> bool {
        let Self {
            scheduler,
            host,
            commands,
            ..
        } = self;
        scheduler.stop();
        drop(commands);
        closed(host)
    }
}

/// Serves `host` until `done`: whether it came.
pub fn serve_until_holds(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    mut done: impl FnMut(&ModuleHost) -> bool,
) -> bool {
    until(|| {
        serve(host, ctx);
        done(host)
    })
}
