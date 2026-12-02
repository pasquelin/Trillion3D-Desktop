//! Windowing and OS event pump.
//!
//! Work package P2. Design: `docs/design/presentation.md`.
//! It holds, so far, the band of the menu bar a header keeps free in the full screen of the
//! system, computed from values the boundary read ([`menu_band`], 16.15 (a)).

pub mod menu_band;

pub use menu_band::{BandSource, MenuBandReading, ReservedBand, reserved_menu_band};
