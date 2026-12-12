//! The values a module is told at its installation: the common values the registry of the
//! settings holds when it is lent, as every other notice says them, so that a set written while
//! the module prepared reaches it even when no step copied it into the world in between, and
//! that the notice of the pass that installs it never says other values over them.

use core::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use t3dd_base::test_support::Outcome;

use super::common::{
    Latch, ask, behind, closed, commands, launched, present, scheduler, serve_with,
    settings_service, write_setting,
};
use super::settings::{TunedSettings, WRITTEN_WIDTH};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, TrackId};
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, ModuleHost, PrepareContext, PreparedModule,
    PresentModule, RunningModule, ServeReport, ServiceContext, StartOutput, StopContext,
};
use t3dd_reflect::Reflect;
use t3dd_settings::{
    FactSet, FieldBits, SettingRef, SettingSetDecl, SettingSetValue, SettingValue, Settings,
};

/// A module that declares the set of its setting `width`, whose preparation waits for its
/// latch, and that keeps every width it is told, in order.
#[derive(Clone, Copy)]
struct HeldWidth {
    latch: &'static Latch,
    width: SettingRef,
    told: &'static Mutex<Vec<u64>>,
}

impl HeldWidth {
    /// The widths it was told, in order.
    fn told(&self) -> Vec<u64> {
        self.told
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl ModuleDefinition for HeldWidth {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        super::common::declaring(|declared| {
            declared.settings(self.width.set);
        })
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        self.latch.pass()?;
        Ok(Box::new(*self))
    }
}

impl PreparedModule for HeldWidth {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for HeldWidth {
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

static HELD_LATCH: Latch = Latch::new();
static HELD_TOLD: Mutex<Vec<u64>> = Mutex::new(Vec::new());
static HELD: HeldWidth = HeldWidth {
    latch: &HELD_LATCH,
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
    // Dropped before the scheduler: opened as the test ends, even on a failure.
    let held_latch = HELD_LATCH.held();
    let commands = commands()?;
    let mut service =
        settings_service(&[("tuned", TunedSettings::DECL)], &[], FactSet::new(), &[])?;
    let (mut host, mut world) = launched(&[&P_HELD], false, &mut service, &scheduler, &commands)?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    ask(&host, "tuned", true, 3)?;
    serve_with(&mut host, &mut ctx, &mut service);
    write_setting(
        &mut service,
        &commands,
        "tuned.width",
        SettingValue::Unsigned(WRITTEN_WIDTH),
    );
    // The pass of the change: the module still prepares, nothing is installed nor told.
    let report = serve_with(&mut host, &mut ctx, &mut service);
    assert_eq!(
        (report.installed, report.settings_told),
        (0, 0),
        "{report:?}"
    );
    held_latch.open();
    // The preparation ran, its outcome given: the next pass installs it, no set changed.
    assert!(behind(&scheduler)?);
    let report = serve_with(&mut host, &mut ctx, &mut service);
    assert_eq!(report.installed, 1, "{report:?}");
    assert_eq!(report.settings_told, 0, "{report:?}");
    assert_eq!(HELD.told(), [WRITTEN_WIDTH]);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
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
const COMMON_WIDTH: u64 = WRITTEN_WIDTH;

static TRACKWISE_LATCH: Latch = Latch::new();
static TRACKWISE_TOLD: Mutex<Vec<u64>> = Mutex::new(Vec::new());
static TRACKWISE: HeldWidth = HeldWidth {
    latch: &TRACKWISE_LATCH,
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
    // Dropped before the scheduler: opened as the test ends, even on a failure.
    let trackwise_latch = TRACKWISE_LATCH.held();
    let commands = commands()?;
    let mut service = settings_service(
        &[("trackwise", TrackwiseSettings::DECL)],
        &[],
        FactSet::new(),
        &[],
    )?;
    let (mut host, mut world) =
        launched(&[&P_TRACKWISE], false, &mut service, &scheduler, &commands)?;
    write_setting(
        &mut service,
        &commands,
        "trackwise.width@0",
        SettingValue::Unsigned(TRACK_WIDTH),
    );
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    ask(&host, "trackwise", true, 4)?;
    serve_with(&mut host, &mut ctx, &mut service);
    trackwise_latch.open();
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
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// A module that declares the set of its setting `width`, counts the sets it is told, and
/// allocates nothing once prepared.
struct QuietTuned {
    told: &'static AtomicUsize,
}

impl ModuleDefinition for QuietTuned {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        super::common::declaring(|declared| {
            declared.settings(TunedSettings::DECL);
        })
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(QuietTuned { told: self.told }))
    }
}

impl PreparedModule for QuietTuned {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for QuietTuned {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn settings_changed(
        &mut self,
        _set: &'static SettingSetDecl,
        _changed: &FieldBits,
        _values: &dyn SettingSetValue,
        _ctx: &mut ServiceContext<'_>,
    ) {
        self.told.fetch_add(1, Ordering::Relaxed);
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

static QUIET_TOLD: AtomicUsize = AtomicUsize::new(0);
static QUIET: QuietTuned = QuietTuned { told: &QUIET_TOLD };
static P_QUIET: PresentModule = present("tuned", &[], &QUIET);

/// The pass that installs a module that declares a set of settings tells it the set whole and
/// allocates nothing: the fields it marks were made once, when the host declared the module.
/// Measured on the second installation, once a first has warmed what the pass fills.
#[test]
fn installing_a_module_allocates_no_field_bits() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service =
        settings_service(&[("tuned", TunedSettings::DECL)], &[], FactSet::new(), &[])?;
    let (mut host, mut world) = launched(&[&P_QUIET], false, &mut service, &scheduler, &commands)?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let mut invocation = 31;
    let mut install = |host: &mut ModuleHost, ctx: &mut ServiceContext<'_>| -> Outcome<u64> {
        ask(host, "tuned", true, invocation)?;
        serve_with(host, ctx, &mut service);
        assert!(behind(&scheduler)?);
        let mut report = ServeReport::default();
        let counted = allocation_counter::measure(|| {
            report = serve_with(host, ctx, &mut service);
        });
        assert_eq!(report.installed, 1, "{report:?}");
        ask(host, "tuned", false, invocation + 1)?;
        assert_eq!(serve_with(host, ctx, &mut service).stopped, 1);
        invocation += 2;
        Ok(counted.count_total)
    };
    install(&mut host, &mut ctx)?;
    assert_eq!(install(&mut host, &mut ctx)?, 0);
    assert_eq!(
        QUIET_TOLD.load(Ordering::Relaxed),
        2,
        "the set is told at each installation"
    );
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}
