//! A button that opens a menu under it (the view's display, a bar of tools): its word or its
//! glyph and a small chevron; the menu is the one floating list, its lines ticked for the choices
//! that turn on and off.

use super::menu::{Level, Lines, Menu};
use super::surface::Surface;
use super::{
    Button, ButtonKind, ButtonState, Event, Intent, Key, Look, Rect, ToolButton, ToolHost, paint,
};
use crate::canvas::{Canvas, Pixel, mix};
use crate::icons::Icon;
use crate::text::{Cut, Style, Text};

/// The words of a button of a glyph that writes them: the body's, as the line of title it sits in.
const LABELLED_STYLE: Style = Style::Body;

/// What put a menu on screen: what may put it away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Opening {
    /// The pointer came over its button: the pointer gone, it closes; it takes no key.
    Pointer,
    /// A click: it takes the keys; the pointer gone, it closes all the same.
    Hand,
    /// The keys (a walk of its lines): only a choice, a press away, Escape or the loss of the
    /// focus close it, never the pointer gone.
    Key,
}

/// Where the pointer is among what keeps open a menu the pointer may put away: its button, its
/// list (and the way from the button to it), its submenu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Held {
    button: bool,
    list: bool,
    sub: bool,
}

/// The state of a button with a menu, kept by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct MenuButton {
    /// The button.
    button: ButtonState,
    /// Its menu, when open.
    menu: Menu,
    /// What opened its menu, while it is open.
    by: Option<Opening>,
    /// Where the pointer is among what keeps its menu open.
    held: Held,
    /// The instant of the clock its menu closes at, the pointer gone from all that keeps it.
    leaves: Option<u64>,
    /// The instant of the clock its menu opened at, while it is open.
    since: u64,
    /// The time that passed, as the caller last gave it (`Tick`), in milliseconds.
    clock: u64,
}

/// Which of the menus of buttons open in a window stays, a window showing one menu at a time: the
/// one opened last, which closes the others at once, unless the keys walk one, which keeps the
/// screen. Every menu is seen ([`OneMenu::see`]), then each kept or closed ([`OneMenu::keep`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct OneMenu {
    /// Whether the keys walk a menu open.
    keys: bool,
    /// The instant the menu open last opened at.
    last: Option<u64>,
}

impl OneMenu {
    /// Sees `menu`, open or not.
    pub(crate) fn see(&mut self, menu: &MenuButton) {
        if let Some(at) = menu.opened_at() {
            self.keys |= menu.kept_by_keys();
            self.last = self.last.max(Some(at));
        }
    }

    /// Closes `menu` if it is open and another one stays.
    pub(crate) fn keep(&self, menu: &mut MenuButton) {
        if let Some(at) = menu.opened_at()
            && !menu.kept_by_keys()
            && (self.keys || Some(at) < self.last)
        {
            let _ = menu.close();
        }
    }
}

/// What lies between `anchor`, the button a menu hangs from, and `frame`, where the menu lies:
/// the button itself and the way across to the menu, as wide as the button. The pointer there is
/// on its way to the menu (over the margin of its shadow that covers the button or the gap).
fn bridge(anchor: Rect, frame: Rect) -> Rect {
    let span = |(a0, a1): (i64, i64), (f0, f1): (i64, i64)| {
        if a1 <= f0 {
            (a0, f0)
        } else if a0 >= f1 {
            (f1, a1)
        } else {
            (a0, a1)
        }
    };
    let (x0, x1) = span((anchor.x, anchor.right()), (frame.x, frame.right()));
    let (y0, y1) = span((anchor.y, anchor.bottom()), (frame.y, frame.bottom()));
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}

/// Whether `event` opens a list from the control at `rect`: a press on it (a list opens at the
/// press, as a desktop does, not at the release), or Enter or Space when it has the focus.
pub(super) fn opens_at(event: Event<'_>, rect: Rect) -> bool {
    match event {
        Event::Down(point, _) => rect.contains(point),
        Event::Key(Key::Enter | Key::Space, _) => true,
        _ => false,
    }
}

