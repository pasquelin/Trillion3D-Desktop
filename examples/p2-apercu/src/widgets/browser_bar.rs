//! The bar of a collection (the content browser, the tree of the scene, a library): on one line,
//! never stacked, the search, then at its end the caller's own tools of the end (the content
//! browser's eye), the order, the two buttons of icons and of a list, and the two buttons that
//! make the tiles smaller and larger (hidden in a list, which has no tiles to size; a collection
//! that shows only one way has neither the views nor the sizes). Under the title of a side panel
//! the search takes the room left and nothing folds; in the title of a panel of the bottom band
//! it keeps one width, shrinking to a least one, and when the room is short, the order and the
//! sizes fold first into the menu « ⋯ », then the caller's tools of the end give way, then the
//! views fold.

use super::menu::{Choices, Level, Lines};
use super::surface::Surface;
use super::{
    ButtonState, Event, FieldKind, Intent, Look, MenuButton, MenuEntry, MenuItem, Rect, TextField,
    ToolButton, ToolHost,
};
use crate::canvas::Canvas;
use crate::icons::Icon;
use crate::text::Text;

/// Where a bar lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BarLay {
    /// A line of its own under the title of a side panel: the search takes the room left, and
    /// nothing folds.
    Inline,
    /// In the title of a panel of the bottom band: the search keeps one width.
    Header,
}

/// What a bar shows of its collection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BarView<'a> {
    /// Whether the collection may be shown as icons or as a list: the switch, and the sizes of
    /// its tiles. A collection shown one way only (a tree) has neither.
    pub(crate) display: bool,
    /// Whether the collection shows icons (else a list).
    pub(crate) grid: bool,
    /// The side of a tile.
    pub(crate) tile: i64,
    /// The names of the orders, from the table of labels.
    pub(crate) orders: &'a [&'a str],
    /// The order in force.
    pub(crate) order: usize,
    /// The count of the caller's own tools at the end of the bar, before its order (the content
    /// browser's eye): the bar keeps their places ([`BarPart::End`]), the caller draws them.
    pub(crate) ends: usize,
}

/// The words of a bar, from the table of labels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BarWords<'a> {
    /// What the search finds, shown while it is empty.
    pub(crate) search: &'a str,
    /// Icons, and list: the two answers of the switch, as the menu « ⋯ » writes them.
    pub(crate) views: (&'a str, &'a str),
    /// Smaller tiles, and larger: as the menu « ⋯ » writes them.
    pub(crate) sizes: (&'a str, &'a str),
}

/// What a bar means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BarIntent {
    /// Nothing to do.
    None,
    /// The search changed: read it with [`BrowserBar::query`].
    Searched,
    /// Icons (`true`) or a list.
    View(bool),
    /// The order at the index.
    Order(usize),
    /// The tiles take this side.
    Tile(i64),
}

/// A part of a bar, whose place a caller asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BarPart {
    /// The search.
    Search,
    /// The button of the order.
    Order,
    /// The caller's own tool of the end at the index.
    End(usize),
    /// The button of icons (`true`) or of a list: the tests find them so.
    #[cfg(test)]
    View(bool),
    /// The button of smaller tiles: the tests find it so.
    #[cfg(test)]
    Smaller,
    /// The button of larger tiles: the tests find it so.
    #[cfg(test)]
    Larger,
    /// The menu « ⋯ »: the tests find it so.
    #[cfg(test)]
    More,
}

/// What is seen of a bar besides what it shows: its search, its buttons, its menus.
type BarFace = (
    (bool, bool, bool, (usize, usize, usize)),
    MenuButton,
    [ButtonState; 2],
    [ButtonState; 2],
    MenuButton,
);

/// What is folded into the menu « ⋯ », or given way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Folds {
    /// The order and the sizes.
    first: bool,
    /// The caller's tools of the end, which give way.
    ends: bool,
    /// The views.
    view: bool,
}

/// Where the parts of a bar lie; `None` for a part folded or hidden.
#[derive(Clone, Copy, Debug)]
struct Parts {
    search: Rect,
    /// The first of the caller's tools of the end; the others follow it a gap apart.
    ends: Option<Rect>,
    order: Option<Rect>,
    /// The buttons of icons and of a list.
    views: Option<[Rect; 2]>,
    sizes: Option<[Rect; 2]>,
    more: Option<Rect>,
    folds: Folds,
}

