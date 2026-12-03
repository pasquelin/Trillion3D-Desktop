//! A list to choose from (a select): closed, it is a field showing the choice and a small chevron
//! at its end; a click, or Enter, Space or an arrow when it has the focus, opens the floating list
//! of the widgets under it (the one list of [`super::menu`]), the choice ticked and lit, in a
//! surface of its own ([`Select::surface`]).

use super::menu::{Choices, Level, Lines, Menu};
use super::menu_button::opens_at;
use super::surface::Surface;
use super::{Cursor, Event, Intent, Key, Look, Rect, paint};
use crate::canvas::Canvas;
use crate::icons::Icon;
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

    /// What the pointer looks like over it: the arrow, as over a list of the system, played or
    /// not.
    pub(crate) fn cursor(&self) -> Cursor {
        Cursor::Default
    }

    /// Opens the list under the field at `rect`, `chosen` lit, at a press on the field, or at
    /// Enter or Space when it has the focus; the arrows change the choice among `count` without
    /// opening it.
    fn open(&mut self, event: Event<'_>, rect: Rect, (chosen, count): (usize, usize)) -> Intent {
        match event {
            Event::Key(Key::Down, _) if chosen + 1 < count => Intent::Chosen(chosen + 1),
            Event::Key(Key::Up, _) if chosen > 0 && chosen < count => Intent::Chosen(chosen - 1),
            _ if opens_at(event, rect) => {
                self.list.open_under(rect, Some(chosen));
                Intent::Opened
            }
            _ => Intent::None,
        }
    }

    /// Takes `event` of the window the field at `rect` is in, its list of `options` (`chosen`
    /// chosen) in a surface of its own: closed, a press on it or Enter or Space opens it, an arrow
    /// changes the choice; open, the keys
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
        self.open(event, rect, (chosen, lines.count()))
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

    /// What the pointer looks like at `point` of the surface of its list of `options`, `size`
    /// large.
    pub(crate) fn surface_cursor(
        &self,
        look: &Look,
        (options, chosen): (&[&str], usize),
        at: ((i64, i64), (f32, f32)),
    ) -> Cursor {
        self.surface_cursor_lines(look, &Choices { options, chosen }, at)
    }

    /// [`Self::surface_cursor`] for options read one by one.
    pub(super) fn surface_cursor_lines<L: Lines + ?Sized>(
        &self,
        look: &Look,
        lines: &L,
        at: ((i64, i64), (f32, f32)),
    ) -> Cursor {
        self.list.cursor_at((Level::List, look), lines, at)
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

    /// The width of the field of a select of `options`: its widest choice, the chevron after it,
    /// as a list of the system sizes itself.
    pub(crate) fn width(text: &Text, look: &Look, options: &[&str]) -> i64 {
        let widest = options
            .iter()
            .map(|option| text.width(look.field_style, option))
            .max()
            .unwrap_or_default();
        widest + 2 * look.button_padding + look.list_chevron_gap + look.glyph_small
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
        self.draw_in(canvas, (text, look), rect, (label, look.text));
    }

    /// Draws the field of a select of a bar at `rect` while nothing is chosen: it shows its own
    /// `name`, in the muted ink, as its first line does.
    pub(crate) fn draw_unchosen(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        rect: Rect,
        name: &str,
    ) {
        self.draw_in(canvas, (text, look), rect, (name, look.muted));
    }

    /// Draws the field at `rect`, showing `label` in `ink`.
    fn draw_in(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (label, ink): (&str, crate::canvas::Pixel),
    ) {
        let disabled = self.disabled;
        let (left, end) = Self::draw_closed(canvas, (text, look), rect, disabled);
        let style = look.field_style;
        text.draw_within(
            canvas,
            (left, text.centred(style, rect.y, rect.h)),
            style,
            look.faded(ink, disabled),
            label,
            (end - left).max(0),
            Cut::End,
        );
    }

    /// Draws the closed box of a list at `rect`, the one writing of a select's and of a field of
    /// a file's: its frame, and its chevron at its end, the space of a button inside each edge.
    /// Gives where its words start and where they end, a little before the chevron.
    pub(super) fn draw_closed(
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        disabled: bool,
    ) -> (i64, i64) {
        paint::field_frame(canvas, look, rect, disabled, None);
        let side = look.glyph_small;
        let chevron_x = rect.right() - look.button_padding - side;
        text.icon(
            canvas,
            Icon::ChevronDown,
            chevron_x,
            rect.y + (rect.h - side) / 2,
            side,
            look.faded(look.muted, disabled),
        );
        (
            rect.x + look.button_padding,
            chevron_x - look.list_chevron_gap,
        )
    }
}
