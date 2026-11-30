//! The values a module is told at its installation: those the registry of the settings holds
//! when it is lent, so that a set written while the module prepared reaches it even when no
//! step copied it into the world in between.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use super::common::{
    Outcome, TRACK, ask, behind, commands, launch_target, prepared_host, present, scheduler,
    serve_with, settings_service, until, world, write_setting,
};
use super::settings::TunedSettings;
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::EngineError;
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, ModuleState, PrepareContext, PreparedModule,
    PresentModule, RunningModule, ServiceContext, StartOutput, StopContext,
};
use t3dd_settings::{FactSet, FieldBits, SettingSetDecl, SettingSetValue, SettingValue};

/// The width the test writes while the module prepares.
const WRITTEN_WIDTH: u64 = 12;

/// A module that declares the set of the tuned module, whose preparation waits for its gate,
/// and that keeps the last width it is told.
struct HeldTuned {
    open: &'static AtomicBool,
    width: &'static AtomicU64,
}

impl ModuleDefinition for HeldTuned {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.settings(TunedSettings::DECL);
        Ok(declared)
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        // Bounded: a test that fails before it opens the gate ends, its worker freed.
        if !until(|| self.open.load(Ordering::Acquire)) {
            t3dd_base::error_code!(SHUT = "witness.gate_shut");
            return Err(EngineError::new(
                SHUT,
                t3dd_base::message!("the gate of the test never opened"),
            ));
        }
        Ok(Box::new(Self {
            open: self.open,
            width: self.width,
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
        if let Some(width) = values.read(TunedSettings::WIDTH.field).as_unsigned() {
            self.width.store(width, Ordering::Relaxed);
        }
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

static HELD_OPEN: AtomicBool = AtomicBool::new(false);
static HELD_WIDTH: AtomicU64 = AtomicU64::new(0);
static HELD: HeldTuned = HeldTuned {
    open: &HELD_OPEN,
    width: &HELD_WIDTH,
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
    HELD_OPEN.store(true, Ordering::Release);
    // The preparation ran, its outcome given: the next pass installs it, no set changed.
    assert!(behind(&scheduler)?);
    let report = serve_with(&mut host, &mut ctx, &mut service);
    assert_eq!(report.installed, 1, "{report:?}");
    assert_eq!(report.settings_told, 0, "{report:?}");
    assert_eq!(HELD_WIDTH.load(Ordering::Relaxed), WRITTEN_WIDTH);
    scheduler.stop();
    Ok(())
}
