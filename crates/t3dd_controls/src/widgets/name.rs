//! The name of a document and the mark of the work its file lacks, one look wherever it is named
//! (its tab, a crumb of a trail): a dot in the color of a warning, after the name.

use super::{Look, paint};
use crate::canvas::{Canvas, Pixel};
use crate::numbers::{HALF, HALVES};
use crate::text::{Cut, Style, Text};

/// Draws a mark (a dot of `controls.look.modified_mark` across) in `color`, its left at `left`,
/// its middle at `middle` down: the one writing of the place of a mark, a value changed or a
/// document not saved.
pub(crate) fn draw_mark(
    canvas: &mut Canvas,
    look: &Look,
    (left, middle): (i64, f32),
    color: Pixel,
) {
    let radius = look.modified_mark as f32 * HALF;
    paint::disc(canvas, (left as f32 + radius, middle), radius, color);
}

/// Draws the mark of a document not saved, its left at `left`, its middle at `middle` down.
pub fn draw_unsaved_mark(canvas: &mut Canvas, look: &Look, at: (i64, f32)) {
    draw_mark(canvas, look, at, look.warning);
}

/// Draws `name` from `at` (its left, the top of its line) within `room` pixels, in `ink`, cut with
/// an ellipsis, and after it the mark when it is `unsaved`; the mark keeps its room, the name
/// gives way. Gives where it ends.
pub fn draw_document_name(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    (at, room): ((i64, i64), i64),
    (name, unsaved, ink): (&str, bool, Pixel),
) -> i64 {
    let style = Style::Row;
    let mark = if unsaved {
        look.modified_mark + look.gap / HALVES
    } else {
        0
    };
    let end = text.draw_within(canvas, at, style, ink, name, (room - mark).max(0), Cut::End);
    if !unsaved {
        return end;
    }
    let middle = at.1 as f32 + text.line_height(style) as f32 * HALF;
    draw_unsaved_mark(canvas, look, (end + look.gap / HALVES, middle));
    end + mark
}
