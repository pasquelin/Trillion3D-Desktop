//! The head of a section that folds: the whole row is a button of the height of a control, a
//! chevron (down open, right folded) in the ink of the title, the title in capitals, a short value
//! at its end if any, in the size of a row and the muted ink, and
//! the switch of the section at the very end if it has one. A click on the switch turns it without
//! folding; a click elsewhere folds or unfolds. Its background stays clear.

use super::pointer::Pointer;
use super::tick::Toggle;
use super::{Event, Intent, Look, Rect};
use crate::canvas::Canvas;
use crate::icons::Icon;
use crate::text::{Cut, Style, Text};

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

/// What the sections, the categories or the branches of a panel show as a whole: what the button
/// of its head that folds everything says, and does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FoldShown {
    /// One at least is open: a click folds them all.
    Open,
    /// All are folded: a click opens them all.
    Folded,
    /// Nothing folds: the button is greyed, saying why.
    Bare,
}

impl FoldShown {
    /// What `heads` show as a whole.
    pub(crate) fn of(heads: &[SectionHead]) -> Self {
        if heads.is_empty() {
            Self::Bare
        } else if heads.iter().any(|head| head.open) {
            Self::Open
        } else {
            Self::Folded
        }
    }
}

/// The state of the head of a section, kept by the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SectionHead {
    /// Whether it is unfolded.
    pub(crate) open: bool,
    /// The pointer over the row (not on the switch).
    pointer: Pointer,
    /// The switch.
    toggle: Toggle,
}

impl SectionHead {
    /// A head, unfolded if `open`.
    pub(crate) const fn new(open: bool) -> Self {
        Self {
            open,
            pointer: Pointer::AT_REST,
            toggle: Toggle::new(),
        }
    }

    /// The rectangle of the switch of the head at `row`: the only part of the head that does not
    /// fold it.
    pub(crate) fn switch(look: &Look, row: Rect) -> Rect {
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
                // A press on the switch is not a press on the row.
                self.pointer = Pointer::AT_REST;
                return intent;
            }
        }
        if self.pointer.click(event, row) {
            self.open = !self.open;
            return if self.open {
                Intent::Opened
            } else {
                Intent::Closed
            };
        }
        Intent::None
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
        text.icon(
            canvas,
            chevron,
            left,
            row.y + (row.h - side) / 2,
            side,
            look.text,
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
            let aside_style = Style::Row;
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

    /// Draws the head at `row` as one that cannot be played: drawn, then faded into `ground` as a
    /// control that cannot be played is.
    pub(crate) fn draw_greyed(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (row, ground): (Rect, crate::canvas::Pixel),
        spec: &SectionSpec<'_>,
    ) {
        self.draw(canvas, text, look, row, spec);
        super::paint::grey(canvas, look, row, ground);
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
