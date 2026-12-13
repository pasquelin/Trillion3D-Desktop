//! A panel of things to add, by category (the entities to place, the nodes of a graph): the bar
//! with its search on one line, the list of its categories at its end, and the one rule under it;
//! each category a section that folds as the sections of the properties do; each thing a line with
//! a tile, a name and what it does. Every such panel is this one: it is handed its categories and
//! draws nothing of its own.
//!
//! A click lights a line, a second click or Enter takes it. A search opens every section and
//! shows only the lines that hold its words, and the categories that hold one; the arrows walk the
//! lines found from the search; the view follows the line lit. The list at the end of the bar
//! keeps every category or one: the one list of a select, in a surface of its own. A thing that
//! cannot be added yet is greyed: never lit, never taken, stepped over by the arrows; under the
//! pointer it is still named, for its tooltip to say why. Only the lines in view are drawn. What a
//! panel gives says whether it is to be drawn again: nothing when nothing seen changed.

use std::cell::{Ref, RefCell};

use super::found::{Searched, digest, holds, searches};
use super::menu::{Lines, MenuEntry, MenuItem};
use super::paint;
use super::scroll::{Scroller, bounded, most, revealed};
use super::section::FoldShown;
use super::surface::Surface;
use super::tile::{draw_greyed_line, draw_tile_line};
use super::{
    Event, FieldKind, Intent, Key, Look, Rect, SectionHead, SectionSpec, Select, TextField,
    TileSpec,
};
use crate::canvas::Canvas;
use crate::numbers::{HALVES, TWICE};
use crate::text::Text;

/// The things of a panel, by category, read one by one: no list is built for them.
pub trait Catalog {
    /// The count of categories.
    fn categories(&self) -> usize;
    /// The title of the category `category`.
    fn title(&self, category: usize) -> &str;
    /// The count of things in the category `category`.
    fn count(&self, category: usize) -> usize;
    /// The thing `index` of the category `category`.
    fn item(&self, category: usize, index: usize) -> TileSpec<'_>;
    /// Whether the thing `index` of the category `category` can be added now; one that cannot is
    /// greyed. Every thing can, unless the catalog says otherwise.
    fn playable(&self, _category: usize, _index: usize) -> bool {
        true
    }
}

/// What a panel of categories means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShelfIntent {
    /// Nothing to do, and nothing seen changed: no need to draw it again.
    None,
    /// Nothing to do, but what is seen changed (a fold, a scroll, the caret, the light let go):
    /// draw it again.
    Changed,
    /// The search changed: read it with `Shelves::query`.
    Searched,
    /// The thing at the category and the index is lit.
    Lit(usize, usize),
    /// The thing at the category and the index is taken (placed, added).
    Take(usize, usize),
    /// The list of the categories opened: its surface is to be made.
    Opened,
    /// The list of the categories closed with no choice.
    Closed,
    /// The category shown is chosen (`None`: all of them); the list closed.
    Shown(Option<usize>),
}

/// A part of a panel of categories, whose place the tests ask to play on it.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShelfPart {
    /// The search of its bar.
    Search,
    /// The list of the categories at the end of its bar.
    Categories,
    /// The head of the category.
    Head(usize),
    /// The thing at the category and the index.
    Thing(usize, usize),
}

/// A place in the panel: the head of a category, or a thing of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// The head of the category.
    Head(usize),
    /// The thing at the category and the index.
    Item(usize, usize),
}

