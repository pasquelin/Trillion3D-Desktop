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

impl RailDrag {
    /// Draws where the icon carried lands, at `rect`: the accent faint over its whole square, its
    /// edge dashed in the accent.
    pub(crate) fn draw_slot(canvas: &mut Canvas, look: &Look, rect: Rect) {
        let (dash, share) = look.rail_slot;
        for y in rect.y..rect.bottom() {
            for x in rect.x..rect.right() {
                canvas.blend(x, y, look.accent, share);
            }
        }
        let dash = dash.max(1);
        let edge = look.edge.max(1);
        // A pixel of the edge at `along` from its corner is drawn on every other dash.
        let drawn = |along: i64| (along / dash) % 2 == 0;
        for along in 0..rect.w {
            if drawn(along) {
                for depth in 0..edge {
                    canvas.blend(rect.x + along, rect.y + depth, look.accent, u8::MAX);
                    canvas.blend(
                        rect.x + along,
                        rect.bottom() - 1 - depth,
                        look.accent,
                        u8::MAX,
                    );
                }
            }
        }
        for along in 0..rect.h {
            if drawn(along) {
                for depth in 0..edge {
                    canvas.blend(rect.x + depth, rect.y + along, look.accent, u8::MAX);
                    canvas.blend(
                        rect.right() - 1 - depth,
                        rect.y + along,
                        look.accent,
                        u8::MAX,
                    );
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
