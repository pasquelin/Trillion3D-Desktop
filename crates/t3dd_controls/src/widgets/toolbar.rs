//! A bar of tools, in a row or a column, as the chart draws it: its frame (the surface, an edge,
//! large corners, a little room inside, the soft shadow of the furniture), its buttons of a glyph
//! close together, rules between their groups. A tool on (the one armed, a switch on) is in the
//! accent. A tool may carry modes, its variants: two or more make a list, which opens under the
//! tool in a row and at its right in a column; a tool with no mode armed opens it at a click, one
//! with a mode armed acts at a click and opens it at a right click. An item may also be a list: its
//! glyph, the value chosen and a chevron, which opens its lines at a click. What opens is the one
//! list of the menus, held by the one button with a menu ([`super::MenuButton`]), in a surface of
//! its own ([`super::Surface`]). The item under the pointer is given with its place, for the
//! tooltip that names it.

use super::menu::{Entries, Level, MenuEntry};
use super::menu_button::{Opening, opens_at};
use super::surface::Surface;
use super::tooltip::Placement;
use super::{ButtonState, Event, Intent, Look, MenuButton, Rect, ToolButton, ToolHost, paint};
use crate::canvas::{Canvas, Pixel};
use crate::icons::Icon;
use crate::numbers::TWICE;
use crate::text::{Cut, Text};

/// A tool of a bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tool<'a> {
    /// Its glyph (the glyph of its mode armed, if any).
    pub icon: Icon,
    /// Whether it is on: the tool armed, a switch on; drawn in the accent.
    pub on: bool,
    /// Whether it cannot be played.
    pub disabled: bool,
    /// The color of its glyph, if not the bar's (a state: the play of a game in green).
    pub tone: Option<Pixel>,
    /// Its modes, the variants it offers, the one armed ticked by the caller; two or more make a
    /// list.
    pub modes: &'a [MenuEntry<'a>],
    /// Whether one of its modes is armed: a click then acts and a right click opens its modes;
    /// with none armed, a click opens them.
    pub mode_armed: bool,
}

impl Tool<'_> {
    /// A tool of `icon`, off, playable, with no mode.
    pub const fn new(icon: Icon) -> Self {
        Self {
            icon,
            on: false,
            disabled: false,
            tone: None,
            modes: &[],
            mode_armed: false,
        }
    }

    /// Whether its modes make a list.
    fn has_modes(&self) -> bool {
        self.modes.len() > 1
    }
}

/// A list of a bar: its glyph, the value chosen, a chevron; a click opens its lines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToolList<'a> {
    /// Its glyph, if any.
    pub icon: Option<Icon>,
    /// The value chosen, as shown.
    pub value: &'a str,
    /// Its lines, the one chosen ticked by the caller.
    pub lines: &'a [MenuEntry<'a>],
    /// Whether it cannot be played.
    pub disabled: bool,
}

/// An item of a bar of tools.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ToolItem<'a> {
    /// A button of a glyph.
    Tool(Tool<'a>),
    /// A list.
    List(ToolList<'a>),
    /// A rule between two groups.
    Separator,
}

impl<'a> ToolItem<'a> {
    /// A tool of `icon` with no mode, `on` or not, playable or not.
    pub const fn button(icon: Icon, on: bool, disabled: bool) -> Self {
        Self::Tool(Tool {
            on,
            disabled,
            ..Tool::new(icon)
        })
    }

    /// The lines it opens, if it opens any.
    fn lines(&self) -> Option<&'a [MenuEntry<'a>]> {
        match self {
            Self::Tool(tool) if tool.has_modes() => Some(tool.modes),
            Self::List(list) => Some(list.lines),
            _ => None,
        }
    }

    /// Whether it cannot be played.
    fn disabled(&self) -> bool {
        match self {
            Self::Tool(tool) => tool.disabled,
            Self::List(list) => list.disabled,
            Self::Separator => true,
        }
    }
}

/// How a bar lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lay {
    /// In a row.
    Row,
    /// In a column.
    Column,
}

