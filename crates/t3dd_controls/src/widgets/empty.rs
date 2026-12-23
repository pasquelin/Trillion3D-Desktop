//! The empty state of a panel, and the one wrapping of a text on several lines.
//!
//! An empty panel shows, in its middle, a glyph of 32 points muted at 40 %, a sentence muted in
//! 12 points no wider than 14 em (wrapped), then, if the wait can be measured, a bar of progress
//! 160 points wide and 4 high with its percentage under it, digits of one width (nothing moves
//! sideways as it grows); never a free sentence at the top left. A button, if any, goes under it,
//! where [`EmptyState::draw`] says.

use super::progress::{draw_progress, percent};
use super::{Button, ButtonKind, ButtonState, Look, Rect, Small};
use crate::canvas::{Canvas, Pixel, mix};
use crate::icons::Icon;
use crate::text::{Style, Text};

/// The empty state of a panel.
pub struct EmptyState;

impl EmptyState {
    /// Draws the empty state of the panel at `rect`: `icon`, `sentence`, and the progress `done`
    /// (0 to 1) if the wait can be measured. Gives the top of the room under it, for a button.
    pub fn draw(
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
        let mut y = rect.centred_y(height);
        let glyph = mix(look.panel, look.muted, opacity);
        text.icon(canvas, icon, rect.centred_x(side), y, side, glyph);
        y += side + look.gap;
        let room = ((rect.centred_x(look.empty_width), y), look.empty_width);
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
                rect.centred_x(look.progress.1),
                y,
                look.progress.1,
                look.progress.0,
            );
            draw_progress(canvas, look, bar, done);
            y += look.progress.0 + look.gap;
            let mut written = Small::new();
            percent(&mut written, done);
            let width = text.width(Style::Figures, written.as_str());
            let centred = (rect.centred_x(width), y);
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

    /// Draws the empty state of the panel at `rect`, `icon` and `sentence`, with the button of
    /// `label` in `state` under them, what gets the panel out of it: where the button lies.
    pub fn draw_with(
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (icon, sentence): (Icon, &str),
        (label, state): (&str, &ButtonState),
    ) -> Rect {
        let top = Self::draw(canvas, text, look, rect, (icon, sentence, None));
        let width = Button::width(text, look, label);
        let button = Rect::new(rect.centred_x(width), top, width, look.control);
        Button::draw(
            canvas,
            text,
            look,
            button,
            (label, ButtonKind::Neutral),
            state,
        );
        button
    }
}

/// How a wrapped text lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    /// From the start of its room.
    Start,
    /// In the middle of its room.
    Middle,
}

/// Draws `words` from `at` within `width`, wrapped at the words, each line in `style` and `ink`,
/// laid as `align`; gives the top under its last line. The one drawing of a text on several lines.
pub fn draw_lines(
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
            Align::Middle => crate::numbers::centred_in(x, width, text.width(style, part)),
        };
        text.draw(canvas, (left, top), style, ink, part);
        top += line;
    }
    top
}

/// The height of `words` wrapped within `width` in `style`.
pub fn lines_height(text: &Text, style: Style, words: &str, width: i64) -> i64 {
    let lines = i64::try_from(lines_of(text, style, words, width).count()).unwrap_or(0);
    lines * text.line_height(style)
}

/// The width of the widest line of `words` wrapped within `width` in `style`.
pub fn lines_width(text: &Text, style: Style, words: &str, width: i64) -> i64 {
    lines_of(text, style, words, width)
        .map(|(start, end)| text.width(style, &words[start..end]))
        .max()
        .unwrap_or(0)
}

/// The characters a line never starts with, in a text of ideographs or kana: closing marks, stops,
/// small kana, the mark of a long sound, the marks of repetition.
const NEVER_FIRST: &str = "、。，．・：；？！ー）」』】〕〉》〙〗〛｝］…‥々ゝゞヽヾぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮヵヶ)]},.!?:;%";

/// The characters a line never ends with, in a text of ideographs or kana: opening marks.
const NEVER_LAST: &str = "（「『【〔〈《〘〖〚｛［([{";

/// Whether `character` is of a writing that breaks between its characters, with no space between
/// its words: the ideographs, the kana, the syllables of Hangul, their marks and their wide forms.
fn breaks_anywhere(character: char) -> bool {
    matches!(
        u32::from(character),
        0x3000..=0x303F
            | 0x3040..=0x30FF
            | 0x31F0..=0x31FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xAC00..=0xD7AF
            | 0xF900..=0xFAFF
            | 0xFF00..=0xFFEF
            | 0x2_0000..=0x3_134F
    )
}

/// Whether a line may break between `before` and `after`, two characters with no space between
/// them: next to an ideograph or a kana, unless `after` never starts a line or `before` never
/// ends one.
fn breaks_between(before: char, after: char) -> bool {
    (breaks_anywhere(before) || breaks_anywhere(after))
        && !NEVER_FIRST.contains(after)
        && !NEVER_LAST.contains(before)
}

/// Where the piece of `words` from `at` ends: at a space, or where a line may break between two
/// characters.
fn piece_end(words: &str, at: usize) -> usize {
    let mut characters = words[at..].char_indices().peekable();
    while let Some((offset, character)) = characters.next() {
        if character.is_whitespace() {
            return at + offset;
        }
        match characters.peek() {
            Some(&(next_at, next)) if breaks_between(character, next) => return at + next_at,
            Some(_) => {}
            None => return words.len(),
        }
    }
    words.len()
}

/// The lines of `words` wrapped at `width` pixels in `style`: each its start and end in bytes.
/// A line breaks at a space, or between two characters of a writing with no spaces (ideographs,
/// kana, Hangul), never before a closing mark nor after an opening one. A piece wider than the
/// width has a line of its own. Each piece and each space between two is measured once, a line
/// being as wide as its pieces and its spaces. No allocation.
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
            let word_end = piece_end(words, at);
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
