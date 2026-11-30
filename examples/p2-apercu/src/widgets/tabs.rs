//! A band of tabs, written once for the tabs of documents and the tabs of a window.
//!
//! Tabs of documents: a band 40 points high on the panel, a gutter at its start; only the visible
//! tab has a ground (raised in the group that has the focus, the surface in another), the others
//! are clear and take the surface under the pointer; its text in the color of text, the others
//! muted; corners of 6, a margin of 6 down and 2 across, a padding of 4. Its button that closes is
//! a disc of 18, shown under the pointer only (a mark always there would compete with the name),
//! raised under the pointer; a document not saved shows a dot in its place.
//!
//! Tabs of a window: the chosen one filled with the accent, its ink the color on it; the others
//! take the surface under the pointer.
//!
//! A click on a tab chooses it; on its button, closes it; a right click asks for its menu.

use super::choice::{Answer, Choice};
use super::name::draw_unsaved_mark;
use super::pointer::Pointer;
use super::scroll::{Rows, Scroller};
use super::{Event, Intent, Key, Look, Rect, paint};
use crate::canvas::Canvas;
use crate::icons::{self, Icon};
use crate::text::{Cut, Style, Text};

/// A tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tab<'a> {
    /// Its name.
    pub(crate) label: &'a str,
    /// Its glyph, if any.
    pub(crate) icon: Option<Icon>,
    /// Whether its document is not saved.
    pub(crate) unsaved: bool,
    /// Whether it can be closed.
    pub(crate) closable: bool,
}

/// The kind of a band of tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabKind {
    /// The tabs of documents, of a group that has the focus or not.
    Documents {
        /// Whether its group has the focus.
        focused: bool,
    },
    /// The tabs of a window.
    Window,
}

/// What a band of tabs means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabIntent {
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TabStrip {
    /// The tab under the pointer, and whether the pointer is over its button.
    hover: Option<(usize, bool)>,
    /// The tab the main button went down on, and whether on its button.
    down: Option<(usize, bool)>,
    /// The pointer over the band.
    pointer: Pointer,
}

/// Where a tab lies, and its button.
#[derive(Clone, Copy, Debug)]
struct Place {
    /// The tab.
    tab: Rect,
    /// Its button, if it can be closed.
    close: Option<Rect>,
}

