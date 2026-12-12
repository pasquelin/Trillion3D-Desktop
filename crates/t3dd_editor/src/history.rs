//! What can be undone and redone: the last edits of the world made by a command (an entity made,
//! removed, moved, coloured again, shown or hidden), at most a depth of them (`--history`, by
//! default [`DEPTH`]); the oldest is forgotten past that. A small pile of the editor's own, which
//! keeps the values an edit needs to be played back either way; the commands play them on the
//! world. A world made again keeps the edits of the entities it carries over; those of the
//! entities it drops are forgotten, and the log says how many.

use std::collections::VecDeque;

use t3dd_ecs::EntityHandle;
use t3dd_math::Vec3;

use crate::swarm::{EntityValues, Naming, Tint};

/// The edits kept to undo, at most, by default: the default of `editor.history.depth`.
#[cfg(test)]
pub(crate) const DEPTH: usize = crate::settings::HistorySettings::DEPTH_DEFAULT as usize;

/// The axes of an entity held (`editor.field.set`, `axis_held.N`), one each.
pub(crate) type AxesHeld = [bool; crate::numbers::AXES];

/// An edit of the world, with what it takes to play it back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Edit {
    /// An entity made, of these values, under this handle, with the axes held for it when it was
    /// removed last (none at its making): a remove undone gives them back.
    Made(EntityValues, EntityHandle, AxesHeld),
    /// An entity removed, of these values, under this handle (the handle it had), with the axes
    /// held for it then.
    Removed(EntityValues, EntityHandle, AxesHeld),
    /// An entity moved from a point to another.
    Moved(EntityHandle, Vec3, Vec3),
    /// An entity coloured again, from a colour to another.
    Recoloured(EntityHandle, Tint, Tint),
    /// An entity shown (true) or hidden.
    Shown(EntityHandle, bool),
    /// An entity named again, from a name to another.
    Renamed(EntityHandle, Naming, Naming),
}

impl Edit {
    /// The edit, the entity `old` now under the handle `new`.
    fn renamed(self, old: EntityHandle, new: EntityHandle) -> Self {
        let rename = |entity: EntityHandle| if entity == old { new } else { entity };
        match self {
            Self::Made(values, entity, axes) => Self::Made(values, rename(entity), axes),
            Self::Removed(values, entity, axes) => Self::Removed(values, rename(entity), axes),
            Self::Moved(entity, from, to) => Self::Moved(rename(entity), from, to),
            Self::Recoloured(entity, from, to) => Self::Recoloured(rename(entity), from, to),
            Self::Shown(entity, shown) => Self::Shown(rename(entity), shown),
            Self::Renamed(entity, from, to) => Self::Renamed(rename(entity), from, to),
        }
    }

    /// The entity it names.
    fn entity(self) -> EntityHandle {
        match self {
            Self::Made(_, entity, _)
            | Self::Removed(_, entity, _)
            | Self::Moved(entity, ..)
            | Self::Recoloured(entity, ..)
            | Self::Shown(entity, _)
            | Self::Renamed(entity, ..) => entity,
        }
    }
}

/// The two piles of the scene: the edits to undo, the newest last, and those undone that can be
/// redone; and whether the scene is the document in front, the one Undo and Redo act on (charte
/// §5.6): while another is, they have nothing to act on.
#[derive(Debug)]
pub(crate) struct History {
    done: VecDeque<Edit>,
    undone: VecDeque<Edit>,
    depth: usize,
    in_front: bool,
    /// Whether an edit done was forgotten since the opening (past the room of the pile, with the
    /// boxes of a world made again, or by clearing the history): undoing everything no longer goes
    /// back to the scene as it opened. Clearing never sets it back.
    trimmed: bool,
}

impl History {
    /// Empty piles of `depth` edits at most (one at least), their room reserved once; the scene
    /// in front, as the editor opens on it.
    pub(crate) fn new(depth: usize) -> Self {
        let depth = depth.max(1);
        Self {
            done: VecDeque::with_capacity(depth),
            undone: VecDeque::with_capacity(depth),
            depth,
            in_front: true,
            trimmed: false,
        }
    }

    /// Keeps `depth` edits at most (one at least) from now on (`editor.history.depth` written): the
    /// oldest past it forgotten, to undo and to redo; the room reserved for it. Whether a step was
    /// forgotten: what shows the history (its panel, the mark of a scene not saved) is then to be
    /// shown again. Off the images.
    pub(crate) fn set_depth(&mut self, depth: usize) -> bool {
        let depth = depth.max(1);
        if depth == self.depth {
            return false;
        }
        let over = self.done.len().saturating_sub(depth);
        self.trimmed |= over > 0;
        self.done.drain(..over);
        let over_undone = self.undone.len().saturating_sub(depth);
        self.undone.drain(..over_undone);
        for pile in [&mut self.done, &mut self.undone] {
            pile.shrink_to(depth);
            pile.reserve_exact(depth.saturating_sub(pile.len()));
        }
        self.depth = depth;
        over > 0 || over_undone > 0
    }

