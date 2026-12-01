//! A switch: a press and a release on it turn it (Space too, when the caller gives it the key).
//! The caller keeps whether it is on; the control gives the new state.

use super::pointer::Pointer;
use super::{Cursor, Event, Intent, Key, Look, Rect, paint};
use crate::canvas::Canvas;

/// Takes `event` for a control that turns at `rect`: whether it turns (a click on it, or Space
/// when the caller gives it the key).
fn turns(pointer: &mut Pointer, event: Event<'_>, rect: Rect) -> bool {
    match event {
        Event::Key(Key::Space, _) => true,
        _ => pointer.click(event, rect),
    }
}

/// The state of a switch, kept by the caller with whether it is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Toggle {
    /// The pointer over it.
    pointer: Pointer,
    /// Whether it cannot be played.
    pub(crate) disabled: bool,
}

impl Toggle {
    /// A switch that can be played, at rest.
    pub(crate) const fn new() -> Self {
        Self {
            pointer: Pointer::AT_REST,
            disabled: false,
        }
    }

    /// Takes `event` for the switch at `rect`, on if `on`; gives [`Intent::Toggled`] with its new
    /// state when it turns.
    pub(crate) fn event(&mut self, event: Event<'_>, rect: Rect, on: bool) -> Intent {
        if !self.disabled && turns(&mut self.pointer, event, rect) {
            Intent::Toggled(!on)
        } else {
            Intent::None
        }
    }

    /// What the pointer looks like over it.
    pub(crate) fn cursor(&self) -> Cursor {
        Cursor::hand(self.disabled)
    }

    /// The rectangle of a switch set at the end of `row`, centered across it.
    pub(crate) fn at_end(look: &Look, row: Rect, padding: i64) -> Rect {
        let (width, height) = look.toggle;
        Rect::new(
            row.right() - padding - width,
            row.y + (row.h - height) / 2,
            width,
            height,
        )
    }

    /// Draws the switch in `rect`, on if `on`: a rounded track with its edge, its knob at the end
    /// when on (in the color of text), at the start when off (muted).
    pub(crate) fn draw(&self, canvas: &mut Canvas, look: &Look, rect: Rect, on: bool) {
        let disabled = self.disabled;
        let ink = if on { look.text } else { look.muted };
        let ink = look.faded(ink, disabled);
        paint::rounded(
            canvas,
            rect,
            rect.h / 2,
            Some(look.faded(look.panel, disabled)),
            Some((ink, look.edge)),
        );
        let inset = 2 * look.edge;
        let radius = (rect.h - 2 * inset) as f32 / 2.0;
        let center_y = rect.y as f32 + rect.h as f32 / 2.0;
        let center_x = if on {
            rect.right() as f32 - inset as f32 - radius
        } else {
            rect.x as f32 + inset as f32 + radius
        };
        paint::disc(canvas, (center_x, center_y), radius, ink);
    }
}
