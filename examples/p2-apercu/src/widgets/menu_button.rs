//! A button that opens a menu under it (the view's display, a bar of tools): its word or its
//! glyph and a small chevron; the menu is the one floating list, its lines ticked for the choices
//! that turn on and off.

use super::menu::{Lines, Menu};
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
            if let Event::Down(point, _) = event
                && rect.contains(point)
            {
                return self.menu.close();
            }
            return self.menu.event(event, text, look, lines, bounds);
        }
        if self.button.event(event, rect) == Intent::Pressed {
            self.menu.open_under(rect, None);
            return Intent::Opened;
        }
        Intent::None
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
