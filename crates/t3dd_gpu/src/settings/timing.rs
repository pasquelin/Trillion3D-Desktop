//! The settings of the times of the card (`gpu.timing.*`): how far back the history of the
//! times reaches, in milliseconds and in images. The history of the times of presentation of a
//! surface takes its size here, at its creation. Each default and each bound is written once,
//! here.

use core::num::NonZeroU32;

use t3dd_reflect::Reflect;
use t3dd_settings::{FactView, SettingValue, Settings};

use crate::model::error::GpuError;
use crate::settings::memory::within;

/// Setting bound (gpu.timing.history_ms): `reasoning:` a tenth of a second, a few images.
pub(crate) const HISTORY_MS_LOWEST: u32 = 100;
/// Setting bound (gpu.timing.history_ms): `reasoning:` ten minutes, past which a history is a
/// recording, not a view.
pub(crate) const HISTORY_MS_HIGHEST: u32 = 600_000;
/// Setting bound (gpu.timing.history_images): `reasoning:` eight images, the least a view of
/// the times shows.
pub(crate) const HISTORY_IMAGES_LOWEST: u32 = 8;
/// Setting bound (gpu.timing.history_images): `reasoning:` a mebi-image, some tens of
/// mebibytes of times at most.
pub(crate) const HISTORY_IMAGES_HIGHEST: u32 = 1_048_576;
/// Setting default (gpu.timing.history_images): the highest rate of the images, in hertz, the
/// rule counts while no set declares `frame.history.image_rate_ceiling_hz`, a commented copy of
/// the default of that ceiling; read by the rule alone, and gone once the ceiling is declared.
pub const HISTORY_RATE_UNTIL_CEILING: u32 = 1_000;

/// Fixed (format): the fact of the highest rate of the displays read, in hertz.
const DISPLAY_MAX_REFRESH: &str = "display.max_refresh_hz";
/// Fixed (format): the setting of the ceiling of the rate of the images, in hertz.
const IMAGE_RATE_CEILING: &str = "frame.history.image_rate_ceiling_hz";
/// Fixed (format): the history in milliseconds, which the rule of the images reads.
const HISTORY_MS: &str = "gpu.timing.history_ms";
/// Fixed (math): milliseconds a second.
const MS_PER_SECOND: u32 = 1_000;

/// The settings `gpu.timing.*`.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.timing_settings", version = 1, default)]
#[settings(domain = "gpu.timing", group = none)]
pub struct GpuTimingSettings {
    /// How far back the history of the times reaches.
    #[reflect(range(HISTORY_MS_LOWEST..=HISTORY_MS_HIGHEST), unit = "ms")]
    #[setting(default = 2_000, machine = none,
              origin = "reasoning: two seconds of history, what a profiler shows at a glance",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(resource("surface"), reason = "a surface takes the size of its history at its creation and keeps it"))]
    pub history_ms: u32,

    /// The images of the history: `gpu.timing.history_ms` × the highest rate of the displays
    /// read, else the ceiling of the rate of the images (`frame.history.image_rate_ceiling_hz`),
    /// ÷ 1 000; also the size of the history of the times of presentation of each surface,
    /// taken at its creation; full, the oldest time is replaced and counted.
    #[reflect(range(HISTORY_IMAGES_LOWEST..=HISTORY_IMAGES_HIGHEST), unit = "count(images)")]
    #[setting(default = derived(history_images_setting_rule,
                                reads = ["display.max_refresh_hz", "frame.history.image_rate_ceiling_hz",
                                         "gpu.timing.history_ms"]),
              origin = "reasoning: the history in milliseconds at the highest rate the images may take, never a rate assumed",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(resource("surface"), reason = "a surface takes the size of its history at its creation and keeps it"))]
    pub history_images: u32,
}

impl GpuTimingSettings {
    /// The size of the history of the times of a surface made now, checked against its range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` outside its range.
    pub fn history_images(&self) -> Result<NonZeroU32, GpuError> {
        let images = within(
            Self::HISTORY_IMAGES,
            Self::HISTORY_IMAGES_RANGE,
            self.history_images,
        )?;
        // The lowest bound is eight: never zero once inside.
        Ok(NonZeroU32::new(images).unwrap_or(NonZeroU32::MIN))
    }
}

