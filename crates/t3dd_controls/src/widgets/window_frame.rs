//! The frame of a window of the editor, written once for every window but the main one: its head
//! (the title, the buttons of the window where the system draws none); the column at its left, when
//! it has one (its first line, a search or a button; the list of its pages; its last line of
//! words); its page (the title, the choices at the end of the title's line, the words that explain,
//! the room of what the window holds); its foot, when it has one (words or a button at the left, the
//! buttons that end the window at the right, always in the same order).
//!
//! The frame alone decides the margins, the sizes, the least size, and what the keys do: Tab walks
//! over every part that is played ([`WindowStop`]), Space or Enter plays the one it is on, Enter
//! plays the button that acts when no part has the keys, Escape asks to close. The part the keys are
//! on wears the edge a field typed in wears. A window gives what its frame holds ([`FrameSpec`]),
//! draws what it holds in [`WindowPlaces::content`], and computes no place outside it.

use super::tab_walk::{tab_target, tab_way};
use super::{
    Button, ButtonKind, ButtonState, ChipRow, Cursor, Event, Ground, Intent, Key, Look, Rect, Rule,
    WindowButton, WindowHead, WindowPart, draw_legend, draw_page_title, legend_height,
    page_title_height, paint,
};
use crate::canvas::Canvas;
use crate::icons::Icon;
use crate::numbers::{HALVES, TWICE};
use crate::text::{Cut, Text};

/// Fixed (structure): the most choices at the end of the line of the title of a page.
pub const ACTIONS_MOST: usize = 4;

/// What a button of the foot does, in the order they stand: the one at the left, then those at the
/// right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FootRole {
    /// At the left: beside what ends the window (a new folder).
    Aside,
    /// Gives up what the window was to do.
    Cancel,
    /// Does it, the window kept open.
    Apply,
    /// Does it, and ends the window: what Enter plays.
    Act,
}

/// Fixed (structure): the buttons a foot may hold, one a [`FootRole`].
pub const FOOT_ROLES: usize = 4;

impl FootRole {
    /// Every role, in the order they stand.
    pub const ALL: [Self; FOOT_ROLES] = [Self::Aside, Self::Cancel, Self::Apply, Self::Act];

    /// Its place among [`Self::ALL`].
    #[inline]
    pub const fn rank(self) -> usize {
        self as usize
    }
}

/// A button of the foot of a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FootButton<'a> {
    /// What it does.
    pub role: FootRole,
    /// Its words.
    pub words: &'a str,
    /// The glyph before them, if any.
    pub glyph: Option<Icon>,
    /// Its kind.
    pub kind: ButtonKind,
}

/// The column at the left of a window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ColumnSpec<'a> {
    /// The words of its last line; none when empty.
    pub note: &'a str,
}

/// The page of a window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PageSpec<'a> {
    /// Its title; none when empty.
    pub title: &'a str,
    /// The words of the choices at the end of the line of the title, at most [`ACTIONS_MOST`]; one
    /// not offered now is `None`.
    pub actions: &'a [Option<&'a str>],
    /// The words that explain it, a paragraph each; an empty one takes no room.
    pub help: &'a [&'a str],
}

/// The foot of a window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FootSpec<'a> {
    /// The words at its left; none when empty.
    pub note: &'a str,
    /// Its buttons, in any order: the frame stands them in the order of [`FootRole`].
    pub buttons: &'a [FootButton<'a>],
}

/// What a window holds around its content.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameSpec<'a> {
    /// Its title, in its head.
    pub title: &'a str,
    /// Its column, if it has one.
    pub column: Option<ColumnSpec<'a>>,
    /// Its page; none for a window whose content fills the room under the head by itself (a panel
    /// taken out of the main window, the picker of a color).
    pub page: Option<PageSpec<'a>>,
    /// Its foot, if it has one.
    pub foot: Option<FootSpec<'a>>,
}

/// Where the parts of a window lie, in its pixels; a part the window has not is empty.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WindowPlaces {
    /// The head, across the window.
    pub head: Rect,
    /// The column, under the head.
    pub column: Rect,
    /// Its first line: a search or a button.
    pub top: Rect,
    /// The list of its pages, the width of the column.
    pub list: Rect,
    /// Its last line of words.
    pub note: Rect,
    /// The title of the page, clear of the choices of its line.
    pub title: Rect,
    /// The choices at the end of the line of the title.
    pub actions: [Rect; ACTIONS_MOST],
    /// The words that explain the page.
    pub help: Rect,
    /// The room of what the window holds.
    pub content: Rect,
    /// The foot, from the column to the end of the window.
    pub foot: Rect,
    /// The words of the foot.
    pub foot_note: Rect,
    /// The buttons of the foot, by [`FootRole::rank`].
    pub buttons: [Rect; FOOT_ROLES],
}

/// The space between two paragraphs of the words that explain a page.
const fn paragraph_gap(look: &Look) -> i64 {
    look.gap
}

