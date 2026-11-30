//! The name of a document and the mark of the work its file lacks, one look wherever it is named
//! (its tab, a crumb of a trail): a dot in the color of a warning, after the name, or in the place
//! of the button that closes a tab while the pointer is away.

use super::{Look, paint};
use crate::canvas::Canvas;
use crate::text::{Cut, Style, Text};

/// Draws the mark of a document not saved centered at `center`.
pub(crate) fn draw_unsaved_mark(canvas: &mut Canvas, look: &Look, center: (f32, f32)) {
    paint::disc(
        canvas,
        center,
        look.modified_mark as f32 / 2.0,
        look.warning,
    );
}

/// Draws `name` from `at` (its left, the top of its line) within `room` pixels, in `ink`, cut with
/// an ellipsis, and after it the mark when it is `unsaved`; the mark keeps its room, the name
/// gives way. Gives where it ends.
pub(crate) fn draw_document_name(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    (at, room): ((i64, i64), i64),
    (name, unsaved, ink): (&str, bool, crate::canvas::Pixel),
) -> i64 {
    let style = Style::Row;
    let mark = if unsaved {
        look.modified_mark + look.gap / 2
    } else {
        0
    };
    let end = text.draw_within(canvas, at, style, ink, name, (room - mark).max(0), Cut::End);
    if !unsaved {
        return end;
    }
    let middle = at.1 as f32 + text.line_height(style) as f32 / 2.0;
    let center = (
        end as f32 + (look.gap / 2) as f32 + look.modified_mark as f32 / 2.0,
        middle,
    );
    draw_unsaved_mark(canvas, look, center);
    end + mark
}
