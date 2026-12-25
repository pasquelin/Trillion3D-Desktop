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

/// A state of the scene, as its history names it (`009-editeur`):
/// the state after the edit of a stamp at the top of the pile (stamps are never given twice), or
/// the pile empty in an epoch. What an empty pile stands for changes each time edits are forgotten
/// (the oldest past the room, the pile cleared, a world made again, a new document): each such
/// forgetting starts another epoch, so that an empty pile of before is never taken for one of now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Point {
    Edit(u64),
    Empty(u64),
}

/// Where the scene stands against its file: the state it held when it was last written or
/// opened, or lost, when that state can no longer be reached by undo or redo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Saved {
    At(Point),
    Lost,
}

/// An edit kept, with the stamp it was given when it was made: undone and redone, it keeps it, so
/// that the state of the scene after it is named by it.
type Stamped = (u64, Edit);

/// One of the two piles of the history: the edits done, to undo, or those undone, to redo. Undo
/// takes from the first and puts on the second; redo the other way round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pile {
    Done,
    Undone,
}

/// The two piles of the scene: the edits to undo, the newest last, and those undone that can be
/// redone; and whether the scene is the document in front, the one Undo and Redo act on (charte
/// §5.6): while another is, they have nothing to act on.
#[derive(Debug)]
pub(crate) struct History {
    done: VecDeque<Stamped>,
    undone: VecDeque<Stamped>,
    depth: usize,
    in_front: bool,
    /// Whether an edit done was forgotten since the opening (past the room of the pile, with the
    /// boxes of a world made again, or by clearing the history): undoing everything no longer goes
    /// back to the scene as it opened. Clearing never sets it back.
    trimmed: bool,
    /// The stamp the next edit made is given.
    next_stamp: u64,
    /// The stamp of the edit undo or redo took off its pile, and that pile, until it is played
    /// back.
    in_hand: Option<(u64, Pile)>,
    /// The move of a gesture under way (`editor.position.set`), not yet a step of the pile: from
    /// where the gesture found the entity to where it is now, with a stamp given anew each time it
    /// moves. It names the state of the scene as an edit does, so that a gesture nobody ends is
    /// still seen as a change, saved, and undone.
    open: Option<Stamped>,
    /// The epoch of an empty pile ([`Point::Empty`]).
    epoch: u64,
    /// The state of the scene its file holds.
    saved: Saved,
}

