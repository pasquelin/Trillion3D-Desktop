//! A switch, and a box to check: a press and a release on either turn it (Space too, when the
//! caller gives it the key). The caller keeps whether it is on; the control gives the new state.
//! A switch acts where it stands; a box to check holds a value something else acts on (a line of a
//! form, a line picked out of a list), as the web editor tells them apart.

use super::{ButtonState, Cursor, Event, Intent, Key, Look, Rect, paint};
use crate::canvas::Canvas;
use crate::icons::Icon;
use crate::numbers::{HALF, HALVES, TWICE};
use crate::text::Text;

/// Fixed (standard): the key that turns a switch or a box to check when the caller gives it the
/// keys.
const TURNING_KEYS: &[Key] = &[Key::Space];

/// A control that turns, kept by the caller with whether it is on: its state, and what every
/// such control does the same way (made, played, its pointer, greyed). Written once for the
/// switch and the box to check, which differ only by their place and their drawing.
macro_rules! turning_control {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub struct $name {
            /// The state of a control that is pressed: the pointer over it, and whether it
            /// cannot be played.
            state: ButtonState,
        }

        impl $name {
            /// One that can be played, at rest.
            pub const fn new() -> Self {
                Self {
                    state: ButtonState::AT_REST,
                }
            }

            /// Takes `event` for it at `rect`, on if `on`; gives [`Intent::Toggled`] with its new
            /// state when it turns (a click on it, or Space when the caller gives it the key),
            /// never when it cannot be played.
            pub fn event(&mut self, event: Event<'_>, rect: Rect, on: bool) -> Intent {
                if self.state.played(event, rect, TURNING_KEYS) {
                    Intent::Toggled(!on)
                } else {
                    Intent::None
                }
            }

            /// What the pointer looks like over it: the hand, not allowed when it cannot be
            /// played.
            pub fn cursor(&self) -> Cursor {
                self.state.cursor()
            }

            /// Whether it cannot be played.
            pub fn disabled(&self) -> bool {
                self.state.disabled()
            }

            /// Makes it playable or not.
            pub fn set_disabled(&mut self, disabled: bool) {
                self.state.set_disabled(disabled);
            }
        }
    };
}

turning_control! {
    /// The state of a switch, kept by the caller with whether it is on.
    Toggle
}

turning_control! {
    /// The state of a box to check, kept by the caller with whether it is ticked.
    Checkbox
}

impl Toggle {
    /// The rectangle of a switch set at the end of `row`, centered across it.
    pub fn at_end(look: &Look, row: Rect, padding: i64) -> Rect {
        let (width, height) = look.toggle;
        Rect::new(
            row.right() - padding - width,
            row.centred_y(height),
            width,
            height,
        )
    }

    /// Draws the switch in `rect`, on if `on`: a rounded track with its edge, its knob at the end
    /// when on (in the color of text), at the start when off (muted).
    pub fn draw(&self, canvas: &mut Canvas, look: &Look, rect: Rect, on: bool) {
        let disabled = self.state.disabled();
        let ink = if on { look.text } else { look.muted };
        let ink = look.faded(ink, disabled);
        paint::rounded(
            canvas,
            rect,
            rect.h / HALVES,
            Some(look.faded(look.panel, disabled)),
            Some((ink, look.edge)),
        );
        let inset = TWICE * look.edge;
        let radius = (rect.h - TWICE * inset) as f32 * HALF;
        let center_y = rect.centre().1 as f32;
        let center_x = if on {
            rect.right() as f32 - inset as f32 - radius
        } else {
            rect.x as f32 + inset as f32 + radius
        };
        paint::disc(canvas, (center_x, center_y), radius, ink);
    }
}

impl Checkbox {
    /// The box at the start of `row`, centred across it: the side of a box to check.
    pub fn at_start(look: &Look, row: Rect) -> Rect {
        let side = look.tick;
        Rect::new(row.x, row.centred_y(side), side, side)
    }