/// What a bar of tools means; each item by its index in the items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolIntent {
    /// Nothing to do (the state may have changed: a hover).
    None,
    /// The tool at the index is pressed.
    Pressed(usize),
    /// The list of the item at the index opened: its surface is to be made.
    Opened(usize),
    /// The line of the list of the item at the index is chosen; the list closed.
    Chosen(usize, usize),
    /// The line of a submenu of the list of the item: the item, the submenu, the line.
    ChosenIn(usize, usize, usize),
    /// The list open closed with no choice.
    Closed,
}

/// What is seen of a bar of tools ([`Toolbar::face`]): two equal faces draw the same.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ToolbarFace {
    /// The item whose list is open.
    pub open: Option<usize>,
    /// The item lit under the pointer.
    pub lit: Option<usize>,
    /// The item the main button is down on.
    pub pressed: Option<usize>,
}

/// The state of a bar of tools, kept by the caller.
#[derive(Clone, Debug, PartialEq)]
pub struct Toolbar {
    /// The state of each item, its button and its list (a rule keeps one unused).
    items: Vec<MenuButton>,
    /// Its host: the size of its buttons.
    host: ToolHost,
    /// How it lies.
    lay: Lay,
    /// The length of its frame along the way it lies past which its items wrap onto a new line,
    /// if any (a column in a view too low for it wraps into a second column).
    wrap: Option<i64>,
}

