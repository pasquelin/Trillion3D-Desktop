//! What a module opens through the handle its preparation gave it (docs/design/core.md §3.7,
//! §4): kept in its prepared value, then in its running state, it opens at node S3 as on the
//! module's own threads.

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use super::common::{
    DIRECTORY, Outcome, TRACK, commands, install_launch, prepared_host, present, scheduler,
    scheduler_with, serve, until, values, world,
};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, ModuleName, MonotonicClock, Nanos};
use t3dd_module::{
    ChangeCause, ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleOpener, PrepareContext,
    PrepareInputs, PreparedModule, PresentModule, RunningModule, ServiceContext, StartOutput,
    StopContext, Switch,
};
use t3dd_settings::FactSet;
use t3dd_tasks::{
    Band, CoreOccupancy, DedicatedContext, DedicatedRole, DedicatedSpec, DedicatedThread, LaneSpec,
    NativeThreads, TaskContext, TaskError, TaskKind, TaskPayload, ThreadProvider, TimerSpec,
};

/// The name of the thread the keeper opens at its installation.
const AT_INSTALL: &str = "test-keeper-install";

/// What the openings of the keeper at its installation answered.
static OPENED: Mutex<Vec<Result<(), TaskError>>> = Mutex::new(Vec::new());

/// The spec of a thread of the keeper named `name`.
fn spec(name: &'static str) -> DedicatedSpec {
    DedicatedSpec {
        name,
        role: DedicatedRole::Service,
        class: None,
        stack_bytes: None,
        occupancy: CoreOccupancy::Sleeping,
    }
}

/// A module that keeps the handle of its preparation and opens a thread at its installation.
struct Keeper;

/// The keeper prepared: the handle it keeps.
struct KeptHandle {
    opener: ModuleOpener,
}

/// The keeper running: the thread it opened at its installation.
struct Running {
    thread: Option<DedicatedThread>,
}

impl ModuleDefinition for Keeper {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(KeptHandle {
            opener: context.opener().clone(),
        }))
    }
}

impl PreparedModule for KeptHandle {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        let opened = self.opener.spawn_dedicated(
            spec(AT_INSTALL),
            Box::new(|context| {
                while !context.should_stop() {
                    std::thread::yield_now();
                }
            }),
        );
        let (answer, thread) = match opened {
            Ok(thread) => (Ok(()), Some(thread)),
            Err(error) => (Err(error), None),
        };
        OPENED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(answer);
        Ok(Box::new(Running { thread }))
    }
}

impl RunningModule for Running {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {
        if let Some(thread) = &self.thread {
            thread.request_stop();
        }
    }
}

static KEEPER: Keeper = Keeper;
static P_KEEPER: PresentModule = present("keeper", &[], &KEEPER);

/// The handle kept from the preparation opens a thread at the installation, at node S3: the
/// scheduler lists it; asked to stop by the module's stop, it ends.
#[test]
fn opening_at_the_service_node_is_allowed() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_KEEPER], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    let opened = core::mem::take(&mut *OPENED.lock().unwrap_or_else(PoisonError::into_inner));
    assert_eq!(opened, [Ok(())]);
    assert!(
        scheduler
            .thread_list()
            .iter()
            .any(|record| record.name == AT_INSTALL)
    );
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    while scheduler
        .thread_list()
        .iter()
        .any(|record| record.name == AT_INSTALL)
    {
        std::thread::yield_now();
    }
    scheduler.stop();
    Ok(())
}

/// What one server of the tests counts and hands out.
struct ServerSeen {
    /// The calls of its `serve`.
    served: AtomicUsize,
    /// The opener of its last preparation.
    opener: Mutex<Option<ModuleOpener>>,
}

impl ServerSeen {
    const fn new() -> Self {
        Self {
            served: AtomicUsize::new(0),
            opener: Mutex::new(None),
        }
    }

    /// The opener its last preparation was given.
    fn opener(&self) -> Outcome<ModuleOpener> {
        self.opener
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .ok_or_else(|| "the server kept no opener".into())
    }

    fn served(&self) -> usize {
        self.served.load(Ordering::Relaxed)
    }
}

/// A module that counts the calls of its `serve`, hands out the opener of its preparation, and
/// may ask its service from its preparation.
struct Server {
    seen: &'static ServerSeen,
    ask_at_prepare: bool,
}

impl ModuleDefinition for Server {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        *self
            .seen
            .opener
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(context.opener().clone());
        if self.ask_at_prepare {
            context.opener().request_service();
        }
        Ok(Box::new(Serving { seen: self.seen }))
    }
}

/// The server prepared, then running.
struct Serving {
    seen: &'static ServerSeen,
}

