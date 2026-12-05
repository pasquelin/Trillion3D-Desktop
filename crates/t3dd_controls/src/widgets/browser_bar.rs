//! The bar of a collection (the file browser, the tree of the scene, a library): on one line,
//! never stacked, the caller's own tools of its start (the file browser's add, throw away,
//! steps, filters), the search, then at its end the caller's own tools of the end (the file
//! browser's eye), the order, the two buttons of icons and of a list, and the two buttons that
//! make the tiles smaller and larger (hidden in a list, which has no tiles to size; a collection
//! that shows only one way has neither the views nor the sizes). Under the title of a side panel
//! the search takes the room left and nothing folds; in the title of a panel of the bottom band
//! it keeps one width, shrinking to a least one, and when the room is short, what does not fit
//! folds into the menu « ⋯ » rank after rank: the order and the sizes first, then each of the
//! caller's tools at its own rank, then the views; a tool of no rank never leaves the bar. The
//! menu lists what folded as it stood on the bar: the caller's tools, the views, the orders, the
//! sizes.

use super::menu::{Choices, Level, Lines};
use super::surface::Surface;
use super::{
    ButtonState, Event, FieldKind, Intent, Look, MenuButton, MenuEntry, MenuItem, Rect, TextField,
    ToolButton, ToolHost,
};
use crate::canvas::Canvas;
use crate::icons::Icon;
use crate::numbers::{HALVES, TWICE};
use crate::text::Text;

/// Where a bar lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarLay {
    /// A line of its own under the title of a side panel: the search takes the room left, and
    /// nothing folds.
    Inline,
    /// In the title of a panel of the bottom band: the search keeps one width.
    Header,
}

/// What a bar shows of its collection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BarView<'a> {
    /// Whether the collection may be shown as icons or as a list: the switch, and the sizes of
    /// its tiles. A collection shown one way only (a tree) has neither.
    pub display: bool,
    /// Whether the collection shows icons (else a list).
    pub grid: bool,
    /// The side of a tile.
    pub tile: i64,
    /// The names of the orders, from the table of labels.
    pub orders: &'a [&'a str],
    /// The order in force.
    pub order: usize,
    /// The caller's own tools, those of the start then those of the end, each in the order it
    /// stands: the bar keeps their places ([`BarPart::Tool`]), the caller draws them.
    pub tools: &'a [BarTool<'a>],
}

/// A tool of the caller on its bar: the bar keeps its place, the caller draws it; folded, it is a
/// line of « ⋯ ».
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BarTool<'a> {
    /// Its glyph.
    pub icon: Icon,
    /// Its name, as « ⋯ » writes it.
    pub label: &'a str,
    /// Whether it stands at the end of the bar, after the search (else at its start).
    pub end: bool,
    /// The rank at which it folds into « ⋯ » as the bar narrows (the order and the sizes fold at
    /// [`ORDER_RANK`], the views after every tool); none: it never leaves the bar.
    pub folds: Option<u8>,
    /// Whether it is a switch, and on: its line of « ⋯ » ticked or not; none for a button.
    pub tick: Option<bool>,
    /// Whether it cannot be played: its line of « ⋯ » greyed.
    pub disabled: bool,
}

/// Fixed (structure): the rank at which the order and the sizes fold into « ⋯ », the first to go.
const ORDER_RANK: u8 = 1;

/// Fixed (structure): the menus of the bar, the order's and « ⋯ ».
pub const BAR_MENUS: usize = 2;

/// The words of a bar, from the table of labels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BarWords<'a> {
    /// What the search finds, shown while it is empty.
    pub search: &'a str,
    /// Icons, and list: the two answers of the switch, as the menu « ⋯ » writes them.
    pub views: (&'a str, &'a str),
    /// Smaller tiles, and larger: as the menu « ⋯ » writes them.
    pub sizes: (&'a str, &'a str),
}

/// What a bar means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarIntent {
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
pub enum BarPart {
    /// The search.
    Search,
    /// The button of the order.
    Order,
    /// The caller's own tool at the index of [`BarView::tools`].
    Tool(usize),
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
    [ButtonState; VIEW_KINDS],
    [ButtonState; SIZE_STEPS],
    MenuButton,
);

