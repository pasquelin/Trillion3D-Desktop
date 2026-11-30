//! A trail of folders (crumbs): each a word that opens its folder, underlined under the pointer,
//! the last (where one is) in the color of the text, a small chevron between them; when the trail
//! is wider than its room, its start gives way to an ellipsis.

use std::cell::OnceCell;

use super::choice::Choice;
use super::{Event, Intent, Key, Look, Rect};
use crate::canvas::Canvas;
use crate::icons::Icon;
use crate::text::{Cut, Style, Text};

/// The state of a trail, kept by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Crumbs {
    /// The engine of the words (none of them is chosen).
    choice: Choice,
}

impl Crumbs {
    /// What the pointer looks like over it: the hand, each folder opening by a click.
    pub(crate) fn cursor(&self) -> super::Cursor {
        super::Cursor::hand(false)
    }

    /// The width of a chevron and its spaces.
    fn joint(look: &Look) -> i64 {
        look.glyph_small + look.gap
    }

    /// The first item of `items` shown in `rect` (those before it give way to an ellipsis).
    fn first(text: &Text, look: &Look, rect: Rect, items: &[&str]) -> usize {
        let ellipsis = text.width(Style::Row, text.ellipsis()) + Self::joint(look);
        let mut width = 0;
        for (index, item) in items.iter().enumerate().rev() {
            let joint = if index + 1 < items.len() {
                Self::joint(look)
            } else {
                0
            };
            width += text.width(Style::Row, item) + joint;
            let room = if index == 0 {
                rect.w
            } else {
                rect.w - ellipsis
            };
            if width > room {
                return (index + 1).min(items.len() - 1);
            }
        }
        0
    }

    /// The place of the item `index` of `items` in `rect` whose first item shown is `first`; empty
    /// when it gives way.
    fn place(
        text: &Text,
        look: &Look,
        (rect, first): (Rect, usize),
        items: &[&str],
        index: usize,
    ) -> Rect {
        if index < first {
            return Rect::new(rect.x, rect.y, 0, 0);
        }
        let mut x = rect.x;
        if first > 0 {
            x += text.width(Style::Row, text.ellipsis()) + Self::joint(look);
        }
        for item in &items[first..index] {
            x += text.width(Style::Row, item) + Self::joint(look);
        }
        Self::within(rect, x, text.width(Style::Row, items[index]))
    }

    /// The place of an item `width` wide from `x` in the trail at `rect`, cut at its end: an item
    /// wider than the room left never reaches past the trail.
    fn within(rect: Rect, x: i64, width: i64) -> Rect {
        Rect::new(x, rect.y, width.min(rect.right() - x).max(0), rect.h)
    }

    /// Takes `event` for the trail at `rect` of `items`; gives [`Intent::Chosen`] with the folder
    /// to open (never the last: one is already there).
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        rect: Rect,
        items: &[&str],
    ) -> Intent {
        let count = items.len().saturating_sub(1);
        // Measured once, and only for an event that asks where the items lie.
        let first = OnceCell::new();
        let place = |index| {
            let first = *first.get_or_init(|| Self::first(text, look, rect, items));
            Self::place(text, look, (rect, first), items, index)
        };
        // None is chosen: the count stands for none.
        self.choice
            .event(event, (count, place), count, (Key::Right, Key::Left))
    }

    /// Draws the trail at `rect` of `items`.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        rect: Rect,
        items: &[&str],
    ) {
        let style = Style::Row;
        let top = text.centred(style, rect.y, rect.h);
        let first = Self::first(text, look, rect, items);
        let chevron = |canvas: &mut Canvas, x: i64| {
            let side = look.glyph_small;
            text.icon(
                canvas,
                Icon::ChevronRight,
                x + look.gap / 2,
                rect.y + (rect.h - side) / 2,
                side,
                look.muted,
            );
        };
        // Where the next item starts, the places laid one after the other as `place` lays them.
        let mut x = rect.x;
        if first > 0 {
            let ellipsis = text.ellipsis();
            let end = text.draw(canvas, (rect.x, top), style, look.muted, ellipsis);
            chevron(canvas, end);
            x += text.width(style, ellipsis) + Self::joint(look);
        }
        for (index, item) in items.iter().enumerate().skip(first) {
            let place = Self::within(rect, x, text.width(style, item));
            x = place.right() + Self::joint(look);
            let last = index + 1 == items.len();
            let lit = self.choice.hover() == Some(index) && !last;
            let ink = if last || lit { look.text } else { look.muted };
            let end = text.draw_within(canvas, (place.x, top), style, ink, item, place.w, Cut::End);
            if lit {
                canvas.fill(
                    place.x,
                    top + text.ascent(style) + look.edge,
                    end - place.x,
                    look.edge,
                    ink,
                );
            }
            if !last {
                chevron(canvas, place.right());
            }
        }
    }
}
