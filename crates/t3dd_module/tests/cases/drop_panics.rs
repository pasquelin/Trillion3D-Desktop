//! A value a module made whose drop panics, dropped by the host — a prepared value not
//! installed (the outcome of a module asked off while it prepares, a switch-on cancelled, a
//! launch that failed), an offer as its life ends, a running value whose installation is
//! refused, what a blocked life kept when its next preparation is refused —: the panic is
//! caught, counted in `module.status` and said in the journal, the host goes on, and the other
//! modules run.

use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use t3dd_base::test_support::{Lift, Outcome};

use super::common::{
    DIRECTORY, Fault, HeldPlaces, Inert, Latch, Log, Witness, ask, board_registry, closed,
    commands, install_launch, journal_lines_after, prepare_on, prepared_host, present, result,
    said_host, scheduler, serve, serve_only, serve_until, until, values, witness, world,
};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, MonotonicClock, TrackId};
use t3dd_command::Registry;
use t3dd_module::commands::HostStatus;
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleState, PrepareContext, PreparedModule,
    PresentModule, RunningModule, ServiceContext, ServiceRequester, StartOutput, StopContext,
    codes,
};

/// A value of a module whose drop counts itself, then panics.
struct Bomb {
    drops: &'static AtomicUsize,
}

impl Drop for Bomb {
    fn drop(&mut self) {
        self.drops.fetch_add(1, Ordering::Relaxed);
        panic!("the drop of the value of the module panics on purpose");
    }
}

impl PreparedModule for Bomb {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Err(EngineError::new(
            codes::STEP_FAILED,
            t3dd_base::message!("a bomb of the tests is never installed"),
        ))
    }
}

impl RunningModule for Bomb {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

/// What the host says of the drops that panicked: the count `module.status` gives, and the
/// records of the journal past `after` that say one for `module`.
fn drops_said(commands: &Registry, module: &str, after: u64) -> Outcome<(u64, usize)> {
    let status: HostStatus = result(commands, "module.status", "{}")?;
    let text = format!(
        "{}: a value the module {module} made",
        codes::DROP_PANICKED.as_str()
    );
    Ok((status.drop_panicked, journal_lines_after(after, &text)?))
}

/// A module whose preparation gives a `Bomb`; with a gate, it says it began, then waits behind
/// the latch.
struct Fused {
    gate: Option<(&'static Latch, &'static AtomicBool)>,
    drops: &'static AtomicUsize,
}

impl ModuleDefinition for Fused {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        if let Some((latch, began)) = self.gate {
            began.store(true, Ordering::Release);
            latch.pass()?;
        }
        Ok(Box::new(Bomb { drops: self.drops }))
    }
}

static LATE_GATE: Latch = Latch::new();
static LATE_BEGAN: AtomicBool = AtomicBool::new(false);
static LATE_DROPS: AtomicUsize = AtomicUsize::new(0);
static LATE: Fused = Fused {
    gate: Some((&LATE_GATE, &LATE_BEGAN)),
    drops: &LATE_DROPS,
};
static P_LATE: PresentModule = present("fused_late", &[], &LATE);

/// A module asked off while it prepares: its outcome drops the value it prepared, whose drop
/// panics; node S3 goes on, and the module is off.
#[test]
fn a_drop_that_panics_at_an_outcome_is_caught() -> Outcome {
    let scheduler = scheduler()?;
    // Dropped before the scheduler: opened as the test ends, even on a failure.
    let late_gate = LATE_GATE.held();
    let after = t3dd_journal::newest_sequence();
    let (mut host, commands) = said_host(&[&P_LATE], false, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    ask(&host, "fused_late", true, 51)?;
    serve(&mut host, &mut ctx);
    assert!(until(|| LATE_BEGAN.load(Ordering::Acquire)));
    ask(&host, "fused_late", false, 52)?;
    serve(&mut host, &mut ctx);
    drop(late_gate);
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "fused_late",
        ModuleState::Off
    ));
    assert_eq!(LATE_DROPS.load(Ordering::Relaxed), 1);
    assert_eq!(drops_said(&commands, "fused_late", after)?, (1, 1));
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static CANCELLED_DROPS: AtomicUsize = AtomicUsize::new(0);
static CANCELLED: Fused = Fused {
    gate: None,
    drops: &CANCELLED_DROPS,
};
static P_CANCELLED: PresentModule = present("fused_cancelled", &[], &CANCELLED);

