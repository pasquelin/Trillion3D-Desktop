//! What the host does with the settings and the families of the modules: a module installed is
//! told of each of its sets once, every field marked, with the values its world reads; the
//! families of the modules and the budget each module gives its family by default.

use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use super::common::{
    DIRECTORY, Outcome, TRACK, ask, behind, commands, install_launch, launch_target, prepared_host,
    present, scheduler, serve_with, settings_service, values, world, write_setting,
};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, HostKind, HostProfile, ModuleName, MonotonicClock, NameKey};
use t3dd_frame::family::{FamilyCadence, SystemFamily};
use t3dd_module::{
    InitialChoice, ModuleDeclarations, ModuleDefinition, ModuleHost, PrepareContext,
    PreparedModule, PresentModule, RunningModule, ServeReport, ServiceContext, StartOutput,
    StopContext,
};
use t3dd_reflect::Reflect;
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{
    DeclaredKey, FactSet, FieldBits, SettingSetDecl, SettingSetValue, SettingValue, Settings,
    SettingsBuilder,
};

/// The settings of the tuned module of the tests.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "tuned.settings", version = 1, default)]
#[settings(domain = "tuned", group = none)]
pub struct TunedSettings {
    /// A width.
    #[reflect(range(1..=64), unit = "count(lanes)")]
    #[setting(default = 8, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author, takes_effect = next_boundary)]
    pub width: u32,
    /// A switch.
    #[setting(default = true, machine = none, origin = "reasoning: a test", sources = "project",
              writer = author, takes_effect = next_boundary)]
    pub lit: bool,
}

/// Setting default (frame.family.tuned_family.budget_permille): the family of the tests.
pub const TUNED_FAMILY_BUDGET: u32 = 40;

/// What the tuned module was told, set by set: the name of the set, the fields marked and the
/// width read in the values.
static TOLD: Mutex<Vec<(&'static str, usize, Option<u64>)>> = Mutex::new(Vec::new());

/// `name` as a key of the tests: a refusal is an error of the engine.
fn test_key(name: &str) -> Result<NameKey, EngineError> {
    NameKey::new(name).map_err(|error| {
        EngineError::new(
            t3dd_base::HasErrorCode::code(&error),
            t3dd_base::message!("a key of the tests"),
        )
    })
}

/// A module that declares a set of settings and a family, and keeps what it is told.
struct Tuned;

impl ModuleDefinition for Tuned {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.settings(TunedSettings::DECL);
        declared.family(SystemFamily {
            name: test_key("tuned_family")?,
            cadence: FamilyCadence::EveryStep,
            default_budget: t3dd_settings::key_default!(ModuleName("tuned"), TUNED_FAMILY_BUDGET),
            passes: None,
        });
        Ok(declared)
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(Tuned))
    }
}

impl PreparedModule for Tuned {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for Tuned {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn settings_changed(
        &mut self,
        set: &'static SettingSetDecl,
        changed: &FieldBits,
        values: &dyn SettingSetValue,
        _ctx: &mut ServiceContext<'_>,
    ) {
        TOLD.lock().unwrap_or_else(PoisonError::into_inner).push((
            set.type_name,
            changed.iter().count(),
            values.read(TunedSettings::WIDTH.field).as_unsigned(),
        ));
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

static TUNED: Tuned = Tuned;
static P_TUNED: PresentModule = present("tuned", &[], &TUNED);

/// A module installed is told of its set once, every field marked, from the copy its world
/// reads.
#[test]
fn installed_module_told_of_its_settings_with_every_field() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    builder.add_set(ModuleName("tuned"), TunedSettings::DECL)?;
    let (mut registry, _) = builder.freeze()?;
    let mut world = world()?;
    world.install_settings(registry.track_born(TRACK, None, None))?;
    let mut host = prepared_host(&[&P_TUNED], true, &scheduler, &commands)?;
    install_launch(
        &mut host,
        &mut ServiceContext {
            track: TRACK,
            world: &mut world,
        },
    )?;
    let told = TOLD.lock().unwrap_or_else(PoisonError::into_inner).clone();
    // The width its world reads: the default of the declaration.
    assert_eq!(
        told,
        [(
            "tuned.settings",
            TunedSettings::DECL.settings.len(),
            Some(8)
        )]
    );
    scheduler.stop();
    Ok(())
}

/// What one counted module of the tests was told, kept in place.
struct Counts {
    /// Its calls of `settings_changed`.
    told: AtomicUsize,
    /// The last width it read.
    width: AtomicU64,
}

impl Counts {
    const fn new() -> Self {
        Self {
            told: AtomicUsize::new(0),
            width: AtomicU64::new(0),
        }
    }

