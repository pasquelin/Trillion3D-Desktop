//! The settings of the saving (`scene.save.*`, `scene.inline_array.*`), declared by the lot
//! scene-L6 with their reader (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/009-surface-de-commande.md §9): each once, here, its default and its
//! bounds in its attributes. Their readers take them from these sets, never a number of their
//! own: `save::SaveLimits` (the most values of an array written inline), `SaveSnapshot` (the
//! objects of a page of a snapshot, the share of the step a snapshot takes at the boundary).
//! `scene.file.*`: the count of shards a document laid out in shards takes when none is given
//! (`SceneFileSettings::shard_count`), and the size past which a written file is said too large
//! for a text tool (`SaveLimits`, `Saved::oversized`). `scene.save_game.*` is declared with its
//! reader, by the step of the lot that writes it.

use t3dd_reflect::Reflect;

use crate::format::syntax::{SHARD_COUNT_MAX, SHARD_COUNT_MIN, is_shard_count};
use crate::format::{SceneError, Unwritable};
use t3dd_settings::{CombinationError, SettingSetDecl, SettingSetValue, Settings};

/// Which old blocks a save brings to the version of the code (`scene.save.migrate`).
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, Debug, Default, t3dd_settings::SettingChoice, Reflect,
)]
#[reflect(name = "scene.save_migrate_choice")]
pub enum SaveMigrate {
    /// Only those of the objects the session touched: an object not touched since the reading
    /// keeps the text of its old blocks.
    #[default]
    Touched,
    /// Every block.
    All,
}

/// The settings of the domain `scene.save`: the snapshot a save takes of a document, and the
/// migration of its old blocks.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "scene.save_settings", version = 1, default)]
#[settings(domain = "scene.save", group = none)]
pub struct SceneSaveSettings {
    /// The share of the nominal step of the edit track the snapshot of a save takes at the
    /// boundary; what remains goes to the scene node of the next service batches.
    #[reflect(range(0.001..=0.5), unit = "ratio")]
    #[setting(default = 0.03, machine = none,
              origin = "to_measure: bench/scene-document B7; 0.25 ms of a step at 120 steps per second, inside the budget of the boundary",
              sources = "project", writer = author)]
    pub snapshot_budget_fraction: f64,

    /// The objects of one page of a snapshot: the grain of the copy before a change. Large
    /// enough that the table of the pages stays short, small enough that a page copies within
    /// the budget of the boundary.
    #[reflect(range(64..=1_048_576), unit = "count(objects)")]
    #[setting(default = 4_096, machine = none,
              origin = "to_measure: bench/scene-document B7; a size of structure, a page of a few hundred KiB",
              sources = "project", writer = author)]
    pub snapshot_page_objects: u32,

    /// Which old blocks a save writes at the version of the code: those of the objects the
    /// session touched, or every one.
    #[setting(default = SaveMigrate::Touched, machine = none,
              origin = "reasoning: a save rewrites only what the session touched, so that the diff and the merge stay small",
              sources = "project, session", writer = author)]
    pub migrate: SaveMigrate,
}

/// The settings of the domain `scene.inline_array`: the arrays of values written in the text
/// of a document.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "scene.inline_array_settings", version = 1, default)]
#[settings(domain = "scene.inline_array", group = none)]
pub struct SceneInlineArraySettings {
    /// The most items of a list a component writes in the text of a document; past it, the
    /// data is heavy (tiles, weights of a brush) and goes to a binary file named by an asset
    /// identity: the save is refused, the field named (`scene.heavy_inline_refused`).
    #[reflect(range(16..=1_000_000), unit = "count(values)")]
    #[setting(default = 4_096, machine = none,
              origin = "reasoning: past it, an array is heavy data that belongs in a binary file named by an asset identity, not in the text one merges",
              sources = "project", writer = author)]
    pub max_values: u32,
}

/// The settings of the domain `scene.file`: the files of a document.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "scene.file_settings", version = 1, default)]
#[settings(domain = "scene.file", group = none, check = file_settings_valid)]
pub struct SceneFileSettings {
    /// The count of shards of a document laid out in shards when none is given: a power of two,
    /// within the bounds of the format.
    #[reflect(range(SHARD_COUNT_MIN..=SHARD_COUNT_MAX), unit = "count(shards)")]
    #[setting(default = 256, machine = none,
              origin = "measure: bench/resultats/P1/prep-scene-formats.json; 602.6 MB for 10^6 objects, about 2.4 MB a shard at 256 (computed), under scene.file.shard_warn_bytes",
              sources = "project", writer = author)]
    pub default_shard_count: u32,

    /// The size past which a file a save writes is said too large for a text editor and for
    /// git: a warning, the file still written.
    #[reflect(range(65_536..=1_073_741_824), unit = "bytes")]
    #[setting(default = 8_388_608, machine = none,
              origin = "reasoning: past it, a file reads and compares badly in a text editor and in git; a matter of tools, not of machine",
              sources = "project", writer = author)]
    pub shard_warn_bytes: u64,
}

