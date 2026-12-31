//! Short words on a ground: the chip (a button of filter, on or off), which plays through the one
//! [`ButtonState`]; and the one writing of their ground, their space at each end and their style,
//! which the chip and the tag read only ([`super::Tag`]) share.

use super::{ButtonState, Cursor, Event, Intent, Look, Rect, paint};
use crate::canvas::{Canvas, Pixel};
use crate::numbers::{HALVES, TWICE};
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

/// The states of a row of chips of which one is on, kept by the caller. A chip not shown has no
/// width: it takes nothing and is not drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChipRow {
    states: Vec<ButtonState>,
}

impl ChipRow {
    /// A row of `count` chips, at rest: the one allocation of the row.
    pub fn new(count: usize) -> Self {
        Self {
            states: vec![ButtonState::AT_REST; count],
        }
    }

    /// Writes in `places` where the chips of `labels` lie, ending at the end of `line` and centred
    /// on it, half a gap between two; one of no label is not shown, and lies where the next one
    /// starts.
    pub fn place(
        (text, look): (&Text, &Look),
        line: Rect,
        labels: &[Option<&str>],
        places: &mut [Rect],
    ) {
        let height = look.control_inline;
        let y = line.centred_y(height);
        let mut right = line.right();
        for (place, label) in places.iter_mut().zip(labels).rev() {
            let width = label.map_or(0, |label| Chip::width(text, look, label));
            *place = Rect::new(right - width, y, width, height);
            if label.is_some() {
                right -= width + look.gap / HALVES;
            }
        }
    }

    /// Takes `event` for the chips at `places`: the one pressed.
    pub fn event(&mut self, event: Event<'_>, places: &[Rect]) -> Option<usize> {
        let mut pressed = None;
        for (index, (state, place)) in self.states.iter_mut().zip(places).enumerate() {
            if place.w > 0 && state.event(event, *place) == Intent::Pressed {
                pressed = Some(index);
            }
        }
        pressed
    }

    /// What the pointer looks like at `point`, if a chip of `places` is there.
    pub fn cursor(&self, places: &[Rect], point: (f32, f32)) -> Option<Cursor> {
        let mut chips = self.states.iter().zip(places);
        chips
            .find(|(_, place)| place.w > 0 && place.contains(point))
            .map(|(state, _)| state.cursor())
    }

    /// Draws the chips of `labels` at `places`, the one of place `on` raised.
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        places: &[Rect],
        (labels, on): (&[&str], Option<usize>),
    ) {
        let chips = self.states.iter().zip(places).zip(labels);
        for (index, ((state, place), label)) in chips.enumerate() {
            if place.w > 0 {
                Chip::draw(
                    canvas,
                    (text, look),
                    *place,
                    (label, on == Some(index)),
                    state,
                );
            }
        }
    }
}
