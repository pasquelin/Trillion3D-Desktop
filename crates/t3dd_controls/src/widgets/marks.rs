//! The plain marks of the window, each written once and placed by every panel and window: a line
//! of words ([`Words`]), a glyph ([`Glyph`]), a glyph with its words ([`Tagged`]), a tag read and
//! never played ([`Tag`]), a rule ([`Rule`]), a ground ([`Ground`]: of a window, of a bar, of a
//! card), the title of a page and a value read only. Nothing outside the components draws words, a
//! glyph, a tag, a rule or a ground itself: it places one of these.

use super::{Look, Rect};
use crate::canvas::{Canvas, Pixel};
use crate::icons::Icon;
use crate::numbers::{TWICE, centred_in};
use crate::text::{Cut, Style, Text};

/// A line of words.
pub struct Words;

impl Words {
    /// Writes `words` in `style` and `color` from `x`, in the middle of the band `y`, `height`
    /// high, within `room` pixels (an ellipsis past it); where it ends.
    pub fn write(
        canvas: &mut Canvas,
        text: &Text,
        (x, y, height): (i64, i64, i64),
        (style, color): (Style, Pixel),
        words: &str,
        room: i64,
    ) -> i64 {
        let top = text.centred(style, y, height);
        Self::write_at(
            canvas,
            text,
            (x, top),
            (style, color),
            words,
            (room, Cut::End),
        )
    }

    /// Writes `words` in `style` and `color` ending at `right`, in the middle of the band `y`,
    /// `height` high; where it starts.
    pub fn write_right(
        canvas: &mut Canvas,
        text: &Text,
        (right, y, height): (i64, i64, i64),
        (style, color): (Style, Pixel),
        words: &str,
    ) -> i64 {
        let top = text.centred(style, y, height);
        let x = right - text.width(style, words);
        text.draw(canvas, (x, top), style, color, words);
        x
    }

    /// Writes `words` whole in `style` and `color` from `x`, in the middle of the band `y`,
    /// `height` high: words the caller measured already and made room for, so nothing is measured
    /// again and nothing cut.
    pub fn write_whole(
        canvas: &mut Canvas,
        text: &Text,
        (x, y, height): (i64, i64, i64),
        (style, color): (Style, Pixel),
        words: &str,
    ) {
        let top = text.centred(style, y, height);
        text.draw(canvas, (x, top), style, color, words);
    }

    /// Writes `words` in `style` and `color`, the top of its line at `at`, within `room` pixels,
    /// cut at `cut` with an ellipsis past it; where it ends.
    pub fn write_at(
        canvas: &mut Canvas,
        text: &Text,
        at: (i64, i64),
        (style, color): (Style, Pixel),
        words: &str,
        (room, cut): (i64, Cut),
    ) -> i64 {
        text.draw_within(canvas, at, style, color, words, room.max(0), cut)
    }
}

/// The title of a page of a window (a page of the settings, a kind of a new document), from `at`
/// within `width`: in the text's color, one line cut with an ellipsis.
pub fn draw_page_title(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    (at, width): ((i64, i64), i64),
    words: &str,
) {
    Words::write_at(
        canvas,
        text,
        at,
        (PAGE_TITLE, look.text),
        words,
        (width, Cut::End),
    );
}

/// The height of the title of a page, as [`draw_page_title`] writes it.
pub fn page_title_height(text: &Text) -> i64 {
    text.line_height(PAGE_TITLE)
}

/// The words of the title of a page: 16 points, semibold, as the web editor's.
const PAGE_TITLE: Style = Style::PageTitle;

#[cfg(test)]
mod tests {
    #[test]
    fn the_title_of_a_page_is_written_in_16_semibold() {
        // « Nouvelle matière » in the web editor: 16 on 24, 600.
        assert_eq!(super::PAGE_TITLE, crate::text::Style::PageTitle);
    }

