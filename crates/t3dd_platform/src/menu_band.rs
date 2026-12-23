//! The band of the menu bar a header keeps free in the full screen of the system
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` 16.3 (c) and 16.15 (a)).
//!
//! The boundary with the system only reads: what the screen and the window say, copied by the
//! caller into a [`MenuBandReading`]. Everything decided about the band is decided here, in one
//! pure function, [`reserved_menu_band`]: it takes numbers already read and gives numbers. It
//! reads nothing, writes nothing, allocates nothing and cannot fail; it is the same on every
//! target, so its test runs everywhere.

/// What the system gave about the band of the menu bar, copied by the caller from the reading of
/// the boundary; nothing in it is decided.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MenuBandReading {
    /// The window carries the style of the full screen.
    pub full_screen: bool,
    /// The top of the window's screen minus the top of the window, points, raw (ignored outside
    /// full screen).
    pub left_by_system_pt: f64,
    /// The height of the menu bar the main menu reports, in the unit the system reports (taken as
    /// points, as seen on the machine; `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` 16.12 (e)).
    pub menu_bar_reported: f64,
    /// The top inset of the safe area of the screen, points (zero without a housing of a camera).
    pub safe_top_pt: f64,
    /// The backing scale of the screen.
    pub scale: f64,
}

/// Where the height of a reserved band comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BandSource {
    /// The window is not in full screen: nothing is reserved.
    NotFullScreen,
    /// The system already leaves the band (a screen with a housing of a camera, or a room left
    /// above the window at least as high as the menu bar): nothing is reserved by us.
    System,
    /// The menu bar seen on this screen out of full screen, kept by the caller.
    Seen,
    /// The height the main menu reports.
    Reported,
    /// The last height of the menu bar found, kept by the caller.
    Last,
    /// No height of the menu bar is known: nothing is reserved.
    Unknown,
}

/// The band a header keeps free above itself, and where its height comes from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReservedBand {
    /// The band to keep free above the header, points; finite, never below zero.
    pub pt: f64,
    /// Where its height comes from.
    pub source: BandSource,
    /// The height of the menu bar found, if one: the caller keeps it as the last one.
    pub bar_pt: Option<f64>,
}

impl ReservedBand {
    /// No band, for `source`, and no height of the menu bar.
    const fn none(source: BandSource) -> Self {
        Self {
            pt: 0.0,
            source,
            bar_pt: None,
        }
    }
}

/// The band to keep free above the header of a window, from what the system gave (`reading`),
/// the height of the menu bar seen on this screen out of full screen (`seen_pt`) and the last
/// height found (`last_pt`), both kept by the caller.
///
/// In this order: out of full screen, nothing ([`BandSource::NotFullScreen`]); a safe area at the
/// top (a screen with a housing of a camera, where the system places the window under it),
/// nothing ([`BandSource::System`]); then the height of the menu bar is the first finite and
/// greater than zero among `seen_pt`, the height reported and `last_pt` (none:
/// [`BandSource::Unknown`]); the room the system leaves above the window (zero when not finite or
/// not positive) is taken off it: a bar no higher than that room gives nothing, said
/// [`BandSource::System`], with the height found; otherwise the rest, with the source of the
/// height.
#[must_use]
pub fn reserved_menu_band(
    reading: &MenuBandReading,
    seen_pt: Option<f64>,
    last_pt: Option<f64>,
) -> ReservedBand {
    if !reading.full_screen {
        return ReservedBand::none(BandSource::NotFullScreen);
    }
    if reading.safe_top_pt > 0.0 {
        return ReservedBand::none(BandSource::System);
    }
    let found = [
        (seen_pt, BandSource::Seen),
        (Some(reading.menu_bar_reported), BandSource::Reported),
        (last_pt, BandSource::Last),
    ]
    .into_iter()
    .find_map(|(height, source)| {
        height
            .filter(|&height| finite_above_zero(height))
            .map(|height| (height, source))
    });
    let Some((bar_pt, source)) = found else {
        return ReservedBand::none(BandSource::Unknown);
    };
    let left_pt = if finite_above_zero(reading.left_by_system_pt) {
        reading.left_by_system_pt
    } else {
        0.0
    };
    if bar_pt <= left_pt {
        return ReservedBand {
            pt: 0.0,
            source: BandSource::System,
            bar_pt: Some(bar_pt),
        };
    }
    ReservedBand {
        pt: bar_pt - left_pt,
        source,
        bar_pt: Some(bar_pt),
    }
}

/// Whether `value` is finite and greater than zero: a height to take, or a tolerance that holds
/// (`button_plan`).
pub(crate) fn finite_above_zero(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

#[cfg(test)]
mod tests {
    use super::{BandSource, MenuBandReading, ReservedBand, reserved_menu_band};

    /// A window in full screen on a screen without a housing of a camera, the menu bar hidden
    /// (no room left above the window), the main menu reporting 24.
    const HIDDEN_BAR: MenuBandReading = MenuBandReading {
        full_screen: true,
        left_by_system_pt: 0.0,
        menu_bar_reported: 24.0,
        safe_top_pt: 0.0,
        scale: 2.0,
    };

    fn band(pt: f64, source: BandSource, bar_pt: Option<f64>) -> ReservedBand {
        ReservedBand { pt, source, bar_pt }
    }

    /// docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md 16.15 (a): each step of the reserved band, in its order. Each assertion
    /// names the fault it catches: (1) the test of the full screen taken out; (2) the test of the
    /// safe area taken out; (3) the order of the sources changed; (4) a source of zero not
    /// skipped; (5) the room left not taken off, or the floor at zero taken out; (6) a value not
    /// finite taken; (7) a room left not finite taken as it is; (8) the height not given in the
    /// case `System` of the last step.
    #[test]
    fn reserved_band_from_each_source_in_order() {
        // (1) Out of full screen, nothing, even with every height known.
        let out = MenuBandReading {
            full_screen: false,
            ..HIDDEN_BAR
        };
        assert_eq!(
            reserved_menu_band(&out, Some(24.0), Some(24.0)),
            band(0.0, BandSource::NotFullScreen, None),
            "(1) out of full screen, a band reserved"
        );

        // (2) A screen with a housing: the system leaves the band, even if the bar read is a few
        // points higher than the room left.
        let housing = MenuBandReading {
            left_by_system_pt: 32.0,
            menu_bar_reported: 37.0,
            safe_top_pt: 32.0,
            ..HIDDEN_BAR
        };
        assert_eq!(
            reserved_menu_band(&housing, Some(37.0), None),
            band(0.0, BandSource::System, None),
            "(2) a screen with a housing, a band reserved"
        );

        // (3) The sources in their order: seen, then reported, then last.
        assert_eq!(
            reserved_menu_band(
                &MenuBandReading {
                    menu_bar_reported: 30.0,
                    ..HIDDEN_BAR
                },
                Some(24.0),
                Some(40.0)
            ),
            band(24.0, BandSource::Seen, Some(24.0)),
            "(3) the bar seen is not taken first"
        );
        assert_eq!(
            reserved_menu_band(&HIDDEN_BAR, None, Some(40.0)),
            band(24.0, BandSource::Reported, Some(24.0)),
            "(3) the bar reported is not taken before the last one"
        );
        assert_eq!(
            reserved_menu_band(
                &MenuBandReading {
                    menu_bar_reported: 0.0,
                    ..HIDDEN_BAR
                },
                None,
                Some(26.0)
            ),
            band(26.0, BandSource::Last, Some(26.0)),
            "(3) the last bar is not taken when it is the only one"
        );
        assert_eq!(
            reserved_menu_band(
                &MenuBandReading {
                    menu_bar_reported: 0.0,
                    ..HIDDEN_BAR
                },
                None,
                None
            ),
            band(0.0, BandSource::Unknown, None),
            "(3) no height known, not said unknown"
        );

        // (4) A source of zero is skipped: the seen bar at zero leaves the place to the reported.
        assert_eq!(
            reserved_menu_band(
                &MenuBandReading {
                    menu_bar_reported: 30.0,
                    ..HIDDEN_BAR
                },
                Some(0.0),
                None
            ),
            band(30.0, BandSource::Reported, Some(30.0)),
            "(4) a seen bar of zero taken"
        );

        // (5) The room left is taken off; a bar of 24 under a room of 30 gives nothing.
        assert_eq!(
            reserved_menu_band(
                &MenuBandReading {
                    left_by_system_pt: 12.0,
                    menu_bar_reported: 37.0,
                    ..HIDDEN_BAR
                },
                None,
                None
            ),
            band(25.0, BandSource::Reported, Some(37.0)),
            "(5) the room left not taken off"
        );
        let room_above_the_bar = MenuBandReading {
            left_by_system_pt: 30.0,
            ..HIDDEN_BAR
        };
        let system = reserved_menu_band(&room_above_the_bar, None, None);
        assert_eq!(
            (system.pt, system.source),
            (0.0, BandSource::System),
            "(5) a bar of 24 under a room of 30 does not give nothing, said by the system"
        );

        // (6) A height not finite is skipped: the reported infinite leaves the place to the last.
        assert_eq!(
            reserved_menu_band(
                &MenuBandReading {
                    menu_bar_reported: f64::INFINITY,
                    ..HIDDEN_BAR
                },
                Some(f64::NAN),
                Some(28.0)
            ),
            band(28.0, BandSource::Last, Some(28.0)),
            "(6) a height not finite taken"
        );

        // (7) A room left not finite counts zero: the whole bar is reserved, finite.
        for left in [f64::NAN, f64::INFINITY] {
            assert_eq!(
                reserved_menu_band(
                    &MenuBandReading {
                        left_by_system_pt: left,
                        ..HIDDEN_BAR
                    },
                    None,
                    None
                ),
                band(24.0, BandSource::Reported, Some(24.0)),
                "(7) a room left of {left} taken as it is"
            );
        }

        // (8) In the case `System` of the last step, the height found is given all the same.
        assert_eq!(
            system.bar_pt,
            Some(24.0),
            "(8) the height not given when the system leaves the band"
        );
    }
}
