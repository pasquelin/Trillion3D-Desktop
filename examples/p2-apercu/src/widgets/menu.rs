//! The floating list, written once for every list that opens: the context menu (a right click),
//! the menu under a button, the submenu, the list of a field that chooses (a select).
//!
//! Lines the height of a control, each with, from its start, a column of ticks, a column of
//! glyphs (each column only in a list where a line uses it), its label, its shortcut at the end,
//! an arrow for a submenu (one level only); titles of groups and rules between them. The line
//! under the pointer or the keys is filled with the accent, its ink in the color on the accent; a
//! line that cannot be played is at 40 % and never lit. A list opened at a point turns to the
//! other side where it would leave the window; a list opened under a field is at least as wide as
//! the field and opens over it when the room below is short. The arrows move, Right opens a
//! submenu and Left closes it, Enter or Space chooses, Escape or Tab closes; a press outside, the
//! wheel or the loss of the focus closes it.

use super::{Event, Intent, Key, Look, Rect, paint};
use crate::canvas::{Canvas, Pixel};
use crate::icons::{self, Icon};
use crate::text::{Cut, Style, Text};

/// A line of a list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MenuItem<'a> {
    /// Its label.
    pub(crate) label: &'a str,
    /// Its shortcut, drawn at its end; empty for none.
    pub(crate) shortcut: &'a str,
    /// Its glyph, and its tint if any.
    pub(crate) icon: Option<(Icon, Option<Pixel>)>,
    /// Its tick, for a line that turns on and off or one of a choice; `None` for none.
    pub(crate) tick: Option<bool>,
    /// Whether it cannot be played.
    pub(crate) disabled: bool,
}

impl<'a> MenuItem<'a> {
    /// A line of `label`, playable, with nothing else.
    pub(crate) const fn new(label: &'a str) -> Self {
        Self {
            label,
            shortcut: "",
            icon: None,
            tick: None,
            disabled: false,
        }
    }
}

/// What a list holds, line after line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum MenuEntry<'a> {
    /// A line that plays.
    Item(MenuItem<'a>),
    /// A line that opens a submenu.
    Submenu(MenuItem<'a>, &'a [MenuEntry<'a>]),
    /// The title of a group.
    Heading(&'a str),
    /// A rule between two groups.
    Separator,
}

impl MenuEntry<'_> {
    /// Whether it can be lit.
    fn playable(&self) -> bool {
        match self {
            Self::Item(item) | Self::Submenu(item, _) => !item.disabled,
            Self::Heading(_) | Self::Separator => false,
        }
    }

    /// Whether choosing it plays it (not a submenu, not a title).
    fn chooses(&self) -> bool {
        matches!(self, Self::Item(item) if !item.disabled)
    }
}

/// The lines of a list, read one by one: a slice of entries, or the choices of a select, with no
/// list built for them.
pub(crate) trait Lines {
    /// The count of lines.
    fn count(&self) -> usize;
    /// The line at `index`.
    fn entry(&self, index: usize) -> MenuEntry<'_>;
}

impl Lines for [MenuEntry<'_>] {
    fn count(&self) -> usize {
        self.len()
    }

    fn entry(&self, index: usize) -> MenuEntry<'_> {
        self[index]
    }
}

impl<const N: usize> Lines for [MenuEntry<'_>; N] {
    fn count(&self) -> usize {
        N
    }

    fn entry(&self, index: usize) -> MenuEntry<'_> {
        self[index]
    }
}

/// The choices of a select: its options, the one chosen ticked.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Choices<'a> {
    /// The options.
    pub(crate) options: &'a [&'a str],
    /// The option chosen.
    pub(crate) chosen: usize,
}

impl Lines for Choices<'_> {
    fn count(&self) -> usize {
        self.options.len()
    }

    fn entry(&self, index: usize) -> MenuEntry<'_> {
        MenuEntry::Item(MenuItem {
            tick: Some(index == self.chosen),
            ..MenuItem::new(self.options[index])
        })
    }
}

/// Where a list opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Anchor {
    /// At a point (a right click): it turns to the other side of the point near an edge.
    Point(i64, i64),
    /// Under a field (a select): at least as wide, over it when the room below is short.
    Under(Rect),
}