    fn told(&self) -> usize {
        self.told.load(Ordering::Relaxed)
    }
}

/// A module that declares the set of the tuned module and counts what it is told, in place:
/// telling it allocates nothing.
struct Counted {
    counts: &'static Counts,
}

impl ModuleDefinition for Counted {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.settings(TunedSettings::DECL);
        Ok(declared)
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(Counted {
            counts: self.counts,
        }))
    }
}

impl PreparedModule for Counted {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for Counted {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn settings_changed(
        &mut self,
        _set: &'static SettingSetDecl,
        _changed: &FieldBits,
        values: &dyn SettingSetValue,
        _ctx: &mut ServiceContext<'_>,
    ) {
        self.counts.told.fetch_add(1, Ordering::Relaxed);
        if let Some(width) = values.read(TunedSettings::WIDTH.field).as_unsigned() {
            self.counts.width.store(width, Ordering::Relaxed);
        }
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

/// A host of `present` and the world that reads the sets of `service`: the recipe of the launch
/// taken with those sets, every module installed with the service lent.
pub fn installed(
    present: &[&'static PresentModule],
    service: &mut SettingsService,
    scheduler: &t3dd_tasks::Scheduler,
    commands: &std::sync::Arc<t3dd_command::Registry>,
) -> Outcome<(ModuleHost, t3dd_ecs::World)> {
    let mut world = world()?;
    world.install_settings(service.registry_mut().track_born(TRACK, None, None))?;
    let mut host = prepared_host(present, true, scheduler, commands)?;
    let set_count = service.registry().set_count();
    let _launch = host.launch_recipe(launch_target(&world)?, set_count)?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let report = serve_with(&mut host, &mut ctx, service);
    if report.installed != u32::try_from(present.len())? {
        return Err(format!("the launch is not installed: {report:?}").into());
    }
    Ok((host, world))
}

/// The settings service of the counted module, the world that reads its set, and its host
/// installed with the recipe of the launch, lent the service.
fn counted_host(
    present: &'static PresentModule,
    scheduler: &t3dd_tasks::Scheduler,
    commands: &std::sync::Arc<t3dd_command::Registry>,
) -> Outcome<(ModuleHost, SettingsService, t3dd_ecs::World)> {
    let mut service =
        settings_service(&[("tuned", TunedSettings::DECL)], &[], FactSet::new(), &[])?;
    let (host, world) = installed(&[present], &mut service, scheduler, commands)?;
    Ok((host, service, world))
}

static FIRST_COUNTS: Counts = Counts::new();
static FIRST_COUNTED: Counted = Counted {
    counts: &FIRST_COUNTS,
};
static P_FIRST_COUNTED: PresentModule = present("tuned", &[], &FIRST_COUNTED);

/// The width the test of the first change writes.
const WRITTEN_WIDTH: u64 = 12;

/// The first set a pass changes reaches its module, and the lot that tells it allocates
/// nothing: the room of the ranks was reserved at the recipe of the launch.
#[test]
fn a_first_set_change_allocates_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let (mut host, mut service, mut world) = counted_host(&P_FIRST_COUNTED, &scheduler, &commands)?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let at_install = FIRST_COUNTS.told();
    write_setting(
        &mut service,
        &commands,
        "tuned.width",
        SettingValue::Unsigned(WRITTEN_WIDTH),
    );
    let mut report = ServeReport::default();
    let counted = allocation_counter::measure(|| {
        report = serve_with(&mut host, &mut ctx, &mut service);
    });
    assert_eq!(report.settings_told, 1, "{report:?}");
    assert_eq!(FIRST_COUNTS.told(), at_install + 1);
    assert_eq!(counted.count_total, 0, "{counted:?}");
    scheduler.stop();
    Ok(())
}

static INSTALLING_COUNTS: Counts = Counts::new();
static INSTALLING_COUNTED: Counted = Counted {
    counts: &INSTALLING_COUNTS,
};
static P_INSTALLING_COUNTED: PresentModule = present("tuned", &[], &INSTALLING_COUNTED);

/// A set changed in the pass that installs its module reaches it with the value written: the
/// installation tells the copy its world reads, every field marked, and the same pass the value
/// the registry holds now, which the copy of the world may not hold yet.
#[test]
fn a_set_changed_in_the_installing_pass_reaches_its_module() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service =
        settings_service(&[("tuned", TunedSettings::DECL)], &[], FactSet::new(), &[])?;
    let mut world = world()?;
    world.install_settings(service.registry_mut().track_born(TRACK, None, None))?;
    let mut host = prepared_host(&[&P_INSTALLING_COUNTED], false, &scheduler, &commands)?;
    let set_count = service.registry().set_count();
    let _launch = host.launch_recipe(launch_target(&world)?, set_count)?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    ask(&host, "tuned", true, 3)?;
    serve_with(&mut host, &mut ctx, &mut service);
    // The preparation ran, its outcome given: the next pass installs it.
    assert!(behind(&scheduler)?);
    write_setting(
        &mut service,
        &commands,
        "tuned.width",
        SettingValue::Unsigned(WRITTEN_WIDTH),
    );
    let report = serve_with(&mut host, &mut ctx, &mut service);
    assert_eq!(report.installed, 1, "{report:?}");
    assert_eq!(INSTALLING_COUNTS.told(), 2);
    assert_eq!(
        INSTALLING_COUNTS.width.load(Ordering::Relaxed),
        WRITTEN_WIDTH
    );
    scheduler.stop();
    Ok(())
}

static MANY_COUNTS: Counts = Counts::new();
static MANY_COUNTED: Counted = Counted {
    counts: &MANY_COUNTS,
};
static P_MANY_COUNTED: PresentModule = present("tuned", &[], &MANY_COUNTED);

/// Fixed (structure): the changes the test of the steady changes makes, each a pass, each a
/// width the setting admits.
const STEADY_CHANGES: u64 = 64;

/// Each change of a set reaches its module with the value written, once per pass, and no
/// lot that tells it allocates.
#[test]
fn set_change_reaches_its_module_without_allocation() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let (mut host, mut service, mut world) = counted_host(&P_MANY_COUNTED, &scheduler, &commands)?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let mut allocations = 0;
    for width in 1..=STEADY_CHANGES {
        let before = MANY_COUNTS.told();
        write_setting(
            &mut service,
            &commands,
            "tuned.width",
            SettingValue::Unsigned(width),
        );
        let mut report = ServeReport::default();
        allocations += allocation_counter::measure(|| {
            report = serve_with(&mut host, &mut ctx, &mut service);
        })
        .count_total;
        assert_eq!(report.settings_told, 1, "{width}: {report:?}");
        assert_eq!(MANY_COUNTS.told(), before + 1);
        assert_eq!(MANY_COUNTS.width.load(Ordering::Relaxed), width);
    }
    assert_eq!(allocations, 0);
    scheduler.stop();
    Ok(())
}

/// The families of the modules present are declared for the template of the step, and each
/// key of `frame.family.*.budget_permille` carries the budget its module gives by default.
#[test]
fn families_and_their_budget_keys_come_from_the_modules() -> Outcome {
    let host = ModuleHost::declare(&[&P_TUNED], DIRECTORY, values(), MonotonicClock::start())?;
    let declared = host
        .declarations()
        .flat_map(|(_, declarations)| declarations.families())
        .any(|family| family.name.as_str() == "tuned_family");
    assert!(
        declared,
        "the family of the module is declared for the recipe"
    );
    let keys = host.family_budget_keys();
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].key.as_str(), "tuned_family");
    let default = keys[0]
        .default
        .as_ref()
        .ok_or("the key carries its default")?;
    assert_eq!(default.module, ModuleName("tuned"));
    assert_eq!(
        default.value.as_unsigned(),
        Some(u64::from(TUNED_FAMILY_BUDGET))
    );
    assert_eq!(default.text, "TUNED_FAMILY_BUDGET");
    Ok(())
}

