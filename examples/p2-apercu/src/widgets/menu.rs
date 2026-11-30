//! The floating list, written once for every list that opens: the context menu (a right click),
//! the menu under a button, the submenu, the list of a field that chooses (a select).
//!
//! Lines the height of a control, each with, from its start, a column of ticks, a column of
//! glyphs (each column only in a list where a line uses it), its label, its shortcut at the end,
//! an arrow for a submenu (one level only); titles of groups and rules between them. The line
//! under the pointer or the keys is filled with the accent, its ink in the color on the accent; a
//! line that cannot be played is at 40 % and never lit.
//!
//! The list and its submenu are each a surface of their own ([`super::Surface`]): a list opened at
//! a point turns to the other side where the room is short; a list opened under a field is at
//! least as wide as the field, at most as tall as the look allows, opens over it when only the room
//! above holds it, and never covers it while the room allows; a submenu opens at the right of its
//! line, at its left when the room is short. A list shorter than its lines scrolls by the wheel and
//! follows the line the keys light. The arrows move, Right opens a submenu and Left closes it,
//! Enter or Space chooses, Escape or Tab closes; a press away, the wheel away or the loss of the
//! focus closes it. Only a press or a move on the list arms a release: the release of the press
//! that opened it never chooses.

use super::empty::Align;
use super::surface::{Closes, Side, Surface, SurfaceKeys};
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
    /// At the right of a control (a tool of a bar in a column), at its left when the room is
    /// short.
    Beside(Rect),
}

/// Which surface of a menu: its list, or the submenu open from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Level {
    /// The list.
    List,
    /// The submenu open.
    Sub,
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
    /// How far the list is scrolled, in pixels from its top.
    offset: i64,
    /// Whether the keys moved the line lit since the list last scrolled: it is kept in view.
    follow: bool,
    /// Whether the pointer went down or moved on the list since it opened: only then does a
    /// release choose.
    armed: bool,
}

/// A list where it lies, and how far it is scrolled, at most `most`.
#[derive(Clone, Copy, Debug)]
struct View {
    rect: Rect,
    offset: i64,
    most: i64,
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

/// The size of a list of `lines` laid whole: its width and its height.
fn natural<L: Lines + ?Sized>(text: &Text, look: &Look, lines: &L) -> (i64, i64) {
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
    let width = widest + shown * column + 2 * look.field_padding + 2 * look.menu_padding;
    (width, height)
}

/// The surface of a list `size` large (its width at least the least of a menu), hanging from
/// `anchor` at `side` with `gap`: it keeps the keys in the window that opens it, scrolls down to
/// one line, and closes at everything.
fn list_surface(look: &Look, (anchor, side, gap): (Rect, Side, i64), size: (i64, i64)) -> Surface {
    let width = size.0.max(look.menu_min_width);
    let one_line = look.control + 2 * look.menu_padding;
    Surface {
        anchor,
        side,
        align: Align::Start,
        gap,
        size: (width, size.1),
        least: (width, size.1.min(one_line)),
        keys: SurfaceKeys::Shares,
        pointer_through: false,
        closes: Closes::ALL,
    }
}

/// The entries of a list of `lines` at `menu` scrolled by `offset`, from the top, each with its
/// index and its rectangle: each entry read once.
fn rows<'l, L: Lines + ?Sized>(
    look: &Look,
    lines: &'l L,
    (menu, offset): (Rect, i64),
) -> impl Iterator<Item = (usize, MenuEntry<'l>, Rect)> {
    let (x, w) = (menu.x + look.menu_padding, menu.w - 2 * look.menu_padding);
    let gap = look.menu_gap;
    let mut y = menu.y + look.menu_padding - offset;
    (0..lines.count()).map(move |index| {
        let entry = lines.entry(index);
        let height = entry_height(look, &entry);
        let row = Rect::new(x, y, w, height);
        y += height + gap;
        (index, entry, row)
    })
}