impl MenuButton {
    /// Whether its menu is open.
    pub(crate) fn is_open(&self) -> bool {
        self.menu.is_open()
    }

    /// The width of the button of `label`, its chevron counted.
    pub(crate) fn width(text: &Text, look: &Look, label: &str) -> i64 {
        Button::width(text, look, label) + look.glyph_small + look.gap / 2
    }

    /// Its button: what a bar of tools plays when the button acts instead of opening.
    pub(super) fn button_mut(&mut self) -> &mut ButtonState {
        &mut self.button
    }

    /// Its button.
    pub(super) fn button(&self) -> &ButtonState {
        &self.button
    }

    /// Opens its menu from the button at `rect`, `by` the pointer, a click or the keys: under it,
    /// or at its right when `beside` (a bar in a column). A menu the pointer opens or a click
    /// opens has the pointer over its button.
    pub(super) fn open_from(&mut self, rect: Rect, beside: bool, by: Opening) {
        if beside {
            self.menu.open_beside(rect);
        } else {
            self.menu.open_under(rect, None);
        }
        self.opened(by);
    }

    /// Its menu just opened, `by` the pointer, a click or the keys.
    fn opened(&mut self, by: Opening) {
        self.by = Some(by);
        self.held = Held {
            button: by != Opening::Key,
            ..Held::default()
        };
        self.leaves = None;
        self.since = self.clock;
    }

    /// The instant of the clock its menu opened at, if it is open: of two menus open, the one
    /// opened last is the one the person went to.
    pub(crate) fn opened_at(&self) -> Option<u64> {
        self.menu.is_open().then_some(self.since)
    }

    /// Closes its menu, giving [`Intent::Closed`] if it was open.
    pub(crate) fn close(&mut self) -> Intent {
        let intent = self.menu.close();
        self.forget_if_closed();
        intent
    }

    /// A menu closed forgets how it opened and where the pointer was.
    fn forget_if_closed(&mut self) {
        if !self.menu.is_open() {
            self.by = None;
            self.held = Held::default();
            self.leaves = None;
        }
    }

    /// A walk of the lines of its menu open by the keys: from then on only the keys, a choice, a
    /// press away or the loss of the focus put it away, never the pointer gone.
    fn walked(&mut self, key: Key) {
        if self.menu.is_open() && matches!(key, Key::Up | Key::Down | Key::Home | Key::End) {
            self.by = Some(Opening::Key);
            self.leaves = None;
        }
    }

    /// Whether its menu was asked for, by a click or the keys, rather than crossed by the pointer:
    /// only then does it take the keys.
    pub(crate) fn asked(&self) -> bool {
        self.menu.is_open() && matches!(self.by, Some(Opening::Hand | Opening::Key))
    }

    /// Whether its menu open is walked by the keys: the pointer gone, it stays.
    pub(crate) fn kept_by_keys(&self) -> bool {
        self.menu.is_open() && self.by == Some(Opening::Key)
    }

    /// Its menu open, crossed by the pointer, is asked for by a click: it takes the keys from now
    /// (one the keys walk stays theirs).
    pub(super) fn ask(&mut self) {
        if self.menu.is_open() && self.by == Some(Opening::Pointer) {
            self.by = Some(Opening::Hand);
        }
    }

    /// The pointer is over its button, or not (`over`): a menu the pointer may put away closes
    /// `grace` milliseconds after the pointer left its button, its list and its submenu.
    pub(super) fn pointer_on_button(&mut self, over: bool, grace: u64) {
        self.held.button = over;
        self.settle(grace);
    }