/// The height of the foot of a window.
pub(super) const fn foot_height(look: &Look) -> i64 {
    look.control + TWICE * look.gap
}

/// The width of a button of the foot.
fn foot_button_width((text, look): (&Text, &Look), button: &FootButton<'_>) -> i64 {
    Button::width_with(text, look, (button.words, button.kind, button.glyph))
}

impl WindowPlaces {
    /// Where the parts of a window of `room` lie, headed by `head` and holding `spec`. The one
    /// place the margins of a window are decided: the space inside a dialog
    /// ([`Look::dialog_padding`]) on every side of the page, the space inside a list of categories
    /// ([`Look::nav`]) in the column.
    pub fn of(
        (text, look): (&Text, &Look),
        room: Rect,
        (head, spec): (&WindowHead, &FrameSpec<'_>),
    ) -> Self {
        let (head, under) = room.split_top(head.height(look));
        let mut places = Self {
            head,
            content: under,
            ..Self::default()
        };
        let Some(page) = &spec.page else {
            return places;
        };
        let margin = look.dialog_padding;
        let mut side = under;
        if let Some(column) = &spec.column {
            places.lay_column(look, under, column);
            let width = places.column.w;
            side = Rect::new(under.x + width, under.y, (under.w - width).max(0), under.h);
        }
        let mut bottom = side.bottom() - margin;
        if let Some(foot) = &spec.foot {
            let (_, band) = side.split_bottom(foot_height(look));
            places.lay_foot((text, look), band, foot);
            bottom = band.y - look.gap;
        }
        let inner = side.inset_x(margin);
        let mut y = side.y + margin;
        if !page.title.is_empty() || !page.actions.is_empty() {
            let line = Rect::new(inner.x, y, inner.w, page_title_height(text));
            let count = page.actions.len().min(ACTIONS_MOST);
            ChipRow::place(
                (text, look),
                line,
                &page.actions[..count],
                &mut places.actions[..count],
            );
            // The title gives way to the choices.
            let end = places
                .actions
                .iter()
                .filter(|rect| rect.w > 0)
                .map(|rect| rect.x - look.gap)
                .min()
                .unwrap_or_else(|| line.right());
            places.title = Rect {
                w: (end - line.x).max(0),
                ..line
            };
            y = line.bottom() + look.gap / HALVES;
        }
        let mut help = 0;
        for words in page.help.iter().filter(|words| !words.is_empty()) {
            if help > 0 {
                help += paragraph_gap(look);
            }
            help += legend_height(text, look, inner.w, words);
        }
        places.help = Rect::new(inner.x, y, inner.w, help);
        if places.title.h > 0 || help > 0 {
            y = places.help.bottom() + margin;
        }
        places.content = Rect::new(inner.x, y, inner.w, (bottom - y).max(0));
        places
    }

    /// Lays the column in the room `under` the head: never wider than the half of the window.
    fn lay_column(&mut self, look: &Look, under: Rect, column: &ColumnSpec<'_>) {
        let (width, inset, _) = look.nav;
        self.column = Rect {
            w: width.min(under.w / HALVES),
            ..under
        };
        let inner = self.column.inset(inset);
        // Clear of the rule at the end of the list.
        self.top = Rect::new(
            inner.x,
            inner.y,
            (inner.w - look.edge).max(0),
            look.control.min(inner.h),
        );
        let end = if column.note.is_empty() {
            self.column.bottom()
        } else {
            self.note = Rect::new(
                inner.x,
                inner.bottom() - look.control,
                self.top.w,
                look.control,
            );
            self.note.y
        };
        let top = self.top.bottom() + inset;
        self.list = Rect::new(self.column.x, top, self.column.w, (end - top).max(0));
    }

    /// Lays the foot in `band`: its words and the button aside from the start of the page, the
    /// others up to the end of the page, in the order of [`FootRole`].
    fn lay_foot(&mut self, setup: (&Text, &Look), band: Rect, foot: &FootSpec<'_>) {
        let (_, look) = setup;
        self.foot = band;
        let inner = band.inset_x(look.dialog_padding);
        let top = band.y + look.gap;
        let mut right = inner.right();
        let mut left = inner.x;
        for role in FootRole::ALL.into_iter().rev() {
            for button in foot.buttons.iter().filter(|button| button.role == role) {
                let width = foot_button_width(setup, button);
                let x = if role == FootRole::Aside {
                    left += width + look.gap;
                    inner.x
                } else {
                    right -= width + look.gap;
                    right + look.gap
                };
                self.buttons[role.rank()] = Rect::new(x, top, width, look.control);
            }
        }
        if !foot.note.is_empty() {
            self.foot_note = Rect::new(left, top, (right - left).max(0), look.control);
        }
    }

    /// Where the button `role` of the foot lies; empty when the foot has none.
    #[inline]
    pub const fn button(&self, role: FootRole) -> Rect {
        self.buttons[role.rank()]
    }

    /// The least size of a window headed by `head` and holding `spec` for its content to have
    /// `content`: the column whole, every button of the foot, the margins.
    pub fn least(
        (text, look): (&Text, &Look),
        (head, spec): (&WindowHead, &FrameSpec<'_>),
        content: (i64, i64),
    ) -> (i64, i64) {
        let margins = TWICE * look.dialog_padding;
        let foot = spec.foot.as_ref().map_or(0, |foot| {
            let count = i64::try_from(foot.buttons.len()).unwrap_or(0);
            let buttons: i64 = foot
                .buttons
                .iter()
                .map(|button| foot_button_width((text, look), button))
                .sum();
            buttons + look.gap * (count - 1).max(0)
        });
        let side = content.0.max(foot) + margins;
        let column = spec.column.map_or(0, |_| look.nav.0);
        // The column takes no more than the half of the window.
        let width = (column + side.max(column)).max(head.least_width((text, look), spec.title));
        // What the frame takes of a height, for a page as wide as the least one.
        let tall = Rect::new(0, 0, width, i64::from(u32::MAX));
        let held = Self::of((text, look), tall, (head, spec)).content.h;
        (width, tall.h - held + content.1)
    }
}

/// A part of a window by the group of its part and its place in it, as the window counts them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct StopId {
    /// The group: a line of a page, the choices of the title, the foot.
    pub group: usize,
    /// The part in the group.
    pub item: usize,
}

impl StopId {
    /// Fixed (structure): the group of the buttons of the foot, past every group of a window.
    pub const FOOT: usize = usize::MAX;

