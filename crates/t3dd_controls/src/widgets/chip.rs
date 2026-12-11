//! Short words on a ground: the chip (a button of filter, on or off), which plays through the one
//! [`ButtonState`].

use super::{ButtonState, Look, Rect, paint};
use crate::canvas::Canvas;
use crate::numbers::TWICE;
use crate::text::{Cut, Text};

/// A button of filter: the height of a control, 12 points, small corners, no edge; on, it is
/// raised in the color of the text; off, clear and muted, in the color of the text under the
/// pointer.
pub struct Chip;

impl Chip {
    /// The width of a chip of `label`.
    pub fn width(text: &Text, look: &Look, label: &str) -> i64 {
        TWICE * look.chip_padding + text.width(look.chip_style, label)
    }

    /// Draws the chip `label` at `rect`, `on` or not, in `state`: its word cut with an ellipsis
    /// when it passes its rectangle; faded, its ground too, when it cannot be played.
    pub fn draw(
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (label, on): (&str, bool),
        state: &ButtonState,
    ) {
        let ink = if on || state.lit() {
            look.text
        } else {
            look.muted
        };
        if on {
            let ground = look.faded(look.elevated, state.disabled());
            paint::rounded(canvas, rect, look.radius_small, Some(ground), None);
        }
        let style = look.chip_style;
        let top = text.centred(style, rect.y, rect.h);
        let ink = look.faded(ink, state.disabled());
        text.draw_within(
            canvas,
            (rect.x + look.chip_padding, top),
            style,
            ink,
            label,
            (rect.w - TWICE * look.chip_padding).max(0),
            Cut::End,
        );
    }
}
