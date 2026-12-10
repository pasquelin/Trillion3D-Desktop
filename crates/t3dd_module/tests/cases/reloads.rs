//! The targets of the modules that reload (`docs/design/core.md` amendment 52): a value of a
//! setting of a module that takes effect at the reload of one of its resources waits, the module
//! learns it (`RunningModule::settings_waiting`), makes its resource again and says it reloaded
//! (`ModuleOpener::say_reloaded`); node S3 then says it to the settings, and the value runs from
//! the lot after. A module that says nothing leaves the value waiting, as `setting.pending.list`
//! shows it.

use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::EngineError;
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, ModuleOpener, ModuleState, PrepareContext,
    PreparedModule, PresentModule, RunningModule, ServeReport, ServiceContext, StartOutput,
    StopContext,
};
use t3dd_reflect::Reflect;
use t3dd_settings::commands::SettingsService;
use t3dd_settings::test_support::{pending_rows, setting_key};
use t3dd_settings::{
    Address, FactSet, FieldIndex, ReloadTarget, SettingSetDecl, SettingValue, Settings,
};

use super::common::{
    Outcome, TRACK, ask, closed, commands, installed, launched, present, scheduler,
    serve_until_with, serve_with, settings_lot, settings_service, write_setting,
};

/// The settings of the pooled module of the tests: its lanes take effect when its pool is made
/// again.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "pooled.settings", version = 1, default)]
#[settings(domain = "pooled", group = none)]
pub struct PooledSettings {
    /// The lanes of the pool.
    #[reflect(range(1..=64), unit = "count(lanes)")]
    #[setting(default = 8, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author,
              takes_effect = reload(resource("pool"), reason = "the pool is made with its lanes"))]
    pub lanes: u32,
}

/// The name of the pooled module.
const POOLED: &str = "pooled";

/// The target of its lanes.
const POOL: ReloadTarget = ReloadTarget::Resource("pool");

/// The lanes the tests write: neither the default nor out of bounds.
const WRITTEN_LANES: u64 = 12;

/// What a pooled module was told and did, and whether it says its pool reloaded.
struct Pool {
    /// Whether the module says its pool made again as soon as it learns a value that waits.
    says: bool,
    /// The calls of `settings_waiting`.
    told: AtomicUsize,
    /// The last value told waiting, plus one; 0 for none, or for « waits no more ».
    waiting: AtomicU64,
    /// Whether the last call said the value waits no more.
    ended: AtomicBool,
    /// The opener of its last life, kept for a test that says from outside the module.
    opener: Mutex<Option<ModuleOpener>>,
}

impl Pool {
    const fn new(says: bool) -> Self {
        Self {
            says,
            told: AtomicUsize::new(0),
            waiting: AtomicU64::new(0),
            ended: AtomicBool::new(false),
            opener: Mutex::new(None),
        }
    }

    /// The last value told waiting.
    fn waiting(&self) -> Option<u64> {
        self.waiting.load(Ordering::Acquire).checked_sub(1)
    }

    /// The opener of its last life.
    fn opener(&self) -> Option<ModuleOpener> {
        self.opener
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Lets go of the opener kept, which holds the board of the host.
    fn forget_opener(&self) {
        drop(
            self.opener
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take(),
        );
    }
}

/// A module whose lanes wait for its pool, which keeps what it is told in `pool`.
struct Pooled {
    pool: &'static Pool,
}

impl ModuleDefinition for Pooled {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.settings(PooledSettings::DECL);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        *self
            .pool
            .opener
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(context.opener().clone());
        Ok(Box::new(PooledRunning {
            pool: self.pool,
            opener: context.opener().clone(),
        }))
    }
}

/// The pooled module, prepared then running: it holds its opener.
struct PooledRunning {
    pool: &'static Pool,
    opener: ModuleOpener,
}

