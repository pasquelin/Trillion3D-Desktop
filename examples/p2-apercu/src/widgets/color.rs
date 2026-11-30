//! The field of a color: a swatch 32 points wide and the height of a control, its edge, a thin
//! space inside it and the color filling it (its edge turns to the accent under the pointer), then
//! its value in hexadecimal, monospace, capitals, muted. A click on the swatch asks the caller to
//! open the picker; the button that puts back the default is the one of the line of property.

use std::fmt::Write;

use super::{Cursor, Event, Intent, Look, Rect, Small, paint};
use crate::canvas::{Canvas, Pixel};
use crate::text::{Style, Text};

/// The state of the field of a color, kept by the caller with the color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ColorField {
    /// Whether the pointer is over the swatch.
    hover: bool,
    /// Whether the main button went down on the swatch.
    down: bool,
    /// Whether it cannot be played.
    pub(crate) disabled: bool,
}

impl ColorField {
    /// The swatch of the field at `rect`.
    fn swatch(look: &Look, rect: Rect) -> Rect {
        Rect::new(rect.x, rect.y, look.swatch.0, rect.h)
    }

    /// What the pointer looks like over it.
    pub(crate) fn cursor(&self) -> Cursor {
        if self.disabled {
            Cursor::NotAllowed
        } else {
            Cursor::Pointer
        }
    }

    /// Takes `event` for the field at `rect`; gives [`Intent::Opened`] when its swatch is clicked:
    /// the caller opens the picker.
    pub(crate) fn event(&mut self, event: Event<'_>, rect: Rect, look: &Look) -> Intent {
        let swatch = Self::swatch(look, rect);
        match event {
            Event::Move(point, _) => {
                self.hover = swatch.contains(point);
                Intent::None
            }
            Event::Down(point, _) => {
                self.down = swatch.contains(point);
                Intent::None
            }
            Event::Up(point, _) if std::mem::take(&mut self.down) && swatch.contains(point) => {
                if self.disabled {
                    Intent::None
                } else {
                    Intent::Opened
                }
            }
            Event::FocusLost => {
                self.down = false;
                Intent::None
            }
            _ => Intent::None,
        }
    }

    /// Draws the field at `rect` showing `color`.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        text: &Text,
        look: &Look,
        rect: Rect,
        color: Pixel,
    ) {
        let disabled = self.disabled;
        let swatch = Self::swatch(look, rect);
        let edge = if self.hover && !disabled {
            look.accent
        } else {
            look.border
        };
        paint::rounded(
            canvas,
            swatch,
            look.radius_small,
            Some(look.faded(look.surface, disabled)),
            Some((look.faded(edge, disabled), look.edge)),
        );
        let inside = look.edge + look.swatch.1;
        let fill = Rect::new(
            swatch.x + inside,
            swatch.y + inside,
            swatch.w - 2 * inside,
            swatch.h - 2 * inside,
        );
        paint::rounded(
            canvas,
            fill,
            (look.radius_small - inside).max(0),
            Some(look.faded(color, disabled)),
            None,
        );
        let written = hex(color);
        let style = Style::Readout;
        text.draw(
            canvas,
            (
                swatch.right() + look.gap,
                text.centred(style, rect.y, rect.h),
            ),
            style,
            look.faded(look.muted, disabled),
            written.as_str(),
        );
    }
}

/// `color` written in hexadecimal, `#RRGGBB`, in capitals. No allocation.
pub(crate) fn hex(color: Pixel) -> Small {
    let mut written = Small::new();
    let [blue, green, red, _] = color;
    if write!(written, "#{red:02X}{green:02X}{blue:02X}").is_err() {
        // Seven bytes always fit a small text; an empty text otherwise.
        return Small::new();
    }
    written
}