/// The glyphs of the buttons of icons and of a list.
const VIEWS: [Icon; 2] = [Icon::GridView, Icon::ListView];

/// The lines of the menu « ⋯ »: what folded into it, in the order of the bar, read one by one.
struct Folded<'a> {
    /// What the bar shows.
    view: &'a BarView<'a>,
    /// Its words.
    words: &'a BarWords<'a>,
    /// What folded.
    folds: Folds,
    /// The least and the greatest side of a tile.
    bounds: (i64, i64),
}

/// A line of the menu « ⋯ ».
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fold {
    /// The order at the index.
    Order(usize),
    /// A rule between two groups.
    Rule,
    /// Smaller (`false`) or larger tiles.
    Size(bool),
    /// Icons (`true`) or a list.
    View(bool),
}

impl<'a> BarView<'a> {
    /// The name of the order in force.
    fn order_label(&self) -> &'a str {
        self.orders.get(self.order).copied().unwrap_or("")
    }

    /// Whether the switch between icons and list shows.
    fn switches(&self) -> bool {
        self.display
    }

    /// Whether the buttons of the sizes of the tiles show: icons shown, which have tiles to size.
    fn sizes(&self) -> bool {
        self.display && self.grid
    }

    /// The orders as the menu of the order lists them.
    fn choices(&self) -> Choices<'a> {
        Choices {
            options: self.orders,
            chosen: self.order,
        }
    }
}

impl<'a> Folded<'a> {
    /// The lines of the menu « ⋯ » when `folds` folded, for `view` with `words`.
    fn new(view: &'a BarView<'a>, words: &'a BarWords<'a>, folds: Folds, look: &Look) -> Self {
        Self {
            view,
            words,
            folds,
            bounds: (look.tile.1, look.tile.2),
        }
    }

    /// The count of orders, sizes and views folded.
    fn counts(&self) -> (usize, usize, usize) {
        let orders = if self.folds.first {
            self.view.orders.len()
        } else {
            0
        };
        let sizes = if self.folds.first && self.view.sizes() {
            2
        } else {
            0
        };
        let views = if self.folds.view && self.view.switches() {
            2
        } else {
            0
        };
        (orders, sizes, views)
    }

    /// What the line `index` is: the groups follow one another, a rule between two.
    fn at(&self, index: usize) -> Fold {
        let (orders, sizes, views) = self.counts();
        let mut index = index;
        for (count, group) in [(orders, 0), (sizes, 1), (views, 2)] {
            if count == 0 {
                continue;
            }
            if index < count {
                return match group {
                    0 => Fold::Order(index),
                    1 => Fold::Size(index == 1),
                    _ => Fold::View(index == 0),
                };
            }
            index -= count;
            if index == 0 {
                return Fold::Rule;
            }
            index -= 1;
        }
        Fold::Rule
    }
}

impl Lines for Folded<'_> {
    fn count(&self) -> usize {
        let (orders, sizes, views) = self.counts();
        let groups = [orders, sizes, views]
            .iter()
            .filter(|count| **count > 0)
            .count();
        orders + sizes + views + groups.saturating_sub(1)
    }

    fn entry(&self, index: usize) -> MenuEntry<'_> {
        let (least, greatest) = self.bounds;
        match self.at(index) {
            Fold::Order(order) => MenuEntry::Item(MenuItem {
                tick: Some(order == self.view.order),
                ..MenuItem::new(self.view.orders.get(order).copied().unwrap_or(""))
            }),
            Fold::Rule => MenuEntry::Separator,
            Fold::Size(larger) => {
                let (label, icon, disabled) = if larger {
                    (self.words.sizes.1, Icon::Plus, self.view.tile >= greatest)
                } else {
                    (self.words.sizes.0, Icon::Minus, self.view.tile <= least)
                };
                MenuEntry::Item(MenuItem {
                    icon: Some((icon, None)),
                    disabled,
                    ..MenuItem::new(label)
                })
            }
            Fold::View(grid) => MenuEntry::Item(MenuItem {
                tick: Some(grid == self.view.grid),
                ..MenuItem::new(if grid {
                    self.words.views.0
                } else {
                    self.words.views.1
                })
            }),
        }
    }
}

