//! The settings `present.final.*`: how the final pass turns the image of the engine, in linear
//! light, into the colours of the screen
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/024-presentation-api-publique.md`
//! PF.12). They stay with `present`, which holds the outputs: the module of the pass reads them there.

use t3dd_reflect::Reflect;
use t3dd_settings::Settings;

/// `present.final.tone_curve`: how the highlights of an image reach the range of the screen.
#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Debug,
    Default,
    t3dd_settings::SettingChoice,
    t3dd_reflect::Reflect,
)]
#[reflect(name = "present.final.tone_curve_choice")]
#[setting_choice(table, read, byte, crate)]
pub enum ToneCurve {
    /// The neutral curve of Khronos: a painted colour stays as its author painted it, the
    /// highlights are softened.
    #[default]
    Neutral,
    /// No curve: what is brighter than the screen is cut, for a diagnosis.
    None,
}

impl ToneCurve {
    /// Its name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::None => "none",
        }
    }
}

/// `present.final.stretch_filter`: how an image smaller or larger than the screen is stretched to it.
#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Debug,
    Default,
    t3dd_settings::SettingChoice,
    t3dd_reflect::Reflect,
)]
#[reflect(name = "present.final.stretch_filter_choice")]
#[setting_choice(table, read, byte, crate)]
pub enum StretchFilter {
    /// Each pixel mixes the texels around it: no step, a little blur.
    #[default]
    Smooth,
    /// Each pixel takes the nearest texel: sharp squares, for pixel art.
    Sharp,
}

/// The settings `present.final.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "present.final_settings", version = 1, default)]
#[settings(domain = "present.final", group = none)]
pub struct PresentFinalSettings {
    /// How the highlights of the image reach the range of the screen: `neutral` softens them and
    /// keeps the painted colours, `none` cuts them.
    #[setting(default = ToneCurve::Neutral, machine = none,
              origin = "standard: Khronos PBR Neutral, the curve made to show the colour of an object as it was painted",
              sources = "project, user, session", writer = author)]
    pub tone_curve: ToneCurve,

    /// Whether the final image is dithered: a fixed pattern of half a step at most, so that a slow
    /// gradient shows no band on a screen of 8 bits.
    #[setting(default = true, machine = none,
              origin = "reasoning: a gradient without bands at 8 bits",
              sources = "project, user, session", writer = author)]
    pub dither: bool,

    /// How an image drawn smaller or larger than the screen is stretched to it: `smooth` mixes the
    /// texels, `sharp` keeps each one a clean square, for pixel art. An image drawn at the size of the
    /// screen is the same with both.
    #[setting(default = StretchFilter::Smooth, machine = none,
              origin = "reasoning: an image of a scene drawn smaller shows no step; a game of large pixels asks the other one",
              sources = "project, user, session", writer = player)]
    pub stretch_filter: StretchFilter,
}
