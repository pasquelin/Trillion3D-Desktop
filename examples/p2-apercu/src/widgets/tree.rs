//! A row of a tree or a list: from its start, its indent (12 points a level), a chevron 12 points
//! wide for a branch (down open, right folded), its glyph (14, tinted by its kind), its name (12,
//! cut with an ellipsis; renamed in place by the one field of text), a suffix in monospace muted,
//! and the eye that shows or hides it at the end. The row chosen is on the soft accent, small
//! corners; a row takes no ground under the pointer; a row hidden is muted.
//!
//! A press on the chevron folds or unfolds; on the eye, shows or hides; elsewhere, chooses the row
//! (Shift extends, Command adds). The key that renames asks to rename it; Enter opens it.

use super::pointer::Pointer;
use super::{ButtonState, Event, Intent, Key, Look, Rect, TextField, ToolButton, ToolHost, paint};
use crate::canvas::{Canvas, Pixel};
use crate::icons::{self, Icon};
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
    /// It is to be renamed: the caller starts the field of its name.
    Rename,
    /// It is to be opened.
    Open,
}

/// The state of a row, kept by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TreeRow {
    /// The pointer over the chevron.
    chevron: Pointer,
    /// The eye.
    eye: ButtonState,
}

/// Where the parts of a row lie.
#[derive(Clone, Copy, Debug)]
struct Parts {
    chevron: Rect,
    glyph: Rect,
    name: Rect,
    eye: Option<Rect>,
}

impl TreeRow {
    /// The parts of the row at `rect` showing `spec`.
    fn parts(look: &Look, rect: Rect, spec: &TreeSpec<'_>) -> Parts {
        let depth = i64::try_from(spec.depth).unwrap_or(0);
        let start = rect.x + look.tab_padding + depth * look.indent;
        let chevron = Rect::new(start, rect.y, look.glyph_small, rect.h);
        let glyph = Rect::new(
            chevron.right() + look.gap / 2,
            rect.y + (rect.h - look.glyph_row) / 2,
            look.glyph_row,
            look.glyph_row,
        );
        let eye = spec.shown.map(|_| {
            let side = look.control_inline;
            Rect::new(
                rect.right() - look.tab_padding - side,
                rect.y + (rect.h - side) / 2,
                side,
                side,
            )
        });
        let name_x = glyph.right() + look.gap / 2;
        let end = eye.map_or(rect.right() - look.tab_padding, |eye| eye.x - look.gap / 2);
        Parts {
            chevron,
            glyph,
            name: Rect::new(name_x, rect.y, (end - name_x).max(0), rect.h),
            eye,
        }
    }

    /// The room of the name of the row at `rect`: where the field of a rename goes.
    pub(crate) fn name_rect(look: &Look, rect: Rect, spec: &TreeSpec<'_>) -> Rect {
        Self::parts(look, rect, spec).name
    }

    /// Takes `event` for the row at `rect` showing `spec`.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        look: &Look,
        rect: Rect,
        spec: &TreeSpec<'_>,
    ) -> RowIntent {
        let parts = Self::parts(look, rect, spec);
        if let (Some(eye), Some(shown)) = (parts.eye, spec.shown)
            && event.is_pointer()
            && self.eye.event(event, eye) == Intent::Pressed
        {
            return RowIntent::Show(!shown);
        }
        if let Some(open) = spec.branch
            && self.chevron.click(event, parts.chevron)
        {
            return RowIntent::Fold(!open);
        }
        match event {
            Event::Down(point, mods)
                if rect.contains(point)
                    && !parts.chevron.contains(point)
                    && !parts.eye.is_some_and(|eye| eye.contains(point)) =>
            {
                RowIntent::Choose {
                    extend: mods.shift,
                    add: mods.command,
                }
            }
            Event::Key(Key::Rename, _) => RowIntent::Rename,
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
        let parts = Self::parts(look, rect, spec);
        if spec.chosen {
            paint::rounded(
                canvas,
                rect,
                look.radius_small,
                Some(look.accent_soft),
                None,
            );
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
            icons::draw(
                canvas,
                chevron,
                parts.chevron.x,
                rect.y + (rect.h - side) / 2,
                side,
                look.muted,
            );
        }
        if let Some((icon, tint)) = spec.icon {
            let tint = if hidden {
                look.muted
            } else {
                tint.unwrap_or(look.muted)
            };
            icons::draw(
                canvas,
                icon,
                parts.glyph.x,
                parts.glyph.y,
                parts.glyph.w,
                tint,
            );
        }
        let mut name_end = parts.name.right();
        if !spec.suffix.is_empty() {
            let width = text.width(Style::Readout, spec.suffix);
            let top = text.centred(Style::Readout, rect.y, rect.h);
            text.draw(
                canvas,
                (name_end - width, top),
                Style::Readout,
                look.muted,
                spec.suffix,
            );
            name_end -= width + look.gap;
        }
        match rename {
            Some(field) => {
                let room = Rect::new(
                    parts.name.x,
                    rect.y + look.edge,
                    (name_end - parts.name.x).max(0),
                    rect.h - 2 * look.edge,
                );
                field.draw(canvas, text, look, room, "");
            }
            None => {
                let top = text.centred(Style::Row, rect.y, rect.h);
                text.draw_within(
                    canvas,
                    (parts.name.x, top),
                    Style::Row,
                    ink,
                    spec.name,
                    (name_end - parts.name.x).max(0),
                    Cut::End,
                );
            }
        }
        if let (Some(eye), Some(shown)) = (parts.eye, spec.shown) {
            let icon = if shown { Icon::Eye } else { Icon::EyeOff };
            ToolButton::draw(
                canvas,
                look,
                (ToolHost::Row, icon),
                (eye.x, eye.y),
                &self.eye,
                (false, false, None),
            );
        }
    }
}
