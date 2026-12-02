//! The icon of a rail carried by the pointer, and where it lands
//! (`docs/references/trillion3d-interface.md` §5.5: « le rail de panneaux se glisse aussi
//! (placeholder en pointillé `accent` 1 px, fond accent à 14 %) »): the place it lands is a
//! square of the side of a button of a rail, its ground the accent faint, its edge dashed in the
//! accent; the icon carried is the button raised, its shadow under it, its middle on the pointer.

use super::{ButtonState, Look, Rect, ToolButton, ToolHost, paint};
use crate::canvas::Canvas;
use crate::icons::Icon;
use crate::text::Text;

/// The drawing of a drag of an icon of a rail.
pub(crate) struct RailDrag;

/// The colours of a place: the dashes of its edge, its ground, and the share of its ground.
type Places = (crate::canvas::Pixel, crate::canvas::Pixel, u8);

impl RailDrag {
    /// Draws where the icon carried lands, at `rect`: the accent faint over its whole square, its
    /// edge dashed in the accent.
    pub(crate) fn draw_slot(canvas: &mut Canvas, look: &Look, rect: Rect) {
        let place = (look.accent, look.accent, look.rail_slot.1);
        Self::draw_place(canvas, look, rect, place);
    }

    /// Draws an empty place a rail offers while an icon is carried, at `rect`: fainter than the
    /// place aimed at, its edge dashed the colour of the borders.
    pub(crate) fn draw_empty(canvas: &mut Canvas, look: &Look, rect: Rect) {
        let place = (look.border, look.text, look.rail_empty_share);
        Self::draw_place(canvas, look, rect, place);
    }

    /// Draws the veil over the zone of the window `rect` where the panel of the icon carried
    /// would open: the accent faint, its edge dashed in the accent.
    pub(crate) fn draw_zone(canvas: &mut Canvas, look: &Look, rect: Rect) {
        let place = (look.accent, look.accent, look.zone_veil_share);
        Self::draw_place(canvas, look, rect, place);
    }

    /// Draws a place at `rect`: `ground` at `share` over its whole, its edge dashed in `ink`.
    fn draw_place(canvas: &mut Canvas, look: &Look, rect: Rect, (ink, ground, share): Places) {
        for y in rect.y..rect.bottom() {
            for x in rect.x..rect.right() {
                canvas.blend(x, y, ground, share);
            }
        }
        let dash = look.rail_slot.0.max(1);
        let edge = look.edge.max(1);
        // A pixel of the edge at `along` from its corner is drawn on every other dash.
        let drawn = |along: i64| (along / dash) % 2 == 0;
        for along in 0..rect.w {
            if drawn(along) {
                for depth in 0..edge {
                    canvas.blend(rect.x + along, rect.y + depth, ink, u8::MAX);
                    canvas.blend(rect.x + along, rect.bottom() - 1 - depth, ink, u8::MAX);
                }
            }
        }
        for along in 0..rect.h {
            if drawn(along) {
                for depth in 0..edge {
                    canvas.blend(rect.x + depth, rect.y + along, ink, u8::MAX);
                    canvas.blend(rect.right() - 1 - depth, rect.y + along, ink, u8::MAX);
                }
            }
        }
    }

    /// Draws the icon `icon` carried, its middle at `at`: the button of a rail raised, over its
    /// shadow.
    pub(crate) fn draw_carried(
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        icon: Icon,
        at: (i64, i64),
    ) {
        let (side, _) = ToolButton::sizes(look, ToolHost::Rail);
        let corner = (at.0 - side / 2, at.1 - side / 2);
        let (shade, blur, drop) = look.furniture_shadow;
        let square = Rect::new(corner.0, corner.1, side, side);
        paint::shadow(canvas, square, look.radius_middle, blur, drop, shade);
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
