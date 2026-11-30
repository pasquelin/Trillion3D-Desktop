//! The head of a section that folds: the whole row is a button of the height of a control, a
//! chevron (down open, right folded), the title in capitals, a short value at its end if any, and
//! the switch of the section at the very end if it has one. A click on the switch turns it without
//! folding; a click elsewhere folds or unfolds. Its background stays clear.

use super::tick::Toggle;
use super::{Cursor, Event, Intent, Look, Rect};
use crate::canvas::Canvas;
use crate::icons::{self, Icon};
use crate::text::{Cut, Text};

/// What a head shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SectionSpec<'a> {
    /// The title (drawn in capitals).
    pub(crate) title: &'a str,
    /// A short value at the end of the title, seen folded too (« 100 m »); empty for none.
    pub(crate) aside: &'a str,
    /// The switch of the section and whether it is on, if it has one.
    pub(crate) enable: Option<bool>,
}

/// The state of the head of a section, kept by the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SectionHead {
    /// Whether it is unfolded.
    pub(crate) open: bool,
    /// Whether the main button went down on the row (and not on the switch).
    down: bool,
    /// The switch.
    toggle: Toggle,
}

impl SectionHead {
    /// A head, unfolded if `open`.
    pub(crate) const fn new(open: bool) -> Self {
        Self {
            open,
            down: false,
            toggle: Toggle::new(),
        }
    }

    /// What the pointer looks like over it.
    pub(crate) fn cursor(&self) -> Cursor {
        Cursor::Pointer
    }

    /// The rectangle of the switch of the head at `row`.
    fn switch(look: &Look, row: Rect) -> Rect {
        Toggle::at_end(look, row, look.field_padding)
    }

    /// Takes `event` for the head at `row`; gives [`Intent::Toggled`] for its switch,
    /// [`Intent::Opened`] or [`Intent::Closed`] for its fold.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        row: Rect,
        look: &Look,
        spec: &SectionSpec<'_>,
    ) -> Intent {
        if let Some(on) = spec.enable {
            let switch = Self::switch(look, row);
            let over_switch = match event {
                Event::Down(point, _) | Event::Up(point, _) => switch.contains(point),
                _ => false,
            };
            let intent = self.toggle.event(event, switch, on);
            if intent != Intent::None || over_switch {
                self.down = false;
                return intent;
            }
        }
        match event {
            Event::Down(point, _) => {
                self.down = row.contains(point);
                Intent::None
            }
            Event::Up(point, _) if std::mem::take(&mut self.down) && row.contains(point) => {
                self.open = !self.open;
                if self.open {
                    Intent::Opened
                } else {
                    Intent::Closed
                }
            }
            Event::FocusLost => {
                self.down = false;
                Intent::None
            }
            _ => Intent::None,
        }
    }

    /// Draws the head at `row`.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        row: Rect,
        spec: &SectionSpec<'_>,
    ) {
        let side = look.glyph_row;
        let chevron = if self.open {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        };
        let left = row.x + look.field_padding;
        icons::draw(
            canvas,
            chevron,
            left,
            row.y + (row.h - side) / 2,
            side,
            look.muted,
        );
        let title_x = left + side + look.gap;
        let mut end = row.right() - look.field_padding;
        if let Some(on) = spec.enable {
            let switch = Self::switch(look, row);
            self.toggle.draw(canvas, look, switch, on);
            end = switch.x - look.gap;
        }
        let style = look.section_style;
        let top = text.centred(style, row.y, row.h);
        if !spec.aside.is_empty() {
            let aside_style = look.menu_style;
            let width = text.width(aside_style, spec.aside);
            let aside_top = text.centred(aside_style, row.y, row.h);
            text.draw(
                canvas,
                (end - width, aside_top),
                aside_style,
                look.muted,
                spec.aside,
            );
            end -= width + look.gap;
        }
        text.draw_within(
            canvas,
            (title_x, top),
            style,
            look.text,
            spec.title,
            (end - title_x).max(0),
            Cut::End,
        );
    }

    /// Draws the rule under a section that is not the last, at the bottom of `row`.
    pub(crate) fn draw_rule(canvas: &mut Canvas, look: &Look, row: Rect) {
        canvas.fill(
            row.x,
            row.bottom() - look.edge,
            row.w,
            look.edge,
            look.border,
        );
    }
}
