//! The head of a window of the editor, written once for the main window and every other (DEC-265,
//! DEC-275): every window of the editor is a window of the system whose bar of title the system
//! does not draw: its content takes the whole window, the system's buttons of the window sit at
//! the start of this head, and the window is moved by pulling it. The head is the editor's: the
//! ground of the chassis, the title in its style after the room of the system's buttons; what the
//! window puts in it (its tools, its choices) goes in the room it gives back, after the title.

use crate::canvas::{Canvas, Pixel};
use crate::text::{Cut, Style, Text};
use crate::theme;
use crate::widgets::Rect;

/// Whether the system puts its buttons of the window in the head (macOS: the window is made with
/// its bar of title transparent and hidden, its content under it).
pub(crate) const SYSTEM_BUTTONS: bool = cfg!(target_os = "macos");

/// Draws the head at `rect` at the density `scale`: its ground in `ground`, `title` in `ink` within
/// `room` pixels at most after the system's buttons; where the title ends.
pub(crate) fn draw(
    canvas: &mut Canvas,
    text: &Text,
    (rect, scale): (Rect, f64),
    (ground, ink): (Pixel, Pixel),
    (title, room): (&str, i64),
) -> i64 {
    canvas.fill(rect.x, rect.y, rect.w, rect.h, ground);
    let start = rect.x + start(scale);
    let top = text.centred(Style::Title, rect.y, rect.h);
    text.draw_within(
        canvas,
        (start, top),
        Style::Title,
        ink,
        title,
        room.min(rect.right() - start).max(0),
        Cut::End,
    )
}

/// Where the title of a head starts, from its left: after the system's buttons, or one inset.
pub(crate) fn start(scale: f64) -> i64 {
    if SYSTEM_BUTTONS {
        theme::px(theme::WINDOW_BUTTONS, scale)
    } else {
        theme::px(theme::INSET, scale)
    }
}

/// The height of a head at the density `scale`.
pub(crate) fn height(scale: f64) -> i64 {
    theme::px(theme::TITLE_BAR, scale)
}
