//! What a module opens through the handle its preparation gave it (docs/design/core.md §3.7,
//! §4): kept in its prepared value, then in its running state, it opens at node S3 as on the
//! module's own threads.

use core::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use super::common::{
    DIRECTORY, Outcome, TRACK, commands, prepared_host, present, scheduler, unbounded, values,
    world,
};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, MonotonicClock};
use t3dd_module::{
    ChangeCause, ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleOpener, PrepareContext,
    PrepareInputs, PreparedModule, PresentModule, RunningModule, ServiceContext, StartOutput,
    StopContext, Switch,
};
use t3dd_settings::FactSet;
use t3dd_tasks::{CoreOccupancy, DedicatedRole, DedicatedSpec, DedicatedThread, TaskError};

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
    host.install_all(&mut ctx)?;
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
    host.install_all(&mut ctx)?;
    for _ in 0..10 {
        assert_eq!(host.serve(&mut ctx, unbounded()).served, 0);
        assert!(!host.board().pending());
    }
    NEIGHBOUR_SEEN.opener()?.request_service();
    assert_eq!(host.serve(&mut ctx, unbounded()).served, 1);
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
    host.install_all(&mut ctx)?;
    ASKED_SEEN.opener()?.request_service();
    assert!(host.board().pending());
    assert_eq!(host.serve(&mut ctx, unbounded()).served, 1);
    assert_eq!(host.serve(&mut ctx, unbounded()).served, 0);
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
    host.install_all(&mut ctx)?;
    let requester = COMMANDED_SEEN.opener()?.service_requester();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            requester.request();
            requester.request();
        });
    });
    assert_eq!(host.serve(&mut ctx, unbounded()).served, 1);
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
    let mut report = host.serve(&mut ctx, unbounded());
    while report.installed == 0 {
        std::thread::yield_now();
        report = host.serve(&mut ctx, unbounded());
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

/// The clock a preparation keeps is the clock of the engine the host was given: an instant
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
        &mut |_| PrepareInputs::new(Arc::clone(&commands), FactSet::default()),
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
