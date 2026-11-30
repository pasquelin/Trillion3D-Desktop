//! A list to choose from (a select): closed, it is a field showing the choice and a small chevron
//! at its end; a click, or Enter, Space or an arrow when it has the focus, opens the floating list
//! of the widgets under it (the one list of [`super::menu`]), the choice ticked and lit. The list
//! is drawn by [`Select::draw_menu`], after everything else, so that it lies over it.

use super::menu::{Choices, Level, Lines, Menu};
use super::surface::Surface;
use super::{Cursor, Event, Intent, Key, Look, Rect, paint};
use crate::canvas::Canvas;
use crate::icons::{self, Icon};
use crate::text::{Cut, Text};

/// The state of a select, kept by the caller with the index chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Select {
    /// The list, when open.
    list: Menu,
    /// Whether it cannot be played.
    pub(crate) disabled: bool,
}

impl Select {
    /// Whether its list is open.
    pub(crate) fn is_open(&self) -> bool {
        self.list.is_open()
    }

    /// What the pointer looks like over it.
    pub(crate) fn cursor(&self) -> Cursor {
        if self.disabled {
            Cursor::NotAllowed
        } else {
            Cursor::Pointer
        }
    }

    /// The rectangle of the open list of `options`, if open.
    pub(crate) fn menu_rect(
        &self,
        text: &Text,
        look: &Look,
        (options, chosen): (&[&str], usize),
        bounds: Rect,
    ) -> Option<Rect> {
        self.list
            .rect(text, look, &Choices { options, chosen }, bounds)
    }

    /// Takes `event` for the select at `rect` of `options`, `chosen` chosen, within `bounds`;
    /// gives [`Intent::Opened`], [`Intent::Chosen`] or [`Intent::Closed`].
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        (text, look): (&Text, &Look),
        (options, chosen): (&[&str], usize),
        bounds: Rect,
    ) -> Intent {
        if self.disabled {
            return self.list.close();
        }
        if self.list.is_open() {
            let choices = Choices { options, chosen };
            return self
                .list
                .event_under(event, (text, look), rect, &choices, bounds);
        }
        self.open(event, rect, chosen)
    }

    /// Opens the list under the field at `rect`, `chosen` lit, at a press on the field, or at
    /// Enter, Space or an arrow when it has the focus.
    fn open(&mut self, event: Event<'_>, rect: Rect, chosen: usize) -> Intent {
        let opens = match event {
            Event::Key(Key::Enter | Key::Space | Key::Down | Key::Up, _) => true,
            Event::Down(point, _) => rect.contains(point),
            _ => false,
        };
        if opens {
            self.list.open_under(rect, Some(chosen));
            Intent::Opened
        } else {
            Intent::None
        }
    }

    /// Takes `event` of the window the field at `rect` is in, its list of `options` (`chosen`
    /// chosen) in a surface of its own: closed, it opens as [`Self::event`] says; open, the keys
    /// go to the list, and a press, the wheel or the loss of the focus there close it. Gives
    /// [`Intent::Opened`], [`Intent::Chosen`] or [`Intent::Closed`].
    pub(crate) fn event_field(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        (options, chosen): (&[&str], usize),
    ) -> Intent {
        self.event_lines(event, rect, (&Choices { options, chosen }, chosen))
    }

    /// [`Self::event_field`] for options read one by one (`lines`, the line `chosen` ticked by
    /// them): a list whose options are not a slice of words.
    pub(super) fn event_lines<L: Lines + ?Sized>(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        (lines, chosen): (&L, usize),
    ) -> Intent {
        if self.disabled {
            return self.list.close();
        }
        if self.list.is_open() {
            return self.list.event_opener(event, lines);
        }
        self.open(event, rect, chosen)
    }

    /// What its open list of `options` opens over the content, hanging from the field where it
    /// opened, if it is open.
    pub(crate) fn surface(
        &self,
        (text, look): (&Text, &Look),
        (options, chosen): (&[&str], usize),
    ) -> Option<Surface> {
        self.list
            .surface((text, look), &Choices { options, chosen })
    }

    /// [`Self::surface`] for options read one by one.
    pub(super) fn surface_lines<L: Lines + ?Sized>(
        &self,
        (text, look): (&Text, &Look),
        lines: &L,
    ) -> Option<Surface> {
        self.list.surface((text, look), lines)
    }

    /// Takes `event`, in the pixels of the surface of its list (`size` large).
    pub(crate) fn event_surface(
        &mut self,
        event: Event<'_>,
        look: &Look,
        (options, chosen): (&[&str], usize),
        size: (i64, i64),
    ) -> Intent {
        self.event_surface_lines(event, look, &Choices { options, chosen }, size)
    }

    /// [`Self::event_surface`] for options read one by one.
    pub(super) fn event_surface_lines<L: Lines + ?Sized>(
        &mut self,
        event: Event<'_>,
        look: &Look,
        lines: &L,
        size: (i64, i64),
    ) -> Intent {
        self.list
            .event_surface((Level::List, event), look, lines, size)
    }

    /// Draws its list of `options` at (0, 0) of the canvas of its surface, `size` large.
    pub(crate) fn draw_surface(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (options, chosen): (&[&str], usize),
        size: (i64, i64),
    ) {
        self.draw_surface_lines(canvas, (text, look), &Choices { options, chosen }, size);
    }

    /// [`Self::draw_surface`] for options read one by one.
    pub(super) fn draw_surface_lines<L: Lines + ?Sized>(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        lines: &L,
        size: (i64, i64),
    ) {
        self.list
            .draw_surface((Level::List, canvas), (text, look), lines, size);
    }

    /// Draws the field of the select at `rect`, showing `label`.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        rect: Rect,
        label: &str,
    ) {
        let disabled = self.disabled;
        paint::field_frame(canvas, look, rect, disabled, None);
        let side = look.glyph_small;
        let chevron_x = rect.right() - look.button_padding - side;
        icons::draw(
            canvas,
            Icon::ChevronDown,
            chevron_x,
            rect.y + (rect.h - side) / 2,
            side,
            look.faded(look.muted, disabled),
        );
        let style = look.field_style;
        let left = rect.x + look.button_padding;
        text.draw_within(
            canvas,
            (left, text.centred(style, rect.y, rect.h)),
            style,
            look.faded(look.text, disabled),
            label,
            (chevron_x - look.gap - left).max(0),
            Cut::End,
        );
    }

    /// Draws the open list of `options`, `chosen` ticked, within `bounds`; nothing when closed.
    pub(crate) fn draw_menu(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        (options, chosen): (&[&str], usize),
        bounds: Rect,
    ) {
        self.list
            .draw(canvas, text, look, &Choices { options, chosen }, bounds);
    }
}
