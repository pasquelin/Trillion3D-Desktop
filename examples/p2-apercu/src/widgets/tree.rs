//! A row of a tree or a list: from its start, its indent (12 points a level), a chevron 12 points
//! wide for a branch (down open, right folded) in the ink of the name, its glyph (14, tinted by its
//! kind), its name (12, cut with an ellipsis; renamed in place by the one field of text) and the
//! glyph 8 points apart, a suffix in monospace muted right after the name, and the eye that shows
//! or hides it at the end. The row chosen is on the soft accent, small corners, a point clear of
//! the rows above and under; a row takes no ground under the pointer; a row hidden is muted.
//!
//! A press on the chevron folds or unfolds at once; on the eye, shows or hides; elsewhere, chooses the row
//! (Shift extends, Command adds). The key that renames asks to rename it; Enter opens it.
//!
//! The tree ([`ScrolledTree`]) holds those rows in a view that scrolls: the caller gives its rows one
//! by one (the branches open laid flat, [`Branches`]), and only the rows in view are read and
//! drawn, so twenty thousand rows cost what twenty do. The arrows walk the rows (Right enters an
//! open branch, Left goes back to the parent), Home and End reach the ends, the view follows the
//! row walked to; Delete, Command A and Command D ask to remove, choose all and duplicate.

use super::scroll::{Rows, Scroller};
use super::{
    ButtonState, Event, Intent, Key, Look, Mods, Rect, TextField, ToolButton, ToolHost, paint,
};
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
    /// It is to be renamed: the caller starts the field of its name.
    Rename,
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

    /// Whether the name of the row at `rect` showing `spec` is cut to fit: its whole name is then
    /// for a tooltip.
    pub(crate) fn name_cut(text: &Text, look: &Look, rect: Rect, spec: &TreeSpec<'_>) -> bool {
        let name = Self::parts(look, rect, (spec, None)).name;
        let (room, _) = Self::name_room(text, look, name, spec);
        text.width(Style::Row, spec.name) > room
    }

    /// The room of the name of the row at `rect`: where the field of a rename goes.
    pub(crate) fn name_rect(look: &Look, rect: Rect, spec: &TreeSpec<'_>) -> Rect {
        Self::parts(look, rect, (spec, None)).name
    }

    /// Takes `event` for the row at `rect` showing `spec`.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        look: &Look,
        rect: Rect,
        spec: &TreeSpec<'_>,
    ) -> RowIntent {
        self.event_with(event, look, rect, (spec, None))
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

/// The rows of a tree, its open branches laid flat, read one by one: no list is built for them.
pub(crate) trait Branches {
    /// The count of rows shown (those under a folded branch are not).
    fn count(&self) -> usize;
    /// What the row at `index` shows.
    fn row(&self, index: usize) -> TreeSpec<'_>;
    /// The row of the branch the row at `index` lies in, if any. By default the rows above it are
    /// read up to the first one less deep: a source that knows its parents says it at once, and
    /// Left from the last of a hundred thousand children then reads one row, not all of them.
    fn parent(&self, index: usize) -> Option<usize> {
        let depth = self.row(index).depth;
        (0..index).rev().find(|at| self.row(*at).depth < depth)
    }
}

/// What a tree means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TreeIntent {
    /// Nothing to do (the view may have scrolled).
    None,
    /// What the row at the index means.
    Row(usize, RowIntent),
    /// The menu of the row at the index is asked, or of the tree under its rows, at the point
    /// pressed (in the pixels of the window): the caller asks the system for it there.
    Menu(Option<usize>, (i64, i64)),
    /// The rows chosen are to be removed.
    Remove,
    /// Every row is to be chosen.
    ChooseAll,
    /// The rows chosen are to be duplicated.
    Duplicate,
}

/// The state of a tree, kept by the caller with its rows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ScrolledTree {
    /// Its place and its bar.
    scroll: Scroller,
    /// The row the pointer plays on, and its state.
    under: Option<(usize, TreeRow)>,
    /// Whether the main button went down on a row and is not up yet: that row keeps the pointer.
    pressed: bool,
    /// The row the keys walk from: the one chosen last.
    lead: Option<usize>,
}

impl ScrolledTree {
    /// What the pointer looks like over it: the hand, every row being chosen by a click.
    pub(crate) fn cursor(&self) -> super::Cursor {
        super::Cursor::hand(false)
    }

    /// The rows of `branches` in the view at `rect`, the room of the bar kept at their end.
    fn rows<B: Branches + ?Sized>(&self, look: &Look, rect: Rect, branches: &B) -> Rows {
        let rows = Rows {
            view: Rect::new(rect.x, rect.y, (rect.w - look.scroll_room).max(0), rect.h),
            pitch: look.control,
            count: branches.count(),
            offset: self.scroll.offset,
        };
        Rows {
            offset: rows.within(),
            ..rows
        }
    }

    /// The row the keys walk from: the one chosen last.
    pub(crate) fn lead(&self) -> Option<usize> {
        self.lead
    }

    /// The row under the pointer in the tree at `rect` showing `branches`, if its name is cut to
    /// fit: the caller shows its whole name in a tooltip.
    pub(crate) fn cut_under<B: Branches + ?Sized>(
        &self,
        (text, look): (&Text, &Look),
        rect: Rect,
        branches: &B,
    ) -> Option<usize> {
        let rows = self.rows(look, rect, branches);
        let (index, _) = self.under.filter(|(index, _)| *index < rows.count)?;
        TreeRow::name_cut(text, look, rows.place(index), &branches.row(index)).then_some(index)
    }

