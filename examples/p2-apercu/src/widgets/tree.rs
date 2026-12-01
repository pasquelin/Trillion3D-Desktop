//! A row of a tree or a list: from its start, its indent (12 points a level), a chevron 12 points
//! wide for a branch (down open, right folded) in the ink of the name, its glyph (14, tinted by its
//! kind), its name (12, cut with an ellipsis; renamed in place by the one field of text) and the
//! glyph 8 points apart, a suffix in monospace muted right after the name, and the eye that shows
//! or hides it at the end. The row chosen is on the soft accent, small corners, a point clear of
//! the rows above and under; a row takes no ground under the pointer; a row hidden is muted.
//!
//! A press on the chevron folds or unfolds at once; on the eye, shows or hides; elsewhere, chooses the row
//! (Shift extends, Command adds). Enter opens it.

use super::{ButtonState, Event, Intent, Key, Look, Rect, TextField, ToolButton, ToolHost, paint};
use crate::canvas::{Canvas, Pixel};
use crate::icons::Icon;
use crate::text::{Cut, Style, Text};

/// What a row shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TreeSpec<'a> {
    /// Its level, 0 at the root.
    pub(crate) depth: usize,
    /// Whether it is a branch, and whether open.
    pub(crate) branch: Option<bool>,
    /// Its glyph and its tint, if any.
    pub(crate) icon: Option<(Icon, Option<Pixel>)>,
    /// Its name.
    pub(crate) name: &'a str,
    /// A short suffix at its end, in monospace (an extension, a count); empty for none.
    pub(crate) suffix: &'a str,
    /// Whether it is chosen.
    pub(crate) chosen: bool,
    /// Whether it is shown, if it has an eye.
    pub(crate) shown: Option<bool>,
}

/// What a row means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowIntent {
    /// Nothing to do.
    None,
    /// Its branch opens (`true`) or folds.
    Fold(bool),
    /// It is chosen: alone, or extending the choice (Shift), or added to it (Command).
    Choose {
        /// Extends the choice to it.
        extend: bool,
        /// Adds it to the choice, or takes it out.
        add: bool,
    },
    /// It is shown (`true`) or hidden.
    Show(bool),
    /// It is to be opened.
    Open,
    /// The button at its end is pressed (the « + » of a row that adds under it).
    Action,
}

/// The state of a row, kept by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TreeRow {
    /// The eye.
    eye: ButtonState,
    /// The button at its end.
    action: ButtonState,
}

/// Where the parts of a row lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RowParts {
    /// The chevron that opens or closes a branch (its room, on a leaf).
    pub(crate) chevron: Rect,
    /// The glyph.
    pub(crate) glyph: Rect,
    /// The room of the name.
    pub(crate) name: Rect,
    /// The eye that shows or hides it, if it has one.
    pub(crate) eye: Option<Rect>,
    /// The button at its end, if it has one.
    pub(crate) action: Option<Rect>,
}

