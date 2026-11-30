//! A prepared value whose drop panics, dropped by the host without being installed — the
//! outcome of a module asked off while it prepares, a switch-on cancelled, a launch that
//! failed —: the panic is caught, the host goes on.

use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use super::common::{
    DIRECTORY, Fault, Latch, Log, Outcome, TRACK, Witness, ask, closed, commands, prepared_host,
    present, scheduler, serve, serve_until, until, values, witness, world,
};
use t3dd_base::{EngineError, MonotonicClock};
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleState, PrepareContext, PrepareInputs,
    PreparedModule, PresentModule, RunningModule, ServeLent, ServiceContext, StartOutput, codes,
};
use t3dd_settings::FactSet;

/// A prepared value whose drop counts itself, then panics.
struct Bomb {
    drops: &'static AtomicUsize,
}

impl Drop for Bomb {
    fn drop(&mut self) {
        self.drops.fetch_add(1, Ordering::Relaxed);
        panic!("the drop of the prepared value panics on purpose");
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

/// A module whose preparation, behind its gate when it has one, gives a `Bomb`.
struct Fused {
    gate: Option<&'static Latch>,
    began: &'static AtomicBool,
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
        self.began.store(true, Ordering::Release);
        if let Some(gate) = self.gate {
            gate.pass()?;
        }
        Ok(Box::new(Bomb { drops: self.drops }))
    }
}

static LATE_GATE: Latch = Latch::new();
static LATE_BEGAN: AtomicBool = AtomicBool::new(false);
static LATE_DROPS: AtomicUsize = AtomicUsize::new(0);
static LATE: Fused = Fused {
    gate: Some(&LATE_GATE),
    began: &LATE_BEGAN,
    drops: &LATE_DROPS,
};
static P_LATE: PresentModule = present("fused_late", &[], &LATE);

/// A module asked off while it prepares: its outcome drops the value it prepared, whose drop
/// panics; node S3 goes on, and the module is off.
#[test]
fn a_drop_that_panics_at_an_outcome_is_caught() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_LATE], false, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    ask(&host, "fused_late", true, 51)?;
    serve(&mut host, &mut ctx);
    assert!(until(|| LATE_BEGAN.load(Ordering::Acquire)));
    ask(&host, "fused_late", false, 52)?;
    serve(&mut host, &mut ctx);
    LATE_GATE.open();
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "fused_late",
        ModuleState::Off
    ));
    assert_eq!(LATE_DROPS.load(Ordering::Relaxed), 1);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static CANCELLED_BEGAN: AtomicBool = AtomicBool::new(false);
static CANCELLED_DROPS: AtomicUsize = AtomicUsize::new(0);
static CANCELLED: Fused = Fused {
    gate: None,
    began: &CANCELLED_BEGAN,
    drops: &CANCELLED_DROPS,
};
static P_CANCELLED: PresentModule = present("fused_cancelled", &[], &CANCELLED);

/// A module prepared at the launch, asked off before its installation: its switch-on is
/// cancelled and the value it prepared dropped, whose drop panics; node S3 goes on, and the
/// module is off.
#[test]
fn a_drop_that_panics_at_a_switch_on_cancelled_is_caught() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_CANCELLED], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    ask(&host, "fused_cancelled", false, 53)?;
    // A lot with no graphs said in force: the module stays prepared until its switch-off.
    host.serve(
        &mut ctx,
        ServeLent {
            settings: None,
            budget: None,
        },
    );
    assert_eq!(
        host.board().state_of("fused_cancelled"),
        Some(ModuleState::Off)
    );
    assert_eq!(CANCELLED_DROPS.load(Ordering::Relaxed), 1);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static FIRST_BEGAN: AtomicBool = AtomicBool::new(false);
static FIRST_DROPS: AtomicUsize = AtomicUsize::new(0);
static FIRST: Fused = Fused {
    gate: None,
    began: &FIRST_BEGAN,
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
    let commands = commands()?;
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(&[&P_FIRST, &P_FAILING], DIRECTORY, values(), clock)?;
    let launched = host.prepare_all(
        &scheduler.job_spawner(),
        &scheduler.task_opener(),
        &|_| true,
        &mut |_| PrepareInputs::new(Arc::clone(&commands), FactSet::default(), clock),
        &mut |_| {},
    );
    assert_eq!(
        launched.err().map(|error| error.code),
        Some(codes::STEP_FAILED)
    );
    assert_eq!(FIRST_DROPS.load(Ordering::Relaxed), 1);
    assert_eq!(host.board().state_of("fused_first"), Some(ModuleState::Off));
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}
