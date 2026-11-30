//! Two ends of a switch-on that fails after its preparation was asked: an installation whose
//! first notice of its settings panics is a failure, not an installation; a preparation the
//! scheduler refuses ends a life that keeps saying the facts of the life before it absent.

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::common::{
    Inert, Outcome, TRACK, ask, commands, prepared_host, present, scheduler, serve, serve_until,
    serve_with, settings_service, until, world,
};
use super::settings::TunedSettings;
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::EngineError;
use t3dd_command::{JobPriority, JobStep};
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, ModuleState, PrepareContext, PreparedModule,
    PresentModule, RunningModule, ServiceContext, StartOutput, StopContext,
};
use t3dd_settings::{FactSet, FactValue, FieldBits, SettingSetDecl, SettingSetValue};
use t3dd_tasks::{JobTraits, SteppedJob, TaskContext};

/// A module that declares the set of the tuned module, and whose notice of its settings panics.
struct Touchy;

impl ModuleDefinition for Touchy {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.settings(TunedSettings::DECL);
        Ok(declared)
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(Self))
    }
}

impl PreparedModule for Touchy {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for Touchy {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn settings_changed(
        &mut self,
        _set: &'static SettingSetDecl,
        _changed: &FieldBits,
        _values: &dyn SettingSetValue,
        _ctx: &mut ServiceContext<'_>,
    ) {
        panic!("the notice of the settings panics on purpose");
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

static TOUCHY: Touchy = Touchy;
static P_TOUCHY: PresentModule = present("tuned", &[], &TOUCHY);

/// An installation whose first notice of its settings panics is counted failed, not installed:
/// the module is off.
#[test]
fn an_installation_whose_first_notice_panics_is_a_failure() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service =
        settings_service(&[("tuned", TunedSettings::DECL)], &[], FactSet::new(), &[])?;
    let mut host = prepared_host(&[&P_TOUCHY], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let report = serve_with(&mut host, &mut ctx, &mut service);
    assert_eq!((report.installed, report.failed), (0, 1), "{report:?}");
    assert_eq!(host.board().state_of("tuned"), Some(ModuleState::Off));
    scheduler.stop();
    Ok(())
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

/// The fact the module of the test gives, one the engine knows.
const GIVEN: &str = "os";

/// A module that gives `GIVEN`, without publishing it.
struct Giver;

impl ModuleDefinition for Giver {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.fact(GIVEN);
        Ok(declared)
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(Inert))
    }
}

static GIVER: Giver = Giver;
/// Named as the provider of `os` among the facts the engine knows.
static P_GIVER: PresentModule = present("facade", &[], &GIVER);

/// A module stopped, whose facts said absent are not gathered yet, switched on again while the
/// scheduler refuses its preparation: the life the refusal ends says them absent again, so that
/// the gathering still finds them.
#[test]
fn a_refused_preparation_keeps_the_absences_of_the_life_before() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_GIVER], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    serve(&mut host, &mut ctx);
    assert_eq!(host.board().state_of("facade"), Some(ModuleState::On));
    let mut before = FactSet::new();
    host.board().take_facts(&mut before);
    ask(&host, "facade", false, 71)?;
    assert!(serve_until(&mut host, &mut ctx, "facade", ModuleState::Off));
    // Every place of the table of the jobs held: the next preparation is refused.
    let go = Arc::new(AtomicBool::new(false));
    let spawner = scheduler.job_spawner();
    let traits = JobTraits {
        priority: JobPriority::Normal,
        blocking: true,
    };
    for _ in 0..scheduler.status().jobs.stepped_places {
        spawner.spawn_job(
            Box::new(Holder {
                go: Arc::clone(&go),
            }),
            traits,
        )?;
    }
    ask(&host, "facade", true, 72)?;
    let report = serve(&mut host, &mut ctx);
    go.store(true, Ordering::Release);
    assert_eq!(report.failed, 1, "{report:?}");
    let mut gathered = FactSet::new();
    host.board().take_facts(&mut gathered);
    assert_eq!(gathered.get(GIVEN), &FactValue::Absent);
    assert_eq!(gathered.len(), 1);
    scheduler.stop();
    Ok(())
}