/// The state of a bar of a collection, kept by the caller.
#[derive(Clone, Debug)]
pub(crate) struct BrowserBar {
    /// The search.
    search: TextField,
    /// The order.
    order: MenuButton,
    /// Icons, a list: two buttons, the one shown lit in the accent.
    views: [ButtonState; 2],
    /// Smaller, larger.
    sizes: [ButtonState; 2],
    /// The menu « ⋯ ».
    more: MenuButton,
}

impl BrowserBar {
    /// A bar whose search holds `capacity` bytes. Off the images.
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            search: TextField::new(FieldKind::Search, "", capacity),
            order: MenuButton::default(),
            views: [ButtonState::default(); 2],
            sizes: [ButtonState::default(); 2],
            more: MenuButton::default(),
        }
    }

    /// The words searched.
    pub(crate) fn query(&self) -> &str {
        self.search.text()
    }

    /// Empties its search: the folder shown whole again.
    pub(crate) fn clear_query(&mut self) {
        self.search.set("");
    }

    /// The side of a tile one step smaller (`larger` false) or larger than `tile`, within the
    /// least and the greatest.
    fn resized(look: &Look, tile: i64, larger: bool) -> i64 {
        let (_, least, greatest) = look.tile;
        let step = if larger {
            look.tile_step
        } else {
            -look.tile_step
        };
        (tile + step).clamp(least, greatest.max(least))
    }

    /// Where the parts of the bar at `rect` lie, folding what does not fit.
    fn parts(text: &Text, look: &Look, (rect, lay): (Rect, BarLay), view: &BarView<'_>) -> Parts {
        let (wide, least) = look.header_search;
        let side = look.control;
        // On a line of its own as in a line of title, the gap of a row between every two parts,
        // the two sizes as two buttons (`gap-2`).
        let gap = look.gap;
        let order = MenuButton::width(text, look, view.order_label());
        // Each tool a button, the gap of a row after it.
        let step = side + gap;
        let ends = step * view.ends as i64;
        let sizes = if view.sizes() { 2 * step } else { 0 };
        let room = |folds: Folds| {
            let mut tools = 0;
            if !folds.ends {
                tools += ends;
            }
            if !folds.first {
                tools += order + gap + sizes;
            }
            if !folds.view && view.switches() {
                tools += 2 * step;
            }
            if folds.first || folds.view {
                tools += step;
            }
            tools
        };
        let fits = |folds: Folds| rect.w - room(folds) >= least;
        let first = Folds {
            first: true,
            ..Folds::default()
        };
        let ended = Folds {
            ends: true,
            ..first
        };
        let folds = match lay {
            // A line of its own folds nothing: its search gives way.
            BarLay::Inline => Folds::default(),
            BarLay::Header => [
                Folds::default(),
                first,
                ended,
                Folds {
                    view: true,
                    ..ended
                },
            ]
            .into_iter()
            // The views fold only where there are some.
            .filter(|folds| !folds.view || view.switches())
            .find(|folds| fits(*folds))
            .unwrap_or(Folds {
                view: view.switches(),
                ..ended
            }),
        };
        let tools = room(folds);
        if tools > rect.w {
            // Not even « ⋯ » holds: the search alone, in what there is, never a tool past the
            // start of the bar on its neighbour.
            return Parts {
                search: Rect::new(rect.x, rect.y + (rect.h - side) / 2, rect.w.max(0), side),
                ends: None,
                order: None,
                views: None,
                sizes: None,
                more: None,
                folds,
            };
        }
        let width = match lay {
            BarLay::Inline => rect.w - tools,
            BarLay::Header => (rect.w - tools).min(wide),
        }
        .max(0);
        let search = Rect::new(rect.x, rect.y + (rect.h - side) / 2, width, side);
        let y = search.y;
        let mut x = rect.right() - tools + gap;
        let mut place = |width: i64, after: i64| {
            let at = Rect::new(x, y, width, side);
            x += width + after;
            at
        };
        // The run of the caller's tools, then the first of them.
        let ends = (!folds.ends && view.ends > 0).then(|| {
            let run = place(ends - gap, gap);
            Rect::new(run.x, run.y, side, side)
        });
        let order = (!folds.first).then(|| place(order, gap));
        let views = (!folds.view && view.switches()).then(|| [place(side, gap), place(side, gap)]);
        let sizes = (!folds.first && view.sizes()).then(|| [place(side, gap), place(side, gap)]);
        let more = (folds.first || folds.view).then(|| place(side, gap));
        Parts {
            search,
            ends,
            order,
            views,
            sizes,
            more,
            folds,
        }
    }

    /// What the line `index` of the menu « ⋯ » folded as `folded` means.
    fn folded_intent(
        look: &Look,
        view: &BarView<'_>,
        folded: &Folded<'_>,
        index: usize,
    ) -> BarIntent {
        match folded.at(index) {
            Fold::Order(order) => BarIntent::Order(order),
            Fold::Size(larger) => BarIntent::Tile(Self::resized(look, view.tile, larger)),
            Fold::View(grid) => BarIntent::View(grid),
            Fold::Rule => BarIntent::None,
        }
    }

    /// Where `part` of the bar at `rect` laid as `lay` showing `view` lies: `None` for a part
    /// folded into « ⋯ » or not shown.
    pub(crate) fn part_rect(
        (text, look): (&Text, &Look),
        (rect, lay): (Rect, BarLay),
        view: &BarView<'_>,
        part: BarPart,
    ) -> Option<Rect> {
        let parts = Self::parts(text, look, (rect, lay), view);
        match part {
            BarPart::Search => Some(parts.search),
            BarPart::Order => parts.order,
            BarPart::End(index) => parts.ends.and_then(|first| {
                let index = i64::try_from(index).ok()?;
                let x = first.x + index * (first.w + look.gap);
                (index < view.ends as i64).then_some(Rect::new(x, first.y, first.w, first.h))
            }),
            #[cfg(test)]
            BarPart::View(grid) => parts.views.map(|views| views[usize::from(!grid)]),
            #[cfg(test)]
            BarPart::Smaller => parts.sizes.map(|sizes| sizes[0]),
            #[cfg(test)]
            BarPart::Larger => parts.sizes.map(|sizes| sizes[1]),
            #[cfg(test)]
            BarPart::More => parts.more,
        }
    }

    /// What the pointer looks like over `point` of the bar at `rect` laid as `lay` showing `view`:
    /// over the search, what its field says (the bar of text, the hand over its button that
    /// clears); the hand over a button, not allowed over smaller or larger at their bound; the
    /// arrow elsewhere.
    pub(crate) fn cursor_at(
        &self,
        (text, look): (&Text, &Look),
        (rect, lay): (Rect, BarLay),
        (view, point): (&BarView<'_>, (f32, f32)),
    ) -> super::Cursor {
        let parts = Self::parts(text, look, (rect, lay), view);
        let (_, least, greatest) = look.tile;
        let over = |part: Option<Rect>| part.is_some_and(|part| part.contains(point));
        if parts.search.contains(point) {
            self.search.cursor()
        } else if let Some(index) = parts
            .sizes
            .and_then(|sizes| sizes.iter().position(|size| size.contains(point)))
        {
            let bound = [view.tile <= least, view.tile >= greatest];
            super::Cursor::hand(bound[index])
        } else if over(parts.order)
            || parts
                .views
                .is_some_and(|views| views.iter().any(|at| at.contains(point)))
            || over(parts.more)
        {
            super::Cursor::Pointer
        } else {
            super::Cursor::Default
        }
    }

    /// Where the search of the bar at `rect` laid as `lay` showing `view` lies, when `point` is
    /// on it: its bubble hangs from it. None over its button that clears, nor over the other
    /// parts, which have their own words.
    pub(crate) fn search_tip_at(
        &self,
        (text, look): (&Text, &Look),
        (rect, lay): (Rect, BarLay),
        (view, point): (&BarView<'_>, (f32, f32)),
    ) -> Option<Rect> {
        let search = Self::parts(text, look, (rect, lay), view).search;
        (search.contains(point) && !self.search.over_clear_at(search, look, point))
            .then_some(search)
    }

    /// The buttons of smaller and larger tiles that cannot play at the side of `view`: smaller at
    /// the least, larger at the greatest.
    fn bound_sizes(&mut self, look: &Look, view: &BarView<'_>) {
        let (_, least, greatest) = look.tile;
        self.sizes[0].disabled = view.tile <= least;
        self.sizes[1].disabled = view.tile >= greatest;
    }

    /// What is seen of the bar: two equal faces draw the same.
    fn face(&self) -> BarFace {
        (
            self.search.face(),
            self.order,
            self.views,
            self.sizes,
            self.more,
        )
    }

    /// Takes `event` as [`Self::event_bar`] does, and says whether what the bar shows changed (a
    /// hover, a press, the caret, a menu): when it did not, the bar need not be drawn again.
    pub(crate) fn event_seen(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        (rect, lay): (Rect, BarLay),
        (view, words): (&BarView<'_>, &BarWords<'_>),
    ) -> (BarIntent, bool) {
        let before = self.face();
        let intent = self.event_bar(event, (text, look), (rect, lay), (view, words));
        (intent, intent != BarIntent::None || self.face() != before)
    }

    /// Takes `event` of the window the bar at `rect` (laid as `lay`, showing `view` with
    /// `words`) is in, its menus in surfaces of their own.
    pub(crate) fn event_bar(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        (rect, lay): (Rect, BarLay),
        (view, words): (&BarView<'_>, &BarWords<'_>),
    ) -> BarIntent {
        let parts = Self::parts(text, look, (rect, lay), view);
        // A part folded into « ⋯ » or out of it (the window resized from its edge) closes its
        // menu: never a menu left open with no button to close it.
        if parts.order.is_none() {
            self.order.close();
        }
        if parts.more.is_none() {
            self.more.close();
        }
        let choices = view.choices();
        if let Some(at) = parts.order
            && (self.order.is_open() || event.is_pointer())
        {
            match self.order.event_button(event, at, &choices) {
                Intent::Chosen(order) => return BarIntent::Order(order),
                Intent::None => {}
                _ => return BarIntent::None,
            }
            if self.order.is_open() {
                return BarIntent::None;
            }
        }
        if let Some(at) = parts.more
            && (self.more.is_open() || event.is_pointer())
        {
            let folded = Folded::new(view, words, parts.folds, look);
            match self.more.event_button(event, at, &folded) {
                Intent::Chosen(index) => {
                    return Self::folded_intent(look, view, &folded, index);
                }
                Intent::None => {}
                _ => return BarIntent::None,
            }
            if self.more.is_open() {
                return BarIntent::None;
            }
        }
        match self.search.event(event, parts.search, look, text) {
            Intent::Edited => return BarIntent::Searched,
            Intent::None => {}
            _ if event.is_pointer() => {}
            _ => return BarIntent::None,
        }
        if !event.is_pointer() {
            return BarIntent::None;
        }
        if let Some(views) = parts.views {
            // The one shown plays nothing: it is shown already.
            for (index, (state, at)) in self.views.iter_mut().zip(views).enumerate() {
                let grid = index == 0;
                if state.event(event, at) == Intent::Pressed && grid != view.grid {
                    return BarIntent::View(grid);
                }
            }
        }
        if let Some(sizes) = parts.sizes {
            self.bound_sizes(look, view);
            for (larger, (state, at)) in self.sizes.iter_mut().zip(sizes).enumerate() {
                if state.event(event, at) == Intent::Pressed {
                    return BarIntent::Tile(Self::resized(look, view.tile, larger == 1));
                }
            }
        }
        BarIntent::None
    }

    /// Draws the bar at `rect` laid as `lay`, showing `view` with `words`.
    pub(crate) fn draw(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (rect, lay): (Rect, BarLay),
        (view, words): (&BarView<'_>, &BarWords<'_>),
    ) {
        let parts = Self::parts(text, look, (rect, lay), view);
        self.search
            .draw(canvas, text, look, parts.search, words.search);
        if let Some(at) = parts.order {
            self.order.draw(canvas, text, look, at, view.order_label());
        }
        if let Some(views) = parts.views {
            // The one shown lit and in the accent, as a pair of one answer.
            for (index, (state, at)) in self.views.iter().zip(views).enumerate() {
                let shown = (index == 0) == view.grid;
                ToolButton::draw_kept(
                    canvas,
                    (text, look),
                    (ToolHost::Header, VIEWS[index]),
                    (at.x, at.y),
                    state,
                    (shown, shown, None),
                );
            }
        }
        if let Some(sizes) = parts.sizes {
            // The side may have changed from elsewhere (the menu « ⋯ », a command) since the last
            // event: the buttons that cannot play are drawn as they are now.
            self.bound_sizes(look, view);
            for ((state, at), icon) in self.sizes.iter().zip(sizes).zip([Icon::Minus, Icon::Plus]) {
                let host = (ToolHost::Header, icon);
                ToolButton::draw_kept(
                    canvas,
                    (text, look),
                    host,
                    (at.x, at.y),
                    state,
                    (false, false, None),
                );
            }
        }
        if let Some(at) = parts.more {
            self.more.draw_glyph(
                canvas,
                (text, look),
                (ToolHost::Header, Icon::More),
                (at.x, at.y),
            );
        }
    }

    /// What its open menu (the order, or « ⋯ ») opens over the content, if one is open.
    pub(crate) fn surface(
        &self,
        (text, look): (&Text, &Look),
        (rect, lay): (Rect, BarLay),
        (view, words): (&BarView<'_>, &BarWords<'_>),
    ) -> Option<Surface> {
        let list = (Level::List, Rect::default());
        // A menu whose button is folded away or out has no surface any more.
        let parts = Self::parts(text, look, (rect, lay), view);
        if self.order.is_open() {
            parts.order?;
            return self.order.surface(list, (text, look), &view.choices());
        }
        parts.more?;
        let folded = Folded::new(view, words, parts.folds, look);
        self.more.surface(list, (text, look), &folded)
    }

    /// What the pointer looks like at `point` of the surface of its open menu, `size` large.
    pub(crate) fn surface_cursor(
        &self,
        (text, look): (&Text, &Look),
        (rect, lay): (Rect, BarLay),
        (view, words): (&BarView<'_>, &BarWords<'_>),
        at: ((i64, i64), (f32, f32)),
    ) -> super::Cursor {
        if self.order.is_open() {
            return self
                .order
                .surface_cursor((Level::List, look), &view.choices(), at);
        }
        let parts = Self::parts(text, look, (rect, lay), view);
        let folded = Folded::new(view, words, parts.folds, look);
        self.more.surface_cursor((Level::List, look), &folded, at)
    }

    /// Takes `event`, in the pixels of the surface of its open menu (`size` large).
    pub(crate) fn event_surface(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        (rect, lay): (Rect, BarLay),
        (view, words): (&BarView<'_>, &BarWords<'_>),
        size: (i64, i64),
    ) -> BarIntent {
        let at = (Level::List, event);
        if self.order.is_open() {
            return match self.order.event_surface(at, look, &view.choices(), size) {
                Intent::Chosen(order) => BarIntent::Order(order),
                _ => BarIntent::None,
            };
        }
        let parts = Self::parts(text, look, (rect, lay), view);
        let folded = Folded::new(view, words, parts.folds, look);
        match self.more.event_surface(at, look, &folded, size) {
            Intent::Chosen(index) => Self::folded_intent(look, view, &folded, index),
            _ => BarIntent::None,
        }
    }

    /// Draws its open menu at (0, 0) of the canvas of its surface, `size` large.
    pub(crate) fn draw_surface(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (rect, lay): (Rect, BarLay),
        (view, words): (&BarView<'_>, &BarWords<'_>),
        size: (i64, i64),
    ) {
        let at = (Level::List, canvas);
        if self.order.is_open() {
            self.order
                .draw_surface(at, (text, look), &view.choices(), size);
            return;
        }
        let parts = Self::parts(text, look, (rect, lay), view);
        let folded = Folded::new(view, words, parts.folds, look);
        self.more.draw_surface(at, (text, look), &folded, size);
    }
}
