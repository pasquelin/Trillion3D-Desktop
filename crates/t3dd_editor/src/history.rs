//! What can be undone and redone: the last edits of the world made by a command (an entity made,
//! removed, moved, coloured again, shown or hidden), at most a depth of them (`--history`, by
//! default [`DEPTH`]); the oldest is forgotten past that. A small pile of the editor's own, which
//! keeps the values an edit needs to be played back either way; the commands play them on the
//! world. A world made again keeps the edits of the entities it carries over; those of the
//! entities it drops are forgotten, and the log says how many.

use std::collections::{HashMap, VecDeque};

use t3dd_command::SourceId;
use t3dd_ecs::EntityHandle;
use t3dd_math::{Quat, Vec3};

use crate::pose::{Pose, PoseWay};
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
    /// An entity turned, or scaled, from how it stood to how it stands: with others, its place
    /// changes too.
    Posed(EntityHandle, PoseWay, Pose, Pose),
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
            Self::Posed(entity, way, from, to) => Self::Posed(rename(entity), way, from, to),
            Self::Recoloured(entity, from, to) => Self::Recoloured(rename(entity), from, to),
            Self::Shown(entity, shown) => Self::Shown(rename(entity), shown),
            Self::Renamed(entity, from, to) => Self::Renamed(rename(entity), from, to),
        }
    }

    /// The same edit, of `entity` in place of its own.
    pub(crate) fn of(self, entity: EntityHandle) -> Self {
        self.renamed(self.entity(), entity)
    }

    /// The entity it names.
    pub(crate) fn entity(self) -> EntityHandle {
        match self {
            Self::Made(_, entity, _)
            | Self::Removed(_, entity, _)
            | Self::Moved(entity, ..)
            | Self::Posed(entity, ..)
            | Self::Recoloured(entity, ..)
            | Self::Shown(entity, _)
            | Self::Renamed(entity, ..) => entity,
        }
    }

    /// The edit that takes `entity` from a pose to another by `way`.
    pub(crate) fn posed(way: PoseWay, entity: EntityHandle, from: Pose, to: Pose) -> Self {
        match way {
            PoseWay::Move => Self::Moved(entity, from.at, to.at),
            PoseWay::Turn | PoseWay::Scale => Self::Posed(entity, way, from, to),
        }
    }

    /// What it changes of how its entity stands, if it does.
    fn way(self) -> Option<PoseWay> {
        match self {
            Self::Moved(..) => Some(PoseWay::Move),
            Self::Posed(_, way, ..) => Some(way),
            _ => None,
        }
    }

    /// How its entity stood before it, one that stands `now` otherwise than it says.
    pub(crate) fn before(self, now: Pose) -> Pose {
        match self {
            Self::Moved(_, at, _) => Pose { at, ..now },
            Self::Posed(_, _, from, _) => from,
            _ => now,
        }
    }

    /// Whether the edit, the step of a gesture, and `other` are of the same gesture: the same
    /// entity, moved, turned, scaled or coloured again by both.
    fn same_gesture(self, other: Self) -> bool {
        self.entity() == other.entity()
            && (self.way().is_some_and(|way| other.way() == Some(way))
                || matches!((self, other), (Self::Recoloured(..), Self::Recoloured(..))))
    }

    /// The edit, from where `start`, of the same gesture, began.
    fn since(self, start: Self) -> Self {
        match (start, self) {
            (Self::Moved(_, from, _), Self::Moved(entity, _, to)) => Self::Moved(entity, from, to),
            (Self::Posed(_, _, from, stood), Self::Posed(entity, way, now, to)) => {
                // What the gesture has not moved yet, moved by itself since, stands where it went.
                let at = if from.at == stood.at { now.at } else { from.at };
                Self::Posed(entity, way, Pose { at, ..from }, to)
            }
            (Self::Recoloured(_, from, _), Self::Recoloured(entity, _, to)) => {
                Self::Recoloured(entity, from, to)
            }
            _ => self,
        }
    }

    /// Whether it changes nothing: a gesture where it began.
    fn stays(self) -> bool {
        match self {
            Self::Moved(_, from, to) => from == to,
            Self::Posed(_, _, from, to) => from == to,
            Self::Recoloured(_, from, to) => from == to,
            _ => false,
        }
    }

    /// Whether `gesture`, made before this edit, cannot be made after it instead: this edit makes
    /// or removes its entity, gives it the same property, or makes it stand otherwise too.
    fn follows(self, gesture: Self) -> bool {
        self.entity() == gesture.entity()
            && (matches!(self, Self::Made(..) | Self::Removed(..))
                || (self.way().is_some() && gesture.way().is_some())
                || self.same_gesture(gesture))
    }
}