/// The entry of a list of `lines` seen at `view` under `point`, and its index.
fn entry_at<'l, L: Lines + ?Sized>(
    look: &Look,
    lines: &'l L,
    view: View,
    point: (f32, f32),
) -> Option<(usize, MenuEntry<'l>)> {
    if !view.rect.contains(point) {
        return None;
    }
    rows(look, lines, (view.rect, view.offset))
        .take_while(|(.., row)| row.y < view.rect.bottom())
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
            follow: lit.is_some(),
            ..Self::default()
        };
    }

    /// Opens the list at the right of the control at `control`, nothing lit.
    pub(crate) fn open_beside(&mut self, control: Rect) {
        *self = Self {
            anchor: Some(Anchor::Beside(control)),
            ..Self::default()
        };
    }

    /// Whether it is open.
    pub(crate) fn is_open(&self) -> bool {
        self.anchor.is_some()
    }

    /// What the list of `lines` opens over the content, if it is open: its anchor in the pixels of
    /// the window that opened it.
    pub(crate) fn surface<L: Lines + ?Sized>(
        &self,
        (text, look): (&Text, &Look),
        lines: &L,
    ) -> Option<Surface> {
        let anchor = self.anchor?;
        let (width, height) = natural(text, look, lines);
        Some(match anchor {
            Anchor::Point(x, y) => list_surface(
                look,
                (Rect::new(x, y, 0, 0), Side::Below, 0),
                (width, height),
            ),
            Anchor::Under(field) => list_surface(
                look,
                (field, Side::Below, look.menu_gap),
                (width.max(field.w), height.min(look.flyout_height)),
            ),
            Anchor::Beside(control) => list_surface(
                look,
                (control, Side::Right, look.menu_gap),
                (width, height.min(look.flyout_height)),
            ),
        })
    }

    /// What the submenu open opens, the list of `lines` lying at `list` (where its surface was
    /// placed, in the pixels of the window that opened it): at the right of its line.
    pub(crate) fn sub_surface<L: Lines + ?Sized>(
        &self,
        (text, look): (&Text, &Look),
        lines: &L,
        list: Rect,
    ) -> Option<Surface> {
        let (line, _) = self.sub?;
        let view = self.view(look, lines, list);
        let (_, MenuEntry::Submenu(_, items), row) =
            rows(look, lines, (view.rect, view.offset)).nth(line)?
        else {
            return None;
        };
        let pad = look.menu_padding;
        let anchor = Rect::new(list.x, row.y - pad, list.w, row.h + 2 * pad);
        Some(list_surface(
            look,
            (anchor, Side::Right, 0),
            natural(text, look, items),
        ))
    }

    /// The rectangle of the list of `lines` drawn in the window that opens it, within `bounds`, if
    /// it is open.
    pub(crate) fn rect<L: Lines + ?Sized>(
        &self,
        text: &Text,
        look: &Look,
        lines: &L,
        bounds: Rect,
    ) -> Option<Rect> {
        Some(self.surface((text, look), lines)?.place(bounds))
    }

    /// The submenu open: its line, its line lit, its entries.
    fn sub_items<'e, L: Lines + ?Sized>(
        &self,
        lines: &'e L,
    ) -> Option<(usize, Option<usize>, &'e [MenuEntry<'e>])> {
        let (line, lit) = self.sub?;
        if line >= lines.count() {
            return None;
        }
        match lines.entry(line) {
            MenuEntry::Submenu(_, items) => Some((line, lit, items)),
            _ => None,
        }
    }

    /// The list of `lines` at `rect`: how far it is scrolled, kept within its lines, and following
    /// the line lit when the keys moved it.
    fn view<L: Lines + ?Sized>(&self, look: &Look, lines: &L, rect: Rect) -> View {
        let mut content = 2 * look.menu_padding;
        let mut lit_span = None;
        for (index, _, row) in rows(look, lines, (Rect::new(0, 0, 0, 0), 0)) {
            if self.follow && self.lit == Some(index) {
                lit_span = Some((row.y - look.menu_padding, row.bottom() + look.menu_padding));
            }
            content = row.bottom() + look.menu_padding;
        }
        let most = (content - rect.h).max(0);
        let mut offset = self.offset.clamp(0, most);
        if let Some((top, bottom)) = lit_span {
            if top < offset {
                offset = top;
            } else if bottom > offset + rect.h {
                offset = bottom - rect.h;
            }
        }
        View {
            rect,
            offset: offset.clamp(0, most),
            most,
        }
    }

    /// Takes the event of the pointer `event` for the list seen at `list` and the submenu at
    /// `sub` (where each lies, in the pixels of the event; `None` for what is not there).
    fn pointer<L: Lines + ?Sized>(
        &mut self,
        event: Event<'_>,
        look: &Look,
        lines: &L,
        (list, sub): (Option<View>, Option<(Rect, &[MenuEntry<'_>])>),
    ) -> Intent {
        let sub_view = sub.map(|(rect, items)| {
            (
                View {
                    rect,
                    offset: 0,
                    most: 0,
                },
                items,
            )
        });
        let in_list = |point| list.is_some_and(|view| view.rect.contains(point));
        let in_sub = |point| sub.is_some_and(|(rect, _)| rect.contains(point));
        match event {
            Event::Move(point, _) => {
                if let Some((view, items)) = sub_view
                    && view.rect.contains(point)
                {
                    self.armed = true;
                    if let Some((line, _)) = self.sub {
                        let lit = entry_at(look, items, view, point)
                            .filter(|(_, entry)| entry.playable())
                            .map(|(index, _)| index);
                        self.sub = Some((line, lit));
                        self.in_sub = true;
                    }
                    return Intent::None;
                }
                if let Some(view) = list
                    && view.rect.contains(point)
                {
                    self.armed = true;
                    if let Some((lit, entry)) =
                        entry_at(look, lines, view, point).filter(|(_, entry)| entry.playable())
                    {
                        self.lit = Some(lit);
                        self.follow = false;
                        self.in_sub = false;
                        self.sub = matches!(entry, MenuEntry::Submenu(..)).then_some((lit, None));
                    }
                }
                Intent::None
            }
            Event::Down(point, _) | Event::Secondary(point, _) => {
                if in_list(point) || in_sub(point) {
                    self.armed = true;
                    Intent::None
                } else {
                    self.close()
                }
            }
            Event::Up(point, _) => {
                if !self.armed {
                    return Intent::None;
                }
                if let Some((view, items)) = sub_view
                    && view.rect.contains(point)
                {
                    let Some((line, _)) = self.sub else {
                        return Intent::None;
                    };
                    return match entry_at(look, items, view, point) {
                        Some((index, entry)) if entry.chooses() => {
                            self.close();
                            Intent::ChosenIn(line, index)
                        }
                        _ => Intent::None,
                    };
                }
                match list.and_then(|view| entry_at(look, lines, view, point)) {
                    Some((index, entry)) if entry.chooses() => {
                        self.close();
                        Intent::Chosen(index)
                    }
                    _ => Intent::None,
                }
            }
            Event::Wheel(point, down) => {
                if let Some(view) = list
                    && view.rect.contains(point)
                {
                    self.offset = (view.offset + down.round() as i64).clamp(0, view.most);
                    self.follow = false;
                    self.sub = None;
                    self.in_sub = false;
                    Intent::None
                } else if in_sub(point) {
                    Intent::None
                } else {
                    self.close()
                }
            }
            _ => Intent::None,
        }
    }

    /// Takes `event` for the list of `lines` drawn in the window that opens it, within `bounds`;
    /// gives [`Intent::Chosen`] (a line of the list), [`Intent::ChosenIn`] (a line of a submenu)
    /// or [`Intent::Closed`].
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
        match event {
            Event::Key(key, _) => self.key(key, lines),
            Event::FocusLost => self.close(),
            _ if event.is_pointer() => {
                let list = self.view(look, lines, menu);
                let sub = self
                    .sub_surface((text, look), lines, menu)
                    .zip(self.sub_items(lines))
                    .map(|(surface, (_, _, items))| (surface.place(bounds), items));
                self.pointer(event, look, lines, (Some(list), sub))
            }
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

    /// Takes `event` of the window that opened the list of `lines` (the list lies in a surface of
    /// its own): the keys go to the list; a press or the wheel there, or the loss of the focus,
    /// close it.
    pub(crate) fn event_opener<L: Lines + ?Sized>(
        &mut self,
        event: Event<'_>,
        lines: &L,
    ) -> Intent {
        match event {
            Event::Key(key, _) => self.key(key, lines),
            Event::Down(..) | Event::Secondary(..) | Event::Wheel(..) | Event::FocusLost => {
                self.close()
            }
            _ => Intent::None,
        }
    }

    /// Takes `event`, in the pixels of the surface of `level` (`size` large), for the list of
    /// `lines`.
    pub(crate) fn event_surface<L: Lines + ?Sized>(
        &mut self,
        (level, event): (Level, Event<'_>),
        look: &Look,
        lines: &L,
        size: (i64, i64),
    ) -> Intent {
        let frame = Rect::new(0, 0, size.0, size.1);
        match event {
            Event::Key(key, _) => self.key(key, lines),
            Event::FocusLost => self.close(),
            _ if event.is_pointer() => match level {
                Level::List => {
                    let list = self.view(look, lines, frame);
                    self.pointer(event, look, lines, (Some(list), None))
                }
                Level::Sub => {
                    let sub = self.sub_items(lines).map(|(_, _, items)| (frame, items));
                    self.pointer(event, look, lines, (None, sub))
                }
            },
            _ => Intent::None,
        }
    }

    /// Takes the event of the pointer `event` for the list lying at `frame` of a surface that holds
    /// more than it (a search over it), in the pixels of that surface.
    pub(crate) fn event_framed<L: Lines + ?Sized>(
        &mut self,
        event: Event<'_>,
        look: &Look,
        lines: &L,
        frame: Rect,
    ) -> Intent {
        let list = self.view(look, lines, frame);
        self.pointer(event, look, lines, (Some(list), None))
    }

    /// Draws the lines of `lines` in view at `frame` of a surface that holds more than the list.
    pub(crate) fn draw_framed<L: Lines + ?Sized>(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        lines: &L,
        frame: Rect,
    ) {
        let view = self.view(look, lines, frame);
        draw_list(canvas, text, look, lines, view, self.lit);
    }

    /// Takes `key`, in the submenu when the keys are there.
    fn key<L: Lines + ?Sized>(&mut self, key: Key, lines: &L) -> Intent {
        if self.in_sub
            && let Some((line, lit, items)) = self.sub_items(lines)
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
                Key::Tab => self.close(),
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
                self.follow = true;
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

    /// Draws the list of `lines` in the window that opens it, within `bounds`, when it is open:
    /// last, over everything.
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
        paint::floating(canvas, look, menu, look.radius_large);
        draw_list(
            canvas,
            text,
            look,
            lines,
            self.view(look, lines, menu),
            self.lit,
        );
        if let Some(surface) = self.sub_surface((text, look), lines, menu)
            && let Some((_, lit, items)) = self.sub_items(lines)
        {
            let rect = surface.place(bounds);
            paint::floating(canvas, look, rect, look.radius_large);
            let view = View {
                rect,
                offset: 0,
                most: 0,
            };
            draw_list(canvas, text, look, items, view, lit);
        }
    }

    /// Draws the surface of `level`, `size` large, from (0, 0) of its own `canvas`, for the list
    /// of `lines`.
    pub(crate) fn draw_surface<L: Lines + ?Sized>(
        &self,
        (level, canvas): (Level, &mut Canvas),
        (text, look): (&Text, &Look),
        lines: &L,
        size: (i64, i64),
    ) {
        let frame = Rect::new(0, 0, size.0, size.1);
        paint::surface_frame(canvas, look, frame);
        match level {
            Level::List => {
                let view = self.view(look, lines, frame);
                draw_list(canvas, text, look, lines, view, self.lit);
            }
            Level::Sub => {
                if let Some((_, lit, items)) = self.sub_items(lines) {
                    let view = View {
                        rect: frame,
                        offset: 0,
                        most: 0,
                    };
                    draw_list(canvas, text, look, items, view, lit);
                }
            }
        }
    }
}

/// Draws the lines of `lines` seen at `view`, the line `lit` in the accent: only those in view,
/// cut at its edges.
fn draw_list<L: Lines + ?Sized>(
    canvas: &mut Canvas,
    text: &Text,
    look: &Look,
    lines: &L,
    view: View,
    lit: Option<usize>,
) {
    let columns = columns(lines);
    let before = paint::clip(canvas, view.rect);
    let seen = rows(look, lines, (view.rect, view.offset))
        .take_while(|(.., row)| row.y < view.rect.bottom())
        .filter(|(.., row)| row.bottom() > view.rect.y);
    for (index, entry, row) in seen {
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
    canvas.restore(before);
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