impl PreparedModule for Serving {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for Serving {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn serve(&mut self, _ctx: &mut ServiceContext<'_>) {
        self.seen.served.fetch_add(1, Ordering::Relaxed);
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

static AT_REST_SEEN: ServerSeen = ServerSeen::new();
static AT_REST: Server = Server {
    seen: &AT_REST_SEEN,
    ask_at_prepare: false,
};
static P_AT_REST: PresentModule = present("at_rest", &[], &AT_REST);
static NEIGHBOUR_SEEN: ServerSeen = ServerSeen::new();
static NEIGHBOUR: Server = Server {
    seen: &NEIGHBOUR_SEEN,
    ask_at_prepare: false,
};
static P_NEIGHBOUR: PresentModule = present("neighbour", &[], &NEIGHBOUR);

/// A module running whose service nobody asks is never served, lot after lot — the service
/// point says it has no work —, nor when the service of another module is.
#[test]
fn serve_is_not_called_at_rest() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_AT_REST, &P_NEIGHBOUR], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    for _ in 0..10 {
        assert_eq!(serve(&mut host, &mut ctx).served, 0);
        assert!(!host.board().pending());
    }
    NEIGHBOUR_SEEN.opener()?.request_service();
    assert_eq!(serve(&mut host, &mut ctx).served, 1);
    assert_eq!(NEIGHBOUR_SEEN.served(), 1);
    assert_eq!(AT_REST_SEEN.served(), 0);
    scheduler.stop();
    Ok(())
}

static ASKED_SEEN: ServerSeen = ServerSeen::new();
static ASKED: Server = Server {
    seen: &ASKED_SEEN,
    ask_at_prepare: false,
};
static P_ASKED: PresentModule = present("asked", &[], &ASKED);

/// A service asked through the opener is served at the next lot, once, and not again after.
#[test]
fn serve_is_called_when_asked() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_ASKED], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    ASKED_SEEN.opener()?.request_service();
    assert!(host.board().pending());
    assert_eq!(serve(&mut host, &mut ctx).served, 1);
    assert_eq!(serve(&mut host, &mut ctx).served, 0);
    assert_eq!(ASKED_SEEN.served(), 1);
    scheduler.stop();
    Ok(())
}

static COMMANDED_SEEN: ServerSeen = ServerSeen::new();
static COMMANDED: Server = Server {
    seen: &COMMANDED_SEEN,
    ask_at_prepare: false,
};
static P_COMMANDED: PresentModule = present("commanded", &[], &COMMANDED);

/// A requester of the service, shared with another thread as the state of the module in the
/// world shares it with its commands, asks twice before the lot: the module is served once;
/// once the module stopped, a request does nothing and wakes nothing.
#[test]
fn a_command_requests_its_module_service() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_COMMANDED], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    let requester = COMMANDED_SEEN.opener()?.service_requester();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            requester.request();
            requester.request();
        });
    });
    assert_eq!(serve(&mut host, &mut ctx).served, 1);
    assert_eq!(COMMANDED_SEEN.served(), 1);

    host.stop_all(&mut ctx, ChangeCause::HostStop);
    requester.request();
    assert!(!host.board().pending(), "a stopped life asked a service");
    scheduler.stop();
    Ok(())
}

static EARLY_SEEN: ServerSeen = ServerSeen::new();
static EARLY: Server = Server {
    seen: &EARLY_SEEN,
    ask_at_prepare: true,
};
static P_EARLY: PresentModule = present("early", &[], &EARLY);

/// A service asked by the preparation, before the module runs, is kept: the lot that installs
/// the module serves it in the same pass.
#[test]
fn a_request_during_preparation_is_not_lost() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_EARLY], false, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let on = Switch {
        on: true,
        cascade: false,
        dry_run: false,
        invocation: 5,
    };
    host.board().request("early", on)?;
    let mut report = serve(&mut host, &mut ctx);
    while report.installed == 0 {
        std::thread::yield_now();
        report = serve(&mut host, &mut ctx);
    }
    assert_eq!(report.served, 1, "{report:?}");
    assert_eq!(EARLY_SEEN.served(), 1);
    scheduler.stop();
    Ok(())
}

/// The clock the preparation of the timed module was given.
static TIMED_CLOCK: Mutex<Option<MonotonicClock>> = Mutex::new(None);

/// A module that keeps the clock of its preparation.
struct Timed;

impl ModuleDefinition for Timed {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        *TIMED_CLOCK.lock().unwrap_or_else(PoisonError::into_inner) = Some(context.clock());
        Ok(Box::new(Serving {
            seen: &AT_REST_SEEN,
        }))
    }
}

static TIMED: Timed = Timed;
static P_TIMED: PresentModule = present("timed", &[], &TIMED);