/// The edits of one step, made and played back together: the one of the entity that leads, and
/// those of the others chosen with it ([`crate::selection::Selection`]), the same edit of each.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Edits {
    pub(crate) lead: Edit,
    pub(crate) others: Vec<Edit>,
}

impl From<Edit> for Edits {
    fn from(lead: Edit) -> Self {
        Self {
            lead,
            others: Vec::new(),
        }
    }
}

impl Edits {
    /// The edits of a step, the last one leading; none without one.
    pub(crate) fn of(mut edits: Vec<Edit>) -> Option<Self> {
        let lead = edits.pop()?;
        Some(Self {
            lead,
            others: edits,
        })
    }

    /// Every edit, the one that leads last.
    pub(crate) fn iter(&self) -> impl Iterator<Item = Edit> {
        self.others.iter().copied().chain([self.lead])
    }

    /// Whether they change `way` of `entity`, which leads.
    fn leads(&self, way: PoseWay, entity: EntityHandle) -> bool {
        self.lead.way() == Some(way) && self.lead.entity() == entity
    }

    /// Each edit as `change` gives it, those it gives none for left out; none when none is left.
    fn filter_map(&self, change: impl FnMut(Edit) -> Option<Edit>) -> Option<Self> {
        Self::of(self.iter().filter_map(change).collect())
    }

    /// Whether both are steps of one gesture ([`Edit::same_gesture`]), of the same entities.
    fn same_gesture(&self, other: &Self) -> bool {
        self.others.len() == other.others.len()
            && (self.iter().zip(other.iter())).all(|(one, other)| one.same_gesture(other))
    }

    /// The edits, from where `start`, of the same gesture, began.
    fn since(mut self, start: &Self) -> Self {
        self.lead = self.lead.since(start.lead);
        for (edit, start) in self.others.iter_mut().zip(&start.others) {
            *edit = edit.since(*start);
        }
        self
    }

    /// Whether they change nothing.
    fn stays(&self) -> bool {
        self.iter().all(Edit::stays)
    }

    /// Whether one of them follows one of `gesture` ([`Edit::follows`]).
    fn follows(&self, gesture: &Self) -> bool {
        self.iter()
            .any(|edit| gesture.iter().any(|gesture| edit.follows(gesture)))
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

impl Point {
    /// A number of its own for each state: that of its stamp or of its epoch, the two kinds told
    /// apart by its last bit.
    pub(crate) fn number(self) -> u64 {
        match self {
            Self::Edit(stamp) => (stamp << 1) | 1,
            Self::Empty(epoch) => epoch << 1,
        }
    }
}

/// Where the scene stands against its file: the state it held when it was last written or
/// opened, or lost, when that state can no longer be reached by undo or redo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Saved {
    At(Point),
    Lost,
}

/// A step kept.
#[derive(Debug, Clone, PartialEq)]
struct Step {
    /// Given when the edit was made: undone and redone, it keeps it, so that the state of the
    /// scene after it is named by it.
    stamp: u64,
    edits: Edits,
    /// Whose gesture makes the step, while it is not over: it goes on in this one step, even after a
    /// step of another author, or another gesture, came over it ([`History::lift`]).
    by: Option<SourceId>,
}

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
    done: VecDeque<Step>,
    undone: VecDeque<Step>,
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
    /// The edit of a gesture under way (`editor.position.set`, `editor.colour_shown.set`), not yet
    /// a step of the pile: from what the gesture found to what it shows now, with a stamp given
    /// anew each time it changes. It names the state of the scene as an edit does, so that a gesture
    /// nobody ends is still seen as a change, saved, and undone.
    open: Option<Step>,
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

    /// The history of a document just opened, keeping as many edits.
    pub(crate) fn fresh(&self) -> Self {
        Self::new(self.depth)
    }