/// The state of a list, kept by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Menu {
    /// Where it opens, if it is open.
    anchor: Option<Anchor>,
    /// The line lit.
    lit: Option<usize>,
    /// The submenu open (the index of its line) and its line lit.
    sub: Option<(usize, Option<usize>)>,
    /// Whether the keys are in the submenu.
    in_sub: bool,
}

/// The height of an entry: a control, or a rule and its margins.
fn entry_height(look: &Look, entry: &MenuEntry<'_>) -> i64 {
    match entry {
        MenuEntry::Separator => 2 * look.menu_padding + look.edge,
        _ => look.control,
    }
}

/// The columns a list shows: of ticks, of glyphs, of arrows.
#[derive(Clone, Copy, Debug)]
struct Columns {
    ticks: bool,
    glyphs: bool,
    arrows: bool,
}

/// The columns the lines of `lines` use.
fn columns<L: Lines + ?Sized>(lines: &L) -> Columns {
    let mut columns = Columns {
        ticks: false,
        glyphs: false,
        arrows: false,
    };
    for index in 0..lines.count() {
        let entry = lines.entry(index);
        if let MenuEntry::Item(item) | MenuEntry::Submenu(item, _) = entry {
            columns.ticks |= item.tick.is_some();
            columns.glyphs |= item.icon.is_some();
            columns.arrows |= matches!(entry, MenuEntry::Submenu(..));
        }
    }
    columns
}

/// The rectangle of a list of `lines` opening at `anchor`, within `bounds`.
fn list_rect<L: Lines + ?Sized>(
    text: &Text,
    look: &Look,
    lines: &L,
    anchor: Anchor,
    bounds: Rect,
) -> Rect {
    let columns = columns(lines);
    let style = look.menu_style;
    let mut widest = 0;
    let mut height = 2 * look.menu_padding;
    for index in 0..lines.count() {
        let entry = lines.entry(index);
        let width = match entry {
            MenuEntry::Item(item) | MenuEntry::Submenu(item, _) => {
                let shortcut = if item.shortcut.is_empty() {
                    0
                } else {
                    look.gap * 2 + text.width(style, item.shortcut)
                };
                text.width(style, item.label) + shortcut
            }
            MenuEntry::Heading(title) => text.width(Style::Group, title),
            MenuEntry::Separator => 0,
        };
        widest = widest.max(width);
        let gap = if index > 0 { look.menu_gap } else { 0 };
        height += entry_height(look, &entry) + gap;
    }
    let column = look.glyph_row + look.gap;
    let shown = i64::from(columns.ticks) + i64::from(columns.glyphs) + i64::from(columns.arrows);
    let natural = widest + shown * column + 2 * look.field_padding + 2 * look.menu_padding;
    let (x, y, width) = match anchor {
        Anchor::Point(x, y) => {
            let width = natural.max(look.menu_min_width);
            let x = if x + width > bounds.right() {
                x - width
            } else {
                x
            };
            let y = if y + height > bounds.bottom() {
                y - height
            } else {
                y
            };
            (x, y, width)
        }
        Anchor::Under(field) => {
            let below = field.bottom() + look.menu_gap;
            let above = field.y - look.menu_gap - height;
            let y = if below + height > bounds.bottom() && above >= bounds.y {
                above
            } else {
                below
            };
            (field.x, y, natural.max(field.w))
        }
    };
    Rect::new(
        x.clamp(bounds.x, (bounds.right() - width).max(bounds.x)),
        y.clamp(bounds.y, (bounds.bottom() - height).max(bounds.y)),
        width,
        height,
    )
}

/// The entries of a list of `lines` at `menu` from the top, each with its index and its
/// rectangle: each entry read once.
fn rows<'l, L: Lines + ?Sized>(
    look: &Look,
    lines: &'l L,
    menu: Rect,
) -> impl Iterator<Item = (usize, MenuEntry<'l>, Rect)> {
    let (x, w) = (menu.x + look.menu_padding, menu.w - 2 * look.menu_padding);
    let gap = look.menu_gap;
    let mut y = menu.y + look.menu_padding;
    (0..lines.count()).map(move |index| {
        let entry = lines.entry(index);
        let height = entry_height(look, &entry);
        let row = Rect::new(x, y, w, height);
        y += height + gap;
        (index, entry, row)
    })
}