/// The clock a preparation keeps is the clock of the engine its inputs were given: an instant
/// read on it falls between two read on the clock of the engine around it.
#[test]
fn a_module_clock_reads_the_engine_clock() -> Outcome {
    let engine = MonotonicClock::start();
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = ModuleHost::declare(&[&P_TIMED], DIRECTORY, values(), engine)?;
    host.prepare_all(
        &scheduler.job_spawner(),
        &scheduler.task_opener(),
        &|_| true,
        &mut |_| PrepareInputs::new(Arc::clone(&commands), FactSet::default(), engine),
        &mut |_| {},
    )?;
    let kept = TIMED_CLOCK
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .ok_or("the module kept no clock")?;
    let before = engine.now();
    let read = kept.now();
    let after = engine.now();
    assert!(
        before <= read && read <= after,
        "{before:?} {read:?} {after:?}"
    );
    scheduler.stop();
    Ok(())
}

/// A module that hands out the opener of its preparation, and does nothing else.
struct Lender {
    lent: &'static Mutex<Option<ModuleOpener>>,
}

impl ModuleDefinition for Lender {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        *self.lent.lock().unwrap_or_else(PoisonError::into_inner) = Some(context.opener().clone());
        Ok(Box::new(Serving {
            seen: &AT_REST_SEEN,
        }))
    }
}

/// The opener `lent` holds.
fn lent(lent: &Mutex<Option<ModuleOpener>>) -> Outcome<ModuleOpener> {
    lent.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .ok_or_else(|| "the module lent no opener".into())
}

/// The name of every opening of the test of a revoked opener.
const REVOKED_NAME: &str = "test-revoked";

fn never(_ctx: &TaskContext<'_>, _payload: TaskPayload) {}

static NEVER: TaskKind = TaskKind {
    name: "test.opener.never",
    run: never,
};

/// A body that returns once asked to stop.
fn until_asked() -> Box<dyn FnOnce(&DedicatedContext) + Send> {
    Box::new(|context| {
        while !context.should_stop() {
            std::thread::yield_now();
        }
    })
}

static REVOKED_LENT: Mutex<Option<ModuleOpener>> = Mutex::new(None);
static REVOKED: Lender = Lender {
    lent: &REVOKED_LENT,
};
static P_REVOKED: PresentModule = present("revoked", &[], &REVOKED);

/// Once its module stopped, the opener of its life opens nothing — no lane, no thread, no
/// timer, no task — each refused as revoked, and nothing of it is listed.
#[test]
fn opener_refused_after_stop() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_REVOKED], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    let opener = lent(&REVOKED_LENT)?;
    host.stop_all(&mut ctx, ChangeCause::HostStop);

    let lane = opener.open_lane(LaneSpec {
        name: REVOKED_NAME,
        max_concurrent: NonZeroU32::MIN,
        capacity: NonZeroU32::MIN,
        band: Band::Deferred,
    });
    assert!(matches!(lane, Err(TaskError::OwnerRevoked)));
    let thread = opener.spawn_dedicated(spec(REVOKED_NAME), until_asked());
    assert!(matches!(thread, Err(TaskError::OwnerRevoked)));
    let indexed = opener.spawn_dedicated_indexed(spec(REVOKED_NAME), 1, until_asked());
    assert!(matches!(indexed, Err(TaskError::OwnerRevoked)));
    let timer = opener.arm_timer(TimerSpec {
        name: REVOKED_NAME,
        module: ModuleName("revoked"),
        kind: &NEVER,
        payload: TaskPayload([0; 4]),
        first_due: Nanos(u64::MAX),
        period: None,
        tolerance_ns: None,
    });
    assert!(matches!(timer, Err(TaskError::OwnerRevoked)));
    let fixed = opener.spawn_fixed(&NEVER, TaskPayload([0; 4]), Band::Deferred);
    assert_eq!(fixed, Err(TaskError::OwnerRevoked));

    assert!(
        !scheduler
            .thread_list()
            .iter()
            .any(|record| record.name.starts_with(REVOKED_NAME))
    );
    assert!(
        !scheduler
            .timer_list()
            .iter()
            .any(|reading| reading.name == REVOKED_NAME)
    );
    assert!(
        !scheduler
            .lane_list()
            .iter()
            .any(|reading| reading.name == REVOKED_NAME)
    );
    scheduler.stop();
    Ok(())
}

/// The name of the thread the test of the race opens.
const RACING: &str = "test-racing";

/// Where the start of the racing thread waits: it says it entered, and goes once let go.
struct Gate {
    entered: AtomicBool,
    go: AtomicBool,
}

/// A provider of threads that holds the start of the racing thread, already listed, until the
/// test lets it go: the life of its module ends meanwhile.
struct HoldingProvider {
    gate: Arc<Gate>,
}

