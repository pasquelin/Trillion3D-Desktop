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

/// The state of a button with a menu, kept by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct MenuButton {
    /// The button.
    button: ButtonState,
    /// Its menu, when open.
    menu: Menu,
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

    /// Opens the menu under the button at `rect` at the press on it (not at its release), or at
    /// Enter or Space.
    fn open(&mut self, event: Event<'_>, rect: Rect) -> Intent {
        if !self.button.disabled && opens_at(event, rect) {
            self.button.event(event, rect);
            self.button.event(Event::FocusLost, rect);
            self.menu.open_under(rect, None);
            return Intent::Opened;
        }
        self.button.event(event, rect);
        Intent::None
    }

    /// Takes `event` of the window the button at `rect` is in, its menu of `lines` in a surface
    /// of its own: closed, a click opens it; open, the keys go to the menu, and a press, the wheel
    /// or the loss of the focus there close it. Gives [`Intent::Opened`], [`Intent::Chosen`],
    /// [`Intent::ChosenIn`] or [`Intent::Closed`].
    pub(crate) fn event_button<L: Lines + ?Sized>(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        lines: &L,
    ) -> Intent {
        if self.menu.is_open() {
            // The button under the pointer is no longer lit once its menu closes; the press that
            // closes it is no click of the button, its release opens nothing.
            self.button.event(event, rect);
            self.button.event(Event::FocusLost, rect);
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
        self.menu.event_surface((level, event), look, lines, size)
    }

    /// The instant of the clock a submenu of its list waited for opens at, if one waits.
    pub(crate) fn due(&self) -> Option<u64> {
        self.menu.due()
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