    /// Fixed (structure): the parts at the end of a line, past every part of its value, whose
    /// numbers stay whatever the value holds: the button that adds a line to a list.
    pub const ADD: usize = usize::MAX;
    /// Fixed (structure): see [`Self::ADD`]; the button that puts the value of a line back.
    pub const RESET: usize = usize::MAX - 1;
    /// Fixed (structure): see [`Self::ADD`]; the button of what is said under a line.
    pub const NOTE: usize = usize::MAX - 2;

    /// Fixed (format): the words a command gives those numbers.
    const NAMED: [(&'static str, usize); 3] = [
        ("add", Self::ADD),
        ("reset", Self::RESET),
        ("note", Self::NOTE),
    ];
    /// The word a command gives the group of the foot.
    const FOOT_WORD: &'static str = "foot";

    /// The part `item` of `group`.
    pub const fn new(group: usize, item: usize) -> Self {
        Self { group, item }
    }

    /// The button `role` of the foot.
    pub const fn foot(role: FootRole) -> Self {
        Self::new(Self::FOOT, role.rank())
    }
}

/// As a command writes it: « 5.2 », « 5.reset », « foot.3 ».
impl std::fmt::Display for StopId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.group == Self::FOOT {
            return write!(f, "{}.{}", Self::FOOT_WORD, self.item);
        }
        let named = Self::NAMED.iter().find(|(_, item)| *item == self.item);
        match named {
            Some((word, _)) => write!(f, "{}.{word}", self.group),
            None => write!(f, "{}.{}", self.group, self.item),
        }
    }
}

/// A name of a part a command gave that is none ([`StopId`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoStop;

impl std::str::FromStr for StopId {
    type Err = NoStop;

    fn from_str(words: &str) -> Result<Self, NoStop> {
        let (group, item) = words.split_once('.').ok_or(NoStop)?;
        let named = Self::NAMED.iter().find(|(word, _)| *word == item);
        let item = named.map_or_else(|| item.parse().ok(), |(_, item)| Some(*item));
        let group = if group == Self::FOOT_WORD {
            Some(Self::FOOT)
        } else {
            group.parse().ok()
        };
        group
            .zip(item)
            .map(|(group, item)| Self::new(group, item))
            .ok_or(NoStop)
    }
}

/// What a part of a window is, and so what the keys do on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopRole {
    /// A button: Space or Enter presses it.
    Button,
    /// A switch.
    Switch,
    /// A box to check.
    Check,
    /// The head of a section that folds.
    Section,
    /// The swatch of a color, which opens its picker.
    Swatch,
    /// A list of choices that opens: Space or Enter opens it, the arrows move the choice.
    Choice,
    /// A field typed in: the keys are its own once Tab reaches it.
    Field,
    /// A rail: the arrows move its value.
    Slider,
    /// Lines, one chosen (the pages, a table, tiles): the arrows move the choice.
    List,
}

impl StopRole {
    /// Its name, as a command gives it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Button => "button",
            Self::Switch => "switch",
            Self::Check => "check",
            Self::Section => "section",
            Self::Swatch => "swatch",
            Self::Choice => "choice",
            Self::Field => "field",
            Self::Slider => "slider",
            Self::List => "list",
        }
    }

    /// Whether Space and Enter press it, as a click does.
    pub const fn pressed_by_keys(self) -> bool {
        !matches!(self, Self::Field | Self::Slider | Self::List)
    }

    /// Whether the arrows are its own while the keys are on it.
    pub const fn takes_arrows(self) -> bool {
        matches!(self, Self::Choice | Self::Slider | Self::List)
    }
}

