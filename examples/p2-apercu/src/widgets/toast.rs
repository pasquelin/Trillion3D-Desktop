//! A notification (a toast): a raised surface with its edge and the shadow of what floats, a glyph
//! of 14 points in the ink of its tone, its sentence, the button that closes it; it goes away by
//! itself after the time of the look, unless the pointer rests on it. They stack from the bottom
//! right corner of the editor, the newest at the bottom.

use super::{ButtonState, Event, Intent, Look, Rect, ToolButton, ToolHost, paint};
use crate::canvas::{Canvas, Pixel};
use crate::icons::{self, Icon};
use crate::text::{Cut, Style, Text};

/// What a notification means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ToastIntent {
    /// Nothing to do.
    None,
    /// It is closed by its button.
    Closed,
    /// Its time is over.
    Expired,
}

/// The state of a notification, kept by the caller while it is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Toast {
    /// The milliseconds it has been shown, the pointer away.
    age: u64,
    /// Whether the pointer rests on it.
    held: bool,
    /// The button that closes it.
    close: ButtonState,
}

impl Toast {
    /// The place of the notification `index` from the newest (0) in `bounds`.
    pub(crate) fn place(look: &Look, bounds: Rect, index: usize) -> Rect {
        let (width, _) = look.toast;
        let height = look.control + 2 * look.menu_padding;
        let index = i64::try_from(index).unwrap_or(i64::MAX);
        let bottom = bounds.bottom() - look.gap - index * (height + look.gap);
        Rect::new(
            bounds.right() - look.gap - width,
            bottom - height,
            width,
            height,
        )
    }

    /// The button that closes the notification at `rect`.
    fn close_at(look: &Look, rect: Rect) -> (i64, i64) {
        let (side, _) = ToolButton::sizes(look, ToolHost::Header);
        (
            rect.right() - look.menu_padding - side,
            rect.y + (rect.h - side) / 2,
        )
    }

    /// Takes `event` for the notification at `rect`.
    pub(crate) fn event(&mut self, event: Event<'_>, look: &Look, rect: Rect) -> ToastIntent {
        let close = ToolButton::rect(look, ToolHost::Header, Self::close_at(look, rect));
        if event.is_pointer() && self.close.event(event, close) == Intent::Pressed {
            return ToastIntent::Closed;
        }
        match event {
            Event::Move(point, _) => {
                self.held = rect.contains(point);
                ToastIntent::None
            }
            Event::Tick(elapsed) if !self.held => {
                self.age = self.age.saturating_add(elapsed);
                if self.age >= look.toast.1 {
                    ToastIntent::Expired
                } else {
                    ToastIntent::None
                }
            }
            _ => ToastIntent::None,
        }
    }

    /// Draws the notification at `rect`: `icon` in the ink `tone`, and `sentence`.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        rect: Rect,
        (icon, tone, sentence): (Icon, Pixel, &str),
    ) {
        paint::floating(canvas, look, rect, look.radius_middle);
        let side = look.glyph_row;
        let x = rect.x + look.menu_padding + look.field_padding;
        icons::draw(canvas, icon, x, rect.y + (rect.h - side) / 2, side, tone);
        let close = Self::close_at(look, rect);
        let left = x + side + look.gap;
        let top = text.centred(Style::Row, rect.y, rect.h);
        text.draw_within(
            canvas,
            (left, top),
            Style::Row,
            look.text,
            sentence,
            (close.0 - look.gap - left).max(0),
            Cut::End,
        );
        ToolButton::draw(
            canvas,
            look,
            (ToolHost::Header, Icon::Close),
            close,
            &self.close,
            (false, false, None),
        );
    }
}
