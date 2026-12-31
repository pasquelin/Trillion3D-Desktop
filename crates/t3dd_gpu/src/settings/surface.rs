//! The settings of the surfaces of presentation (`gpu.surface.*`): the path that brings the
//! output image into the acquired image, and the records of the table of the surfaces of a
//! device. Each default and each bound is written once, here.

use core::num::NonZeroU32;

use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::{FactView, SettingChoice, SettingSetValue, SettingValue, Settings};

use crate::device::GpuDevice;
use crate::model::error::GpuError;
use crate::settings::memory::within;
use crate::settings::metal::{GpuMetalTimesSettings, PresentedTimes};
use crate::settings::timing::GpuTimingSettings;

/// How the output image enters the acquired image (`gpu.surface.final_copy`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "gpu.final_copy_choice")]
#[setting_choice(table, read, byte, crate)]
pub enum FinalCopyChoice {
    /// What the caller says it will do (`SurfaceDesc::wants`), then `copy`, then `compose`,
    /// each tried once.
    #[default]
    Auto,
    /// A pass of rendering whose target is the acquired image.
    Compose,
    /// A copy of the output image into the acquired image.
    Copy,
    /// The rendering into the acquired image itself.
    Direct,
}

/// Setting default (gpu.surface.max): the windows the rule counts when it reads no `window.max`,
/// a commented copy of the default `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` gives that setting. The setting is declared,
/// by the window module (`t3dd_platform`), which this crate does not see: a host that carries no
/// window module, and the registries of this crate's own tests, declare no `window.max`, and the
/// rule counts this many. Read by the rule alone.
pub const WINDOWS_UNTIL_DECLARED: u32 = 16;
/// Setting default (gpu.surface.max): the surfaces a window takes, its own and one more, of a
/// runtime or off screen (a headset shown in the window, a preview).
pub const SURFACES_PER_WINDOW: u32 = 2;
/// Setting bound (gpu.surface.max): `reasoning:` one surface, a window alone.
pub(crate) const SURFACE_MAX_LOWEST: u32 = 1;
/// Setting bound (gpu.surface.max): `reasoning:` a table of some hundred kibibytes at most,
/// reserved at the opening.
pub(crate) const SURFACE_MAX_HIGHEST: u32 = 1_024;

/// Fixed (format): the key of the most windows, which the rules of `gpu.surface.max` and of the
/// reserves of the tapes read: the module `window` declares it, which this crate does not see;
/// the presentation, which sees both, checks at compile time that it is the name declared.
pub const WINDOW_MAX: &str = "window.max";

/// The settings `gpu.surface.*`.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.surface_settings", version = 1, default)]
#[settings(domain = "gpu.surface", group = none)]
pub struct GpuSurfaceSettings {
    /// How the output image enters the acquired image: `compose` (a pass of rendering whose
    /// target is the acquired image), `copy` (a copy, the first preview), `direct` (the
    /// rendering into the acquired image itself, where the acquisition never waits); `auto`
    /// takes what the caller says it will do, then `copy`, then `compose`.
    #[setting(default = FinalCopyChoice::Auto, machine = none,
              origin = "to_measure: bench/gpu-presentation-copie",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(resource("surface"), reason = "a path changes the setting of the layer and the format of the output image: the surface is made again off the image"))]
    pub final_copy: FinalCopyChoice,

    /// The surfaces a device holds at once: the records of its table, reserved at the opening;
    /// past it, a creation is refused (`gpu.table_full`).
    #[reflect(range(SURFACE_MAX_LOWEST..=SURFACE_MAX_HIGHEST), unit = "count(surfaces)")]
    #[setting(default = derived(surface_max_setting_rule, reads = [WINDOW_MAX]),
              origin = "reasoning: one surface per window, plus one of a runtime or off screen per window",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the table of the surfaces is reserved at the opening"))]
    pub max: u32,
}

/// `gpu.surface.max` on the windows `windows`, `window.max`: `SURFACES_PER_WINDOW` surfaces a
/// window, within the bounds.
pub(crate) fn surface_max_of(windows: u64) -> u32 {
    let surfaces = windows.saturating_mul(u64::from(SURFACES_PER_WINDOW));
    u32::try_from(surfaces)
        .unwrap_or(SURFACE_MAX_HIGHEST)
        .clamp(SURFACE_MAX_LOWEST, SURFACE_MAX_HIGHEST)
}