    #[test]
    fn a_tag_takes_no_event() {
        use super::super::Rect;
        use super::super::test_kit::{canvas, changed_box, look, text};
        // Read from its source: a tag holds no state, and nothing of it takes an event, a key or
        // the pointer, nor shows that it could be played.
        let source = include_str!("marks.rs");
        assert!(
            source.contains("\npub struct Tag;\n"),
            "a tag holds no state"
        );
        let Some((_, body)) = source.split_once("\nimpl Tag {\n") else {
            panic!("the tag is written in this file");
        };
        let Some((body, _)) = body.split_once("\n}\n") else {
            panic!("the writing of the tag ends");
        };
        let code: Vec<&str> = body
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect();
        for played in ["Event", "Intent", "Cursor", "ButtonState", "self"] {
            assert!(
                code.iter().all(|line| !line.contains(played)),
                "a tag knows `{played}`"
            );
        }
        // The table of the components places it as drawn only.
        let table = include_str!("../widgets.rs");
        let Some(row) = table.lines().find(|line| line.starts_with("//! | `Tag` |")) else {
            panic!("the tag has its row in the table of the components");
        };
        assert!(
            row.ends_with("drawn only |") && !row.contains("`event"),
            "{row}"
        );
        // Drawn, it covers its rectangle only, on the ground of a control.
        let (look, text) = (look(1.0), text(1.0));
        let width = super::Tag::width(&text, &look, "Project");
        let rect = Rect::new(4, 4, width, super::Tag::height(&text, &look));
        let blank = canvas(SHEET.0, SHEET.1);
        let mut sheet = canvas(SHEET.0, SHEET.1);
        super::Tag::draw(&mut sheet, (&text, &look), rect, ("Project", look.muted));
        let changed = changed_box(&blank, &sheet);
        assert!(
            changed.is_some_and(|changed| changed.within(&rect)),
            "{changed:?}"
        );
        let start = usize::try_from(rect.x + look.chip_padding / 2).unwrap_or(0);
        let middle = usize::try_from(rect.y + rect.h / 2).unwrap_or(0);
        let width = SHEET.0 as usize;
        assert_eq!(
            sheet.pixels()[middle * width + start],
            look.surface,
            "its ground"
        );
    }

    /// Fixed (test): the size of the sheet a tag is drawn on, in pixels.
    const SHEET: (u32, u32) = (120, 40);
}

/// Writes a value that is read and not changed in the middle of `rect`, in `style` and the text's
/// color: a path is cut at its start, so that the name of its file stays; any other value at its
/// end.
pub fn draw_value(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    rect: Rect,
    (style, words): (Style, &str),
) {
    let cut = if words.contains('/') {
        Cut::Start
    } else {
        Cut::End
    };
    let top = text.centred(style, rect.y, rect.h);
    Words::write_at(
        canvas,
        text,
        (rect.x, top),
        (style, look.text),
        words,
        (rect.w, cut),
    );
}

/// A glyph.
pub struct Glyph;

impl Glyph {
    /// Draws `icon`, `side` pixels square, its top left at `at`, in `color`.
    pub fn put(
        canvas: &mut Canvas,
        text: &Text,
        icon: Icon,
        (at, side): ((i64, i64), i64),
        color: Pixel,
    ) {
        text.icon(canvas, icon, at.0, at.1, side, color);
    }

    /// Draws `icon`, `side` pixels square, in the middle of `rect`, in `color`.
    pub fn put_in(
        canvas: &mut Canvas,
        text: &Text,
        icon: Icon,
        (rect, side): (Rect, i64),
        color: Pixel,
    ) {
        let at = (rect.centred_x(side), rect.centred_y(side));
        Self::put(canvas, text, icon, (at, side), color);
    }

    /// The picture of `icon` alone for the system (the row of one of its menus): `glyph` pixels
    /// square in `color` at the middle of a clear square `side` pixels large, its pixels red,
    /// green, blue and alpha, and its side. The glyph keeps its color to its smoothed edges.
    pub fn picture(icon: Icon, color: Pixel, (side, glyph): (i64, i64)) -> (Vec<u8>, u32) {
        let glyph = glyph.min(side);
        let size = u32::try_from(side).unwrap_or(0);
        let mut canvas = Canvas::with_capacity(usize::try_from(side * side).unwrap_or(0));
        canvas.resize(size, size);
        let [blue, green, red, _] = color;
        canvas.fill(0, 0, side, side, [blue, green, red, 0]);
        let at = centred_in(0, side, glyph);
        crate::icons::draw(&mut canvas, icon, at, at, glyph, color);
        let pixels = canvas
            .pixels()
            .iter()
            .flat_map(|[blue, green, red, alpha]| [*red, *green, *blue, *alpha])
            .collect();
        (pixels, size)
    }
}

/// A glyph with its words after it, both in the middle of their band: a face of the status bar,
/// the scene of the header, a line of the log.
#[derive(Clone, Copy, Debug)]
pub struct Tagged<'a> {
    /// The glyph, and its color.
    pub glyph: (Icon, Pixel),
    /// The words, their style and their color.
    pub words: (&'a str, Style, Pixel),
    /// The side of the glyph and the space between it and the words, in pixels.
    pub sizes: (i64, i64),
}

