//! A panel of things to add, by category (the actors to place, the nodes of a graph): the bar
//! with its search on one line and the one rule under it; each category a section that folds as
//! the sections of the details do; each thing a line with a tile, a name and what it does. Every
//! such panel is this one: it is handed its categories and draws nothing of its own.
//!
//! A click lights a line, a second click or Enter takes it. A search opens every section and
//! shows only the lines that hold its words, and the categories that hold one; the arrows walk the
//! lines found from the search; the view follows the line lit. Only the lines in view are drawn.

use super::combo::holds;
use super::tile::draw_tile_line;
use super::{
    Event, FieldKind, Intent, Key, Look, Rect, ScrollBar, SectionHead, SectionSpec, TextField,
    TileSpec,
};
use crate::canvas::Canvas;
use crate::text::Text;

/// The things of a panel, by category, read one by one: no list is built for them.
pub(crate) trait Catalog {
    /// The count of categories.
    fn categories(&self) -> usize;
    /// The title of the category `category`.
    fn title(&self, category: usize) -> &str;
    /// The count of things in the category `category`.
    fn count(&self, category: usize) -> usize;
    /// The thing `index` of the category `category`.
    fn item(&self, category: usize, index: usize) -> TileSpec<'_>;
}

/// What a panel of categories means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CategoryIntent {
    /// Nothing to do (a fold, a scroll, a hover).
    None,
    /// The search changed: read it with [`CategoryPanel::query`].
    Searched,
    /// The thing at the category and the index is lit.
    Lit(usize, usize),
    /// The thing at the category and the index is taken (placed, added).
    Take(usize, usize),
}

/// A place in the panel: the head of a category, or a thing of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// The head of the category.
    Head(usize),
    /// The thing at the category and the index.
    Item(usize, usize),
}

/// The state of a panel of categories, kept by the caller.
#[derive(Clone, Debug)]
pub(crate) struct CategoryPanel {
    /// The search.
    search: TextField,
    /// The head of each category, whether it is open.
    heads: Vec<SectionHead>,
    /// The pixels its body is scrolled down.
    offset: i64,
    /// The bar of its body.
    bar: ScrollBar,
    /// The thing under the pointer.
    hover: Option<(usize, usize)>,
    /// The thing lit.
    lit: Option<(usize, usize)>,
    /// The head the main button went down on.
    pressed: Option<usize>,
}

impl CategoryPanel {
    /// A panel of `categories` categories, all open, its search holding `capacity` bytes. Off the
    /// images.
    pub(crate) fn new(categories: usize, capacity: usize) -> Self {
        Self {
            search: TextField::new(FieldKind::Search, "", capacity),
            heads: vec![SectionHead::new(true); categories],
            offset: 0,
            bar: ScrollBar::default(),
            hover: None,
            lit: None,
            pressed: None,
        }
    }

    /// The words searched.
    pub(crate) fn query(&self) -> &str {
        self.search.text()
    }

    /// The thing lit.
    pub(crate) fn lit(&self) -> Option<(usize, usize)> {
        self.lit
    }

    /// The bar, its search and the rule under it, and the body that scrolls, in `rect`.
    fn parts(look: &Look, rect: Rect) -> (Rect, Rect) {
        let bar = look.control + 2 * look.gap;
        let field = Rect::new(
            rect.x + look.gap,
            rect.y + look.gap,
            (rect.w - 2 * look.gap).max(0),
            look.control,
        );
        let body = Rect::new(rect.x, rect.y + bar, rect.w, (rect.h - bar).max(0));
        (field, body)
    }

    /// Whether a search is on.
    fn searching(&self) -> bool {
        !self.search.text().trim().is_empty()
    }

    /// Whether the category `category` shows its things.
    fn open(&self, category: usize) -> bool {
        self.searching() || self.heads.get(category).is_none_or(|head| head.open)
    }

    /// Whether the thing `index` of `category` holds the search.
    fn found<C: Catalog + ?Sized>(&self, catalog: &C, category: usize, index: usize) -> bool {
        holds(catalog.item(category, index).title, self.search.text())
    }

