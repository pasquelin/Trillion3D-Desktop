//! The settings of the blends an output stage plays (`docs/design/frame.md` §9, §3.14): how
//! long the blend of the interpolation lasts when its case or the display changes, and how
//! long the blend of a late presentation lasts. Each is a duration, the same time on screen
//! at any rate, turned into steps of the track whose image is drawn by its rule `auto`, or a
//! number of steps the author writes. The helpers of the wait of the conductor under Windows
//! and Xbox, which the host reads when it builds that wait. And the inscription of every set
//! `frame.*` of the crate, which the host calls with the sets of the foundation.

use t3dd_base::{MS_PER_SECOND, Rate};
use t3dd_reflect::Reflect;
use t3dd_settings::{Settings, SettingsBuilder, SettingsError};

use super::{
    FrameClockSourceSettings, FrameFamilySettings, FrameIdleSettings, FrameLockstepSettings,
    FrameMailboxSettings, FrameOutputSettings, FramePacingSettings, FramePipelineSettings,
    FrameReloadSettings, FrameSimSettings, FrameTimeSettings, FrameTracksSettings,
    FrameVariableStepSettings, FrameWaitSettings,
};
use crate::step::FRAME_MODULE;

/// Declares every set `frame.*` of the crate in `builder`, under the module `frame`.
///
/// # Errors
///
/// What the builder refuses (a name declared twice).
pub fn declare_sets(builder: &mut SettingsBuilder) -> Result<(), SettingsError> {
    for decl in [
        FrameTimeSettings::DECL,
        FrameTracksSettings::DECL,
        FramePipelineSettings::DECL,
        FrameSimSettings::DECL,
        FrameVariableStepSettings::DECL,
        FrameLockstepSettings::DECL,
        FrameMailboxSettings::DECL,
        FrameClockSourceSettings::DECL,
        FrameOutputSettings::DECL,
        FramePacingSettings::DECL,
        FrameWaitSettings::DECL,
        FrameFamilySettings::DECL,
        FrameReloadSettings::DECL,
        FrameIdleSettings::DECL,
        FrameInterpolationBlendSettings::DECL,
        FrameLateSettings::DECL,
        FrameWaitHelperSettings::DECL,
    ] {
        builder.add_set(FRAME_MODULE, decl)?;
    }
    Ok(())
}

/// The steps that cover `span_ms` at `rate`, rounded to the nearest (a half up), within
/// `bounds`: `span_ms × num / (1 000 × den)`. With 67 ms, 8 steps at 120 per second, 4 at
/// 60, 16 at 240, 10 at 144; with 33 ms, 4, 2, 8 and 5.
fn steps_for_span(span_ms: u32, rate: Rate, bounds: core::ops::RangeInclusive<u32>) -> u32 {
    let per = MS_PER_SECOND * u64::from(rate.den());
    let product = u64::from(span_ms) * u64::from(rate.num());
    // One more when the remainder is half the divisor or more: the nearest, a half up.
    let rest = product % per;
    let steps = product / per + u64::from(rest >= per - rest);
    u32::try_from(steps)
        .unwrap_or(u32::MAX)
        .clamp(*bounds.start(), *bounds.end())
}

/// The settings `frame.interpolation.blend_*`: the blend of the instants an output stage
/// shows when the case of its interpolation or its display changes, so that the image never
/// jumps.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.interpolation_blend_settings", version = 1, default)]
#[settings(domain = "frame.interpolation", group = none)]
pub struct FrameInterpolationBlendSettings {
    /// How long the blend lasts on screen, whatever the rate of the track: what its empty
    /// `blend_ticks` turns into steps.
    #[reflect(range(1..=10_000), unit = "ms")]
    #[setting(default = 67, machine = none,
              origin = "to_measure: bench/frame-pipeline (TM-F5: no jump of the instant shown when the case changes, at 60, 120, 144 and 240 per second); the blend of 8 steps at 120 steps a second, the default rate, which it leaves as it was",
              scope = output, sources = "project", writer = author,
              takes_effect = next_boundary)]
    pub blend_span_ms: u32,

    /// The steps the blend lasts. Empty (`{}` in a file, `null` in JSON): the rule `auto`,
    /// `blend_span_ms` turned into steps of the track whose image is drawn, rounded to the
    /// nearest, at least one.
    #[reflect(range(1..=1024), unit = "ticks")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the rule auto; a blend is what a person sees pass in time, so it lasts the same time on screen at any rate",
              scope = output, sources = "project", writer = author,
              takes_effect = next_boundary)]
    pub blend_ticks: Option<u32>,
}

impl FrameInterpolationBlendSettings {
    /// The steps of the blend for a track at `rate`: `blend_ticks` when written, its rule
    /// `auto` otherwise.
    pub fn ticks_at(&self, rate: Rate) -> u32 {
        self.blend_ticks
            .unwrap_or_else(|| steps_for_span(self.blend_span_ms, rate, Self::BLEND_TICKS_RANGE))
    }
}

/// The settings `frame.late.blend_*`: the blend that brings a placement presented late back
/// to the one the simulation published.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.late_settings", version = 1, default)]
#[settings(domain = "frame.late", group = none)]
pub struct FrameLateSettings {
    /// How long the blend lasts on screen, whatever the rate of the track: what its empty
    /// `blend_ticks` turns into steps.
    #[reflect(range(1..=10_000), unit = "ms")]
    #[setting(default = 33, machine = none,
              origin = "to_measure: bench/latence (TM-F5); the blend of 4 steps at 120 steps a second, the default rate, which it leaves as it was",
              scope = track, sources = "project", writer = author,
              takes_effect = next_boundary)]
    pub blend_span_ms: u32,

    /// The steps the blend lasts. Empty (`{}` in a file, `null` in JSON): the rule `auto`,
    /// `blend_span_ms` turned into steps of the track, rounded to the nearest, at least one.
    #[reflect(range(1..=256), unit = "ticks")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the rule auto; a blend is what a person sees pass in time, so it lasts the same time on screen at any rate",
              scope = track, sources = "project", writer = author,
              takes_effect = next_boundary)]
    pub blend_ticks: Option<u32>,
}

impl FrameLateSettings {
    /// The steps of the blend for a track at `rate`: `blend_ticks` when written, its rule
    /// `auto` otherwise.
    pub fn ticks_at(&self, rate: Rate) -> u32 {
        self.blend_ticks
            .unwrap_or_else(|| steps_for_span(self.blend_span_ms, rate, Self::BLEND_TICKS_RANGE))
    }
}

/// The settings `frame.wait.helper_*` of the wait with helpers, the way the conductor waits
/// under Windows and Xbox: the helpers sleep to the deadline and wake the conductor.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.wait_helper_settings", version = 1, default)]
#[settings(domain = "frame.wait", group = none)]
pub struct FrameWaitHelperSettings {
    /// The helper threads of the wait: one sleeps to the deadline under way, a second takes at
    /// once a deadline brought forward meanwhile.
    #[reflect(range(1..=4), unit = "count(threads)")]
    #[setting(default = 2, machine = none,
              origin = "to_measure: B1, the part Windows of prep-frame-attente; a third helper serves only when two deadlines brought forward follow each other in one sleep",
              sources = "platform", writer = author,
              takes_effect = reload(host, reason = "the helpers are made when the host builds the wait"))]
    pub helper_threads: u32,
}