impl Tagged<'_> {
    /// Draws it from `x` in the band `y`, `height` high, within `room` pixels (its words cut with
    /// an ellipsis past it); where its words end.
    pub fn write(&self, canvas: &mut Canvas, text: &Text, band: (i64, i64, i64), room: i64) -> i64 {
        let (x, y, height) = band;
        let (side, gap) = self.sizes;
        let (icon, tint) = self.glyph;
        Glyph::put(
            canvas,
            text,
            icon,
            ((x, centred_in(y, height, side)), side),
            tint,
        );
        let (words, style, color) = self.words;
        let start = x + side + gap;
        Words::write(
            canvas,
            text,
            (start, y, height),
            (style, color),
            words,
            room - side - gap,
        )
    }

    /// Draws it ending at `right` in the band `y`, `height` high; where its glyph starts.
    pub fn write_right(&self, canvas: &mut Canvas, text: &Text, band: (i64, i64, i64)) -> i64 {
        let (right, y, height) = band;
        let (words, style, color) = self.words;
        let start = Words::write_right(canvas, text, (right, y, height), (style, color), words);
        let (side, gap) = self.sizes;
        let x = start - gap - side;
        let (icon, tint) = self.glyph;
        Glyph::put(
            canvas,
            text,
            icon,
            ((x, centred_in(y, height, side)), side),
            tint,
        );
        x
    }
}

/// A tag: short words on a ground that say what a thing is (the level a value of a setting comes
/// from), read and never played. It has no state, takes no event and changes nothing under the
/// pointer: a filter that plays is a [`super::Chip`]. The ground of a control, small corners, no
/// edge; its words in the words of a field, muted or in the ink of what they name.
pub struct Tag;

impl Tag {
    /// The width of a tag of `words`: its words and the space at each end.
    pub fn width(text: &Text, look: &Look, words: &str) -> i64 {
        TWICE * look.chip_padding + text.width(look.field_style, words)
    }

    /// The height of a tag: a line of its words and the space above and under it.
    pub fn height(text: &Text, look: &Look) -> i64 {
        TWICE * look.row_padding + text.line_height(look.field_style)
    }

    /// Draws the tag `words` in `ink` at `rect`: its ground, its words in the middle of its height,
    /// cut with an ellipsis when they pass it.
    pub fn draw(
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (words, ink): (&str, Pixel),
    ) {
        canvas.fill_rounded(
            (rect.x, rect.y, rect.w, rect.h),
            look.radius_small,
            look.surface,
        );
        let room = rect.w - TWICE * look.chip_padding;
        Words::write(
            canvas,
            text,
            (rect.x + look.chip_padding, rect.y, rect.h),
            (look.field_style, ink),
            words,
            room,
        );
    }
}

/// A rule: an edge thick, in the color of edges.
pub struct Rule;

impl Rule {
    /// The rule across from `at`, `width` long.
    pub fn across(canvas: &mut Canvas, look: &Look, (x, y): (i64, i64), width: i64) {
        canvas.fill(x, y, width, look.edge, look.border);
    }

    /// The rule down from `at`, `height` long.
    pub fn down(canvas: &mut Canvas, look: &Look, (x, y): (i64, i64), height: i64) {
        canvas.fill(x, y, look.edge, height, look.border);
    }

    /// The room along a row (or a column) the rule parting two groups of it takes: the space on
    /// each side of it and its own width.
    pub fn parting_length(look: &Look) -> i64 {
        TWICE * look.parting.0 + look.edge
    }

    /// The rule parting two groups of a row in `room` (as long as [`Self::parting_length`] along
    /// it), across the row and centred on it; of a column, the same turned. The bar of the view
    /// and the readout of the header part their groups with it.
    pub fn parting(canvas: &mut Canvas, look: &Look, room: Rect, lay: super::Lay) {
        let (space, length) = look.parting;
        match lay {
            super::Lay::Row => Self::down(
                canvas,
                look,
                (room.x + space, room.centred_y(length)),
                length,
            ),
            super::Lay::Column => Self::across(
                canvas,
                look,
                (room.centred_x(length), room.y + space),
                length,
            ),
        }
    }
}

/// A ground under what is drawn over it.
pub struct Ground;

impl Ground {
    /// The ground of a window, of the frame of the editor, of a bar: the chassis.
    pub fn window(canvas: &mut Canvas, look: &Look, rect: Rect) {
        Self::flat(canvas, rect, look.chassis);
    }

    /// The ground of a window over all of `canvas`, set to `width` by `height` first: each pixel
    /// written once, a larger size not cleared before it is grounded. The frame of the editor
    /// painted again whole, after a change of the size of its window.
    pub fn window_sized(canvas: &mut Canvas, look: &Look, (width, height): (u32, u32)) {
        canvas.resize_filled(width, height, look.chassis);
    }

    /// A plain ground of `color` at `rect`, square: the room of the view before it is drawn.
    pub fn flat(canvas: &mut Canvas, rect: Rect, color: Pixel) {
        canvas.fill(rect.x, rect.y, rect.w, rect.h, color);
    }

    /// The card of a panel or of the documents at `rect`: the panel's ground, its corners large.
    pub fn card(canvas: &mut Canvas, look: &Look, rect: Rect) {
        canvas.fill_rounded(
            (rect.x, rect.y, rect.w, rect.h),
            look.radius_large,
            look.panel,
        );
    }
}
