//! The line of a setting in a window of settings: its name (with a mark when its value is not its
//! default) and the words that explain it under it, its control at the end, the button that puts
//! back the default after it (a [`super::ResetButton`] at [`SettingLine::reset`]), played only
//! while the value differs; a rule under the line, a space of 12 points above and under it.

use super::{Look, Rect};
use crate::canvas::Canvas;
use crate::text::{Cut, Style, Text};

/// Where the parts of a line of setting lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SettingLine {
    /// The name.
    pub(crate) label: Rect,
    /// The words that explain, under the name (as wide as the room before the control).
    pub(crate) help: Rect,
    /// The control.
    pub(crate) control: Rect,
    /// The button that puts back the default.
    pub(crate) reset: Rect,
    /// The whole line, its rule at its bottom.
    pub(crate) row: Rect,
}

impl SettingLine {
    /// The height of a line, with words that explain or not.
    pub(crate) fn height(text: &Text, look: &Look, explained: bool) -> i64 {
        let words = if explained {
            text.line_height(look.menu_style)
        } else {
            0
        };
        2 * look.setting_padding + look.control.max(text.line_height(Style::Body) + words)
    }

    /// The parts of the line at `row`.
    pub(crate) fn at(text: &Text, look: &Look, row: Rect) -> Self {
        let inner = Rect::new(
            row.x,
            row.y + look.setting_padding,
            row.w,
            row.h - 2 * look.setting_padding,
        );
        let name = inner.w * look.setting_share / 1000;
        let side = look.control_inline;
        let reset = Rect::new(
            inner.right() - side,
            inner.y + (look.control - side) / 2,
            side,
            side,
        );
        let control_x = inner.x + name + look.gap;
        let line = text.line_height(Style::Body);
        Self {
            label: Rect::new(inner.x, inner.y, name, line),
            help: Rect::new(
                inner.x,
                inner.y + line,
                name,
                text.line_height(look.menu_style),
            ),
            control: Rect::new(
                control_x,
                inner.y,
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
    pub(crate) fn alert_row(text: &Text, look: &Look, rect: Rect) -> Rect {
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

    /// Draws the name of the line, its mark if `modified`, the words that explain if any, and its
    /// rule.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        (name, help): (&str, &str),
        modified: bool,
    ) {
        let mut x = self.label.x;
        if modified {
            let mark = look.modified_mark;
            let center = (
                (x + mark / 2) as f32,
                (self.label.y + self.label.h / 2) as f32,
            );
            super::paint::disc(canvas, center, mark as f32 / 2.0, look.accent);
            x += mark + look.gap / 2;
        }
        text.draw_within(
            canvas,
            (x, self.label.y),
            Style::Body,
            look.text,
            name,
            (self.label.right() - x).max(0),
            Cut::End,
        );
        if !help.is_empty() {
            super::draw_help(
                canvas,
                text,
                look,
                (self.help.x, self.help.y),
                self.help.w,
                help,
            );
        }
        canvas.fill(
            self.row.x,
            self.row.bottom() - look.edge,
            self.row.w,
            look.edge,
            look.border,
        );
    }
}