impl TreeRow {
    /// Where the parts of the row at `rect` showing `spec` lie, with a button at its end if
    /// `action`: the button last, the eye before it.
    pub(crate) fn parts(
        look: &Look,
        rect: Rect,
        (spec, action): (&TreeSpec<'_>, Option<Icon>),
    ) -> RowParts {
        let action = action.is_some();
        let depth = i64::try_from(spec.depth).unwrap_or(0);
        let start = rect.x + look.row_padding + depth * look.indent;
        let chevron = Rect::new(start, rect.y, look.glyph_small, rect.h);
        let glyph = Rect::new(
            chevron.right() + look.gap / 2,
            rect.y + (rect.h - look.glyph_row) / 2,
            look.glyph_row,
            look.glyph_row,
        );
        let side = look.control_inline;
        let mut end = rect.right() - look.row_padding;
        let mut button = |shown: bool| {
            shown.then(|| {
                let place = Rect::new(end - side, rect.y + (rect.h - side) / 2, side, side);
                end = place.x - look.gap / 2;
                place
            })
        };
        let action = button(action);
        let eye = button(spec.shown.is_some());
        let name_x = glyph.right() + look.gap;
        RowParts {
            chevron,
            glyph,
            name: Rect::new(name_x, rect.y, (end - name_x).max(0), rect.h),
            eye,
            action,
        }
    }

    /// The width the name of `spec` has in the room of the name at `name`, and the width of its
    /// suffix at the end of that room if it is drawn: a suffix that does not hold there is left
    /// out, never drawn over the glyph and the chevron.
    fn name_room(text: &Text, look: &Look, name: Rect, spec: &TreeSpec<'_>) -> (i64, Option<i64>) {
        if spec.suffix.is_empty() {
            return (name.w, None);
        }
        let width = text.width(Style::Value, spec.suffix);
        if width > name.w {
            return (name.w, None);
        }
        ((name.w - width - look.gap / 2).max(0), Some(width))
    }

    /// The room of the name of the row at `rect`: where the field of a rename goes.
    pub(crate) fn name_rect(look: &Look, rect: Rect, spec: &TreeSpec<'_>) -> Rect {
        Self::parts(look, rect, (spec, None)).name
    }

    /// Takes `event` for the row at `rect` showing `spec`, with the button of `action` at its end
    /// if given (gives [`RowIntent::Action`] when it is pressed).
    pub(crate) fn event_with(
        &mut self,
        event: Event<'_>,
        look: &Look,
        rect: Rect,
        (spec, action): (&TreeSpec<'_>, Option<Icon>),
    ) -> RowIntent {
        let parts = Self::parts(look, rect, (spec, action));
        if let Some(button) = parts.action
            && event.is_pointer()
            && self.action.event(event, button) == Intent::Pressed
        {
            return RowIntent::Action;
        }
        if let (Some(eye), Some(shown)) = (parts.eye, spec.shown)
            && event.is_pointer()
            && self.eye.event(event, eye) == Intent::Pressed
        {
            return RowIntent::Show(!shown);
        }
        if let (Some(open), Event::Down(point, _)) = (spec.branch, event)
            && parts.chevron.contains(point)
        {
            return RowIntent::Fold(!open);
        }
        match event {
            Event::Down(point, mods)
                if rect.contains(point)
                    && !(spec.branch.is_some() && parts.chevron.contains(point))
                    && !parts.eye.is_some_and(|eye| eye.contains(point))
                    && !parts.action.is_some_and(|button| button.contains(point)) =>
            {
                RowIntent::Choose {
                    extend: mods.shift,
                    add: mods.command,
                }
            }
            Event::Key(Key::Enter, _) => RowIntent::Open,
            Event::Key(Key::Right, _) if spec.branch == Some(false) => RowIntent::Fold(true),
            Event::Key(Key::Left, _) if spec.branch == Some(true) => RowIntent::Fold(false),
            _ => RowIntent::None,
        }
    }

    /// Draws the row at `rect` showing `spec`; its name is `rename`, the one field of text, while
    /// it is renamed.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        spec: &TreeSpec<'_>,
        rename: Option<&mut TextField>,
    ) {
        self.draw_with(canvas, (text, look), rect, (spec, None), rename);
    }

    /// Draws the row at `rect` showing `spec`, with the button of `action` at its end if given
    /// (always there, muted, raised under the pointer); its name is `rename` while it is renamed.
    pub(crate) fn draw_with(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (spec, action): (&TreeSpec<'_>, Option<Icon>),
        rename: Option<&mut TextField>,
    ) {
        let parts = Self::parts(look, rect, (spec, action));
        if spec.chosen {
            let clear = look.row_clear.min(rect.h / 2);
            let ground = Rect::new(rect.x, rect.y + clear, rect.w, rect.h - 2 * clear);
            paint::chosen(canvas, look, ground, look.radius_small);
        }
        let hidden = spec.shown == Some(false);
        let ink = if hidden { look.muted } else { look.text };
        if let Some(open) = spec.branch {
            let side = look.glyph_small;
            let chevron = if open {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight
            };
            text.icon(
                canvas,
                chevron,
                parts.chevron.x,
                rect.y + (rect.h - side) / 2,
                side,
                look.text,
            );
        }
        if let Some((icon, tint)) = spec.icon {
            let tint = if hidden {
                look.muted
            } else {
                tint.unwrap_or(look.muted)
            };
            text.icon(
                canvas,
                icon,
                parts.glyph.x,
                parts.glyph.y,
                parts.glyph.w,
                tint,
            );
        }
        let (room, suffix) = Self::name_room(text, look, parts.name, spec);
        let named = match rename {
            Some(field) => {
                let room = Rect::new(
                    parts.name.x,
                    rect.y + look.edge,
                    room,
                    rect.h - 2 * look.edge,
                );
                field.draw(canvas, text, look, room, "");
                // Renamed, the name alone: no suffix after the field.
                None
            }
            None => {
                let top = text.centred(Style::Row, rect.y, rect.h);
                let end = text.draw_within(
                    canvas,
                    (parts.name.x, top),
                    Style::Row,
                    ink,
                    spec.name,
                    room,
                    Cut::End,
                );
                if hidden {
                    // A row hidden is struck through, across its name, at the middle of its line.
                    let middle = top + text.line_height(Style::Row) / 2;
                    canvas.fill(parts.name.x, middle, end - parts.name.x, look.edge, ink);
                }
                Some(end)
            }
        };
        // The suffix right after the name, quiet unless the row is chosen.
        if let (Some(named), Some(_)) = (named, suffix) {
            let top = text.centred(Style::Value, rect.y, rect.h);
            let quiet = if spec.chosen { look.text } else { look.muted };
            text.draw(
                canvas,
                (named + look.gap / 2, top),
                Style::Value,
                quiet,
                spec.suffix,
            );
        }
        if let (Some(eye), Some(shown)) = (parts.eye, spec.shown) {
            let icon = if shown { Icon::Eye } else { Icon::EyeOff };
            ToolButton::draw_kept(
                canvas,
                (text, look),
                (ToolHost::Row, icon),
                (eye.x, eye.y),
                &self.eye,
                (false, false, None),
            );
        }
        if let (Some(button), Some(icon)) = (parts.action, action) {
            ToolButton::draw_kept(
                canvas,
                (text, look),
                (ToolHost::Row, icon),
                (button.x, button.y),
                &self.action,
                (false, false, None),
            );
        }
    }
}
