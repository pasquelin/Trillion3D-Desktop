//! The empty state of a panel, and the one wrapping of a text on several lines.
//!
//! An empty panel shows, in its middle, a glyph of 32 points muted at 40 %, a sentence muted in
//! 12 points no wider than 14 em (wrapped), then, if the wait can be measured, a bar of progress
//! 160 points wide and 4 high with its percentage under it, digits of one width (nothing moves
//! sideways as it grows); never a free sentence at the top left. A button, if any, goes under it,
//! where [`EmptyState::draw`] says.

use super::progress::{draw_progress, percent};
use super::{Look, Rect, Small};
use crate::canvas::{Canvas, Pixel, mix};
use crate::icons::Icon;
use crate::text::{Style, Text};

/// The empty state of a panel.
pub(crate) struct EmptyState;

impl EmptyState {
    /// Draws the empty state of the panel at `rect`: `icon`, `sentence`, and the progress `done`
    /// (0 to 1) if the wait can be measured. Gives the top of the room under it, for a button.
    pub(crate) fn draw(
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        rect: Rect,
        (icon, sentence, done): (Icon, &str, Option<f32>),
    ) -> i64 {
        let (side, opacity) = look.empty_glyph;
        let style = Style::Row;
        let lines = lines_height(text, style, sentence, look.empty_width);
        let progress = done.map_or(0, |_| {
            look.gap + look.progress.0 + look.gap + text.line_height(Style::Figures)
        });
        let height = side + look.gap + lines + progress;
        let mut y = rect.y + (rect.h - height) / 2;
        let glyph = mix(look.panel, look.muted, opacity);
        text.icon(canvas, icon, rect.x + (rect.w - side) / 2, y, side, glyph);
        y += side + look.gap;
        let room = (
            (rect.x + (rect.w - look.empty_width) / 2, y),
            look.empty_width,
        );
        y = draw_lines(
            canvas,
            text,
            room,
            (style, look.muted, Align::Middle),
            sentence,
        );
        if let Some(done) = done {
            y += look.gap;
            let bar = Rect::new(
                rect.x + (rect.w - look.progress.1) / 2,
                y,
                look.progress.1,
                look.progress.0,
            );
            draw_progress(canvas, look, bar, done);
            y += look.progress.0 + look.gap;
            let mut written = Small::new();
            percent(&mut written, done);
            let width = text.width(Style::Figures, written.as_str());
            let centred = (rect.x + (rect.w - width) / 2, y);
            text.draw(
                canvas,
                centred,
                Style::Figures,
                look.muted,
                written.as_str(),
            );
            y += text.line_height(Style::Figures);
        }
        y + look.gap
    }
}

/// How a wrapped text lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Align {
    /// From the start of its room.
    Start,
    /// In the middle of its room.
    Middle,
}

/// Draws `words` from `at` within `width`, wrapped at the words, each line in `style` and `ink`,
/// laid as `align`; gives the top under its last line. The one drawing of a text on several lines.
pub(crate) fn draw_lines(
    canvas: &mut Canvas,
    text: &Text,
    ((x, y), width): ((i64, i64), i64),
    (style, ink, align): (Style, Pixel, Align),
    words: &str,
) -> i64 {
    let line = text.line_height(style);
    let mut top = y;
    for (start, end) in lines_of(text, style, words, width) {
        let part = &words[start..end];
        let left = match align {
            Align::Start => x,
            Align::Middle => x + (width - text.width(style, part)) / 2,
        };
        text.draw(canvas, (left, top), style, ink, part);
        top += line;
    }
    top
}

/// The height of `words` wrapped within `width` in `style`.
pub(crate) fn lines_height(text: &Text, style: Style, words: &str, width: i64) -> i64 {
    let lines = i64::try_from(lines_of(text, style, words, width).count()).unwrap_or(0);
    lines * text.line_height(style)
}

/// The lines of `words` wrapped at `width` pixels in `style`: each its start and end in bytes. A
/// word wider than the width has a line of its own. Each word and each space between two is
/// measured once, a line being as wide as its words and its spaces. No allocation.
pub(crate) fn lines_of<'w>(
    text: &'w Text,
    style: Style,
    words: &'w str,
    width: i64,
) -> impl Iterator<Item = (usize, usize)> + 'w {
    let mut from = 0;
    std::iter::from_fn(move || {
        let rest = &words[from..];
        let start = from + (rest.len() - rest.trim_start().len());
        if start >= words.len() {
            return None;
        }
        let mut end = start;
        let mut used = 0;
        let mut at = start;
        while at < words.len() {
            let word_end = words[at..]
                .find(char::is_whitespace)
                .map_or(words.len(), |offset| at + offset);
            let word = text.width(style, &words[at..word_end]);
            if end > start {
                let reach = used + text.width(style, &words[end..at]) + word;
                if reach > width {
                    break;
                }
                used = reach;
            } else {
                used = word;
            }
            end = word_end;
            let tail = &words[word_end..];
            at = word_end + (tail.len() - tail.trim_start().len());
        }
        from = end;
        Some((start, end))
    })
}
