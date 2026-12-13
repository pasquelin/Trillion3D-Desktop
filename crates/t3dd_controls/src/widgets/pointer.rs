//! The pointer over a part of a control, written once for all: whether it is over it, whether the
//! main button went down on it, and whether a release on it completes a click.

use super::{Event, Rect};

/// The pointer over a part of a control.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pointer {
    /// Whether the main button went down on it and is not up yet.
    down: bool,
    /// Whether the pointer is over it.
    hover: bool,
}

impl Pointer {
    /// At rest: not over it, not down.
    pub const AT_REST: Self = Self {
        down: false,
        hover: false,
    };

    /// Not down, over it if `hover`: as the layer that drew it knows the pointer.
    pub const fn hovering(hover: bool) -> Self {
        Self { down: false, hover }
    }

    /// Takes `event` over `rect`: whether it completes a click (the main button down on it, then
    /// up on it). Keys are not the pointer's: the control takes them.
    pub fn click(&mut self, event: Event<'_>, rect: Rect) -> bool {
        match event {
            Event::Down(point, _) => {
                self.down = rect.contains(point);
                false
            }
            Event::Move(point, _) => {
                self.hover = rect.contains(point);
                false
            }
            Event::Up(point, _) => std::mem::take(&mut self.down) && rect.contains(point),
            // The window no longer active: nothing stays pressed nor lit under a pointer it no
            // longer follows.
            Event::FocusLost => {
                *self = Self::AT_REST;
                false
            }
            _ => false,
        }
    }

    /// Lets go of a press: the next release completes no click.
    #[inline]
    pub fn let_go(&mut self) {
        self.down = false;
    }

    /// Whether the pointer is over it.
    pub fn hover(&self) -> bool {
        self.hover
    }

    /// Whether the main button is down on it.
    pub fn is_down(&self) -> bool {
        self.down
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::Mods;

    #[test]
    fn a_click_is_down_and_up_on_the_part() {
        let rect = Rect::new(0, 0, 10, 10);
        let mods = Mods::default();
        let mut pointer = Pointer::default();
        assert!(!pointer.click(Event::Down((5.0, 5.0), mods), rect));
        assert!(pointer.is_down());
        assert!(pointer.click(Event::Up((5.0, 5.0), mods), rect));
        pointer.click(Event::Down((5.0, 5.0), mods), rect);
        assert!(
            !pointer.click(Event::Up((50.0, 5.0), mods), rect),
            "released away"
        );
        pointer.click(Event::Down((50.0, 5.0), mods), rect);
        assert!(
            !pointer.click(Event::Up((5.0, 5.0), mods), rect),
            "pressed away"
        );
        pointer.click(Event::Move((5.0, 5.0), mods), rect);
        assert!(pointer.hover());
    }
}