    /// The pointer moved over the window of the surface of `level` of its menu, which lies at
    /// `placed`, to `at` (none: off it), both in the pixels of the window that opened it. On the
    /// list counts the list and the way to it from its button, never the margin of its shadow
    /// elsewhere; on the submenu, the submenu.
    pub(crate) fn pointer_on_surface(
        &mut self,
        (level, placed): (Level, Rect),
        at: Option<(f32, f32)>,
        grace: u64,
    ) {
        let on = at.is_some_and(|point| {
            placed.contains(point)
                || (level == Level::List
                    && self
                        .menu
                        .anchor_rect()
                        .is_some_and(|anchor| bridge(anchor, placed).contains(point)))
        });
        match level {
            Level::List => self.held.list = on,
            Level::Sub => self.held.sub = on,
        }
        self.settle(grace);
    }

    /// Follows where the pointer is: a menu the pointer may put away, the pointer gone from all
    /// that keeps it, closes `grace` milliseconds from now (an instant already set is kept); the
    /// pointer back, nothing waits.
    fn settle(&mut self, grace: u64) {
        self.forget_if_closed();
        if !self.menu.is_open() {
            return;
        }
        let Held { button, list, sub } = self.held;
        if self.by == Some(Opening::Key) || button || list || sub {
            self.leaves = None;
        } else if self.leaves.is_none() {
            self.leaves = Some(self.clock.saturating_add(grace));
        }
    }

    /// The time that passed is `now`: a menu whose instant to close came closes, giving
    /// [`Intent::Closed`]; a submenu waited for opens.
    pub(crate) fn tick(&mut self, now: u64) -> Intent {
        self.clock = now;
        if self.leaves.is_some_and(|due| due <= now) {
            return self.close();
        }
        self.menu.ticked(now);
        Intent::None
    }

    /// Opens the menu under the button at `rect` at the press on it (not at its release), or at
    /// Enter or Space.
    fn open(&mut self, event: Event<'_>, rect: Rect) -> Intent {
        if !self.button.disabled && opens_at(event, rect) {
            self.button.event(event, rect);
            self.button.event(Event::FocusLost, rect);
            self.menu.open_under(rect, None);
            let by = match event {
                Event::Key(..) => Opening::Key,
                _ => Opening::Hand,
            };
            self.opened(by);
            return Intent::Opened;
        }
        self.button.event(event, rect);
        Intent::None
    }

    /// Takes `event` of the window the button at `rect` is in, its menu of `lines` in a surface
    /// of its own: closed, a click opens it; open, the keys go to the menu (a walk of its lines
    /// asks it by the keys), and a press, the wheel or the loss of the focus there close it.
    /// Gives [`Intent::Opened`], [`Intent::Chosen`], [`Intent::ChosenIn`] or [`Intent::Closed`].
    pub(crate) fn event_button<L: Lines + ?Sized>(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        lines: &L,
    ) -> Intent {
        if let Event::Tick(now) = event {
            return self.tick(now);
        }
        if self.menu.is_open() {
            // The button under the pointer is no longer lit once its menu closes; the press that
            // closes it is no click of the button, its release opens nothing.
            self.button.event(event, rect);
            self.button.event(Event::FocusLost, rect);
            if let Event::Key(key, _) = event {
                self.walked(key);
            }
            let intent = self.menu.event_opener(event, lines);
            self.forget_if_closed();
            return intent;
        }
        self.open(event, rect)
    }

    /// Takes `event` as [`Self::event_button`] does, for a button whose menu follows the pointer:
    /// the pointer coming over the button opens it at once (greyed: never); it stays while the
    /// pointer is on the button, on the way to the menu, on the menu or on its submenu, and closes
    /// `grace` milliseconds after the pointer left them all (the clock given by [`Self::tick`]
    /// before the move). A press on the button asks it, as a click opens it: it stays, and takes
    /// the keys. Crossed by the pointer only, it takes no key, and a press away closes it and
    /// plays where it falls ([`Intent::None`]).
    pub(crate) fn event_hover<L: Lines + ?Sized>(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        lines: &L,
        grace: u64,
    ) -> Intent {
        let open = self.menu.is_open();
        match event {
            Event::Move(point, _) => {
                self.button.event(event, rect);
                let over = rect.contains(point);
                if open {
                    self.pointer_on_button(over, grace);
                } else if over && !self.button.disabled {
                    self.menu.open_under(rect, None);
                    self.opened(Opening::Pointer);
                    return Intent::Opened;
                }
                Intent::None
            }
            Event::Down(point, _) if open && rect.contains(point) => {
                self.ask();
                Intent::None
            }
            Event::Key(..) if open && !self.asked() => Intent::None,
            Event::Down(..) | Event::Secondary(..) if open && !self.asked() => {
                let _ = self.close();
                Intent::None
            }
            _ => self.event_button(event, rect, lines),
        }
    }