impl History {
    /// Empty piles of `depth` edits at most (one at least), their room reserved once; the scene
    /// in front, as the editor opens on it, and as its file holds it.
    pub(crate) fn new(depth: usize) -> Self {
        let depth = depth.max(1);
        Self {
            done: VecDeque::with_capacity(depth),
            undone: VecDeque::with_capacity(depth),
            depth,
            in_front: true,
            trimmed: false,
            next_stamp: 0,
            in_hand: None,
            open: None,
            epoch: 0,
            saved: Saved::At(Point::Empty(0)),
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
        let over = self.forget_past(Pile::Done, depth);
        let over_undone = self.forget_past(Pile::Undone, depth);
        for pile in [&mut self.done, &mut self.undone] {
            pile.shrink_to(depth);
            pile.reserve_exact(depth.saturating_sub(pile.len()));
        }
        self.depth = depth;
        over || over_undone
    }

    /// Forgets the oldest edits of `pile` past `depth`, each in its turn; whether one was.
    fn forget_past(&mut self, pile: Pile, depth: usize) -> bool {
        let over = self.pile(pile).len().saturating_sub(depth);
        for _ in 0..over {
            if let Some((stamp, _)) = self.pile(pile).pop_front() {
                self.forgot(pile, stamp);
            }
        }
        over > 0
    }

    /// The edits of `pile`.
    fn pile(&mut self, pile: Pile) -> &mut VecDeque<Stamped> {
        match pile {
            Pile::Done => &mut self.done,
            Pile::Undone => &mut self.undone,
        }
    }

    /// Whether an edit done was forgotten since the opening: the oldest step kept is then not the
    /// scene as it opened.
    pub(crate) fn trimmed(&self) -> bool {
        self.trimmed
    }

    /// Whether the scene was edited since its file was last written or opened: the edit at the
    /// top of the pile is not the one it was then (an undo back to it makes the scene saved
    /// again), or that state can no longer be reached. The one rule the header, the tab of the
    /// scene, the window and the commands that close read.
    pub(crate) fn unsaved(&self) -> bool {
        match self.saved {
            Saved::At(point) => point != self.point(),
            Saved::Lost => true,
        }
    }

    /// The state of the scene now, as a writing of its file names it ([`Self::mark_saved`]): the
    /// stamp of the edit at the top of the pile — the move of a gesture under way first —, or the
    /// epoch of the pile empty.
    pub(crate) fn point(&self) -> Point {
        self.open
            .as_ref()
            .or_else(|| self.done.back())
            .map_or(Point::Empty(self.epoch), |(stamp, _)| Point::Edit(*stamp))
    }

    /// The file of the scene now holds the state `point` named when its image was taken: the
    /// scene is saved while the history stands there. A state no longer kept in either pile, or
    /// an empty pile of another epoch, cannot be reached again: the scene stays not saved.
    pub(crate) fn mark_saved(&mut self, point: Point) {
        let reachable = match point {
            Point::Edit(stamp) => self.keeps(stamp),
            Point::Empty(epoch) => epoch == self.epoch,
        };
        self.saved = if reachable {
            Saved::At(point)
        } else {
            Saved::Lost
        };
    }

    /// A new epoch of the empty pile: what it stood for is forgotten.
    fn forget_empty(&mut self) {
        self.epoch += 1;
    }

    /// Whether the edit `stamp` is kept, to undo or to redo.
    fn keeps(&self, stamp: u64) -> bool {
        self.done
            .iter()
            .chain(&self.open)
            .chain(&self.undone)
            .any(|(known, _)| *known == stamp)
    }

    /// The scene shown is held by no file as it stands (a rescue copy restored): it has changes not
    /// saved until it is written, whatever is undone.
    pub(crate) fn mark_unsaved(&mut self) {
        self.saved = Saved::Lost;
    }

    /// A new document: every edit forgotten, their room kept, the scene as its file holds it.
    pub(crate) fn reset(&mut self) {
        self.trimmed = false;
        self.in_hand = None;
        self.open = None;
        self.forget_all();
        self.saved = Saved::At(Point::Empty(self.epoch));
    }

    /// Both piles emptied, their room kept, and a new epoch of the empty pile.
    fn forget_all(&mut self) {
        self.done.clear();
        self.undone.clear();
        self.forget_empty();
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
        self.settle();
        let stamp = self.new_stamp();
        self.make((stamp, edit));
    }

    /// The edit `stamped` made: what was undone can no longer be redone.
    fn make(&mut self, stamped: Stamped) {
        // A depth of zero forgets every step undone, the oldest first.
        self.forget_past(Pile::Undone, 0);
        self.push(Pile::Done, stamped);
    }

    /// A gesture put `entity`, found at `from`, at `to`: the step it will make, should nothing end
    /// it. The gesture of another entity makes its own step first; back where it began, the
    /// gesture makes none, and what was undone can be redone still.
    pub(crate) fn drag(&mut self, entity: EntityHandle, from: Vec3, to: Vec3) {
        let from = self.taken_from(entity).unwrap_or(from);
        let edit = Edit::Moved(entity, from, to);
        // Where it is already: the same state, which a file written since may hold.
        if self.open.is_some_and(|(_, open)| open == edit) {
            return;
        }
        if self.dragged() != Some(entity) {
            self.settle();
        }
        self.open = (from != to).then(|| (self.new_stamp(), edit));
    }

    /// `entity`, found at `from`, was moved to `to`: one step, from where a gesture under way on
    /// it began; none when it ends where it began.
    pub(crate) fn moved(&mut self, entity: EntityHandle, from: Vec3, to: Vec3) {
        self.drag(entity, from, to);
        self.settle();
    }

    /// The entity a gesture under way moved, if one did.
    pub(crate) fn dragged(&self) -> Option<EntityHandle> {
        self.open.map(|(_, edit)| edit.entity())
    }

    /// Where the gesture under way on `entity` found it, if there is one.
    pub(crate) fn taken_from(&self, entity: EntityHandle) -> Option<Vec3> {
        match self.open {
            Some((_, Edit::Moved(moved, from, _))) if moved == entity => Some(from),
            _ => None,
        }
    }

    /// The move of a gesture under way becomes a step, its end never told: whatever comes next in
    /// the history comes after it.
    fn settle(&mut self) {
        if let Some(stamped) = self.open.take() {
            self.make(stamped);
        }
    }

    /// Every edit forgotten, to undo and to redo; their room is kept. The scene as it stands is
    /// the oldest step from now: an edit done forgotten leaves it apart from the scene as it
    /// opened, and a scene not saved stays so.
    pub(crate) fn clear(&mut self) {
        self.settle();
        self.trimmed |= !self.done.is_empty();
        let saved = !self.unsaved();
        self.forget_all();
        self.saved = if saved {
            Saved::At(Point::Empty(self.epoch))
        } else {
            Saved::Lost
        };
    }

    /// The edit to undo, if any, taken off its pile; once played back, [`History::undone`].
    pub(crate) fn undo(&mut self) -> Option<Edit> {
        self.settle();
        self.take(Pile::Done)
    }

    /// The edit undone, as played back (a handle may have changed): it can be redone.
    pub(crate) fn undone(&mut self, edit: Edit) {
        self.played(Pile::Undone, edit);
    }

    /// The edit to redo, if any, taken off its pile; once played again, [`History::redone`].
    pub(crate) fn redo(&mut self) -> Option<Edit> {
        self.settle();
        self.take(Pile::Undone)
    }

    /// The edit redone, as played again: it can be undone, and the rest stays to redo.
    pub(crate) fn redone(&mut self, edit: Edit) {
        self.played(Pile::Done, edit);
    }

    /// The newest edit of `pile`, if any, taken off it and held until it is played back.
    fn take(&mut self, pile: Pile) -> Option<Edit> {
        let (stamp, edit) = self.pile(pile).pop_back()?;
        self.in_hand = Some((stamp, pile));
        Some(edit)
    }

    /// The edit held, as played back, put on `pile` under the stamp it was taken with.
    fn played(&mut self, pile: Pile, edit: Edit) {
        let stamp = self.take_in_hand();
        self.push(pile, (stamp, edit));
    }

    /// Pushes `stamped` on `pile`, the oldest forgotten past the depth: never beyond its room,
    /// and without moving the others.
    fn push(&mut self, pile: Pile, stamped: Stamped) {
        let depth = self.depth;
        let edits = self.pile(pile);
        let dropped = if edits.len() >= depth {
            edits.pop_front().map(|(stamp, _)| stamp)
        } else {
            None
        };
        edits.push_back(stamped);
        if let Some(dropped) = dropped {
            self.forgot(pile, dropped);
        }
    }

    /// The edit taken off its pile by undo or redo could never be played back (its entity is
    /// gone): it is forgotten. Taken to undo, an edit done is forgotten: the states after it can
    /// no longer be reached as they were. Taken to redo, the scene stands where it stood, and a
    /// file that holds this state still holds it; only the states that edit led to, its own and
    /// those of the edits to redo after it, can no longer be reached.
    pub(crate) fn forget_in_hand(&mut self) {
        match self.in_hand.take() {
            Some((_, Pile::Done)) => self.lose_states_after(),
            Some((stamp, Pile::Undone)) => {
                if let Saved::At(Point::Edit(saved)) = self.saved
                    && (saved == stamp || self.undone.iter().any(|(known, _)| *known == saved))
                {
                    self.saved = Saved::Lost;
                }
            }
            None => {}
        }
    }

    /// An edit done was forgotten: the states after it can no longer be reached as they were,
    /// and the scene is no longer said saved.
    fn lose_states_after(&mut self) {
        self.trimmed = true;
        self.forget_empty();
        self.saved = Saved::Lost;
    }

    /// The stamp of the edit taken off its pile; a new one if none was taken.
    fn take_in_hand(&mut self) -> u64 {
        match self.in_hand.take() {
            Some((stamp, _)) => stamp,
            None => self.new_stamp(),
        }
    }

    /// A stamp no edit was given before.
    fn new_stamp(&mut self) -> u64 {
        let stamp = self.next_stamp;
        self.next_stamp += 1;
        stamp
    }

    /// The oldest edit of `pile`, `stamp`, was forgotten. Done: an empty pile now stands for the
    /// scene after it, so a file that held that state is reached by undoing everything; a file
    /// that held the state before it can no longer be. Undone, the farthest to redo: the state
    /// after it can no longer be reached.
    fn forgot(&mut self, pile: Pile, stamp: u64) {
        match pile {
            Pile::Done => {
                self.trimmed = true;
                self.forget_empty();
                if self.saved == Saved::At(Point::Edit(stamp)) {
                    self.saved = Saved::At(Point::Empty(self.epoch));
                }
            }
            Pile::Undone => {
                if self.saved == Saved::At(Point::Edit(stamp)) {
                    self.saved = Saved::Lost;
                }
            }
        }
    }

    /// An entity removed was made again under the handle `new` in place of `old`: every edit
    /// kept names it so, and can still be played on it.
    pub(crate) fn rename(&mut self, old: EntityHandle, new: EntityHandle) {
        for (_, edit) in self.done.iter_mut().chain(&mut self.undone) {
            *edit = edit.renamed(old, new);
        }
    }

    /// The world was made again: the edits of the entities `kept` gives a new handle for are
    /// renamed, the others forgotten; how many were forgotten. An edit done forgotten from the
    /// middle of the pile leaves every state after it apart from any the file held.
    pub(crate) fn carry_over(
        &mut self,
        kept: impl Fn(EntityHandle) -> Option<EntityHandle>,
    ) -> usize {
        self.settle();
        let (done, before) = (self.done.len(), self.done.len() + self.undone.len());
        for pile in [&mut self.done, &mut self.undone] {
            pile.retain_mut(|(_, edit)| match kept(edit.entity()) {
                Some(new) => {
                    *edit = edit.renamed(edit.entity(), new);
                    true
                }
                None => false,
            });
        }
        if self.done.len() < done {
            self.lose_states_after();
        } else if let Saved::At(Point::Edit(stamp)) = self.saved
            && !self.keeps(stamp)
        {
            self.saved = Saved::Lost;
        }
        before - self.done.len() - self.undone.len()
    }

    /// Every step, the oldest first: those done (true), then those undone that can be redone, the
    /// next to redo first. A gesture under way is the last step done, nothing to redo after it.
    pub(crate) fn steps(&self) -> impl Iterator<Item = (&Edit, bool)> {
        self.done
            .iter()
            .chain(&self.open)
            .map(|(_, edit)| (edit, true))
            .chain(
                self.undone
                    .iter()
                    .rev()
                    .take(self.depths().1)
                    .map(|(_, edit)| (edit, false)),
            )
    }

    /// The edits to undo and those to redo: how many of each, as [`Self::steps`] gives them.
    pub(crate) fn depths(&self) -> (usize, usize) {
        match self.open {
            Some(_) => (self.done.len() + 1, 0),
            None => (self.done.len(), self.undone.len()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An edit told apart from the others by `rank`.
    fn edit(rank: u64) -> Edit {
        Edit::Made(
            EntityValues::newborn(
                u32::try_from(rank).unwrap_or_default(),
                crate::swarm::test_id(rank),
            ),
            EntityHandle::DANGLING,
            AxesHeld::default(),
        )
    }

    /// Undoes the newest step, played back as it was taken, if there is one.
    fn undo_played(history: &mut History) {
        if let Some(edit) = history.undo() {
            history.undone(edit);
        }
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

    /// The mark of changes not saved rises with an edit, falls once the scene is written at that
    /// point, rises again with an undo past it or a new edit, falls back with an undo or a redo
    /// to it; a point no longer kept, or forgotten past the room of the pile, keeps it up; a new
    /// document starts saved.
    #[test]
    fn the_mark_rises_with_an_edit_and_falls_at_the_point_written() {
        let mut history = History::new(3);
        assert!(!history.unsaved(), "as opened");
        history.record(edit(1));
        assert!(history.unsaved(), "an edit");
        let point = history.point();
        history.mark_saved(point);
        assert!(!history.unsaved(), "written at its point");
        history.record(edit(2));
        assert!(history.unsaved());
        undo_played(&mut history);
        assert!(!history.unsaved(), "undone back to the point written");
        undo_played(&mut history);
        assert!(history.unsaved(), "undone past it");
        if let Some(redone) = history.redo() {
            history.redone(redone);
        }
        assert!(!history.unsaved(), "redone back to it");
        // Written while two more edits were made: saved only once back at its point.
        let written = history.point();
        history.record(edit(3));
        history.mark_saved(written);
        assert!(history.unsaved(), "an edit after the image taken");
        undo_played(&mut history);
        assert!(!history.unsaved());
        // A new edit forgets what was undone: the point saved stays reachable below.
        history.record(edit(4));
        history.record(edit(5));
        history.record(edit(6));
        assert!(
            history.unsaved(),
            "the point written forgotten past the room"
        );
        for _ in 0..3 {
            undo_played(&mut history);
        }
        assert!(
            !history.unsaved(),
            "the pile emptied stands for the scene after the edit forgotten, the one written"
        );
        history.record(edit(7));
        history.record(edit(8));
        history.record(edit(9));
        history.record(edit(10));
        for _ in 0..3 {
            undo_played(&mut history);
        }
        assert!(
            history.unsaved(),
            "the point written can no longer be reached"
        );
        history.mark_saved(Point::Edit(u64::MAX));
        assert!(history.unsaved(), "a point never kept is no point saved");
        history.reset();
        assert!(!history.unsaved() && !history.trimmed(), "a new document");
        assert_eq!(history.depths(), (0, 0));
    }

    /// An empty pile of before is never taken for one of now: a scene written with no edit
    /// done, then edited and cleared before its writing was told, stays not saved.
    /// Fault caught: a pile emptied (cleared, forgotten past its room, a new document) took the
    /// meaning of the empty pile of before, and the mark fell when it should not.
    #[test]
    fn an_empty_pile_of_before_is_not_the_empty_pile_of_now() {
        let mut history = History::new(DEPTH);
        let written = history.point();
        history.record(edit(1));
        history.clear();
        history.mark_saved(written);
        assert!(
            history.unsaved(),
            "cleared since: the file holds the scene of before"
        );
        let mut history = History::new(2);
        let written = history.point();
        for rank in 0..3 {
            history.record(edit(rank));
        }
        for _ in 0..2 {
            undo_played(&mut history);
        }
        history.mark_saved(written);
        assert!(
            history.unsaved(),
            "the empty pile now stands after the first edit"
        );
        history.reset();
        let written = history.point();
        history.reset();
        history.mark_saved(written);
        assert!(history.unsaved(), "another document since");
    }

    /// A gesture whose end is never told loses nothing: the scene shows a change, the gesture is
    /// one step to undo, whatever comes next comes after it; a file written on the way holds the
    /// scene until it moves again.
    /// Faults this test is made to see: the points of a gesture kept nowhere, the scene said saved
    /// and nothing to undo; a new stamp for the same place, a scene just written said changed.
    #[test]
    fn a_gesture_nobody_ends_is_a_change_and_a_step() {
        let (cube, start) = (EntityHandle::DANGLING, Vec3::ZERO);
        let mut history = History::new(DEPTH);
        history.drag(cube, start, Vec3::X);
        assert!(history.unsaved() && history.depths() == (1, 0));
        let written = history.point();
        history.drag(cube, Vec3::X, Vec3::ONE);
        history.mark_saved(written);
        assert!(history.unsaved(), "moved since the image written");
        let written = history.point();
        history.mark_saved(written);
        assert!(!history.unsaved(), "written where it stands");
        history.drag(cube, Vec3::ONE, Vec3::ONE);
        assert!(!history.unsaved(), "put where it is already");
        history.record(edit(1));
        assert_eq!(history.depths(), (2, 0));
        undo_played(&mut history);
        assert!(!history.unsaved(), "undone back to the point written");
        assert_eq!(
            history.undo(),
            Some(Edit::Moved(cube, start, Vec3::ONE)),
            "one step, from where the gesture began"
        );
    }

    /// The end of a gesture is its one step; back where it began, it makes none, and what was
    /// undone can be redone still.
    #[test]
    fn a_gesture_makes_one_step_or_none() {
        let (cube, start) = (EntityHandle::DANGLING, Vec3::ZERO);
        let mut history = History::new(DEPTH);
        history.record(edit(1));
        undo_played(&mut history);
        history.drag(cube, start, Vec3::X);
        assert_eq!(history.depths(), (1, 0), "nothing to redo while it moves");
        history.drag(cube, Vec3::X, start);
        assert_eq!(history.depths(), (0, 1), "given up: as before it");
        assert!(!history.unsaved());
        history.drag(cube, start, Vec3::X);
        history.moved(cube, Vec3::X, Vec3::ONE);
        assert_eq!(history.depths(), (1, 0));
        assert_eq!(history.undo(), Some(Edit::Moved(cube, start, Vec3::ONE)));
    }

    /// An edit that can never be played back (its entity gone) is forgotten, not put back: the
    /// pile goes on with the edit under it, and the scene is no longer said saved.
    #[test]
    fn an_edit_that_never_plays_back_is_forgotten() {
        let mut history = History::new(DEPTH);
        history.record(edit(1));
        history.record(edit(2));
        let point = history.point();
        history.mark_saved(point);
        assert!(history.undo().is_some());
        history.forget_in_hand();
        assert_eq!(history.depths(), (1, 0), "forgotten, not put back");
        assert!(history.unsaved());
        assert_eq!(
            history.undo(),
            Some(edit(1)),
            "the next one undone in its turn"
        );
    }

    /// An edit to redo that can never be played (its entity gone) leaves the scene where it
    /// stands: a scene saved there stays saved; one saved at a state that edit led to is no
    /// longer. Fault caught: the redo forgotten made the scene not saved, its file unchanged.
    #[test]
    fn a_redo_that_never_plays_keeps_the_scene_saved_where_it_stands() {
        let mut history = History::new(DEPTH);
        history.record(edit(1));
        history.record(edit(2));
        undo_played(&mut history);
        let point = history.point();
        history.mark_saved(point);
        assert!(history.redo().is_some());
        history.forget_in_hand();
        assert_eq!(history.depths(), (1, 0), "forgotten, not put back");
        assert!(!history.unsaved(), "the scene where its file holds it");
        assert!(!history.trimmed(), "nothing done was forgotten");
        // Saved at the state an edit to redo led to: that state is gone with it.
        let mut history = History::new(DEPTH);
        history.record(edit(1));
        history.record(edit(2));
        let point = history.point();
        history.mark_saved(point);
        undo_played(&mut history);
        undo_played(&mut history);
        assert!(history.redo().is_some());
        history.forget_in_hand();
        assert!(
            history.unsaved(),
            "the state saved can no longer be reached"
        );
        // Saved with nothing done: the empty pile of now still stands for it.
        let mut history = History::new(DEPTH);
        history.record(edit(1));
        undo_played(&mut history);
        let point = history.point();
        history.mark_saved(point);
        assert!(history.redo().is_some());
        history.forget_in_hand();
        assert!(!history.unsaved(), "the empty pile saved");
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
        let old = swarm.create(&EntityValues::newborn(0, crate::swarm::test_id(0)))?;
        let new = swarm.create(&EntityValues::newborn(1, crate::swarm::test_id(1)))?;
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
        undo_played(&mut history);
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