    /// Whether an edit done was forgotten since the opening: the oldest step kept is then not the
    /// scene as it opened.
    pub(crate) fn trimmed(&self) -> bool {
        self.trimmed
    }

    /// Whether the scene was edited and not saved since: an edit is left to undo, or one done was
    /// forgotten (the editor saves nothing yet). The one rule the header and the tab of the scene
    /// read for their mark.
    pub(crate) fn unsaved(&self) -> bool {
        !self.done.is_empty() || self.trimmed
    }

    /// Whether the scene, whose edits these are, is the document in front.
    pub(crate) fn in_front(&self) -> bool {
        self.in_front
    }

    /// The scene is the document in front (`in_front`), or another is, or the welcome; whether
    /// that changed.
    pub(crate) fn set_in_front(&mut self, in_front: bool) -> bool {
        std::mem::replace(&mut self.in_front, in_front) != in_front
    }

    /// An edit made by a command: it can be undone; what was undone can no longer be redone.
    pub(crate) fn record(&mut self, edit: Edit) {
        self.undone.clear();
        self.trimmed |= push_bounded(&mut self.done, edit, self.depth);
    }

    /// Every edit forgotten, to undo and to redo; their room is kept. The scene as it stands is
    /// the oldest step from now: an edit done forgotten leaves it apart from the scene as it
    /// opened.
    pub(crate) fn clear(&mut self) {
        self.trimmed |= !self.done.is_empty();
        self.done.clear();
        self.undone.clear();
    }

    /// The edit to undo, if any, taken off its pile; once played back, [`History::undone`].
    pub(crate) fn undo(&mut self) -> Option<Edit> {
        self.done.pop_back()
    }

    /// The edit undone, as played back (a handle may have changed): it can be redone.
    pub(crate) fn undone(&mut self, edit: Edit) {
        push_bounded(&mut self.undone, edit, self.depth);
    }

    /// The edit to redo, if any, taken off its pile; once played again, [`History::redone`].
    pub(crate) fn redo(&mut self) -> Option<Edit> {
        self.undone.pop_back()
    }

    /// The edit redone, as played again: it can be undone, and the rest stays to redo.
    pub(crate) fn redone(&mut self, edit: Edit) {
        self.trimmed |= push_bounded(&mut self.done, edit, self.depth);
    }

    /// An entity removed was made again under the handle `new` in place of `old`: every edit
    /// kept names it so, and can still be played on it.
    pub(crate) fn rename(&mut self, old: EntityHandle, new: EntityHandle) {
        for edit in self.done.iter_mut().chain(&mut self.undone) {
            *edit = edit.renamed(old, new);
        }
    }

    /// The world was made again: the edits of the entities `kept` gives a new handle for are
    /// renamed, the others forgotten; how many were forgotten.
    pub(crate) fn carry_over(
        &mut self,
        kept: impl Fn(EntityHandle) -> Option<EntityHandle>,
    ) -> usize {
        let (done, before) = (self.done.len(), self.done.len() + self.undone.len());
        for pile in [&mut self.done, &mut self.undone] {
            pile.retain_mut(|edit| match kept(edit.entity()) {
                Some(new) => {
                    *edit = edit.renamed(edit.entity(), new);
                    true
                }
                None => false,
            });
        }
        self.trimmed |= self.done.len() < done;
        before - self.done.len() - self.undone.len()
    }

    /// Every step, the oldest first: those done (true), then those undone that can be redone, the
    /// next to redo first.
    pub(crate) fn steps(&self) -> impl Iterator<Item = (&Edit, bool)> {
        self.done
            .iter()
            .map(|edit| (edit, true))
            .chain(self.undone.iter().rev().map(|edit| (edit, false)))
    }

    /// The edits to undo and those to redo: how many of each.
    pub(crate) fn depths(&self) -> (usize, usize) {
        (self.done.len(), self.undone.len())
    }
}

