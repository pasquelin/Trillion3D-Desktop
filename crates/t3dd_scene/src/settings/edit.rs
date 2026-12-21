//! The settings of the edits (`scene.edit.*`), declared by the lot scene-L5 with their reader
//! (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/009-surface-de-commande.md §9): each once, here, its default and its bounds in its attributes.
//! Their reader takes them from this set, never a number of its own: `EditedDocument::new`, then
//! `EditedDocument::follow_settings` at each edit when they change (the grain of the redo stack
//! of a document, the rows the buffer of its projection keeps, the bytes the copy of a
//! component kept for a write keeps: `scene.edit.copy_kept_bytes`).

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
    /// The rows of copies the buffer of the projection of a document keeps per type of
    /// component, at the least, from one projection to the next: past twice what the last
    /// projection used, or this, whichever is more, the rows go. A projection of a large edit
    /// (a coming back to the file, an import) gives its memory back at the next small one,
    /// while a gesture keeps its few rows, their texts and lists with their room.
    #[reflect(range(1..=1_048_576), unit = "none")]
    #[setting(default = 64, machine = none,
              origin = "reasoning: a gesture or a small edit touches a few components per type; a large edit is rare and gives its rows back",
              sources = "project", writer = author)]
    pub projection_kept_rows: u32,
    /// The bytes of texts and lists the copy of a component a document keeps for a write that
    /// cannot be made in place (one per type) keeps from one write to the next: past them, the
    /// copy goes after the write, and a large text does not keep its room for the life of the
    /// document.
    #[reflect(range(0..=67_108_864), unit = "bytes")]
    #[setting(default = 65_536, machine = none,
              origin = "reasoning: the text of a name or a label fits many times; a large value written once gives its room back",
              sources = "project", writer = author)]
    pub copy_kept_bytes: u64,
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
