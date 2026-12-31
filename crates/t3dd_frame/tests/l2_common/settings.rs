//! The settings of the tests: one value per world and one per output stage, derived as a
//! module derives its own, and a registry that makes their versions. Both sets are declared
//! by the module `trial`, under the domains `trial.track` and `trial.output`: the directory of
//! the modules of the tests is empty, so the registry takes any domain from its module.

use t3dd_base::test_support::name_key;
use t3dd_base::{TickIndex, TrackId};
use t3dd_ecs::World;
use t3dd_reflect::Reflect;
use t3dd_settings::{
    DeclIndex, PublishedCopies, SettingRef, SettingSetDecl, SettingValue, Settings, SettingsBatch,
    SettingsEntry, SettingsRegistry, SettingsVersion, VersionOut,
};

/// A set of the tests: one value per world.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "trial.track", version = 1, default)]
#[settings(domain = "trial.track", group = none)]
pub struct TrialTrack {
    /// A weight of the tests.
    #[reflect(range(0..=1_000_000), unit = "none")]
    #[setting(default = 0, machine = none, origin = "reasoning: a value of the tests",
              scope = track, sources = "project, session", writer = author)]
    weight: u32,
}

/// A set of the tests: one value per output stage.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "trial.output", version = 1, default)]
#[settings(domain = "trial.output", group = none)]
pub struct TrialOutput {
    /// A rate of the tests.
    #[reflect(range(0..=1_000_000), unit = "none")]
    #[setting(default = 0, machine = none, origin = "reasoning: a value of the tests",
              scope = output, sources = "project, session", writer = author)]
    rate: u32,
}

/// The registry of the tests, and what it needs to make versions.
pub struct TrialSettings {
    registry: SettingsRegistry,
    batch: SettingsBatch,
    out: VersionOut,
    invocation: u64,
}

impl TrialSettings {
    /// A registry with the two sets of the tests.
    pub fn new() -> Self {
        Self::of(&[("trial", TrialTrack::DECL), ("trial", TrialOutput::DECL)])
    }

    /// A registry of `sets`, each with the module that declares it.
    pub fn of(sets: &[(&'static str, &'static SettingSetDecl)]) -> Self {
        Self {
            registry: super::facts::registry_of(sets),
            batch: SettingsBatch::new(),
            out: VersionOut::new(),
            invocation: 0,
        }
    }

    /// Applies the entry `make` gives, from the index of the declarations and the number of the
    /// entry: the version it makes, or what the registry answered.
    pub fn apply_with(
        &mut self,
        make: impl FnOnce(&t3dd_settings::DeclIndex, u64) -> SettingsEntry,
    ) -> Result<SettingsVersion, String> {
        self.invocation += 1;
        let entry = make(self.registry.decl_index(), self.invocation);
        self.batch.push(self.invocation, entry);
        self.apply_pending()
    }

    /// Applies what waits: the version it makes, or what the registry answered.
    fn apply_pending(&mut self) -> Result<SettingsVersion, String> {
        self.registry
            .apply_batch(&mut self.batch, &mut self.out)
            .ok_or_else(|| format!("{:?}", self.out.replies))
    }

    /// The values of the world of `from` imposed on the world of `onto` from the step `at`:
    /// the version it makes, or what the registry answered.
    pub fn impose(
        &mut self,
        from: TrackId,
        onto: TrackId,
        at: TickIndex,
    ) -> Result<SettingsVersion, String> {
        let values = self.registry.simulation_values(from);
        self.registry
            .impose(onto, &values, at)
            .map_err(|error| error.to_string())?;
        self.apply_pending()
    }

    /// The world of `track` is born, named `name`.
    pub fn track_born(&mut self, track: TrackId, name: &str) -> PublishedCopies {
        born(&mut self.registry, track, name)
    }

    /// The index of the names of the registry: what a world reads its copies by
    /// (`World::install_settings`).
    pub fn decl_index(&self) -> &DeclIndex {
        self.registry.decl_index()
    }

    /// The output stage `name` is born: its copies.
    pub fn output_born(&mut self, name: &str) -> PublishedCopies {
        self.registry.output_born(name_key(name))
    }

    /// Applies the entry `make` gives, as `apply_with` does: the version it makes; a test whose
    /// entry the registry refuses fails, on its answer.
    pub fn applied(
        &mut self,
        make: impl FnOnce(&t3dd_settings::DeclIndex, u64) -> SettingsEntry,
    ) -> SettingsVersion {
        self.apply_with(make)
            .unwrap_or_else(|replies| panic!("a version: {replies}"))
    }

    /// Writes `value` to the setting `name` (with its address), in the session: the version; a
    /// test whose write the registry refuses fails, on its answer.
    pub fn written(&mut self, name: &str, value: u64) -> SettingsVersion {
        self.write(name, value)
            .unwrap_or_else(|replies| panic!("a version for {name}: {replies}"))
    }

    /// Writes `value` to the setting `name` (with its address), in the session: the version, or
    /// what the registry answered.
    pub fn write(&mut self, name: &str, value: u64) -> Result<SettingsVersion, String> {
        self.apply_with(|_, _| {
            super::facts::named_session_write(name, SettingValue::Unsigned(value))
        })
    }

    /// A buffer applied comes back.
    pub fn give_back(&mut self, delta: t3dd_settings::TrackDelta) {
        self.batch.give_back(delta);
    }

    /// The shell of a version comes back.
    pub fn give_back_version(&mut self, version: SettingsVersion) {
        self.batch.give_back_version(version);
    }
}

/// The world of `track` is born in `registry`, named `name`: its copies.
pub fn born(registry: &mut SettingsRegistry, track: TrackId, name: &str) -> PublishedCopies {
    registry.track_born(track, Some(name_key(name)), None)
}

/// The value of the setting `at` in `copies`, when they hold its set.
pub fn value_of(copies: &PublishedCopies, at: SettingRef) -> Option<SettingValue> {
    copies.get(at.set).map(|set| set.read(at.field))
}

/// The value of the setting `at` in the copies `world` holds, when it holds its set. A world
/// that lends no copy (one borrowed already) is a fault of the test.
pub fn world_value(world: &World, at: SettingRef) -> Option<SettingValue> {
    let mut value = None;
    if let Err(error) =
        world.with_settings(at.set, &mut |copy, _| value = Some(copy.read(at.field)))
    {
        panic!(
            "the world lends its copy of {}: {error:?}",
            at.set.type_name
        );
    }
    value
}

/// `value` as a `u32`, when it is a whole number that fits.
pub fn as_u32(value: &SettingValue) -> Option<u32> {
    u32::try_from(value.as_unsigned()?).ok()
}
