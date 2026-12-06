//! The line of a setting in a window of settings: on its head its name (after the place of a mark
//! of a change not yet applied, kept whether drawn or not), its control, and the button that puts
//! back the default at the end (a [`super::ResetButton`] at [`SettingLine::reset`], drawn by
//! [`super::ResetButton::draw_in_window`]: nothing while the value is its default); the words that
//! explain it a gap under the head, across the line; a rule of the raised surface under the line,
//! a space of 12 points above and under it.

use super::{Look, Rect};
use crate::canvas::Canvas;
use crate::numbers::{HALVES, HALVES_F32, PERMILLE, TWICE};
use crate::text::{Cut, Text};

/// Where the parts of a line of setting lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingLine {
    /// The name.
    pub label: Rect,
    /// The words that explain, under the name (as wide as the room before the control).
    pub help: Rect,
    /// The control.
    pub control: Rect,
    /// The button that puts back the default.
    pub reset: Rect,
    /// The whole line, its rule at its bottom.
    pub row: Rect,
}

impl SettingLine {
    /// The height of a line, with words that explain or not: the head of a control high, and
    /// the words a gap under it.
    pub fn height(text: &Text, look: &Look, explained: bool) -> i64 {
        let words = if explained {
            look.gap + text.line_height(look.caption.1)
        } else {
            0
        };
        TWICE * look.setting_padding
            + look.control.max(text.line_height(look.setting_style))
            + words
    }

    /// The parts of the line at `row`: on its head the name in the middle of the height of a
    /// control, the control, the button of the default at the end; under it, a gap below, the
    /// words that explain, across the line (no wider than a legend).
    pub fn at(text: &Text, look: &Look, row: Rect) -> Self {
        let inner = Rect::new(
            row.x,
            row.y + look.setting_padding,
            row.w,
            row.h - TWICE * look.setting_padding,
        );
        let head = look.control.max(text.line_height(look.setting_style));
        let name = inner.w * look.setting_share / PERMILLE;
        let side = look.window_button;
        let reset = Rect::new(
            inner.right() - side,
            inner.y + (head - side) / HALVES,
            side,
            side,
        );
        let control_x = inner.x + name + look.gap;
        let line = text.line_height(look.setting_style);
        Self {
            label: Rect::new(inner.x, inner.y + (head - line) / HALVES, name, line),
            help: Rect::new(
                inner.x,
                inner.y + head + look.gap,
                inner.w.min(look.legend_width),
                text.line_height(look.caption.1),
            ),
            control: Rect::new(
                control_x,
                inner.y + (head - look.control) / HALVES,
                (reset.x - look.gap - control_x).max(0),
                look.control,
            ),
            reset,
            row,
        }
    }

    /// The row of a line of alert ([`super::AlertLine`]) at `rect`, under a line of setting: from
    /// the start of the name to the end of the control, a control high from the top of `rect`, so
    /// that its button ends under the end of the control above.
    pub fn alert_row(text: &Text, look: &Look, rect: Rect) -> Rect {
        let line = Self::at(
            text,
            look,
            Rect::new(
                rect.x,
                rect.y - look.setting_padding,
                rect.w,
                rect.h + look.setting_padding,
            ),
        );
        Rect::new(
            line.label.x,
            line.control.y,
            line.control.right() - line.label.x,
            line.control.h,
        )
    }

    /// Draws the name of the line after the place of its mark (the mark drawn there if
    /// `modified`: the name never moves), the words that explain if any, and its rule.
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        (name, help): (&str, &str),
        modified: bool,
    ) {
        let mark = look.modified_mark;
        if modified {
            let center = (
                (self.label.x + mark / HALVES) as f32,
                (self.label.y + self.label.h / HALVES) as f32,
            );
            super::paint::disc(canvas, center, mark as f32 / HALVES_F32, look.accent);
        }
        let x = self.label.x + mark + look.label_glyph_gap;
        text.draw_within(
            canvas,
            (x, self.label.y),
            look.setting_style,
            look.text,
            name,
            (self.label.right() - x).max(0),
            Cut::End,
        );
        if !help.is_empty() {
            let (ink, style) = look.caption;
            text.draw_within(
                canvas,
                (self.help.x, self.help.y),
                style,
                ink,
                help,
                self.help.w,
                Cut::End,
            );
        }
        canvas.fill(
            self.row.x,
            self.row.bottom() - look.edge,
            self.row.w,
            look.edge,
            look.elevated,
        );
    }
}
