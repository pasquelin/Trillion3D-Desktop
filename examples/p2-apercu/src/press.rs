//! What every button of the window does with the mouse, wherever it sits (the bar of tools, the
//! panel of commands): the one under the mouse is lighter, the one held down is lit, and its
//! action goes when the button of the mouse is released over it; released elsewhere, nothing.
//! Functions of places in a row of buttons, which the tests call without a window.

use crate::canvas::Pixel;
use crate::theme;

/// A button at rest, under the mouse, held down under the mouse.
const RESTING: Pixel = theme::SURFACE;
const HOVERED: Pixel = theme::ELEVATED;
const PRESSED: Pixel = theme::ACCENT;

/// How a button looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Look {
    /// At rest.
    Resting,
    /// Under the mouse.
    Hovered,
    /// Held down under the mouse.
    Pressed,
}

impl Look {
    /// Its color.
    pub(crate) fn color(self) -> Pixel {
        match self {
            Self::Resting => RESTING,
            Self::Hovered => HOVERED,
            Self::Pressed => PRESSED,
        }
    }

    /// The look whose color is `pixel`, if any.
    pub(crate) fn of(pixel: Pixel) -> Option<Self> {
        [Self::Resting, Self::Hovered, Self::Pressed]
            .into_iter()
            .find(|look| look.color() == pixel)
    }
}

/// The button under the mouse and the one held down, by their places in their row.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Clicks {
    hovered: Option<usize>,
    pressed: Option<usize>,
}

impl Clicks {
    /// The button under the mouse is now `under`; when the row is not drawn (`drawn` false),
    /// none is held either. Whether a look changed.
    pub(crate) fn hover(&mut self, under: Option<usize>, drawn: bool) -> bool {
        let before = *self;
        self.hovered = under;
        if !drawn {
            self.pressed = None;
        }
        before != *self
    }

    /// The button of the mouse went down over the row: the button under it, if any, is held.
    pub(crate) fn press(&mut self) {
        self.pressed = self.hovered;
    }

    /// The button of the mouse went up: the place of the button held, if the mouse is still
    /// over it; else nothing.
    pub(crate) fn release(&mut self) -> Option<usize> {
        let pressed = self.pressed.take()?;
        (self.hovered == Some(pressed)).then_some(pressed)
    }

    /// The place of the button under the mouse, and of the one held.
    pub(crate) fn hovered(&self) -> Option<usize> {
        self.hovered
    }

    pub(crate) fn pressed(&self) -> Option<usize> {
        self.pressed
    }

    /// How the button at `index` looks now.
    pub(crate) fn look(&self, index: usize) -> Look {
        match (self.hovered == Some(index), self.pressed == Some(index)) {
            (true, true) => Look::Pressed,
            (true, false) => Look::Hovered,
            (false, _) => Look::Resting,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_plays_on_release_over_the_same_button() {
        let mut clicks = Clicks::default();
        assert!(clicks.hover(Some(2), true));
        assert_eq!(clicks.look(2), Look::Hovered);
        clicks.press();
        assert_eq!(clicks.look(2), Look::Pressed);
        assert_eq!(clicks.release(), Some(2));
        clicks.press();
        clicks.hover(Some(3), true);
        assert_eq!(clicks.release(), None, "released over another");
        clicks.hover(Some(1), true);
        clicks.press();
        assert!(clicks.hover(None, false));
        assert_eq!(clicks.pressed(), None, "the row gone, nothing held");
        assert_eq!(Look::of(Look::Hovered.color()), Some(Look::Hovered));
    }
}
