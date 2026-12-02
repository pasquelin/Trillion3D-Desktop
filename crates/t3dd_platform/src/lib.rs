//! Windowing and OS event pump.
//!
//! Work package P2. Design: `docs/design/presentation.md`.
//! It holds, so far, the band of the menu bar a header keeps free in the full screen of the
//! system, computed from values the boundary read ([`menu_band`], 16.15 (a)), and the plan of the
//! place of the buttons of the system in a row of the header, which the boundary follows
//! ([`button_plan`], 16.16 (a)).

pub mod button_plan;
pub mod menu_band;

pub use button_plan::{
    ButtonsOnRow, DetachedBarReading, DetachedBarValues, HeadDecision, HeadOnRow, HeadReadBack,
    HeadReading, HeadWriting, HeldBarReading, PlaceBack, PlaceKept, RectPt, SystemButtonsRow,
    TitleBarDecision, TitleBarReading, TitleBarWriting, button_group,
};
pub use menu_band::{BandSource, MenuBandReading, ReservedBand, reserved_menu_band};
