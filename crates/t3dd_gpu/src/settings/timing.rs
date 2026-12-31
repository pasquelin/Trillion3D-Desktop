//! The settings of the times of the card (`gpu.timing.*`): how far back the history of the
//! times of presentation reaches, in milliseconds and in images; which ranges of timing the card
//! times; the size of the history of the ranges, in bytes, and how many ranges an image counts
//! in it; the outputs whose last image is kept; how often the clock of the card is calibrated
//! on the monotonic clock of the engine, the widest sample taken, how many samples a calibration
//! tries and the drift past which the stated period is taken back. The history of the times of
//! presentation of a surface takes its size here, at its creation; the history of the ranges, at
//! the opening of the device, then at a service point whenever its size changes. Each default and
//! each bound is written once, here.

use core::num::NonZeroU32;

use t3dd_base::{MS_PER_SECOND, noise::real};
use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::fact_names::DISPLAY_MAX_REFRESH_HZ;
use t3dd_settings::{FactView, SettingChoice, SettingSetValue, SettingValue, Settings};

use crate::device::GpuDevice;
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

/// Setting bound (gpu.timing.calibration_ms): `reasoning:` a hundredth of a second, past which a
/// calibration every image would cost more than the drift it corrects.
pub(crate) const CALIBRATION_MS_LOWEST: u32 = 10;
/// Setting bound (gpu.timing.calibration_ms): `reasoning:` ten minutes, past which the two
/// clocks may have drifted by more than a range of timing lasts.
pub(crate) const CALIBRATION_MS_HIGHEST: u32 = 600_000;

/// Setting bound (gpu.timing.ranges_per_image): `reasoning:` one range an image, its outer
/// pass alone.
pub(crate) const RANGES_PER_IMAGE_LOWEST: u32 = 1;
/// Setting bound (gpu.timing.ranges_per_image): `reasoning:` every range of a closer look at a
/// large image.
pub(crate) const RANGES_PER_IMAGE_HIGHEST: u32 = 1_024;

/// Setting bound (gpu.timing.range_history_bytes): `reasoning:` 64 KiB, some thirty images of
/// thirty-two ranges.
pub(crate) const RANGE_HISTORY_BYTES_LOWEST: u32 = 65_536;
/// Setting bound (gpu.timing.range_history_bytes): `reasoning:` 64 MiB, past which a history
/// of the ranges is a recording, which a capture of the profiler makes better.
pub(crate) const RANGE_HISTORY_BYTES_HIGHEST: u32 = 67_108_864;

/// Setting bound (gpu.timing.outputs): `reasoning:` one output, a window alone.
pub(crate) const OUTPUTS_LOWEST: u32 = 1;
/// Setting bound (gpu.timing.outputs): `reasoning:` the outputs a host of many views and
/// windows shows at once; each costs a scan of a few loads to the node of each output.
pub(crate) const OUTPUTS_HIGHEST: u32 = 64;

/// Setting bound (gpu.timing.calibration_max_deviation_ns): `reasoning:` a microsecond, a
/// reading of two clocks without a call into the kernel.
pub(crate) const CALIBRATION_MAX_DEVIATION_NS_LOWEST: u32 = 1_000;
/// Setting bound (gpu.timing.calibration_max_deviation_ns): `reasoning:` ten milliseconds, past
/// which a sample is wider than an image and aligns nothing.
pub(crate) const CALIBRATION_MAX_DEVIATION_NS_HIGHEST: u32 = 10_000_000;

/// Setting bound (gpu.timing.calibration_tries): `reasoning:` one sample, never taken again.
pub(crate) const CALIBRATION_TRIES_LOWEST: u32 = 1;
/// Setting bound (gpu.timing.calibration_tries): `reasoning:` each sample may go through the
/// kernel for tens of microseconds, at the service point: eight stay under a millisecond.
pub(crate) const CALIBRATION_TRIES_HIGHEST: u32 = 8;

/// Setting bound (gpu.timing.drift_tolerance_ppm): `reasoning:` ten parts per million, the
/// tolerance of a good quartz.
pub(crate) const DRIFT_TOLERANCE_PPM_LOWEST: u32 = 10;
/// Setting bound (gpu.timing.drift_tolerance_ppm): `reasoning:` ten percent, past which no clock
/// of a card runs and the measure is wrong.
pub(crate) const DRIFT_TOLERANCE_PPM_HIGHEST: u32 = 100_000;