impl PreparedModule for PooledRunning {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for PooledRunning {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn settings_waiting(
        &mut self,
        set: &'static SettingSetDecl,
        field: FieldIndex,
        waiting: Option<&SettingValue>,
        _ctx: &mut ServiceContext<'_>,
    ) {
        assert!(core::ptr::eq(set, PooledSettings::DECL));
        assert_eq!(field.index(), PooledSettings::LANES.field.index());
        self.pool.told.fetch_add(1, Ordering::AcqRel);
        let lanes = waiting.and_then(SettingValue::as_unsigned);
        self.pool
            .waiting
            .store(lanes.map_or(0, |lanes| lanes + 1), Ordering::Release);
        self.pool.ended.store(waiting.is_none(), Ordering::Release);
        // The pool made again with the lanes that wait, at once: said reloaded.
        if self.pool.says && waiting.is_some() {
            assert!(self.opener.say_reloaded(POOL));
        }
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

/// The settings service of a host of the pooled module.
fn pooled_service() -> Outcome<SettingsService> {
    settings_service(&[(POOLED, PooledSettings::DECL)], &[], FactSet::new(), &[])
}

/// The lanes that run and the lanes that would, as the registry of `service` holds them.
fn lanes(service: &SettingsService) -> (Option<u64>, Option<u64>) {
    let registry = service.registry();
    let key = setting_key(registry.decl_index(), PooledSettings::LANES.name());
    (
        registry
            .running(key, Address::Common)
            .and_then(SettingValue::as_unsigned),
        registry
            .effective(key, Address::Common)
            .and_then(SettingValue::as_unsigned),
    )
}

/// The default lanes of the set.
fn default_lanes() -> u64 {
    u64::from(PooledSettings::default().lanes)
}

static SAYING: Pool = Pool::new(true);
static SAYING_MODULE: Pooled = Pooled { pool: &SAYING };
static P_SAYING: PresentModule = present(POOLED, &[], &SAYING_MODULE);

/// The lanes written wait; the module learns them, makes its pool again and says it: node S3
/// says it to the settings at its next pass, the next node S1 makes them run — one `Reloaded`,
/// one value —, and the module is told they wait no more. Fault seen failing: node S3 that does
/// not push what the module said (the value waits for ever).
#[test]
fn a_resource_said_reloaded_makes_its_waiting_value_run() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service = pooled_service()?;
    let (mut host, mut world) = installed(&[&P_SAYING], &mut service, &scheduler, &commands)?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
        output: None,
    };
    write_setting(
        &mut service,
        &commands,
        PooledSettings::LANES.name(),
        SettingValue::Unsigned(WRITTEN_LANES),
    );
    assert_eq!(
        lanes(&service),
        (Some(default_lanes()), Some(WRITTEN_LANES)),
        "the lanes wait"
    );
    let report = serve_with(&mut host, &mut ctx, &mut service);
    assert_eq!(report.waits_told, 1, "{report:?}");
    assert_eq!(SAYING.waiting(), Some(WRITTEN_LANES));
    let mut applied = Vec::new();
    for at in 1..4 {
        applied.extend(settings_lot(&mut service, &commands, at, None));
        serve_with(&mut host, &mut ctx, &mut service);
    }
    assert_eq!(applied, [1], "one value made running, once");
    assert_eq!(lanes(&service), (Some(WRITTEN_LANES), Some(WRITTEN_LANES)));
    assert!(pending_rows(&service).is_empty());
    assert!(
        SAYING.ended.load(Ordering::Acquire),
        "the module told the lanes wait no more"
    );
    SAYING.forget_opener();
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static SILENT: Pool = Pool::new(false);
static SILENT_MODULE: Pooled = Pooled { pool: &SILENT };
static P_SILENT: PresentModule = present(POOLED, &[], &SILENT_MODULE);

/// The module learns the lanes that wait and says nothing: lots after, they still wait, the
/// lanes of the default still run, and `setting.pending.list` shows them with their resource.
/// Fault seen failing: a host that says the target of each wait reloaded itself.
#[test]
fn a_silent_module_leaves_the_value_waiting() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service = pooled_service()?;
    let (mut host, mut world) = installed(&[&P_SILENT], &mut service, &scheduler, &commands)?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
        output: None,
    };
    write_setting(
        &mut service,
        &commands,
        PooledSettings::LANES.name(),
        SettingValue::Unsigned(WRITTEN_LANES),
    );
    serve_with(&mut host, &mut ctx, &mut service);
    assert_eq!(
        SILENT.waiting(),
        Some(WRITTEN_LANES),
        "the module learned them"
    );
    let mut applied = Vec::new();
    for at in 1..6 {
        applied.extend(settings_lot(&mut service, &commands, at, None));
        serve_with(&mut host, &mut ctx, &mut service);
    }
    assert!(applied.is_empty(), "nothing said reloaded: {applied:?}");
    assert_eq!(
        lanes(&service),
        (Some(default_lanes()), Some(WRITTEN_LANES)),
        "the lanes still wait"
    );
    assert_eq!(
        pending_rows(&service),
        [(
            String::from(PooledSettings::LANES.name()),
            String::from("resource pool")
        )]
    );
    assert_eq!(host.board().state_of(POOLED), Some(ModuleState::On));
    SILENT.forget_opener();
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static KEPT: Pool = Pool::new(false);
static KEPT_MODULE: Pooled = Pooled { pool: &KEPT };
static P_KEPT: PresentModule = present(POOLED, &[], &KEPT_MODULE);

/// A module says only the targets its settings declare, and only while the life of its opener
/// lives: neither a scene, nor the host, nor a resource it does not declare; its pool, yes;
/// once switched off, nothing, and node S3 pushes nothing.
#[test]
fn a_target_not_declared_or_a_past_life_says_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service = pooled_service()?;
    let (mut host, mut world) = installed(&[&P_KEPT], &mut service, &scheduler, &commands)?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
        output: None,
    };
    let opener = KEPT.opener().ok_or("the opener of the life is kept")?;
    assert!(!opener.say_reloaded(ReloadTarget::Scene));
    assert!(!opener.say_reloaded(ReloadTarget::Host));
    assert!(!opener.say_reloaded(ReloadTarget::Resource("another")));
    assert!(
        !opener.say_reloaded(ReloadTarget::Module),
        "no setting waits for the module"
    );
    assert!(opener.say_reloaded(POOL));
    let report = serve_with(&mut host, &mut ctx, &mut service);
    assert_eq!(report.reloads_said, 1, "{report:?}");
    ask(&host, POOLED, false, 1)?;
    assert!(serve_until_with(
        &mut host,
        &mut ctx,
        &mut service,
        POOLED,
        ModuleState::Off
    ));
    assert!(!opener.say_reloaded(POOL), "the life of the opener ended");
    let report = serve_with(&mut host, &mut ctx, &mut service);
    assert_eq!(report.reloads_said, 0, "{report:?}");
    drop(opener);
    KEPT.forget_opener();
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static LATE: Pool = Pool::new(false);
static LATE_MODULE: Pooled = Pooled { pool: &LATE };
static P_LATE: PresentModule = present(POOLED, &[], &LATE_MODULE);

