//! The settings of the tests: one value per world and one per output stage, derived as a
//! module derives its own, and a registry that makes their versions. Both sets are declared
//! by the module `trial`, under the domains `trial.track` and `trial.output`: the directory of
//! the modules of the tests is empty, so the registry takes any domain from its module.

use t3dd_base::TrackId;
use t3dd_ecs::World;
use t3dd_reflect::Reflect;
use t3dd_settings::test_support::name_key;
use t3dd_settings::{
    FieldIndex, PublishedCopies, SettingSetDecl, SettingValue, Settings, SettingsBatch,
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

    /// Applies what waits, without a new entry (a value imposed on a world): the version it
    /// makes, or what the registry answered.
    pub fn apply_pending(&mut self) -> Result<SettingsVersion, String> {
        self.registry
            .apply_batch(&mut self.batch, &mut self.out)
            .ok_or_else(|| format!("{:?}", self.out.replies))
    }

    /// The registry itself, for what the envelope does not say (a value imposed on a world).
    pub fn registry_mut(&mut self) -> &mut SettingsRegistry {
        &mut self.registry
    }

    /// The world of `track` is born, named `name`.
    pub fn track_born(&mut self, track: TrackId, name: &str) -> PublishedCopies {
        self.registry.track_born(track, Some(name_key(name)), None)
    }

    /// The output stage `name` is born: its copies.
    pub fn output_born(&mut self, name: &str) -> PublishedCopies {
        self.registry.output_born(name_key(name))
    }

    /// Writes `value` to the setting `name` (with its address), in the session: the version.
    pub fn write(&mut self, name: &str, value: u64) -> Option<SettingsVersion> {
        self.apply_with(|_, _| super::facts::session_write(name, SettingValue::Unsigned(value)))
            .ok()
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

/// The value of the field `field` of `set` in `copies`; empty when they do not hold the set.
pub fn value_of(
    copies: &PublishedCopies,
    set: &'static SettingSetDecl,
    field: FieldIndex,
) -> SettingValue {
    copies
        .get(set)
        .map_or(SettingValue::Empty, |set| set.read(field))
}

/// The value of the field `field` of `set` in the copies `world` holds; empty when it holds no
/// copy of the set (or lends none), as `value_of` is for copies: a test that awaits a value
/// fails on the empty one.
pub fn world_value(world: &World, set: &'static SettingSetDecl, field: FieldIndex) -> SettingValue {
    let mut value = SettingValue::Empty;
    let _ = world.with_settings(set, &mut |copy, _| value = copy.read(field));
    value
}