    /// Visits the places of `catalog` in `body` from the top, those in view only unless `all`,
    /// until `visit` says to stop; gives the height of them all. Without a search, the things
    /// above the view are stepped over by their count, not read.
    fn walk<C: Catalog + ?Sized>(
        &self,
        look: &Look,
        (catalog, body, all): (&C, Rect, bool),
        mut visit: impl FnMut(Place, Rect) -> bool,
    ) -> i64 {
        let searching = self.searching();
        // The room of the bar, drawn over the lines, kept at their end.
        let width = (body.w - look.scroll_room).max(0);
        let (head, pitch) = (look.control, look.tile_row.max(1));
        let top = body.y - self.offset;
        let seen = |y: i64, h: i64| all || (top + y + h > body.y && top + y < body.bottom());
        let mut stopped = false;
        let mut y = 0;
        for category in 0..catalog.categories() {
            let count = catalog.count(category);
            if searching && !(0..count).any(|index| self.found(catalog, category, index)) {
                continue;
            }
            if !stopped && seen(y, head) {
                let rect = Rect::new(body.x, top + y, width, head);
                stopped = visit(Place::Head(category), rect);
            }
            y += head;
            if !self.open(category) {
                continue;
            }
            if searching {
                for index in (0..count).filter(|index| self.found(catalog, category, *index)) {
                    if !stopped && seen(y, pitch) {
                        let rect = Rect::new(body.x, top + y, width, pitch);
                        stopped = visit(Place::Item(category, index), rect);
                    }
                    y += pitch;
                }
                continue;
            }
            let height = i64::try_from(count)
                .unwrap_or(i64::MAX)
                .saturating_mul(pitch);
            if !stopped {
                let first = if all {
                    0
                } else {
                    usize::try_from((body.y - top - y).max(0) / pitch).unwrap_or(usize::MAX)
                };
                for index in first..count {
                    let at = y + i64::try_from(index).unwrap_or(i64::MAX) * pitch;
                    if !seen(at, pitch) {
                        break;
                    }
                    stopped = visit(
                        Place::Item(category, index),
                        Rect::new(body.x, top + at, width, pitch),
                    );
                    if stopped {
                        break;
                    }
                }
            }
            y = y.saturating_add(height);
        }
        y
    }

    /// The thing next to the one lit, or the first (`forward`) or the last when none is lit.
    fn next<C: Catalog + ?Sized>(
        &self,
        look: &Look,
        catalog: &C,
        body: Rect,
        forward: bool,
    ) -> Option<(usize, usize)> {
        let (mut before, mut found, mut after) = (None, false, None);
        let (mut first, mut last) = (None, None);
        self.walk(look, (catalog, body, true), |place, _| {
            let Place::Item(category, index) = place else {
                return false;
            };
            let at = (category, index);
            first = first.or(Some(at));
            last = Some(at);
            if found && after.is_none() {
                after = Some(at);
            }
            if Some(at) == self.lit {
                found = true;
            } else if !found {
                before = Some(at);
            }
            false
        });
        match (found, forward) {
            (false, true) => first,
            (false, false) => last,
            (true, true) => after.or(self.lit),
            (true, false) => before.or(self.lit),
        }
    }

    /// The offset that brings the thing `at` wholly into view.
    fn reveal<C: Catalog + ?Sized>(
        &self,
        look: &Look,
        catalog: &C,
        body: Rect,
        at: (usize, usize),
    ) -> i64 {
        let mut place = None;
        let top = body.y - self.offset;
        let content = self.walk(look, (catalog, body, true), |seen, rect| {
            if seen == Place::Item(at.0, at.1) {
                place = Some(rect.y - top);
            }
            place.is_some()
        });
        let Some(y) = place else {
            return self.offset;
        };
        let offset = if y < self.offset {
            y
        } else if y + look.tile_row > self.offset + body.h {
            y + look.tile_row - body.h
        } else {
            self.offset
        };
        offset.clamp(0, (content - body.h).max(0))
    }

