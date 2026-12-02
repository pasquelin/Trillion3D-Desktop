//! The settings a realization reads at the opening of a device for the parts of the layer that
//! watch the card: the table of the rings of reading back. Each default and each bound is
//! written once, here; `WatchOptions::max_rings` is the one place that applies them.

use core::num::NonZeroU32;

use t3dd_reflect::Reflect;
use t3dd_settings::Settings;

use crate::model::error::GpuError;
use crate::settings::memory::{setting_key, within};

/// Setting bound (gpu.readback.max_rings): `reasoning:` one ring at least, the one of the
/// opening.
pub(crate) const MAX_RINGS_LOWEST: u32 = 1;
/// Setting bound (gpu.readback.max_rings): `reasoning:` sixteen bytes a place, a table of a
/// mebibyte at most, reserved at the opening.
pub(crate) const MAX_RINGS_HIGHEST: u32 = 65_536;

/// The setting `gpu.readback.max_rings`.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.readback_settings", version = 1, default)]
#[settings(domain = "gpu.readback", group = none)]
pub struct GpuReadbackSettings {
    /// The rings of reading back a device holds alive at once: the places of its table,
    /// reserved at the opening; past it, a creation is refused (`gpu.table_full`).
    #[reflect(range(MAX_RINGS_LOWEST..=MAX_RINGS_HIGHEST), unit = "count(rings)")]
    #[setting(default = 64, machine = none,
              origin = "reasoning: six uses of a ring, one per use and per image in flight make 18 by default and 24 at most, and 64 leave 40 to the rings of a game",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the table of the rings is reserved at the opening"))]
    pub max_rings: u32,
}

/// What a realization reads at the opening of a device for the parts that watch the card: the
/// values of their settings, taken once by the module.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct WatchOptions {
    /// `gpu.readback.*`.
    pub readback: GpuReadbackSettings,
}

impl WatchOptions {
    /// The places of the table of the rings of reading back, `gpu.readback.max_rings`, checked
    /// against its range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the range of its declaration: only a
    /// code that fills these options by hand, without the registry, can give one.
    pub fn max_rings(&self) -> Result<NonZeroU32, GpuError> {
        let rings = within(
            GpuReadbackSettings::MAX_RINGS,
            GpuReadbackSettings::MAX_RINGS_RANGE,
            self.readback.max_rings,
        )?;
        NonZeroU32::new(rings).ok_or(GpuError::SettingOutOfRange {
            key: setting_key(GpuReadbackSettings::MAX_RINGS),
            value: 0,
            lowest: u64::from(MAX_RINGS_LOWEST),
            highest: u64::from(MAX_RINGS_HIGHEST),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rings_of_reading_back_are_checked_against_their_range() {
        let options = WatchOptions::default();
        assert_eq!(options.max_rings().map(NonZeroU32::get), Ok(64));
        let outside = WatchOptions {
            readback: GpuReadbackSettings { max_rings: 0 },
        };
        assert!(matches!(
            outside.max_rings(),
            Err(GpuError::SettingOutOfRange { value: 0, .. })
        ));
    }
}
