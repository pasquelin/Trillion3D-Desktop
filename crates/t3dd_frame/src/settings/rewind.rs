//! The settings of the tracks that predict, in a build of the option `rollback`
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` §10).

use t3dd_reflect::Reflect;
use t3dd_settings::Settings;

/// The settings `frame.resim.*`: what the steps played again may take.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.resim_settings", version = 1, default)]
#[settings(domain = "frame.resim", group = none)]
pub struct FrameResimSettings {
    /// The time the steps a track plays again may take at once, in thousandths of its nominal step:
    /// more of them leave in several lots, between which the images and the other tracks go on.
    #[reflect(range(1..=10_000), unit = "count(thousandths)")]
    #[setting(default = 500, machine = none,
              origin = "to_measure: bench/resimulation; half a step leaves the other half to the step that follows and to the image, 4.2 ms at 120 steps a second; a cost of computing per step is said as a part of the step",
              scope = track, sources = "project, platform, session", writer = author,
              takes_effect = next_boundary)]
    pub budget_permille: u32,
}

/// The settings `frame.effects.*` of the effects of a track that predicts.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.effects_settings", version = 1, default)]
#[settings(domain = "frame.effects", group = none)]
pub struct FrameEffectsSettings {
    /// How long after its step an effect that a correction makes appear is still sent; past it, it is
    /// dropped and counted.
    #[reflect(range(0..=1000), unit = "ms")]
    #[setting(default = 100, machine = none,
              origin = "to_measure: the listening of the sound module (P6b); reasoning: a sound heard more than 100 ms after its step reads as a second event; a perception, so a duration",
              sources = "project", writer = author,
              takes_effect = next_boundary)]
    pub late_max_ms: u32,
    /// The effects of a step at most, in a track that predicts: the rest are dropped and counted
    /// (`frame.resim.status`), never sent twice. Raised past what the track reserved, it waits for
    /// the next time the track starts to keep its steps.
    #[reflect(range(16..=1_048_576), unit = "count(effects)")]
    #[setting(default = 4096, machine = none,
              origin = "reasoning: an explosion, its particles and its sounds fit, so that an honest game is never cut",
              scope = track, sources = "project, platform, session", writer = author,
              takes_effect = next_boundary)]
    pub max_per_step: u32,
    /// The keys of the effects a track that predicts keeps; `auto`, none written, is
    /// `frame.effects.max_per_step` for each step it keeps.
    #[reflect(range(16..=16_777_216), unit = "count(keys)")]
    #[setting(default = None, machine = none,
              origin = "reasoning: every key of the window, so that the ledger never runs short; derived from frame.effects.max_per_step and the window of the track",
              scope = track, sources = "project, session", writer = author,
              takes_effect = reload(resource("effect_ledger"), reason = "reserved when the track turns predicting"))]
    pub ledger_capacity: Option<u32>,
    /// How long an effect that a correction takes away fades out.
    #[reflect(range(0..=500), unit = "ms")]
    #[setting(default = 10, machine = none,
              origin = "to_measure: the listening of the sound module (P6b); reasoning: a sound cut at once clicks; some ten milliseconds hide it",
              sources = "project", writer = author,
              takes_effect = next_boundary)]
    pub cancel_fade_ms: u32,
}

/// The settings `frame.rewind.*`: whether a game is played to be rewound.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.rewind_settings", version = 1, default)]
#[settings(domain = "frame.rewind", group = none)]
pub struct FrameRewindSettings {
    /// Whether the main track keeps its last steps from its very first one, in the scope of every
    /// entity: `frame.rollback.restore` is then enough to rewind the game.
    #[setting(default = false, machine = none,
              origin = "reasoning: a build of development that a person or an agent wants to rewind from the start; true, it costs the photo of each step",
              sources = "session", writer = author,
              takes_effect = reload(host, reason = "the main track is born with its rollback window"))]
    pub from_start: bool,
}

/// The settings `frame.rollback.*`: what a track that goes back keeps.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.rollback_settings", version = 1, default)]
#[settings(domain = "frame.rollback", group = none)]
pub struct FrameRollbackSettings {
    /// Whether a track that goes back keeps what it leaves, for `frame.rollback.replay`: as much
    /// memory again as its journal of actions. Taken when the track starts to keep its steps.
    #[setting(default = true, machine = none,
              origin = "reasoning: what costs little to keep is kept, so that a going back is undone; about 14 KiB for one player at 120 steps a second",
              sources = "project, session", writer = author,
              takes_effect = next_boundary)]
    pub keep_abandoned: bool,
}