impl TabStrip {
    /// The place of each tab of `tabs` in the band at `band`, one after the other.
    fn places<'t>(
        text: &'t Text,
        look: &'t Look,
        band: Rect,
        tabs: &'t [Tab<'t>],
    ) -> impl Iterator<Item = (usize, Place)> + 't {
        let (down, across) = look.tab_margin;
        let mut x = band.x + look.gutter;
        tabs.iter().enumerate().map(move |(index, tab)| {
            let glyph = tab.icon.map_or(0, |_| look.glyph_row + look.gap / 2);
            let close = if tab.closable {
                look.gap / 2 + look.tab_close
            } else {
                0
            };
            let width = 2 * look.tab_padding + glyph + text.width(Style::Row, tab.label) + close;
            let rect = Rect::new(x + across, band.y + down, width, band.h - 2 * down);
            x = rect.right() + across;
            let close = tab.closable.then(|| {
                Rect::new(
                    rect.right() - look.tab_padding - look.tab_close,
                    rect.y + (rect.h - look.tab_close) / 2,
                    look.tab_close,
                    look.tab_close,
                )
            });
            (index, Place { tab: rect, close })
        })
    }

    /// The tab of `tabs` under `point`, and whether over its button.
    fn under(
        text: &Text,
        look: &Look,
        band: Rect,
        tabs: &[Tab<'_>],
        point: (f32, f32),
    ) -> Option<(usize, bool)> {
        Self::places(text, look, band, tabs)
            .find(|(_, place)| place.tab.contains(point))
            .map(|(index, place)| {
                (
                    index,
                    place.close.is_some_and(|close| close.contains(point)),
                )
            })
    }

    /// Takes `event` for the band at `band` of `tabs`.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        band: Rect,
        tabs: &[Tab<'_>],
    ) -> TabIntent {
        self.pointer.click(event, band);
        match event {
            Event::Move(point, _) => {
                self.hover = Self::under(text, look, band, tabs, point);
                TabIntent::None
            }
            Event::Down(point, _) => {
                self.down = Self::under(text, look, band, tabs, point);
                match self.down {
                    Some((index, false)) => TabIntent::Choose(index),
                    _ => TabIntent::None,
                }
            }
            Event::Up(point, _) => {
                match (self.down.take(), Self::under(text, look, band, tabs, point)) {
                    (Some((index, true)), Some((under, true))) if index == under => {
                        TabIntent::Close(index)
                    }
                    _ => TabIntent::None,
                }
            }
            Event::Secondary(point, _) => match Self::under(text, look, band, tabs, point) {
                Some((index, _)) => TabIntent::Menu(index, (point.0 as i64, point.1 as i64)),
                None => TabIntent::None,
            },
            Event::FocusLost => {
                self.down = None;
                TabIntent::None
            }
            _ => TabIntent::None,
        }
    }

    /// Draws the band at `band` of `tabs` of `kind`, the tab `chosen` visible.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        (band, kind): (Rect, TabKind),
        (tabs, chosen): (&[Tab<'_>], usize),
    ) {
        if matches!(kind, TabKind::Documents { .. }) {
            canvas.fill(band.x, band.y, band.w, band.h, look.panel);
        }
        for (index, place) in Self::places(text, look, band, tabs) {
            let tab = &tabs[index];
            let is_chosen = index == chosen;
            let hovered = self.hover.is_some_and(|(over, _)| over == index);
            let (ground, ink) = match (kind, is_chosen) {
                (TabKind::Documents { focused }, true) => (
                    Some(if focused { look.elevated } else { look.surface }),
                    look.text,
                ),
                (TabKind::Window, true) => (Some(look.accent), look.accent_content),
                (_, false) => (hovered.then_some(look.surface), look.muted),
            };
            if let Some(ground) = ground {
                paint::rounded(canvas, place.tab, look.radius_middle, Some(ground), None);
            }
            let mut x = place.tab.x + look.tab_padding;
            if let Some(icon) = tab.icon {
                let side = look.glyph_row;
                icons::draw(
                    canvas,
                    icon,
                    x,
                    place.tab.y + (place.tab.h - side) / 2,
                    side,
                    ink,
                );
                x += side + look.gap / 2;
            }
            let end = place
                .close
                .map_or(place.tab.right() - look.tab_padding, |close| {
                    close.x - look.gap / 2
                });
            let top = text.centred(Style::Row, place.tab.y, place.tab.h);
            text.draw_within(
                canvas,
                (x, top),
                Style::Row,
                ink,
                tab.label,
                (end - x).max(0),
                Cut::End,
            );
            let Some(close) = place.close else {
                continue;
            };
            let center = (
                close.x as f32 + close.w as f32 / 2.0,
                close.y as f32 + close.h as f32 / 2.0,
            );
            if hovered {
                if self.hover == Some((index, true)) {
                    paint::disc(canvas, center, close.w as f32 / 2.0, look.elevated);
                }
                let side = look.glyph_small;
                icons::draw(
                    canvas,
                    Icon::Close,
                    close.x + (close.w - side) / 2,
                    close.y + (close.h - side) / 2,
                    side,
                    ink,
                );
            } else if tab.unsaved {
                draw_unsaved_mark(canvas, look, center);
            }
        }
    }
}

/// A page of the list of categories of a window: its glyph and its name, its level (0 a page, 1
/// a page under another), and whether it holds pages under it, open or folded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NavPage<'a> {
    /// Its glyph and its name.
    pub(crate) answer: Answer<'a>,
    /// Its level.
    pub(crate) depth: usize,
    /// Whether pages lie under it, and whether they are shown.
    pub(crate) fold: Option<bool>,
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
pub(crate) enum NavIntent {
    /// Nothing to do.
    None,
    /// The page at the index is chosen.
    Chosen(usize),
    /// The pages under the page at the index are shown (`true`) or folded.
    Fold(usize, bool),
}

/// A list of categories at the start of a window (its navigation): lines the height of a control,
/// a glyph and a name each, the chosen one filled with the accent, the others taking the surface
/// under the pointer; the arrows move the choice when it has the focus (the one engine of
/// [`Choice`]). Its pages may hold pages under them, shown or folded by the chevron before them
/// (Right and Left too); a list longer than its room scrolls, the page walked to kept in view.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct NavList {
    /// The engine.
    choice: Choice,
    /// Its place and its bar.
    scroll: Scroller,
}

