//! The settings of the set `gpu.metal` read by a surface: what a realization under Metal keeps
//! of the presented images until their time. Without effect off Metal, where the other APIs
//! give their times without keeping an image.

use t3dd_reflect::Reflect;
use t3dd_settings::{SettingChoice, Settings};

/// What a realization under Metal keeps of a presented image (`gpu.metal.presented_times`),
/// given to `create_surface`; the other realizations ignore it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "gpu.presented_times_choice")]
pub enum PresentedTimes {
    /// The presented images are kept until their time, which the API then gives.
    #[default]
    Keep,
    /// No image kept after its batch: the time given is the target time or that of the link,
    /// said estimated.
    Estimate,
}

impl PresentedTimes {
    /// Fixed (structure): every choice, in the order of the variants.
    pub(crate) const ALL: [Self; 2] = [Self::Keep, Self::Estimate];
}

/// The setting `gpu.metal.presented_times`.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.metal_times_settings", version = 1, default)]
#[settings(domain = "gpu.metal", group = none)]
pub struct GpuMetalTimesSettings {
    /// Whether a realization under Metal keeps each presented image until its time (`keep`),
    /// or gives the target time, said estimated (`estimate`); without effect off Metal.
    #[setting(default = PresentedTimes::Keep, machine = none,
              origin = "to_measure: bench/pacing, the keeping against none",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "a surface takes it at its creation"))]
    pub presented_times: PresentedTimes,
}