    /// What its open menu of `lines` opens over the content (`Level::List`), or its submenu open
    /// (`Level::Sub`, the list lying at `list`, where its surface was placed).
    pub(crate) fn surface<L: Lines + ?Sized>(
        &self,
        (level, list): (Level, Rect),
        (text, look): (&Text, &Look),
        lines: &L,
    ) -> Option<Surface> {
        match level {
            Level::List => self.menu.surface((text, look), lines),
            Level::Sub => self.menu.sub_surface((text, look), lines, list),
        }
    }

    /// What the pointer looks like at `point` of the surface of `level`, `size` large, of its
    /// open menu of `lines`.
    pub(crate) fn surface_cursor<L: Lines + ?Sized>(
        &self,
        (level, look): (Level, &Look),
        lines: &L,
        at: ((i64, i64), (f32, f32)),
    ) -> super::Cursor {
        self.menu.cursor_at((level, look), lines, at)
    }

    /// Where the line `index` of its open menu of `lines` lies in its surface, `size` large.
    pub(crate) fn line_rect<L: Lines + ?Sized>(
        &self,
        look: &Look,
        lines: &L,
        at: ((i64, i64), usize),
    ) -> Option<Rect> {
        self.menu.line_rect(look, lines, at)
    }

    /// Takes `event`, in the pixels of the surface of `level` (`size` large).
    pub(crate) fn event_surface<L: Lines + ?Sized>(
        &mut self,
        (level, event): (Level, Event<'_>),
        look: &Look,
        lines: &L,
        size: (i64, i64),
    ) -> Intent {
        if let Event::Tick(now) = event
            && self.tick(now) == Intent::Closed
        {
            return Intent::Closed;
        }
        if let Event::Key(key, _) = event {
            self.walked(key);
        }
        let intent = self.menu.event_surface((level, event), look, lines, size);
        self.forget_if_closed();
        intent
    }

    /// The instant of the clock its menu waits for, if it waits: a submenu of its list to open, or
    /// itself to close, the pointer gone.
    pub(crate) fn due(&self) -> Option<u64> {
        [self.menu.due(), self.leaves].into_iter().flatten().min()
    }

    /// Draws the surface of `level` at (0, 0) of its canvas, `size` large.
    pub(crate) fn draw_surface<L: Lines + ?Sized>(
        &self,
        (level, canvas): (Level, &mut Canvas),
        (text, look): (&Text, &Look),
        lines: &L,
        size: (i64, i64),
    ) {
        self.menu
            .draw_surface((level, canvas), (text, look), lines, size);
    }

    /// Draws the button at `rect` with `label`: its ground, its word at its start, its chevron.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        rect: Rect,
        label: &str,
    ) {
        Button::draw(
            canvas,
            text,
            look,
            rect,
            ("", ButtonKind::Neutral),
            &self.button,
        );
        self.draw_words(canvas, (text, look), rect, (None, label, look.text));
    }