/// A module prepared at the launch, asked off before its installation: its switch-on is
/// cancelled and the value it prepared dropped, whose drop panics; node S3 goes on, and the
/// module is off.
#[test]
fn a_drop_that_panics_at_a_switch_on_cancelled_is_caught() -> Outcome {
    let scheduler = scheduler()?;
    let after = t3dd_journal::newest_sequence();
    let (mut host, commands) = said_host(&[&P_CANCELLED], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    ask(&host, "fused_cancelled", false, 53)?;
    // A lot with no graphs said in force: the module stays prepared until its switch-off.
    serve_only(&mut host, &mut ctx);
    assert_eq!(
        host.board().state_of("fused_cancelled"),
        Some(ModuleState::Off)
    );
    assert_eq!(CANCELLED_DROPS.load(Ordering::Relaxed), 1);
    assert_eq!(drops_said(&commands, "fused_cancelled", after)?, (1, 1));
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static FIRST_DROPS: AtomicUsize = AtomicUsize::new(0);
static FIRST: Fused = Fused {
    gate: None,
    drops: &FIRST_DROPS,
};
static P_FIRST: PresentModule = present("fused_first", &[], &FIRST);
static FAILING_LOG: Log = Log::new();
static FAILING: Witness = Witness {
    fault: Fault::Prepare,
    ..witness("fused_failing", &FAILING_LOG)
};
static P_FAILING: PresentModule = present("fused_failing", &["fused_first"], &FAILING);

/// A launch whose second rank fails drops the value the first prepared, whose drop panics:
/// the launch says its failure, and the first module is off.
#[test]
fn a_drop_that_panics_at_a_failed_launch_is_caught() -> Outcome {
    let scheduler = scheduler()?;
    let after = t3dd_journal::newest_sequence();
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(&[&P_FIRST, &P_FAILING], DIRECTORY, values(), clock)?;
    let commands = Arc::new(board_registry(&host, DIRECTORY)?);
    host.attach_commands(Arc::clone(&commands));
    let launched = prepare_on(&mut host, true, &scheduler, &commands, clock);
    assert_eq!(
        launched.err().map(|error| error.code),
        Some(codes::STEP_FAILED)
    );
    assert_eq!(FIRST_DROPS.load(Ordering::Relaxed), 1);
    assert_eq!(host.board().state_of("fused_first"), Some(ModuleState::Off));
    assert_eq!(drops_said(&commands, "fused_first", after)?, (1, 1));
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// The offer of the module that offers a bomb.
const BOMB_OFFER: &str = "test.bomb";

/// A module that offers a `Bomb`, and runs as `Inert`.
struct Offering {
    drops: &'static AtomicUsize,
}

impl ModuleDefinition for Offering {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        super::common::declaring(|declared| {
            declared.offers(BOMB_OFFER);
        })
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        context.offer(BOMB_OFFER, Box::new(Bomb { drops: self.drops }))?;
        Ok(Box::new(Inert))
    }
}

static OFFERING_DROPS: AtomicUsize = AtomicUsize::new(0);
static OFFERING: Offering = Offering {
    drops: &OFFERING_DROPS,
};
static P_OFFERING: PresentModule = present("bomb_offering", &[], &OFFERING);
static STEADY_LOG: Log = Log::new();
static STEADY: Witness = witness("bomb_steady", &STEADY_LOG);
static P_STEADY: PresentModule = present("bomb_steady", &[], &STEADY);

/// A module stopped whose offer, which no lease holds, drops with its life: the drop of the
/// value it offered panics; node S3 goes on, and the other module runs.
#[test]
fn an_offer_whose_drop_panics_leaves_the_host_up() -> Outcome {
    let scheduler = scheduler()?;
    let after = t3dd_journal::newest_sequence();
    let (mut host, commands) = said_host(&[&P_OFFERING, &P_STEADY], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    install_launch(&mut host, &mut ctx)?;
    ask(&host, "bomb_offering", false, 81)?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "bomb_offering",
        ModuleState::Off
    ));
    assert_eq!(OFFERING_DROPS.load(Ordering::Relaxed), 1);
    assert_eq!(serve(&mut host, &mut ctx).failed, 0);
    assert_eq!(host.board().state_of("bomb_steady"), Some(ModuleState::On));
    assert_eq!(drops_said(&commands, "bomb_offering", after)?, (1, 1));
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// A capability the module withholds without declaring it.
const UNDECLARED: &str = "test_undeclared_card";

/// A module whose installation gives a `Bomb` to run; with `withholds`, while it withholds that
/// capability, which it does not declare: the installation is refused.
struct RunsBomb {
    drops: &'static AtomicUsize,
    withholds: Option<&'static str>,
}

impl ModuleDefinition for RunsBomb {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(Self {
            drops: self.drops,
            withholds: self.withholds,
        }))
    }
}