/// The codes of the keyed module of the tests.
mod keyed_codes {
    t3dd_base::error_code!(
        /// A code of the tests.
        pub KEYED_FAILED = "keyed.failed"
    );
    /// Every code of the keyed module of the tests.
    pub static ALL: &[&t3dd_base::ErrorCode] = &[&KEYED_FAILED];
}

/// A module that declares its error codes, and a set of keys under `keys`.
struct Keyed {
    keys: bool,
}

impl ModuleDefinition for Keyed {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let key = |name: &str| test_key(name).map(DeclaredKey::plain);
        let mut declared = ModuleDeclarations::new();
        if self.keys {
            declared.setting_keys("keyed_lanes", vec![key("near")?, key("far")?]);
            declared.resources(&KEYED_RESOURCES);
        }
        declared.error_codes(keyed_codes::ALL);
        Ok(declared)
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Err(EngineError::new(
            keyed_codes::KEYED_FAILED,
            t3dd_base::message!("never prepared"),
        ))
    }
}

/// The resources the keyed module declares, which its commands would read.
static KEYED_RESOURCES: t3dd_ecs::ResourceSet = t3dd_ecs::ResourceSet {
    module: "keyed",
    resources: &[],
    events: &[],
};

static KEYED: Keyed = Keyed { keys: true };
static CODED: Keyed = Keyed { keys: false };
static P_KEYED: PresentModule = present("keyed", &[], &KEYED);
static P_KEYED_TOO: PresentModule = present("k2", &[], &KEYED);
static P_CODED: PresentModule = present("c1", &[], &CODED);
static P_CODED_TOO: PresentModule = present("c2", &[], &CODED);