#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
thread_local! {
    /// The walks through the places of a panel, on this thread: the tests count them.
    pub static WALKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The thing of `place`, if it is one, and where it lies.
fn thing_of(place: Option<(Place, Rect)>) -> Option<((usize, usize), Rect)> {
    match place {
        Some((Place::Item(category, index), at)) => Some(((category, index), at)),
        _ => None,
    }
}

/// The things a search found, each with its category, and what they were found for.
type ThingsFound = (Vec<(usize, usize)>, Option<Searched>);

/// The things a category lists: all of them, or those a search found there.
enum Things<'f> {
    /// Every thing, so many.
    All(usize),
    /// The things found, each with its category.
    Found(&'f [(usize, usize)]),
}

impl<'f> Things<'f> {
    /// The things `category` of `catalog` lists, among `found` during a search.
    fn of(catalog: &dyn Catalog, found: Option<&'f [(usize, usize)]>, category: usize) -> Self {
        match found {
            None => Self::All(catalog.count(category)),
            Some(found) => {
                let start = found.partition_point(|(of, _)| *of < category);
                let end = found.partition_point(|(of, _)| *of <= category);
                Self::Found(&found[start..end])
            }
        }
    }

    /// How many.
    fn count(&self) -> usize {
        match self {
            Self::All(count) => *count,
            Self::Found(found) => found.len(),
        }
    }

    /// The index in its category of the thing at `place` among them.
    fn index(&self, place: usize) -> usize {
        match self {
            Self::All(_) => place,
            Self::Found(found) => found.get(place).map_or(place, |(_, index)| *index),
        }
    }

    /// The place among them of the thing `index` of its category, if listed.
    fn place(&self, index: usize) -> Option<usize> {
        match self {
            Self::All(count) => (index < *count).then_some(index),
            Self::Found(found) => found.binary_search_by_key(&index, |(_, at)| *at).ok(),
        }
    }
}

/// The lines of the list of the categories: all of them first, then each, the one shown ticked.
struct Categories<'c> {
    /// The catalog.
    catalog: &'c dyn Catalog,
    /// The words of the line that keeps all of them.
    all: &'c str,
    /// The line ticked.
    chosen: usize,
}

impl Lines for Categories<'_> {
    fn count(&self) -> usize {
        self.catalog.categories() + 1
    }

    fn entry(&self, index: usize) -> MenuEntry<'_> {
        let label = match index.checked_sub(1) {
            None => self.all,
            Some(category) => self.catalog.title(category),
        };
        MenuEntry::Item(MenuItem {
            tick: Some(index == self.chosen),
            ..MenuItem::new(label)
        })
    }
}

/// What is seen of a panel besides its things: two equal faces draw the same. The thing under the
/// pointer is not in it: a line takes no hover.
type Face = (
    (bool, bool, bool, (usize, usize, usize)),
    Scroller,
    Option<(usize, usize)>,
    u32,
    Select,
);

/// The thing under the pointer of a panel of categories ([`Shelves`]).
#[derive(Clone, Copy, Debug)]
struct Hover {
    /// The thing, by its category and its place in it.
    at: (usize, usize),
    /// Where it lies, as the pointer met it or the panel was last drawn: what its bubble hangs
    /// from.
    rect: Rect,
}

/// Fixed (structure): the categories whose fold a host keeps, a bit each of a word
/// ([`Shelves::folded`]): those past it are never said folded.
const FOLDS_KEPT: usize = u32::BITS as usize;

/// The state of a panel of categories, kept by the caller.
#[derive(Clone, Debug)]
pub struct Shelves {
    /// The search.
    search: TextField,
    /// The head of each category, whether it is open.
    heads: Vec<SectionHead>,
    /// The place of its body and its bar.
    scroll: Scroller,
    /// The thing under the pointer, for its cursor and its bubble: not drawn.
    hover: Option<Hover>,
    /// The point the pointer was last met at, which stays until it moves again: the lines moved
    /// under it (an arrow, a search) are found under it once drawn. Not drawn.
    pointer: Option<(f32, f32)>,
    /// Whether the pointer is over a head, for its cursor: not drawn.
    over_head: bool,
    /// The thing lit.
    lit: Option<(usize, usize)>,
    /// The folds made, counted: a fold is seen.
    folds: u32,
    /// The list of the categories.
    list: Select,
    /// The one category shown, or all of them.
    shown: Option<usize>,
    /// The things found by the search, category by category in their order, and what they were
    /// found for (where the catalog lies, its count of things, the digest of the words): searched
    /// again only when one of them changes, never at each image.
    finds: RefCell<ThingsFound>,
}

impl Shelves {
    /// A panel of `categories` categories, all open, its search holding `capacity` bytes. Off the
    /// images.
    pub fn new(categories: usize, capacity: usize) -> Self {
        Self {
            search: TextField::new(FieldKind::Search, "", capacity),
            heads: vec![SectionHead::new(true); categories],
            scroll: Scroller::default(),
            hover: None,
            pointer: None,
            over_head: false,
            lit: None,
            folds: 0,
            list: Select::default(),
            shown: None,
            finds: RefCell::default(),
        }
    }

    /// Whether its bar still shows a moment after a scroll.
    pub fn lingers(&self) -> bool {
        self.scroll.lingers()
    }

