//! What the host does with the settings and the families of the modules: a module installed is
//! told of each of its sets once, every field marked, with the values its world reads; the
//! families of the modules and the budget each module gives its family by default.

use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{Outcome, allocations_of};

use super::common::{
    Bench, ask, behind, install_launch, present, reads_track, serve_with, settings_service, values,
    write_setting,
};
use t3dd_base::{
    CodeList, EngineError, HostKind, HostProfile, ModuleName, MonotonicClock, NO_MODULES, NameKey,
    TrackId,
};
use t3dd_frame::family::{FamilyCadence, SystemFamily};
use t3dd_module::{
    InitialChoice, ModuleDeclarations, ModuleDefinition, ModuleHost, PrepareContext,
    PreparedModule, PresentModule, RunningModule, ServeReport, ServiceContext,
};
use t3dd_reflect::Reflect;
use t3dd_settings::commands::SettingsService;
use t3dd_settings::test_support::registry_of_sets;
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

/// Declares the set of the tuned module: the declaration of the modules of the tests that read it
/// and nothing else.
pub(super) fn declares_tuned(declared: &mut ModuleDeclarations) {
    declared.settings(TunedSettings::DECL);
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
    t3dd_module::installs_as_is!();
}

impl RunningModule for Tuned {
    t3dd_module::trims_nothing!();

    fn settings_changed(
        &mut self,
        set: &'static SettingSetDecl,
        changed: &FieldBits,
        values: &dyn SettingSetValue,
        _ctx: &mut ServiceContext<'_>,
    ) {
        TOLD.locked().push((
            set.type_name,
            changed.iter().count(),
            values.read(TunedSettings::WIDTH.field).as_unsigned(),
        ));
    }

    t3dd_module::stops_nothing!();
}

static TUNED: Tuned = Tuned;
static P_TUNED: PresentModule = present("tuned", &[], &TUNED);

/// A module installed is told of its set once, every field marked, from the copy its world
/// reads.
#[test]
fn installed_module_told_of_its_settings_with_every_field() -> Outcome {
    let mut registry = registry_of_sets(
        HostKind::Game,
        &[("tuned", TunedSettings::DECL)],
        FactSet::new(),
        None,
    )?;
    let mut bench = Bench::prepared(&[&P_TUNED], true)?;
    reads_track(&mut bench.world, &mut registry, TrackId::MAIN)?;
    install_launch(&mut bench.host, &mut ServiceContext::main(&mut bench.world))?;
    let told = TOLD.locked().clone();
    // The width its world reads: the default of the declaration.
    assert_eq!(
        told,
        [(
            "tuned.settings",
            TunedSettings::DECL.settings.len(),
            Some(8)
        )]
    );
    assert!(bench.close_idle(), "the host kept its board");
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
        super::common::declaring(declares_tuned)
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
    t3dd_module::installs_as_is!();
}

impl RunningModule for Counted {
    t3dd_module::trims_nothing!();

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

    t3dd_module::stops_nothing!();
}

/// The bench of the counted module, installed with the recipe of the launch, its world reading
/// the set of the settings service it was lent, and that service.
fn counted_bench(present: &'static PresentModule) -> Outcome<(Bench, SettingsService)> {
    let mut service =
        settings_service(&[("tuned", TunedSettings::DECL)], &[], FactSet::new(), &[])?;
    let bench = Bench::installed(&[present], &mut service)?;
    Ok((bench, service))
}

static FIRST_COUNTS: Counts = Counts::new();
static FIRST_COUNTED: Counted = Counted {
    counts: &FIRST_COUNTS,
};
static P_FIRST_COUNTED: PresentModule = present("tuned", &[], &FIRST_COUNTED);

/// The width the test of the first change writes, and the width both tests of
/// `install_values` write while their module prepares: each needs a width that is neither the
/// default of its set nor a width a world of its own holds — a change to it is a change to all
/// three.
pub(super) const WRITTEN_WIDTH: u64 = 12;

