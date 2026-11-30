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

use super::pointer::Pointer;
use super::{Event, Look, Rect, paint};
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
                paint::disc(
                    canvas,
                    center,
                    look.modified_mark as f32 / 2.0,
                    look.warning,
                );
            }
        }
    }
}

/// A list of categories at the start of a window (its navigation): lines the height of a control,
/// a glyph and a name each, the chosen one filled with the accent, the others taking the surface
/// under the pointer; the arrows move the choice when it has the focus.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct NavList {
    /// The line under the pointer.
    hover: Option<usize>,
    /// The line the main button went down on.
    down: Option<usize>,
}

impl NavList {
    /// The line at `index` of the list at `rect`.
    fn line(look: &Look, rect: Rect, index: usize) -> Rect {
        let index = i64::try_from(index).unwrap_or(i64::MAX);
        let inset = look.nav.1;
        Rect::new(
            rect.x + inset,
            rect.y + inset + index * (look.control + look.menu_gap),
            rect.w - 2 * inset - look.edge,
            look.control,
        )
    }

    /// The line of the `count` lines under `point`.
    fn under(look: &Look, rect: Rect, count: usize, point: (f32, f32)) -> Option<usize> {
        (0..count).find(|index| Self::line(look, rect, *index).contains(point))
    }

    /// Takes `event` for the list at `rect` of `items`, `chosen` chosen; gives
    /// [`super::Intent::Chosen`] with the line chosen.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        look: &Look,
        rect: Rect,
        (items, chosen): (&[(Option<Icon>, &str)], usize),
    ) -> super::Intent {
        let count = items.len();
        match event {
            Event::Move(point, _) => {
                self.hover = Self::under(look, rect, count, point);
                super::Intent::None
            }
            Event::Down(point, _) => {
                self.down = Self::under(look, rect, count, point);
                super::Intent::None
            }
            Event::Up(point, _) => {
                match (self.down.take(), Self::under(look, rect, count, point)) {
                    (Some(down), Some(up)) if down == up => super::Intent::Chosen(up),
                    _ => super::Intent::None,
                }
            }
            Event::Key(super::Key::Down, _) if chosen + 1 < count => {
                super::Intent::Chosen(chosen + 1)
            }
            Event::Key(super::Key::Up, _) if chosen > 0 => super::Intent::Chosen(chosen - 1),
            _ => super::Intent::None,
        }
    }

    /// Draws the list at `rect` of `items` (a glyph and a name each), `chosen` chosen: its ground,
    /// the rule at its end, its lines.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        rect: Rect,
        (items, chosen): (&[(Option<Icon>, &str)], usize),
    ) {
        canvas.fill(
            rect.right() - look.edge,
            rect.y,
            look.edge,
            rect.h,
            look.border,
        );
        for (index, (icon, label)) in items.iter().enumerate() {
            let line = Self::line(look, rect, index);
            let (ground, ink) = if index == chosen {
                (Some(look.accent), look.accent_content)
            } else {
                (
                    self.hover
                        .filter(|over| *over == index)
                        .map(|_| look.surface),
                    look.text,
                )
            };
            if let Some(ground) = ground {
                paint::rounded(canvas, line, look.radius_middle, Some(ground), None);
            }
            let mut x = line.x + look.field_padding;
            if let Some(icon) = icon {
                let side = look.glyph_row;
                icons::draw(canvas, *icon, x, line.y + (line.h - side) / 2, side, ink);
                x += side + look.gap;
            }
            let top = text.centred(Style::Row, line.y, line.h);
            text.draw_within(
                canvas,
                (x, top),
                Style::Row,
                ink,
                label,
                (line.right() - look.field_padding - x).max(0),
                Cut::End,
            );
        }
    }
}