    /// The words searched: what the host keeps of them.
    pub fn query(&self) -> &str {
        self.search.text()
    }

    /// The thing lit: the tests read it.
    #[cfg(test)]
    pub fn lit(&self) -> Option<(usize, usize)> {
        self.lit
    }

    /// The thing under the pointer, greyed or not: the tests read it. A change of it alone
    /// changes nothing seen, and gives no [`ShelfIntent::Changed`].
    #[cfg(test)]
    pub fn hovered(&self) -> Option<(usize, usize)> {
        self.hover.map(|hover| hover.at)
    }

    /// What the pointer looks like over it, of `catalog`: the hand over a head, which folds at a
    /// click; the arrow over a line, which a click lights and a second takes or a drag carries;
    /// not allowed over a thing that cannot be added yet.
    pub fn cursor(&self, catalog: &dyn Catalog) -> super::Cursor {
        match self.hover {
            Some(Hover {
                at: (category, index),
                ..
            }) if !catalog.playable(category, index) => super::Cursor::NotAllowed,
            Some(_) => super::Cursor::Default,
            None if self.over_head => super::Cursor::Pointer,
            None => super::Cursor::Default,
        }
    }

    /// The one category shown, or `None` for all of them.
    pub fn shown(&self) -> Option<usize> {
        self.shown
    }

    /// The bar's search, the list of the categories at its end if `listed`, and the body that
    /// scrolls under the rule, in `rect`.
    fn parts(look: &Look, rect: Rect, listed: bool) -> (Rect, Option<Rect>, Rect) {
        let bar = look.control + TWICE * look.gap;
        let inner = (rect.w - TWICE * look.gap).max(0);
        let list_width = if listed {
            look.category_width.min(inner / HALVES)
        } else {
            0
        };
        let list = listed.then(|| {
            Rect::new(
                rect.x + look.gap + inner - list_width,
                rect.y + look.gap,
                list_width,
                look.control,
            )
        });
        let room = if listed { list_width + look.gap } else { 0 };
        let field = Rect::new(
            rect.x + look.gap,
            rect.y + look.gap,
            (inner - room).max(0),
            look.control,
        );
        let (_, body) = rect.split_top(bar);
        (field, list, body)
    }

    /// Where the list of the categories lies, at the end of the bar of the panel at `rect`: what
    /// a gesture of the host presses.
    pub fn categories_rect(look: &Look, rect: Rect) -> Option<Rect> {
        Self::parts(look, rect, true).1
    }

