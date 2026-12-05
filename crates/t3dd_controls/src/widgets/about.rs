//! The mark of the program (its icon, provisional: a cube on the square of the accent of the
//! brand) and the card that says what the program is (« About »): the mark, the name, the
//! version, the line of the rights, and the button to the licences, centred one under the other.

use super::{Button, ButtonKind, ButtonState, Look, Rect, page_title_height};
use crate::canvas::Canvas;
use crate::icons::{self, Icon};
use crate::numbers::{HALVES, TWICE};
use crate::text::{Style, Text};

/// Fixed (format): the drawing of the mark of the program, provisional, data of a drawing as the
/// outlines of the icons are (docs/design/editeur.md §9, « Constantes gardées en dur »): the share
/// of its side its corners are rounded by, and the share the cube at its middle takes.
const MARK_SHAPE: (f64, f64) = (0.225, 0.6);

/// Fixed (structure): the lines of words of the card, under the mark: the name, the version, the
/// rights.
const CARD_LINES: usize = 3;

/// The mark of the program.
#[derive(Debug, Clone, Copy)]
pub struct AppMark;

impl AppMark {
    /// Draws the mark `side` pixels square with its corner at `(x, y)`: the square of the accent,
    /// its corners rounded, the cube in the colour over the accent at its middle.
    pub fn draw(canvas: &mut Canvas, look: &Look, (x, y): (i64, i64), side: i64) {
        let (corner, glyph) = MARK_SHAPE;
        let share = |of: f64| (side as f64 * of).round() as i64;
        canvas.fill_rounded((x, y, side, side), share(corner), look.accent);
        let glyph = share(glyph);
        let inset = (side - glyph) / HALVES;
        icons::draw(
            canvas,
            Icon::Cube,
            x + inset,
            y + inset,
            glyph,
            look.accent_content,
        );
    }
}

/// The words of the card of « About ».
#[derive(Debug, Clone, Copy)]
pub struct AboutWords<'a> {
    /// The name of the program.
    pub name: &'a str,
    /// Its version.
    pub version: &'a str,
    /// Its rights.
    pub rights: &'a str,
    /// The button to the licences.
    pub licences: &'a str,
}

/// The card of « About », laid in a room.
#[derive(Debug, Clone, Copy)]
pub struct AboutCard;

/// Where the parts of the card lie: the mark, the tops of its three lines, the button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Parts {
    mark: Rect,
    lines: [i64; CARD_LINES],
    button: Rect,
}

impl AboutCard {
    /// The parts of the card in `room`, centred across it, from its top.
    fn parts((text, look): (&Text, &Look), room: Rect, words: &AboutWords<'_>) -> Parts {
        let side = look.about_mark;
        let middle = room.x + room.w / HALVES;
        let mark = Rect::new(middle - side / HALVES, room.y, side, side);
        let name = mark.bottom() + look.gap * TWICE;
        let version = name + page_title_height(text) + look.gap / HALVES;
        let rights = version + text.line_height(Style::Body) + look.gap / HALVES;
        let width = Button::width(text, look, words.licences);
        let top = rights + text.line_height(Style::Body) + look.gap * TWICE;
        Parts {
            mark,
            lines: [name, version, rights],
            button: Rect::new(middle - width / HALVES, top, width, look.control),
        }
    }

    /// Where its button to the licences lies in `room`.
    pub fn button(setup: (&Text, &Look), room: Rect, words: &AboutWords<'_>) -> Rect {
        Self::parts(setup, room, words).button
    }

    /// Draws it in `room`, its button as `state` stands.
    pub fn draw(
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        room: Rect,
        words: &AboutWords<'_>,
        state: &ButtonState,
    ) {
        let parts = Self::parts((text, look), room, words);
        AppMark::draw(canvas, look, (parts.mark.x, parts.mark.y), parts.mark.w);
        let middle = room.x + room.w / HALVES;
        let lines = [
            (Style::PageTitle, look.text, words.name),
            (Style::Body, look.muted, words.version),
            (Style::Body, look.muted, words.rights),
        ];
        for ((style, color, line), top) in lines.into_iter().zip(parts.lines) {
            let width = text.width(style, line).min(room.w);
            text.draw(canvas, (middle - width / HALVES, top), style, color, line);
        }
        Button::draw(
            canvas,
            text,
            look,
            parts.button,
            (words.licences, ButtonKind::Neutral),
            state,
        );
    }
}
