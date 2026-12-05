//! The icon of a rail carried by the pointer, and where it lands
//! (`docs/references/trillion3d-interface.md` §5.5: « le rail de panneaux se glisse aussi
//! (placeholder en pointillé `accent` 1 px, fond accent à 14 %) »): the place it lands is a
//! square of the side of a button of a rail, its ground the accent faint, its edge dashed in the
//! accent; the icon carried is the button raised, its shadow under it, its middle on the pointer.

use super::{ButtonState, Look, Rect, ToolButton, ToolHost, paint};
use crate::canvas::Canvas;
use crate::icons::Icon;
use crate::numbers::HALVES;
use crate::text::Text;

/// The drawing of a drag of an icon of a rail.
pub struct RailDrag;

/// The colours of a place: the dashes of its edge, its ground, and the share of its ground.
type Places = (crate::canvas::Pixel, crate::canvas::Pixel, u8);

impl RailDrag {
    /// Draws where the icon carried lands, at `rect`: the accent faint over its whole square, its
    /// edge dashed in the accent, its corners those of a button.
    pub fn draw_slot(canvas: &mut Canvas, look: &Look, rect: Rect) {
        let place = (look.accent, look.accent, look.rail_slot.1);
        Self::draw_place(canvas, look, (rect, look.radius_middle), place);
    }

    /// Draws an empty place a rail offers while an icon is carried, at `rect`: fainter than the
    /// place aimed at, its edge dashed the colour of the borders, its corners those of a button.
    pub fn draw_empty(canvas: &mut Canvas, look: &Look, rect: Rect) {
        let place = (look.border, look.text, look.rail_empty_share);
        Self::draw_place(canvas, look, (rect, look.radius_middle), place);
    }

    /// Draws the veil over the zone of the window `rect` where the panel of the icon carried
    /// would open: the accent faint, its edge dashed in the accent, its corners those of a panel
    /// (the corners of its card).
    pub fn draw_zone(canvas: &mut Canvas, look: &Look, rect: Rect) {
        let place = (look.accent, look.accent, look.zone_veil_share);
        Self::draw_place(canvas, look, (rect, look.radius_large), place);
    }

    /// Draws the ghost of the icon `icon` carried, in the place `rect` it was carried from: its
    /// glyph alone, faded as a ghost (the button of a rail, no ground), holding its place while
    /// it is carried away.
    pub fn draw_ghost(canvas: &mut Canvas, (text, look): (&Text, &Look), icon: Icon, rect: Rect) {
        let (side, _) = ToolButton::sizes(look, ToolHost::Rail);
        let corner = (
            rect.x + (rect.w - side) / HALVES,
            rect.y + (rect.h - side) / HALVES,
        );
        let ink = crate::canvas::mix(look.chassis, look.muted, look.rail_ghost_share);
        ToolButton::draw_kept(
            canvas,
            (text, look),
            (ToolHost::Rail, icon),
            corner,
            &ButtonState::default(),
            (false, false, Some(ink)),
        );
    }

    /// Draws a place at `rect`, its corners rounded by `radius`: `ground` at `share` over its
    /// whole, its edge dashed in `ink`, round its corners.
    fn draw_place(
        canvas: &mut Canvas,
        look: &Look,
        (rect, radius): (Rect, i64),
        (ink, ground, share): Places,
    ) {
        let [red, green, blue, _] = ground;
        paint::rounded(canvas, rect, radius, Some([red, green, blue, share]), None);
        paint::dashed(canvas, rect, radius, (ink, look.edge, look.rail_slot.0));
    }

