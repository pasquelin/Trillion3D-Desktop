//! What can be undone and redone: the last edits of the world made by a command (an entity made,
//! removed, moved, coloured again), at most [`DEPTH`] of them; the oldest is forgotten past that. A small pile of
//! the preview's own, which keeps the values an edit needs to be played back either way; the loop
//! of events plays them on the world.

use t3dd_ecs::EntityHandle;
use t3dd_math::Vec3;

use crate::swarm::{EntityValues, Tint};

/// The edits kept to undo, at most.
pub(crate) const DEPTH: usize = 64;

/// An edit of the world, with what it takes to play it back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Edit {
    /// An entity made, of these values, under this handle.
    Made(EntityValues, EntityHandle),
    /// An entity removed, of these values, under this handle (the handle it had).
    Removed(EntityValues, EntityHandle),
    /// An entity moved from a point to another.
    Moved(EntityHandle, Vec3, Vec3),
    /// An entity coloured again, from a colour to another.
    Recoloured(EntityHandle, Tint, Tint),
}

impl Edit {
    /// The edit, the entity `old` now under the handle `new`.
    fn renamed(self, old: EntityHandle, new: EntityHandle) -> Self {
        let rename = |entity: EntityHandle| if entity == old { new } else { entity };
        match self {
            Self::Made(values, entity) => Self::Made(values, rename(entity)),
            Self::Removed(values, entity) => Self::Removed(values, rename(entity)),
            Self::Moved(entity, from, to) => Self::Moved(rename(entity), from, to),
            Self::Recoloured(entity, from, to) => Self::Recoloured(rename(entity), from, to),
        }
    }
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

    /// An entity removed was made again under the handle `new` in place of `old`: every edit
    /// kept names it so, and can still be played on it.
    pub(crate) fn rename(&mut self, old: EntityHandle, new: EntityHandle) {
        for edit in self.done.iter_mut().chain(&mut self.undone) {
            *edit = edit.renamed(old, new);
        }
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
    fn an_entity_made_again_keeps_its_edits() -> Result<(), String> {
        let mut swarm = crate::swarm::Swarm::new(crate::swarm::BASE_ENTITIES, Some(120))?;
        let old = swarm.create(&EntityValues::newborn(0))?;
        let new = swarm.create(&EntityValues::newborn(1))?;
        let mut history = History::new();
        history.record(Edit::Moved(old, Vec3::ZERO, Vec3::X));
        history.record(Edit::Recoloured(new, Tint::default(), Tint::default()));
        history.rename(old, new);
        assert_eq!(
            history.undo(),
            Some(Edit::Recoloured(new, Tint::default(), Tint::default()))
        );
        assert_eq!(history.undo(), Some(Edit::Moved(new, Vec3::ZERO, Vec3::X)));
        Ok(())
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
