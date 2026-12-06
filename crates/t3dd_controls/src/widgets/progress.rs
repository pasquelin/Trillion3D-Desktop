//! What waits: the bar of progress (a rail on the surface, 4 points high, small corners, filled
//! with the accent), the line of a task (its name, its bar, its percentage in digits of one width),
//! its face in the status bar (its words in the small text of the bar, muted, a bar 48 points
//! wide).

use std::fmt::Write;

use super::{Look, Rect, Small, paint};
use crate::canvas::{Canvas, Pixel};
use crate::numbers::{HALVES, PERCENT_F32};
use crate::text::{Cut, Style, Text};

/// Fixed (format): the widest percentage, which sets the room of the figures.
const WIDEST: &str = "100 %";

/// Draws a bar of progress at `rect`, `done` of the way (0 to 1).
pub fn draw_progress(canvas: &mut Canvas, look: &Look, rect: Rect, done: f32) {
    draw_rail(canvas, look, (rect, look.surface), done);
}

/// Draws a bar of progress at `rect` on a rail of `rail`, `done` of the way (0 to 1).
fn draw_rail(canvas: &mut Canvas, look: &Look, (rect, rail): (Rect, Pixel), done: f32) {
    paint::rounded(canvas, rect, look.radius_small, Some(rail), None);
    let filled = (rect.w as f32 * done.clamp(0.0, 1.0)).round() as i64;
    if filled > 0 {
        let bar = Rect::new(rect.x, rect.y, filled, rect.h);
        paint::rounded(canvas, bar, look.radius_small, Some(look.accent), None);
    }
}

/// Writes `done` (0 to 1) as a percentage into `into`.
pub fn percent(into: &mut Small, done: f32) {
    // Never `-0 %` nor `NaN %`: what is not a share done reads as none.
    let share = if done.is_nan() {
        0.0
    } else {
        done.clamp(0.0, 1.0)
    };
    let _ = write!(into, "{} %", (share * PERCENT_F32).round() + 0.0);
}

/// Draws at the end of `row` a bar `bar_width` wide and the percentage `done` after it, in
/// figures, muted; gives where the bar starts.
fn draw_bar_and_share(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    (row, rail): (Rect, Pixel),
    (done, bar_width): (f32, i64),
) -> i64 {
    let mut written = Small::new();
    percent(&mut written, done);
    let figures = Style::Figures;
    // The widest percentage, so the bar does not move as the figures grow.
    let room = text.width(figures, WIDEST);
    let top = text.centred(figures, row.y, row.h);
    text.draw_right(
        canvas,
        (row.right(), top),
        figures,
        look.muted,
        written.as_str(),
    );
    let bar_x = row.right() - room - look.gap - bar_width;
    let bar = Rect::new(
        bar_x,
        row.y + (row.h - look.progress.0) / HALVES,
        bar_width,
        look.progress.0,
    );
    draw_rail(canvas, look, (bar, rail), done);
    bar_x
}

/// Draws the line of a task at `row`: its `name`, then its bar and its percentage at its end.
pub fn draw_task(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    row: Rect,
    (name, done): (&str, f32),
) {
    let bar_width = look.progress.1.min(row.w / HALVES);
    let bar_x = draw_bar_and_share(canvas, (text, look), (row, look.surface), (done, bar_width));
    draw_task_name(canvas, (text, look), (row, bar_x), name);
}

/// Draws the line of a task at `row` in a flyout of the status bar, on the surface: its `name`
/// taking all the room the bar of the status bar leaves (48 points, on a rail raised from the
/// surface, so that it shows there), then its percentage.
pub fn draw_flyout_task(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    row: Rect,
    (name, done): (&str, f32),
) {
    let bar_x = draw_bar_and_share(
        canvas,
        (text, look),
        (row, look.elevated),
        (done, look.status_progress),
    );
    draw_task_name(canvas, (text, look), (row, bar_x), name);
}

/// Draws the `name` of the task of the line at `row`, cut before its bar at `bar_x`.
fn draw_task_name(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    (row, bar_x): (Rect, i64),
    name: &str,
) {
    let name_top = text.centred(Style::Row, row.y, row.h);
    text.draw_within(
        canvas,
        (row.x, name_top),
        Style::Row,
        look.text,
        name,
        (bar_x - look.gap - row.x).max(0),
        Cut::End,
    );
}

/// The width of the face of a task in the status bar of `words` ([`draw_status_task`]).
pub fn status_task_width(text: &Text, look: &Look, words: &str) -> i64 {
    text.width(Style::Label, words)
        + look.gap
        + look.status_progress
        + look.gap
        + text.width(Style::Figures, WIDEST)
}

/// Draws the face of a task under way in the status bar at `rect`, as wide as
/// [`status_task_width`] gives: its `words` in the small text of the bar, muted, then its bar at
/// the width of the status bar and its percentage.
pub fn draw_status_task(
    canvas: &mut Canvas,
    (text, look): (&Text, &Look),
    rect: Rect,
    (words, done): (&str, f32),
) {
    let bar_x = draw_bar_and_share(
        canvas,
        (text, look),
        (rect, look.surface),
        (done, look.status_progress),
    );
    let top = text.centred(Style::Label, rect.y, rect.h);
    text.draw_within(
        canvas,
        (rect.x, top),
        Style::Label,
        look.muted,
        words,
        (bar_x - look.gap - rect.x).max(0),
        Cut::End,
    );
}