/// A part of a window that is played: what Tab reaches, and what a command reads and presses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowStop {
    /// Its number in its window.
    pub id: StopId,
    /// What it is.
    pub role: StopRole,
    /// Where it lies, in the pixels of the window, shown or not.
    pub rect: Rect,
    /// Whether it can be played now: one greyed is passed over.
    pub enabled: bool,
    /// Whether it lies in the content, cut at its edges.
    pub scrolls: bool,
}

/// What a key does in a window ([`WindowFrame::key`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowKey {
    /// Not the frame's: it goes to the field typed in, or to the part the keys are on.
    Passed,
    /// Tab: the keys go to the next part (`true`: to the one before), [`WindowFrame::next`].
    Walk(bool),
    /// The part is pressed, as a click would.
    Press(StopId),
    /// The window is asked to close.
    Close,
}

/// The state of the frame of a window, kept by the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowFrame {
    head: WindowHead,
    foot: [ButtonState; FOOT_ROLES],
    /// The part the keys are on, and whether it shows them: only once the keys walked to it, never
    /// for a press of the pointer.
    at: Option<StopId>,
    shown: bool,
}

impl WindowFrame {
    /// The frame of a window that closes, is put away, is zoomed.
    pub const WINDOW: Self = Self::headed(WindowHead::WINDOW);

    /// The frame of a window that only closes.
    pub const DIALOG: Self = Self::headed(WindowHead::DIALOG);

    /// A frame under `head`.
    const fn headed(head: WindowHead) -> Self {
        Self {
            head,
            foot: [ButtonState::AT_REST; FOOT_ROLES],
            at: None,
            shown: false,
        }
    }

    /// Where the parts of its window of `room` lie, for `spec` ([`WindowPlaces::of`]).
    pub fn places(&self, setup: (&Text, &Look), room: Rect, spec: &FrameSpec<'_>) -> WindowPlaces {
        WindowPlaces::of(setup, room, (&self.head, spec))
    }

    /// The height of its head: where the content starts.
    pub fn head_height(&self, look: &Look) -> i64 {
        self.head.height(look)
    }

    /// The least size of its window for its content to have `content` ([`WindowPlaces::least`]).
    pub fn least(
        &self,
        setup: (&Text, &Look),
        spec: &FrameSpec<'_>,
        content: (i64, i64),
    ) -> (i64, i64) {
        WindowPlaces::least(setup, (&self.head, spec), content)
    }

    /// The state of the button `role` of its foot.
    pub const fn button(&self, role: FootRole) -> &ButtonState {
        &self.foot[role.rank()]
    }

    /// Makes the button `role` of its foot wait (`waits`) or play.
    pub fn set_waiting(&mut self, role: FootRole, waits: bool) {
        self.foot[role.rank()].set_disabled(waits);
    }

    /// Takes `event` for its head: the button of the window it draws that is pressed (none where
    /// the system draws them).
    pub fn event_head(
        &mut self,
        event: Event<'_>,
        look: &Look,
        places: &WindowPlaces,
    ) -> Option<WindowButton> {
        self.head.event(event, look, places.head.w)
    }

    /// Takes `event`, of the pointer, for its foot: the button pressed.
    pub fn event_foot(&mut self, event: Event<'_>, places: &WindowPlaces) -> Option<FootRole> {
        if !event.is_pointer() {
            return None;
        }
        let mut pressed = None;
        for role in FootRole::ALL {
            let rect = places.button(role);
            if rect.w > 0 && self.foot[role.rank()].event(event, rect) == Intent::Pressed {
                pressed = Some(role);
            }
        }
        pressed
    }

    /// The button of its foot at `point`.
    pub fn foot_at(places: &WindowPlaces, point: (f32, f32)) -> Option<FootRole> {
        FootRole::ALL
            .into_iter()
            .find(|role| places.button(*role).contains(point))
    }

    /// What the pointer looks like at `point`, over a button of its head or of its foot; none
    /// elsewhere, where the window says it.
    pub fn cursor_at(
        &self,
        look: &Look,
        places: &WindowPlaces,
        point: (f32, f32),
    ) -> Option<Cursor> {
        if places.head.contains(point) {
            return Some(match self.head.part_at(look, places.head.w, point) {
                WindowPart::Button(_) => Cursor::hand(false),
                WindowPart::Content | WindowPart::Drag => Cursor::Default,
            });
        }
        Self::foot_at(places, point).map(|role| self.button(role).cursor())
    }

    /// Adds the buttons of its foot at the end of `stops`: the last parts Tab reaches.
    pub fn foot_stops(&self, places: &WindowPlaces, stops: &mut Vec<WindowStop>) {
        for role in FootRole::ALL {
            let rect = places.button(role);
            if rect.w > 0 {
                stops.push(WindowStop {
                    id: StopId::foot(role),
                    role: StopRole::Button,
                    rect,
                    enabled: !self.button(role).disabled(),
                    scrolls: false,
                });
            }
        }
    }