/// Fixed (format): the setting of the ceiling of the rate of the images, in hertz.
const IMAGE_RATE_CEILING: &str = "frame.history.image_rate_ceiling_hz";

/// The settings `gpu.timing.*`.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.timing_settings", version = 1, default)]
#[settings(domain = "gpu.timing", group = none)]
pub struct GpuTimingSettings {
    /// How far back the histories of the times reach, whatever the rate of the images: the
    /// times of presentation of each surface, and the ranges of timing of the card, through
    /// `gpu.timing.history_images`. Runs at once: what `history_images` takes.
    #[reflect(range(HISTORY_MS_LOWEST..=HISTORY_MS_HIGHEST), unit = "ms")]
    #[setting(default = 2_000, machine = none,
              origin = "reasoning: two seconds of history, what a profiler shows at a glance",
              sources = "project, platform, user, session", writer = author)]
    pub history_ms: u32,

    /// The images of the history: `gpu.timing.history_ms` × the highest rate of the displays
    /// read, else the ceiling of the rate of the images (`frame.history.image_rate_ceiling_hz`),
    /// ÷ 1 000. Runs at once: the size of the history of the times of presentation of each
    /// surface made from then on, which a surface takes at its creation and keeps to its end
    /// (one made before keeps its own); full, the oldest time is replaced and counted. Times
    /// `gpu.timing.ranges_per_image`, the places of the history of the ranges of timing of the
    /// device, resized at the service point it asks when it changes (the rate of the displays
    /// moved), at most `gpu.timing.range_history_bytes`; the bound of `images` in
    /// `gpu.timing.get`.
    #[reflect(range(HISTORY_IMAGES_LOWEST..=HISTORY_IMAGES_HIGHEST), unit = "count(images)")]
    #[setting(default = derived(history_images_setting_rule,
                                reads = [DISPLAY_MAX_REFRESH_HZ, IMAGE_RATE_CEILING,
                                         GpuTimingSettings::HISTORY_MS_NAME]),
              origin = "reasoning: the history in milliseconds at the highest rate the images may take, never a rate assumed",
              sources = "project, platform, user, session", writer = author)]
    pub history_images: u32,

    /// Which ranges of timing the card times: none (`off`), the outer range of each pass
    /// (`passes`), or every range a tape opens, nested ones included (`labels`).
    #[setting(default = TimingScopes::Passes, machine = none,
              origin = "reasoning: one range per pass names where the time of the card goes at two timestamps a pass; the nested ranges are for a closer look; to_measure: B-GPU-11",
              sources = "project, platform, user, session", writer = author)]
    pub scopes: TimingScopes,

    /// Cuts each render pass where a range of timing begins or ends between two of its draws, so
    /// that each effect drawn in the same pass gets its own time on a card that dates nothing inside
    /// a render pass (a card by tiles). For a measure alone: each cut stores then loads the targets
    /// of the pass again, so the image costs more while this is on, and the total is not the one
    /// of the game. Off, such a range is not timed, and `gpu.timing.get` says why. No effect on a card
    /// that times whole submissions alone. A range nested in that of its pass counts only while
    /// `gpu.timing.scopes` is `labels`. Read by the
    /// passes recorded from then on; a frame graph records its kept passes again at its next image.
    #[setting(default = false, machine = none,
              origin = "reasoning: a store and a load of every target at each cut, a cost no game pays for its times; lit for a measure alone",
              sources = "project, platform, user, session", writer = author)]
    pub split_passes: bool,

    /// How often the clock of the card is calibrated on the monotonic clock of the engine, at
    /// the service point of the module: the times of the card are brought to the engine's clock
    /// by the last two calibrations.
    #[reflect(range(CALIBRATION_MS_LOWEST..=CALIBRATION_MS_HIGHEST), unit = "ms")]
    #[setting(default = 1_000, machine = none,
              origin = "reasoning: the two clocks drift slowly, a calibration a second keeps the timelines aligned; to_measure: the drift the test of time of gpu-L7 measures",
              sources = "project, platform, user, session", writer = author)]
    pub calibration_ms: u32,

    /// The ranges of timing an image counts in the history of the ranges: that history holds
    /// `gpu.timing.history_images` × this many ranges, 56 bytes each, at most
    /// `gpu.timing.range_history_bytes`; an image with more pushes out older ones sooner,
    /// counted by nothing (a view, not a log).
    #[reflect(range(RANGES_PER_IMAGE_LOWEST..=RANGES_PER_IMAGE_HIGHEST), unit = "count(ranges)")]
    #[setting(default = 32, machine = none,
              origin = "reasoning: the outer ranges of the passes of a full image (depth, shadows, lighting, translucency, effects) count in tens; to_measure: B-GPU-11",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the images the history of the ranges holds are counted at the opening of the device"))]
    pub ranges_per_image: u32,

    /// The ceiling of safety of the history of the ranges of timing of the card, in bytes, 56 a
    /// place (the range, six words, and its sequence): the history takes
    /// `gpu.timing.history_images` × `gpu.timing.ranges_per_image` places, and never more than
    /// this; a size it cuts is counted (`history_cuts`) and said by `gpu.status` and
    /// `gpu.timing.get` (`history_capped`). Applied at the next service point.
    #[reflect(range(RANGE_HISTORY_BYTES_LOWEST..=RANGE_HISTORY_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = 8_388_608, machine = none,
              origin = "reasoning: eight mebibytes, twice the history of two seconds of 32 ranges at the 1 000 Hz the rule counts without a display read (3.6 MB): a ceiling of safety, never the size; to_measure: B-GPU-11",
              sources = "project, platform, user, session", writer = author)]
    pub range_history_bytes: u32,

    /// The outputs whose last image timed is kept, one place each, for the time of the card
    /// each output deposits in its images; past it, the place written the longest ago is taken
    /// again, and counted.
    #[reflect(range(OUTPUTS_LOWEST..=OUTPUTS_HIGHEST), unit = "count(outputs)")]
    #[setting(default = 8, machine = none,
              origin = "reasoning: an editor shows a few views and windows at once; each place costs a few loads to the node of each output",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the places of the outputs are made at the opening of the device"))]
    pub outputs: u32,

    /// The widest sample of the two clocks a calibration takes, in nanoseconds: a wider one is
    /// taken again, up to `gpu.timing.calibration_tries` samples, then left, the calibration
    /// before kept, and counted; the next try waits `gpu.timing.calibration_ms`.
    #[reflect(range(CALIBRATION_MAX_DEVIATION_NS_LOWEST..=CALIBRATION_MAX_DEVIATION_NS_HIGHEST), unit = "ns")]
    #[setting(default = 100_000, machine = none,
              origin = "reasoning: a reading of the clock of a card may go through the kernel and last tens of microseconds; a tenth of a millisecond leaves an error under a hundredth of an image at 120 Hz; to_measure: B-GPU-11",
              sources = "project, platform, user, session", writer = author)]
    pub calibration_max_deviation_ns: u32,

    /// The samples a calibration takes at most to find one no wider than
    /// `gpu.timing.calibration_max_deviation_ns`, at the service point.
    #[reflect(range(CALIBRATION_TRIES_LOWEST..=CALIBRATION_TRIES_HIGHEST), unit = "count(samples)")]
    #[setting(default = 2, machine = none,
              origin = "reasoning: a sample made wide by the thread taken off its core between the two readings is narrow at the next one; a second sample catches that case, a third rarely helps; to_measure: B-GPU-11",
              sources = "project, platform, user, session", writer = author)]
    pub calibration_tries: u32,

    /// The drift of the measured period from the stated one, in parts per million, past which
    /// the measure is taken for wrong and the stated period is taken back, and counted.
    #[reflect(range(DRIFT_TOLERANCE_PPM_LOWEST..=DRIFT_TOLERANCE_PPM_HIGHEST), unit = "count(ppm)")]
    #[setting(default = 1_000, machine = none,
              origin = "reasoning: the clocks of cards stay within some hundred parts per million of their stated period; a thousand leaves room for the noise of two samples a second apart; to_measure: B-GPU-11",
              sources = "project, platform, user, session", writer = author)]
    pub drift_tolerance_ppm: u32,
}

