//! The settings of the projection and of the loading (`scene.load.*`, `scene.play.*`),
//! declared by the lot scene-L4 with their reader (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/009-surface-de-commande.md §9): each once, here,
//! its default and its bounds in its attributes. Their readers take them from these sets, never
//! a number of their own: `ProjectionOptions::from_settings` (the reveal, the resume, the
//! identities, the slice of handles), `load::admit_loading` and `load::estimate_peak` (the
//! margin and the peak of the reading), the request of a loading (`on_error`,
//! `max_reported_errors`), `load::DecodeSlices::from_settings` (the slices of a file and its
//! large blocks).

use t3dd_reflect::Reflect;
use t3dd_settings::{SettingSetDecl, Settings};

/// What a world shows while a document is projected into it (`scene.load.reveal`).
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, Debug, Default, t3dd_settings::SettingChoice, Reflect,
)]
#[reflect(name = "scene.reveal_choice")]
pub enum Reveal {
    /// The groups appear at each service batch, parents first, each whole.
    #[default]
    Progressive,
    /// Everything applied in one service batch, past its budget: for a paused track only.
    AtOnce,
}

/// When a track made for a document of play starts to play (`scene.load.resume`).
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, Debug, Default, t3dd_settings::SettingChoice, Reflect,
)]
#[reflect(name = "scene.resume_choice")]
pub enum Resume {
    /// At the service batch that applies the last group, never before.
    #[default]
    AtEnd,
    /// Never: the caller resumes it.
    Never,
}

/// What a loading in play does with a block it cannot read (`scene.load.on_error`).
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, Debug, Default, t3dd_settings::SettingChoice, Reflect,
)]
#[reflect(name = "scene.on_error_choice")]
pub enum OnError {
    /// Nothing is applied: a game never starts on a world half read.
    #[default]
    Fail,
    /// What reads is loaded, the rest said.
    Continue,
}

/// Whether the entities of a scene loaded in play keep their identity (`scene.play.stable_ids`).
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, Debug, Default, t3dd_settings::SettingChoice, Reflect,
)]
#[reflect(name = "scene.stable_ids_choice")]
pub enum StableIds {
    /// Kept: the identity of the network, the saves and the links between scenes need it.
    #[default]
    Keep,
    /// Dropped: 16 bytes and one entry of the index saved per entity.
    Drop,
}

/// The settings of the domain `scene.load`: the loading of a document and its projection.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "scene.load_settings", version = 1, default)]
#[settings(domain = "scene.load", group = none)]
pub struct SceneLoadSettings {
    /// What a world shows while a document is projected into it: its groups one service batch
    /// after the other, or all at once in one batch past its budget, for a paused track only.
    #[setting(default = Reveal::Progressive, machine = none,
              origin = "reasoning: no long frame without a loading screen",
              scope = track, sources = "project, scene, session", writer = author)]
    pub reveal: Reveal,

    /// When a track made for a document of play starts to play: with its last group, or never
    /// (the caller resumes it). An edit track never plays.
    #[setting(default = Resume::AtEnd, machine = none,
              origin = "reasoning: a world that simulated with half its objects would play another game",
              scope = track, sources = "project, scene, session", writer = author)]
    pub resume: Resume,

    /// What a loading in play does with a block it cannot read: refuse the whole loading, or
    /// load what reads and say the rest. A document opened to be edited always opens.
    #[setting(default = OnError::Fail, machine = none,
              origin = "reasoning: a game never starts on a world half read",
              sources = "project, session", writer = author)]
    pub on_error: OnError,

    /// The entities whose handles the scene node reserves between two looks at its deadline:
    /// twelve bytes written each, of the order of ten microseconds for the default.
    #[reflect(range(64..=1_048_576), unit = "count(entities)")]
    #[setting(default = 4_096, machine = none,
              origin = "to_measure: bench/scene-document B2; a size of work, well under the budget of the node",
              sources = "project", writer = author)]
    pub reserve_chunk: u32,

    /// The bytes of text one job decodes: a file gives as many jobs as it holds such slices,
    /// which the workers take as they can, whatever their count; a block is never cut.
    #[reflect(range(65_536..=67_108_864), unit = "bytes")]
    #[setting(default = 1_048_576, machine = none,
              origin = "measure: bench/resultats/P1/prep-scene-formats.json, Q-SC2 (rule 3: no size from 64 KiB to 4 MiB beats another past the noise, the fallback is taken)",
              sources = "project", writer = author)]
    pub chunk_bytes: u32,

    /// The size of text past which a block is decoded apart, by the workers of service alone,
    /// so that no frame worker holds a step longer than its budget.
    #[reflect(range(4_096..=67_108_864), unit = "bytes")]
    #[setting(default = 65_536, machine = none,
              origin = "to_measure: bench/scene-document B10, against task.background_step_budget_fraction; 0.40 ms at the 163 MB/s of Q-SC1",
              sources = "project", writer = author)]
    pub large_block_bytes: u32,

    /// The share of what remains of the memory allowed to the process a loading may take at
    /// its peak, estimated before any decoding: past it, the loading is refused.
    #[reflect(range(0.1..=1.0), unit = "ratio")]
    #[setting(default = 0.5, machine = none,
              origin = "to_measure: bench/scene-document B2; half leaves room to the rest of the process",
              sources = "project", writer = author)]
    pub memory_margin_fraction: f64,

    /// What the reading of a text block by block weighs at its peak, the text included, in
    /// times the size of the text: the first term of the estimated peak of a loading
    /// (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md §6; A27, draft).
    #[reflect(range(1.0..=4.0), unit = "ratio")]
    #[setting(default = 1.04, machine = none,
              origin = "measure: bench/resultats/P1/prep-scene-formats.json, Q-SC3 (1.04 times the file, text included, reading block by block)",
              sources = "project", writer = author)]
    pub read_peak_ratio: f64,

    /// The most errors a loading reports in detail; past it, a count.
    #[reflect(range(1..=1_000_000), unit = "count(errors)")]
    #[setting(default = 1_000, machine = none,
              origin = "reasoning: enough to repair, a bound on the size of an answer",
              sources = "session", writer = author)]
    pub max_reported_errors: u32,
}