    /// Keeps as many edits as `other` ([`Self::set_depth`]).
    pub(crate) fn keep_as(&mut self, other: &Self) {
        let _forgot = self.set_depth(other.depth);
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
            if let Some(Step { stamp, .. }) = self.pile(pile).pop_front() {
                self.forgot(pile, stamp);
            }
        }
        over > 0
    }

    /// The edits of `pile`.
    fn pile(&mut self, pile: Pile) -> &mut VecDeque<Step> {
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
    /// stamp of the edit at the top of the pile — the edit of a gesture under way first —, or the
    /// epoch of the pile empty.
    pub(crate) fn point(&self) -> Point {
        self.open
            .as_ref()
            .or_else(|| self.done.back())
            .map_or(Point::Empty(self.epoch), |step| Point::Edit(step.stamp))
    }

    /// The stamp of the next step, for [`Self::stepped_since`].
    pub(crate) fn next_stamp(&self) -> u64 {
        self.next_stamp
    }

    /// Whether the step at the top was made, or its gesture went on, since the next stamp was `next`.
    pub(crate) fn stepped_since(&self, next: u64) -> bool {
        matches!(self.point(), Point::Edit(stamp) if stamp >= next)
    }

    /// The state of the scene, when it has changes not saved: what a call that forgets them loses.
    pub(crate) fn unsaved_point(&self) -> Option<Point> {
        self.unsaved().then(|| self.point())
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
            .any(|step| step.stamp == stamp)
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

    /// An edit made by a command of `by`: it can be undone; what was undone can no longer be redone.
    /// A gesture under way is a step before it, and may still go on in this same step, whoever makes
    /// `edit`: the picker of a colour stays open while the same person hides an object.
    pub(crate) fn record(&mut self, edits: impl Into<Edits>) {
        self.settle(false);
        let stamp = self.new_stamp();
        self.make(Step {
            stamp,
            edits: edits.into(),
            by: None,
        });
    }

    /// The edit of `step` made: what was undone can no longer be redone.
    fn make(&mut self, step: Step) {
        // A depth of zero forgets every step undone, the oldest first.
        self.forget_past(Pile::Undone, 0);
        self.push(Pile::Done, step);
    }

    /// A gesture of `by` showed `edit`, from what it found to what it gave (an entity moved or
    /// coloured again): the step it will make, should nothing end it. Another gesture makes its own
    /// step first; back where it began, the gesture makes none, and what was undone can be redone
    /// still.
    pub(crate) fn drag(&mut self, by: SourceId, edits: impl Into<Edits>) {
        let edits = edits.into();
        if !edits.stays() || self.holds_open(&edits) {
            self.follow(by, edits);
        }
    }

    /// [`Self::drag`], a step of the gesture under others taken up again even when `edit` changes
    /// nothing.
    fn follow(&mut self, by: SourceId, edits: Edits) {
        if !self.holds_open(&edits) {
            // Not ended: a person may give a colour in one window and move an object in another.
            self.settle(false);
            self.open = self.lift(by, &edits);
        }
        let edits = match &self.open {
            Some(open) => edits.since(&open.edits),
            None => edits,
        };
        // As it is already: the same state, which a file written since may hold.
        if self.open.as_ref().is_some_and(|open| open.edits == edits) {
            return;
        }
        // Another author that joins a gesture leaves it to the one who began it.
        let by = self.open.as_ref().and_then(|open| open.by).or(Some(by));
        self.open = (!edits.stays()).then(|| Step {
            stamp: self.new_stamp(),
            edits,
            by,
        });
    }

    /// `edits`, made at once by `by` or as the end of a gesture: one step, from where a gesture under
    /// way on them began; none when it ends where it began.
    pub(crate) fn end(&mut self, by: SourceId, edits: impl Into<Edits>) {
        let edits = edits.into();
        self.drag(by, edits.clone());
        if self.holds_open(&edits) {
            self.settle(true);
        } else if let Some(step) = self
            .cut(by, &edits)
            .and_then(|place| self.done.get_mut(place))
        {
            step.by = None;
        }
    }

    /// `edits`, shown by `by`: a step of a gesture that goes on (`ongoing`), else a step of its own,
    /// or the end of the gesture.
    pub(crate) fn show(&mut self, by: SourceId, edits: impl Into<Edits>, ongoing: bool) {
        if ongoing {
            self.drag(by, edits);
        } else {
            self.end(by, edits);
        }
    }

    /// Whether the gesture under way is that of `edits`.
    fn holds_open(&self, edits: &Edits) -> bool {
        self.open
            .as_ref()
            .is_some_and(|open| open.edits.same_gesture(edits))
    }

    /// The step of the gesture of `by`, its end not told, that changes `way` of `entity` and of
    /// `others` with it, if there is one: how it found each.
    pub(crate) fn moving(
        &self,
        by: SourceId,
        way: PoseWay,
        (entity, others): (EntityHandle, &[EntityHandle]),
    ) -> Option<&Edits> {
        // Only what each edit changes, and of whom, is compared.
        let still = Pose {
            at: Vec3::ZERO,
            turn: Quat::IDENTITY,
            scale: Vec3::ONE,
        };
        let posed = |entity: EntityHandle| Edit::posed(way, entity, still, still);
        let wanted = Edits {
            lead: posed(entity),
            others: others.iter().copied().map(posed).collect(),
        };
        let step = match &self.open {
            Some(open) if open.edits.same_gesture(&wanted) => Some(open),
            _ => self.cut(by, &wanted).and_then(|place| self.done.get(place)),
        };
        step.map(|step| &step.edits)
    }

    /// The step of the newest gesture not over, whoever makes it, that changes `way` of `entity`,
    /// which leads.
    pub(crate) fn carried_with(&self, way: PoseWay, entity: EntityHandle) -> Option<&Edits> {
        (self.open.iter().chain(self.done.iter().rev()))
            .find(|step| step.by.is_some() && step.edits.leads(way, entity))
            .map(|step| &step.edits)
    }

    /// The step of the gesture of `by`, its end not told, that changes `way` of `entity`, which
    /// leads, alone or with others: those it carries are its own until it ends, whatever is chosen
    /// meanwhile.
    pub(crate) fn carrying(
        &self,
        by: SourceId,
        way: PoseWay,
        entity: EntityHandle,
    ) -> Option<&Edits> {
        let carries = |step: &Step| step.by == Some(by) && step.edits.leads(way, entity);
        let open = self.open.as_ref().filter(|open| carries(open));
        let step = open.or_else(|| {
            let place = self.done.iter().rposition(carries)?;
            let step = self.done.get(place)?;
            (!self.followed(place, &step.edits)).then_some(step)
        });
        step.map(|step| &step.edits)
    }

    /// Whether a step after the one done at `place`, that of `edits`, says otherwise of its entities.
    fn followed(&self, place: usize, edits: &Edits) -> bool {
        let later = self.done.iter().skip(place + 1).chain(&self.undone);
        later
            .chain(&self.open)
            .any(|step| step.edits.follows(edits))
    }

    /// The place, among the steps done, of the gesture of `edits` that `by` has under way and that
    /// other steps came over; none when one of them says otherwise of its entities.
    fn cut(&self, by: SourceId, edits: &Edits) -> Option<usize> {
        let place = self
            .done
            .iter()
            .rposition(|step| step.by == Some(by) && step.edits.same_gesture(edits))?;
        (!self.followed(place, edits)).then_some(place)
    }

    /// The step of the gesture of `edits` that `by` goes on with, taken from under the steps that came
    /// over it: a gesture is one step, whoever else edits the scene meanwhile. The states
    /// after it held it, and no longer do: each takes a new stamp, and a file that holds one of
    /// them holds a state that cannot be reached again.
    fn lift(&mut self, by: SourceId, edits: &Edits) -> Option<Step> {
        let step = self
            .cut(by, edits)
            .and_then(|place| Some((place, self.done.remove(place)?)));
        let (place, step) = step?;
        for later in self.done.iter_mut().skip(place).chain(&mut self.undone) {
            later.stamp = self.next_stamp;
            self.next_stamp += 1;
        }
        if let Saved::At(Point::Edit(saved)) = self.saved
            && !self.keeps(saved)
        {
            self.saved = Saved::Lost;
        }
        Some(step)
    }

    /// What a gesture showed was put back on the world, not by a command: `now` says what its
    /// entity is given now. The gesture reads it again, and makes no step when it is back where it
    /// began.
    pub(crate) fn put_back(&mut self, now: Edit) {
        let given_up = |step: &&Step| {
            let by = step.by?;
            let place = (step.edits.iter()).position(|edit| edit.same_gesture(now))?;
            Some((by, step.edits.clone(), place))
        };
        let open = self.open.as_ref().and_then(|open| given_up(&open));
        let found = open.or_else(|| {
            (self.done.iter().rev())
                .find_map(|step| given_up(&step))
                .filter(|(_, edits, place)| {
                    (edits.iter().nth(*place)).is_some_and(|edit| now.since(edit).stays())
                })
        });
        if let Some((by, mut edits, place)) = found {
            match edits.others.get_mut(place) {
                Some(other) => *other = now,
                None => edits.lead = now,
            }
            self.follow(by, edits);
        }
    }

    /// The edit of a gesture under way becomes a step, its end never told: whatever comes next in
    /// the history comes after it. Not `over`, the gesture may still go on ([`Self::lift`]).
    fn settle(&mut self, over: bool) {
        if let Some(mut step) = self.open.take() {
            if over {
                step.by = None;
            }
            self.make(step);
        }
    }

    /// Every edit forgotten, to undo and to redo; their room is kept. The scene as it stands is
    /// the oldest step from now: an edit done forgotten leaves it apart from the scene as it
    /// opened, and a scene not saved stays so.
    pub(crate) fn clear(&mut self) {
        self.settle(true);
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
    pub(crate) fn undo(&mut self) -> Option<Edits> {
        self.settle(true);
        self.take(Pile::Done)
    }

    /// The edit undone, as played back (a handle may have changed): it can be redone.
    pub(crate) fn undone(&mut self, edits: impl Into<Edits>) {
        self.played(Pile::Undone, edits.into());
    }

    /// The edit to redo, if any, taken off its pile; once played again, [`History::redone`].
    pub(crate) fn redo(&mut self) -> Option<Edits> {
        self.settle(true);
        self.take(Pile::Undone)
    }

    /// The edit redone, as played again: it can be undone, and the rest stays to redo.
    pub(crate) fn redone(&mut self, edits: impl Into<Edits>) {
        self.played(Pile::Done, edits.into());
    }

    /// The newest edit of `pile`, if any, taken off it and held until it is played back.
    fn take(&mut self, pile: Pile) -> Option<Edits> {
        let Step { stamp, edits, .. } = self.pile(pile).pop_back()?;
        self.in_hand = Some((stamp, pile));
        Some(edits)
    }

    /// The edit held, as played back, put on `pile` under the stamp it was taken with.
    fn played(&mut self, pile: Pile, edits: Edits) {
        let stamp = self.take_in_hand();
        self.push(
            pile,
            Step {
                stamp,
                edits,
                by: None,
            },
        );
    }

    /// Pushes `step` on `pile`, the oldest forgotten past the depth: never beyond its room,
    /// and without moving the others.
    fn push(&mut self, pile: Pile, step: Step) {
        let depth = self.depth;
        let edits = self.pile(pile);
        let dropped = if edits.len() >= depth {
            edits.pop_front().map(|step| step.stamp)
        } else {
            None
        };
        edits.push_back(step);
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
                    && (saved == stamp || self.undone.iter().any(|step| step.stamp == saved))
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

    /// Entities removed were made again, each under a new handle in place of its old one
    /// (`renamed`): every edit kept names them so, and can still be played on them.
    pub(crate) fn rename(&mut self, renamed: &HashMap<EntityHandle, EntityHandle>) {
        if renamed.is_empty() {
            return;
        }
        let steps = self.done.iter_mut().chain(&mut self.undone);
        for edit in
            steps.flat_map(|step| step.edits.others.iter_mut().chain([&mut step.edits.lead]))
        {
            if let Some(new) = renamed.get(&edit.entity()) {
                *edit = edit.of(*new);
            }
        }
    }

    /// The world was made again: the edits of the entities `kept` gives a new handle for are
    /// renamed, the others forgotten; how many were forgotten. An edit done forgotten from the
    /// middle of the pile leaves every state after it apart from any the file held.
    pub(crate) fn carry_over(
        &mut self,
        kept: impl Fn(EntityHandle) -> Option<EntityHandle>,
    ) -> usize {
        self.settle(true);
        let (done, before) = (self.done.len(), self.done.len() + self.undone.len());
        let mut lost = false;
        for pile in [&mut self.done, &mut self.undone] {
            pile.retain_mut(|step| {
                let carried = step
                    .edits
                    .filter_map(|edit| kept(edit.entity()).map(|new| edit.of(new)));
                // Of a step of several entities, the edits of those carried over stay.
                lost |= carried
                    .as_ref()
                    .is_some_and(|carried| carried.others.len() < step.edits.others.len());
                let stays = carried.is_some();
                if let Some(carried) = carried {
                    step.edits = carried;
                }
                stays
            });
        }
        if self.done.len() < done || lost {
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
    pub(crate) fn steps(&self) -> impl Iterator<Item = (&Edits, bool)> {
        self.done
            .iter()
            .chain(&self.open)
            .map(|step| (&step.edits, true))
            .chain(
                self.undone
                    .iter()
                    .rev()
                    .take(self.depths().1)
                    .map(|step| (&step.edits, false)),
            )
    }

    /// Whether [`Self::carry_over`] would forget an edit, its entity not one of those `kept` takes.
    pub(crate) fn forgets_without(&self, kept: impl Fn(EntityHandle) -> bool) -> bool {
        self.steps()
            .any(|(edits, _)| edits.iter().any(|edit| !kept(edit.entity())))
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

    /// Two authors: a person, and a program that edits the same scene.
    const ME: SourceId = SourceId::live(1);
    const OTHER: SourceId = SourceId::live(2);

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
        assert_eq!(history.undo(), Some(edit(2).into()));
        history.undone(edit(2));
        assert_eq!(history.depths(), (1, 1));
        assert_eq!(history.redo(), Some(edit(2).into()));
        history.redone(edit(2));
        assert_eq!(history.depths(), (2, 0));
        assert_eq!(history.undo(), Some(edit(2).into()));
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
        history.drag(ME, Edit::Moved(cube, start, Vec3::X));
        assert!(history.unsaved() && history.depths() == (1, 0));
        let written = history.point();
        history.drag(ME, Edit::Moved(cube, Vec3::X, Vec3::ONE));
        history.mark_saved(written);
        assert!(history.unsaved(), "moved since the image written");
        let written = history.point();
        history.mark_saved(written);
        assert!(!history.unsaved(), "written where it stands");
        history.drag(ME, Edit::Moved(cube, Vec3::ONE, Vec3::ONE));
        assert!(!history.unsaved(), "put where it is already");
        history.record(edit(1));
        assert_eq!(history.depths(), (2, 0));
        undo_played(&mut history);
        assert!(!history.unsaved(), "undone back to the point written");
        assert_eq!(
            history.undo(),
            Some(Edit::Moved(cube, start, Vec3::ONE).into()),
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
        history.drag(ME, Edit::Moved(cube, start, Vec3::X));
        assert_eq!(history.depths(), (1, 0), "nothing to redo while it moves");
        history.drag(ME, Edit::Moved(cube, Vec3::X, start));
        assert_eq!(history.depths(), (0, 1), "given up: as before it");
        assert!(!history.unsaved());
        history.drag(ME, Edit::Moved(cube, start, Vec3::X));
        history.end(ME, Edit::Moved(cube, Vec3::X, Vec3::ONE));
        assert_eq!(history.depths(), (1, 0));
        assert_eq!(
            history.undo(),
            Some(Edit::Moved(cube, start, Vec3::ONE).into())
        );
    }

    /// A gesture is one step, whatever another author does meanwhile: makes an entity, moves one,
    /// leaves a gesture of its own. The file written on the way holds neither what came after nor
    /// what is undone.
    /// Fault caught: the edit of the other author ended the gesture, and undoing it took two undos.
    #[test]
    fn a_gesture_another_author_cuts_is_still_one_step() -> Result<(), String> {
        let mut swarm = crate::swarm::Swarm::new(crate::swarm::BASE_ENTITIES, Some(120))?;
        let mut newborn =
            |rank| swarm.create(&EntityValues::newborn(rank, crate::swarm::test_id(0)));
        let (cube, ball) = (newborn(0)?, newborn(1)?);
        let start = Vec3::ZERO;
        let mut history = History::new(DEPTH);
        history.drag(ME, Edit::Moved(cube, start, Vec3::X));
        history.record(edit(1));
        assert_eq!(history.depths(), (2, 0));
        let began = history
            .moving(ME, PoseWay::Move, (cube, &[]))
            .map(|edits| edits.lead);
        assert_eq!(began, Some(Edit::Moved(cube, start, Vec3::X)));
        let written = history.point();
        history.mark_saved(written);
        history.drag(ME, Edit::Moved(cube, Vec3::X, Vec3::X));
        assert!(!history.unsaved(), "held where it is: as written");
        history.drag(ME, Edit::Moved(cube, Vec3::X, Vec3::Y));
        assert!(history.unsaved(), "moved since");
        history.mark_saved(written);
        assert!(history.unsaved(), "the writing told late");
        history.drag(OTHER, Edit::Moved(ball, start, Vec3::X));
        history.drag(ME, Edit::Moved(cube, Vec3::Y, Vec3::Z));
        history.end(ME, Edit::Moved(cube, Vec3::Z, Vec3::ONE));
        assert_eq!(history.depths(), (3, 0), "one step each");
        assert_eq!(
            history.undo(),
            Some(Edit::Moved(cube, start, Vec3::ONE).into())
        );
        history.undone(Edit::Moved(cube, start, Vec3::ONE));
        assert!(history.unsaved(), "the file holds the gesture on its way");
        assert_eq!(
            history.undo(),
            Some(Edit::Moved(ball, start, Vec3::X).into())
        );
        history.undone(Edit::Moved(ball, start, Vec3::X));
        assert_eq!(history.undo(), Some(edit(1).into()));
        Ok(())
    }

    /// A gesture cut by another author and ended where it stands, given up, or barred by an edit of
    /// its own entity.
    #[test]
    fn a_gesture_cut_ends_is_given_up_or_is_left_behind() {
        let (cube, start) = (EntityHandle::DANGLING, Vec3::ZERO);
        let removed = Edit::Removed(
            EntityValues::newborn(0, crate::swarm::test_id(0)),
            cube,
            AxesHeld::default(),
        );
        let shown = Edit::Shown(cube, false);
        let cut = |edit| {
            let mut history = History::new(DEPTH);
            history.drag(ME, Edit::Moved(cube, start, Vec3::X));
            history.record(edit);
            history
        };
        let mut ended = cut(shown);
        ended.end(ME, Edit::Moved(cube, Vec3::X, Vec3::X));
        ended.drag(ME, Edit::Moved(cube, Vec3::X, Vec3::Y));
        assert_eq!(ended.depths(), (3, 0), "ended: the next one is another");
        let mut given_up = cut(shown);
        given_up.put_back(Edit::Moved(cube, start, start));
        assert_eq!(given_up.depths(), (1, 0), "given up: no step");
        let mut barred = cut(removed);
        barred.drag(ME, Edit::Moved(cube, Vec3::X, Vec3::Y));
        assert_eq!(barred.depths(), (3, 0));
        assert_eq!(
            barred.undo(),
            Some(Edit::Moved(cube, Vec3::X, Vec3::Y).into())
        );
        // The limit accepted: another author moves the very entity, two steps stay.
        let mut same = History::new(DEPTH);
        same.drag(ME, Edit::Moved(cube, start, Vec3::X));
        same.end(OTHER, Edit::Moved(cube, Vec3::X, Vec3::Y));
        same.end(ME, Edit::Moved(cube, Vec3::Y, Vec3::Z));
        assert_eq!(same.depths(), (2, 0));
    }

    /// The picker of a colour open while the same person hides the object: given up, no step of it is
    /// left; given, one is. Fault caught: the edit of the same person ended the gesture, and the
    /// colour given up left two steps.
    #[test]
    fn a_colour_goes_on_over_another_edit_of_the_same_person() {
        let cube = EntityHandle::DANGLING;
        let tint = |red| Tint {
            red,
            ..Tint::default()
        };
        for (last, steps) in [(0, 1), (3, 2)] {
            let mut history = History::new(DEPTH);
            history.drag(ME, Edit::Recoloured(cube, tint(0), tint(2)));
            history.record(Edit::Shown(cube, false));
            history.drag(ME, Edit::Recoloured(cube, tint(2), tint(last)));
            assert_eq!(history.depths(), (steps, 0));
        }
    }

    /// A colour shown and never given is a step and a change, as a place is.
    #[test]
    fn a_colour_shown_and_never_given_is_a_step() {
        let cube = EntityHandle::DANGLING;
        let tint = |red| Tint {
            red,
            ..Tint::default()
        };
        let mut history = History::new(DEPTH);
        history.drag(ME, Edit::Recoloured(cube, tint(0), tint(1)));
        history.drag(ME, Edit::Recoloured(cube, tint(1), tint(2)));
        assert!(history.unsaved() && history.depths() == (1, 0));
        // The same person moves it, the picker of its colour still open: a step each.
        history.end(ME, Edit::Moved(cube, Vec3::ZERO, Vec3::X));
        history.drag(ME, Edit::Recoloured(cube, tint(2), tint(1)));
        history.drag(ME, Edit::Recoloured(cube, tint(1), tint(2)));
        assert_eq!(history.depths(), (2, 0));
        history.end(ME, Edit::Recoloured(cube, tint(2), tint(2)));
        assert_eq!(
            history.undo(),
            Some(Edit::Recoloured(cube, tint(0), tint(2)).into())
        );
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
            Some(edit(1).into()),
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

    /// Several entities moved together make one step, from where each began, whatever is put back
    /// of them; a gesture that moves other entities is another. A world made again keeps the edits
    /// of those it carries over. Fault posed: the others left out of the step.
    #[test]
    fn entities_moved_together_make_one_step() -> Result<(), String> {
        let mut swarm = crate::swarm::Swarm::new(crate::swarm::BASE_ENTITIES, Some(120))?;
        let mut newborn =
            |rank| swarm.create(&EntityValues::newborn(rank, crate::swarm::test_id(0)));
        let (cube, ball) = (newborn(0)?, newborn(1)?);
        let moved = |from: f32, to: f32| Edits {
            lead: Edit::Moved(cube, Vec3::X * from, Vec3::X * to),
            others: vec![Edit::Moved(ball, Vec3::Y * from, Vec3::Y * to)],
        };
        let mut history = History::new(DEPTH);
        history.drag(ME, moved(0.0, 1.0));
        history.drag(ME, moved(1.0, 2.0));
        assert_eq!(
            history.moving(ME, PoseWay::Move, (cube, &[ball])),
            Some(&moved(0.0, 2.0))
        );
        assert_eq!(
            history.moving(ME, PoseWay::Move, (cube, &[])),
            None,
            "the cube alone"
        );
        history.end(ME, moved(2.0, 3.0));
        assert_eq!(history.depths(), (1, 0));
        assert_eq!(history.undo(), Some(moved(0.0, 3.0)));
        history.undone(moved(0.0, 3.0));
        assert_eq!(history.redo(), Some(moved(0.0, 3.0)));
        history.redone(moved(0.0, 3.0));
        history.drag(ME, moved(3.0, 4.0));
        assert_eq!(
            history.carried_with(PoseWay::Move, cube),
            Some(&moved(3.0, 4.0))
        );
        assert_eq!(
            history.carrying(ME, PoseWay::Move, cube),
            Some(&moved(3.0, 4.0))
        );
        history.put_back(Edit::Moved(ball, Vec3::Y * 3.0, Vec3::Y * 3.0));
        assert_eq!(history.depths(), (2, 0), "the cube is still away");
        history.put_back(Edit::Moved(cube, Vec3::X * 3.0, Vec3::X * 3.0));
        assert_eq!(history.depths(), (1, 0), "back where it began: no step");
        assert_eq!(history.carrying(ME, PoseWay::Move, cube), None, "over");
        assert_eq!(
            history.carry_over(|entity| (entity == ball).then_some(ball)),
            0
        );
        let left = Edit::Moved(ball, Vec3::ZERO, Vec3::Y * 3.0);
        assert_eq!(history.undo(), Some(left.into()));
        Ok(())
    }

    #[test]
    fn an_entity_made_again_keeps_its_edits() -> Result<(), String> {
        let mut swarm = crate::swarm::Swarm::new(crate::swarm::BASE_ENTITIES, Some(120))?;
        let old = swarm.create(&EntityValues::newborn(0, crate::swarm::test_id(0)))?;
        let new = swarm.create(&EntityValues::newborn(1, crate::swarm::test_id(1)))?;
        let mut history = History::new(DEPTH);
        history.record(Edit::Moved(old, Vec3::ZERO, Vec3::X));
        history.record(Edit::Recoloured(new, Tint::default(), Tint::default()));
        history.rename(&HashMap::from([(old, new)]));
        assert_eq!(
            history.undo(),
            Some(Edit::Recoloured(new, Tint::default(), Tint::default()).into())
        );
        assert_eq!(
            history.undo(),
            Some(Edit::Moved(new, Vec3::ZERO, Vec3::X).into())
        );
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
        assert_eq!(history.undo(), Some(edit(depth + 9).into()));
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
        assert_eq!(history.undo(), Some(edit(5).into()));
        assert_eq!(history.undo(), Some(edit(4).into()));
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