    /// The row the key `key` walks to from `from`, of `branches`.
    fn walk<B: Branches + ?Sized>(branches: &B, from: Option<usize>, key: Key) -> Option<usize> {
        let last = branches.count().checked_sub(1)?;
        let from = from.map(|from| from.min(last));
        match (key, from) {
            (Key::Home, _) | (Key::Down, None) => Some(0),
            (Key::End, _) | (Key::Up, None) => Some(last),
            (Key::Down, Some(from)) => Some((from + 1).min(last)),
            (Key::Up, Some(from)) => Some(from.saturating_sub(1)),
            (Key::Right, Some(from)) => {
                let row = branches.row(from);
                let child = (from + 1).min(last);
                (row.branch == Some(true) && branches.row(child).depth > row.depth).then_some(child)
            }
            (Key::Left, Some(from)) => branches.parent(from),
            _ => None,
        }
    }

    /// Takes `event` for the tree at `rect` showing `branches`.
    pub(crate) fn event<B: Branches + ?Sized>(
        &mut self,
        event: Event<'_>,
        look: &Look,
        rect: Rect,
        branches: &B,
    ) -> TreeIntent {
        let rows = self.rows(look, rect, branches);
        if self.scroll.event(event, look, rect, rows.content()) {
            // Scrolled under a pointer that stays: the row under it is another one.
            if let Event::Wheel(point, _) = event
                && !self.pressed
            {
                let rows = Rows {
                    offset: self.scroll.offset,
                    ..rows
                };
                self.under = rows.at(point).map(|index| {
                    let mut row = TreeRow::default();
                    let moved = Event::Move(point, Mods::NONE);
                    row.event(moved, look, rows.place(index), &branches.row(index));
                    (index, row)
                });
            }
            return TreeIntent::None;
        }
        // The bar bounded the place within the same content and height: no need to bound it again.
        let rows = Rows {
            offset: self.scroll.offset,
            ..rows
        };
        if event.is_pointer() {
            return self.point(event, look, rows, branches);
        }
        if event == Event::FocusLost {
            // A press cut by the loss of the focus: no row keeps the pointer, and a release
            // without a new press plays on nothing.
            self.pressed = false;
            self.under = None;
            return TreeIntent::None;
        }
        self.lead = self.lead.filter(|at| *at < rows.count);
        let Event::Key(key, mods) = event else {
            return TreeIntent::None;
        };
        match key {
            Key::Delete | Key::Backspace => return TreeIntent::Remove,
            Key::Letter('a') if mods.command => return TreeIntent::ChooseAll,
            Key::Letter('d') if mods.command => return TreeIntent::Duplicate,
            _ => {}
        }
        if let Some(lead) = self.lead {
            let mut row = TreeRow::default();
            let spec = branches.row(lead);
            let intent = row.event(event, look, rows.place(lead), &spec);
            if intent != RowIntent::None {
                return TreeIntent::Row(lead, intent);
            }
        }
        let Some(to) = Self::walk(branches, self.lead, key) else {
            return TreeIntent::None;
        };
        self.lead = Some(to);
        self.scroll.offset = rows.reveal(to);
        TreeIntent::Row(
            to,
            RowIntent::Choose {
                extend: mods.shift,
                add: false,
            },
        )
    }

    /// Takes the pointer `event` over `rows` of `branches`: the row it went down on keeps it
    /// until it goes up.
    fn point<B: Branches + ?Sized>(
        &mut self,
        event: Event<'_>,
        look: &Look,
        rows: Rows,
        branches: &B,
    ) -> TreeIntent {
        let (Event::Down(point, _)
        | Event::Move(point, _)
        | Event::Up(point, _)
        | Event::Secondary(point, _)
        | Event::Wheel(point, _)) = event
        else {
            return TreeIntent::None;
        };
        let at = rows.at(point);
        match event {
            Event::Secondary(..) => {
                return if rows.view.contains(point) {
                    TreeIntent::Menu(at, (point.0 as i64, point.1 as i64))
                } else {
                    TreeIntent::None
                };
            }
            Event::Down(..) => self.under = at.map(|index| (index, TreeRow::default())),
            Event::Move(..) if !self.pressed && self.under.map(|(index, _)| index) != at => {
                self.under = at.map(|index| (index, TreeRow::default()));
            }
            _ => {}
        }
        match event {
            Event::Down(..) => self.pressed = at.is_some(),
            Event::Up(..) => self.pressed = false,
            _ => {}
        }
        let Some((index, mut row)) = self.under.filter(|(index, _)| *index < rows.count) else {
            return TreeIntent::None;
        };
        let intent = row.event(event, look, rows.place(index), &branches.row(index));
        self.under = Some((index, row));
        if let RowIntent::Choose { .. } = intent {
            self.lead = Some(index);
        }
        match intent {
            RowIntent::None => TreeIntent::None,
            intent => TreeIntent::Row(index, intent),
        }
    }

    /// Draws the tree at `rect` showing `branches`: only the rows in view, then its bar; the row
    /// `renamed`, if any, shows the one field of text.
    pub(crate) fn draw<B: Branches + ?Sized>(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        branches: &B,
        mut renamed: Option<(usize, &mut TextField)>,
    ) {
        let rows = self.rows(look, rect, branches);
        let rest = TreeRow::default();
        let before = paint::clip(canvas, rect);
        for index in rows.seen() {
            let state = match &self.under {
                Some((at, row)) if *at == index => row,
                _ => &rest,
            };
            let field = match renamed.as_mut() {
                Some((at, field)) if *at == index => Some(&mut **field),
                _ => None,
            };
            let spec = branches.row(index);
            state.draw(canvas, (text, look), rows.place(index), &spec, field);
        }
        canvas.restore(before);
        self.scroll.draw(canvas, look, rect, rows.content());
    }
}
