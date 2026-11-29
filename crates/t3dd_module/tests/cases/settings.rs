//! What the host does with the settings and the families of the modules: a module installed is
//! told of each of its sets once, every field marked, with the values its world reads; the
//! families of the modules and the budget each module gives its family by default.

use std::sync::{Mutex, PoisonError};

use super::common::{
    DIRECTORY, Outcome, TRACK, commands, prepared_host, present, scheduler, values, world,
};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, HostKind, HostProfile, ModuleName, MonotonicClock, NameKey};
use t3dd_frame::family::{FamilyCadence, SystemFamily};
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, ModuleHost, PrepareContext, PreparedModule,
    PresentModule, RunningModule, ServiceContext, StartOutput, StopContext,
};
use t3dd_reflect::Reflect;
use t3dd_settings::{FieldBits, SettingSetDecl, SettingSetValue, Settings, SettingsBuilder};

/// The settings of the tuned module of the tests.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "tuned.settings", version = 1, default)]
#[settings(domain = "tuned", group = none)]
pub struct TunedSettings {
    /// A width.
    #[reflect(range(1..=64), unit = "count(lanes)")]
    #[setting(default = 8, machine = none, origin = "reasoning: a test", sources = "project",
              writer = author, takes_effect = next_boundary)]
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

/// A module that declares a set of settings and a family, and keeps what it is told.
struct Tuned;

impl ModuleDefinition for Tuned {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.settings(TunedSettings::DECL);
        let name = NameKey::new("tuned_family").map_err(|error| {
            EngineError::new(
                t3dd_base::HasErrorCode::code(&error),
                t3dd_base::message!("the name of the family of the tests"),
            )
        })?;
        declared.family(SystemFamily {
            name,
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
    host.install_all(&mut ServiceContext {
        track: TRACK,
        world: &mut world,
    })?;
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

/// The families of the modules present are declared for the template of the step, and each
/// key of `frame.family.*.budget_permille` carries the budget its module gives by default.
#[test]
fn families_and_their_budget_keys_come_from_the_modules() -> Outcome {
    let host = ModuleHost::declare(&[&P_TUNED], DIRECTORY, values(), MonotonicClock::start())?;
    let families = host.families()?;
    assert!(families.get("tuned_family").is_some());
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
    assert!(error.to_string().contains("tuned"), "{error}");
    Ok(())
}
