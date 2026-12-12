//! Short words on a ground: the chip (a button of filter, on or off), which plays through the one
//! [`ButtonState`]; and the one writing of their ground, their space at each end and their style,
//! which the chip and the tag read only ([`super::Tag`]) share.

use super::{ButtonState, Look, Rect, paint};
use crate::canvas::{Canvas, Pixel};
use crate::numbers::TWICE;
use crate::text::{Cut, Text};

/// The width of short words on a ground: `words` and the space at each end.
pub(super) fn short_width(text: &Text, look: &Look, words: &str) -> i64 {
    TWICE * look.chip_padding + text.width(look.chip_style, words)
}

/// Draws short words on a ground at `rect`: the ground of `ground`, if any, small corners, no edge;
/// `words` in `ink`, from the space at the start, in the middle of the height, cut with an ellipsis
/// when they pass the space at the end.
pub(super) fn draw_short(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    rect: Rect,
    (words, ink, ground): (&str, Pixel, Option<Pixel>),
) {
    if ground.is_some() {
        paint::rounded(canvas, rect, look.radius_small, ground, None);
    }
    let style = look.chip_style;
    let top = text.centred(style, rect.y, rect.h);
    text.draw_within(
        canvas,
        (rect.x + look.chip_padding, top),
        style,
        ink,
        words,
        (rect.w - TWICE * look.chip_padding).max(0),
        Cut::End,
    );
}

/// A button of filter: the height of a control, 12 points, small corners, no edge; on, it is
/// raised in the color of the text; off, clear and muted, in the color of the text under the
/// pointer.
pub struct Chip;

impl Chip {
    /// The width of a chip of `label`.
    pub fn width(text: &Text, look: &Look, label: &str) -> i64 {
        short_width(text, look, label)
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
        let ground = on.then(|| look.faded(look.elevated, state.disabled()));
        let ink = look.faded(ink, state.disabled());
        draw_short(canvas, (text, look), rect, (label, ink, ground));
    }
}
