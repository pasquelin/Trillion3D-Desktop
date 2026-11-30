//! A menu, opened at the pointer by a right click (a context menu) or under a button: lines the
//! height of a control, each with, from its start, a column of ticks, a column of glyphs (each
//! column only in a menu where a line uses it), its label, its shortcut at the end, an arrow for a
//! submenu (one level only); titles of groups and rules between them. The line under the pointer
//! or the keys is filled with the accent, its ink in the color on the accent; a line that cannot
//! be played is at 40 % and never lit. A menu that would leave the window opens to the other side.
//! The arrows move, Right opens a submenu and Left closes it, Enter chooses, Escape closes; a
//! press outside or the loss of the focus closes it.

use super::{Event, Intent, Key, Look, Rect, paint};
use crate::canvas::{Canvas, Pixel};
use crate::icons::{self, Icon};
use crate::text::{Cut, Style, Text};

/// A line of a menu.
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

/// What a menu holds, line after line.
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
    /// Whether it can be lit and chosen.
    fn playable(&self) -> bool {
        match self {
            Self::Item(item) | Self::Submenu(item, _) => !item.disabled,
            Self::Heading(_) | Self::Separator => false,
        }
    }

    /// Its line, if it has one.
    fn item(&self) -> Option<&MenuItem<'_>> {
        match self {
            Self::Item(item) | Self::Submenu(item, _) => Some(item),
            Self::Heading(_) | Self::Separator => None,
        }
    }
}

/// The state of a menu, kept by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Menu {
    /// Where it opens, if it is open.
    at: Option<(i64, i64)>,
    /// The line lit.
    lit: Option<usize>,
    /// The submenu open (the index of its line) and its line lit.
    sub: Option<(usize, Option<usize>)>,
    /// Whether the keys are in the submenu.
    in_sub: bool,
}

/// The heights of a separator: its margin and its rule.
fn separator_height(look: &Look) -> i64 {
    2 * look.menu_padding + look.edge
}

/// The height of an entry.
fn entry_height(look: &Look, entry: &MenuEntry<'_>) -> i64 {
    match entry {
        MenuEntry::Separator => separator_height(look),
        _ => look.control,
    }
}

/// The columns a menu shows: of ticks, of glyphs, of arrows.
#[derive(Clone, Copy, Debug)]
struct Columns {
    ticks: bool,
    glyphs: bool,
    arrows: bool,
}