impl ThreadProvider for HoldingProvider {
    fn spawn(
        &self,
        name: &str,
        stack_bytes: usize,
        body: Box<dyn FnOnce() + Send>,
    ) -> Result<(), TaskError> {
        if name == RACING {
            self.gate.entered.store(true, Ordering::Release);
            if !until(|| self.gate.go.load(Ordering::Acquire)) {
                return Err(TaskError::ThreadSpawnFailed {
                    reason: "the test never let the racing thread go",
                });
            }
        }
        NativeThreads.spawn(name, stack_bytes, body)
    }

    fn max_threads(&self) -> u32 {
        NativeThreads.max_threads()
    }

    fn caller_may_block(&self) -> bool {
        NativeThreads.caller_may_block()
    }
}

static RACER_LENT: Mutex<Option<ModuleOpener>> = Mutex::new(None);
static RACER: Lender = Lender { lent: &RACER_LENT };
static P_RACER: PresentModule = present("racer", &[], &RACER);

/// A thread opened, on a thread of the module, while the module stops — its life read living
/// before the opening, ended before the opening returns — is refused as revoked, asked to stop,
/// and ends.
#[test]
fn an_opening_racing_the_stop_is_closed() -> Outcome {
    let gate = Arc::new(Gate {
        entered: AtomicBool::new(false),
        go: AtomicBool::new(false),
    });
    let scheduler = scheduler_with(Box::new(HoldingProvider {
        gate: Arc::clone(&gate),
    }))?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_RACER], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    let opener = lent(&RACER_LENT)?;
    let racer = std::thread::spawn(move || {
        opener
            .spawn_dedicated(spec(RACING), until_asked())
            .map(drop)
    });
    assert!(until(|| gate.entered.load(Ordering::Acquire)));
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    gate.go.store(true, Ordering::Release);
    let opened = racer
        .join()
        .map_err(|_| "the thread that opened panicked")?;
    assert_eq!(opened, Err(TaskError::OwnerRevoked));
    assert!(until(|| !scheduler
        .thread_list()
        .iter()
        .any(|record| record.name == RACING)));
    scheduler.stop();
    Ok(())
}

/// The name of the timer the forgetful module leaves armed.
const FORGOTTEN_TIMER: &str = "test.forgotten_timer";

static FORGETFUL_LENT: Mutex<Option<ModuleOpener>> = Mutex::new(None);
static FORGETFUL: Lender = Lender {
    lent: &FORGETFUL_LENT,
};
static P_FORGETFUL: PresentModule = present("forgetful", &[], &FORGETFUL);

/// A timer the module armed and its stop forgot to disarm is disarmed by the host, and counted
/// in what the module left.
#[test]
fn a_forgotten_timer_is_disarmed_and_counted() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_FORGETFUL], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    let opener = lent(&FORGETFUL_LENT)?;
    opener.arm_timer(TimerSpec {
        name: FORGOTTEN_TIMER,
        module: ModuleName("forgetful"),
        kind: &NEVER,
        payload: TaskPayload([0; 4]),
        first_due: Nanos(u64::MAX),
        period: None,
        tolerance_ns: None,
    })?;
    let armed = |scheduler: &t3dd_tasks::Scheduler| {
        scheduler
            .timer_list()
            .iter()
            .any(|reading| reading.name == FORGOTTEN_TIMER)
    };
    assert!(armed(&scheduler));
    let left = host.stop_all(&mut ctx, ChangeCause::HostStop);
    assert_eq!(left.timers, 1, "{left:?}");
    assert!(!armed(&scheduler), "the forgotten timer is still armed");
    scheduler.stop();
    Ok(())
}

static DEAD_SEEN: ServerSeen = ServerSeen::new();
static DEAD: Server = Server {
    seen: &DEAD_SEEN,
    ask_at_prepare: false,
};
static P_DEAD: PresentModule = present("dead_request", &[], &DEAD);

/// A service asked by a life, which stops before it is served, serves nothing to the next
/// life of the module: switched on again and served lot after lot, it is never called.
#[test]
fn a_request_of_a_dead_life_serves_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_DEAD], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    DEAD_SEEN.opener()?.request_service();
    for on in [false, true] {
        let switch = Switch {
            on,
            cascade: false,
            dry_run: false,
            invocation: 13,
        };
        host.board().request("dead_request", switch)?;
        let wanted = if on {
            t3dd_module::ModuleState::On
        } else {
            t3dd_module::ModuleState::Off
        };
        assert!(until(|| {
            serve(&mut host, &mut ctx);
            host.state_of("dead_request") == Some(wanted)
        }));
    }
    for _ in 0..3 {
        serve(&mut host, &mut ctx);
    }
    assert_eq!(
        DEAD_SEEN.served(),
        0,
        "the next life was served for the one before"
    );
    scheduler.stop();
    Ok(())
}
