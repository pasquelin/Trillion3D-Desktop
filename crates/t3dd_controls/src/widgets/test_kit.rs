//! What the tests of the controls share, written once: the text of the system, a canvas, the keys
//! held, the gestures of the pointer, and the sheet kept where a variable of the environment says.

use std::path::Path;

use super::{Event, Mods};
use crate::canvas::Canvas;
use crate::text::Text;

/// The font of the system the preview reads by default.
const SYSTEM_FONT: &str = "/System/Library/Fonts/SFNS.ttf";

/// No key held.
pub(super) const NONE: Mods = Mods::NONE;

/// Shift held.
pub(super) const SHIFT: Mods = Mods::NONE.with_shift(true);

/// Command held.
pub(super) const COMMAND: Mods = Mods::NONE.with_command(true);

/// The text at `scale`: the fonts of the system, or the font of dots where they are missing (the
/// controls work the same).
pub fn text(scale: f64) -> Text {
    text_with(scale, &crate::settings::TextValues::default())
}

/// The text at `scale` made with `values`.
pub fn text_with(scale: f64, values: &crate::settings::TextValues) -> Text {
    let mut text = Text::load(Path::new(SYSTEM_FONT), values);
    text.prepare(scale);
    text
}

/// A canvas of `width` by `height`.
pub(super) fn canvas(width: u32, height: u32) -> Canvas {
    let mut canvas = Canvas::with_capacity(width as usize * height as usize);
    canvas.resize(width, height);
    canvas
}

/// A press and a release at `point`.
pub fn click(point: (f32, f32)) -> [Event<'static>; 2] {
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

/// The band of the tabs of documents of the editor, at one pixel a point: the tab and its air
/// above and below, 40 points (the editor's own measure, which the tests of the tabs lay them in).
pub(super) const TAB_BAND: i64 = 40;

/// Writes `canvas` where the variable of the environment `name` says, if it is set: a sheet to be
/// looked at.
pub(super) fn keep_sheet(canvas: &Canvas, name: &str) {
    if let Some(path) = std::env::var_os(name)
        && let Err(error) = crate::snapshot::write(canvas, Path::new(&path))
    {
        panic!("{error}");
    }
}
