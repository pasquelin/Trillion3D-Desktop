//! The notice over a view: a small card that says what is wrong there and what comes of it, in the
//! middle of what it is about. Its frame is that of a bubble of help, its words wrapped; it takes no
//! press, and its host puts it away once nothing is wrong any more.

use super::empty::{Align, draw_lines, lines_height, lines_width};
use super::{Look, Rect, paint};
use crate::canvas::Canvas;
use crate::icons::Icon;
use crate::numbers::TWICE;
use crate::text::{Style, Text};

/// What a notice says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Notice<'a> {
    /// What is wrong, in a sentence.
    pub title: &'a str,
    /// Why, and what to do or what the program does; empty for nothing more.
    pub words: &'a str,
}

/// Fixed (structure): the style of the title, and that of the words under it.
const STYLES: (Style, Style) = (Style::Title, Style::Row);

impl Notice<'_> {
    /// The room beside its glyph, `width` the widest the card may be.
    fn room(look: &Look, width: i64) -> i64 {
        let edges = TWICE * (look.tooltip_padding.0 + look.edge);
        (width - edges - look.glyph_row - look.gap).max(0)
    }

    /// The size of its card, `width` wide at most.
    pub fn size(&self, (text, look): (&Text, &Look), width: i64) -> (i64, i64) {
        let room = Self::room(look, width);
        let (title, words) = STYLES;
        let widest = lines_width(text, title, self.title, room)
            .max(lines_width(text, words, self.words, room));
        let mut tall = lines_height(text, title, self.title, room);
        if !self.words.is_empty() {
            tall += look.gap + lines_height(text, words, self.words, room);
        }
        (
            width - room + widest,
            tall + TWICE * (look.tooltip_padding.0 + look.edge),
        )
    }

    /// Draws it at `card`, whose size is that [`Self::size`] gave for the same `width`.
    pub fn draw(&self, canvas: &mut Canvas, (text, look): (&Text, &Look), card: Rect, width: i64) {
        paint::bubble_frame(canvas, look, card);
        let pad = look.tooltip_padding.0 + look.edge;
        let (left, top) = (card.x + pad, card.y + pad);
        text.icon(
            canvas,
            Icon::Warning,
            left,
            top,
            look.glyph_row,
            look.warning,
        );
        let x = left + look.glyph_row + look.gap;
        let room = Self::room(look, width);
        let (title, words) = STYLES;
        let under = draw_lines(
            canvas,
            text,
            ((x, top), room),
            (title, look.text, Align::Start),
            self.title,
        );
        draw_lines(
            canvas,
            text,
            ((x, under + look.gap), room),
            (words, look.muted, Align::Start),
            self.words,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_kit::{canvas, look_and_text};
    use super::*;

    /// The card holds its glyph and every line of its words, and nothing is drawn out of it. Fault to
    /// see failing: the words measured in one line, cut at the edge of the view.
    #[test]
    fn a_notice_holds_all_it_says() {
        let (look, text) = look_and_text();
        let notice = Notice {
            title: "The engine does not draw the 3D view: the processor draws it instead",
            words: "a client holds every place among the sources; the editor asks again by itself",
        };
        let width = look.tooltip_most;
        let (wide, tall) = notice.size((&text, &look), width);
        assert!(wide <= width);
        let one = text.line_height(STYLES.0) + text.line_height(STYLES.1);
        assert!(tall > TWICE * one, "wrapped");
        let mut image = canvas(400, 300);
        let card = Rect::new(20, 30, wide, tall);
        let before = canvas(400, 300);
        notice.draw(&mut image, (&text, &look), card, width);
        // The strokes of the glyph are thinner than a pixel: none is wholly of its colour.
        let pad = look.tooltip_padding.0 + look.edge;
        let mut glyph = (0..look.glyph_row)
            .flat_map(|y| (0..look.glyph_row).map(move |x| (card.x + pad + x, card.y + pad + y)))
            .map(|(x, y)| image.pixel(x, y));
        let ground = glyph.next();
        assert!(glyph.any(|pixel| Some(pixel) != ground), "its glyph");
        for y in 0..300 {
            for x in 0..400 {
                let inside = x >= card.x && x < card.right() && y >= card.y && y < card.bottom();
                assert!(
                    inside || image.pixel(x, y) == before.pixel(x, y),
                    "({x}, {y})"
                );
            }
        }
    }
}