/// The lanes written while the module is off wait; switched on, the module learns them at its
/// installation, after its settings, so that it makes its pool with them. Fault seen failing:
/// an installation that tells only the values that run.
#[test]
fn a_module_switched_on_learns_the_values_that_wait() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service = pooled_service()?;
    let (mut host, mut world) = launched(&[&P_LATE], false, &mut service, &scheduler, &commands)?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
        output: None,
    };
    write_setting(
        &mut service,
        &commands,
        PooledSettings::LANES.name(),
        SettingValue::Unsigned(WRITTEN_LANES),
    );
    serve_with(&mut host, &mut ctx, &mut service);
    assert_eq!(LATE.told.load(Ordering::Acquire), 0, "off, told nothing");
    // A lot later, the waits of the lot of the write are released: only the registry holds it.
    settings_lot(&mut service, &commands, 1, None);
    ask(&host, POOLED, true, 1)?;
    assert!(serve_until_with(
        &mut host,
        &mut ctx,
        &mut service,
        POOLED,
        ModuleState::On
    ));
    assert_eq!(LATE.waiting(), Some(WRITTEN_LANES));
    assert_eq!(
        lanes(&service),
        (Some(default_lanes()), Some(WRITTEN_LANES))
    );
    LATE.forget_opener();
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static COUNTED: Pool = Pool::new(true);
static COUNTED_MODULE: Pooled = Pooled { pool: &COUNTED };
static P_COUNTED: PresentModule = present(POOLED, &[], &COUNTED_MODULE);

/// Fixed (structure): the reloads the test of the allocations plays, each lanes written, told,
/// said and made running; the first warms what the settings service keeps.
const COUNTED_RELOADS: u64 = 4;

/// In the steady state, the pass that tells a wait — where the module says its pool reloaded —
/// allocates nothing, nor the pass that pushes what it said, nor a word said from outside the
/// module.
#[test]
fn saying_and_telling_a_reload_allocates_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service = pooled_service()?;
    let (mut host, mut world) = installed(&[&P_COUNTED], &mut service, &scheduler, &commands)?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
        output: None,
    };
    let opener = COUNTED.opener().ok_or("the opener of the life is kept")?;
    let mut at = 0;
    for round in 0..COUNTED_RELOADS {
        write_setting(
            &mut service,
            &commands,
            PooledSettings::LANES.name(),
            SettingValue::Unsigned(WRITTEN_LANES + round),
        );
        let mut told = ServeReport::default();
        let telling = allocation_counter::measure(|| {
            told = serve_with(&mut host, &mut ctx, &mut service);
        });
        assert_eq!(told.waits_told, 1, "{round}: {told:?}");
        at += 1;
        settings_lot(&mut service, &commands, at, None);
        let mut pushed = ServeReport::default();
        let pushing = allocation_counter::measure(|| {
            pushed = serve_with(&mut host, &mut ctx, &mut service);
        });
        assert_eq!(pushed.reloads_said, 1, "{round}: {pushed:?}");
        at += 1;
        assert_eq!(settings_lot(&mut service, &commands, at, None), [1]);
        serve_with(&mut host, &mut ctx, &mut service);
        if round > 0 {
            assert_eq!(telling.count_total, 0, "{round}: {telling:?}");
            assert_eq!(pushing.count_total, 0, "{round}: {pushing:?}");
        }
    }
    let mut said = false;
    let saying = allocation_counter::measure(|| said = opener.say_reloaded(POOL));
    assert!(said);
    assert_eq!(saying.count_total, 0, "{saying:?}");
    drop(opener);
    COUNTED.forget_opener();
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}