    /// Where `part` of the panel at `rect` showing `catalog` lies, with the list of its categories
    /// at the end of its bar if `listed`: `None` for a part not shown (a head or a thing out of
    /// view, a category left out, the list without `listed`). A line partly in view reaches past
    /// the body. The tests find every part so.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn part_rect(
        &self,
        look: &Look,
        (rect, listed): (Rect, bool),
        catalog: &dyn Catalog,
        part: ShelfPart,
    ) -> Option<Rect> {
        let (field, list, body) = Self::parts(look, rect, listed);
        let sought = match part {
            ShelfPart::Search => return Some(field),
            ShelfPart::Categories => return list,
            ShelfPart::Head(category) => Place::Head(category),
            ShelfPart::Thing(category, index) => Place::Item(category, index),
        };
        self.place_rect(look, (catalog, body), sought)
    }

    /// The thing under the pointer that cannot be added now, of `catalog`, and where it lies:
    /// what its bubble, which says why, hangs from. Kept with the thing as the pointer met it or
    /// the panel was last drawn, never laid again to be read.
    pub fn greyed_under(&self, catalog: &dyn Catalog) -> Option<((usize, usize), Rect)> {
        self.hover
            .filter(|hover| !catalog.playable(hover.at.0, hover.at.1))
            .map(|hover| (hover.at, hover.rect))
    }

    /// Where `sought` lies in the body at `body` showing `catalog`, if it is shown.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    fn place_rect(
        &self,
        look: &Look,
        (catalog, body): (&dyn Catalog, Rect),
        sought: Place,
    ) -> Option<Rect> {
        let mut found = None;
        self.walk(look, (catalog, body, false), |place, at| {
            if place == sought {
                found = Some(at);
            }
            found.is_some()
        });
        found
    }

    /// Whether a search is on.
    fn searching(&self) -> bool {
        searches(self.search.text())
    }

    /// What its categories show as a whole: what the button of the head of its panel that folds
    /// everything says.
    pub fn fold_shown(&self) -> FoldShown {
        FoldShown::of(&self.heads)
    }

    /// Folds every category while one is open, else opens them all: the button of the head of its
    /// panel.
    pub fn fold_all(&mut self) {
        let open = self.fold_shown() != FoldShown::Open;
        for head in &mut self.heads {
            head.open = open;
        }
        self.folds = self.folds.wrapping_add(1);
    }

    /// Writes `words` in its search, as the host keeps them, when it holds others: the things
    /// found follow at the next drawing.
    pub fn set_query(&mut self, words: &str) {
        if self.search.text() != words {
            self.search.set(words);
        }
    }

    /// The pixels its body is scrolled down: what the host keeps of it.
    pub fn offset(&self) -> i64 {
        self.scroll.offset
    }

    /// Scrolls its body down by `offset` pixels from its top (a place asked from outside: a
    /// command); its drawing keeps it within its end.
    pub fn scroll_to(&mut self, offset: i64) {
        self.scroll.offset = offset.max(0);
    }

    /// How many categories it has.
    pub fn categories(&self) -> usize {
        self.heads.len()
    }

    /// The categories folded, a bit each, the first category's the lowest (a category past the
    /// bits of the word is never said folded): what the host keeps of them.
    pub fn folded(&self) -> u32 {
        self.heads
            .iter()
            .enumerate()
            .take(FOLDS_KEPT)
            .filter(|(_, head)| !head.open)
            .fold(0, |folded, (category, _)| folded | 1 << category)
    }

    /// Folds the categories `folded` says (a bit each, as [`Self::folded`]) and opens the others:
    /// what the host keeps of them, given back. Nothing changes, and no fold is counted, when
    /// they already are so.
    pub fn set_folded(&mut self, folded: u32) {
        if self.folded() == folded {
            return;
        }
        for (category, head) in self.heads.iter_mut().enumerate().take(u32::BITS as usize) {
            head.open = folded & (1 << category) == 0;
        }
        self.folds = self.folds.wrapping_add(1);
    }

    /// Shows the one category `shown`, or all of them with `None`, as its list chooses: what the
    /// host keeps of it, given back. A category past the last shows all.
    pub fn show(&mut self, shown: Option<usize>) {
        self.shown = shown.filter(|category| *category < self.heads.len());
    }

    /// Whether the category `category` shows its things.
    fn open(&self, category: usize) -> bool {
        self.searching() || self.heads.get(category).is_none_or(|head| head.open)
    }

    /// The things of `catalog` found by the search, category by category in their order, searched
    /// again first if the words or the catalog changed; `None` without a search.
    fn finds(&self, catalog: &dyn Catalog) -> Option<Ref<'_, Vec<(usize, usize)>>> {
        let query = self.search.text();
        if !searches(query) {
            return None;
        }
        let things = (0..catalog.categories()).map(|category| catalog.count(category));
        let searched = (
            std::ptr::from_ref(catalog).cast::<()>().addr(),
            things.sum(),
            digest(query),
        );
        if self.finds.borrow().1 != Some(searched)
            && let Ok(mut table) = self.finds.try_borrow_mut()
        {
            let (found, of) = &mut *table;
            found.clear();
            for category in 0..catalog.categories() {
                found.extend(
                    (0..catalog.count(category))
                        .filter(|index| holds(catalog.item(category, *index).title, query))
                        .map(|index| (category, index)),
                );
            }
            *of = Some(searched);
        }
        Ref::filter_map(self.finds.borrow(), |(found, of)| {
            (*of == Some(searched)).then_some(found)
        })
        .ok()
    }

    /// Whether the things of `category` are listed: it is shown, and open.
    fn lists(&self, category: usize) -> bool {
        self.shown.is_none_or(|shown| shown == category) && self.open(category)
    }

    /// Visits the places of `catalog` in `body` from the top, those in view only unless `all`,
    /// until `visit` says to stop; gives the height of them all. The things above the view are
    /// stepped over by their count, not read; a search reads the things it found, not searched
    /// again. A category not shown is left out, and one where the search finds nothing.
    fn walk(
        &self,
        look: &Look,
        (catalog, body, all): (&dyn Catalog, Rect, bool),
        mut visit: impl FnMut(Place, Rect) -> bool,
    ) -> i64 {
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        WALKS.with(|walks| walks.set(walks.get() + 1));
        let finds = self.finds(catalog);
        let found = finds.as_deref().map(Vec::as_slice);
        // The room of the bar, drawn over the lines, kept at their end; the lines set in from the
        // heads at both ends, a space between two of them and under the last.
        let width = (body.w - look.scroll_room).max(0);
        let (start, end) = look.list_inset;
        let (line_x, line_w) = (body.x + start, (width - start - end).max(0));
        let (head, line) = (look.control, look.tile_row.max(1));
        let pitch = line + look.row_gap.max(0);
        let top = body.y - self.scroll.offset;
        let seen = |y: i64, h: i64| all || (top + y + h > body.y && top + y < body.bottom());
        let mut stopped = false;
        let mut y = 0;
        for category in 0..catalog.categories() {
            if self.shown.is_some_and(|shown| shown != category) {
                continue;
            }
            let things = Things::of(catalog, found, category);
            if found.is_some() && things.count() == 0 {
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
            let count = things.count();
            // The lines and the spaces between them, then the space under the last.
            let height = i64::try_from(count)
                .unwrap_or(i64::MAX)
                .saturating_mul(pitch)
                .saturating_sub(if count == 0 { 0 } else { pitch - line })
                .saturating_add(look.section_foot);
            if !stopped {
                let first = if all {
                    0
                } else {
                    usize::try_from((body.y - top - y).max(0) / pitch).unwrap_or(usize::MAX)
                };
                for place in first..count {
                    let at = y + i64::try_from(place).unwrap_or(i64::MAX) * pitch;
                    if !seen(at, line) {
                        // The first line counted may end in the space above the view.
                        if top + at < body.y {
                            continue;
                        }
                        break;
                    }
                    stopped = visit(
                        Place::Item(category, things.index(place)),
                        Rect::new(line_x, top + at, line_w, line),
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

    /// The thing that can be added next to the one lit, or the first (`forward`) or the last when
    /// none is lit: sought from the one lit, the things between read, none other.
    fn next(&self, catalog: &dyn Catalog, forward: bool) -> Option<(usize, usize)> {
        let finds = self.finds(catalog);
        let found = finds.as_deref().map(Vec::as_slice);
        let categories = catalog.categories();
        // The lit thing's category and its place among the things listed there.
        let start = self.lit.and_then(|(category, index)| {
            let place = Things::of(catalog, found, category).place(index)?;
            self.lists(category).then_some((category, place))
        });
        let playable = |category: usize, things: &Things<'_>, place: usize| {
            let index = things.index(place);
            catalog
                .playable(category, index)
                .then_some((category, index))
        };
        if forward {
            let (from, after) = start.map_or((0, 0), |(category, place)| (category, place + 1));
            for category in (from..categories).filter(|category| self.lists(*category)) {
                let things = Things::of(catalog, found, category);
                let first = if category == from { after } else { 0 };
                if let Some(at) =
                    (first..things.count()).find_map(|place| playable(category, &things, place))
                {
                    return Some(at);
                }
            }
        } else {
            let (from, before) = match start {
                Some(start) => start,
                None => (categories.checked_sub(1)?, usize::MAX),
            };
            for category in (0..=from).rev().filter(|category| self.lists(*category)) {
                let things = Things::of(catalog, found, category);
                let end = if category == from {
                    before.min(things.count())
                } else {
                    things.count()
                };
                if let Some(at) = (0..end)
                    .rev()
                    .find_map(|place| playable(category, &things, place))
                {
                    return Some(at);
                }
            }
        }
        start.and(self.lit)
    }

    /// What lies under `point` in the body at `body` showing `catalog`, a head or a thing, and
    /// where.
    fn under(
        &self,
        look: &Look,
        (catalog, body): (&dyn Catalog, Rect),
        point: (f32, f32),
    ) -> Option<(Place, Rect)> {
        let mut under = None;
        self.walk(look, (catalog, body, false), |place, rect| {
            if body.contains(point) && rect.contains(point) {
                under = Some((place, rect));
            }
            under.is_some()
        });
        under
    }

    /// The thing under `point` in the body at `body` showing `catalog`, if a thing is there, and
    /// where it lies.
    fn thing_under(
        &self,
        look: &Look,
        (catalog, body): (&dyn Catalog, Rect),
        point: (f32, f32),
    ) -> Option<((usize, usize), Rect)> {
        thing_of(self.under(look, (catalog, body), point))
    }

    /// Follows `catalog` as it changes: a category added has its head (folded open), and what is
    /// lit or under the pointer is let go when its thing is gone.
    fn follow(&mut self, catalog: &dyn Catalog) {
        let categories = catalog.categories();
        if self.heads.len() < categories {
            // Only when the catalog grows: its heads are made once.
            self.heads.resize(categories, SectionHead::new(true));
        }
        let holds = |at: &(usize, usize)| at.0 < categories && at.1 < catalog.count(at.0);
        self.lit = self.lit.filter(holds);
        self.hover = self.hover.filter(|hover| holds(&hover.at));
    }

    /// The offset that brings the thing `at` wholly into view.
    fn reveal(&self, look: &Look, catalog: &dyn Catalog, body: Rect, at: (usize, usize)) -> i64 {
        let mut place = None;
        let top = body.y - self.scroll.offset;
        let content = self.walk(look, (catalog, body, true), |seen, rect| {
            if seen == Place::Item(at.0, at.1) {
                place = Some(rect.y - top);
            }
            place.is_some()
        });
        let Some(y) = place else {
            return self.scroll.offset;
        };
        let offset = revealed((y, look.tile_row.max(1)), self.scroll.offset, body.h);
        bounded(offset, content, body.h)
    }

    /// What is seen of it besides its things.
    fn face(&self) -> Face {
        (
            self.search.face(),
            self.scroll,
            self.lit,
            self.folds,
            self.list,
        )
    }

    /// The line of the list ticked: 0 for all of them, else the category shown after it.
    fn chosen_line(&self) -> usize {
        self.shown.map_or(0, |category| category + 1)
    }

    /// The lines of the list of the categories of `catalog`, `all` the words of the first.
    fn lines<'c>(&self, catalog: &'c dyn Catalog, all: &'c str) -> Categories<'c> {
        Categories {
            catalog,
            all,
            chosen: self.chosen_line(),
        }
    }

    /// Takes `event` for the panel at `rect` showing `catalog`, with no list of categories: the
    /// tests play it so; the panel plays it with its list ([`Self::event_listed`]).
    #[cfg(test)]
    pub fn event(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        rect: Rect,
        catalog: &dyn Catalog,
    ) -> ShelfIntent {
        let before = self.face();
        let intent = self.play(event, (text, look), (rect, None), catalog);
        self.seen(before, intent)
    }

    /// Takes `event` for the panel at `rect` showing `catalog`, the list of its categories at the
    /// end of its bar (`all` the words of the line that keeps every category): the list opens
    /// there in a surface of its own, whose events go to [`Self::event_surface`].
    pub fn event_listed(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        rect: Rect,
        (catalog, all): (&dyn Catalog, &str),
    ) -> ShelfIntent {
        let before = self.face();
        let intent = self.play(event, (text, look), (rect, Some(all)), catalog);
        self.seen(before, intent)
    }

    /// `intent`, or [`ShelfIntent::Changed`] for nothing to do when what is seen changed since
    /// `before`.
    fn seen(&self, before: Face, intent: ShelfIntent) -> ShelfIntent {
        if intent == ShelfIntent::None && self.face() != before {
            ShelfIntent::Changed
        } else {
            intent
        }
    }

    /// What the list's `intent` means for the panel.
    fn listed(&mut self, intent: Intent) -> ShelfIntent {
        match intent {
            Intent::Opened => ShelfIntent::Opened,
            Intent::Closed => ShelfIntent::Closed,
            Intent::Chosen(line) => {
                self.shown = line.checked_sub(1);
                self.scroll.offset = 0;
                self.lit = None;
                self.hover = None;
                self.pointer = None;
                ShelfIntent::Shown(self.shown)
            }
            _ => ShelfIntent::None,
        }
    }

    /// Gives the pointer's `event` to the heads: to the one under the pointer at its row, if any
    /// (`head`), to the others as away from them, so that a press on one and a release on another
    /// fold neither. A head folded or unfolded is counted.
    fn play_heads(&mut self, event: Event<'_>, look: &Look, head: Option<(usize, Rect)>) {
        // A head is folded by its click alone: no title, no switch.
        let spec = SectionSpec {
            title: "",
            aside: "",
            enable: None,
        };
        for (category, state) in self.heads.iter_mut().enumerate() {
            let row = match head {
                Some((under, row)) if under == category => row,
                _ => Rect::default(),
            };
            if let Intent::Opened | Intent::Closed = state.event(event, row, look, &spec) {
                self.folds = self.folds.wrapping_add(1);
            }
        }
    }

    /// Takes `event` for the panel at `rect` showing `catalog`, with the list of its categories
    /// if `all` (the words of its first line) is given.
    fn play(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        (rect, all): (Rect, Option<&str>),
        catalog: &dyn Catalog,
    ) -> ShelfIntent {
        self.follow(catalog);
        let (field, list, body) = Self::parts(look, rect, all.is_some());
        if let (Some(list), Some(all)) = (list, all) {
            let lines = self.lines(catalog, all);
            let chosen = lines.chosen;
            if self.list.is_open() {
                let intent = self.list.event_lines(event, list, (&lines, chosen));
                return self.listed(intent);
            }
            if let Event::Down(point, _) | Event::Up(point, _) = event
                && list.contains(point)
            {
                let intent = self.list.event_lines(event, list, (&lines, chosen));
                return self.listed(intent);
            }
        }
        let content = self.walk(look, (catalog, body, false), |_, _| false);
        if self.scroll.event(event, look, body, content) {
            // Scrolled under a pointer that stays: the line under it is another one.
            if let Event::Wheel(point, _) = event {
                self.pointer = Some(point);
                self.hover = self
                    .thing_under(look, (catalog, body), point)
                    .map(|(at, rect)| Hover { at, rect });
            }
            return ShelfIntent::None;
        }
        if event == Event::FocusLost {
            self.hover = None;
            self.pointer = None;
            self.over_head = false;
            self.play_heads(event, look, None);
        }
        match event {
            Event::Key(key @ (Key::Up | Key::Down), _) => {
                let Some(at) = self.next(catalog, key == Key::Down) else {
                    return ShelfIntent::None;
                };
                self.lit = Some(at);
                self.scroll.offset = self.reveal(look, catalog, body, at);
                return ShelfIntent::Lit(at.0, at.1);
            }
            Event::Key(Key::Enter, _) if self.lit.is_some() => {
                return match self.lit {
                    Some((category, index)) if catalog.playable(category, index) => {
                        ShelfIntent::Take(category, index)
                    }
                    _ => ShelfIntent::None,
                };
            }
            _ => {}
        }
        match self.search.event(event, field, look, text) {
            Intent::Edited => {
                self.scroll.offset = 0;
                self.lit = None;
                return ShelfIntent::Searched;
            }
            // A press away from the search ends its editing and still plays on the lines.
            _ if event.is_pointer() => {}
            _ => return ShelfIntent::None,
        }
        let (Event::Down(point, _) | Event::Move(point, _) | Event::Up(point, _)) = event else {
            return ShelfIntent::None;
        };
        let under = self.under(look, (catalog, body), point);
        // A head folds on a click released on the head it went down on; none folds while a search
        // holds every section open.
        let head = match under {
            Some((Place::Head(category), row)) if !self.searching() => Some((category, row)),
            _ => None,
        };
        self.play_heads(event, look, head);
        if let Event::Move(..) = event {
            self.over_head = head.is_some();
        }
        let thing = thing_of(under);
        let under = thing.map(|(at, _)| at);
        match event {
            Event::Move(point, _) => {
                self.pointer = Some(point);
                self.hover = thing.map(|(at, rect)| Hover { at, rect });
                ShelfIntent::None
            }
            Event::Down(..) => match under {
                Some(at) if !catalog.playable(at.0, at.1) => ShelfIntent::None,
                Some(at) if self.lit == Some(at) => ShelfIntent::Take(at.0, at.1),
                Some(at) => {
                    self.lit = Some(at);
                    ShelfIntent::Lit(at.0, at.1)
                }
                None => ShelfIntent::None,
            },
            _ => ShelfIntent::None,
        }
    }

    /// What the open list of the categories of `catalog` opens over the content, hanging from
    /// the list at the end of the bar, if it is open; `all` the words of its first line.
    pub fn surface(
        &self,
        (text, look): (&Text, &Look),
        (catalog, all): (&dyn Catalog, &str),
    ) -> Option<Surface> {
        self.list
            .surface_lines((text, look), &self.lines(catalog, all))
    }

    /// Takes `event`, in the pixels of the surface of the list of the categories (`size` large).
    pub fn event_surface(
        &mut self,
        event: Event<'_>,
        look: &Look,
        (catalog, all): (&dyn Catalog, &str),
        size: (i64, i64),
    ) -> ShelfIntent {
        let before = self.face();
        let lines = self.lines(catalog, all);
        let intent = self.list.event_surface_lines(event, look, &lines, size);
        let intent = self.listed(intent);
        self.seen(before, intent)
    }

    /// What the pointer looks like at `point` of the surface of the list of the categories, `size`
    /// large.
    pub fn surface_cursor(
        &self,
        look: &Look,
        (catalog, all): (&dyn Catalog, &str),
        at: ((i64, i64), (f32, f32)),
    ) -> super::Cursor {
        self.list
            .surface_cursor_lines(look, &self.lines(catalog, all), at)
    }

    /// Draws the list of the categories at (0, 0) of the canvas of its surface, `size` large.
    pub fn draw_surface(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (catalog, all): (&dyn Catalog, &str),
        size: (i64, i64),
    ) {
        self.list
            .draw_surface_lines(canvas, (text, look), &self.lines(catalog, all), size);
    }

    /// Draws the panel at `rect` showing `catalog`, with no list of categories, `placeholder` in
    /// its empty search (it says what the search finds): the tests draw it so.
    #[cfg(test)]
    pub fn draw(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        catalog: &dyn Catalog,
        placeholder: &str,
    ) {
        self.paint(canvas, (text, look), (rect, None), catalog, placeholder);
    }

    /// Draws the panel at `rect` showing `catalog`, the list of its categories at the end of its
    /// bar showing the category shown or `all`, `placeholder` in its empty search. Answers the most
    /// pixels its body scrolls down, as laid: its last line at the foot of the body, naught when
    /// all fit (what the host bounds a scroll asked from outside with).
    pub fn draw_listed(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (catalog, all): (&dyn Catalog, &str),
        placeholder: &str,
    ) -> i64 {
        self.paint(
            canvas,
            (text, look),
            (rect, Some(all)),
            catalog,
            placeholder,
        )
    }

    /// Draws the panel at `rect` showing `catalog`, with the list of its categories if `all`;
    /// answers the most pixels its body scrolls down.
    fn paint(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (rect, all): (Rect, Option<&str>),
        catalog: &dyn Catalog,
        placeholder: &str,
    ) -> i64 {
        let (field, list, body) = Self::parts(look, rect, all.is_some());
        self.search.draw(canvas, text, look, field, placeholder);
        if let (Some(list), Some(all)) = (list, all) {
            match self.shown {
                Some(category) => self
                    .list
                    .draw(canvas, text, look, list, catalog.title(category)),
                None => self.list.draw_unchosen(canvas, text, look, list, all),
            }
        }
        SectionHead::draw_rule(canvas, look, rect.split_top(body.y - rect.y).0);
        let searching = self.searching();
        let lit = self.lit;
        let heads = &self.heads;
        let rest = SectionHead::new(true);
        let mut first = true;
        // The thing under the pointer that stays, as drawn: the one whose line holds the point it
        // was last met at, which an arrow or a search may have moved there; where it lies is what
        // its bubble hangs from until the panel is drawn again. Out of view, nothing is.
        let pointer = self.pointer.filter(|&point| body.contains(point));
        let mut hover = None;
        let mut over_head = false;
        let before = paint::clip(canvas, body);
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
                    // A head folds at a click only while no search holds it open.
                    over_head |= !searching && pointer.is_some_and(|point| row.contains(point));
                }
                Place::Item(category, index) => {
                    let at = Some((category, index));
                    if pointer.is_some_and(|point| row.contains(point)) {
                        hover = Some(Hover {
                            at: (category, index),
                            rect: row,
                        });
                    }
                    let spec = catalog.item(category, index);
                    if catalog.playable(category, index) {
                        draw_tile_line(canvas, (text, look), row, &spec, lit == at);
                    } else {
                        draw_greyed_line(canvas, (text, look), row, &spec);
                    }
                }
            }
            first = false;
            false
        });
        self.hover = hover;
        self.over_head = over_head;
        canvas.restore(before);
        self.scroll.draw(canvas, look, body, content);
        most(content, body.h)
    }
}
