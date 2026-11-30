//! What the tests of the controls share, written once: the text of the system, a canvas, the keys
//! held, the gestures of the pointer, and the sheet kept where a variable of the environment says.

use std::path::Path;

use super::{Event, Mods, Rect, Tooltip};
use crate::canvas::Canvas;
use crate::text::Text;

/// The font of the system the preview reads by default.
const SYSTEM_FONT: &str = "/System/Library/Fonts/SFNS.ttf";

/// No key held.
pub(super) const NONE: Mods = Mods {
    shift: false,
    command: false,
    alt: false,
};

/// Shift held.
pub(super) const SHIFT: Mods = Mods {
    shift: true,
    command: false,
    alt: false,
};

/// Command held.
pub(super) const COMMAND: Mods = Mods {
    shift: false,
    command: true,
    alt: false,
};

/// The text at `scale`: the fonts of the system, or the font of dots where they are missing (the
/// controls work the same).
pub(super) fn text(scale: f64) -> Text {
    let mut text = Text::load(Path::new(SYSTEM_FONT));
    text.prepare(scale);
    text
}

/// A canvas of `width` by `height`.
pub(super) fn canvas(width: u32, height: u32) -> Canvas {
    let mut canvas = Canvas::with_capacity(width as usize * height as usize);
    canvas.resize(width, height);
    canvas
}

/// The center of `rect`.
pub(super) fn center(rect: Rect) -> (f32, f32) {
    ((rect.x + rect.w / 2) as f32, (rect.y + rect.h / 2) as f32)
}

/// A press and a release at `point`.
pub(super) fn click(point: (f32, f32)) -> [Event<'static>; 2] {
    [Event::Down(point, NONE), Event::Up(point, NONE)]
}

/// The events of a press at `from`, a move to `to`, and a release there.
pub(super) fn drag(from: (f32, f32), to: (f32, f32), mods: Mods) -> [Event<'static>; 3] {
    [
        Event::Down(from, mods),
        Event::Move(to, mods),
        Event::Up(to, mods),
    ]
}

/// The tooltip of the window drawn by us whatever the system the tests run on: what a system
/// without bubbles of its own shows.
pub(super) fn drawn_tooltip() -> Tooltip {
    let mut tip = Tooltip::default();
    tip.drawn = true;
    tip
}

/// Writes `canvas` where the variable of the environment `name` says, if it is set: a sheet to be
/// looked at.
pub(super) fn keep_sheet(canvas: &Canvas, name: &str) {
    if let Some(path) = std::env::var_os(name)
        && let Err(error) = crate::snapshot::write(canvas, Path::new(&path))
    {
        panic!("{error}");
    }
}