/// `gpu.timing.history_images` on `history_ms` milliseconds at `rate_hz` images a second,
/// within the bounds.
pub(crate) fn history_images_of(history_ms: u32, rate_hz: f64) -> u32 {
    let images = f64::from(history_ms) * rate_hz.max(0.0) / f64::from(MS_PER_SECOND);
    let images = if images.is_finite() && images < f64::from(HISTORY_IMAGES_HIGHEST) {
        // Within the range of a u32 here: the cast keeps its whole part.
        images.ceil() as u32
    } else {
        HISTORY_IMAGES_HIGHEST
    };
    images.clamp(HISTORY_IMAGES_LOWEST, HISTORY_IMAGES_HIGHEST)
}

/// A count of hertz as a real number; past what a `u32` holds, its highest.
fn hertz(count: u64) -> f64 {
    f64::from(u32::try_from(count).unwrap_or(u32::MAX))
}

/// A rate `name` names, read as a setting, then, no set declaring it, as a fact; a count or a
/// real number of hertz.
fn rate_of(view: &FactView<'_>, name: &str) -> Option<f64> {
    let setting = view
        .setting(name)
        .and_then(|value| value.as_float().or_else(|| value.as_unsigned().map(hertz)));
    setting
        .or_else(|| view.float(name))
        .or_else(|| view.unsigned(name).map(hertz))
        .filter(|hz| *hz > 0.0)
}

/// `gpu.timing.history_images` on what the view reads, in this order: the fact
/// `display.max_refresh_hz`; else `frame.history.image_rate_ceiling_hz`; else
/// `HISTORY_RATE_UNTIL_CEILING`. `gpu.timing.history_ms` absent, its default.
pub(crate) fn history_images_rule(view: &FactView<'_>) -> u32 {
    let history_ms = view
        .setting(HISTORY_MS)
        .and_then(SettingValue::as_unsigned)
        .and_then(|ms| u32::try_from(ms).ok())
        .unwrap_or(GpuTimingSettings::HISTORY_MS_DEFAULT);
    let rate = rate_of(view, DISPLAY_MAX_REFRESH)
        .or_else(|| rate_of(view, IMAGE_RATE_CEILING))
        .unwrap_or(f64::from(HISTORY_RATE_UNTIL_CEILING));
    history_images_of(history_ms, rate)
}

/// `gpu.timing.history_images` as a default derived from what it reads.
fn history_images_setting_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(u64::from(history_images_rule(view)))
}

#[cfg(test)]
mod tests {
    use t3dd_settings::{FactSet, FactValue};

    use super::*;

    /// What the rule reads, as facts: the names no set declares read so.
    const READS: &[&str] = &[DISPLAY_MAX_REFRESH, IMAGE_RATE_CEILING, HISTORY_MS];

    #[test]
    fn history_images_follows_the_fact_then_the_bound() {
        // The fact published: two seconds at 240 Hz.
        let mut facts = FactSet::new();
        facts.set(DISPLAY_MAX_REFRESH, FactValue::Float(240.0));
        facts.set(IMAGE_RATE_CEILING, FactValue::Unsigned(4_000));
        assert_eq!(history_images_rule(&FactView::of_facts(&facts, READS)), 480);
        // The fact absent, the ceiling given at 4 000: the history follows it.
        let mut facts = FactSet::new();
        facts.set(IMAGE_RATE_CEILING, FactValue::Unsigned(4_000));
        assert_eq!(
            history_images_rule(&FactView::of_facts(&facts, READS)),
            8_000
        );
        // Both absent: the constant, the default of the ceiling.
        let facts = FactSet::new();
        assert_eq!(
            history_images_rule(&FactView::of_facts(&facts, READS)),
            2_000
        );
        assert_eq!(GpuTimingSettings::default().history_images, 2_000);
        // Within the bounds.
        assert_eq!(history_images_of(100, 1.0), HISTORY_IMAGES_LOWEST);
        assert_eq!(
            history_images_of(HISTORY_MS_HIGHEST, f64::MAX),
            HISTORY_IMAGES_HIGHEST
        );
    }
}