/// `gpu.surface.max` on what the view reads: `window.max`, as a setting or, no set of the host
/// declaring it, as a fact; absent, `WINDOWS_UNTIL_DECLARED`.
pub(crate) fn surface_max_rule(view: &FactView<'_>) -> u32 {
    let windows = view
        .setting_unsigned(WINDOW_MAX)
        .or_else(|| view.unsigned(WINDOW_MAX))
        .unwrap_or(u64::from(WINDOWS_UNTIL_DECLARED));
    surface_max_of(windows)
}

/// `gpu.surface.max` as a default derived from what it reads.
fn surface_max_setting_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(u64::from(surface_max_rule(view)))
}

/// What a device reads of the settings of its surfaces at its opening: the size of its table,
/// and the values a creation of a surface reads, carried to the table while the module runs.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct SurfaceOptions {
    /// `gpu.surface.*`.
    pub surface: GpuSurfaceSettings,
    /// `gpu.timing.*`.
    pub timing: GpuTimingSettings,
    /// `gpu.metal.presented_times`.
    pub metal: GpuMetalTimesSettings,
}

impl SurfaceOptions {
    /// The records of the table of the surfaces, `gpu.surface.max`, checked against its range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` outside its range.
    pub fn max_surfaces(&self) -> Result<NonZeroU32, GpuError> {
        let max = within(
            GpuSurfaceSettings::MAX,
            GpuSurfaceSettings::MAX_RANGE,
            self.surface.max,
        )?;
        // The lowest bound is one: never zero once inside.
        Ok(NonZeroU32::new(max).unwrap_or(NonZeroU32::MIN))
    }

    /// The size of the history of the times of a surface made now,
    /// `gpu.timing.history_images`, checked against its range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` outside its range.
    pub fn history_images(&self) -> Result<NonZeroU32, GpuError> {
        self.timing.history_images()
    }

    /// What a realization under Metal keeps of the presented images, `gpu.metal.presented_times`.
    pub fn presented_times(&self) -> PresentedTimes {
        self.metal.presented_times
    }
}

/// Carries a change of `gpu.surface.final_copy`, of `gpu.timing.history_images` or of
/// `gpu.metal.presented_times` to the table of the surfaces of the open `device`: at the
/// service point of the module, once per change; the next creation or configuration of a
/// surface reads it.
pub(crate) fn carry_surface_setting(device: &GpuDevice, values: &dyn SettingSetValue) {
    let table = &device.surfaces;
    if let Some(surface) = value_as::<GpuSurfaceSettings>(values) {
        table.set_final_copy(surface.final_copy);
    }
    if let Some(timing) = value_as::<GpuTimingSettings>(values) {
        table.set_history_images(timing.history_images);
    }
    if let Some(metal) = value_as::<GpuMetalTimesSettings>(values) {
        table.set_presented_times(metal.presented_times);
    }
}

#[cfg(test)]
mod tests {
    use t3dd_settings::{FactSet, FactValue};

    use super::*;

    #[test]
    fn the_surfaces_follow_the_windows() {
        // Nothing read: the windows until declared, two surfaces each.
        let facts = FactSet::new();
        let view = FactView::of_facts(&facts, &[WINDOW_MAX]);
        assert_eq!(
            surface_max_rule(&view),
            WINDOWS_UNTIL_DECLARED * SURFACES_PER_WINDOW
        );
        assert_eq!(
            GpuSurfaceSettings::default().max,
            WINDOWS_UNTIL_DECLARED * SURFACES_PER_WINDOW
        );
        // Read: two surfaces a window, within the bounds.
        let mut facts = FactSet::new();
        facts.set(WINDOW_MAX, FactValue::Unsigned(3));
        assert_eq!(
            surface_max_rule(&FactView::of_facts(&facts, &[WINDOW_MAX])),
            6
        );
        assert_eq!(surface_max_of(u64::MAX), SURFACE_MAX_HIGHEST);
        assert_eq!(surface_max_of(0), SURFACE_MAX_LOWEST);
    }
}