    /// The part the keys are on.
    pub const fn at(&self) -> Option<StopId> {
        self.at
    }

    /// The part the keys are on, when it shows them.
    pub const fn shown_at(&self) -> Option<StopId> {
        if self.shown { self.at } else { None }
    }

    /// The keys go to `id`, which shows them.
    pub fn go_to(&mut self, id: StopId) {
        self.at = Some(id);
        self.shown = true;
    }

    /// The window opens, or shows another page, with the keys on `id`, which does not show them.
    pub fn begin_on(&mut self, id: StopId) {
        self.at = Some(id);
        self.shown = false;
    }

    /// No part has the keys: another page is shown.
    pub fn leave(&mut self) {
        self.at = None;
        self.shown = false;
    }

    /// The pointer pressed at `point`: Tab goes on from the part of `stops` there, which shows
    /// nothing, the pointer being what says where it is.
    pub fn pointed(&mut self, stops: &[WindowStop], places: &WindowPlaces, point: (f32, f32)) {
        self.shown = false;
        self.at = stops
            .iter()
            .find(|stop| {
                stop.rect.contains(point) && (!stop.scrolls || places.content.contains(point))
            })
            .map(|stop| stop.id);
    }

    /// The place of `id` in the walk of `stops`; gone (its line removed), just after the last part
    /// before it in its group.
    fn place_of(stops: &[WindowStop], id: StopId) -> Option<(i64, i64)> {
        let here = stops.iter().position(|stop| stop.id == id);
        let place = |rank: usize| i64::try_from(rank).unwrap_or(i64::MAX);
        here.map(|rank| (place(rank), 0)).or_else(|| {
            stops
                .iter()
                .rposition(|stop| stop.id.group == id.group && stop.id.item < id.item)
                .map(|rank| (place(rank), 1))
        })
    }

    /// The part Tab reaches from `from` (`backward`, the one before) among those of `stops` that
    /// can be played, by the walk every window shares ([`tab_target`]).
    pub fn next(stops: &[WindowStop], from: Option<StopId>, backward: bool) -> Option<StopId> {
        let from = from.and_then(|id| Self::place_of(stops, id));
        let mut played = (0..)
            .zip(stops.iter().enumerate())
            .filter_map(|(at, (rank, stop))| stop.enabled.then_some(((at, 0), rank)));
        tab_target(&mut played, from, backward)
            .and_then(|rank| stops.get(rank))
            .map(|stop| stop.id)
    }

    /// What the key `event` does in its window, whose parts are `stops`; `typing` while a field is
    /// typed in: Enter and Escape are then its own.
    pub fn key(&self, event: Event<'_>, stops: &[WindowStop], typing: bool) -> WindowKey {
        let Event::Key(key, mods) = event else {
            return WindowKey::Passed;
        };
        if let Some(backward) = tab_way(key, mods) {
            return WindowKey::Walk(backward);
        }
        if typing {
            return WindowKey::Passed;
        }
        let part = |id: StopId| stops.iter().find(|stop| stop.id == id && stop.enabled);
        match key {
            Key::Escape => WindowKey::Close,
            Key::Enter | Key::Space => {
                let at = self.at.and_then(part);
                match at {
                    Some(stop) if stop.role.pressed_by_keys() => WindowKey::Press(stop.id),
                    // A list opens the line chosen by Enter.
                    Some(stop) if stop.role == StopRole::List => WindowKey::Passed,
                    _ if key == Key::Enter => part(StopId::foot(FootRole::Act))
                        .map_or(WindowKey::Passed, |stop| WindowKey::Press(stop.id)),
                    _ => WindowKey::Passed,
                }
            }
            _ => WindowKey::Passed,
        }
    }

    /// Draws the frame of its window of `room` around the content: the ground, the head, the words
    /// of the column, of the page and of the foot, and the buttons of the foot. The window draws the
    /// rest over it (what its column and its page hold), then [`Self::draw_keys`].
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        room: Rect,
        (places, spec): (&WindowPlaces, &FrameSpec<'_>),
    ) {
        Ground::window(canvas, look, room);
        self.head
            .draw(canvas, (text, look), places.head.w, spec.title);
        if let Some(column) = &spec.column {
            Self::draw_note(canvas, (text, look), places.note, column.note);
        }
        if let Some(page) = &spec.page {
            let (title, help) = (places.title, places.help);
            draw_page_title(
                canvas,
                (text, look),
                ((title.x, title.y), title.w),
                page.title,
            );
            let mut y = help.y;
            for words in page.help.iter().filter(|words| !words.is_empty()) {
                draw_legend(canvas, text, look, ((help.x, y), help.w), words);
                y += legend_height(text, look, help.w, words) + paragraph_gap(look);
            }
        }
        let Some(foot) = &spec.foot else {
            return;
        };
        Rule::across(canvas, look, (places.foot.x, places.foot.y), places.foot.w);
        Self::draw_note(canvas, (text, look), places.foot_note, foot.note);
        for button in foot.buttons {
            Button::draw_with(
                canvas,
                (text, look),
                places.button(button.role),
                (button.words, button.kind, button.glyph),
                self.button(button.role),
            );
        }
    }

