//! What the tests of the controls share, written once: the text of the system, a canvas (blank or
//! filled), the keys held, the gestures of the pointer, and the sheet kept where a variable of the
//! environment says. Its public part (the text, the look, a canvas, a click) is open to the tests
//! of another crate by the option `test-support`, which only their dependencies of tests ask, and
//! only in a build with the debug assertions: never in a build shipped.

#[cfg(test)]
use std::path::Path;

use super::{Event, Mods};
use crate::canvas::{Canvas, Pixel};
use crate::text::Text;

/// No key held.
pub(super) const NONE: Mods = Mods::NONE;

/// Shift held.
#[cfg(test)]
pub(super) const SHIFT: Mods = Mods::NONE.with_shift(true);

/// Command held.
#[cfg(test)]
pub(super) const COMMAND: Mods = Mods::NONE.with_command(true);

/// The text at `scale`: the fonts of the system, or the font of dots where they are missing (the
/// controls work the same).
pub fn text(scale: f64) -> Text {
    text_with(scale, &crate::settings::TextValues::default())
}

/// The look of the chart at `scale`: the default values, on a system that draws neither buttons
/// nor bar of title.
pub fn look(scale: f64) -> super::Look {
    super::Look::chart(
        &crate::settings::LookValues::default(),
        &super::SystemLook::default(),
        scale,
    )
}

/// The look and the text at one pixel a point: what most tests of the controls lay out with.
#[cfg(test)]
pub(super) fn look_and_text() -> (super::Look, Text) {
    (look(1.0), text(1.0))
}

/// The middle, down, of the line `index` of a list of lines a control high, in the pixels of its
/// surface: past its padding, `index` lines and their gaps, then half a line.
#[cfg(test)]
pub(super) fn list_line_y(look: &super::Look, index: i64) -> f32 {
    (look.menu_padding + index * (look.control + look.menu_gap) + look.control / 2) as f32
}

/// The middle of the line `index` of a list of lines a control high, `width` wide, in the pixels
/// of its surface.
#[cfg(test)]
pub(super) fn list_line_middle(look: &super::Look, width: i64, index: i64) -> (f32, f32) {
    ((width / 2) as f32, list_line_y(look, index))
}

/// The words of the buttons of the window of a picker of a color, in the tests: the one that
/// keeps, the one that puts back.
#[cfg(test)]
const PICKER_WORDS: super::color::PickerWords<'static> = ("Valider", "Annuler");

/// The window of a picker of a color laid with `look`, in the tests: its size and the words of its
/// buttons.
#[cfg(test)]
pub(super) fn picker_window(
    look: &super::Look,
) -> ((i64, i64), super::color::PickerWords<'static>) {
    (super::color::ColorField::window_size(look), PICKER_WORDS)
}

/// The swatch of a field of a color at `rect`, where the chart lays it: at its start, as wide as a
/// swatch of the look, as high as the field. Written from the chart, never read from the field: a
/// test that clicks there checks where the field puts its swatch.
#[cfg(test)]
pub(super) fn swatch_of(look: &super::Look, rect: super::Rect) -> super::Rect {
    super::Rect::new(rect.x, rect.y, look.swatch.0, rect.h)
}