/// The first set a pass changes reaches its module, and the lot that tells it allocates
/// nothing: the room of the ranks was reserved at the recipe of the launch.
#[test]
fn a_first_set_change_allocates_nothing() -> Outcome {
    let (mut bench, mut service) = counted_bench(&P_FIRST_COUNTED)?;
    let mut ctx = ServiceContext::main(&mut bench.world);
    let at_install = FIRST_COUNTS.told();
    write_setting(
        &mut service,
        &bench.commands,
        "tuned.width",
        SettingValue::Unsigned(WRITTEN_WIDTH),
    );
    let mut report = ServeReport::default();
    let counted = allocations_of!(|| {
        report = serve_with(&mut bench.host, &mut ctx, &mut service);
    });
    assert_eq!(report.settings_told, 1, "{report:?}");
    assert_eq!(FIRST_COUNTS.told(), at_install + 1);
    assert_eq!(counted, 0);
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

static INSTALLING_COUNTS: Counts = Counts::new();
static INSTALLING_COUNTED: Counted = Counted {
    counts: &INSTALLING_COUNTS,
};
static P_INSTALLING_COUNTED: PresentModule = present("tuned", &[], &INSTALLING_COUNTED);

/// A set changed in the pass that installs its module reaches it with the value written: the
/// installation tells the common values the registry holds, every field marked, and the same
/// pass tells them again, the set changed.
#[test]
fn a_set_changed_in_the_installing_pass_reaches_its_module() -> Outcome {
    let mut service =
        settings_service(&[("tuned", TunedSettings::DECL)], &[], FactSet::new(), &[])?;
    let mut bench = Bench::launched(&[&P_INSTALLING_COUNTED], false, &mut service)?;
    let mut ctx = ServiceContext::main(&mut bench.world);
    ask(&bench.host, "tuned", true, 3)?;
    serve_with(&mut bench.host, &mut ctx, &mut service);
    // The preparation ran, its outcome given: the next pass installs it.
    assert!(behind(&bench.scheduler)?);
    write_setting(
        &mut service,
        &bench.commands,
        "tuned.width",
        SettingValue::Unsigned(WRITTEN_WIDTH),
    );
    let report = serve_with(&mut bench.host, &mut ctx, &mut service);
    assert_eq!(report.installed, 1, "{report:?}");
    assert_eq!(INSTALLING_COUNTS.told(), 2);
    assert_eq!(
        INSTALLING_COUNTS.width.load(Ordering::Relaxed),
        WRITTEN_WIDTH
    );
    assert!(bench.close_idle(), "the host kept its board");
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
    let (mut bench, mut service) = counted_bench(&P_MANY_COUNTED)?;
    let mut ctx = ServiceContext::main(&mut bench.world);
    let mut allocations = 0;
    for width in 1..=STEADY_CHANGES {
        let before = MANY_COUNTS.told();
        write_setting(
            &mut service,
            &bench.commands,
            "tuned.width",
            SettingValue::Unsigned(width),
        );
        let mut report = ServeReport::default();
        allocations += allocations_of!(|| {
            report = serve_with(&mut bench.host, &mut ctx, &mut service);
        });
        assert_eq!(report.settings_told, 1, "{width}: {report:?}");
        assert_eq!(MANY_COUNTS.told(), before + 1);
        assert_eq!(MANY_COUNTS.width.load(Ordering::Relaxed), width);
    }
    assert_eq!(allocations, 0);
    assert!(bench.close_idle(), "the host kept its board");
    Ok(())
}

/// The families of the modules present are declared for the template of the step, and each
/// key of `frame.family.*.budget_permille` carries the budget its module gives by default.
#[test]
fn families_and_their_budget_keys_come_from_the_modules() -> Outcome {
    let host = ModuleHost::declare(&[&P_TUNED], NO_MODULES, values(), MonotonicClock::start())?;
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
    t3dd_base::error_codes! {
        /// A code of the tests.
        pub KEYED_FAILED = "keyed.failed";
    }
}

/// A second list of codes of the keyed module that holds its code again, under another static.
mod keyed_codes_again {
    t3dd_base::error_codes! {
        /// The code of the tests, written in a second list.
        pub KEYED_FAILED = "keyed.failed";
    }
}

/// A module that declares, under `keys`, a set of keys, under `resources`, the set of resources of
/// the module `keyed`, and the lists of error codes `codes`, in order.
struct Keyed {
    keys: bool,
    resources: bool,
    codes: &'static [&'static CodeList],
}

