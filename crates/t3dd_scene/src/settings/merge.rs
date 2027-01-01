//! The settings of the three-way merge (`scene.merge.*`), declared by the lot scene-L10 with
//! their reader: the preparation of `scene.merge` (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/010-reglages-et-editeur.md §9).

use t3dd_reflect::Reflect;
use t3dd_settings::Settings;

use crate::merge::DEFAULT_MAX_CONFLICTS;

/// The settings of the domain `scene.merge`: the three-way merge of documents.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "scene.merge_settings", version = 1, default)]
#[settings(domain = "scene.merge", group = none)]
pub struct SceneMergeSettings {
    /// The most conflicts of a merge before it is given up: `scene.merge` refuses, and the merge
    /// driver of git, which runs without a host and follows this default, hands over to the text
    /// merge of git and says so.
    #[reflect(range(1..=10_000_000), unit = "count(conflicts)")]
    #[setting(default = DEFAULT_MAX_CONFLICTS, machine = none,
              origin = "reasoning: past it a merge field by field no longer makes sense; the driver hands over to the text merge of git and says so",
              sources = "project, session", writer = author)]
    pub max_conflicts: u32,
}

#[cfg(test)]
mod tests {
    use t3dd_base::HostKind;
    use t3dd_base::test_support::Outcome;
    use t3dd_settings::test_support::{common_value as value, registry_of_sets};
    use t3dd_settings::{FactSet, SettingValue};

    use super::*;

    /// The set freezes in a registry with the default the driver of git follows, and a value the
    /// project gives wins.
    #[test]
    fn the_most_conflicts_follow_the_project() -> Outcome {
        let sets = [("scene", SceneMergeSettings::DECL)];
        let name = SceneMergeSettings::MAX_CONFLICTS_NAME;
        let registry = registry_of_sets(HostKind::Tool, &sets, FactSet::new(), None)?;
        assert_eq!(
            value(&registry, name),
            Some(SettingValue::Unsigned(u64::from(DEFAULT_MAX_CONFLICTS)))
        );
        let given = [(name, SettingValue::Unsigned(12))];
        let registry = registry_of_sets(HostKind::Tool, &sets, FactSet::new(), Some(&given))?;
        assert_eq!(value(&registry, name), Some(SettingValue::Unsigned(12)));
        Ok(())
    }
}
