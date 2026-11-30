//! Short words on a ground: the chip (a button of filter, on or off), the tag (a word tinted, for
//! a kind or a state), the link (a word in the ink of the accent, underlined), and the keys of a
//! shortcut (each key in a small frame). The chip and the link play through the one
//! [`ButtonState`].

use super::{ButtonState, Look, Rect, paint};
use crate::canvas::{Canvas, Pixel};
use crate::text::{Cut, Style, Text};

/// A button of filter: the height of a control, 12 points, small corners, no edge; on, it is
/// raised in the color of the text; off, clear and muted, in the color of the text under the
/// pointer.
pub(crate) struct Chip;

impl Chip {
    /// The width of a chip of `label`.
    pub(crate) fn width(text: &Text, look: &Look, label: &str) -> i64 {
        2 * look.chip_padding + text.width(look.chip_style, label)
    }

    /// Draws the chip `label` at `rect`, `on` or not, in `state`: its word cut with an ellipsis
    /// when it passes its rectangle; faded, its ground too, when it cannot be played.
    pub(crate) fn draw(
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
            let ground = look.faded(look.elevated, state.disabled);
            paint::rounded(canvas, rect, look.radius_small, Some(ground), None);
        }
        let style = look.chip_style;
        let top = text.centred(style, rect.y, rect.h);
        let ink = look.faded(ink, state.disabled);
        text.draw_within(
            canvas,
            (rect.x + look.chip_padding, top),
            style,
            ink,
            label,
            (rect.w - 2 * look.chip_padding).max(0),
            Cut::End,
        );
    }
}

/// Draws the tag `label` with its top left at `at`, its words tinted `tint` (muted if none); gives
/// its width.
pub(crate) fn draw_tag(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    at: (i64, i64),
    label: &str,
    tint: Option<Pixel>,
) -> i64 {
    let (across, down) = look.tag_padding;
    let style = look.tag_style;
    let rect = Rect::new(
        at.0,
        at.1,
        2 * across + text.width(style, label),
        2 * down + text.line_height(style),
    );
    paint::rounded(canvas, rect, look.radius_small, Some(look.surface), None);
    let ink = tint.unwrap_or(look.muted);
    text.draw(canvas, (at.0 + across, at.1 + down), style, ink, label);
    rect.w
}

/// A word that opens something: in the ink of the accent, underlined, no ground.
pub(crate) struct Link;

impl Link {
    /// The rectangle of the link `label` with its top left at `at`, in `style`.
    pub(crate) fn rect(text: &Text, at: (i64, i64), style: Style, label: &str) -> Rect {
        Rect::new(
            at.0,
            at.1,
            text.width(style, label),
            text.line_height(style),
        )
    }

    /// Draws the link `label` at `at` in `style`, in `state` (lit under the pointer).
    pub(crate) fn draw(
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (at, style): ((i64, i64), Style),
        label: &str,
        state: &ButtonState,
    ) {
        let rect = Self::rect(text, at, style, label);
        let ink = if state.lit() {
            look.accent_hover
        } else {
            look.accent_ink
        };
        let ink = look.faded(ink, state.disabled);
        text.draw(canvas, at, style, ink, label);
        let under = at.1 + text.ascent(style) + look.edge;
        canvas.fill(rect.x, under, rect.w, look.edge, ink);
    }
}

/// Draws the keys of a shortcut, each of `keys` in a small frame, with their left at `x` and
/// centred in `row`; gives the width drawn.
pub(crate) fn draw_keys(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    (x, row): (i64, Rect),
    keys: &[&str],
) -> i64 {
    let style = look.key_style;
    let (across, between) = look.key_padding;
    let height = text.line_height(style) + 2 * look.edge;
    let top = row.y + (row.h - height) / 2;
    let mut left = x;
    for (index, key) in keys.iter().enumerate() {
        if index > 0 {
            left += between;
        }
        let inner = text.width(style, key);
        let width = (inner + 2 * across).max(height);
        let cap = Rect::new(left, top, width, height);
        paint::field_frame(canvas, look, cap, false, None);
        text.draw(
            canvas,
            (left + (width - inner) / 2, top + look.edge),
            style,
            look.text,
            key,
        );
        left += width;
    }
    left - x
}