    /// Draws a line of words of the column or of the foot, muted, at `rect`; nothing for none.
    fn draw_note(canvas: &mut Canvas, (text, look): (&Text, &Look), rect: Rect, words: &str) {
        if words.is_empty() {
            return;
        }
        let style = look.setting_style;
        let at = (rect.x, text.centred(style, rect.y, rect.h));
        text.draw_within(canvas, at, style, look.muted, words, rect.w, Cut::End);
    }

    /// Draws the edge of the part of `stops` the keys walked to, over the window drawn: nothing on
    /// a field typed in (`typing`), which shows its caret.
    pub fn draw_keys(
        &self,
        canvas: &mut Canvas,
        look: &Look,
        (places, stops, typing): (&WindowPlaces, &[WindowStop], bool),
    ) {
        let Some(stop) = self
            .shown_at()
            .and_then(|id| stops.iter().find(|stop| stop.id == id))
            .filter(|stop| !(typing && stop.role == StopRole::Field))
        else {
            return;
        };
        let before = stop.scrolls.then(|| paint::clip(canvas, places.content));
        paint::keyed_edge(canvas, look, stop.rect);
        if let Some(before) = before {
            canvas.restore(before);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_kit::{self, NONE, click};
    use super::*;

    const ACT: FootButton<'static> = FootButton {
        role: FootRole::Act,
        words: "OK",
        glyph: None,
        kind: ButtonKind::Primary,
    };
    const CANCEL: FootButton<'static> = FootButton {
        role: FootRole::Cancel,
        words: "Cancel",
        glyph: None,
        kind: ButtonKind::Neutral,
    };
    const APPLY: FootButton<'static> = FootButton {
        role: FootRole::Apply,
        words: "Apply",
        glyph: None,
        kind: ButtonKind::Neutral,
    };
    const ASIDE: FootButton<'static> = FootButton {
        role: FootRole::Aside,
        words: "New folder",
        glyph: Some(Icon::FolderPlus),
        kind: ButtonKind::Neutral,
    };

    /// A window with every part.
    fn whole<'a>(buttons: &'a [FootButton<'a>]) -> FrameSpec<'a> {
        FrameSpec {
            title: "Window",
            column: Some(ColumnSpec { note: "3 projects" }),
            page: Some(PageSpec {
                title: "Page",
                actions: &[Some("Auto"), None, Some("Project")],
                help: &["What it is for.", "", "What it keeps."],
            }),
            foot: Some(FootSpec {
                note: "Saved",
                buttons,
            }),
        }
    }

    #[test]
    fn every_part_of_a_window_has_its_place_and_none_covers_another() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let (look, text) = (test_kit::look(scale), test_kit::text(scale));
            let px = |points: f64| (points * scale) as i64;
            let room = Rect::new(0, 0, px(960.0), px(600.0));
            let buttons = [ACT, ASIDE, CANCEL, APPLY];
            let places = WindowFrame::WINDOW.places((&text, &look), room, &whole(&buttons));
            let margin = look.dialog_padding;
            assert_eq!(places.head.w, room.w);
            assert_eq!(places.column.y, places.head.bottom());
            assert_eq!(places.column.w, look.nav.0);
            assert!(places.top.bottom() <= places.list.y);
            assert_eq!(places.list.bottom(), places.note.y);
            assert_eq!(places.title.x, places.column.right() + margin);
            assert_eq!(places.title.y, places.head.bottom() + margin);
            assert_eq!(places.actions[1].w, 0, "a choice not offered");
            assert_eq!(places.actions[2].right(), room.right() - margin);
            assert!(places.title.right() <= places.actions[0].x - look.gap);
            assert!(places.title.bottom() <= places.help.y);
            assert_eq!(places.content.y, places.help.bottom() + margin);
            assert_eq!(places.content.right(), room.right() - margin);
            assert!(places.content.bottom() < places.foot.y);
            assert_eq!(places.foot.bottom(), room.bottom());
            // The order of the buttons is the frame's, not the window's.
            let [aside, cancel, apply, act] = places.buttons;
            assert_eq!(aside.x, places.content.x);
            assert_eq!(places.foot_note.x, aside.right() + look.gap);
            assert!(places.foot_note.right() <= cancel.x);
            assert_eq!(cancel.right() + look.gap, apply.x);
            assert_eq!(apply.right() + look.gap, act.x);
            assert_eq!(act.right(), places.content.right());
        }
    }

    /// The buttons of the head the editor draws where the system draws none: each plays what its
    /// place says, at every scale, and a dialog only closes. Fault caught: a button drawn that
    /// plays nothing, or another one.
    #[test]
    fn the_buttons_the_head_draws_close_put_away_and_zoom_the_window() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let (look, text) = (test_kit::look(scale), test_kit::text(scale));
            let room = Rect::new(0, 0, 900, 600);
            let spec = FrameSpec {
                title: "Window",
                ..FrameSpec::default()
            };
            let pressed = |mut frame: WindowFrame| {
                let places = frame.places((&text, &look), room, &spec);
                let y = places.head.middle().1;
                let mut seen = Vec::new();
                for x in (0..room.w).rev() {
                    for event in click((x as f32, y)) {
                        let button = frame.event_head(event, &look, &places);
                        if button.is_some() && seen.last() != Some(&button) {
                            seen.push(button);
                        }
                    }
                }
                seen
            };
            let all = [
                WindowButton::Close,
                WindowButton::Zoom,
                WindowButton::Minimize,
            ];
            assert_eq!(pressed(WindowFrame::WINDOW), all.map(Some), "{scale}");
            assert_eq!(pressed(WindowFrame::DIALOG), [Some(WindowButton::Close)]);
        }
    }

    #[test]
    fn a_window_that_fills_its_room_by_itself_keeps_only_its_head() {
        let (look, text) = (test_kit::look(1.0), test_kit::text(1.0));
        let room = Rect::new(0, 0, 300, 200);
        let spec = FrameSpec {
            title: "Color",
            ..FrameSpec::default()
        };
        let frame = WindowFrame::DIALOG;
        let places = frame.places((&text, &look), room, &spec);
        assert_eq!(places.head.h, frame.head_height(&look));
        assert_eq!(places.content, room.split_top(places.head.h).1);
        assert_eq!(places.foot, Rect::default());
    }

    #[test]
    fn the_least_size_of_a_window_gives_its_content_the_size_asked() {
        // Words longer than any window of the editor has: the foot holds them whole.
        let long = FootButton {
            words: "Das neue Dokument in diesem Ordner anlegen",
            ..CANCEL
        };
        for (scale, cancel, content) in [
            (1.0, CANCEL, (40, 120)),
            (1.0, CANCEL, (700, 300)),
            (1.25, long, (40, 120)),
            (1.5, long, (40, 120)),
        ] {
            let (look, text) = (test_kit::look(scale), test_kit::text(scale));
            let buttons = [cancel, ACT];
            let spec = whole(&buttons);
            let frame = WindowFrame::WINDOW;
            let (width, height) = frame.least((&text, &look), &spec, content);
            let places = frame.places((&text, &look), Rect::new(0, 0, width, height), &spec);
            assert!(places.content.w >= content.0, "{places:?}");
            assert_eq!(places.content.h, content.1);
            assert_eq!(places.column.w, look.nav.0, "the column whole");
            let [_, cancel, _, act] = places.buttons;
            assert!(cancel.x >= places.content.x, "{places:?}");
            assert!(cancel.right() < act.x, "{places:?}");
        }
    }

    /// The parts of a window: a list of pages, a box to check, one greyed, a field, a list of
    /// choices, then its foot.
    fn stops(frame: &WindowFrame, places: &WindowPlaces) -> Vec<WindowStop> {
        let part = |item: usize, role: StopRole, enabled: bool| WindowStop {
            id: StopId::new(1, item),
            role,
            rect: Rect::new(
                places.content.x,
                places.content.y + item as i64 * 30,
                100,
                28,
            ),
            enabled,
            scrolls: true,
        };
        let mut stops = vec![
            part(0, StopRole::List, true),
            part(1, StopRole::Check, true),
            part(2, StopRole::Button, false),
            part(3, StopRole::Field, true),
            part(4, StopRole::Choice, true),
        ];
        frame.foot_stops(places, &mut stops);
        stops
    }

    #[test]
    fn tab_reaches_every_part_that_plays_then_the_foot_and_turns_round() {
        let (look, text) = (test_kit::look(1.0), test_kit::text(1.0));
        let buttons = [CANCEL, APPLY, ACT];
        let mut frame = WindowFrame::WINDOW;
        frame.set_waiting(FootRole::Apply, true);
        let spec = whole(&buttons);
        let places = frame.places((&text, &look), Rect::new(0, 0, 960, 600), &spec);
        let stops = stops(&frame, &places);
        let tab = Event::Key(Key::Tab, NONE);
        assert_eq!(frame.key(tab, &stops, true), WindowKey::Walk(false));
        let mut seen = Vec::new();
        let mut at = None;
        for _ in 0..7 {
            at = WindowFrame::next(&stops, at, false);
            seen.extend(at.map(|id| id.item));
        }
        let foot = [FootRole::Cancel.rank(), FootRole::Act.rank()];
        assert_eq!(seen, [0, 1, 3, 4, foot[0], foot[1], 0], "the greyed passed");
        let first = Some(StopId::new(1, 0));
        let last = WindowFrame::next(&stops, first, true);
        assert_eq!(last, Some(StopId::foot(FootRole::Act)), "back, round");
        // A part gone: on from the last one before it in its group.
        let gone = Some(StopId::new(1, 9));
        assert_eq!(
            WindowFrame::next(&stops, gone, false),
            Some(StopId::foot(FootRole::Cancel))
        );
        assert_eq!(
            WindowFrame::next(&stops, gone, true),
            Some(StopId::new(1, 4)),
            "back, on that one"
        );
    }

    #[test]
    fn a_part_is_named_and_found_again_by_its_name() {
        for (id, name) in [
            (StopId::new(5, 2), "5.2"),
            (StopId::new(5, StopId::RESET), "5.reset"),
            (StopId::new(5, StopId::ADD), "5.add"),
            (StopId::foot(FootRole::Act), "foot.3"),
        ] {
            assert_eq!(id.to_string(), name);
            assert_eq!(name.parse(), Ok(id));
        }
        for none in ["", "5", "foot.", "x.1", "1.x"] {
            assert_eq!(none.parse::<StopId>(), Err(NoStop), "{none}");
        }
    }

    #[test]
    fn space_and_enter_press_the_part_enter_alone_the_button_that_acts_and_escape_closes() {
        let (look, text) = (test_kit::look(1.0), test_kit::text(1.0));
        let buttons = [CANCEL, ACT];
        let mut frame = WindowFrame::WINDOW;
        let spec = whole(&buttons);
        let places = frame.places((&text, &look), Rect::new(0, 0, 960, 600), &spec);
        let stops = stops(&frame, &places);
        let key =
            |frame: &WindowFrame, key, typing| frame.key(Event::Key(key, NONE), &stops, typing);
        let act = WindowKey::Press(StopId::foot(FootRole::Act));
        assert_eq!(key(&frame, Key::Enter, false), act);
        assert_eq!(key(&frame, Key::Space, false), WindowKey::Passed);
        for item in [1, 4] {
            let id = StopId::new(1, item);
            frame.go_to(id);
            assert_eq!(key(&frame, Key::Space, false), WindowKey::Press(id));
            assert_eq!(key(&frame, Key::Enter, false), WindowKey::Press(id));
        }
        // The keys of a list and of a field typed in are their own.
        frame.go_to(StopId::new(1, 0));
        assert_eq!(key(&frame, Key::Enter, false), WindowKey::Passed);
        frame.go_to(StopId::new(1, 3));
        assert_eq!(key(&frame, Key::Enter, true), WindowKey::Passed);
        assert_eq!(key(&frame, Key::Escape, true), WindowKey::Passed);
        assert_eq!(key(&frame, Key::Escape, false), WindowKey::Close);
        assert_eq!(key(&frame, Key::Enter, false), act, "its typing ended");
    }

    #[test]
    fn the_keys_show_on_the_part_tab_reached_never_after_a_press_of_the_pointer() {
        let (look, text) = (test_kit::look(1.0), test_kit::text(1.0));
        let buttons = [CANCEL, ACT];
        let mut frame = WindowFrame::WINDOW;
        let spec = whole(&buttons);
        let room = Rect::new(0, 0, 960, 600);
        let places = frame.places((&text, &look), room, &spec);
        let stops = stops(&frame, &places);
        let drawn = |frame: &WindowFrame| {
            let mut canvas = test_kit::canvas(960, 600);
            frame.draw(&mut canvas, (&text, &look), room, (&places, &spec));
            frame.draw_keys(&mut canvas, &look, (&places, &stops, true));
            canvas.pixels_of((0, 0, 960, 600))
        };
        let rest = drawn(&frame);
        let check = stops[1];
        frame.go_to(check.id);
        assert_ne!(drawn(&frame), rest, "its edge");
        frame.pointed(&stops, &places, check.rect.middle());
        assert_eq!(frame.at(), Some(check.id), "Tab goes on from it");
        assert_eq!(drawn(&frame), rest, "nothing shown");
        frame.go_to(StopId::new(1, 3));
        assert_eq!(drawn(&frame), rest, "a field shows its caret");
    }

    #[test]
    fn a_click_on_a_button_of_the_foot_plays_it_unless_it_waits() {
        let (look, text) = (test_kit::look(1.0), test_kit::text(1.0));
        let buttons = [CANCEL, ACT];
        let mut frame = WindowFrame::WINDOW;
        let places = frame.places((&text, &look), Rect::new(0, 0, 960, 600), &whole(&buttons));
        let at = places.button(FootRole::Act).middle();
        let [down, up] = click(at);
        assert_eq!(frame.event_foot(down, &places), None);
        assert_eq!(frame.event_foot(up, &places), Some(FootRole::Act));
        frame.set_waiting(FootRole::Act, true);
        frame.event_foot(down, &places);
        assert_eq!(frame.event_foot(up, &places), None);
        assert_eq!(
            frame.cursor_at(&look, &places, at),
            Some(Cursor::NotAllowed)
        );
        assert_eq!(
            frame.cursor_at(&look, &places, places.content.middle()),
            None
        );
    }
}
