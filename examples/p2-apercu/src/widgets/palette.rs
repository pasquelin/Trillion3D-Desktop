//! A palette of swatches: colors side by side to choose from (the accents of the settings, the
//! colors kept in the picker), the chosen one ringed in the color of the text, the one under the
//! pointer ringed in the edge. One answer out of several: the one engine of [`Choice`].

use super::choice::Choice;
use super::{Event, Intent, Key, Look, Rect, paint};
use crate::canvas::{Canvas, Pixel};

/// The state of a palette, kept by the caller with the swatch chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Palette {
    /// The engine.
    choice: Choice,
}

impl Palette {
    /// The swatch `index` of a palette from `at`.
    fn place(look: &Look, at: (i64, i64), index: usize) -> Rect {
        let index = i64::try_from(index).unwrap_or(i64::MAX);
        let side = look.palette_swatch;
        Rect::new(at.0 + index * (side + look.gap / 2), at.1, side, side)
    }

    /// Takes `event` for the palette of `colors` from `at`, `chosen` chosen (`colors.len()` for
    /// none).
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        look: &Look,
        at: (i64, i64),
        (colors, chosen): (&[Pixel], usize),
    ) -> Intent {
        let place = |index| Self::place(look, at, index);
        self.choice.event(
            event,
            (colors.len(), place),
            chosen,
            (Key::Right, Key::Left),
        )
    }

    /// Draws the palette of `colors` from `at`, `chosen` ringed.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        look: &Look,
        at: (i64, i64),
        (colors, chosen): (&[Pixel], usize),
    ) {
        for (index, color) in colors.iter().enumerate() {
            let rect = Self::place(look, at, index);
            let ring = if index == chosen {
                Some((look.text, 2 * look.edge))
            } else if self.choice.hover() == Some(index) {
                Some((look.border, look.edge))
            } else {
                None
            };
            paint::rounded(canvas, rect, look.radius_small, Some(*color), ring);
        }
    }
}