/// Where the parts of a bar lie; `None` for a part folded or hidden.
#[derive(Clone, Copy, Debug)]
struct Parts {
    search: Rect,
    /// Where the caller's tools shown of the start, then of the end, start: each follows the one
    /// before a gap apart. None when not even « ⋯ » holds.
    tools: Option<(i64, i64)>,
    order: Option<Rect>,
    /// The buttons of icons and of a list.
    views: Option<[Rect; VIEW_KINDS]>,
    sizes: Option<[Rect; SIZE_STEPS]>,
    more: Option<Rect>,
    /// The rank folded through: what folds at it or before is in « ⋯ ».
    folded: u8,
}

/// Fixed (structure): the views of a collection, its icons and its list.
pub const VIEW_KINDS: usize = 2;

/// Fixed (structure): the buttons of the size of the tiles, smaller and larger.
pub const SIZE_STEPS: usize = 2;

/// Fixed (format): the glyphs of the buttons of icons and of a list.
const VIEWS: [Icon; VIEW_KINDS] = [Icon::GridView, Icon::ListView];

/// The lines of the menu « ⋯ »: what folded into it, in the order of the bar, read one by one.
struct Folded<'a> {
    /// What the bar shows.
    view: &'a BarView<'a>,
    /// Its words.
    words: &'a BarWords<'a>,
    /// The rank folded through.
    folded: u8,
    /// The least and the greatest side of a tile.
    bounds: (i64, i64),
}

/// A line of the menu « ⋯ ».
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fold {
    /// The caller's tool at the index of [`BarView::tools`].
    Tool(usize),
    /// Icons (`true`) or a list.
    View(bool),
    /// The order at the index.
    Order(usize),
    /// Smaller (`false`) or larger tiles.
    Size(bool),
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

impl BarView<'_> {
    /// The rank at which the views fold: after every tool of the caller.
    fn views_rank(&self) -> u8 {
        let tools = self.tools.iter().filter_map(|tool| tool.folds).max();
        tools.unwrap_or(0).max(ORDER_RANK) + 1
    }

    /// How many of the caller's tools of the end (`end`) or of the start stay on the bar folded
    /// through the rank `folded`.
    fn shown_tools(&self, end: bool, folded: u8) -> i64 {
        let tools = self.tools.iter();
        let count = tools.filter(|tool| tool.end == end && tool.shown(folded));
        i64::try_from(count.count()).unwrap_or(i64::MAX)
    }

    /// Whether the order shows: a collection with orders to choose (a library has none).
    fn orders_shown(&self) -> bool {
        !self.orders.is_empty()
    }

    /// The rank past which nothing more folds: none for a bar with nothing that folds (a search
    /// alone, as a library's).
    fn most_rank(&self) -> u8 {
        if self.switches() {
            self.views_rank()
        } else if !self.orders_shown() && self.tools.iter().all(|tool| tool.folds.is_none()) {
            0
        } else {
            self.views_rank() - 1
        }
    }
}

impl BarTool<'_> {
    /// Whether it stays on the bar folded through the rank `folded`.
    fn shown(&self, folded: u8) -> bool {
        self.folds.is_none_or(|rank| rank > folded)
    }
}

impl<'a> Folded<'a> {
    /// The lines of the menu « ⋯ » folded through the rank `folded`, for `view` with `words`.
    fn new(view: &'a BarView<'a>, words: &'a BarWords<'a>, folded: u8, look: &Look) -> Self {
        Self {
            view,
            words,
            folded,
            bounds: (look.tile.1, look.tile.2),
        }
    }

    /// The count of the caller's tools, of the views and of the orders and sizes folded.
    fn counts(&self) -> (usize, usize, (usize, usize)) {
        let tools = self
            .view
            .tools
            .iter()
            .filter(|tool| !tool.shown(self.folded))
            .count();
        let views = if self.folded >= self.view.views_rank() && self.view.switches() {
            VIEW_KINDS
        } else {
            0
        };
        let first = self.folded >= ORDER_RANK;
        let orders = if first { self.view.orders.len() } else { 0 };
        let sizes = if first && self.view.sizes() {
            SIZE_STEPS
        } else {
            0
        };
        (tools, views, (orders, sizes))
    }

    /// What the line `index` is: what folded, as it stood on the bar.
    fn at(&self, index: usize) -> Option<Fold> {
        let (tools, views, (orders, sizes)) = self.counts();
        if index < tools {
            let folded = self.view.tools.iter().enumerate();
            let mut folded = folded.filter(|(_, tool)| !tool.shown(self.folded));
            return folded.nth(index).map(|(at, _)| Fold::Tool(at));
        }
        let index = index - tools;
        if index < views {
            return Some(Fold::View(index == 0));
        }
        let index = index - views;
        if index < orders {
            return Some(Fold::Order(index));
        }
        let index = index - orders;
        (index < sizes).then_some(Fold::Size(index == 1))
    }
}

