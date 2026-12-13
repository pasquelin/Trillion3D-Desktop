//! The priming task a module enlists at its preparation (docs/design/core.md §3.7, §3.11): kept
//! in its prepared value, then in its running state, it falls with the module.

use core::sync::atomic::{AtomicU32, Ordering};
use t3dd_base::test_support::Outcome;

use super::common::{
    closed, commands, install_launch, prepared_host, present, scheduler, switch_and_serve, until,
    world,
};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, ErrorCode, ModuleName, TrackId};
use t3dd_module::{
    ChangeCause, ModuleDeclarations, ModuleDefinition, ModuleState, PrepareContext, PreparedModule,
    PresentModule, RunningModule, ServiceContext, StartOutput, StopContext,
};
use t3dd_tasks::{
    Priming, PrimingKind, PrimingSpec, Scheduler, SchedulerConfig, TaskError, TaskPayload,
};

/// The plays of the priming task of the module of the test.
static PLAYS: AtomicU32 = AtomicU32::new(0);

fn count_play(_payload: TaskPayload) -> Result<(), ErrorCode> {
    PLAYS.fetch_add(1, Ordering::Relaxed);
    Ok(())
}

static COUNT_PLAY: PrimingKind = PrimingKind {
    name: "test.priming.module",
    run: count_play,
};

fn play_nothing(_payload: TaskPayload) -> Result<(), ErrorCode> {
    Ok(())
}

static PLAY_NOTHING: PrimingKind = PrimingKind {
    name: "test.priming.other",
    run: play_nothing,
};

/// A module that enlists its priming task at its preparation and keeps it.
struct Primer;

/// The module prepared, then running: the enlistment it keeps, held for its drop alone.
struct Keeping {
    _priming: Priming,
}

impl ModuleDefinition for Primer {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let priming = context
            .enlist_priming(&COUNT_PLAY, TaskPayload([0; 4]))
            .map_err(|_refused| {
                EngineError::new(
                    t3dd_module::codes::STEP_FAILED,
                    t3dd_base::message!("the enlistment of the preparation was refused"),
                )
            })?;
        Ok(Box::new(Keeping { _priming: priming }))
    }
}

impl PreparedModule for Keeping {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for Keeping {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    /// Nothing to give back by hand: the enlistment drops with the running state.
    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

static PRIMER: Primer = Primer;
static P_PRIMER: PresentModule = present("primer", &[], &PRIMER);

/// Enlists a task that does nothing on `scheduler`, outside any module.
fn enlist_other(scheduler: &Scheduler) -> Result<Priming, TaskError> {
    scheduler.enlist_priming(PrimingSpec {
        kind: &PLAY_NOTHING,
        payload: TaskPayload([0; 4]),
        module: ModuleName("test.other"),
    })
}

/// A preparation enlists the priming task of its module through its context; the workers play
/// it while the module runs, which holds the last free case of the table; switched off, the
/// module drops it with its running state, its `stop` doing nothing, and the case is free
/// again.
#[test]
fn a_priming_enlisted_by_the_preparation_falls_with_its_module() -> Outcome {
    let scheduler = scheduler()?;
    // Every case of the table but one taken, so that the case the module holds refuses the
    // next enlistment.
    let cases = SchedulerConfig::default().priming_max_entries;
    let taken = (1..cases)
        .map(|_| enlist_other(&scheduler))
        .collect::<Result<Vec<_>, _>>()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_PRIMER], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    install_launch(&mut host, &mut ctx)?;
    assert_eq!(host.board().state_of("primer"), Some(ModuleState::On));
    assert!(
        until(|| PLAYS.load(Ordering::Relaxed) > 0),
        "no worker played the enlistment of the preparation"
    );
    assert!(
        matches!(enlist_other(&scheduler), Err(TaskError::PrimingTableFull)),
        "the running module does not hold its enlistment"
    );

    switch_and_serve(&mut host, &mut ctx, "primer", false)?;
    assert!(
        enlist_other(&scheduler).is_ok(),
        "the enlistment outlived the module switched off"
    );

    drop(taken);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}