impl PreparedModule for RunsBomb {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        if let Some(capability) = self.withholds {
            output.withhold_capability(capability);
        }
        Ok(Box::new(Bomb { drops: self.drops }))
    }
}

static WITHHOLDING_DROPS: AtomicUsize = AtomicUsize::new(0);
static WITHHOLDING: RunsBomb = RunsBomb {
    drops: &WITHHOLDING_DROPS,
    withholds: Some(UNDECLARED),
};
static P_WITHHOLDING: PresentModule = present("bomb_withholding", &[], &WITHHOLDING);
static BESIDE_LOG: Log = Log::new();
static BESIDE: Witness = witness("bomb_beside", &BESIDE_LOG);
static P_BESIDE: PresentModule = present("bomb_beside", &[], &BESIDE);

/// An installation refused for a capability withheld and not declared drops the value it gave
/// to run, whose drop panics: the switch-on fails, node S3 goes on, and the other module runs.
#[test]
fn a_withheld_value_whose_drop_panics_leaves_the_host_up() -> Outcome {
    let scheduler = scheduler()?;
    let after = t3dd_journal::newest_sequence();
    let (mut host, commands) = said_host(&[&P_WITHHOLDING, &P_BESIDE], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let report = serve(&mut host, &mut ctx);
    assert_eq!((report.installed, report.failed), (1, 1), "{report:?}");
    assert_eq!(WITHHOLDING_DROPS.load(Ordering::Relaxed), 1);
    assert_eq!(
        host.board().state_of("bomb_withholding"),
        Some(ModuleState::Off)
    );
    assert_eq!(host.board().state_of("bomb_beside"), Some(ModuleState::On));
    assert_eq!(drops_said(&commands, "bomb_withholding", after)?, (1, 1));
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// A module whose preparation keeps a `Bomb` and says itself blocked, handing the test what
/// asks its service.
struct KeepsBomb {
    drops: &'static AtomicUsize,
    requester: &'static Mutex<Option<ServiceRequester>>,
}

impl ModuleDefinition for KeepsBomb {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        *self
            .requester
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(context.opener().service_requester());
        Err(context.blocked(
            "test_bomb_card",
            t3dd_base::message!("no card of the tests"),
            Some(Box::new(Bomb { drops: self.drops })),
        ))
    }
}

static KEEPS_DROPS: AtomicUsize = AtomicUsize::new(0);
static KEEPS_REQUESTER: Mutex<Option<ServiceRequester>> = Mutex::new(None);
static KEEPS: KeepsBomb = KeepsBomb {
    drops: &KEEPS_DROPS,
    requester: &KEEPS_REQUESTER,
};
static P_KEEPS: PresentModule = present("bomb_keeper", &[], &KEEPS);
static NEAR_LOG: Log = Log::new();
static NEAR: Witness = witness("bomb_near", &NEAR_LOG);
static P_NEAR: PresentModule = present("bomb_near", &[], &NEAR);

/// A blocked module asks its service while the table of the jobs of the scheduler is full: the
/// job of its next preparation is refused and dropped with what the module kept, whose drop
/// panics; node S3 goes on, the module goes off, and the other module runs.
#[test]
fn kept_inputs_dropped_at_a_refused_job_leave_the_host_up() -> Outcome {
    let scheduler = scheduler()?;
    let after = t3dd_journal::newest_sequence();
    let (mut host, commands) = said_host(&[&P_KEEPS, &P_NEAR], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    install_launch(&mut host, &mut ctx)?;
    assert!(matches!(
        host.board().state_of("bomb_keeper"),
        Some(ModuleState::Blocked { .. })
    ));
    let requester = KEEPS_REQUESTER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .ok_or("the blocked module handed no requester")?;
    // Every place of the table of the jobs held: its next preparation is refused.
    let places = HeldPlaces::default();
    let held = Lift::releasing(places.let_go());
    places.hold(&scheduler, scheduler.status().jobs.stepped_places)?;
    requester.request();
    let report = serve(&mut host, &mut ctx);
    drop(held);
    assert_eq!(report.failed, 1, "{report:?}");
    assert_eq!(KEEPS_DROPS.load(Ordering::Relaxed), 1);
    assert_eq!(host.board().state_of("bomb_keeper"), Some(ModuleState::Off));
    assert_eq!(host.board().state_of("bomb_near"), Some(ModuleState::On));
    assert_eq!(drops_said(&commands, "bomb_keeper", after)?, (1, 1));
    drop(requester);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static RUNNING_DROPS: AtomicUsize = AtomicUsize::new(0);
static RUNNING: RunsBomb = RunsBomb {
    drops: &RUNNING_DROPS,
    withholds: None,
};
static P_RUNNING: PresentModule = present("bomb_running", &[], &RUNNING);

/// A host dropped without its stop while a module runs whose value panics as it drops: the
/// panic is caught, counted and said, nothing leaves the drop of the host, and the board goes
/// with it once the registry that reads it lets it go.
#[test]
fn a_host_dropped_without_its_stop_catches_a_drop_that_panics() -> Outcome {
    let scheduler = scheduler()?;
    let after = t3dd_journal::newest_sequence();
    let (mut host, commands) = said_host(&[&P_RUNNING], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    install_launch(&mut host, &mut ctx)?;
    assert_eq!(host.board().state_of("bomb_running"), Some(ModuleState::On));
    scheduler.stop();
    let board = Arc::downgrade(&host.board());
    drop(host);
    assert_eq!(RUNNING_DROPS.load(Ordering::Relaxed), 1);
    assert_eq!(drops_said(&commands, "bomb_running", after)?, (1, 1));
    drop(commands);
    assert!(
        until(|| board.upgrade().is_none()),
        "the host kept its board"
    );
    Ok(())
}

/// A running module of the tests that notes its name in `order` as it drops.
struct Noted {
    name: &'static str,
    order: &'static Mutex<Vec<&'static str>>,
}

impl Drop for Noted {
    fn drop(&mut self) {
        self.order
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(self.name);
    }
}

impl ModuleDefinition for Noted {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(Self {
            name: self.name,
            order: self.order,
        }))
    }
}

impl PreparedModule for Noted {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for Noted {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

static DROP_ORDER: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
static NOTED_REQUIRED: Noted = Noted {
    name: "noted_required",
    order: &DROP_ORDER,
};
static NOTED_DEPENDENT: Noted = Noted {
    name: "noted_dependent",
    order: &DROP_ORDER,
};
static P_NOTED_REQUIRED: PresentModule = present("noted_required", &[], &NOTED_REQUIRED);
static P_NOTED_DEPENDENT: PresentModule =
    present("noted_dependent", &["noted_required"], &NOTED_DEPENDENT);

/// A host dropped without its stop drops the values of its modules in the reverse order of the
/// sort, as every teardown goes: a module before what it requires.
#[test]
fn a_host_dropped_without_its_stop_drops_dependents_first() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(
        &[&P_NOTED_REQUIRED, &P_NOTED_DEPENDENT],
        true,
        &scheduler,
        &commands,
    )?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "noted_dependent",
        ModuleState::On
    ));
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    assert_eq!(
        *DROP_ORDER.lock().unwrap_or_else(PoisonError::into_inner),
        ["noted_dependent", "noted_required"]
    );
    Ok(())
}

static HOST_VALUE_DROPS: AtomicUsize = AtomicUsize::new(0);

/// A value the program of the host offered, whose drop panics, goes with a host dropped without
/// its stop: the panic is caught, counted and said as the host's, and the process goes on.
#[test]
fn a_host_value_that_panics_at_its_drop_leaves_the_host_dropped_in_peace() -> Outcome {
    let commands = commands()?;
    let scheduler = super::common::scheduler()?;
    let mut host = ModuleHost::declare(
        &[&P_PLAIN_FOR_VALUE],
        DIRECTORY,
        super::common::values(),
        MonotonicClock::start(),
    )?;
    host.host_offer(
        "test.bomb",
        Box::new(Bomb {
            drops: &HOST_VALUE_DROPS,
        }),
    );
    super::common::prepare_and_attach(&mut host, false, &scheduler, &commands, commands.clock())?;
    let after = t3dd_journal::newest_sequence();
    // Dropped without its stop.
    drop(host);
    assert_eq!(HOST_VALUE_DROPS.load(Ordering::Relaxed), 1);
    let text = format!(
        "{}: a value the program of the host offered",
        codes::DROP_PANICKED.as_str()
    );
    assert_eq!(journal_lines_after(after, &text)?, 1);
    scheduler.stop();
    Ok(())
}

static PLAIN_FOR_VALUE_LOG: super::common::Log = super::common::Log::new();
static PLAIN_FOR_VALUE: super::common::Witness =
    super::common::witness("plain_for_value", &PLAIN_FOR_VALUE_LOG);
static P_PLAIN_FOR_VALUE: PresentModule =
    super::common::present("plain_for_value", &[], &PLAIN_FOR_VALUE);