impl ModuleDefinition for Keyed {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let key = |name: &str| test_key(name).map(DeclaredKey::plain);
        let mut declared = ModuleDeclarations::new();
        if self.keys {
            declared.setting_keys("keyed_lanes", vec![key("near")?, key("far")?]);
        }
        if self.resources {
            declared.resources(&KEYED_RESOURCES);
        }
        for list in self.codes {
            declared.error_codes(list);
        }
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

static KEYED: Keyed = Keyed {
    keys: true,
    resources: true,
    codes: &[&keyed_codes::LIST],
};
static CODED: Keyed = Keyed {
    keys: false,
    resources: false,
    codes: &[&keyed_codes::LIST],
};
/// One list of codes given twice: its code declared twice by the module.
static CODED_TWICE: Keyed = Keyed {
    keys: false,
    resources: false,
    codes: &[&keyed_codes::LIST, &keyed_codes::LIST],
};
/// Two lists that hold one code, under two statics: one text declared twice by the module.
static CODED_IN_TWO_LISTS: Keyed = Keyed {
    keys: false,
    resources: false,
    codes: &[&keyed_codes::LIST, &keyed_codes_again::LIST],
};
/// Keys alone: two of them declare one set of keys twice, and nothing else.
static KEYS_ONLY: Keyed = Keyed {
    keys: true,
    resources: false,
    codes: &[],
};
static P_KEYED: PresentModule = present("keyed", &[], &KEYED);
static P_KEYS_ONLY: PresentModule = present("k1", &[], &KEYS_ONLY);
static P_KEYS_ONLY_TOO: PresentModule = present("k2", &[], &KEYS_ONLY);
static P_CODED: PresentModule = present("c1", &[], &CODED);
static P_CODED_TOO: PresentModule = present("c2", &[], &CODED);
static P_CODED_TWICE: PresentModule = present("c3", &[], &CODED_TWICE);
static P_CODED_IN_TWO_LISTS: PresentModule = present("c4", &[], &CODED_IN_TWO_LISTS);

/// The keys a module declares come out of the host in order and reach the registry of the
/// settings: declared there again differently, the freeze refuses them.
#[test]
fn module_setting_keys_reach_the_builder() -> Outcome {
    let host = ModuleHost::declare(&[&P_KEYED], NO_MODULES, values(), MonotonicClock::start())?;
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
        NO_MODULES,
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

/// A module that declares what `0` writes, never prepared.
struct Declaring(fn(&mut ModuleDeclarations));

impl ModuleDefinition for Declaring {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        (self.0)(&mut declared);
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

/// A set of components of the module `keyed`.
static KEYED_COMPONENTS: t3dd_ecs::ComponentSet = t3dd_ecs::ComponentSet {
    module: "keyed",
    components: &[],
};

static TAKES_COMPONENTS: Declaring = Declaring(|declared| declared.components(&KEYED_COMPONENTS));
static TAKES_RESOURCES: Declaring = Declaring(|declared| declared.resources(&KEYED_RESOURCES));
static MISNAMES_CHANNEL: Declaring = Declaring(|declared| {
    declared.journal_channel(
        "Two Words",
        t3dd_module::channel_level!(t3dd_journal::settings::DEFAULT_SHIPPED_LEVEL),
    );
});
static P_TAKES_COMPONENTS: PresentModule = present("borrower", &[], &TAKES_COMPONENTS);
static P_TAKES_RESOURCES: PresentModule = present("borrower", &[], &TAKES_RESOURCES);
static P_MISNAMES_CHANNEL: PresentModule = present("misnamer", &[], &MISNAMES_CHANNEL);

/// A set of components or of resources of another module, and a journal channel whose name is no key
/// of `journal.level.*`, refuse the declaration; the refusal names the module that declares, and the
/// other module or the channel.
#[test]
fn types_of_another_module_and_a_misnamed_channel_are_refused() {
    use t3dd_module::codes::{CHANNEL_NAME_REFUSED, TYPES_NOT_ITS_OWN};
    for (present, wanted, named) in [
        (
            &P_TAKES_COMPONENTS,
            TYPES_NOT_ITS_OWN,
            ["borrower", "keyed"],
        ),
        (&P_TAKES_RESOURCES, TYPES_NOT_ITS_OWN, ["borrower", "keyed"]),
        (
            &P_MISNAMES_CHANNEL,
            CHANNEL_NAME_REFUSED,
            ["misnamer", "Two Words"],
        ),
    ] {
        let refused =
            ModuleHost::declare(&[present], NO_MODULES, values(), MonotonicClock::start()).err();
        let Some(refused) = refused else {
            panic!("{wanted:?} is refused");
        };
        assert_eq!(refused.code, wanted);
        let text = refused.to_string();
        assert!(named.iter().all(|name| text.contains(name)), "{text}");
    }
}

/// An error code, or a set of keys, declared by two modules refuses the declaration, naming
/// both.
#[test]
fn a_code_declared_twice_is_refused() {
    let declare = |present: [&'static PresentModule; 2]| {
        ModuleHost::declare(&present, NO_MODULES, values(), MonotonicClock::start())
            .err()
            .map(|error| (error.code, error.to_string()))
    };
    for (pair, what) in [
        ([&P_CODED, &P_CODED_TOO], "error code"),
        ([&P_KEYS_ONLY, &P_KEYS_ONLY_TOO], "set of keys"),
    ] {
        let Some((code, text)) = declare(pair) else {
            panic!("two modules declared the same {what}");
        };
        assert_eq!(code, t3dd_module::codes::DECLARED_TWICE);
        assert!(text.contains(what), "{text}");
    }
}

/// An error code one module declares twice — one list given twice, or two lists that hold one
/// code — refuses the declaration, naming the code and the module: it would be twice in
/// `error.list` and in the fingerprint of the table.
#[test]
fn a_code_one_module_declares_twice_is_refused() {
    for (present, module) in [(&P_CODED_TWICE, "c3"), (&P_CODED_IN_TWO_LISTS, "c4")] {
        let refused =
            ModuleHost::declare(&[present], NO_MODULES, values(), MonotonicClock::start()).err();
        let Some(refused) = refused else {
            panic!("the module {module} declared its code twice");
        };
        assert_eq!(refused.code, t3dd_module::codes::DECLARED_TWICE);
        let text = refused.to_string();
        assert!(
            text.contains(keyed_codes::KEYED_FAILED.as_str())
                && text.contains(&format!("declared twice by the module {module}")),
            "{text}"
        );
    }
}

/// A module whose threads' time to end is read from `setting`.
struct Waiting {
    setting: &'static str,
}

impl ModuleDefinition for Waiting {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        super::common::declaring(|declared| {
            declared.settings(TunedSettings::DECL);
            declared.stop_wait(self.setting);
        })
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
        ModuleHost::declare(&[present], NO_MODULES, values(), MonotonicClock::start())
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
    let host = ModuleHost::declare(&[&P_LINKED], NO_MODULES, values(), MonotonicClock::start())?;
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