/// The entry of a list of `lines` at `menu` under `point`, and its index.
fn entry_at<'l, L: Lines + ?Sized>(
    look: &Look,
    lines: &'l L,
    menu: Rect,
    point: (f32, f32),
) -> Option<(usize, MenuEntry<'l>)> {
    if !menu.contains(point) {
        return None;
    }
    rows(look, lines, menu)
        .find(|(.., row)| row.contains(point))
        .map(|(index, entry, _)| (index, entry))
}

/// The next playable entry of `lines` after `from` (before it when not `down`), turning round.
fn step<L: Lines + ?Sized>(lines: &L, from: Option<usize>, down: bool) -> Option<usize> {
    let count = lines.count();
    if count == 0 {
        return None;
    }
    let start = from.unwrap_or(if down { count - 1 } else { 0 });
    (1..=count)
        .map(|offset| {
            if down {
                (start + offset) % count
            } else {
                (start + count - offset % count) % count
            }
        })
        .find(|index| lines.entry(*index).playable())
}

impl Menu {
    /// Opens the list at `x`, `y` (the pointer of a right click, or the corner under a button).
    pub(crate) fn open(&mut self, at: (i64, i64)) {
        *self = Self {
            anchor: Some(Anchor::Point(at.0, at.1)),
            ..Self::default()
        };
    }

    /// Opens the list under the field at `field`, the line `lit` lit (the choice of a select).
    pub(crate) fn open_under(&mut self, field: Rect, lit: Option<usize>) {
        *self = Self {
            anchor: Some(Anchor::Under(field)),
            lit,
            ..Self::default()
        };
    }

    /// Whether it is open.
    pub(crate) fn is_open(&self) -> bool {
        self.anchor.is_some()
    }

    /// The rectangle of the list of `lines`, if it is open.
    pub(crate) fn rect<L: Lines + ?Sized>(
        &self,
        text: &Text,
        look: &Look,
        lines: &L,
        bounds: Rect,
    ) -> Option<Rect> {
        self.anchor
            .map(|anchor| list_rect(text, look, lines, anchor, bounds))
    }

