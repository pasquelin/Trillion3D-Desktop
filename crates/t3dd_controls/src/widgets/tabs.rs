//! A band of tabs of documents, written once.
//!
//! A band 40 points high on the panel, a gutter at its start; only the visible
//! tab has a ground (raised in the group that has the focus, the surface in another), the others
//! are clear and take the surface under the pointer; its text in the color of text, the others
//! muted; corners of 6, a margin of 6 down and 2 across, a padding of 4. Its button that closes is
//! always there, the one button of a glyph ([`ToolButton`]) at the size of a tab, 16 with a cross
//! of 12, 4 before the padding: clear and muted at rest, raised under the pointer; a document not
//! saved shows its mark after its name, the one mark of a name not saved.
//!
//! A press on a tab chooses it; a click on its button closes it; a right click asks for its menu.
//! Tabs that do not all fit stay within their band: as many as fit, the one chosen always among
//! them, and at the end of the band the button of the overflow, whose menu lists every tab.

use super::choice::{Answer, Choice};
use super::menu::{Level, Lines, MenuEntry, MenuItem};
use super::menu_button::MenuButton;
use super::name::draw_document_name;
use super::scroll::{Rows, Scroller};
use super::surface::Surface;
use super::{ButtonState, Event, Intent, Key, Look, Rect, ToolButton, ToolHost, paint};
use crate::canvas::{Canvas, Pixel};
use crate::icons::Icon;
use crate::numbers::{HALVES, TWICE};
use crate::text::{Cut, Style, Text};

/// A tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tab<'a> {
    /// Its name.
    pub label: &'a str,
    /// Its glyph, if any.
    pub icon: Option<Icon>,
    /// Whether its document is not saved.
    pub unsaved: bool,
    /// Whether it can be closed.
    pub closable: bool,
}

/// What a band of tabs means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabIntent {
    /// Nothing to do.
    None,
    /// The tab at the index is chosen.
    Choose(usize),
    /// The tab at the index is to be closed.
    Close(usize),
    /// The menu of the tab at the index is asked, at the point given.
    Menu(usize, (i64, i64)),
}

/// The state of a band of tabs, kept by the caller with the tab chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TabStrip {
    /// The tab under the pointer, and whether the pointer is over its button.
    hover: Option<(usize, bool)>,
    /// The tab the main button went down on, and whether on its button.
    down: Option<(usize, bool)>,
    /// The button of its overflow and its menu of every tab, when they do not all fit.
    more: MenuButton,
}

/// Where a tab lies, and its button.
#[derive(Clone, Copy, Debug)]
struct Place {
    /// The tab.
    tab: Rect,
    /// Its button, if it can be closed.
    close: Option<Rect>,
}

/// The tabs of a band as the lines of the menu of its overflow, the one chosen ticked.
struct TabLines<'a> {
    /// The tabs.
    tabs: &'a [Tab<'a>],
    /// The tab chosen.
    chosen: usize,
}

impl Lines for TabLines<'_> {
    fn count(&self) -> usize {
        self.tabs.len()
    }

    fn entry(&self, index: usize) -> MenuEntry<'_> {
        let Some(tab) = self.tabs.get(index) else {
            return MenuEntry::Item(MenuItem::new(""));
        };
        MenuEntry::Item(MenuItem {
            icon: tab.icon.map(|icon| (icon, None)),
            tick: Some(index == self.chosen),
            ..MenuItem::new(tab.label)
        })
    }
}

/// How a band lays its tabs: the leading ones that fit, the one chosen after them when it lies
/// further, and the button of its overflow when they do not all fit.
#[derive(Clone, Copy, Debug)]
struct Lay {
    /// The count of leading tabs shown.
    leading: usize,
    /// The button of the overflow, if some tabs are not shown.
    overflow: Option<Rect>,
    /// Where the tabs end: before the button of the overflow, or at the end of the band.
    limit: i64,
}

impl TabStrip {
    /// What the pointer looks like over it: the hand, each tab and its button that closes being
    /// pressed.
    pub fn cursor(&self) -> super::Cursor {
        super::Cursor::hand(false)
    }

