//! A list to choose from (a select): closed, it is a field showing the choice and a small chevron
//! at its end; a click, or Enter, Space or an arrow when it has the focus, opens the floating list
//! of the widgets under it (the one list of [`super::menu`]), the choice ticked and lit. The list
//! is drawn by [`Select::draw_menu`], after everything else, so that it lies over it.

use super::menu::{Choices, Menu};
use super::pointer::Pointer;
use super::{Cursor, Event, Intent, Key, Look, Rect, paint};
use crate::canvas::Canvas;
use crate::icons::{self, Icon};
use crate::text::{Cut, Text};

/// The state of a select, kept by the caller with the index chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Select {
    /// The pointer over the field.
    pointer: Pointer,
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
        let choices = Choices { options, chosen };
        if self.list.is_open() {
            // A press on the field closes the open list; the list takes the rest.
            if let Event::Down(point, _) = event
                && rect.contains(point)
            {
                return self.list.close();
            }
            return self.list.event(event, text, look, &choices, bounds);
        }
        let opens = match event {
            Event::Key(Key::Enter | Key::Space | Key::Down | Key::Up, _) => true,
            _ => {
                let down = matches!(event, Event::Down(point, _) if rect.contains(point));
                self.pointer.click(event, rect);
                down
            }
        };
        if opens {
            self.list.open_under(rect, Some(chosen));
            Intent::Opened
        } else {
            Intent::None
        }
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