    /// Draws the box in `rect`, ticked if `on`: as the web editor's small box, its ground clear, its
    /// edge the edge of a field at the small radius, and when ticked the mark in the color of text
    /// at its middle, of the side of a mark of the look ([`Look::tick_mark`]); greyed when
    /// it cannot be played. Nothing changes under the pointer; the keys on it are shown by the window
    /// that places it ([`super::WindowFrame::draw_keys`]).
    pub fn draw(&self, canvas: &mut Canvas, (text, look): (&Text, &Look), rect: Rect, on: bool) {
        let disabled = self.state.disabled();
        paint::rounded(
            canvas,
            rect,
            look.radius_small,
            None,
            Some((look.faded(look.field_edge, disabled), look.edge)),
        );
        if on {
            let side = look.tick_mark.min(rect.w).min(rect.h);
            text.icon(
                canvas,
                Icon::Check,
                rect.centred_x(side),
                rect.centred_y(side),
                side,
                look.faded(look.text, disabled),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_kit::{self, NONE, click};
    use super::*;

    #[test]
    fn a_box_to_check_turns_by_a_click_or_space_and_never_when_greyed() {
        let rect = Rect::new(10, 10, 16, 16);
        let mut box_ = Checkbox::new();
        let [down, up] = click((18.0, 18.0));
        assert_eq!(box_.event(down, rect, false), Intent::None);
        assert_eq!(box_.event(up, rect, false), Intent::Toggled(true));
        assert_eq!(
            box_.event(Event::Key(Key::Space, NONE), rect, true),
            Intent::Toggled(false)
        );
        // A press that goes up away from it turns nothing.
        box_.event(down, rect, false);
        assert_eq!(
            box_.event(Event::Up((90.0, 90.0), NONE), rect, false),
            Intent::None
        );
        box_.set_disabled(true);
        box_.event(down, rect, false);
        assert_eq!(box_.event(up, rect, false), Intent::None);
        assert_eq!(box_.cursor(), Cursor::NotAllowed);
    }

    /// A greyed box takes no press: a press on it is not held, and the release once it can be
    /// played again turns nothing; a press held before it greyed is let go as it greys.
    #[test]
    fn a_greyed_box_to_check_holds_no_press() {
        let rect = Rect::new(10, 10, 16, 16);
        let [down, up] = click((18.0, 18.0));
        let mut box_ = Checkbox::new();
        box_.set_disabled(true);
        assert_eq!(box_.event(down, rect, false), Intent::None);
        box_.set_disabled(false);
        assert_eq!(box_.event(up, rect, false), Intent::None, "nothing turns");
        assert_eq!(box_.event(down, rect, false), Intent::None);
        box_.set_disabled(true);
        box_.set_disabled(false);
        assert_eq!(
            box_.event(up, rect, false),
            Intent::None,
            "the press held was let go"
        );
    }

    #[test]
    fn a_box_to_check_shows_its_mark_in_the_ink_of_text_only_when_ticked() {
        let (look, text) = (test_kit::look(2.0), test_kit::text(2.0));
        let rect = Checkbox::at_start(&look, Rect::new(0, 0, 80, look.control));
        assert_eq!((rect.w, rect.h), (look.tick, look.tick));
        let drawn = |on: bool, disabled: bool| {
            let mut canvas = test_kit::canvas(80, look.control as u32);
            let mut box_ = Checkbox::new();
            box_.set_disabled(disabled);
            box_.draw(&mut canvas, (&text, &look), rect, on);
            canvas
        };
        // The mark is smoothed: at the size of a box no pixel of its thin strokes is covered in
        // full. Its ink is told by the mark drawn alone over the empty box, in each ink.
        let side = look.tick_mark.min(rect.w).min(rect.h);
        let marked = |disabled: bool, ink: crate::canvas::Pixel| {
            let mut canvas = drawn(false, disabled);
            let (x, y) = (rect.centred_x(side), rect.centred_y(side));
            text.icon(&mut canvas, Icon::Check, x, y, side, ink);
            canvas
        };
        let pixels = |canvas: &Canvas| canvas.pixels_of((rect.x, rect.y, rect.w, rect.h));
        let ticked = pixels(&drawn(true, false));
        assert_ne!(ticked, pixels(&drawn(false, false)), "a mark when ticked");
        assert_eq!(
            ticked,
            pixels(&marked(false, look.text)),
            "the mark in the ink of text"
        );
        let edge = drawn(true, false).pixel(rect.x + rect.w / 2, rect.y);
        assert_eq!(edge, Some(look.field_edge), "the edge of a field");
        let greyed = pixels(&drawn(true, true));
        assert_ne!(
            greyed,
            pixels(&marked(true, look.text)),
            "greyed, the mark fades"
        );
        assert_eq!(greyed, pixels(&marked(true, look.faded(look.text, true))));
        let greyed_edge = drawn(true, true).pixel(rect.x + rect.w / 2, rect.y);
        assert_ne!(greyed_edge, Some(look.field_edge));
    }
}