    /// The rectangle and the entries of the submenu of the line `line` of a list of `lines` at
    /// `menu`: at its right, or at its left when there is no room on its right.
    fn sub_rect<'e, L: Lines + ?Sized>(
        text: &Text,
        look: &Look,
        (lines, line): (&'e L, usize),
        menu: Rect,
        bounds: Rect,
    ) -> Option<(Rect, &'e [MenuEntry<'e>])> {
        let (_, MenuEntry::Submenu(_, items), row) = rows(look, lines, menu).nth(line)? else {
            return None;
        };
        let at = Anchor::Point(menu.right(), row.y - look.menu_padding);
        let rect = list_rect(text, look, items, at, bounds);
        let rect = if rect.x < menu.right() {
            Rect::new(menu.x - rect.w, rect.y, rect.w, rect.h)
        } else {
            rect
        };
        Some((rect, items))
    }

    /// Takes `event` for the list of `lines`, within `bounds`; gives [`Intent::Chosen`] (a line
    /// of the list), [`Intent::ChosenIn`] (a line of a submenu) or [`Intent::Closed`].
    pub(crate) fn event<L: Lines + ?Sized>(
        &mut self,
        event: Event<'_>,
        text: &Text,
        look: &Look,
        lines: &L,
        bounds: Rect,
    ) -> Intent {
        let Some(menu) = self.rect(text, look, lines, bounds) else {
            return Intent::None;
        };
        let sub = self.sub.and_then(|(line, lit)| {
            let (rect, items) = Self::sub_rect(text, look, (lines, line), menu, bounds)?;
            Some((line, lit, rect, items))
        });
        match event {
            Event::Move(point, _) => {
                if let Some((line, _, rect, items)) = sub
                    && rect.contains(point)
                {
                    let lit = entry_at(look, items, rect, point)
                        .filter(|(_, entry)| entry.playable())
                        .map(|(index, _)| index);
                    self.sub = Some((line, lit));
                    self.in_sub = true;
                    return Intent::None;
                }
                if let Some((lit, entry)) =
                    entry_at(look, lines, menu, point).filter(|(_, entry)| entry.playable())
                {
                    self.lit = Some(lit);
                    self.in_sub = false;
                    self.sub = matches!(entry, MenuEntry::Submenu(..)).then_some((lit, None));
                }
                Intent::None
            }
            Event::Down(point, _) | Event::Secondary(point, _) => {
                let in_sub = sub.is_some_and(|(_, _, rect, _)| rect.contains(point));
                if menu.contains(point) || in_sub {
                    Intent::None
                } else {
                    self.close()
                }
            }
            Event::Up(point, _) => {
                if let Some((line, _, rect, items)) = sub
                    && rect.contains(point)
                {
                    return match entry_at(look, items, rect, point) {
                        Some((index, entry)) if entry.chooses() => {
                            self.close();
                            Intent::ChosenIn(line, index)
                        }
                        _ => Intent::None,
                    };
                }
                match entry_at(look, lines, menu, point) {
                    Some((index, entry)) if entry.chooses() => {
                        self.close();
                        Intent::Chosen(index)
                    }
                    _ => Intent::None,
                }
            }
            Event::Key(key, _) => {
                let sub = sub.map(|(line, lit, _, items)| (line, lit, items));
                self.key(key, lines, sub)
            }
            Event::FocusLost | Event::Wheel(..) => self.close(),
            _ => Intent::None,
        }
    }

    /// Takes `event` for the open list of `lines` under the control at `field` (a select, a
    /// button with a menu), within `bounds`: a press on the control closes the list; the list
    /// takes the rest.
    pub(crate) fn event_under<L: Lines + ?Sized>(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        field: Rect,
        lines: &L,
        bounds: Rect,
    ) -> Intent {
        if let Event::Down(point, _) = event
            && field.contains(point)
        {
            return self.close();
        }
        self.event(event, text, look, lines, bounds)
    }

    /// Takes `key`; `sub` is the submenu open, its line lit and its entries.
    fn key<L: Lines + ?Sized>(
        &mut self,
        key: Key,
        lines: &L,
        sub: Option<(usize, Option<usize>, &[MenuEntry<'_>])>,
    ) -> Intent {
        if self.in_sub
            && let Some((line, lit, items)) = sub
        {
            return match key {
                Key::Up | Key::Down => {
                    self.sub = Some((line, step(items, lit, key == Key::Down)));
                    Intent::None
                }
                Key::Left | Key::Escape => {
                    self.in_sub = false;
                    self.sub = None;
                    Intent::None
                }
                Key::Enter | Key::Space => match lit {
                    Some(index) if items[index].chooses() => {
                        self.close();
                        Intent::ChosenIn(line, index)
                    }
                    _ => Intent::None,
                },
                _ => Intent::None,
            };
        }
        match key {
            Key::Up | Key::Down => {
                self.lit = step(lines, self.lit, key == Key::Down);
                self.sub = None;
                Intent::None
            }
            Key::Right | Key::Enter | Key::Space => {
                let Some(line) = self.lit.filter(|line| *line < lines.count()) else {
                    return Intent::None;
                };
                match lines.entry(line) {
                    MenuEntry::Submenu(_, items) => {
                        self.sub = Some((line, step(items, None, true)));
                        self.in_sub = true;
                        Intent::None
                    }
                    entry if entry.chooses() && key != Key::Right => {
                        self.close();
                        Intent::Chosen(line)
                    }
                    _ => Intent::None,
                }
            }
            Key::Escape | Key::Tab => self.close(),
            _ => Intent::None,
        }
    }

    /// Closes the list, giving [`Intent::Closed`] if it was open.
    pub(crate) fn close(&mut self) -> Intent {
        let was = self.anchor.is_some();
        *self = Self::default();
        if was { Intent::Closed } else { Intent::None }
    }

    /// Draws the list of `lines`, within `bounds`, when it is open: last, over everything.
    pub(crate) fn draw<L: Lines + ?Sized>(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        lines: &L,
        bounds: Rect,
    ) {
        let Some(menu) = self.rect(text, look, lines, bounds) else {
            return;
        };
        draw_list(canvas, text, look, lines, menu, self.lit);
        if let Some((line, lit)) = self.sub
            && let Some((rect, items)) = Self::sub_rect(text, look, (lines, line), menu, bounds)
        {
            draw_list(canvas, text, look, items, rect, lit);
        }
    }
}

/// Draws the list of `lines` at `menu`, the line `lit` in the accent.
fn draw_list<L: Lines + ?Sized>(
    canvas: &mut Canvas,
    text: &Text,
    look: &Look,
    lines: &L,
    menu: Rect,
    lit: Option<usize>,
) {
    paint::floating(canvas, look, menu, look.radius_large);
    let columns = columns(lines);
    for (index, entry, row) in rows(look, lines, menu) {
        match entry {
            MenuEntry::Separator => {
                let width = row.w * 4 / 5;
                canvas.fill(
                    row.x + (row.w - width) / 2,
                    row.y + look.menu_padding,
                    width,
                    look.edge,
                    look.border,
                );
            }
            MenuEntry::Heading(title) => {
                let top = text.centred(Style::Group, row.y, row.h);
                text.draw_within(
                    canvas,
                    (row.x + look.field_padding, top),
                    Style::Group,
                    look.muted,
                    title,
                    row.w - 2 * look.field_padding,
                    Cut::End,
                );
            }
            MenuEntry::Item(item) | MenuEntry::Submenu(item, _) => {
                let is_lit = lit == Some(index) && !item.disabled;
                let opens = matches!(entry, MenuEntry::Submenu(..));
                draw_line(canvas, text, look, (row, columns), &item, (is_lit, opens));
            }
        }
    }
}

/// Draws the line `item` at `row` with the `columns` of its list, lit or not, with the arrow of a
/// submenu or not.
fn draw_line(
    canvas: &mut Canvas,
    text: &Text,
    look: &Look,
    (row, columns): (Rect, Columns),
    item: &MenuItem<'_>,
    (is_lit, opens): (bool, bool),
) {
    let style = look.menu_style;
    let column = look.glyph_row + look.gap;
    if is_lit {
        paint::rounded(canvas, row, look.radius_middle, Some(look.accent), None);
    }
    let ink = if is_lit {
        look.accent_content
    } else {
        look.text
    };
    let ink = look.faded(ink, item.disabled);
    let mut x = row.x + look.field_padding;
    let glyph_top = row.y + (row.h - look.glyph_row) / 2;
    if columns.ticks {
        if item.tick == Some(true) {
            let side = look.glyph_small;
            icons::draw(
                canvas,
                Icon::Check,
                x + (look.glyph_row - side) / 2,
                row.y + (row.h - side) / 2,
                side,
                ink,
            );
        }
        x += column;
    }
    if columns.glyphs {
        if let Some((icon, tint)) = item.icon {
            let color = match tint {
                Some(tint) if !is_lit => look.faded(tint, item.disabled),
                _ => ink,
            };
            icons::draw(canvas, icon, x, glyph_top, look.glyph_row, color);
        }
        x += column;
    }
    let mut end = row.right() - look.field_padding;
    if columns.arrows {
        if opens {
            icons::draw(
                canvas,
                Icon::ChevronRight,
                end - look.glyph_row,
                glyph_top,
                look.glyph_row,
                ink,
            );
        }
        end -= column;
    }
    let top = text.centred(style, row.y, row.h);
    if !item.shortcut.is_empty() {
        let width = text.width(style, item.shortcut);
        let shortcut_ink = if is_lit {
            ink
        } else {
            look.faded(look.muted, item.disabled)
        };
        text.draw(
            canvas,
            (end - width, top),
            style,
            shortcut_ink,
            item.shortcut,
        );
        end -= width + look.gap * 2;
    }
    text.draw_within(
        canvas,
        (x, top),
        style,
        ink,
        item.label,
        (end - x).max(0),
        Cut::End,
    );
}
