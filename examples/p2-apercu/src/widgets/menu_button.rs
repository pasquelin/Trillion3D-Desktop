//! A button that opens a menu under it (the view's display, a bar of tools): its word or its
//! glyph and a small chevron; the menu is the one floating list, its lines ticked for the choices
//! that turn on and off.

use super::menu::{Level, Lines, Menu};
use super::surface::Surface;
use super::{Button, ButtonKind, ButtonState, Event, Intent, Look, Rect, ToolButton, ToolHost};
use crate::canvas::Canvas;
use crate::icons::{self, Icon};
use crate::text::{Cut, Text};

/// The state of a button with a menu, kept by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct MenuButton {
    /// The button.
    button: ButtonState,
    /// Its menu, when open.
    menu: Menu,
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

    /// Takes `event` for the button at `rect` and its menu of `lines` within `bounds`; gives
    /// [`Intent::Opened`], [`Intent::Chosen`], [`Intent::ChosenIn`] or [`Intent::Closed`].
    pub(crate) fn event<L: Lines + ?Sized>(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        rect: Rect,
        lines: &L,
        bounds: Rect,
    ) -> Intent {
        if self.menu.is_open() {
            return self
                .menu
                .event_under(event, (text, look), rect, lines, bounds);
        }
        self.open(event, rect)
    }

    /// Its button: what a bar of tools plays when the button acts instead of opening.
    pub(super) fn button_mut(&mut self) -> &mut ButtonState {
        &mut self.button
    }

    /// Its button.
    pub(super) fn button(&self) -> &ButtonState {
        &self.button
    }

    /// Opens its menu from the button at `rect`: under it, or at its right when `beside` (a bar
    /// in a column).
    pub(super) fn open_from(&mut self, rect: Rect, beside: bool) {
        if beside {
            self.menu.open_beside(rect);
        } else {
            self.menu.open_under(rect, None);
        }
    }

    /// Closes its menu, giving [`Intent::Closed`] if it was open.
    pub(super) fn close(&mut self) -> Intent {
        self.menu.close()
    }

    /// Opens the menu under the button at `rect` when `event` presses it.
    fn open(&mut self, event: Event<'_>, rect: Rect) -> Intent {
        if self.button.event(event, rect) == Intent::Pressed {
            self.menu.open_under(rect, None);
            return Intent::Opened;
        }
        Intent::None
    }

    /// Takes `event` of the window the button at `rect` is in, its menu of `lines` in a surface
    /// of its own: closed, a click opens it; open, the keys go to the menu, and a press, the wheel
    /// or the loss of the focus there close it.
    pub(crate) fn event_button<L: Lines + ?Sized>(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        lines: &L,
    ) -> Intent {
        if self.menu.is_open() {
            // The button under the pointer is no longer lit once its menu closes.
            self.button.event(event, rect);
            return self.menu.event_opener(event, lines);
        }
        self.open(event, rect)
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

    /// Takes `event`, in the pixels of the surface of `level` (`size` large).
    pub(crate) fn event_surface<L: Lines + ?Sized>(
        &mut self,
        (level, event): (Level, Event<'_>),
        look: &Look,
        lines: &L,
        size: (i64, i64),
    ) -> Intent {
        self.menu.event_surface((level, event), look, lines, size)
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
        let side = look.glyph_small;
        let chevron = rect.right() - look.button_padding - side;
        let ink = look.faded(look.text, self.button.disabled);
        let style = look.button_style;
        let left = rect.x + look.button_padding;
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
        icons::draw(
            canvas,
            Icon::ChevronDown,
            chevron,
            rect.y + (rect.h - side) / 2,
            side,
            ink,
        );
    }

    /// Draws the button as a glyph alone at `host` with its top left at `at` (the menu « ⋯ » of a
    /// bar), raised while its menu is open.
    pub(crate) fn draw_glyph(
        &self,
        canvas: &mut Canvas,
        look: &Look,
        (host, icon): (ToolHost, Icon),
        at: (i64, i64),
    ) {
        let active = self.menu.is_open();
        ToolButton::draw(
            canvas,
            look,
            (host, icon),
            at,
            &self.button,
            (active, false, None),
        );
    }

    /// Draws its open menu of `lines` within `bounds`, after everything else.
    pub(crate) fn draw_menu<L: Lines + ?Sized>(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        lines: &L,
        bounds: Rect,
    ) {
        self.menu.draw(canvas, text, look, lines, bounds);
    }
}