impl Toolbar {
    /// What the pointer looks like over the tool of `tools` at `index`: the hand, or not allowed
    /// for a tool that cannot be played.
    pub fn cursor(tools: &[Tool<'_>], index: usize) -> super::Cursor {
        super::Cursor::hand(tools.get(index).is_some_and(|tool| tool.disabled))
    }

    /// A bar of `count` items. Off the images: it allocates their states.
    pub fn new(count: usize, host: ToolHost, lay: Lay) -> Self {
        Self {
            items: vec![MenuButton::default(); count],
            host,
            lay,
            wrap: None,
        }
    }

    /// Wraps its items onto a new line past `length` of its frame along the way it lies, or
    /// never (`None`).
    pub fn wrap_at(&mut self, length: Option<i64>) {
        self.wrap = length;
    }

    /// Closes the list open, if any, with no choice: its items changed under it.
    pub fn close(&mut self) {
        if let Some(open) = self.open() {
            let _ = self.items[open].close();
        }
    }

    /// The room between the edge of the bar and its items.
    fn inset(look: &Look) -> i64 {
        look.edge + look.menu_padding
    }

    /// The width of the list `list`: its value as wide as its widest line, so that it keeps its
    /// width whatever is chosen.
    fn list_width(text: &Text, look: &Look, host: ToolHost, list: &ToolList<'_>) -> i64 {
        let style = look.field_style;
        let widest = list
            .lines
            .iter()
            .filter_map(|entry| match entry {
                MenuEntry::Item(item) | MenuEntry::Submenu(item, _) => {
                    Some(text.width(style, item.label))
                }
                MenuEntry::Separator => None,
            })
            .fold(text.width(style, list.value), i64::max);
        let (_, glyph) = ToolButton::sizes(look, host);
        let (room, gap) = look.bar_list;
        let icon = list.icon.map_or(0, |_| glyph + gap);
        TWICE * room + icon + widest + gap + look.glyph_small
    }

    /// The rectangle of each item of `items` of a bar whose frame starts at `at`. A bar given a
    /// length to wrap at starts a new line of items, the gap of two items beside the widest of the
    /// line before, at the item that would take its frame past that length, unless that item
    /// begins its line.
    fn places<'i>(
        (text, look): (&'i Text, &'i Look),
        (host, lay, wrap): (ToolHost, Lay, Option<i64>),
        at: (i64, i64),
        items: &'i [ToolItem<'i>],
    ) -> impl Iterator<Item = (usize, Rect)> + 'i {
        let (side, _) = ToolButton::sizes(look, host);
        let inset = Self::inset(look);
        let mut along = inset;
        // Where the line of items starts across the bar, and the widest item of the line.
        let (mut line, mut widest) = (inset, 0);
        items.iter().enumerate().map(move |(index, item)| {
            let (length, across) = match (item, lay) {
                (ToolItem::Tool(..), _) => (side, side),
                (ToolItem::List(list), Lay::Row) => {
                    (Self::list_width(text, look, host, list), side)
                }
                (ToolItem::List(list), Lay::Column) => {
                    (side, Self::list_width(text, look, host, list))
                }
                (ToolItem::Separator, _) => (super::Rule::parting_length(look), side),
            };
            if let Some(most) = wrap
                && along > inset
                && along + length + inset > most
            {
                line += widest + look.menu_gap;
                along = inset;
                widest = 0;
            }
            widest = widest.max(across);
            let rect = match lay {
                Lay::Row => Rect::new(at.0 + along, at.1 + line, length, across),
                Lay::Column => Rect::new(at.0 + line, at.1 + along, across, length),
            };
            along += length + look.menu_gap;
            (index, rect)
        })
    }

    /// The size of the bar of `items`, its frame counted.
    pub fn size(&self, (text, look): (&Text, &Look), items: &[ToolItem<'_>]) -> (i64, i64) {
        let inset = Self::inset(look);
        let (side, _) = ToolButton::sizes(look, self.host);
        let (mut right, mut bottom) = (inset + side, inset + side);
        for (_, rect) in Self::places(
            (text, look),
            (self.host, self.lay, self.wrap),
            (0, 0),
            items,
        ) {
            right = right.max(rect.right());
            bottom = bottom.max(rect.bottom());
        }
        (right + inset, bottom + inset)
    }

    /// Where the item `index` of `items` of the bar whose frame starts at `at` lies, if any.
    pub fn item_rect(
        &self,
        (text, look): (&Text, &Look),
        at: (i64, i64),
        (items, index): (&[ToolItem<'_>], usize),
    ) -> Option<Rect> {
        Self::places((text, look), (self.host, self.lay, self.wrap), at, items)
            .nth(index)
            .map(|(_, rect)| rect)
    }

    /// The index of the item whose list is open.
    fn open(&self) -> Option<usize> {
        self.items.iter().position(MenuButton::is_open)
    }

    /// What is seen of the bar: two equal faces draw the same (the item whose list is open, the
    /// item lit under the pointer, the item pressed). For the caller that draws the bar again only
    /// when it changed.
    ///
    /// Cost: one pass over its items. No allocation.
    pub fn face(&self) -> ToolbarFace {
        let mut face = ToolbarFace::default();
        for (index, item) in self.items.iter().enumerate() {
            let button = item.button();
            let first = |found: &mut Option<usize>, is: bool| {
                if is && found.is_none() {
                    *found = Some(index);
                }
            };
            first(&mut face.open, item.is_open());
            first(&mut face.lit, button.lit());
            first(&mut face.pressed, button.pressed());
        }
        face
    }

    /// The instant of the clock the list open waits for, if it waits: a submenu to open, or itself
    /// to close (the window reads it on each menu, [`MenuButton::due`]).
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn due(&self) -> Option<u64> {
        self.items.get(self.open()?)?.due()
    }

    /// Whether the list open, if any, was asked for by a click or the keys: only then does it take
    /// the keys; one the pointer opened in passing lets them play the editor's.
    pub fn asked(&self) -> bool {
        self.items.iter().any(MenuButton::asked)
    }

    /// The buttons of its items and their lists: what the window gives the clock to, and the
    /// pointer over the surface of the list open.
    pub fn menus_mut(&mut self) -> std::slice::IterMut<'_, MenuButton> {
        self.items.iter_mut()
    }

    /// The item of `items` at `rect` whose list the pointer opens by coming over it: one that has
    /// a list and can be played.
    fn opens_on_hover(item: &ToolItem<'_>) -> bool {
        !item.disabled() && item.lines().is_some()
    }

    /// Takes `event` for the bar of `items` whose frame starts at `at`. The pointer coming over an
    /// item that has a list opens it, at once, closing the list of another item of the bar (one the
    /// keys walk stays); the list stays while the pointer is on its item, on it or on its
    /// submenu, and closes [`Look::menu_grace`] after the pointer left all three (the clock given
    /// by [`Event::Tick`] before the move). A press on the item of the list open asks it, as a
    /// click opens it; a tool whose mode is armed acts at its click, its list staying.
    pub fn event(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        at: (i64, i64),
        items: &[ToolItem<'_>],
    ) -> ToolIntent {
        let beside = self.lay == Lay::Column;
        if let Event::Tick(now) = event {
            let mut intent = ToolIntent::None;
            for state in &mut self.items {
                if state.tick(now) == Intent::Closed {
                    intent = ToolIntent::Closed;
                }
            }
            return intent;
        }
        if let Some(open) = self.open() {
            let lay = (self.host, self.lay, self.wrap);
            let places = || Self::places((text, look), lay, at, items);
            if let Event::Move(point, _) = event {
                // The other buttons follow the pointer still, so that none stays lit once the
                // list closes.
                let mut hovered = None;
                for (index, rect) in places() {
                    if let Some(state) = self.items.get_mut(index) {
                        state.button_mut().event(event, rect);
                    }
                    if rect.contains(point) {
                        hovered = Some((index, rect));
                    }
                }
                match hovered {
                    Some((index, rect))
                        if index != open
                            && !self.items[open].kept_by_keys()
                            && items.get(index).is_some_and(Self::opens_on_hover) =>
                    {
                        let _ = self.items[open].close();
                        self.items[index].open_from(rect, beside, Opening::Pointer);
                        return ToolIntent::Opened(index);
                    }
                    _ => {
                        let over = hovered.is_some_and(|(index, _)| index == open);
                        self.items[open].pointer_on_button(over, look.menu_grace);
                        return ToolIntent::None;
                    }
                }
            }
            let lines = items.get(open).and_then(ToolItem::lines);
            let rect = places().nth(open).map(|(_, rect)| rect);
            let (Some(lines), Some(rect)) = (lines, rect) else {
                return Self::intent(open, self.items[open].close());
            };
            // A press on the item whose list is open: the list stays, asked by the click; a tool
            // whose mode is armed acts at the release, as it does with its list closed.
            if let Event::Down(point, _) | Event::Up(point, _) | Event::Secondary(point, _) = event
                && rect.contains(point)
            {
                let armed = matches!(items[open], ToolItem::Tool(tool) if tool.mode_armed);
                let state = &mut self.items[open];
                if armed && !matches!(event, Event::Secondary(..)) {
                    if state.button_mut().event(event, rect) == Intent::Pressed {
                        return ToolIntent::Pressed(open);
                    }
                } else {
                    state.ask();
                }
                return ToolIntent::None;
            }
            let asked = self.items[open].asked();
            match event {
                // A menu the pointer opened in passing takes no key.
                Event::Key(..) if !asked => return ToolIntent::None,
                // A press away from it closes it and plays where it falls, as if it was not
                // there: the pointer only crossed it.
                Event::Down(..) | Event::Secondary(..) if !asked => {
                    let _ = self.items[open].close();
                }
                _ => {
                    return Self::intent(
                        open,
                        self.items[open].event_button(event, rect, &Entries(lines)),
                    );
                }
            }
        }
        if !event.is_pointer() {
            return ToolIntent::None;
        }
        for (index, rect) in Self::places((text, look), (self.host, self.lay, self.wrap), at, items)
        {
            let item = items[index];
            let Some(state) = self.items.get_mut(index) else {
                break;
            };
            state.button_mut().set_disabled(item.disabled());
            // The pointer coming over an item opens its list; a list opens at the press on it, as
            // a desktop does; the modes of a tool armed at the press of the second button.
            let hovers = matches!(event, Event::Move(point, _) if rect.contains(point))
                && Self::opens_on_hover(&item);
            let opens = !item.disabled()
                && match (item, event) {
                    (ToolItem::List(_), _) => opens_at(event, rect),
                    (ToolItem::Tool(tool), Event::Secondary(point, _)) => {
                        tool.has_modes() && rect.contains(point)
                    }
                    (ToolItem::Tool(tool), _) => {
                        tool.has_modes() && !tool.mode_armed && opens_at(event, rect)
                    }
                    (ToolItem::Separator, _) => false,
                };
            let pressed = state.button_mut().event(event, rect) == Intent::Pressed;
            if hovers {
                state.open_from(rect, beside, Opening::Pointer);
                return ToolIntent::Opened(index);
            }
            if opens {
                // The release of the press that opens it is no click of the button.
                state.button_mut().event(Event::FocusLost, rect);
                state.open_from(rect, beside, Opening::Hand);
                return ToolIntent::Opened(index);
            }
            if pressed
                && let ToolItem::Tool(tool) = item
                && (!tool.has_modes() || tool.mode_armed)
            {
                return ToolIntent::Pressed(index);
            }
        }
        ToolIntent::None
    }

    /// What the intent of the list of the item `item` means for the bar.
    fn intent(item: usize, intent: Intent) -> ToolIntent {
        match intent {
            Intent::Chosen(line) => ToolIntent::Chosen(item, line),
            Intent::ChosenIn(sub, line) => ToolIntent::ChosenIn(item, sub, line),
            Intent::Closed => ToolIntent::Closed,
            _ => ToolIntent::None,
        }
    }

    /// What the list open opens over the content (`Level::List`), or its submenu open
    /// (`Level::Sub`, the list lying at `list`, where its surface was placed), if a list is open.
    pub fn surface(
        &self,
        (level, list): (Level, Rect),
        (text, look): (&Text, &Look),
        items: &[ToolItem<'_>],
    ) -> Option<Surface> {
        let open = self.open()?;
        let lines = items.get(open)?.lines()?;
        self.items[open].surface((level, list), (text, look), &Entries(lines))
    }

    /// What the pointer looks like at `point` of the surface of `level`, `size` large, of the
    /// list open of `items`.
    pub fn surface_cursor(
        &self,
        (level, look): (Level, &Look),
        items: &[ToolItem<'_>],
        at: ((i64, i64), (f32, f32)),
    ) -> super::Cursor {
        match self.open() {
            Some(open) => items
                .get(open)
                .and_then(ToolItem::lines)
                .map_or(super::Cursor::Default, |lines| {
                    self.items[open].surface_cursor((level, look), &Entries(lines), at)
                }),
            None => super::Cursor::Default,
        }
    }

    /// Takes `event`, in the pixels of the surface of `level` (`size` large).
    pub fn event_surface(
        &mut self,
        (level, event): (Level, Event<'_>),
        look: &Look,
        items: &[ToolItem<'_>],
        size: (i64, i64),
    ) -> ToolIntent {
        let Some(open) = self.open() else {
            return ToolIntent::None;
        };
        let Some(lines) = items.get(open).and_then(ToolItem::lines) else {
            return Self::intent(open, self.items[open].close());
        };
        let intent = self.items[open].event_surface((level, event), look, &Entries(lines), size);
        Self::intent(open, intent)
    }

    /// Draws the surface of `level` at (0, 0) of its canvas, `size` large.
    pub fn draw_surface(
        &self,
        (level, canvas): (Level, &mut Canvas),
        (text, look): (&Text, &Look),
        items: &[ToolItem<'_>],
        size: (i64, i64),
    ) {
        if let Some(open) = self.open()
            && let Some(lines) = items.get(open).and_then(ToolItem::lines)
        {
            self.items[open].draw_surface((level, canvas), (text, look), &Entries(lines), size);
        }
    }

    /// The item under the pointer, where it lies and the side its tooltip opens at (above a row,
    /// at the right of a column): the identity of the tool its tooltip names. None while a list
    /// is open.
    pub fn tip(
        &self,
        (text, look): (&Text, &Look),
        at: (i64, i64),
        items: &[ToolItem<'_>],
    ) -> Option<(usize, Rect, Placement)> {
        if self.open().is_some() {
            return None;
        }
        let placement = match self.lay {
            Lay::Row => Placement::Top,
            Lay::Column => Placement::Right,
        };
        Self::places((text, look), (self.host, self.lay, self.wrap), at, items)
            .find(|(index, _)| {
                items[*index] != ToolItem::Separator
                    && self
                        .items
                        .get(*index)
                        .is_some_and(|item| item.button().over())
            })
            .map(|(index, rect)| (index, rect, placement))
    }

    /// The rectangle of what a bar whose frame is `frame` draws, its shadow with it.
    pub fn reach(look: &Look, frame: Rect) -> Rect {
        let (_, blur, drop) = look.furniture_shadow;
        frame.bounding(&Rect::new(
            frame.x - blur,
            frame.y - blur + drop,
            frame.w + 2 * blur,
            frame.h + 2 * blur,
        ))
    }

    /// Draws the bar of `items` whose frame starts at `at`: its frame, its items.
    pub fn draw(
        &self,
        (canvas, shadow): (&mut Canvas, &mut paint::Shadow),
        (text, look): (&Text, &Look),
        at: (i64, i64),
        items: &[ToolItem<'_>],
    ) {
        let (w, h) = self.size((text, look), items);
        let frame = Rect::new(at.0, at.1, w, h);
        let (color, blur, drop) = look.furniture_shadow;
        shadow.draw(canvas, frame, look.radius_large, (blur, drop), color);
        paint::rounded(
            canvas,
            frame,
            look.radius_large,
            Some(look.surface),
            Some((look.border, look.edge)),
        );
        for (index, rect) in Self::places((text, look), (self.host, self.lay, self.wrap), at, items)
        {
            let state = self.items.get(index).copied().unwrap_or_default();
            let mut button = *state.button();
            button.set_disabled(items[index].disabled());
            let open = state.is_open();
            match items[index] {
                ToolItem::Tool(tool) => ToolButton::draw_kept(
                    canvas,
                    (text, look),
                    (self.host, tool.icon),
                    (rect.x, rect.y),
                    &button,
                    (open, tool.on, tool.tone),
                ),
                ToolItem::List(list) => {
                    self.draw_list(canvas, (text, look), rect, &list, (&button, open));
                }
                ToolItem::Separator => super::Rule::parting(canvas, look, rect, self.lay),
            }
        }
    }

    /// Draws the list `list` at `rect`, as the web editor's list of a bar: clear at rest, raised
    /// under the pointer or open; its glyph, its value and its chevron in one ink, muted at rest,
    /// the color of text when raised; close together, near its edges.
    fn draw_list(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        list: &ToolList<'_>,
        (button, open): (&ButtonState, bool),
    ) {
        let disabled = list.disabled;
        let raised = open || button.lit();
        if raised {
            paint::rounded(
                canvas,
                rect,
                look.radius_middle,
                Some(look.faded(look.elevated, disabled)),
                None,
            );
        }
        let ink = look.faded(if raised { look.text } else { look.muted }, disabled);
        let (_, glyph) = ToolButton::sizes(look, self.host);
        let (room, gap) = look.bar_list;
        let mut x = rect.x + room;
        if let Some(icon) = list.icon {
            text.icon(canvas, icon, x, rect.centred_y(glyph), glyph, ink);
            x += glyph + gap;
        }
        let side = look.glyph_small;
        let chevron = rect.right() - room - side;
        let style = look.field_style;
        text.draw_within(
            canvas,
            (x, text.centred(style, rect.y, rect.h)),
            style,
            ink,
            list.value,
            (chevron - gap - x).max(0),
            Cut::End,
        );
        text.icon(
            canvas,
            Icon::ChevronDown,
            chevron,
            rect.centred_y(side),
            side,
            ink,
        );
    }
}