/// The keys a module declares come out of the host in order and reach the registry of the
/// settings: declared there again differently, the freeze refuses them.
#[test]
fn module_setting_keys_reach_the_builder() -> Outcome {
    let host = ModuleHost::declare(&[&P_KEYED], DIRECTORY, values(), MonotonicClock::start())?;
    let sets: Vec<_> = host
        .declarations()
        .flat_map(|(_, declared)| declared.keyed_sets().to_vec())
        .collect();
    let [set] = &sets[..] else {
        return Err(format!("one set of keys: {sets:?}").into());
    };
    assert_eq!(set.name, "keyed_lanes");
    let names: Vec<&str> = set.keys.iter().map(|key| key.key.as_str()).collect();
    assert_eq!(names, ["near", "far"]);
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    builder.declare_keys(set.name, &set.keys);
    builder.freeze()?;
    let mut differently = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    differently.declare_keys(set.name, &set.keys);
    differently.declare_keys(set.name, &set.keys[..1]);
    assert!(differently.freeze().is_err());
    Ok(())
}

/// The sets of resources a module declares reach the host as declared, the same statics, for
/// the facade to declare at the launch, in the order of the start; a module that declares none
/// gives none.
#[test]
fn module_resource_sets_reach_the_host() -> Outcome {
    let host = ModuleHost::declare(
        &[&P_KEYED, &P_TUNED],
        DIRECTORY,
        values(),
        MonotonicClock::start(),
    )?;
    let sets: Vec<(&str, usize)> = host
        .declarations()
        .map(|(name, declared)| (name.0, declared.resource_sets().len()))
        .collect();
    assert_eq!(sets, [("keyed", 1), ("tuned", 0)]);
    let reached = host
        .declarations()
        .flat_map(|(_, declared)| declared.resource_sets().iter())
        .all(|set| core::ptr::eq(*set, &KEYED_RESOURCES));
    assert!(reached, "the set reached is the one declared");
    Ok(())
}

/// An error code, or a set of keys, declared by two modules refuses the declaration, naming
/// both.
#[test]
fn a_code_declared_twice_is_refused() {
    let declare = |present: [&'static PresentModule; 2]| {
        ModuleHost::declare(&present, DIRECTORY, values(), MonotonicClock::start())
            .err()
            .map(|error| (error.code, error.to_string()))
    };
    for (pair, what) in [
        ([&P_CODED, &P_CODED_TOO], "error code"),
        ([&P_KEYED, &P_KEYED_TOO], "set of keys"),
    ] {
        let Some((code, text)) = declare(pair) else {
            panic!("two modules declared the same {what}");
        };
        assert_eq!(code, t3dd_module::codes::DECLARED_TWICE);
        assert!(text.contains(what), "{text}");
    }
}