    /// What the pointer looks like over `point` of the band at `band` of `tabs`, `chosen` the one
    /// visible: the hand over a tab, its button that closes and the button of the overflow; the
    /// open hand over the rest of the band, where the group of tabs is taken.
    pub fn cursor_at(
        &self,
        (text, look): (&Text, &Look),
        band: Rect,
        shown: (&[Tab<'_>], usize),
        point: (f32, f32),
    ) -> super::Cursor {
        let lay = Self::lay(text, look, band, shown);
        let over_overflow = lay.overflow.is_some_and(|button| button.contains(point));
        if over_overflow || Self::under((text, look), (band, lay), shown, point).is_some() {
            self.cursor()
        } else if band.contains(point) {
            super::Cursor::Grab
        } else {
            super::Cursor::Default
        }
    }

    /// The width of `tab` with its whole name.
    fn width(text: &Text, look: &Look, tab: &Tab<'_>) -> i64 {
        let glyph = tab.icon.map_or(0, |_| look.glyph_row + look.gap / HALVES);
        let close = if tab.closable {
            look.gap / HALVES + ToolButton::sizes(look, ToolHost::Tab).0 + look.tab_close.1
        } else {
            0
        };
        let mark = if tab.unsaved {
            look.modified_mark + look.gap / HALVES
        } else {
            0
        };
        TWICE * look.tab_padding + glyph + text.width(Style::Row, tab.label) + mark + close
    }

    /// How the band at `band` lays `tabs`, `chosen` always among those shown: as many leading
    /// tabs as fit, the one chosen after them if it lies further, the button of the overflow at
    /// the end of the band when they do not all fit. No allocation.
    fn lay(text: &Text, look: &Look, band: Rect, (tabs, chosen): (&[Tab<'_>], usize)) -> Lay {
        let across = look.tab_margin.1;
        let start = band.x + look.gutter;
        let step = |tab: &Tab<'_>| Self::width(text, look, tab) + TWICE * across;
        let total: i64 = tabs.iter().map(step).sum();
        if start + total <= band.right() {
            let limit = band.right();
            return Lay {
                leading: tabs.len(),
                overflow: None,
                limit,
            };
        }
        let side = ToolButton::sizes(look, ToolHost::Row).0;
        let button = Rect::new(
            band.right() - across - side,
            band.centred_y(side),
            side,
            side,
        );
        let limit = button.x - across;
        let chosen_step = tabs.get(chosen).map_or(0, step);
        let mut leading = 0;
        let mut x = start;
        for (index, tab) in tabs.iter().enumerate() {
            // Room is kept for the one chosen when it lies further.
            let kept = if index < chosen { chosen_step } else { 0 };
            x += step(tab);
            if x + kept > limit {
                break;
            }
            leading = index + 1;
        }
        Lay {
            leading,
            overflow: Some(button),
            limit,
        }
    }

    /// The place of each tab shown of `tabs` in the band at `band` laid as `lay`, one after the
    /// other, `chosen` among them; a tab wider than the room left is narrowed to it.
    fn places<'t>(
        text: &'t Text,
        look: &'t Look,
        (band, lay): (Rect, Lay),
        (tabs, chosen): (&'t [Tab<'t>], usize),
    ) -> impl Iterator<Item = (usize, Place)> + 't {
        let (down, across) = look.tab_margin;
        let mut x = band.x + look.gutter;
        let further = (chosen >= lay.leading && chosen < tabs.len()).then_some(chosen);
        (0..lay.leading).chain(further).map(move |index| {
            let tab = &tabs[index];
            let width = Self::width(text, look, tab).min(lay.limit - across - (x + across));
            let rect = band.inset_y(down).span_x(x + across, width);
            x = rect.right() + across;
            let (side, _) = ToolButton::sizes(look, ToolHost::Tab);
            let after = look.tab_close.1;
            let close = tab.closable.then(|| {
                Rect::new(
                    rect.right() - look.tab_padding - after - side,
                    rect.centred_y(side),
                    side,
                    side,
                )
            });
            (index, Place { tab: rect, close })
        })
    }

    /// Where the tab `index` of `tabs` lies in the band at `band`, `chosen` the one visible, and
    /// its button that closes it: `None` for a tab not shown (in the menu of the overflow).
    pub fn tab_rect(
        (text, look): (&Text, &Look),
        band: Rect,
        (tabs, chosen): (&[Tab<'_>], usize),
        index: usize,
    ) -> Option<(Rect, Option<Rect>)> {
        let lay = Self::lay(text, look, band, (tabs, chosen));
        Self::places(text, look, (band, lay), (tabs, chosen))
            .find(|(at, _)| *at == index)
            .map(|(_, place)| (place.tab, place.close))
    }

    /// The tab shown of `tabs` under `point` in the band at `band` laid as `lay`, and whether
    /// over its button: never one past the band.
    fn under(
        (text, look): (&Text, &Look),
        (band, lay): (Rect, Lay),
        shown: (&[Tab<'_>], usize),
        point: (f32, f32),
    ) -> Option<(usize, bool)> {
        if !band.contains(point) {
            return None;
        }
        Self::places(text, look, (band, lay), shown)
            .find(|(_, place)| place.tab.contains(point))
            .map(|(index, place)| {
                (
                    index,
                    place.close.is_some_and(|close| close.contains(point)),
                )
            })
    }

    /// Takes `event` for the band at `band` of `tabs`, `chosen` the one visible; the menu of its
    /// overflow, when open, in a surface of its own ([`TabStrip::surface`]).
    pub fn event(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        band: Rect,
        (tabs, chosen): (&[Tab<'_>], usize),
    ) -> TabIntent {
        let lay = Self::lay(text, look, band, (tabs, chosen));
        let lines = TabLines { tabs, chosen };
        match lay.overflow {
            Some(button) => match self
                .more
                .event_hover(event, button, &lines, look.menu_grace)
            {
                Intent::Chosen(index) => return TabIntent::Choose(index),
                // Asked, it keeps what it takes; the pointer moves on to the tabs.
                _ if self.more.asked() && !matches!(event, Event::Move(..)) => {
                    return TabIntent::None;
                }
                _ => {}
            },
            // All fit again: its menu has no button left to close it.
            None => {
                self.more.close();
            }
        }
        let under = |point| Self::under((text, look), (band, lay), (tabs, chosen), point);
        match event {
            Event::Move(point, _) => {
                self.hover = under(point);
                TabIntent::None
            }
            Event::Down(point, _) => {
                self.down = under(point);
                match self.down {
                    Some((index, false)) => TabIntent::Choose(index),
                    _ => TabIntent::None,
                }
            }
            Event::Up(point, _) => match (self.down.take(), under(point)) {
                (Some((index, true)), Some((over, true))) if index == over => {
                    TabIntent::Close(index)
                }
                _ => TabIntent::None,
            },
            Event::Secondary(point, _) => match under(point) {
                Some((index, _)) => TabIntent::Menu(index, (point.0 as i64, point.1 as i64)),
                None => TabIntent::None,
            },
            // The pointer gone from the window, or the window no longer active: nothing stays
            // pressed nor lit.
            Event::FocusLost => {
                self.down = None;
                self.hover = None;
                TabIntent::None
            }
            _ => TabIntent::None,
        }
    }

    /// The menu of its overflow: what the window gives the clock to, and the pointer over its
    /// surface.
    pub fn menu_mut(&mut self) -> &mut MenuButton {
        &mut self.more
    }

    /// What the open menu of its overflow (every tab, the one chosen ticked) opens over the
    /// content, hanging from its button, if open.
    pub fn surface(
        &self,
        (text, look): (&Text, &Look),
        (tabs, chosen): (&[Tab<'_>], usize),
    ) -> Option<Surface> {
        let lines = TabLines { tabs, chosen };
        self.more
            .surface((Level::List, Rect::default()), (text, look), &lines)
    }

    /// Takes `event`, in the pixels of the surface of the menu of its overflow (`size` large):
    /// a line chosen chooses its tab.
    pub fn event_surface(
        &mut self,
        event: Event<'_>,
        look: &Look,
        (tabs, chosen): (&[Tab<'_>], usize),
        size: (i64, i64),
    ) -> TabIntent {
        let lines = TabLines { tabs, chosen };
        match self
            .more
            .event_surface((Level::List, event), look, &lines, size)
        {
            Intent::Chosen(index) => TabIntent::Choose(index),
            _ => TabIntent::None,
        }
    }

    /// What the pointer looks like at `point` of the surface of the menu of its overflow, `size`
    /// large.
    pub fn surface_cursor(
        &self,
        look: &Look,
        (tabs, chosen): (&[Tab<'_>], usize),
        at: ((i64, i64), (f32, f32)),
    ) -> super::Cursor {
        let lines = TabLines { tabs, chosen };
        self.more.surface_cursor((Level::List, look), &lines, at)
    }

    /// Draws the menu of its overflow at (0, 0) of the canvas of its surface, `size` large.
    pub fn draw_surface(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (tabs, chosen): (&[Tab<'_>], usize),
        size: (i64, i64),
    ) {
        let lines = TabLines { tabs, chosen };
        self.more
            .draw_surface((Level::List, canvas), (text, look), &lines, size);
    }

    /// Draws the band at `band` of `tabs`, of a group that has the focus if `focused`, the tab
    /// `chosen` visible: those that fit, within the band, then the button of the overflow if some
    /// do not.
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        (band, focused): (Rect, bool),
        (tabs, chosen): (&[Tab<'_>], usize),
    ) {
        canvas.fill(band.x, band.y, band.w, band.h, look.panel);
        let lay = Self::lay(text, look, band, (tabs, chosen));
        if let Some(button) = lay.overflow {
            self.more.draw_glyph(
                canvas,
                (text, look),
                (ToolHost::Row, Icon::More),
                (button.x, button.y),
            );
        }
        let before = paint::clip(canvas, band);
        self.draw_tabs(canvas, (text, look), (band, lay, focused), (tabs, chosen));
        canvas.restore(before);
    }

    /// Draws the tabs shown of `tabs` in the band at `band` laid as `lay`, of a group that has the
    /// focus if `focused`.
    fn draw_tabs(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (band, lay, focused): (Rect, Lay, bool),
        (tabs, chosen): (&[Tab<'_>], usize),
    ) {
        for (index, place) in Self::places(text, look, (band, lay), (tabs, chosen)) {
            let tab = &tabs[index];
            let hovered = self.hover.is_some_and(|(over, _)| over == index);
            let (ground, ink) = if index == chosen {
                let ground = if focused { look.elevated } else { look.surface };
                (Some(ground), look.text)
            } else {
                (hovered.then_some(look.surface), look.muted)
            };
            if let Some(ground) = ground {
                paint::rounded(canvas, place.tab, look.radius_middle, Some(ground), None);
            }
            let mut x = place.tab.x + look.tab_padding;
            // The glyph of the kind is muted, chosen or not: the name alone says which is chosen.
            if let Some(icon) = tab.icon {
                let side = look.glyph_row;
                text.icon(canvas, icon, x, place.tab.centred_y(side), side, look.muted);
                x += side + look.gap / HALVES;
            }
            let end = place
                .close
                .map_or(place.tab.right() - look.tab_padding, |close| {
                    close.x - look.gap / HALVES
                });
            let top = text.centred(Style::Row, place.tab.y, place.tab.h);
            draw_document_name(
                canvas,
                (text, look),
                ((x, top), (end - x).max(0)),
                (tab.label, tab.unsaved, ink),
            );
            let Some(close) = place.close else {
                continue;
            };
            let state = ButtonState::hovering(self.hover == Some((index, true)));
            ToolButton::draw_kept(
                canvas,
                (text, look),
                (ToolHost::Tab, Icon::Close),
                (close.x, close.y),
                &state,
                (false, false, None),
            );
        }
    }
}

/// A page of the list of categories of a window: its glyph and its name, its level (0 a page, 1
/// a page under another), and whether it holds pages under it, open or folded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NavPage<'a> {
    /// Its glyph and its name.
    pub answer: Answer<'a>,
    /// Its level.
    pub depth: usize,
    /// Whether pages lie under it, and whether they are shown.
    pub fold: Option<bool>,
}

/// The lines of a list of categories, read one by one: the pages shown (those under a folded
/// page left out by the caller), or plain answers of one level.
trait Pages {
    /// The count of lines.
    fn count(&self) -> usize;
    /// The line at `index`.
    fn page(&self, index: usize) -> NavPage<'_>;
}

impl Pages for [Answer<'_>] {
    fn count(&self) -> usize {
        self.len()
    }

    fn page(&self, index: usize) -> NavPage<'_> {
        NavPage {
            answer: self[index],
            depth: 0,
            fold: None,
        }
    }
}

impl Pages for [NavPage<'_>] {
    fn count(&self) -> usize {
        self.len()
    }

    fn page(&self, index: usize) -> NavPage<'_> {
        self[index]
    }
}

/// What a list of categories means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavIntent {
    /// Nothing to do.
    None,
    /// The page at the index is chosen.
    Chosen(usize),
    /// The pages under the page at the index are shown (`true`) or folded.
    Fold(usize, bool),
}

/// A list of categories at the start of a window (its navigation): lines the height of a control,
/// a glyph and a name each, and at its end, if given, how many things it holds (the families of
/// the library); the chosen one on the soft accent across its whole height, the others taking the
/// ground of a panel under the pointer; the arrows move the choice when it has the focus (the one engine of
/// `Choice`). Its pages may hold pages under them, shown or folded by the chevron before them
/// (Right and Left too); a list longer than its room scrolls, the page walked to kept in view.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NavList {
    /// The engine.
    choice: Choice,
    /// Its place and its bar.
    scroll: Scroller,
    /// Whether its lines keep the wider space before their words (the pages of the settings).
    wide: bool,
    /// The line greyed, if any: what it leads to is not there.
    greyed: Option<usize>,
}

impl NavList {
    /// The same, its lines keeping the wider space before their words (the pages of a window of
    /// settings).
    pub const fn with_wide_lines(self) -> Self {
        Self { wide: true, ..self }
    }

    /// The same, its line at `index` greyed: the caller plays nothing for it.
    pub const fn with_greyed(self, index: usize) -> Self {
        Self {
            greyed: Some(index),
            ..self
        }
    }

    /// Time passed, to `now` on the clock of the caller: its bar hides a moment after a scroll.
    pub fn tick(&mut self, now: u64) {
        self.scroll.tick(now);
    }

    /// Whether its bar still shows a moment after a scroll.
    pub fn lingers(&self) -> bool {
        self.scroll.lingers()
    }

    /// The space inside a line before its words, and after them.
    const fn line_padding(&self, look: &Look) -> i64 {
        if self.wide {
            look.nav.2
        } else {
            look.field_padding
        }
    }

    /// The view of the lines of the list at `rect`, inside its padding and its rule.
    fn view(look: &Look, rect: Rect) -> Rect {
        let view = rect.inset(look.nav.1);
        Rect {
            w: (view.w - look.edge).max(0),
            ..view
        }
    }

    /// The lines of `count` pages in the list at `rect`, the room of the bar kept when they scroll.
    fn rows(&self, look: &Look, rect: Rect, count: usize) -> Rows {
        let view = Self::view(look, rect);
        let rows = Rows {
            view,
            pitch: look.control + look.menu_gap,
            count,
            offset: self.scroll.offset,
        };
        let room = if rows.content() > view.h {
            look.scroll_room
        } else {
            0
        };
        Rows {
            view: Rect {
                w: (view.w - room).max(0),
                ..view
            },
            offset: rows.within(),
            ..rows
        }
    }

    /// The line of the page at `index`, its height a control.
    fn line(rows: &Rows, look: &Look, index: usize) -> Rect {
        Rect {
            h: look.control,
            ..rows.place(index)
        }
    }

    /// The page under `point` of the lines `rows`: only the line at the point is measured, never
    /// every page of a long list.
    fn under(rows: &Rows, look: &Look, point: (f32, f32)) -> Option<usize> {
        rows.at(point)
            .filter(|index| Self::line(rows, look, *index).contains(point))
    }

    /// Where the page at `index` of the list at `rect` of `count` pages lies, scrolled as it is.
    pub fn line_rect(&self, look: &Look, rect: Rect, (count, index): (usize, usize)) -> Rect {
        Self::line(&self.rows(look, rect, count), look, index)
    }

    /// What the pointer looks like over `point` of the list at `rect` of `count` pages: the hand
    /// over a page, the arrow elsewhere.
    pub fn cursor_at(
        &self,
        look: &Look,
        rect: Rect,
        count: usize,
        point: (f32, f32),
    ) -> super::Cursor {
        match Self::under(&self.rows(look, rect, count), look, point) {
            Some(index) => super::Cursor::hand(self.greyed == Some(index)),
            None => super::Cursor::Default,
        }
    }

    /// The chevron of the page `page` on the line `line`.
    fn chevron(&self, look: &Look, line: Rect, page: &NavPage<'_>) -> Rect {
        let depth = i64::try_from(page.depth).unwrap_or(0);
        let x = line.x + self.line_padding(look) + depth * look.indent;
        Rect::new(x, line.y, look.glyph_small, line.h)
    }

    /// Takes `event` for the list at `rect` of `pages`, `chosen` chosen.
    fn play<P: Pages + ?Sized>(
        &mut self,
        event: Event<'_>,
        look: &Look,
        rect: Rect,
        (pages, chosen): (&P, usize),
    ) -> NavIntent {
        let count = pages.count();
        let content = self.rows(look, rect, count).content();
        if self
            .scroll
            .event(event, look, Self::view(look, rect), content)
        {
            // Scrolled under a pointer that stays: the page under it is another one.
            if let Event::Wheel(point, _) = event {
                let rows = self.rows(look, rect, count);
                self.choice.light(Self::under(&rows, look, point));
            }
            return NavIntent::None;
        }
        let rows = self.rows(look, rect, count);
        let under = |point| Self::under(&rows, look, point);
        let seen = |point: (f32, f32)| rows.view.contains(point);
        // A click released on the chevron it went down on shows or folds the pages under it.
        if let Event::Up(point, _) = event
            && let Some(index) = self.choice.pressed()
            && index < count
            && seen(point)
        {
            let page = pages.page(index);
            if let Some(open) = page.fold
                && self
                    .chevron(look, Self::line(&rows, look, index), &page)
                    .contains(point)
            {
                self.choice.let_go();
                return NavIntent::Fold(index, !open);
            }
        }
        if let Event::Key(key @ (Key::Right | Key::Left), _) = event
            && chosen < count
            && let Some(open) = pages.page(chosen).fold
            && open == (key == Key::Left)
        {
            return NavIntent::Fold(chosen, !open);
        }
        // The lines under the view, scrolled away, take no press.
        if let Event::Down(point, _) | Event::Up(point, _) = event
            && !seen(point)
        {
            self.choice.let_go();
            return NavIntent::None;
        }
        match self
            .choice
            .event_under(event, (count, under), chosen, (Key::Down, Key::Up))
        {
            Intent::Chosen(index) => {
                if matches!(event, Event::Key(..)) {
                    let offset = rows.reveal(index);
                    if offset != rows.offset {
                        // Scrolled under a pointer the keys do not know: no page stays lit.
                        self.choice.light(None);
                    }
                    self.scroll.offset = offset;
                }
                NavIntent::Chosen(index)
            }
            _ => NavIntent::None,
        }
    }

    /// Takes `event` for the list at `rect` of `items` (one level), `chosen` chosen; gives
    /// [`Intent::Chosen`] with the line chosen.
    pub fn event(
        &mut self,
        event: Event<'_>,
        look: &Look,
        rect: Rect,
        (items, chosen): (&[Answer<'_>], usize),
    ) -> Intent {
        match self.play(event, look, rect, (items, chosen)) {
            NavIntent::Chosen(index) => Intent::Chosen(index),
            _ => Intent::None,
        }
    }

    /// Takes `event` for the list at `rect` of `pages` (the pages shown, at two levels), `chosen`
    /// chosen; gives [`NavIntent::Chosen`] or [`NavIntent::Fold`].
    pub fn event_pages(
        &mut self,
        event: Event<'_>,
        look: &Look,
        rect: Rect,
        (pages, chosen): (&[NavPage<'_>], usize),
    ) -> NavIntent {
        self.play(event, look, rect, (pages, chosen))
    }

    /// Draws the list at `rect` of `items` (a glyph and a name each), `chosen` chosen: its ground,
    /// the rule at its end, its lines in view; the glyph of each in its color of `tints` (the
    /// color of its kind of document; the color of text past their end) and, at the end of each
    /// line, its count of `counts`, how many things it holds (none past their end).
    pub fn draw_tinted(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (items, chosen): (&[Answer<'_>], usize),
        (tints, counts): (&[Pixel], &[usize]),
    ) {
        self.paint(canvas, (text, look), rect, (items, chosen), (tints, counts));
    }

    /// Draws the list at `rect` of `pages`, `chosen` chosen.
    pub fn draw_pages(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        rect: Rect,
        (pages, chosen): (&[NavPage<'_>], usize),
    ) {
        self.paint(canvas, (text, look), rect, (pages, chosen), (&[], &[]));
    }

    /// Draws the list at `rect` of `pages`, `chosen` chosen, the glyphs in `tints` (the color of
    /// text past their end), the count of `counts` at the end of each line, in figures, muted (no
    /// count past their end), the name cut before it. The line chosen is on the soft accent,
    /// small corners: it says what is shown, not what is pressed.
    fn paint<P: Pages + ?Sized>(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (pages, chosen): (&P, usize),
        (tints, counts): (&[Pixel], &[usize]),
    ) {
        canvas.fill(
            rect.right() - look.edge,
            rect.y,
            look.edge,
            rect.h,
            look.nav_rule,
        );
        let rows = self.rows(look, rect, pages.count());
        let before = paint::clip(canvas, rows.view);
        for index in rows.seen() {
            let line = Self::line(&rows, look, index);
            let page = pages.page(index);
            let greyed = self.greyed == Some(index);
            let ink = if greyed { look.muted } else { look.text };
            if index == chosen {
                // The one ground of what is chosen, across the whole line: the lines stand apart
                // by their gap already.
                paint::chosen(canvas, look, line, look.radius_small);
            } else if self.choice.hover() == Some(index) && !greyed {
                // Under the pointer, the ground of a panel: darker than the window's.
                paint::rounded(canvas, line, look.radius_small, Some(look.panel), None);
            }
            let chevron = self.chevron(look, line, &page);
            let mut x = chevron.x;
            if let Some(open) = page.fold {
                let side = look.glyph_small;
                let top = line.centred_y(side);
                text.icon(canvas, Icon::fold(open), x, top, side, ink);
                x += side + look.gap / HALVES;
            }
            let (icon, label) = page.answer;
            if let Some(icon) = icon {
                let side = look.glyph_row;
                let tint = tints.get(index).copied().unwrap_or(ink);
                text.icon(canvas, icon, x, line.centred_y(side), side, tint);
                x += side + look.gap;
            }
            let mut end = line.right() - self.line_padding(look);
            if let Some(count) = counts.get(index) {
                let written = super::Small::of(&count);
                let figures = Style::Figures;
                let width = text.width(figures, written.as_str());
                let top = text.centred(figures, line.y, line.h);
                text.draw(
                    canvas,
                    (end - width, top),
                    figures,
                    look.muted,
                    written.as_str(),
                );
                end -= width + look.gap;
            }
            let top = text.centred(Style::Row, line.y, line.h);
            let room = (end - x).max(0);
            text.draw_within(canvas, (x, top), Style::Row, ink, label, room, Cut::End);
        }
        canvas.restore(before);
        self.scroll
            .draw(canvas, look, Self::view(look, rect), rows.content());
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_kit::NONE;
    use super::*;

    /// As many pages as can be counted, each the same.
    struct Endless;

    impl Pages for Endless {
        fn count(&self) -> usize {
            usize::MAX
        }

        fn page(&self, _: usize) -> NavPage<'_> {
            NavPage {
                answer: (None, "Page"),
                depth: 0,
                fold: None,
            }
        }
    }

    #[test]
    fn a_click_on_the_chevron_of_a_page_folds_it_and_leaves_it_lit_under_the_pointer() {
        let look = crate::widgets::test_kit::look(1.0);
        let rect = Rect::new(0, 0, 224, 200);
        let pages = [NavPage {
            answer: (None, "Rendu"),
            depth: 0,
            fold: Some(true),
        }];
        let mut nav = NavList::default();
        let line = nav.line_rect(&look, rect, (1, 0));
        let chevron = nav.chevron(&look, line, &pages[0]);
        let at = chevron.middle();
        let mut play = |event| nav.event_pages(event, &look, rect, (&pages, 0));
        play(Event::Move(at, NONE));
        play(Event::Down(at, NONE));
        assert_eq!(play(Event::Up(at, NONE)), NavIntent::Fold(0, false));
        assert_eq!(nav.choice.pressed(), None, "the press let go");
        assert_eq!(nav.choice.hover(), Some(0), "still lit under the pointer");
    }

    /// A line greyed says it leads nowhere under the pointer; the others keep the hand.
    #[test]
    fn a_line_of_a_list_greyed_shows_no_hand() {
        let look = crate::widgets::test_kit::look(1.0);
        let rect = Rect::new(0, 0, 224, 200);
        let nav = NavList::default().with_greyed(1);
        let over = |index| {
            let at = nav.line_rect(&look, rect, (3, index)).middle();
            nav.cursor_at(&look, rect, 3, at)
        };
        assert_ne!(over(1), over(0));
        assert_eq!(over(2), over(0));
    }

    #[test]
    fn a_list_of_pages_scrolled_lights_the_page_under_the_pointer_or_none_by_the_keys() {
        let look = crate::widgets::test_kit::look(1.0);
        let pitch = look.control + look.menu_gap;
        let rect = Rect::new(0, 0, 224, 5 * pitch);
        let page = NavPage {
            answer: (None, "Page"),
            depth: 0,
            fold: None,
        };
        let pages = [page; 20];
        let mut nav = NavList::default();
        let second = nav.line_rect(&look, rect, (20, 1));
        let at = (40.0, (second.y + second.h / 2) as f32);
        nav.event_pages(Event::Move(at, NONE), &look, rect, (&pages, 0));
        assert_eq!(nav.choice.hover(), Some(1));
        // The wheel scrolls a page down under the pointer that stays: the next page is lit.
        nav.event_pages(Event::Wheel(at, pitch as f32), &look, rect, (&pages, 0));
        assert_eq!(nav.scroll.offset, pitch);
        assert_eq!(nav.choice.hover(), Some(2), "after the wheel");
        // The keys walk past the end of the view: it scrolls, and no page stays lit.
        let mut chosen = 0;
        while nav.scroll.offset == pitch {
            let down = Event::Key(Key::Down, NONE);
            if let NavIntent::Chosen(to) = nav.event_pages(down, &look, rect, (&pages, chosen)) {
                chosen = to;
            }
        }
        assert_eq!(nav.choice.hover(), None, "after the keys");
    }

    #[test]
    fn the_pointer_over_a_list_of_pages_measures_the_line_under_it_only() {
        // Walking every page to find the one under the pointer would never end here.
        let look = crate::widgets::test_kit::look(1.0);
        let rect = Rect::new(0, 0, 224, 400);
        let mut nav = NavList::default();
        let pitch = look.control + look.menu_gap;
        let far = 1_000_000_000_000;
        nav.scroll.offset = far * pitch;
        let point = (40.0, (NavList::view(&look, rect).y + 2) as f32);
        nav.play(Event::Move(point, NONE), &look, rect, (&Endless, 0));
        assert_eq!(nav.choice.hover(), usize::try_from(far).ok());
        let cursor = nav.cursor_at(&look, rect, Endless.count(), point);
        assert_eq!(cursor, super::super::Cursor::hand(false));
    }
}
