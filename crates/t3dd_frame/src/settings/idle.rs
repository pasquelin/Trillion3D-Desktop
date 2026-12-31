//! The settings the sleep of a track reads (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` §3.10, §9): read by the
//! closing node of the steps from the copy of the track's world, when a version of its
//! settings was applied; none asks to compile again nor to restart.

use t3dd_reflect::Reflect;
use t3dd_settings::Settings;

/// The settings `frame.idle.*`: whether a track whose steps change nothing falls asleep, and
/// whether the steps it would skip are played and checked.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.idle_settings", version = 1, default)]
#[settings(domain = "frame.idle", group = none)]
pub struct FrameIdleSettings {
    /// Whether a track whose step wrote nothing, with no system that keeps it awake, falls
    /// asleep until something wakes it or its next deadline.
    #[setting(default = true, machine = none,
              origin = "reasoning: C-5 and D16: a scene where nothing moves computes nothing, and says what keeps it awake",
              scope = track, sources = "project, session", writer = author,
              takes_effect = next_boundary)]
    pub sleep: bool,

    /// Whether the steps the sleep would skip are played instead, and each one that writes is
    /// said in the journal: an activation declared wrong shows there. For development only. A
    /// resume after a pause may give one alert too many: a step it plays may be said as one
    /// the sleep would have skipped.
    #[setting(default = false, machine = none,
              origin = "reasoning: for development only; the steps it plays are those the sleep would skip",
              scope = track, sources = "session", writer = author,
              takes_effect = next_boundary)]
    pub verify: bool,
}