/// A module whose threads' time to end is read from `setting`.
struct Waiting {
    setting: &'static str,
}

impl ModuleDefinition for Waiting {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.settings(TunedSettings::DECL);
        declared.stop_wait(self.setting);
        Ok(declared)
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Err(EngineError::new(
            t3dd_module::codes::STEP_FAILED,
            t3dd_base::message!("never prepared"),
        ))
    }
}

static WAITS_ON_ITS_OWN: Waiting = Waiting {
    setting: "tuned.width",
};
static P_WAITS_ON_ITS_OWN: PresentModule = present("tuned", &[], &WAITS_ON_ITS_OWN);
static WAITS_ON_NOTHING: Waiting = Waiting {
    setting: "tuned.no_such_wait_ms",
};
static P_WAITS_ON_NOTHING: PresentModule = present("tuned", &[], &WAITS_ON_NOTHING);

/// A `stop_wait` that names a setting none of the module's sets declares refuses the
/// declaration, naming the module; one of its own settings is kept.
#[test]
fn a_stop_wait_on_an_unknown_setting_is_refused() -> Outcome {
    let declare = |present: &'static PresentModule| {
        ModuleHost::declare(&[present], DIRECTORY, values(), MonotonicClock::start())
    };
    let host = declare(&P_WAITS_ON_ITS_OWN)?;
    let kept: Vec<Option<&str>> = host
        .declarations()
        .map(|(_, declared)| declared.stop_wait_setting())
        .collect();
    assert_eq!(kept, [Some("tuned.width")]);
    let Err(error) = declare(&P_WAITS_ON_NOTHING) else {
        return Err("a stop_wait on an unknown setting was accepted".into());
    };
    assert_eq!(error.code, t3dd_module::codes::STOP_WAIT_UNKNOWN);
    assert!(error.to_string().contains("the module tuned"), "{error}");
    Ok(())
}

/// A module on in development and off in a shipped game, by its manifest.
static P_LINKED: PresentModule = PresentModule {
    initial_state: t3dd_module::InitialState {
        development: true,
        shipped: false,
    },
    ..present("linked", &[], &TUNED)
};

/// Each module present gives the key of `module.*.initial_state` its state for the profile of
/// the launch, from its manifest, with that origin: the headless host takes the state of
/// development.
#[test]
fn initial_state_keys_follow_the_manifest() -> Outcome {
    let host = ModuleHost::declare(&[&P_LINKED], DIRECTORY, values(), MonotonicClock::start())?;
    let state = |profile| -> Outcome<(String, Option<t3dd_settings::SettingValue>, &str)> {
        let keys = host.initial_state_keys(profile);
        let [key] = keys.as_slice() else {
            return Err("one key per module present".into());
        };
        let default = key.default.as_ref().ok_or("the key carries its default")?;
        assert_eq!(default.module, ModuleName("linked"));
        Ok((
            key.key.as_str().to_owned(),
            Some(default.value.clone()),
            default.text,
        ))
    };
    let on = Some(InitialChoice::On.value());
    let off = Some(InitialChoice::Off.value());
    for (profile, expected) in [
        (HostProfile::Development, &on),
        (HostProfile::Headless, &on),
        (HostProfile::ShippedGame, &off),
    ] {
        let (key, value, origin) = state(profile)?;
        assert_eq!(key, "linked");
        assert_eq!(&value, expected, "{profile:?}");
        assert_eq!(origin, t3dd_module::INITIAL_STATE_ORIGIN);
    }
    // The registry of the settings reads it as given by the manifest: it begins as the
    // registry looks for, then names the key of the manifest.
    assert!(
        t3dd_module::INITIAL_STATE_ORIGIN
            .starts_with(t3dd_settings::commands::MANIFEST_ORIGIN_PREFIX)
    );
    assert_eq!(t3dd_module::INITIAL_STATE_ORIGIN, "manifest: initial-state");
    Ok(())
}
