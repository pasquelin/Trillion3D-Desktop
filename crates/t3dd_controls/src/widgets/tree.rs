//! A row of a tree or a list: from its start, its indent (12 points a level), a chevron 12 points
//! wide for a branch (down open, right folded) in the ink of the name, its glyph (14, tinted by its
//! kind), its name (12, cut with an ellipsis; renamed in place by the one field of text) and the
//! glyph 8 points apart, a suffix in monospace muted right after the name, and the eye that shows
//! or hides it at the end. The row chosen is on the soft accent, small corners, a point clear of
//! the rows above and under; a row takes no ground under the pointer. A row hidden keeps the tint
//! of its glyph, its name muted and struck through, in the color of text when the row is chosen. A
//! row greyed (a group with nothing in it, a step undone) is drawn whole at the opacity of what
//! cannot be played, the pointer not allowed over it, and a press on it chooses nothing; the
//! button at its end still plays.
//!
//! A press on the chevron folds or unfolds at once; on the eye, shows or hides; elsewhere, chooses the row
//! (Shift extends, Command adds), and the second press of a double click there opens it (or, in a
//! tree that renames on a double click, the tree of the scene, asks to rename it). The key that
//! renames asks to rename it; Enter opens it.
//!
//! The tree ([`ScrolledTree`]) holds those rows in a view that scrolls: the caller gives its rows one
//! by one (the branches open laid flat, [`Branches`]), and only the rows in view are read and
//! drawn, so twenty thousand rows cost what twenty do. The arrows walk the rows (Right enters an
//! open branch, Left goes back to the parent), Home and End reach the ends, the view follows the
//! row walked to; Delete, Command A and Command D ask to remove, choose all and duplicate. A tree
//! flat under a head of columns ([`ScrolledTree::draw_columns`]) writes each row's name in the first
//! column and its other cells in the others, quiet unless the row is chosen.

use super::scroll::{Rows, Scroller};
use super::table::{Column, Spans, draw_cell};
use super::{
    ButtonState, Cursor, Event, Intent, Key, Look, Mods, Rect, TextField, ToolButton, ToolHost,
    paint,
};
use crate::canvas::{Canvas, Pixel};
use crate::icons::Icon;
use crate::numbers::HALVES;
use crate::text::{Cut, Style, Text};

/// The columns a flat tree is drawn under, and where they lie.
type HeadOfColumns<'a> = (&'a [Column<'a>], &'a Spans);

/// What the rows are drawn with besides their source: the row renamed and its field, the head of
/// columns, and who is told where each eye lies.
type RowsDrawn<'f, 'c, 'e> = (
    Option<(usize, &'f mut TextField)>,
    Option<HeadOfColumns<'c>>,
    Option<&'e mut dyn FnMut(Rect)>,
);

/// What a row shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TreeSpec<'a> {
    /// Its level, 0 at the root.
    pub depth: usize,
    /// Whether it is a branch, and whether open.
    pub branch: Option<bool>,
    /// Its glyph and its tint, if any.
    pub icon: Option<(Icon, Option<Pixel>)>,
    /// Its name.
    pub name: &'a str,
    /// A short suffix at its end, in monospace (an extension, a count); empty for none.
    pub suffix: &'a str,
    /// Whether it is chosen.
    pub chosen: bool,
    /// Whether it is shown, if it has an eye.
    pub shown: Option<bool>,
    /// Whether it is greyed: nothing in it to choose.
    pub greyed: bool,
}

/// What a row means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowIntent {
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
pub struct TreeRow {
    /// The eye.
    eye: ButtonState,
    /// The button at its end.
    action: ButtonState,
}

/// Where the parts of a row lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowParts {
    /// The chevron that opens or closes a branch (its room, on a leaf).
    pub chevron: Rect,
    /// The glyph.
    pub glyph: Rect,
    /// The room of the name.
    pub name: Rect,
    /// The eye that shows or hides it, if it has one.
    pub eye: Option<Rect>,
    /// The button at its end, if it has one.
    pub action: Option<Rect>,
}