    /// Takes `event` for the panel at `rect` showing `catalog`.
    pub(crate) fn event<C: Catalog + ?Sized>(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        rect: Rect,
        catalog: &C,
    ) -> CategoryIntent {
        let (field, body) = Self::parts(look, rect);
        let content = self.walk(look, (catalog, body, false), |_, _| false);
        self.offset = self.offset.clamp(0, (content - body.h).max(0));
        let scroll = (content as f64, self.offset as f64);
        if let Intent::Scrolled(place) = self.bar.event(event, look, body, scroll) {
            self.offset = place.round() as i64;
            return CategoryIntent::None;
        }
        if self.bar.holds() {
            return CategoryIntent::None;
        }
        match event {
            Event::Key(key @ (Key::Up | Key::Down), _) => {
                let Some(at) = self.next(look, catalog, body, key == Key::Down) else {
                    return CategoryIntent::None;
                };
                self.lit = Some(at);
                self.offset = self.reveal(look, catalog, body, at);
                return CategoryIntent::Lit(at.0, at.1);
            }
            Event::Key(Key::Enter, _) if self.lit.is_some() => {
                return self.lit.map_or(CategoryIntent::None, |(category, index)| {
                    CategoryIntent::Take(category, index)
                });
            }
            _ => {}
        }
        match self.search.event(event, field, look, text) {
            Intent::Edited => {
                self.offset = 0;
                self.lit = None;
                return CategoryIntent::Searched;
            }
            // A press away from the search ends its editing and still plays on the lines.
            _ if event.is_pointer() => {}
            _ => return CategoryIntent::None,
        }
        if !event.is_pointer() {
            return CategoryIntent::None;
        }
        let (Event::Down(point, _) | Event::Move(point, _) | Event::Up(point, _)) = event else {
            return CategoryIntent::None;
        };
        let mut under = None;
        self.walk(look, (catalog, body, false), |place, rect| {
            if body.contains(point) && rect.contains(point) {
                under = Some(place);
            }
            under.is_some()
        });
        // A head folds on a click released on the head it went down on; none folds while a search
        // holds every section open.
        let head = match under {
            Some(Place::Head(category)) if !self.searching() => Some(category),
            _ => None,
        };
        match event {
            Event::Down(..) => self.pressed = head,
            Event::Up(..) => {
                if let Some(category) = self.pressed.take().filter(|down| Some(*down) == head)
                    && let Some(head) = self.heads.get_mut(category)
                {
                    head.open = !head.open;
                }
            }
            _ => {}
        }
        let under = match under {
            Some(Place::Item(category, index)) => Some((category, index)),
            _ => None,
        };
        match event {
            Event::Move(..) => {
                self.hover = under;
                CategoryIntent::None
            }
            Event::Down(..) => match under {
                Some(at) if self.lit == Some(at) => CategoryIntent::Take(at.0, at.1),
                Some(at) => {
                    self.lit = Some(at);
                    CategoryIntent::Lit(at.0, at.1)
                }
                None => CategoryIntent::None,
            },
            _ => CategoryIntent::None,
        }
    }

    /// Draws the panel at `rect` showing `catalog`, `placeholder` in its empty search (it says what
    /// the search finds).
    pub(crate) fn draw<C: Catalog + ?Sized>(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        catalog: &C,
        placeholder: &str,
    ) {
        let (field, body) = Self::parts(look, rect);
        self.search.draw(canvas, text, look, field, placeholder);
        SectionHead::draw_rule(
            canvas,
            look,
            Rect::new(rect.x, rect.y, rect.w, body.y - rect.y),
        );
        let searching = self.searching();
        let (hover, lit) = (self.hover, self.lit);
        let heads = &self.heads;
        let rest = SectionHead::new(true);
        let mut first = true;
        let content = self.walk(look, (catalog, body, false), |place, row| {
            match place {
                Place::Head(category) => {
                    if !first {
                        // The rule under the section above.
                        SectionHead::draw_rule(
                            canvas,
                            look,
                            Rect::new(row.x, row.y - look.edge, row.w, look.edge),
                        );
                    }
                    let mut head = heads.get(category).copied().unwrap_or(rest);
                    head.open |= searching;
                    let spec = SectionSpec {
                        title: catalog.title(category),
                        aside: "",
                        enable: None,
                    };
                    head.draw(canvas, text, look, row, &spec);
                }
                Place::Item(category, index) => {
                    let at = Some((category, index));
                    let spec = catalog.item(category, index);
                    draw_tile_line(canvas, (text, look), row, &spec, (lit == at, hover == at));
                }
            }
            first = false;
            false
        });
        self.bar
            .draw(canvas, look, body, (content as f64, self.offset as f64));
    }
}
