//! The settings of the edits (`scene.edit.*`), declared by the lot scene-L5 with their reader
//! (docs/design/scene.md §9): each once, here, its default and its bounds in its attributes.
//! Their reader takes them from this set, never a number of its own: `EditedDocument::new`
//! (the grain of the redo stack of a document).

use t3dd_reflect::Reflect;
use t3dd_settings::Settings;

/// The settings of the domain `scene.edit`: the edits of a document and their steps of undo.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "scene.edit_settings", version = 1, default)]
#[settings(domain = "scene.edit", group = none)]
pub struct SceneEditSettings {
    /// The grain at which the room of the steps of a document grows: the redo stack of the
    /// document reserves this many bytes of entries when it first grows, then grows by as many.
    /// A step of a field weighs a few tens of bytes, so a block holds hundreds of steps, and a
    /// document edited little reserves one block.
    #[reflect(range(4_096..=67_108_864), unit = "bytes")]
    #[setting(default = 65_536, machine = none,
              origin = "to_measure: bench/scene-document B5; hundreds of steps of a field per block",
              sources = "project", writer = author)]
    pub step_arena_block_bytes: u64,
}

#[cfg(test)]
mod tests {
    use t3dd_base::HostKind;
    use t3dd_base::test_support::Outcome;
    use t3dd_settings::test_support::{common_value as value, registry_of_sets};
    use t3dd_settings::{FactSet, SettingValue};

    use super::*;

    /// The set freezes in a registry, which resolves its setting to its default, and a value the
    /// project gives wins.
    #[test]
    fn the_set_resolves_to_its_default_and_follows_the_project() -> Outcome {
        let sets = [("scene", SceneEditSettings::DECL)];
        let registry = registry_of_sets(HostKind::Tool, &sets, FactSet::new(), None)?;
        let name = SceneEditSettings::STEP_ARENA_BLOCK_BYTES_NAME;
        assert_eq!(
            value(&registry, name),
            Some(SettingValue::Unsigned(
                SceneEditSettings::default().step_arena_block_bytes
            ))
        );
        let given = [(name, SettingValue::Unsigned(8_192))];
        let registry = registry_of_sets(HostKind::Tool, &sets, FactSet::new(), Some(&given))?;
        assert_eq!(value(&registry, name), Some(SettingValue::Unsigned(8_192)));
        Ok(())
    }
}