/// The settings of the domain `scene.play`: a document loaded to be played.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "scene.play_settings", version = 1, default)]
#[settings(domain = "scene.play", group = none)]
pub struct ScenePlaySettings {
    /// Whether the entities of a scene loaded in play carry their identity.
    #[setting(default = StableIds::Keep, machine = none,
              origin = "reasoning: the identity of the network, the saves and the links between scenes need it",
              sources = "project", writer = author)]
    pub stable_ids: StableIds,
}

/// Every setting of the loading and of the projection: one set per domain. The module (lot
/// scene-L7) inscribes `SETS` and passes the values the registry resolved.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SceneLoadSettingSets {
    /// `scene.load.*`.
    pub load: SceneLoadSettings,
    /// `scene.play.*`.
    pub play: ScenePlaySettings,
}

impl SceneLoadSettingSets {
    /// The declarations of the sets, in the order of the fields.
    pub const SETS: &'static [&'static SettingSetDecl] =
        &[SceneLoadSettings::DECL, ScenePlaySettings::DECL];
}

#[cfg(test)]
mod tests {
    use t3dd_base::HostKind;
    use t3dd_base::test_support::Outcome;
    use t3dd_settings::test_support::{common_value as value, registry_of_sets};
    use t3dd_settings::{FactSet, SettingValue};

    use super::*;

    /// The sets freeze in a registry, which resolves each setting to its default, and a value
    /// the project gives wins.
    #[test]
    fn the_sets_resolve_to_their_defaults_and_follow_the_project() -> Outcome {
        let sets: Vec<_> = SceneLoadSettingSets::SETS
            .iter()
            .map(|set| ("scene", *set))
            .collect();
        let registry = registry_of_sets(HostKind::Tool, &sets, FactSet::new(), None)?;
        let defaults = SceneLoadSettingSets::default();
        assert_eq!(
            value(&registry, SceneLoadSettings::RESERVE_CHUNK_NAME),
            Some(SettingValue::Unsigned(u64::from(
                defaults.load.reserve_chunk
            )))
        );
        assert_eq!(
            value(&registry, SceneLoadSettings::MAX_REPORTED_ERRORS_NAME),
            Some(SettingValue::Unsigned(u64::from(
                defaults.load.max_reported_errors
            )))
        );
        assert_eq!(
            value(&registry, SceneLoadSettings::MEMORY_MARGIN_FRACTION_NAME),
            Some(SettingValue::Float(defaults.load.memory_margin_fraction))
        );
        // The factor of the reading the bench measured (Q-SC3): 1.04 times the text.
        assert_eq!(
            value(&registry, SceneLoadSettings::READ_PEAK_RATIO_NAME),
            Some(SettingValue::Float(1.04))
        );
        assert_eq!(defaults.load.read_peak_ratio, 1.04);
        for name in [
            SceneLoadSettings::CHUNK_BYTES_NAME,
            SceneLoadSettings::LARGE_BLOCK_BYTES_NAME,
            SceneLoadSettings::REVEAL_NAME,
            SceneLoadSettings::RESUME_NAME,
            SceneLoadSettings::ON_ERROR_NAME,
            ScenePlaySettings::STABLE_IDS_NAME,
        ] {
            assert!(value(&registry, name).is_some(), "{name}");
        }
        let given = [(
            SceneLoadSettings::RESERVE_CHUNK_NAME,
            SettingValue::Unsigned(128),
        )];
        let registry = registry_of_sets(HostKind::Tool, &sets, FactSet::new(), Some(&given))?;
        assert_eq!(
            value(&registry, SceneLoadSettings::RESERVE_CHUNK_NAME),
            Some(SettingValue::Unsigned(128))
        );
        Ok(())
    }
}
