//! The settings of the presentation, each declared once with its default, its bounds, its sources
//! and when it takes effect (`docs/design/presentation.md` §9; `reglages.md` §3.3).

mod base;

pub use base::{
    FailurePolicy, InFlightChoice, LayerImagesChoice, MOST_IN_FLIGHT, OccludedPolicy,
    PresentBaseSettings, PresentOutputSettings,
};

impl InFlightChoice {
    /// The images in flight it gives: `auto` one, until the rule that switches lands.
    pub fn images(self) -> u32 {
        match self {
            Self::Auto | Self::One => 1,
            Self::Two => MOST_IN_FLIGHT,
        }
    }
}

/// Fixed (format): the images the choice `two` names.
const TWO: u32 = 2;

/// Fixed (format): the images the choice `three` names.
const THREE: u32 = 3;

impl LayerImagesChoice {
    /// The images of the layer for `in_flight` images in flight.
    pub fn images(self, in_flight: u32) -> u32 {
        match self {
            Self::Auto => in_flight.saturating_add(1),
            Self::Two => TWO,
            Self::Three => THREE,
        }
    }
}