    /// Draws the icon `icon` carried, its middle at `at`: the button of a rail raised, over its
    /// shadow, kept by `shadow` while the button keeps its size.
    pub fn draw_carried(
        (canvas, shadow): (&mut Canvas, &mut paint::Shadow),
        (text, look): (&Text, &Look),
        icon: Icon,
        at: (i64, i64),
    ) {
        let (side, _) = ToolButton::sizes(look, ToolHost::Rail);
        let corner = (at.0 - side / HALVES, at.1 - side / HALVES);
        let (shade, blur, drop) = look.furniture_shadow;
        let square = Rect::new(corner.0, corner.1, side, side);
        shadow.draw(canvas, square, look.radius_middle, (blur, drop), shade);
        ToolButton::draw_kept(
            canvas,
            (text, look),
            (ToolHost::Rail, icon),
            corner,
            &ButtonState::default(),
            (true, false, None),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::super::Ground;
    use super::super::test_kit::{canvas, text};
    use super::*;

    #[test]
    fn the_veil_over_the_zone_of_arrival_takes_the_corners_of_a_panel_its_dashes_round_them() {
        for scale in [1.0, 2.0] {
            let look = Look::chart(
                &crate::settings::LookValues::default(),
                &crate::widgets::SystemLook::default(),
                scale,
            );
            let rect = Rect::new(4, 4, 120, 90);
            let (mut veiled, mut card) = (canvas(128, 98), canvas(128, 98));
            let ground = veiled.pixel(0, 0);
            RailDrag::draw_zone(&mut veiled, &look, rect);
            Ground::card(&mut card, &look, rect);
            // In each corner's square, every pixel the card leaves bare the veil leaves bare, and
            // every pixel the card covers whole the veil touches.
            let radius = look.radius_large;
            for (dx, dy) in [(0, 0), (rect.w - radius, 0), (0, rect.h - radius)]
                .into_iter()
                .chain([(rect.w - radius, rect.h - radius)])
            {
                for y in rect.y + dy..rect.y + dy + radius {
                    for x in rect.x + dx..rect.x + dx + radius {
                        let (veil, panel) = (veiled.pixel(x, y), card.pixel(x, y));
                        if panel == ground {
                            assert_eq!(veil, ground, "at {scale}: {x}, {y} outside the panel");
                        }
                        if panel == Some(look.panel) {
                            assert_ne!(veil, ground, "at {scale}: {x}, {y} inside the panel");
                        }
                    }
                }
            }
            // The dashes follow the round of the corner: some of its arc is drawn in the accent.
            let arc = (rect.y..rect.y + radius).any(|y| {
                (rect.x..rect.x + radius).any(|x| {
                    veiled
                        .pixel(x, y)
                        .is_some_and(|pixel| pixel[2] > look.accent[2] / 2)
                })
            });
            assert!(arc, "at {scale}: the edge dashed round the corner");
        }
    }

    #[test]
    fn the_ghost_of_an_icon_carried_is_its_glyph_faded_where_it_stood() {
        let (look, text) = (
            Look::chart(
                &crate::settings::LookValues::default(),
                &crate::widgets::SystemLook::default(),
                1.0,
            ),
            text(1.0),
        );
        let rect = Rect::new(0, 0, look.rail_button.0, look.rail_button.0);
        let (mut ghost, mut icon) = (canvas(40, 40), canvas(40, 40));
        Ground::window(&mut ghost, &look, Rect::new(0, 0, 40, 40));
        Ground::window(&mut icon, &look, Rect::new(0, 0, 40, 40));
        RailDrag::draw_ghost(&mut ghost, (&text, &look), Icon::Sparkle, rect);
        ToolButton::draw_kept(
            &mut icon,
            (&text, &look),
            (ToolHost::Rail, Icon::Sparkle),
            (0, 0),
            &ButtonState::default(),
            (false, false, None),
        );
        // Where the glyph at rest is the most inked, the ghost is the same glyph, fainter.
        let ink = |pixel: Option<crate::canvas::Pixel>| {
            pixel.map_or(0, |[red, green, blue, _]| {
                u32::from(red) + u32::from(green) + u32::from(blue)
            })
        };
        let rest = ink(Some(look.chassis));
        let (mut most, mut at) = (0, (0, 0));
        for y in 0..40 {
            for x in 0..40 {
                if ink(icon.pixel(x, y)) > most {
                    (most, at) = (ink(icon.pixel(x, y)), (x, y));
                }
            }
        }
        let faint = ink(ghost.pixel(at.0, at.1));
        assert!(most > rest, "the glyph is drawn");
        assert!(
            faint > rest && faint < most,
            "the ghost fainter: {faint} of {most}"
        );
    }
}
