//! What can be undone and redone: the last edits of the world made by a command (an entity made,
//! removed), at most [`DEPTH`] of them; the oldest is forgotten past that. A small pile of
//! the preview's own, which keeps the values an edit needs to be played back either way; the loop
//! of events plays them on the world.

use t3dd_ecs::EntityHandle;

use crate::swarm::EntityValues;

/// The edits kept to undo, at most.
pub(crate) const DEPTH: usize = 64;

/// An edit of the world, with what it takes to play it back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Edit {
    /// An entity made, of these values, under this handle.
    Made(EntityValues, EntityHandle),
    /// An entity removed, of these values, under this handle (the handle it had).
    Removed(EntityValues, EntityHandle),
}

/// The two piles: the edits to undo, the newest last, and those undone that can be redone.
#[derive(Debug)]
pub(crate) struct History {
    done: Vec<Edit>,
    undone: Vec<Edit>,
}

impl History {
    /// Empty piles, their room reserved once.
    pub(crate) fn new() -> Self {
        Self {
            done: Vec::with_capacity(DEPTH),
            undone: Vec::with_capacity(DEPTH),
        }
    }

    /// An edit made by a command: it can be undone; what was undone can no longer be redone.
    pub(crate) fn record(&mut self, edit: Edit) {
        self.undone.clear();
        push_bounded(&mut self.done, edit);
    }

    /// The edit to undo, if any, taken off its pile; once played back, [`History::undone`].
    pub(crate) fn undo(&mut self) -> Option<Edit> {
        self.done.pop()
    }

    /// The edit undone, as played back (a handle may have changed): it can be redone.
    pub(crate) fn undone(&mut self, edit: Edit) {
        push_bounded(&mut self.undone, edit);
    }

    /// The edit to redo, if any, taken off its pile; once played again, [`History::redone`].
    pub(crate) fn redo(&mut self) -> Option<Edit> {
        self.undone.pop()
    }

    /// The edit redone, as played again: it can be undone, and the rest stays to redo.
    pub(crate) fn redone(&mut self, edit: Edit) {
        push_bounded(&mut self.done, edit);
    }

    /// Forgets everything: the world was made again.
    pub(crate) fn clear(&mut self) {
        self.done.clear();
        self.undone.clear();
    }

    /// The edits that can be undone, and redone.
    pub(crate) fn counts(&self) -> (usize, usize) {
        (self.done.len(), self.undone.len())
    }
}

/// Pushes `edit` on `pile`, the oldest forgotten past [`DEPTH`]: never beyond its room.
fn push_bounded(pile: &mut Vec<Edit>, edit: Edit) {
    if pile.len() == DEPTH {
        pile.remove(0);
    }
    pile.push(edit);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An edit told apart from the others by `rank`.
    fn edit(rank: u64) -> Edit {
        Edit::Made(EntityValues::newborn(rank), EntityHandle::DANGLING)
    }

    #[test]
    fn undo_then_redo_then_a_new_edit_forgets_the_redo() {
        let mut history = History::new();
        assert_eq!(history.undo(), None);
        history.record(edit(1));
        history.record(edit(2));
        assert_eq!(history.undo(), Some(edit(2)));
        history.undone(edit(2));
        assert_eq!(history.counts(), (1, 1));
        assert_eq!(history.redo(), Some(edit(2)));
        history.redone(edit(2));
        assert_eq!(history.counts(), (2, 0));
        assert_eq!(history.undo(), Some(edit(2)));
        history.undone(edit(2));
        history.record(edit(3));
        assert_eq!(history.counts(), (2, 0), "a new edit: nothing to redo");
        history.clear();
        assert_eq!(history.counts(), (0, 0));
    }

    #[test]
    fn the_pile_keeps_its_newest_within_its_room() {
        let mut history = History::new();
        let room = history.done.capacity();
        let depth = DEPTH as u64;
        for rank in 0..(depth + 10) {
            history.record(edit(rank));
        }
        assert_eq!(history.counts(), (DEPTH, 0));
        assert_eq!(history.done.capacity(), room, "never grown");
        assert_eq!(history.undo(), Some(edit(depth + 9)));
    }
}