/// The columns `entries` use.
fn columns(entries: &[MenuEntry<'_>]) -> Columns {
    let items = || entries.iter().filter_map(MenuEntry::item);
    Columns {
        ticks: items().any(|item| item.tick.is_some()),
        glyphs: items().any(|item| item.icon.is_some()),
        arrows: entries
            .iter()
            .any(|entry| matches!(entry, MenuEntry::Submenu(..))),
    }
}

impl Menu {
    /// Opens the menu at `x`, `y` (the pointer of a right click, or the corner under a button).
    pub(crate) fn open(&mut self, at: (i64, i64)) {
        *self = Self {
            at: Some(at),
            ..Self::default()
        };
    }

    /// Whether it is open.
    pub(crate) fn is_open(&self) -> bool {
        self.at.is_some()
    }

    /// The rectangle of a menu of `entries` opening at `at`, turned to the other side of `at`
    /// where it would leave `bounds`, and kept inside them.
    fn rect(
        text: &Text,
        look: &Look,
        entries: &[MenuEntry<'_>],
        at: (i64, i64),
        bounds: Rect,
    ) -> Rect {
        let columns = columns(entries);
        let style = look.menu_style;
        let mut widest = 0;
        for entry in entries {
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
        }
        let column = look.glyph_row + look.gap;
        let extra = i64::from(columns.ticks) * column
            + i64::from(columns.glyphs) * column
            + i64::from(columns.arrows) * column;
        let width = (widest + extra + 2 * look.field_padding + 2 * look.menu_padding)
            .max(look.menu_min_width);
        let height = 2 * look.menu_padding
            + entries
                .iter()
                .map(|entry| entry_height(look, entry))
                .sum::<i64>()
            + (i64::try_from(entries.len()).unwrap_or(0) - 1).max(0) * look.menu_gap;
        let x = if at.0 + width > bounds.right() {
            at.0 - width
        } else {
            at.0
        };
        let y = if at.1 + height > bounds.bottom() {
            at.1 - height
        } else {
            at.1
        };
        Rect::new(
            x.clamp(bounds.x, (bounds.right() - width).max(bounds.x)),
            y.clamp(bounds.y, (bounds.bottom() - height).max(bounds.y)),
            width,
            height,
        )
    }

    /// The rectangle of each entry of a menu at `menu`, one after the other.
    fn rows<'e>(
        look: &'e Look,
        entries: &'e [MenuEntry<'e>],
        menu: Rect,
    ) -> impl Iterator<Item = (usize, Rect)> + 'e {
        let mut y = menu.y + look.menu_padding;
        entries.iter().enumerate().map(move |(index, entry)| {
            let height = entry_height(look, entry);
            let row = Rect::new(
                menu.x + look.menu_padding,
                y,
                menu.w - 2 * look.menu_padding,
                height,
            );
            y += height + look.menu_gap;
            (index, row)
        })
    }

    /// The entry of a menu at `menu` under `point`.
    fn entry_at(
        look: &Look,
        entries: &[MenuEntry<'_>],
        menu: Rect,
        point: (f32, f32),
    ) -> Option<usize> {
        Self::rows(look, entries, menu)
            .find(|(_, row)| row.contains(point))
            .map(|(index, _)| index)
    }

    /// The rectangle and the entries of the submenu of the line `line` of a menu of `entries`
    /// at `menu`: at its right, or at its left when there is no room on its right.
    fn sub_rect<'e>(
        text: &Text,
        look: &Look,
        (entries, line): (&'e [MenuEntry<'e>], usize),
        menu: Rect,
        bounds: Rect,
    ) -> Option<(Rect, &'e [MenuEntry<'e>])> {
        let MenuEntry::Submenu(_, items) = entries.get(line)? else {
            return None;
        };
        let (_, row) = Self::rows(look, entries, menu).nth(line)?;
        let at = (menu.right(), row.y - look.menu_padding);
        let rect = Self::rect(text, look, items, at, bounds);
        let rect = if rect.x < menu.right() {
            Rect::new(menu.x - rect.w, rect.y, rect.w, rect.h)
        } else {
            rect
        };
        Some((rect, items))
    }

    /// Takes `event` for the menu of `entries`, within `bounds`; gives [`Intent::Chosen`] (a line
    /// of the menu), [`Intent::ChosenIn`] (a line of a submenu) or [`Intent::Closed`].
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        text: &Text,
        look: &Look,
        entries: &[MenuEntry<'_>],
        bounds: Rect,
    ) -> Intent {
        let Some(at) = self.at else {
            return Intent::None;
        };
        let menu = Self::rect(text, look, entries, at, bounds);
        let sub = self.sub.and_then(|(line, lit)| {
            let (rect, items) = Self::sub_rect(text, look, (entries, line), menu, bounds)?;
            Some((line, lit, rect, items))
        });
        match event {
            Event::Move(point, _) => {
                if let Some((line, _, rect, items)) = sub
                    && rect.contains(point)
                {
                    let lit = Self::entry_at(look, items, rect, point)
                        .filter(|index| items[*index].playable());
                    self.sub = Some((line, lit));
                    self.in_sub = true;
                    return Intent::None;
                }
                if menu.contains(point) {
                    let lit = Self::entry_at(look, entries, menu, point)
                        .filter(|index| entries[*index].playable());
                    self.lit = lit;
                    self.in_sub = false;
                    self.sub = match lit.map(|index| &entries[index]) {
                        Some(MenuEntry::Submenu(..)) => lit.map(|line| (line, None)),
                        _ if lit.is_some() => None,
                        _ => self.sub,
                    };
                }
                Intent::None
            }
            Event::Down(point, _) | Event::Secondary(point, _) => {
                let inside =
                    menu.contains(point) || sub.is_some_and(|(_, _, rect, _)| rect.contains(point));
                if inside { Intent::None } else { self.close() }
            }
            Event::Up(point, _) => {
                if let Some((line, _, rect, items)) = sub
                    && rect.contains(point)
                {
                    return match Self::entry_at(look, items, rect, point) {
                        Some(index)
                            if items[index].playable()
                                && matches!(items[index], MenuEntry::Item(_)) =>
                        {
                            self.close();
                            Intent::ChosenIn(line, index)
                        }
                        _ => Intent::None,
                    };
                }
                match Self::entry_at(look, entries, menu, point) {
                    Some(index) if matches!(entries[index], MenuEntry::Item(item) if !item.disabled) =>
                    {
                        self.close();
                        Intent::Chosen(index)
                    }
                    _ => Intent::None,
                }
            }
            Event::Key(key, _) => self.key(
                key,
                entries,
                sub.map(|(line, lit, _, items)| (line, lit, items)),
            ),
            Event::FocusLost | Event::Wheel(..) => self.close(),
            _ => Intent::None,
        }
    }

    /// Takes `key`; `sub` is the submenu open, its line lit and its entries.
    fn key(
        &mut self,
        key: Key,
        entries: &[MenuEntry<'_>],
        sub: Option<(usize, Option<usize>, &[MenuEntry<'_>])>,
    ) -> Intent {
        if self.in_sub
            && let Some((line, lit, items)) = sub
        {
            match key {
                Key::Up | Key::Down => {
                    self.sub = Some((line, step(items, lit, key == Key::Down)));
                    return Intent::None;
                }
                Key::Left | Key::Escape => {
                    self.in_sub = false;
                    self.sub = None;
                    return Intent::None;
                }
                Key::Enter | Key::Space => {
                    return match lit {
                        Some(index) if matches!(items[index], MenuEntry::Item(_)) => {
                            self.close();
                            Intent::ChosenIn(line, index)
                        }
                        _ => Intent::None,
                    };
                }
                _ => return Intent::None,
            }
        }
        match key {
            Key::Up | Key::Down => {
                self.lit = step(entries, self.lit, key == Key::Down);
                self.sub = None;
                Intent::None
            }
            Key::Right => {
                if let Some(line) = self.lit
                    && let Some(MenuEntry::Submenu(_, items)) = entries.get(line)
                {
                    self.sub = Some((line, step(items, None, true)));
                    self.in_sub = true;
                }
                Intent::None
            }
            Key::Enter | Key::Space => match self.lit.map(|line| (line, &entries[line])) {
                Some((line, MenuEntry::Item(_))) => {
                    self.close();
                    Intent::Chosen(line)
                }
                Some((line, MenuEntry::Submenu(_, items))) => {
                    self.sub = Some((line, step(items, None, true)));
                    self.in_sub = true;
                    Intent::None
                }
                _ => Intent::None,
            },
            Key::Escape | Key::Tab => self.close(),
            _ => Intent::None,
        }
    }

    /// Closes the menu, giving [`Intent::Closed`] if it was open.
    fn close(&mut self) -> Intent {
        let was = self.at.is_some();
        *self = Self::default();
        if was { Intent::Closed } else { Intent::None }
    }

    /// Draws the menu of `entries`, within `bounds`, when it is open: last, over everything.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        entries: &[MenuEntry<'_>],
        bounds: Rect,
    ) {
        let Some(at) = self.at else {
            return;
        };
        let menu = Self::rect(text, look, entries, at, bounds);
        draw_list(canvas, text, look, entries, menu, self.lit);
        if let Some((line, lit)) = self.sub
            && let Some((rect, items)) = Self::sub_rect(text, look, (entries, line), menu, bounds)
        {
            draw_list(canvas, text, look, items, rect, lit);
        }
    }
}

/// The next playable entry of `entries` after `from` (before it when not `down`), turning round.
fn step(entries: &[MenuEntry<'_>], from: Option<usize>, down: bool) -> Option<usize> {
    let count = entries.len();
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
        .find(|index| entries[*index].playable())
}

/// Draws the list of `entries` at `menu`, the line `lit` in the accent.
fn draw_list(
    canvas: &mut Canvas,
    text: &Text,
    look: &Look,
    entries: &[MenuEntry<'_>],
    menu: Rect,
    lit: Option<usize>,
) {
    let (blur, drop) = look.float_shadow;
    paint::shadow(canvas, menu, look.radius_large, blur, drop, look.shadow);
    paint::rounded(
        canvas,
        menu,
        look.radius_large,
        Some(look.surface),
        Some((look.border, look.edge)),
    );
    let columns = columns(entries);
    let style = look.menu_style;
    let column = look.glyph_row + look.gap;
    for (index, row) in Menu::rows(look, entries, menu) {
        let entry = &entries[index];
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
                    if matches!(entry, MenuEntry::Submenu(..)) {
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
        }
    }
}