/// Pushes `edit` on `pile`, the oldest forgotten past `depth`: never beyond its room, and
/// without moving the others. Whether one was forgotten.
fn push_bounded(pile: &mut VecDeque<Edit>, edit: Edit, depth: usize) -> bool {
    let full = pile.len() >= depth;
    if full {
        pile.pop_front();
    }
    pile.push_back(edit);
    full
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An edit told apart from the others by `rank`.
    fn edit(rank: u64) -> Edit {
        Edit::Made(
            EntityValues::newborn(u32::try_from(rank).unwrap_or_default()),
            EntityHandle::DANGLING,
            AxesHeld::default(),
        )
    }

    #[test]
    fn undo_then_redo_then_a_new_edit_forgets_the_redo() {
        let mut history = History::new(DEPTH);
        assert_eq!(history.undo(), None);
        history.record(edit(1));
        history.record(edit(2));
        assert_eq!(history.undo(), Some(edit(2)));
        history.undone(edit(2));
        assert_eq!(history.depths(), (1, 1));
        assert_eq!(history.redo(), Some(edit(2)));
        history.redone(edit(2));
        assert_eq!(history.depths(), (2, 0));
        assert_eq!(history.undo(), Some(edit(2)));
        history.undone(edit(2));
        history.record(edit(3));
        assert_eq!(history.depths(), (2, 0), "a new edit: nothing to redo");
        assert_eq!(history.carry_over(|_| None), 2);
        assert_eq!(history.depths(), (0, 0));
    }

    #[test]
    fn the_scene_is_in_front_at_the_opening_and_says_when_that_changes() {
        let mut history = History::new(DEPTH);
        assert!(history.in_front());
        assert!(!history.set_in_front(true), "no change");
        assert!(history.set_in_front(false));
        assert!(!history.in_front());
        assert!(!history.set_in_front(false));
        assert!(history.set_in_front(true));
    }

    #[test]
    fn an_entity_made_again_keeps_its_edits() -> Result<(), String> {
        let mut swarm = crate::swarm::Swarm::new(crate::swarm::BASE_ENTITIES, Some(120))?;
        let old = swarm.create(&EntityValues::newborn(0))?;
        let new = swarm.create(&EntityValues::newborn(1))?;
        let mut history = History::new(DEPTH);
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
        let mut history = History::new(DEPTH);
        let room = history.done.capacity();
        let depth = DEPTH as u64;
        for rank in 0..(depth + 10) {
            history.record(edit(rank));
        }
        assert_eq!(history.depths(), (DEPTH, 0));
        assert_eq!(history.done.capacity(), room, "never grown");
        assert_eq!(history.undo(), Some(edit(depth + 9)));
    }

    #[test]
    fn the_history_says_when_its_oldest_steps_were_forgotten() {
        let mut history = History::new(2);
        history.record(edit(1));
        history.record(edit(2));
        assert!(
            !history.trimmed(),
            "the scene as it opened is still reached"
        );
        history.record(edit(3));
        assert!(history.trimmed(), "the first edit forgotten past the room");
        history.undo();
        history.undo();
        assert!(
            history.unsaved(),
            "all undone, the scene still apart from the one opened"
        );
        let mut history = History::new(2);
        history.record(edit(4));
        assert_eq!(history.carry_over(|_| None), 1);
        assert!(
            history.trimmed(),
            "an edit done forgotten with a world made again"
        );
        assert!(history.unsaved());
    }

    #[test]
    fn clearing_the_history_keeps_the_scene_unsaved_when_it_was_edited() {
        let mut history = History::new(DEPTH);
        history.record(edit(1));
        if let Some(undone) = history.undo() {
            history.undone(undone);
        }
        history.clear();
        assert!(
            !history.unsaved() && !history.trimmed(),
            "all undone then cleared: the scene as it opened"
        );
        history.record(edit(2));
        history.clear();
        assert!(history.unsaved(), "edited then cleared: still not saved");
        assert!(
            history.trimmed(),
            "its oldest step is no longer the scene as it opened"
        );
    }

    /// Ten edits, the depth written down to two: the panel of the history shows two steps past
    /// its first line, and the depth says that what shows them is to be shown again.
    #[test]
    fn the_panel_shows_the_steps_a_smaller_depth_keeps() {
        let mut history = History::new(DEPTH);
        for rank in 0..10 {
            history.record(edit(rank));
        }
        assert_eq!(history.steps().count(), 10);
        assert!(
            history.set_depth(2),
            "steps forgotten: the panel painted again"
        );
        assert_eq!(history.steps().count(), 2, "the panel shows two steps");
        assert!(history.unsaved(), "the scene still marked not saved");
    }

    /// A depth written while the editor runs is taken at once: smaller, the oldest steps are
    /// forgotten and the history is marked trimmed; larger, more are kept (M1).
    #[test]
    fn a_depth_written_is_taken_at_once() {
        let mut history = History::new(DEPTH);
        for rank in 0..6 {
            history.record(edit(rank));
        }
        assert!(history.set_depth(2), "steps forgotten: shown again");
        assert_eq!(history.depths().0, 2);
        assert!(history.trimmed(), "the oldest forgotten");
        assert_eq!(history.undo(), Some(edit(5)));
        assert_eq!(history.undo(), Some(edit(4)));
        assert_eq!(history.undo(), None);
        assert!(
            !history.set_depth(8),
            "nothing forgotten: nothing to show again"
        );
        for rank in 0..8 {
            history.record(edit(rank));
        }
        assert_eq!(history.depths().0, 8);
    }
}