impl Lines for Folded<'_> {
    fn count(&self) -> usize {
        let (tools, views, (orders, sizes)) = self.counts();
        tools + views + orders + sizes
    }

    fn entry(&self, index: usize) -> MenuEntry<'_> {
        let (least, greatest) = self.bounds;
        let Some(fold) = self.at(index) else {
            return MenuEntry::Separator;
        };
        match fold {
            Fold::Tool(at) => {
                let Some(tool) = self.view.tools.get(at) else {
                    return MenuEntry::Separator;
                };
                MenuEntry::Item(MenuItem {
                    icon: Some((tool.icon, None)),
                    tick: tool.tick,
                    disabled: tool.disabled,
                    ..MenuItem::new(tool.label)
                })
            }
            Fold::Order(order) => MenuEntry::Item(MenuItem {
                tick: Some(order == self.view.order),
                ..MenuItem::new(self.view.orders.get(order).copied().unwrap_or(""))
            }),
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
pub struct BrowserBar {
    /// The search.
    search: TextField,
    /// The order.
    order: MenuButton,
    /// Icons, a list: two buttons, the one shown lit in the accent.
    views: [ButtonState; VIEW_KINDS],
    /// Smaller, larger.
    sizes: [ButtonState; SIZE_STEPS],
    /// The menu « ⋯ ».
    more: MenuButton,
}

impl BrowserBar {
    /// A bar whose search holds `capacity` bytes. Off the images.
    pub fn new(capacity: usize) -> Self {
        Self {
            search: TextField::new(FieldKind::Search, "", capacity),
            order: MenuButton::default(),
            views: [ButtonState::default(); VIEW_KINDS],
            sizes: [ButtonState::default(); SIZE_STEPS],
            more: MenuButton::default(),
        }
    }

    /// The words searched.
    pub fn query(&self) -> &str {
        self.search.text()
    }

    /// Empties its search: the folder shown whole again.
    pub fn clear_query(&mut self) {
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
        let order = view
            .orders_shown()
            .then(|| MenuButton::width(text, look, view.order_label()));
        // Each tool a button, the gap of a row after it.
        let step = side + gap;
        let sizes = if view.sizes() { TWICE * step } else { 0 };
        let views_rank = view.views_rank();
        // The room of the caller's tools of the start, and of everything at the end, folded
        // through `folded`.
        let room = |folded: u8| {
            let shown = |end: bool| step * view.shown_tools(end, folded);
            let mut ends = shown(true);
            if folded < ORDER_RANK {
                ends += order.map_or(0, |order| order + gap) + sizes;
            }
            if folded < views_rank && view.switches() {
                ends += TWICE * step;
            }
            if folded >= ORDER_RANK {
                ends += step;
            }
            (shown(false), ends)
        };
        let fits = |folded: u8| {
            let (starts, ends) = room(folded);
            rect.w - starts - ends >= least
        };
        let folded = match lay {
            // A line of its own folds nothing: its search gives way.
            BarLay::Inline => 0,
            BarLay::Header => {
                let most = view.most_rank();
                (0..=most).find(|folded| fits(*folded)).unwrap_or(most)
            }
        };
        let (starts, ends) = room(folded);
        if starts + ends > rect.w {
            // Not even « ⋯ » holds: the search alone, in what there is, never a tool past the
            // start of the bar on its neighbour.
            return Parts {
                search: Rect::new(
                    rect.x,
                    rect.y + (rect.h - side) / HALVES,
                    rect.w.max(0),
                    side,
                ),
                tools: None,
                order: None,
                views: None,
                sizes: None,
                more: None,
                folded,
            };
        }
        let width = match lay {
            BarLay::Inline => rect.w - starts - ends,
            BarLay::Header => (rect.w - starts - ends).min(wide),
        }
        .max(0);
        let search = Rect::new(
            rect.x + starts,
            rect.y + (rect.h - side) / HALVES,
            width,
            side,
        );
        let y = search.y;
        let mut x = rect.right() - ends + gap;
        let mut place = |width: i64, after: i64| {
            let at = Rect::new(x, y, width, side);
            x += width + after;
            at
        };
        // The caller's tools of the end, then the bar's own.
        let ends_at = place(step * view.shown_tools(true, folded) - gap, gap);
        let first = folded < ORDER_RANK;
        let order = order.filter(|_| first).map(|order| place(order, gap));
        let switches = folded < views_rank && view.switches();
        let views = switches.then(|| [place(side, gap), place(side, gap)]);
        let sizes = (first && view.sizes()).then(|| [place(side, gap), place(side, gap)]);
        let more = (!first).then(|| place(side, gap));
        Parts {
            search,
            tools: Some((rect.x, ends_at.x)),
            order,
            views,
            sizes,
            more,
            folded,
        }
    }

    /// Where the caller's tool `index` of `view` lies in `parts`, if it is shown.
    fn tool_rect(look: &Look, view: &BarView<'_>, parts: &Parts, index: usize) -> Option<Rect> {
        let (starts, ends) = parts.tools?;
        let tool = view.tools.get(index)?;
        if !tool.shown(parts.folded) {
            return None;
        }
        let before = view.tools[..index]
            .iter()
            .filter(|other| other.end == tool.end && other.shown(parts.folded))
            .count();
        let x = if tool.end { ends } else { starts };
        let x = x + (look.control + look.gap) * before as i64;
        Some(Rect::new(x, parts.search.y, look.control, look.control))
    }

    /// What the line `index` of the menu « ⋯ » folded as `folded` means.
    fn folded_intent(
        look: &Look,
        view: &BarView<'_>,
        folded: &Folded<'_>,
        index: usize,
    ) -> BarIntent {
        match folded.at(index) {
            Some(Fold::Order(order)) => BarIntent::Order(order),
            Some(Fold::Size(larger)) => BarIntent::Tile(Self::resized(look, view.tile, larger)),
            Some(Fold::View(grid)) => BarIntent::View(grid),
            // The caller's tool plays nothing from here: it does nothing yet.
            Some(Fold::Tool(_)) | None => BarIntent::None,
        }
    }

    /// Where `part` of the bar at `rect` laid as `lay` showing `view` lies: `None` for a part
    /// folded into « ⋯ » or not shown.
    pub fn part_rect(
        (text, look): (&Text, &Look),
        (rect, lay): (Rect, BarLay),
        view: &BarView<'_>,
        part: BarPart,
    ) -> Option<Rect> {
        let parts = Self::parts(text, look, (rect, lay), view);
        match part {
            BarPart::Search => Some(parts.search),
            BarPart::Order => parts.order,
            BarPart::Tool(index) => Self::tool_rect(look, view, &parts, index),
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
    pub fn cursor_at(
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
    pub fn search_tip_at(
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
    pub fn event_seen(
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
    pub fn event_bar(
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
            let folded = Folded::new(view, words, parts.folded, look);
            match self.more.event_hover(event, at, &folded, look.menu_grace) {
                Intent::Chosen(index) => {
                    return Self::folded_intent(look, view, &folded, index);
                }
                Intent::None => {}
                _ => return BarIntent::None,
            }
            // Asked, it keeps what it takes; the pointer moves on to the other parts.
            if self.more.asked() && !matches!(event, Event::Move(..)) {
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
    pub fn draw(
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

    /// Its menus, the order's (a list, opened by a click) and « ⋯ » (which follows the pointer):
    /// what the window gives the clock to, and the pointer over their surface.
    pub fn menus_mut(&mut self) -> std::array::IntoIter<&mut MenuButton, BAR_MENUS> {
        [&mut self.order, &mut self.more].into_iter()
    }

    /// What its open menu (the order, or « ⋯ ») opens over the content, if one is open.
    pub fn surface(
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
        let folded = Folded::new(view, words, parts.folded, look);
        self.more.surface(list, (text, look), &folded)
    }

    /// What the pointer looks like at `point` of the surface of its open menu, `size` large.
    pub fn surface_cursor(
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
        let folded = Folded::new(view, words, parts.folded, look);
        self.more.surface_cursor((Level::List, look), &folded, at)
    }

    /// Takes `event`, in the pixels of the surface of its open menu (`size` large).
    pub fn event_surface(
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
        let folded = Folded::new(view, words, parts.folded, look);
        match self.more.event_surface(at, look, &folded, size) {
            Intent::Chosen(index) => Self::folded_intent(look, view, &folded, index),
            _ => BarIntent::None,
        }
    }

    /// Draws its open menu at (0, 0) of the canvas of its surface, `size` large.
    pub fn draw_surface(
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
        let folded = Folded::new(view, words, parts.folded, look);
        self.more.draw_surface(at, (text, look), &folded, size);
    }
}