impl NavList {
    /// The view of the lines of the list at `rect`, inside its padding and its rule.
    fn view(look: &Look, rect: Rect) -> Rect {
        let inset = look.nav.1;
        Rect::new(
            rect.x + inset,
            rect.y + inset,
            (rect.w - 2 * inset - look.edge).max(0),
            (rect.h - 2 * inset).max(0),
        )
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

    /// The chevron of the page `page` on the line `line`.
    fn chevron(look: &Look, line: Rect, page: &NavPage<'_>) -> Rect {
        let depth = i64::try_from(page.depth).unwrap_or(0);
        let x = line.x + look.field_padding + depth * look.indent;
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
            return NavIntent::None;
        }
        let rows = self.rows(look, rect, count);
        let place = |index| Self::line(&rows, look, index);
        let seen = |point: (f32, f32)| rows.view.contains(point);
        // A click released on the chevron it went down on shows or folds the pages under it.
        if let Event::Up(point, _) = event
            && let Some(index) = self.choice.pressed()
            && index < count
            && seen(point)
        {
            let page = pages.page(index);
            if let Some(open) = page.fold
                && Self::chevron(look, place(index), &page).contains(point)
            {
                self.choice.event(
                    Event::FocusLost,
                    (count, place),
                    chosen,
                    (Key::Down, Key::Up),
                );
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
        let event = match event {
            Event::Down(point, _) | Event::Up(point, _) if !seen(point) => Event::FocusLost,
            other => other,
        };
        match self
            .choice
            .event(event, (count, place), chosen, (Key::Down, Key::Up))
        {
            Intent::Chosen(index) => {
                if matches!(event, Event::Key(..)) {
                    self.scroll.offset = rows.reveal(index);
                }
                NavIntent::Chosen(index)
            }
            _ => NavIntent::None,
        }
    }

    /// Takes `event` for the list at `rect` of `items` (one level), `chosen` chosen; gives
    /// [`Intent::Chosen`] with the line chosen.
    pub(crate) fn event(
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
    pub(crate) fn event_pages(
        &mut self,
        event: Event<'_>,
        look: &Look,
        rect: Rect,
        (pages, chosen): (&[NavPage<'_>], usize),
    ) -> NavIntent {
        self.play(event, look, rect, (pages, chosen))
    }

    /// Draws the list at `rect` of `items` (a glyph and a name each), `chosen` chosen: its ground,
    /// the rule at its end, its lines in view.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        rect: Rect,
        (items, chosen): (&[Answer<'_>], usize),
    ) {
        self.paint(canvas, (text, look), rect, (items, chosen));
    }

    /// Draws the list at `rect` of `pages`, `chosen` chosen.
    pub(crate) fn draw_pages(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        rect: Rect,
        (pages, chosen): (&[NavPage<'_>], usize),
    ) {
        self.paint(canvas, (text, look), rect, (pages, chosen));
    }

    /// Draws the list at `rect` of `pages`, `chosen` chosen.
    fn paint<P: Pages + ?Sized>(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (pages, chosen): (&P, usize),
    ) {
        canvas.fill(
            rect.right() - look.edge,
            rect.y,
            look.edge,
            rect.h,
            look.border,
        );
        let rows = self.rows(look, rect, pages.count());
        let before = paint::clip(canvas, rows.view);
        for index in rows.seen() {
            let line = Self::line(&rows, look, index);
            let page = pages.page(index);
            let (ground, ink) = if index == chosen {
                (Some(look.accent), look.accent_content)
            } else {
                let lit = self.choice.hover() == Some(index);
                (lit.then_some(look.surface), look.text)
            };
            if let Some(ground) = ground {
                paint::rounded(canvas, line, look.radius_middle, Some(ground), None);
            }
            let chevron = Self::chevron(look, line, &page);
            let mut x = chevron.x;
            if let Some(open) = page.fold {
                let icon = if open {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronRight
                };
                let side = look.glyph_small;
                icons::draw(canvas, icon, x, line.y + (line.h - side) / 2, side, ink);
                x += side + look.gap / 2;
            }
            let (icon, label) = page.answer;
            if let Some(icon) = icon {
                let side = look.glyph_row;
                icons::draw(canvas, icon, x, line.y + (line.h - side) / 2, side, ink);
                x += side + look.gap;
            }
            let top = text.centred(Style::Row, line.y, line.h);
            let room = (line.right() - look.field_padding - x).max(0);
            text.draw_within(canvas, (x, top), Style::Row, ink, label, room, Cut::End);
        }
        canvas.restore(before);
        self.scroll
            .draw(canvas, look, Self::view(look, rect), rows.content());
    }
}