/// Which ranges of timing the card times (`gpu.timing.scopes`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "gpu.timing_scopes_choice")]
pub enum TimingScopes {
    /// None: the ranges a tape opens are read and dropped.
    Off,
    /// The outer range of each pass: a range opened inside another is dropped.
    #[default]
    Passes,
    /// Every range, nested ones included.
    Labels,
}

impl TimingScopes {
    /// Whether a range opened at `depth` ranges inside others is kept.
    #[inline]
    pub(crate) const fn keeps(self, depth: u32) -> bool {
        match self {
            Self::Off => false,
            Self::Passes => depth == 0,
            Self::Labels => true,
        }
    }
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

    /// The ranges the history keeps per image, `gpu.timing.ranges_per_image`, checked against
    /// its range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` outside its range.
    pub(crate) fn ranges_per_image(&self) -> Result<NonZeroU32, GpuError> {
        let ranges = within(
            Self::RANGES_PER_IMAGE,
            Self::RANGES_PER_IMAGE_RANGE,
            self.ranges_per_image,
        )?;
        // The lowest bound is one: never zero once inside.
        Ok(NonZeroU32::new(ranges).unwrap_or(NonZeroU32::MIN))
    }

    /// The most places of the history of the ranges: `gpu.timing.range_history_bytes` ÷ the
    /// bytes of a place, checked against its range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` outside its range.
    pub(crate) fn range_history_ceiling(&self) -> Result<usize, GpuError> {
        let bytes = within(
            Self::RANGE_HISTORY_BYTES,
            Self::RANGE_HISTORY_BYTES_RANGE,
            self.range_history_bytes,
        )?;
        Ok(crate::retire::widen(bytes) / crate::timing::RANGE_PLACE_BYTES)
    }

