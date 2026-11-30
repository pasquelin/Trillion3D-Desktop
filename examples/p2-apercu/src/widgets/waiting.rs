//! A group of controls that waits on something else (a module off, a choice to make first):
//! greyed as a control that cannot be played is, deaf to the pointer and the keys, and saying why
//! in the tooltip of the window while the pointer rests on it. Its controls keep their place and
//! their state as the wait comes and goes; a gesture held inside when it starts waiting ends
//! without effect.

use super::{Cursor, Event, Look, Rect, paint};
use crate::canvas::Canvas;

/// The state of a group that may wait, kept by the caller around its controls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Waiting {
    /// Whether the pointer is over it.
    hover: bool,
}

impl Waiting {
    /// Takes `event` for the group at `rect`, `waiting` or not: the event its controls are given,
    /// or none while it waits. Time and a lost focus still reach them; a release reaches them as a
    /// lost focus, ending what they held.
    pub(crate) fn pass<'a>(
        &mut self,
        event: Event<'a>,
        rect: Rect,
        waiting: bool,
    ) -> Option<Event<'a>> {
        if let Event::Move(point, _) = event {
            self.hover = rect.contains(point);
        }
        if !waiting {
            return Some(event);
        }
        match event {
            Event::Tick(_) | Event::FocusLost => Some(event),
            Event::Up(..) => Some(Event::FocusLost),
            _ => None,
        }
    }

    /// Whether the tooltip of the window should say why it waits: it waits and the pointer rests
    /// on it.
    pub(crate) fn says_why(&self, waiting: bool) -> bool {
        waiting && self.hover
    }

    /// What the pointer looks like over it while it waits; `None` lets its controls say.
    pub(crate) fn cursor(&self, waiting: bool) -> Option<Cursor> {
        self.says_why(waiting).then_some(Cursor::NotAllowed)
    }

    /// Greys what its controls drew at `rect` while it waits, as a control that cannot be played
    /// is faded over the panel.
    pub(crate) fn draw(canvas: &mut Canvas, look: &Look, rect: Rect, waiting: bool) {
        if waiting {
            paint::veil(canvas, rect, look.panel, u8::MAX - look.disabled_opacity);
        }
    }
}
