//! One answer out of several, written once: the engine that lights a line under the pointer,
//! chooses on a click released on the line it went down on, and moves the choice by the arrows;
//! and what an answer is. The list of categories of a window ([`super::NavList`]) and the tabs
//! wear it.

use super::{Event, Intent, Key, Rect};
use crate::icons::Icon;

/// The engine of one answer out of `count`, the places of the answers given by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Choice {
    /// The answer under the pointer.
    hover: Option<usize>,
    /// The answer the main button went down on.
    down: Option<usize>,
}

impl Choice {
    /// The answer the main button went down on, while it is down.
    pub(crate) fn pressed(&self) -> Option<usize> {
        self.down
    }

    /// The answer under the pointer.
    pub(crate) fn hover(&self) -> Option<usize> {
        self.hover
    }

    /// Takes `event` for `count` answers, the one at `place(index)`; `chosen` is the answer now
    /// (`count` for none: then every click chooses and the keys move nothing).
    /// `next` and `back` are the keys that move the choice (Down and Up for a column, Right and
    /// Left for a row). Gives [`Intent::Chosen`] for a new answer.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        (count, place): (usize, impl Fn(usize) -> Rect),
        chosen: usize,
        (next, back): (Key, Key),
    ) -> Intent {
        let under = |point| (0..count).find(|index| place(*index).contains(point));
        match event {
            Event::Move(point, _) => {
                self.hover = under(point);
                Intent::None
            }
            Event::Down(point, _) => {
                self.down = under(point);
                Intent::None
            }
            Event::Up(point, _) => match (self.down.take(), under(point)) {
                (Some(down), Some(up)) if down == up && up != chosen => Intent::Chosen(up),
                _ => Intent::None,
            },
            Event::Key(key, _) if key == next && chosen + 1 < count => Intent::Chosen(chosen + 1),
            Event::Key(key, _) if key == back && chosen > 0 && chosen < count => {
                Intent::Chosen(chosen - 1)
            }
            Event::FocusLost => {
                self.down = None;
                Intent::None
            }
            _ => Intent::None,
        }
    }
}

/// An answer: a glyph, a word, or both.
pub(crate) type Answer<'a> = (Option<Icon>, &'a str);