impl TreeRow {
    /// Where the parts of the row at `rect` showing `spec` lie, with a button at its end if
    /// `action`: the button last, the eye before it.
    pub fn parts(
        look: &Look,
        rect: Rect,
        (spec, action): (&TreeSpec<'_>, Option<Icon>),
    ) -> RowParts {
        let action = action.is_some();
        let depth = i64::try_from(spec.depth).unwrap_or(0);
        let start = rect.x + look.row_padding + depth * look.indent;
        let chevron = Rect::new(start, rect.y, look.glyph_small, rect.h);
        let glyph = Rect::new(
            chevron.right() + look.gap / HALVES,
            rect.centred_y(look.glyph_row),
            look.glyph_row,
            look.glyph_row,
        );
        let side = look.control_inline;
        let mut end = rect.right() - look.row_padding;
        let mut button = |shown: bool| {
            shown.then(|| {
                let place = Rect::new(end - side, rect.centred_y(side), side, side);
                end = place.x - look.gap / HALVES;
                place
            })
        };
        let action = button(action);
        let eye = button(spec.shown.is_some());
        // A line of a flat list with neither chevron nor glyph (a step of the history) keeps no
        // room for them: its name starts at its padding, as the web editor's rows of a list.
        let flat = spec.depth == 0 && spec.branch.is_none() && spec.icon.is_none();
        let name_x = if flat {
            start
        } else {
            glyph.right() + look.gap
        };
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
        ((name.w - width - look.gap / HALVES).max(0), Some(width))
    }

    /// The room of the name of the row at `rect` (read by the tests).
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn name_rect(look: &Look, rect: Rect, spec: &TreeSpec<'_>) -> Rect {
        Self::parts(look, rect, (spec, None)).name
    }

    /// Where the field of a rename lies in the row at `rect` showing `spec`, with the button of
    /// `action` at its end if given: over the room of its name, its suffix left out, a line clear
    /// of its top and bottom.
    pub fn rename_rect(
        look: &Look,
        rect: Rect,
        (spec, action): (&TreeSpec<'_>, Option<Icon>),
    ) -> Rect {
        let name = Self::parts(look, rect, (spec, action)).name;
        rect.inset_y(look.edge).span_x(name.x, name.w)
    }

    /// Takes `event` for the row at `rect` showing `spec`.
    pub fn event(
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
    pub fn event_with(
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
                    && !spec.greyed
                    && !(spec.branch.is_some() && parts.chevron.contains(point))
                    && !parts.eye.is_some_and(|eye| eye.contains(point))
                    && !parts.action.is_some_and(|button| button.contains(point)) =>
            {
                if mods.double {
                    // The second press of a double click opens it, as Enter does.
                    RowIntent::Open
                } else {
                    RowIntent::Choose {
                        extend: mods.shift,
                        add: mods.command,
                    }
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
    /// it is renamed (the tree draws its rows with [`Self::draw_with`]: read by the tests).
    #[cfg(test)]
    pub fn draw(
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
    /// Where its parts lie, laid once for the drawing.
    pub fn draw_with(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (spec, action): (&TreeSpec<'_>, Option<Icon>),
        rename: Option<&mut TextField>,
    ) -> RowParts {
        let parts = Self::parts(look, rect, (spec, action));
        if spec.chosen {
            paint::chosen_line(canvas, look, rect);
        }
        // A row greyed is drawn whole at the opacity of what cannot be played.
        let fade = |color| look.faded(color, spec.greyed);
        // A row hidden keeps its glyph; its name is quiet, unless the row is chosen.
        let hidden = spec.shown == Some(false);
        let ink = fade(if hidden && !spec.chosen {
            look.muted
        } else {
            look.text
        });
        if let Some(open) = spec.branch {
            let side = look.glyph_small;
            text.icon(
                canvas,
                Icon::fold(open),
                parts.chevron.x,
                rect.centred_y(side),
                side,
                fade(look.text),
            );
        }
        if let Some((icon, tint)) = spec.icon {
            text.icon(
                canvas,
                icon,
                parts.glyph.x,
                parts.glyph.y,
                parts.glyph.w,
                fade(tint.unwrap_or(look.muted)),
            );
        }
        let (room, suffix) = Self::name_room(text, look, parts.name, spec);
        let named = match rename {
            Some(field) => {
                let room = Self::rename_rect(look, rect, (spec, action));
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
                    let middle = top + text.line_height(Style::Row) / HALVES;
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
                (named + look.gap / HALVES, top),
                Style::Value,
                fade(quiet),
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
        parts
    }
}

/// The rows of a tree, its open branches laid flat, read one by one: no list is built for them.
pub trait Branches {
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
    /// The glyph of the button at the end of the row at `index`, if it has one (the « + » of a
    /// row that adds under it).
    fn action(&self, _index: usize) -> Option<Icon> {
        None
    }
    /// The words of the row at `index` under the column `column` past the first, in a tree drawn
    /// under a head of columns.
    fn cell(&self, _index: usize, _column: usize) -> &str {
        ""
    }
}

/// What a tree means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeIntent {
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
pub struct ScrolledTree {
    /// Its place and its bar.
    scroll: Scroller,
    /// The row the pointer plays on, and its state.
    under: Option<(usize, TreeRow)>,
    /// Whether the main button went down on a row and is not up yet: that row keeps the pointer.
    pressed: bool,
    /// The row the keys walk from: the one chosen last.
    lead: Option<usize>,
    /// Whether a double click on a row asks to rename it rather than to open it.
    double_renames: bool,
    /// Whether the eyes of its rows are greyed: they show and hide nothing for now.
    eyes_greyed: bool,
}

impl ScrolledTree {
    /// The same, a double click on a row asking to rename it (the tree of the scene), not to
    /// open it.
    pub const fn renaming_on_double_click(self) -> Self {
        Self {
            double_renames: true,
            ..self
        }
    }

    /// Greys the eyes of its rows (`greyed`), or plays them again: greyed, they show and hide
    /// nothing, and the caller says why.
    pub fn grey_eyes(&mut self, greyed: bool) {
        self.eyes_greyed = greyed;
    }

    /// The state of a row, its eye greyed with the others.
    fn row_state(&self, mut row: TreeRow) -> TreeRow {
        row.eye.disabled = self.eyes_greyed;
        row
    }

    /// What the pointer looks like at `point` over the tree at `rect` showing `branches`: the
    /// hand over a row, every row being chosen by a click, and over the button at its end; not
    /// allowed over a row greyed; the arrow under the rows.
    pub fn cursor_at(
        &self,
        look: &Look,
        rect: Rect,
        (branches, point): (&dyn Branches, (f32, f32)),
    ) -> Cursor {
        let rows = self.rows(look, rect, branches);
        let Some(index) = rows.at(point) else {
            return Cursor::Default;
        };
        let spec = branches.row(index);
        let parts = TreeRow::parts(look, rows.place(index), (&spec, branches.action(index)));
        let on_button = parts.action.is_some_and(|button| button.contains(point));
        Cursor::hand(spec.greyed && !on_button)
    }

    /// The rows of a tree of `count` rows in the view at `rect`, the room of the bar kept at
    /// their end.
    fn rows_of(&self, look: &Look, rect: Rect, count: usize) -> Rows {
        let rows = Rows {
            view: Rect::new(rect.x, rect.y, (rect.w - look.scroll_room).max(0), rect.h),
            pitch: look.control,
            count,
            offset: self.scroll.offset,
        };
        Rows {
            offset: rows.within(),
            ..rows
        }
    }

    /// The rows of `branches` in the view at `rect`, the room of the bar kept at their end.
    fn rows(&self, look: &Look, rect: Rect, branches: &dyn Branches) -> Rows {
        self.rows_of(look, rect, branches.count())
    }

    /// The rows of a tree of `count` rows in view at `rect`, wholly or in part: the only ones its
    /// source has to read before it is drawn or given an event.
    pub fn in_view(&self, look: &Look, rect: Rect, count: usize) -> std::ops::Range<usize> {
        self.rows_of(look, rect, count).seen()
    }

    /// Where the row `index` of a tree of `count` rows at `rect` lies.
    pub fn row_rect(&self, look: &Look, rect: Rect, (count, index): (usize, usize)) -> Rect {
        self.rows_of(look, rect, count).place(index)
    }

    /// The row the keys walk from: the one chosen last (read by the tests).
    #[cfg(test)]
    pub fn lead(&self) -> Option<usize> {
        self.lead
    }

    /// The pixels it is scrolled down.
    pub fn offset(&self) -> i64 {
        self.scroll.offset
    }

    /// The most pixels a tree of `count` rows in the view at `rect` scrolls down: its last row at
    /// the foot of the view, naught when all fit.
    pub fn end(&self, look: &Look, rect: Rect, count: usize) -> i64 {
        let rows = self.rows_of(look, rect, count);
        rows.content().saturating_sub(rows.view.h).max(0)
    }

    /// Whether its bar still shows a moment after a scroll.
    pub fn lingers(&self) -> bool {
        self.scroll.lingers()
    }

    /// Scrolls it down by `offset` pixels from its top (a place asked from outside: a command).
    pub fn scroll_to(&mut self, offset: i64) {
        self.scroll.offset = offset.max(0);
        self.under = None;
    }

    /// The row the key `key` walks to from `from`, of `branches`.
    fn walk(branches: &dyn Branches, from: Option<usize>, key: Key) -> Option<usize> {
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
    pub fn event(
        &mut self,
        event: Event<'_>,
        look: &Look,
        rect: Rect,
        branches: &dyn Branches,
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
                    let spec = branches.row(index);
                    let button = branches.action(index);
                    row.event_with(moved, look, rows.place(index), (&spec, button));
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
            // With Shift too, another shortcut (the same kind, the descendants).
            Key::Letter('a') if mods.command && !mods.shift => return TreeIntent::ChooseAll,
            Key::Letter('d') if mods.command && !mods.shift => return TreeIntent::Duplicate,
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
        let offset = rows.reveal(to);
        if offset != rows.offset {
            // Scrolled under a pointer the keys do not know: no row stays lit under it until it
            // moves again.
            self.under = None;
        }
        self.scroll.offset = offset;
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
    fn point(
        &mut self,
        event: Event<'_>,
        look: &Look,
        rows: Rows,
        branches: &dyn Branches,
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
        let Some((index, row)) = self.under.filter(|(index, _)| *index < rows.count) else {
            return TreeIntent::None;
        };
        let mut row = self.row_state(row);
        let spec = branches.row(index);
        let button = branches.action(index);
        // A double click whose first press chose another row (the border between two rows
        // crossed, the view scrolled between them): this one is only chosen, as by a plain press.
        let event = match event {
            Event::Down(point, mods) if mods.double && self.lead != Some(index) => {
                Event::Down(point, mods.with_double(false))
            }
            other => other,
        };
        let intent = match row.event_with(event, look, rows.place(index), (&spec, button)) {
            RowIntent::Open if self.double_renames && matches!(event, Event::Down(..)) => {
                RowIntent::Rename
            }
            intent => intent,
        };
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
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        branches: &dyn Branches,
        renamed: Option<(usize, &mut TextField)>,
    ) {
        self.draw_rows(canvas, (text, look), rect, branches, (renamed, None, None));
    }

    /// [`Self::draw`], each eye of the rows drawn told to `eye` where it lies within `rect`, as
    /// it is laid for the drawing: where a caller that greys them ([`Self::grey_eyes`]) says why.
    pub fn draw_telling_eyes(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (rect, branches): (Rect, &dyn Branches),
        renamed: Option<(usize, &mut TextField)>,
        eye: &mut dyn FnMut(Rect),
    ) {
        let parts = (renamed, None, Some(eye));
        self.draw_rows(canvas, (text, look), rect, branches, parts);
    }

    /// Draws the tree at `rect` showing `branches` flat under a head of `columns` laid at `spans`
    /// ([`super::ColumnHead::spans`] across the width of its rows, `rect` less the room of its
    /// bar, which the head shares): each row's name in the first column, its chosen ground across
    /// the whole row, its other cells after, quiet unless the row is chosen.
    pub fn draw_columns(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        branches: &dyn Branches,
        (columns, spans): (&[Column<'_>], &Spans),
    ) {
        self.draw_rows(
            canvas,
            (text, look),
            rect,
            branches,
            (None, Some((columns, spans)), None),
        );
    }

    /// Draws the rows in view and the bar, with the field of the row renamed, under columns if
    /// given; each eye drawn told to `eyes`, if given, cut to `rect`.
    fn draw_rows(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        branches: &dyn Branches,
        (mut renamed, columns, mut eyes): RowsDrawn<'_, '_, '_>,
    ) {
        let rows = self.rows(look, rect, branches);
        let before = paint::clip(canvas, rect);
        for index in rows.seen() {
            let state = &self.row_state(match self.under {
                Some((at, row)) if at == index => row,
                _ => TreeRow::default(),
            });
            let field = match renamed.as_mut() {
                Some((at, field)) if *at == index => Some(&mut **field),
                _ => None,
            };
            let spec = branches.row(index);
            let line = rows.place(index);
            let action = branches.action(index);
            let parts = match columns {
                None => state.draw_with(canvas, (text, look), line, (&spec, action), field),
                Some((columns, spans)) => {
                    let row = (line, index, spec.chosen);
                    Self::draw_cells(canvas, (text, look), row, branches, (columns, spans));
                    let (x, width) = spans[0].unwrap_or((line.x, line.w));
                    let name = Rect::new(x, line.y, width, line.h);
                    let spec = TreeSpec {
                        chosen: false,
                        ..spec
                    };
                    state.draw_with(canvas, (text, look), name, (&spec, action), field)
                }
            };
            if let Some(tell) = eyes.as_mut()
                && let Some(eye) = parts.eye.and_then(|eye| eye.cut_to(rect))
            {
                tell(eye);
            }
        }
        canvas.restore(before);
        self.scroll.draw(canvas, look, rect, rows.content());
    }

    /// Draws the ground of the row `index` at `line` if `chosen`, and its cells past the first
    /// column, quiet unless chosen.
    fn draw_cells(
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (line, index, chosen): (Rect, usize, bool),
        branches: &dyn Branches,
        (columns, spans): (&[Column<'_>], &Spans),
    ) {
        if chosen {
            paint::chosen_line(canvas, look, line);
        }
        for (column, (head, span)) in columns.iter().zip(spans).enumerate().skip(1) {
            let Some(span) = span.filter(|(_, width)| *width > 0) else {
                continue;
            };
            draw_cell(
                canvas,
                (text, look),
                (line, span),
                branches.cell(index, column),
                (false, head.numeric, chosen),
            );
        }
    }
}