/// The intents a field of a color at `rect` gives for `events`, those that are not none, in their
/// order.
#[cfg(test)]
pub(super) fn color_intents(
    field: &mut super::ColorField,
    events: &[Event<'_>],
    rect: super::Rect,
    (text, look): (&Text, &super::Look),
) -> Vec<super::ColorIntent> {
    events
        .iter()
        .map(|event| field.event_field(*event, rect, look, text))
        .filter(|intent| *intent != super::ColorIntent::None)
        .collect()
}

/// The width of the canvas of a line of a vector in the tests: the widest line they lay, 436, and
/// air past it.
#[cfg(test)]
const VECTOR_LINE_CANVAS_WIDTH: u32 = 460;

/// The line `line` of `vector`, named « Position », drawn with the values of `spec` on a canvas of
/// the panel as high as the field.
#[cfg(test)]
pub(super) fn vector_line_canvas(
    vector: &mut super::VectorField,
    (text, look): (&Text, &super::Look),
    spec: &super::NumberSpec,
    line: &super::PropertyLine,
) -> Canvas {
    let height = u32::try_from(vector.height(look, look.control)).unwrap_or(0);
    let mut canvas = filled_canvas(VECTOR_LINE_CANVAS_WIDTH, height, look.panel);
    vector.draw_line(&mut canvas, (text, look), ("Position", spec), line);
    canvas
}

/// A click in the middle of `part`, each of its events given to `play` with `target`.
#[cfg(test)]
pub(super) fn press<T, R>(
    target: &mut T,
    part: super::Rect,
    mut play: impl FnMut(&mut T, Event<'static>) -> R,
) {
    for event in click(super::Rect::middle(part)) {
        play(target, event);
    }
}

/// The text at `scale` made with `values`.
pub fn text_with(scale: f64, values: &crate::settings::TextValues) -> Text {
    let mut text = Text::load(None, values);
    text.prepare(scale);
    text
}

/// A canvas of `width` by `height`.
pub fn canvas(width: u32, height: u32) -> Canvas {
    let mut canvas = Canvas::with_capacity(width as usize * height as usize);
    canvas.resize(width, height);
    canvas
}

/// A canvas of `width` by `height`, every pixel `color`.
pub fn filled_canvas(width: u32, height: u32, color: Pixel) -> Canvas {
    let mut canvas = canvas(width, height);
    canvas.fill(0, 0, i64::from(width), i64::from(height), color);
    canvas
}

/// The count of the pixels of `canvas` that are `color`.
pub fn count_of(canvas: &Canvas, color: Pixel) -> usize {
    canvas
        .pixels()
        .iter()
        .filter(|pixel| **pixel == color)
        .count()
}

/// The smallest rectangle that holds every pixel `before` and `after` (two canvases of one size)
/// do not share, if any: where a drawing changed what was drawn.
#[cfg(test)]
pub(super) fn changed_box(before: &Canvas, after: &Canvas) -> Option<super::Rect> {
    let width = before.width() as usize;
    let (mut left, mut top, mut right, mut bottom) = (usize::MAX, usize::MAX, 0, 0);
    for (at, _) in before
        .pixels()
        .iter()
        .zip(after.pixels())
        .enumerate()
        .filter(|(_, (one, other))| one != other)
    {
        let (x, y) = (at % width, at / width);
        (left, top) = (left.min(x), top.min(y));
        (right, bottom) = (right.max(x + 1), bottom.max(y + 1));
    }
    let side = |from: usize, to: usize| i64::try_from(to - from).unwrap_or(i64::MAX);
    let at = |place: usize| i64::try_from(place).unwrap_or(i64::MAX);
    (left != usize::MAX)
        .then(|| super::Rect::new(at(left), at(top), side(left, right), side(top, bottom)))
}

/// Fixed (structure): the events of a click: a press, then its release.
const CLICK_EVENTS: usize = 2;

/// A press and a release at `point`.
pub fn click(point: (f32, f32)) -> [Event<'static>; CLICK_EVENTS] {
    [Event::Down(point, NONE), Event::Up(point, NONE)]
}

/// Fixed (structure): the events of a value typed over: a click, all its text chosen, the text.
#[cfg(test)]
const TYPED_OVER_EVENTS: usize = 4;

/// A click at `point`, all the text there chosen, then `value` typed over it.
#[cfg(test)]
pub(super) fn typed_over(point: (f32, f32), value: &str) -> [Event<'_>; TYPED_OVER_EVENTS] {
    let [down, up] = click(point);
    [
        down,
        up,
        Event::Key(super::Key::Letter('a'), COMMAND),
        Event::Text(value),
    ]
}

/// The events of a press at `from`, a move to `to`, and a release there.
#[cfg(test)]
pub(super) fn drag(from: (f32, f32), to: (f32, f32), mods: Mods) -> [Event<'static>; 3] {
    [
        Event::Down(from, mods),
        Event::Move(to, mods),
        Event::Up(to, mods),
    ]
}

/// The band of the tabs of documents of the editor, at one pixel a point: the tab and its air
/// above and below, 40 points (the editor's own measure, which the tests of the tabs lay them in).
#[cfg(test)]
pub(super) const TAB_BAND: i64 = 40;

/// Writes `canvas` where the variable of the environment `name` says, if it is set: a sheet to be
/// looked at.
#[cfg(test)]
pub(crate) fn keep_sheet(canvas: &Canvas, name: &str) {
    if let Some(path) = std::env::var_os(name)
        && let Err(error) = crate::snapshot::write(canvas, Path::new(&path))
    {
        panic!("{error}");
    }
}