    /// The places of the outputs, `gpu.timing.outputs`, checked against its range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` outside its range.
    pub(crate) fn outputs(&self) -> Result<u32, GpuError> {
        within(Self::OUTPUTS, Self::OUTPUTS_RANGE, self.outputs)
    }

    /// The widest sample, `gpu.timing.calibration_max_deviation_ns`, checked against its range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` outside its range.
    pub(crate) fn calibration_max_deviation_ns(&self) -> Result<u32, GpuError> {
        within(
            Self::CALIBRATION_MAX_DEVIATION_NS,
            Self::CALIBRATION_MAX_DEVIATION_NS_RANGE,
            self.calibration_max_deviation_ns,
        )
    }

    /// The samples of a calibration, `gpu.timing.calibration_tries`, checked against its range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` outside its range.
    pub(crate) fn calibration_tries(&self) -> Result<u32, GpuError> {
        within(
            Self::CALIBRATION_TRIES,
            Self::CALIBRATION_TRIES_RANGE,
            self.calibration_tries,
        )
    }

    /// The tolerance of the drift, `gpu.timing.drift_tolerance_ppm`, checked against its range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` outside its range.
    pub(crate) fn drift_tolerance_ppm(&self) -> Result<u32, GpuError> {
        within(
            Self::DRIFT_TOLERANCE_PPM,
            Self::DRIFT_TOLERANCE_PPM_RANGE,
            self.drift_tolerance_ppm,
        )
    }

    /// How often the clock of the card is calibrated, `gpu.timing.calibration_ms`, checked
    /// against its range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` outside its range.
    pub(crate) fn calibration_ms(&self) -> Result<u32, GpuError> {
        within(
            Self::CALIBRATION_MS,
            Self::CALIBRATION_MS_RANGE,
            self.calibration_ms,
        )
    }
}

/// Carries a change of the settings `gpu.timing.*` to the times of the open `device`: at the
/// service point of the module, once per change; the next service point reads it. A size of the
/// history of the ranges asked anew (`history_images`, `range_history_bytes`) asks that service
/// point of the module, so that an engine at rest resizes the history, and says its cut, without
/// waiting for other work.
pub(crate) fn carry_timing_setting(device: &GpuDevice, values: &dyn SettingSetValue) {
    if let Some(timing) = value_as::<GpuTimingSettings>(values)
        && device.timing.carry(timing)
    {
        device.objects.ask_service();
    }
}

/// `gpu.timing.history_images` on `history_ms` milliseconds at `rate_hz` images a second,
/// within the bounds.
pub(crate) fn history_images_of(history_ms: u32, rate_hz: f64) -> u32 {
    let images = f64::from(history_ms) * rate_hz.max(0.0) / real(MS_PER_SECOND);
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
    f64::from(t3dd_base::saturated_u32_of(count))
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
        .setting_u32(GpuTimingSettings::HISTORY_MS_NAME)
        .unwrap_or(GpuTimingSettings::HISTORY_MS_DEFAULT);
    let rate = rate_of(view, DISPLAY_MAX_REFRESH_HZ)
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
    const READS: &[&str] = &[
        DISPLAY_MAX_REFRESH_HZ,
        IMAGE_RATE_CEILING,
        GpuTimingSettings::HISTORY_MS_NAME,
    ];

    #[test]
    fn history_images_follows_the_fact_then_the_bound() {
        // The fact published: two seconds at 240 Hz.
        let mut facts = FactSet::new();
        facts.set(DISPLAY_MAX_REFRESH_HZ, FactValue::Float(240.0));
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