/// The count of shards given by default is a power of two: a value its range admits but the
/// format does not (`3`, `100`) is refused when it is set, not at the first save in shards.
fn file_settings_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    match set
        .read(SceneFileSettings::DEFAULT_SHARD_COUNT.field)
        .as_unsigned()
        .map(u32::try_from)
    {
        Some(Ok(count)) if is_shard_count(count) => Ok(()),
        _ => Err(CombinationError {
            settings: &[SceneFileSettings::DEFAULT_SHARD_COUNT_NAME],
            reason: "the count of shards of a document is a power of two",
        }),
    }
}

impl SceneFileSettings {
    /// The count of shards of a document laid out in shards: `requested`, else
    /// `default_shard_count`; refused when it is not a power of two within the bounds of the
    /// format (`scene.value_unwritable`).
    pub fn shard_count(&self, requested: Option<u32>) -> Result<u32, SceneError> {
        Some(requested.unwrap_or(self.default_shard_count))
            .filter(|&count| is_shard_count(count))
            .ok_or(SceneError::ValueUnwritable(Unwritable::ShardCount))
    }
}

/// Every setting of the saving: one set per domain. The module (lot scene-L7) inscribes `SETS`
/// and passes the values the registry resolved.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SceneSaveSettingSets {
    /// `scene.save.*`.
    pub save: SceneSaveSettings,
    /// `scene.inline_array.*`.
    pub inline_array: SceneInlineArraySettings,
    /// `scene.file.*`.
    pub file: SceneFileSettings,
}

impl SceneSaveSettingSets {
    /// The declarations of the sets, in the order of the fields.
    pub const SETS: &'static [&'static SettingSetDecl] = &[
        SceneSaveSettings::DECL,
        SceneInlineArraySettings::DECL,
        SceneFileSettings::DECL,
    ];
}

#[cfg(test)]
mod tests {
    use t3dd_base::HostKind;
    use t3dd_base::test_support::Outcome;
    use t3dd_settings::test_support::{common_value as value, registry_of_sets};
    use t3dd_settings::{FactSet, SettingValue};

    use super::*;

    /// A count of shards by default that is no power of two is refused when it is set, naming
    /// the setting; a power of two in the range is admitted.
    #[test]
    fn the_default_count_of_shards_is_a_power_of_two() {
        let mut file = SceneFileSettings::default();
        assert!(file_settings_valid(&file).is_ok());
        file.default_shard_count = 1_024;
        assert!(file_settings_valid(&file).is_ok());
        file.default_shard_count = 100;
        assert_eq!(
            file_settings_valid(&file).map_err(|error| error.settings),
            Err(&[SceneFileSettings::DEFAULT_SHARD_COUNT_NAME][..])
        );
    }

    /// The sets freeze in a registry, which resolves each setting to its default.
    #[test]
    fn the_sets_resolve_to_their_defaults() -> Outcome {
        let sets: Vec<_> = SceneSaveSettingSets::SETS
            .iter()
            .map(|set| ("scene", *set))
            .collect();
        let registry = registry_of_sets(HostKind::Tool, &sets, FactSet::new(), None)?;
        let defaults = SceneSaveSettingSets::default();
        assert_eq!(
            value(&registry, SceneSaveSettings::SNAPSHOT_PAGE_OBJECTS_NAME),
            Some(SettingValue::Unsigned(u64::from(
                defaults.save.snapshot_page_objects
            )))
        );
        assert_eq!(
            value(&registry, SceneSaveSettings::SNAPSHOT_BUDGET_FRACTION_NAME),
            Some(SettingValue::Float(defaults.save.snapshot_budget_fraction))
        );
        assert_eq!(
            value(&registry, SceneFileSettings::DEFAULT_SHARD_COUNT_NAME),
            Some(SettingValue::Unsigned(u64::from(
                defaults.file.default_shard_count
            )))
        );
        assert_eq!(
            value(&registry, SceneFileSettings::SHARD_WARN_BYTES_NAME),
            Some(SettingValue::Unsigned(defaults.file.shard_warn_bytes))
        );
        assert_eq!(
            value(&registry, SceneInlineArraySettings::MAX_VALUES_NAME),
            Some(SettingValue::Unsigned(u64::from(
                defaults.inline_array.max_values
            )))
        );
        Ok(())
    }

    /// The count of shards given, else the default; a count the format refuses is refused.
    #[test]
    fn a_count_of_shards_is_a_power_of_two_of_the_format() {
        let file = SceneFileSettings::default();
        assert_eq!(file.shard_count(None), Ok(256));
        assert_eq!(file.shard_count(Some(16)), Ok(16));
        for refused in [0, 1, 3, 100, 131_072] {
            assert_eq!(
                file.shard_count(Some(refused)),
                Err(SceneError::ValueUnwritable(Unwritable::ShardCount))
            );
        }
    }
}
