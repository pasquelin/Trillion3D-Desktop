//! The empty state of a panel, and the bar of progress.
//!
//! An empty panel shows, in its middle, a glyph of 32 points muted at 40 %, a sentence muted in
//! 12 points no wider than 14 em (wrapped), then, if the wait can be measured, a bar of progress
//! 160 points wide and 4 high with its percentage under it, digits of one width (nothing moves
//! sideways as it grows); never a free sentence at the top left. A button, if any, goes under it,
//! where [`EmptyState::draw`] says.
//!
//! A bar of progress: a rail on the surface, 4 points high, small corners, filled with the accent.

use std::fmt::Write;

use super::{Look, Rect, Small, paint};
use crate::canvas::Canvas;
use crate::icons::{self, Icon};
use crate::text::{Style, Text};

/// Draws a bar of progress at `rect`, `done` of the way (0 to 1).
pub(crate) fn draw_progress(canvas: &mut Canvas, look: &Look, rect: Rect, done: f32) {
    paint::rounded(canvas, rect, look.radius_small, Some(look.surface), None);
    let filled = (rect.w as f32 * done.clamp(0.0, 1.0)).round() as i64;
    if filled > 0 {
        let bar = Rect::new(rect.x, rect.y, filled, rect.h);
        paint::rounded(canvas, bar, look.radius_small, Some(look.accent), None);
    }
}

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
        let line = text.line_height(style);
        let lines = lines_of(text, style, sentence, look.empty_width).count();
        let lines = i64::try_from(lines).unwrap_or(0);
        let progress = done.map_or(0, |_| {
            look.gap + look.progress.0 + look.gap + text.line_height(Style::Figures)
        });
        let height = side + look.gap + lines * line + progress;
        let mut y = rect.y + (rect.h - height) / 2;
        let glyph = crate::canvas::mix(look.panel, look.muted, opacity);
        icons::draw(canvas, icon, rect.x + (rect.w - side) / 2, y, side, glyph);
        y += side + look.gap;
        for (start, end) in lines_of(text, style, sentence, look.empty_width) {
            let part = &sentence[start..end];
            let width = text.width(style, part);
            text.draw(
                canvas,
                (rect.x + (rect.w - width) / 2, y),
                style,
                look.muted,
                part,
            );
            y += line;
        }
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
            let mut percent = Small::new();
            if write!(percent, "{} %", (done.clamp(0.0, 1.0) * 100.0).round()).is_ok() {
                let width = text.width(Style::Figures, percent.as_str());
                text.draw(
                    canvas,
                    (rect.x + (rect.w - width) / 2, y),
                    Style::Figures,
                    look.muted,
                    percent.as_str(),
                );
            }
            y += text.line_height(Style::Figures);
        }
        y + look.gap
    }
}

/// The lines of `words` wrapped at `width` pixels in `style`: each its start and end in bytes. A
/// word wider than the width has a line of its own. No allocation.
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
        let mut at = start;
        while at < words.len() {
            let word_end = words[at..]
                .find(char::is_whitespace)
                .map_or(words.len(), |offset| at + offset);
            if end > start && text.width(style, &words[start..word_end]) > width {
                break;
            }
            end = word_end;
            let tail = &words[word_end..];
            at = word_end + (tail.len() - tail.trim_start().len());
        }
        from = end;
        Some((start, end))
    })
}
