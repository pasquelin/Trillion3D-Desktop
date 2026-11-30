//! The values a module is told at its installation: the common values the registry of the
//! settings holds when it is lent, as every other notice says them, so that a set written while
//! the module prepared reaches it even when no step copied it into the world in between.

use std::sync::{Mutex, PoisonError};

use super::common::{
    Outcome, TRACK, ask, behind, commands, launch_target, prepared_host, present, scheduler,
    serve_with, settings_service, world, write_setting,
};
use super::held::HeldGate;
use super::settings::TunedSettings;
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::EngineError;
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, ModuleState, PrepareContext, PreparedModule,
    PresentModule, RunningModule, ServiceContext, StartOutput, StopContext,
};
use t3dd_reflect::Reflect;
use t3dd_settings::{
    FactSet, FieldBits, SettingRef, SettingSetDecl, SettingSetValue, SettingValue, Settings,
};

/// The width the test writes while the module prepares.
const WRITTEN_WIDTH: u64 = 12;

/// A module that declares the set of its setting `width`, whose preparation waits for its
/// gate, and that keeps every width it is told, in order.
struct HeldTuned {
    gate: &'static HeldGate,
    width: SettingRef,
    told: &'static Mutex<Vec<u64>>,
}

impl HeldTuned {
    /// The widths it was told, in order.
    fn told(&self) -> Vec<u64> {
        self.told
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl ModuleDefinition for HeldTuned {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.settings(self.width.set);
        Ok(declared)
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        self.gate.pass()?;
        Ok(Box::new(Self {
            gate: self.gate,
            width: self.width,
            told: self.told,
        }))
    }
}

impl PreparedModule for HeldTuned {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for HeldTuned {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn settings_changed(
        &mut self,
        _set: &'static SettingSetDecl,
        _changed: &FieldBits,
        values: &dyn SettingSetValue,
        _ctx: &mut ServiceContext<'_>,
    ) {
        if let Some(width) = values.read(self.width.field).as_unsigned() {
            self.told
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(width);
        }
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

static HELD_GATE: HeldGate = HeldGate::new();
static HELD_TOLD: Mutex<Vec<u64>> = Mutex::new(Vec::new());
static HELD: HeldTuned = HeldTuned {
    gate: &HELD_GATE,
    width: TunedSettings::WIDTH,
    told: &HELD_TOLD,
};
static P_HELD: PresentModule = present("tuned", &[], &HELD);

/// A set written while its module prepares, in a pass that ends before the one that installs
/// it, and with no step between the two to copy it into the world — the game paused in the
/// editor —, reaches the module at its installation: it is told the value of the registry, not
/// the older copy of its world.
#[test]
fn a_set_changed_while_its_module_prepares_reaches_it_at_install() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service =
        settings_service(&[("tuned", TunedSettings::DECL)], &[], FactSet::new(), &[])?;
    let mut world = world()?;
    world.install_settings(service.registry_mut().track_born(TRACK, None, None))?;
    let mut host = prepared_host(&[&P_HELD], false, &scheduler, &commands)?;
    let set_count = service.registry().set_count();
    let _launch = host.launch_recipe(launch_target(&world)?, set_count)?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    ask(&host, "tuned", true, 3)?;
    serve_with(&mut host, &mut ctx, &mut service);
    write_setting(
        &mut service,
        &commands,
        "tuned.width",
        SettingValue::Unsigned(WRITTEN_WIDTH),
    );
    // The pass of the change: the module still prepares, nothing is told.
    serve_with(&mut host, &mut ctx, &mut service);
    assert_eq!(host.board().state_of("tuned"), Some(ModuleState::Starting));
    HELD_GATE.open();
    // The preparation ran, its outcome given: the next pass installs it, no set changed.
    assert!(behind(&scheduler)?);
    let report = serve_with(&mut host, &mut ctx, &mut service);
    assert_eq!(report.installed, 1, "{report:?}");
    assert_eq!(report.settings_told, 0, "{report:?}");
    assert_eq!(HELD.told(), [WRITTEN_WIDTH]);
    scheduler.stop();
    Ok(())
}

/// The settings of a module of the tests whose width has a value per world.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "trackwise.settings", version = 1, default)]
#[settings(domain = "trackwise", group = none)]
pub struct TrackwiseSettings {
    /// A width, one per world.
    #[reflect(range(1..=64), unit = "count(lanes)")]
    #[setting(default = 8, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, session", writer = author, takes_effect = next_boundary)]
    pub width: u32,
}

/// The width the test gives the world of the module, of its own.
const TRACK_WIDTH: u64 = 20;
/// The common width the test writes in the pass that installs the module.
const COMMON_WIDTH: u64 = 12;

static TRACKWISE_GATE: HeldGate = HeldGate::new();
static TRACKWISE_TOLD: Mutex<Vec<u64>> = Mutex::new(Vec::new());
static TRACKWISE: HeldTuned = HeldTuned {
    gate: &TRACKWISE_GATE,
    width: TrackwiseSettings::WIDTH,
    told: &TRACKWISE_TOLD,
};
static P_TRACKWISE: PresentModule = present("trackwise", &[], &TRACKWISE);

/// A set with a value per world, whose world has a value of its own, changed in the pass that
/// installs its module: the module is told the same values at its installation and by the
/// pass, the common ones — never the value of its world, then the common one over it.
#[test]
fn a_set_per_world_is_told_the_same_at_install_and_by_the_pass() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service = settings_service(
        &[("trackwise", TrackwiseSettings::DECL)],
        &[],
        FactSet::new(),
        &[],
    )?;
    let mut world = world()?;
    world.install_settings(service.registry_mut().track_born(TRACK, None, None))?;
    write_setting(
        &mut service,
        &commands,
        "trackwise.width@0",
        SettingValue::Unsigned(TRACK_WIDTH),
    );
    let mut host = prepared_host(&[&P_TRACKWISE], false, &scheduler, &commands)?;
    let set_count = service.registry().set_count();
    let _launch = host.launch_recipe(launch_target(&world)?, set_count)?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    ask(&host, "trackwise", true, 4)?;
    serve_with(&mut host, &mut ctx, &mut service);
    TRACKWISE_GATE.open();
    assert!(behind(&scheduler)?);
    write_setting(
        &mut service,
        &commands,
        "trackwise.width",
        SettingValue::Unsigned(COMMON_WIDTH),
    );
    let report = serve_with(&mut host, &mut ctx, &mut service);
    assert_eq!(report.installed, 1, "{report:?}");
    assert_eq!(report.settings_told, 1, "{report:?}");
    assert_eq!(TRACKWISE.told(), [COMMON_WIDTH, COMMON_WIDTH]);
    scheduler.stop();
    Ok(())
}