    /// Draws the button at `rect` flat, as a button of the title bar (the choice of the project in
    /// the header), `icon` before `label` if given: clear at rest, its word muted; under the
    /// pointer, held or open, on the raised surface let through, its word in the color of text.
    pub(crate) fn draw_flat_with(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (icon, label): (Option<Icon>, &str),
    ) {
        let raised = !self.button.disabled && (self.button.lit() || self.menu.is_open());
        let ink = if raised {
            let ground = mix(look.chassis, look.elevated, look.ghost_hover);
            paint::rounded(canvas, rect, look.radius_middle, Some(ground), None);
            look.text
        } else {
            look.muted
        };
        self.draw_words(canvas, (text, look), rect, (icon, label, ink));
    }

    /// The width of the flat button of `label`, with a glyph before it if `icon`, its chevron
    /// counted.
    pub(crate) fn flat_width(text: &Text, look: &Look, (icon, label): (bool, &str)) -> i64 {
        let glyph = if icon {
            look.glyph_row + look.gap / 2
        } else {
            0
        };
        Self::width(text, look, label) + glyph
    }

    /// Draws `icon` if any then `label` in `ink` at the start of the button at `rect`, and its
    /// chevron at its end.
    fn draw_words(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (icon, label, ink): (Option<Icon>, &str, Pixel),
    ) {
        let side = look.glyph_small;
        let chevron = rect.right() - look.button_padding - side;
        let ink = look.faded(ink, self.button.disabled);
        let style = look.button_style;
        let mut left = rect.x + look.button_padding;
        if let Some(icon) = icon {
            let glyph = look.glyph_row;
            text.icon(
                canvas,
                icon,
                left,
                rect.y + (rect.h - glyph) / 2,
                glyph,
                ink,
            );
            left += glyph + look.gap / 2;
        }
        let top = text.centred(style, rect.y, rect.h);
        text.draw_within(
            canvas,
            (left, top),
            style,
            ink,
            label,
            (chevron - look.gap / 2 - left).max(0),
            Cut::End,
        );
        let ink = look.faded(look.muted, self.button.disabled);
        text.icon(
            canvas,
            Icon::ChevronDown,
            chevron,
            rect.y + (rect.h - side) / 2,
            side,
            ink,
        );
    }

    /// The width of the button of a glyph that writes `label` after it ([`Self::draw_labelled`]).
    pub(crate) fn labelled_width(text: &Text, look: &Look, label: &str) -> i64 {
        let (room, gap) = look.labelled_tool;
        2 * room + look.glyph_row + gap + text.width(LABELLED_STYLE, label)
    }

    /// Draws the button at `rect` as a button of a header that writes its words after its glyph
    /// (a menu of filters): clear and muted at rest; raised in the color of text under the
    /// pointer, while its menu is open, or `active` (a filter in force); its words cut short with
    /// an ellipsis when the room is short. No chevron: its words say what it chose.
    pub(crate) fn draw_labelled(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (icon, rect): (Icon, Rect),
        (label, active): (&str, bool),
    ) {
        let raised = active || self.menu.is_open();
        let glyph = look.glyph_row;
        let (_, _, _, ink) = ToolButton::ground_in(
            canvas,
            look,
            (rect, glyph),
            &self.button,
            (raised, false, None),
        );
        let (room, gap) = look.labelled_tool;
        let left = rect.x + room;
        text.icon(
            canvas,
            icon,
            left,
            rect.y + (rect.h - glyph) / 2,
            glyph,
            ink,
        );
        let start = left + glyph + gap;
        text.draw_within(
            canvas,
            (start, text.centred(LABELLED_STYLE, rect.y, rect.h)),
            LABELLED_STYLE,
            ink,
            label,
            (rect.right() - room - start).max(0),
            Cut::End,
        );
    }

    /// Draws the button as a glyph alone at `host` with its top left at `at` (the menu « ⋯ » of a
    /// bar), raised while its menu is open.
    pub(crate) fn draw_glyph(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (host, icon): (ToolHost, Icon),
        at: (i64, i64),
    ) {
        let active = self.menu.is_open();
        ToolButton::draw_kept(
            canvas,
            (text, look),
            (host, icon),
            at,
            &self.button,
            (active, false, None),
        );
    }
}
