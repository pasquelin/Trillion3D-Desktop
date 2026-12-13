//! Two ends of a switch-on that fails after its preparation was asked: an installation whose
//! first notice of its settings panics is a failure, not an installation; a preparation the
//! scheduler refuses ends a life that keeps saying the facts of the life before it absent.

use super::common::{
    HeldPlaces, ask, closed, commands, prepared_host, present, scheduler, serve, serve_until,
    serve_with, settings_service, world,
};
use super::facts::{GIVEN, P_SILENT};
use super::settings::TunedSettings;
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::test_support::{Lift, Outcome};
use t3dd_base::{EngineError, TrackId};
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, ModuleState, PrepareContext, PreparedModule,
    PresentModule, RunningModule, ServiceContext, StartOutput, StopContext,
};
use t3dd_settings::{FactSet, FactValue, FieldBits, SettingSetDecl, SettingSetValue};

/// A module that declares the set of the tuned module, and whose notice of its settings panics.
struct Touchy;

impl ModuleDefinition for Touchy {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        super::common::declaring(|declared| {
            declared.settings(TunedSettings::DECL);
        })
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
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let report = serve_with(&mut host, &mut ctx, &mut service);
    assert_eq!((report.installed, report.failed), (0, 1), "{report:?}");
    assert_eq!(host.board().state_of("tuned"), Some(ModuleState::Off));
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// A module stopped, whose facts said absent are not gathered yet, switched on again while the
/// scheduler refuses its preparation: the life the refusal ends says them absent again, so that
/// the gathering still finds them.
#[test]
fn a_refused_preparation_keeps_the_absences_of_the_life_before() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_SILENT], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    serve(&mut host, &mut ctx);
    assert_eq!(host.board().state_of("facade"), Some(ModuleState::On));
    let mut before = FactSet::new();
    host.board().take_facts(&mut before);
    ask(&host, "facade", false, 71)?;
    assert!(serve_until(&mut host, &mut ctx, "facade", ModuleState::Off));
    ask(&host, "facade", true, 72)?;
    // Every place of the table of the jobs held: the next preparation is refused.
    let places = HeldPlaces::default();
    let held = Lift::releasing(places.let_go());
    places.hold(&scheduler, scheduler.status().jobs.stepped_places)?;
    let report = serve(&mut host, &mut ctx);
    drop(held);
    assert_eq!(report.failed, 1, "{report:?}");
    let mut gathered = FactSet::new();
    host.board().take_facts(&mut gathered);
    assert_eq!(gathered.get(GIVEN), &FactValue::Absent);
    assert_eq!(gathered.len(), 1);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}
