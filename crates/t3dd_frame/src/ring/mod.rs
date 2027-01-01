//! The ring of frame slots, each owned by one stage at a time and handed from the step
//! lots to the output.
//!
//! Written by the lot frame-L2 (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` §3.6).
//!
//! A slot carries what passes from the simulation to the output for some steps of a track:
//! the index of their segments, one per step, reserved for `frame.pipeline.max_pending_ticks`
//! steps when the ring is made, never grown, and what the steps published (`SlotPublication`:
//! the lanes, the clock of each step, the channels, the settings of the render). It moves,
//! never copied, through four owners:
//!
//! ```text
//! free ──(lot of steps)──► written ──(lot back)──► published ──(taken by an image)──► read ──(image back)──► free
//! ```
//!
//! No stage waits for another, and the simulation never waits for the output: one free slot
//! stays in reserve
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
//! A9.27). A lot of steps takes a free slot only when more than one is free, or
//! when no slot published and not yet taken can be continued; otherwise it takes back the last slot
//! published and not yet taken, and adds its steps to it. So an image never takes every slot, and a
//! long image never holds the steps.
//!
//! With several output stages, a published slot passes through them in the order of the ring
//! (`RingOrder`, A9.29): the stages that must show every step, then those that may
//! skip steps, the phase master the first of them; in lockstep, the phase master never skips and
//! comes first. Each image takes what the stage before has read. A stage that never skips holds
//! the track by two back-pressures, counted apart (A9.30): the count of steps published and not yet
//! taken by every such stage, which the track's clock keeps under `max_pending_ticks`, and the want
//! of a slot when they are all out. Without any stage, a slot is free again as soon as it is
//! published.
//!
//! A stage that may skip, a **view**, never holds the track (A9.28). What waits for it is bounded:
//! once more than the two last steps wait, its slots are joined into one (`FrameSlot::join`) and
//! folded (`FrameSlot::fold`). The placements of a step leave it once a later one, which is not the
//! last, publishes everything they said; the values of the channels stay, step by step, until the
//! view reads them. So a late view costs two states per entity, whatever its delay, and loses no
//! event.

use std::collections::VecDeque;

use t3dd_alloc::{FrameBuffer, MemoryAccount};
use t3dd_base::{TickIndex, TrackId};

use crate::clock::{RealAnchor, SimClock};
use crate::conductor::{count_out_of_range, wide};
use crate::publish::{
    FAMILIES, FamilyShape, GoneLanes, KeptLanes, PublicationRoom, PublishCursor, PublishFeed,
    PublishReserves, PublishedSteps, Reserved, RoomPool, SegmentEnds, SlotPublication,
    SlotSettings, TransformRecord, TrimShare, fit_from, give_room_back, hold_in, lend_pool,
    take_back_pool, trim_pool,
};
use crate::settings::FramePipelineSettings;
use crate::track::FrameError;

/// Fixed (structure): the fewest slots of a ring, one in a lot of steps, one published for
/// the output. With fewer, every lot would wait for an image to give its slot back. The
/// lower bound of `frame.pipeline.slots` names it, in the type of that setting.
pub const MIN_RING_SLOTS: u16 = 2;

/// A step a slot holds, in its index: its clock, the real anchor of the lot that played it, and
/// where its segments end in the lanes. The one index of the steps of a slot
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
/// §3.6).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SlotStep {
    /// The step and its instants.
    pub clock: SimClock,
    /// Its rank in all the steps the track ever played (`FrameSlot::place`): a track that goes back
    /// plays the same step again at a later rank, so a consumer tells by it what it has seen.
    pub place: u64,
    /// The real anchor of its lot, when the conductor gave one: none for a step that does not
    /// follow the real time.
    pub real: Option<RealAnchor>,
    /// Where its segments end in the two families of lanes.
    pub ends: SegmentEnds,
    /// Whether it is a complete publication, which opens a run of publications.
    pub complete: bool,
    /// Whether it changed anything an image shows: a segment of its own in the lanes, a value
    /// in a channel, a set of settings of the render copied
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md`
    /// A22.10 (b)). A step that changed nothing cannot change an image.
    pub changed: bool,
    /// Whether the placements of steps before it left the slot, which no view had read
    /// (`FrameSlot::fold`): this step publishes all they said, and the state each of its entities
    /// had at the step before is not known. Its consumers slide no entity into it.
    pub after_gap: bool,
    /// The cursor its placements were published after; none when it published none, or when they
    /// left the slot.
    pub(crate) after: Option<PublishCursor>,
    /// Whether its placements left the slot unread: counted skipped once.
    folded: bool,
    /// The consumer key that had its placements, taken or lent, 0 for none: a mark per step, which
    /// goes with the step through the joins and the folds, so that a joined slot says exactly which
    /// of its steps a key had (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` A38.14 (c), request 61). Those of the
    /// channels are in their index (`ChannelStep`).
    pub(crate) placements_had_by: u32,
}

/// The room the slots of a ring join in, for the whole track: the vectors of the index of the
/// steps, and those of the publications (`PublicationRoom`). A join takes from it the vectors it
/// lacks; a slot that starts again gives back there what it holds past its own
/// (`FrameSlot::give_room_back`); the launch of a lot makes the room the next joins lack
/// (`FrameRing::ready_joins`), each launch a round of its own; the lot of service that trims
/// takes what the joins under way do not hold (`FrameRing::lend_room`) and gives it all back
/// below the whole share (`JoinRoom::trim`).
#[derive(Default)]
pub(crate) struct JoinRoom {
    steps: RoomPool<SlotStep>,
    publication: PublicationRoom,
    /// Moves at each change a slot could trade with: a launch that makes room
    /// (`FrameRing::ready_joins`), a join, which leaves there the vectors it replaces, a slot that
    /// gave back all its room, the room back from a trim. A slot that found nothing to trade with
    /// tries again only once it moved (`FrameSlot::room_tried`).
    changes: u64,
}

impl core::fmt::Debug for JoinRoom {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("JoinRoom")
            .field("steps", &self.steps.len())
            .field("publication", &self.publication)
            .finish()
    }
}

impl JoinRoom {
    /// Gives back every vector it holds below the whole share, `keep_permille` under 1 000, pool by
    /// pool (`trim_pool`); keeps them all at the whole share. The vectors given up wait in `gone`.
    /// On the worker of the lot of service that trims, the room lent to it (`FrameRing::lend_room`),
    /// after the free slots it trims gave it their room (`FrameSlot::give_room_to`). The bytes
    /// given back.
    pub(crate) fn trim(&mut self, keep_permille: u32, gone: &mut GoneLanes) -> usize {
        trim_pool(&mut self.steps, keep_permille, gone)
            .saturating_add(self.publication.trim(keep_permille, gone))
    }

    /// Notes a change a slot could trade with (`changes`).
    #[inline]
    fn moved(&mut self) {
        self.changes = self.changes.wrapping_add(1);
    }
}

/// A slot of frame: the steps it holds, the index of their segments, and what they published.
#[derive(Debug)]
pub struct FrameSlot {
    track: TrackId,
    first: TickIndex,
    /// The step after the last it was given: a step folded with nothing left leaves the index.
    end: TickIndex,
    /// The steps the track had gone back over (`FrameRing::gone_back`) where its first step was
    /// played, and where its last was: what orders the slots of a ring (`place`, `end_place`), since a
    /// step says nothing of it once the track went back.
    gone_back: (u32, u32),
    steps: Vec<SlotStep>,
    capacity: usize,
    /// The steps its index holds at most now: `capacity`, or more while it holds the events of a
    /// late view (`reserve_steps`).
    room: usize,
    /// Whether its steps are in the count of pending ones of its ring.
    counted: bool,
    /// The rank in its index of the last step that changed anything an image shows.
    last_changed: Option<u32>,
    /// The share of the need of its last lot its lanes keep, in thousandths, when a trim gave
    /// their room back since that lot (`release_capacity_keeping`); none until then.
    trimmed_at: Option<u32>,
    /// The changes of the room of the joins (`JoinRoom::changes`) when it last gave back its room
    /// and kept some, the room holding nothing to trade with, its own lanes not in the way: it
    /// tries again once the room moved.
    room_tried: Option<u64>,
    /// The round of the last launch that set room apart in the room of the joins for the joins
    /// into it, or into a slot joined into it (`FrameRing::ready_joins`), 0 for none: it goes
    /// with the slot, waiting or out in an image, so that the room stays while the slot may still
    /// be joined into (`lend_room`).
    joins_round: u64,
    /// Boxed: what the steps published stays in place when the slot moves from owner to owner
    /// at each lot and image; the slot itself moves in a few words (its track, its first step,
    /// its index, its capacity, its marks, the box), never its lanes.
    publication: Box<SlotPublication>,
}

impl FrameSlot {
    /// A slot of `track` whose segment index holds `capacity` steps, reserved now; nothing is
    /// raised: its ring checks the capacity it gives.
    pub fn new(track: TrackId, capacity: usize) -> Self {
        Self {
            track,
            first: TickIndex(0),
            end: TickIndex(0),
            gone_back: (0, 0),
            steps: Vec::with_capacity(capacity),
            capacity,
            room: capacity,
            counted: false,
            last_changed: None,
            trimmed_at: None,
            room_tried: None,
            joins_round: 0,
            publication: Box::new(SlotPublication::new(capacity)),
        }
    }

    /// The track that writes it.
    #[inline]
    pub fn track(&self) -> TrackId {
        self.track
    }

    /// The first step it holds.
    #[inline]
    pub fn first(&self) -> TickIndex {
        self.first
    }

    /// The steps it holds.
    #[inline]
    pub fn ticks(&self) -> u32 {
        t3dd_base::saturated_u32(self.steps.len())
    }

    /// The steps the lots of its track write in it at most: its segment index, reserved once.
    #[inline]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// The steps its index holds at most now: past `capacity` while it holds the events of a late
    /// view.
    #[inline]
    pub(crate) fn room(&self) -> usize {
        self.room
    }

    /// Room in its index for `more` steps past those it holds: off the steps, before a lot goes on
    /// in a slot a late view has not read.
    pub(crate) fn reserve_steps(&mut self, more: usize) {
        let asked = self.steps.len().saturating_add(more);
        if asked > self.room {
            self.steps.reserve(more);
            self.room = asked;
            self.publication.channels_mut().reserve_steps(asked);
        }
    }

    /// Whether its index has no room for one more step: `close_tick` would refuse it.
    #[inline]
    pub(crate) fn is_full(&self) -> bool {
        self.steps.len() >= self.room
    }

    /// The step after the last it holds.
    #[inline]
    pub fn end(&self) -> TickIndex {
        self.end
    }

    /// The rank of its first step in all the steps the track ever played.
    #[inline]
    fn place(&self) -> u64 {
        self.first.0.saturating_add(u64::from(self.gone_back.0))
    }

    /// The rank of the step after the last it holds, as `place`.
    #[inline]
    fn end_place(&self) -> u64 {
        self.end.0.saturating_add(u64::from(self.gone_back.1))
    }

    /// The index of its steps, in their order: the clock of each, the anchor of its lot, and
    /// the end of its segments in the lanes of the slot.
    #[inline]
    pub fn step_index(&self) -> &[SlotStep] {
        &self.steps
    }

    /// The last step it holds that changed anything an image shows.
    #[inline]
    pub fn last_change(&self) -> Option<&SlotStep> {
        self.steps.get(usize::try_from(self.last_changed?).ok()?)
    }

    /// Whether it carries anything an image shows that the image before did not: a step that
    /// changed something, or a set of settings of the render that advanced in it. A slot that
    /// carries nothing passes the stages that draw only on news without waiting for them.
    #[inline]
    pub fn changed(&self) -> bool {
        self.last_changed.is_some() || self.publication.settings().any_advanced()
    }

    /// The steps it holds, in order, as their consumers read them: each with its lanes.
    #[inline]
    pub fn steps(&self) -> PublishedSteps<'_> {
        PublishedSteps::new(&self.steps, &self.publication)
    }

    /// What its steps published.
    #[inline]
    pub fn publication(&self) -> &SlotPublication {
        &self.publication
    }

    /// The same, for the closing node of a step to fill.
    #[inline]
    pub fn publication_mut(&mut self) -> &mut SlotPublication {
        &mut self.publication
    }

    /// Marks each of its steps had by the key of `taking`, which takes the slot (`Package::take`)
    /// or has it lent (`mark_lent`), before anything is exchanged: in the index of its steps for a
    /// key that takes the placements; apart for one that takes channels alone and finds no lane of
    /// them in the slot (`SlotChannels::mark_alone`). The lanes of the channels it holds carry
    /// their own marks. One word per step, or one run; no allocation (`ready_marks`).
    #[inline]
    pub(crate) fn mark_had(&mut self, taking: &crate::publish::Taking) {
        if taking.placements {
            for step in &mut self.steps {
                step.placements_had_by = taking.key;
            }
            return;
        }
        let channels = self.publication.channels_mut();
        let wanted = taking.channels.as_slice();
        if wanted
            .iter()
            .all(|rank| channels.kept(rank.raw()).is_none())
        {
            channels.mark_alone(taking.key);
        }
    }

    /// Room to mark its steps had by each of `keys` keys that take channels alone
    /// (`SlotChannels::ready_marks`). Off the image, before it leaves with the slot.
    #[inline]
    pub(crate) fn ready_marks(&mut self, keys: usize) {
        self.publication.channels_mut().ready_marks(keys, self.room);
    }

    /// Marks what `taking` takes of the slot as lent to its key, nothing exchanged
    /// (`SlotPublication::mark_lent`), each step marked had by it.
    #[inline]
    pub(crate) fn mark_lent(&mut self, taking: &crate::publish::Taking) {
        self.publication.mark_lent(taking);
        self.mark_had(taking);
    }

    /// Whether the key of `taking` had the step of rank `step`, in a stage before: one of the
    /// families it takes marks the step had by it. A key marks every family it takes of a slot
    /// at once, and the marks of each step go with it through the joins and the folds: a family
    /// that holds a value at the step marks it with the others. A family the slot held no lane of
    /// when the key took it, or a part put in place since, holds no value there and no mark: the
    /// other families say it, or, for a key of channels alone that found no lane of any, the mark
    /// left apart (`SlotChannels::mark_alone`, request 83). On the path of an image: a few words per
    /// step, no allocation.
    #[inline]
    pub(crate) fn had_at(&self, step: usize, taking: &crate::publish::Taking) -> bool {
        let placements = taking.placements
            && self
                .steps
                .get(step)
                .is_some_and(|at| at.placements_had_by == taking.key);
        placements
            || taking.channels.as_slice().iter().any(|rank| {
                self.publication
                    .channels()
                    .had_at(rank.raw(), step, taking.key)
            })
            || (!taking.placements && self.publication.channels().had_alone(step, taking.key))
    }

    /// Notes the resume node 1 gave the publication at the first step of a lot
    /// (`SlotPublication::note_resumed`).
    #[inline]
    pub(crate) fn note_resumed(&mut self, resume: PublishCursor) {
        let steps = self.steps.len();
        self.publication.note_resumed(resume, steps);
    }

    /// The resume the failed lot noted, given back when it closed no step
    /// (`SlotPublication::take_back_resume`). On the path of a fault only.
    #[cold]
    #[inline(never)]
    pub(crate) fn take_back_resume(&mut self) -> Option<PublishCursor> {
        let steps = self.steps.len();
        self.publication.take_back_resume(steps)
    }

    /// Empties what its steps published and gives back the capacity of each of its lanes above
    /// `keep_permille` thousandths of what the lane held at its last lot, its need: at 1 000, a
    /// lot of the same size allocates nothing after; at 0, everything goes back. Returns the
    /// bytes given back. On a free slot, lent to the lot of service that trims (node S5), on a
    /// worker: its lanes stay, for the next lot. A second trim before a lot takes the slot
    /// again keeps the same need: at a share as high or higher, it gives nothing and walks no
    /// lane; at a lower share, it gives back down to that share of the need. A slot whose last
    /// lot played no step (its index empty; a lot refused, or failed before its first step) has
    /// no need measured: its room stands for its need. At the whole share it gives nothing back,
    /// so that a lot of the shape before grows none; below, it gives back down to that share of
    /// its room, at 0 everything.
    pub fn release_capacity_keeping(&mut self, keep_permille: u32) -> usize {
        self.release_into(keep_permille, &mut GoneLanes::default())
    }

    /// `release_capacity_keeping`, the buffers given up left in `gone` rather than freed here.
    fn release_into(&mut self, keep_permille: u32, gone: &mut GoneLanes) -> usize {
        let whole = t3dd_base::PERMILLE_U32;
        let share = match self.trimmed_at {
            None if self.steps.is_empty() && keep_permille >= whole => return 0,
            None if self.steps.is_empty() => TrimShare::OfRoom {
                keep_permille,
                kept_permille: whole,
            },
            None => TrimShare::OfNeed { keep_permille },
            Some(kept_permille) if keep_permille < kept_permille => TrimShare::OfRoom {
                keep_permille,
                kept_permille,
            },
            Some(_) => return 0,
        };
        self.trimmed_at = Some(keep_permille);
        self.steps.clear();
        self.last_changed = None;
        self.publication.release_capacity_keeping(share, gone)
    }

    /// The trim of the slot at the lot of service when the track's publication keeps its lanes
    /// ready (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md`
    /// `010-reglages.md` A71), with what it keeps of each family the reserve brings (`reserved`), for the
    /// trim of the reserve (`PublishReserves::trim`). A slot whose last lot closed a step, at its
    /// first trim since: what that lot needed is read before the slot starts again — the most lanes
    /// one step wrote, and the part `keep_permille` keeps of the most values node 10 noted in a
    /// case it exchanged —; the lanes of the channels, and of a family the reserve does not bring,
    /// give back their room above that part of their need; those of a family the reserve brings are
    /// left to it, never shrunk here first. Otherwise — a lot that closed no step (refused, or
    /// failed before its first step entered the index: its room stands for its need), or a second
    /// trim at a lower share — the trim of the slot is `release_capacity_keeping`'s for every
    /// family, and what the lanes of a family the reserve brings kept is what the reserve comes
    /// down to. A second trim at a share as high, or a slot without a step at the whole share,
    /// gives nothing and keeps nothing. The bytes given back, the buffers given up left in `gone`,
    /// and what each family the reserve brings keeps.
    pub(crate) fn trim_measured(
        &mut self,
        keep_permille: u32,
        reserved: Reserved,
        gone: &mut GoneLanes,
    ) -> (usize, Option<KeptLanes>, Option<KeptLanes>) {
        if self.trimmed_at.is_some() || self.steps.is_empty() {
            let had = (
                self.publication.transforms().family().has_lanes(),
                self.publication.sets().family().has_lanes(),
            );
            let trimmed_before = self.trimmed_at;
            let given = self.release_into(keep_permille, gone);
            if self.trimmed_at == trimmed_before {
                // Nothing applied: a second trim at a share as high, or the whole share.
                return (given, None, None);
            }
            let share = TrimShare::OfRoom {
                keep_permille,
                kept_permille: trimmed_before.unwrap_or(t3dd_base::PERMILLE_U32),
            };
            let kept = (
                self.publication
                    .transforms_mut()
                    .family_mut()
                    .kept_room(had.0, share),
                self.publication
                    .sets_mut()
                    .family_mut()
                    .kept_room(had.1, share),
            );
            return (
                given,
                kept.0.filter(|_| reserved.transforms),
                kept.1.filter(|_| reserved.sets),
            );
        }
        let share = TrimShare::OfNeed { keep_permille };
        let (mut transforms, mut sets) = (0_u32, 0_u32);
        let mut before = SegmentEnds::default();
        for step in &self.steps {
            transforms = transforms.max(step.ends.transforms.saturating_sub(before.transforms));
            sets = sets.max(step.ends.sets.saturating_sub(before.sets));
            before = step.ends;
        }
        let width = |lanes: u32| usize::try_from(lanes).unwrap_or(usize::MAX);
        let needed = (
            self.publication
                .transforms_mut()
                .family_mut()
                .needed(width(transforms), share),
            self.publication
                .sets_mut()
                .family_mut()
                .needed(width(sets), share),
        );
        self.trimmed_at = Some(keep_permille);
        self.steps.clear();
        self.last_changed = None;
        let given = self
            .publication
            .release_unreserved_keeping(share, reserved, gone);
        (
            given,
            reserved.transforms.then_some(needed.0),
            reserved.sets.then_some(needed.1),
        )
    }

    /// Starts the slot again from step `first`, empty: when a lot of steps takes a free slot.
    /// Its lanes keep their capacity; the anchor of its last lot goes.
    #[inline]
    pub fn restart(&mut self, first: TickIndex) {
        self.first = first;
        self.end = first;
        self.gone_back = (0, 0);
        self.steps.clear();
        self.room = self.capacity;
        self.last_changed = None;
        self.trimmed_at = None;
        self.joins_round = 0;
        self.publication.restart();
    }

    /// The same slot, its steps to come due under `real`, the real anchor of the lot of steps
    /// that takes it, none when they do not follow the real time: given by the conductor at the
    /// launch of each lot.
    #[inline]
    #[must_use]
    pub fn anchored(mut self, real: Option<RealAnchor>) -> Self {
        self.publication.set_real_anchor(real);
        self
    }

    /// Closes the step `clock`: its entry in the index, where its segments end in the lanes
    /// and its values in the channels, under the anchor of its lot, and whether it is a
    /// complete publication. Refused when the index is
    /// full, which the back-pressure never lets happen: the index never grows.
    #[inline]
    pub fn close_tick(&mut self, clock: SimClock) -> Result<(), SegmentIndexFull> {
        if self.is_full() {
            return Err(SegmentIndexFull);
        }
        let real = self.publication.real_anchor();
        let before = self.steps.last().map(|step| step.ends).unwrap_or_default();
        let closed = self.publication.close_step(before);
        if closed.changed {
            self.last_changed = u32::try_from(self.steps.len()).ok();
        }
        self.steps.push(SlotStep {
            clock,
            place: self.end_place(),
            real,
            ends: closed.ends,
            complete: closed.complete,
            changed: closed.changed,
            after_gap: false,
            after: closed.after,
            folded: false,
            placements_had_by: 0,
        });
        self.end = TickIndex(self.end.0.saturating_add(1));
        Ok(())
    }

    /// Whether a join or a consumer left it a vector with room past its own: its index past its
    /// steps, or a vector of its publication (`SlotPublication::roomy`). Three tests at most.
    #[inline]
    fn roomy(&self) -> bool {
        self.steps.capacity() > self.capacity || self.publication.roomy()
    }

    /// Gives back to `room` what its vectors hold past their own room, once it starts again
    /// (`restart`), emptied: its index, those of its channels, and the vectors of its lanes whose
    /// lanes the shape holds (`give_room_back`). So the next delay finds them, whatever slot it
    /// falls in. When a lot of steps takes it, off the steps; vectors moved, nothing allocated.
    /// With `make`, at the trim only, a vector of its own is made for what finds nothing to
    /// trade with, and the one it held goes to `room` whole.
    #[cold]
    #[inline(never)]
    fn give_room_back(&mut self, room: &mut JoinRoom, make: bool) {
        let own = give_room_back(&mut self.steps, self.capacity, &mut room.steps, make);
        let own = self.publication.give_room_back(&mut room.publication, make) || own;
        if self.roomy() {
            // Held back by its own lanes, it tries again at its next restart; by the room, once
            // the room moved.
            self.room_tried = (!own).then_some(room.changes);
        } else {
            // It traded all it held past its own: the vectors it left may serve another.
            self.room_tried = None;
            room.moved();
        }
    }

    /// When a lot of steps takes it, started again: `give_room_back` when it holds room past its
    /// own, unless it found nothing to trade with before and the room has not moved since. Two
    /// tests while it holds none.
    #[inline]
    fn give_room_on_restart(&mut self, room: &mut JoinRoom) {
        if self.roomy() && self.room_tried != Some(room.changes) {
            self.give_room_back(room, false);
        }
    }

    /// A free slot the lot of service that trims carries, trimmed: gives `room`, the room of the
    /// joins lent to that lot, what its vectors hold past their own (`give_room_back`), so that
    /// the trim of the room reaches it (`JoinRoom::trim`). With `make`, a trim that gives memory
    /// back, a vector of its own is made for what finds nothing to trade with: everything goes.
    /// On the worker of that lot, never in a step.
    pub(crate) fn give_room_to(&mut self, room: &mut JoinRoom, make: bool) {
        if self.roomy() {
            self.give_room_back(room, make);
        }
    }

    /// Adds the steps of `newer`, which comes after this one, after its own
    /// (`FrameRing::joinable`), in their order, and leaves `newer` empty: buffers exchanged, no
    /// value copied. Off the steps.
    /// An index or a vector of lanes too short takes one of `room`, which the launch of the lots
    /// made (`FrameRing::ready_joins`): it grows only when `room` has none.
    fn join(&mut self, newer: &mut Self, room: &mut JoinRoom) {
        let held = self.steps.len();
        let base = self.steps.last().map(|step| step.ends).unwrap_or_default();
        fit_from(
            &mut self.steps,
            held.saturating_add(newer.steps.len()),
            &mut room.steps,
        );
        self.publication
            .join(&mut newer.publication, &mut room.publication);
        // It traded with the room: what it holds past its own may go back at its restart.
        self.room_tried = None;
        for step in &newer.steps {
            self.steps.push(SlotStep {
                ends: step.ends.past(base),
                ..*step
            });
        }
        self.room = self.room.max(self.steps.len());
        self.end = newer.end;
        self.gone_back.1 = newer.gone_back.1;
        if let Some(at) = newer.last_changed {
            self.last_changed = Some(t3dd_base::saturated_u32(held).saturating_add(at));
        }
        // The joins set apart for `newer` now come into this one.
        self.joins_round = self.joins_round.max(newer.joins_round);
        newer.restart(newer.end);
    }

    /// Folds what waits for a late view: the placements of the steps before the last one but one
    /// that published everything they said leave the slot, their lanes kept for the next steps;
    /// the steps left with nothing leave its index. The values of the channels stay, by step. The
    /// steps that left, or whose placements did, counted once each. Nothing to fold while the slot
    /// holds two steps or fewer. Off the steps, nothing allocated.
    /// `held`: the version every view it goes to holds every change up to, if they all hold one.
    fn fold(&mut self, held: Option<PublishCursor>) -> u32 {
        if self.steps.len() <= STATES_KEPT {
            return 0;
        }
        let mut folded = 0;
        if let Some(base) = self.covering_step(held) {
            folded = self.fold_before(base, held);
        }
        // A step with nothing in it, older than the two last, tells a view nothing.
        let mut at = self.steps.len() - STATES_KEPT;
        while at > 0 {
            at -= 1;
            let empty = self.steps.get(at).is_some_and(|step| {
                step.after.is_none() && !step.complete && !self.publication.channels().wrote_at(at)
            });
            if empty {
                // A step a view will not read, its state within a later one: skipped too.
                folded += u32::from(!self.steps.remove(at).folded);
                self.publication.forget_step(at);
            }
        }
        let last = self.steps.iter().rposition(|step| step.changed);
        self.last_changed = last.and_then(|at| u32::try_from(at).ok());
        folded
    }

    /// The last step, but the last that published, that says all the one published before it said.
    fn covering_step(&self, held: Option<PublishCursor>) -> Option<usize> {
        let mut published = self
            .steps
            .iter()
            .enumerate()
            .rev()
            .filter_map(|(at, step)| step.after.map(|after| (at, after.not_before(held))));
        let _last = published.next()?;
        let mut later = published.next()?;
        for before in published {
            if later.1.no_later_than(before.1) {
                return Some(later.0);
            }
            later = before;
        }
        None
    }

    /// Takes out of the slot the placements of the steps just before that of rank `base` that it
    /// says all of. Those steps, counted once each.
    fn fold_before(&mut self, base: usize, held: Option<PublishCursor>) -> u32 {
        let after_of = |step: &SlotStep| step.after.map(|after| after.not_before(held));
        let Some(after) = self.steps.get(base).and_then(after_of) else {
            return 0;
        };
        let from = self
            .steps
            .iter()
            .take(base)
            .rposition(|step| after_of(step).is_some_and(|older| !after.no_later_than(older)))
            .map_or(0, |kept| kept + 1);
        let ends_before = |steps: &[SlotStep], at: usize| {
            at.checked_sub(1)
                .and_then(|before| steps.get(before))
                .map(|step| step.ends)
                .unwrap_or_default()
        };
        let start = ends_before(&self.steps, from);
        let stop = ends_before(&self.steps, base);
        self.publication.forget_placements(start, stop);
        let mut folded = 0;
        for (at, step) in self.steps.iter_mut().enumerate().skip(from) {
            if at < base {
                folded += u32::from(!step.folded);
                step.folded = true;
                step.after = None;
                step.complete = false;
                step.after_gap = false;
                step.ends = start;
                step.changed = self.publication.channels().wrote_at(at);
            } else {
                step.ends = step.ends.less(start, stop);
                step.after_gap |= at == base;
            }
        }
        folded
    }
}

/// Fixed (structure): the steps a late view keeps the placements of: the two states an image slides
/// between.
pub(crate) const STATES_KEPT: usize = 2;

/// A step that a slot had no room for: refused rather than grown.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SegmentIndexFull;

/// The order of the output stages in the rings
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
/// A9.29): the stages a published slot passes through, and how many of the first
/// never skip a step. The stages that must show every step come first, then those that may skip,
/// the phase master the first of them unless it must show every step; in lockstep the phase master
/// never skips and is the first of all. The rank of a stage in the ring is not the rank it was
/// declared at.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct RingOrder {
    stages: u16,
    kept: u16,
}

impl RingOrder {
    /// `stages` stages, the first `kept` of which never skip a step (at most `stages`).
    pub const fn new(stages: u16, kept: u16) -> Self {
        Self {
            stages,
            kept: if kept < stages { kept } else { stages },
        }
    }

    /// The stages a slot passes through.
    pub const fn stages(self) -> u16 {
        self.stages
    }

    /// The first stages, which never skip a step: their steps count in `max_pending_ticks`.
    pub const fn kept(self) -> u16 {
        self.kept
    }

    /// Whether the stage of rank `rank` in the ring may skip steps: a view.
    #[inline]
    pub const fn skips(self, rank: u16) -> bool {
        rank >= self.kept && rank < self.stages
    }

    /// Whether the steps of a slot that waits for the stage of rank `rank` are pending.
    #[inline]
    const fn counts(self, rank: u16) -> bool {
        rank < self.kept
    }
}

/// The backlogs a ring of `slots` slots ordered by `order` may hold at once, each as deep as a
/// slot holds steps (`max_pending_ticks`). Without a stage, one: a slot is free again as soon as it
/// is published. Otherwise the one that waits, and one read by an image of each stage: the steps
/// that wait for the stages that show every step, every slot together, never pass one backlog
/// (`FrameRing::pending_ticks`), and what waits for a view is folded (`FrameSlot::fold`). When
/// every stage shows every step, two: the last of them reads what the others read before.
#[inline]
fn deep_backlogs(slots: usize, order: RingOrder) -> usize {
    /// Fixed (structure): the backlog that waits, and the one the last stage reads.
    const WAITING_AND_READ: usize = 2;
    if order.stages == 0 {
        1
    } else if order.kept == order.stages {
        WAITING_AND_READ.min(slots)
    } else {
        usize::from(order.stages).saturating_add(1).min(slots)
    }
}

/// Makes in `ahead` the spares of `added` backlogs more, shaped as `like` says, with room in its
/// vector for every spare of a ring of `slots` slots that may hold `backlogs` backlogs. Off the
/// image, when a stage is added; nothing before a step marked the reserve.
fn make_ahead(
    ahead: &mut Vec<FrameBuffer<TransformRecord>>,
    like: Option<(FamilyShape, MemoryAccount)>,
    (added, backlogs, slots): (usize, usize, usize),
) {
    let Some((shape, account)) = like else {
        return;
    };
    let kept = ahead
        .len()
        .saturating_add(added.saturating_mul(shape.spare));
    let all = FamilyShape {
        lanes: shape
            .spare
            .saturating_mul(backlogs)
            .saturating_add(shape.kept.saturating_mul(slots))
            .saturating_add(kept),
        kept,
        ..shape
    };
    // Spares of an older room are raised, never brought down.
    all.give_to(ahead, account, &mut Vec::new());
}

/// A published slot and the rank in the ring of the output stage it waits for.
#[derive(Debug)]
struct Waiting {
    slot: FrameSlot,
    stage: u16,
    /// The stages that read it, or that it passed, by rank (`read_bit`): every one before `stage`,
    /// and others past it only once the stages were ordered again.
    read: u64,
}

impl Waiting {
    /// `slot`, waiting for the stage of rank `stage`, read by `read`.
    #[inline]
    fn new(slot: FrameSlot, stage: u16, read: u64) -> Self {
        Self { slot, stage, read }
    }
}

/// A slot out in an image: the rank of its first step (`FrameSlot::place`), the rank of the stage whose image took it, the
/// stages before that read it, and the round of the last launch that set room apart for the joins
/// into it (`FrameSlot::joins_round`).
#[derive(Clone, Copy, Debug)]
struct Out {
    place: u64,
    stage: u16,
    read: u64,
    joins_round: u64,
    /// The records it left with (`records_in`).
    records: [usize; FAMILIES],
}

/// The records `slot` holds, of the placements and of the display sets. A length per lane.
#[inline]
fn records_in(slot: &FrameSlot) -> [usize; FAMILIES] {
    let publication = slot.publication();
    [publication.transforms(), publication.sets()].map(|lanes| lanes.family().records())
}

/// The bit of the stage of rank `rank` among those that read a slot: none past the sixty-fourth,
/// read in the order of the ranks whatever happens.
#[inline]
const fn read_bit(rank: u16) -> u64 {
    if (rank as u32) < u64::BITS {
        1 << rank
    } else {
        0
    }
}

/// The bits of every stage before that of rank `rank`.
#[inline]
const fn read_before(rank: u16) -> u64 {
    if (rank as u32) < u64::BITS {
        (1 << rank) - 1
    } else {
        u64::MAX
    }
}

/// The ring of the slots of one track: `frame.pipeline.slots` slots, those free and those
/// published and not yet read by every stage; the others are in a lot or an image.
#[derive(Debug)]
pub struct FrameRing {
    track: TrackId,
    free: Vec<FrameSlot>,
    /// The list a lot of service that trims carries the free slots in (`lend_free`), reserved
    /// with the slots: it changes places with the list of the lot, so that neither the lending
    /// nor the taking back allocates on the conductor.
    lent: Vec<FrameSlot>,
    /// The slots lent to the lot of service that trims (`lend_free`), until it gives them back
    /// (`take_back_lent`): free for the image that asks whether the track keeps a slot.
    lent_count: usize,
    waiting: VecDeque<Waiting>,
    /// The room its slots join in, for the whole track (`JoinRoom`).
    room: JoinRoom,
    slots: usize,
    capacity: usize,
    order: RingOrder,
    pending_ticks: u32,
    /// The steps the track went back over since its birth: what the rank of a step has past its
    /// number (`gone_back`). 0 for a track that never went back.
    gone_back: u32,
    /// The slots out in an image: the rank of the first step of each and the rank of the stage whose image
    /// took it, from the take to its `read_by` or `give_back_unread`. A slot that changed nothing
    /// never passes the stage of an older slot out, as it never passes one that waits. Its room,
    /// one per slot, reserved with the slots.
    out: Vec<Out>,
    /// By rank, the steps the stage will not show, their placements folded, since the conductor
    /// last read them (`take_folded`); and whether any is.
    folded: Vec<u32>,
    any_folded: bool,
    /// By rank, the rank of the step after the last one the stage took: a slot an image held while its stage
    /// was passed never comes after the newer ones the stages behind read.
    reached: Vec<u64>,
    /// By rank, the version the stage holds every change up to, those of the slots it read; none
    /// before it read one that published (`held_from`).
    held: Vec<Option<PublishCursor>>,
    /// By rank in the ring, whether the stage is passed (`pass_stage`): its slots go on to the
    /// next stage, or are free. One place per stage, made with the order.
    passed: Vec<bool>,
    /// Whether any stage is passed: what `wait_from` reads first.
    any_passed: bool,
    /// By rank, the copies of the settings of the render the slots that passed a passed stage
    /// held: given to the next slot that waits for it again
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A38.2 (i)). One place per stage, made with the order.
    passed_settings: Vec<SlotSettings>,
    /// The list `reorder` exchanges with `passed_settings`: a stage taken out, in a cycle,
    /// orders the stages again without allocating.
    passed_spare: Vec<SlotSettings>,
    /// The lanes of the last slot a lot of steps gave back: what a slot added is made with.
    like: BornLanes,
    /// What the slots past the first `born_from` were made with, all of them.
    born: BornLanes,
    born_from: usize,
    /// The spares of the backlogs a stage added lets the ring hold, made with it off the image
    /// (`grow_to`), by family, until the next lot gives them to its reserve
    /// (`PublishReserves::follow_ring`); and the backlogs spares were made for, which follow what
    /// its reserve covers at each launch (`note_backlogs`).
    ahead: AheadLanes,
    backlogs: usize,
}

/// Spares made ahead for the placements, then for the display sets.
#[derive(Default)]
pub(crate) struct AheadLanes(
    pub(crate) Vec<FrameBuffer<TransformRecord>>,
    pub(crate) Vec<FrameBuffer<TransformRecord>>,
);

impl core::fmt::Debug for AheadLanes {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple("AheadLanes")
            .field(&self.0.len())
            .field(&self.1.len())
            .finish()
    }
}

/// What the two families of lanes of a slot added to a ring are made with: the placements, then
/// the display sets (`Lanes::born_as`).
type BornLanes = (
    Option<(FamilyShape, MemoryAccount)>,
    Option<(FamilyShape, MemoryAccount)>,
);

impl FrameRing {
    /// The ring of `track`: `slots` slots, each holding `capacity` steps
    /// (`max_pending_ticks`), its slots passing through the stages of `order`, all reserved
    /// now.
    ///
    /// # Errors
    ///
    /// `setting.out_of_range`: fewer slots than `MIN_RING_SLOTS`, the least a ring works with,
    /// or slots of fewer steps than the lower bound of `frame.pipeline.max_pending_ticks`; the
    /// message cites the bounds. Nothing is raised in silence.
    pub fn new(
        track: TrackId,
        slots: usize,
        capacity: usize,
        order: RingOrder,
    ) -> Result<Self, FrameError> {
        if slots < usize::from(MIN_RING_SLOTS) {
            return Err(too_few_slots(slots));
        }
        let steps = FramePipelineSettings::MAX_PENDING_TICKS_RANGE;
        if wide(capacity) < u64::from(*steps.start()) {
            return Err(too_few_steps(capacity));
        }
        let backlogs = deep_backlogs(slots, order);
        Ok(Self {
            track,
            free: (0..slots)
                .map(|_| FrameSlot::new(track, capacity))
                .collect(),
            lent: Vec::with_capacity(slots),
            lent_count: 0,
            waiting: VecDeque::with_capacity(slots),
            room: JoinRoom::default(),
            slots,
            capacity,
            order,
            pending_ticks: 0,
            gone_back: 0,
            out: Vec::with_capacity(slots),
            folded: vec![0; usize::from(order.stages())],
            any_folded: false,
            reached: vec![0; usize::from(order.stages())],
            held: vec![None; usize::from(order.stages())],
            passed: vec![false; usize::from(order.stages())],
            any_passed: false,
            passed_settings: fresh_passed_settings(usize::from(order.stages())),
            // Room for the order of its making: a stage taken out reorders within it.
            passed_spare: Vec::with_capacity(usize::from(order.stages())),
            like: BornLanes::default(),
            born: BornLanes::default(),
            born_from: 0,
            ahead: AheadLanes::default(),
            backlogs,
        })
    }

    /// The slots of the ring.
    pub fn slots(&self) -> usize {
        self.slots
    }

    /// The shapes every slot past the first `slots` was made with, by family; none when they were
    /// not all made alike (the ring grew twice, its steps publishing more in between).
    #[inline]
    pub(crate) fn born_past(&self, slots: usize) -> (Option<FamilyShape>, Option<FamilyShape>) {
        if self.born_from > slots {
            return (None, None);
        }
        let shape = |born: Option<(FamilyShape, MemoryAccount)>| born.map(|(shape, _)| shape);
        (shape(self.born.0), shape(self.born.1))
    }

    /// The backlogs its slots may hold at once, each as deep as a slot holds steps: what the
    /// publication keeps spares for (`deep_backlogs`).
    #[inline]
    pub(crate) fn deep_backlogs(&self) -> usize {
        deep_backlogs(self.slots, self.order)
    }

    /// The spares made with the last stage added, by family, which the next lot takes.
    #[inline]
    pub(crate) fn ahead_mut(&mut self) -> &mut AheadLanes {
        &mut self.ahead
    }

    /// Notes the backlogs the reserve of the publication covers: what a stage added next makes
    /// spares past (`grow_to`).
    #[inline]
    pub(crate) fn note_backlogs(&mut self, backlogs: usize) {
        self.backlogs = backlogs;
    }

    /// The free slots, whose idle lanes the launch of a lot takes back.
    #[inline]
    pub(crate) fn free_mut(&mut self) -> &mut [FrameSlot] {
        &mut self.free
    }

    /// The order of the stages its slots pass through.
    pub fn order(&self) -> RingOrder {
        self.order
    }

    /// Grows the ring to `slots` slots, new ones free and reserved now, and the lists of free
    /// and of published slots with them, their lanes made as those of the last slot a lot of steps
    /// gave back, so that no step makes them, and so that a slot coming back from a lot or an image
    /// never grows them: when a stage is added, off the steady state (`002-architecture-conducteur-et-lots.md` A9.27
    /// and 29). Never shrinks.
    pub fn grow_to(&mut self, slots: usize) {
        let total = slots.max(self.slots);
        self.free.reserve(total.saturating_sub(self.free.len()));
        if self.slots < slots && self.born != self.like {
            self.born = self.like;
            self.born_from = self.slots;
        }
        while self.slots < slots {
            let mut slot = FrameSlot::new(self.track, self.capacity);
            let publication = slot.publication_mut();
            publication.transforms_mut().make_as(self.like.0);
            publication.sets_mut().make_as(self.like.1);
            self.free.push(slot);
            self.slots += 1;
        }
        self.waiting
            .reserve(self.slots.saturating_sub(self.waiting.len()));
        self.out.reserve(self.slots.saturating_sub(self.out.len()));
        self.lent
            .reserve(self.slots.saturating_sub(self.lent.len()));
        let backlogs = self.deep_backlogs();
        if backlogs > self.backlogs {
            let added = backlogs - self.backlogs;
            self.backlogs = backlogs;
            make_ahead(
                &mut self.ahead.0,
                self.like.0,
                (added, backlogs, self.slots),
            );
            make_ahead(
                &mut self.ahead.1,
                self.like.1,
                (added, backlogs, self.slots),
            );
        }
    }

    /// Passes the slots through the stages of `order` from now on, when a stage is added or taken
    /// out, or the phase master starts or stops skipping steps, off the steady state (`002-architecture-conducteur-et-lots.md` A9.29).
    /// The stage of rank `r` takes the rank `moved[r]`, one past the stages when it was
    /// taken out. A slot waits for the first stage that has not read it and that it waited for, or
    /// is free without one; a stage that read it never reads it again, whatever its new rank, nor
    /// does a stage added behind the slot. Its steps count as pending by its new rank. A slot in an
    /// image goes on by the new order when the image comes back.
    pub fn reorder(&mut self, order: RingOrder, moved: &[u16]) {
        self.order = order;
        // The ranks change: no stage stays passed; a stage still hidden is passed again as the
        // next lot of steps leaves.
        let stages = usize::from(order.stages());
        self.passed.clear();
        self.passed.resize(stages, false);
        self.any_passed = false;
        // The copies a passed stage holds follow it to its new rank; a stage taken out loses them.
        // Fresh copies in the spare list, within its room when the stages are no more than
        // before: grown only when a stage is added, off the frame.
        let mut passed_settings = core::mem::take(&mut self.passed_spare);
        passed_settings.clear();
        passed_settings.resize_with(stages, SlotSettings::default);
        for (carried, &rank) in self.passed_settings.iter_mut().zip(moved) {
            if let Some(into) = passed_settings.get_mut(usize::from(rank)) {
                *into = core::mem::take(carried);
            }
        }
        self.passed_spare = core::mem::replace(&mut self.passed_settings, passed_settings);
        self.folded.resize(stages, 0);
        // The slots of a stage moved take its steps again from its next image.
        self.reached.clear();
        self.reached.resize(stages, 0);
        // What each stage holds is read again from its next image.
        self.held.clear();
        self.held.resize(stages, None);
        for out in &mut self.out {
            out.read = new_reads(moved, out.read, order);
            out.stage = new_rank(moved, out.stage);
        }
        let mut at = 0;
        while let Some(waiting) = self.waiting.get_mut(at) {
            let stage = next_unread(moved, (waiting.stage, waiting.read), order);
            if stage < order.stages {
                waiting.stage = stage;
                waiting.read = new_reads(moved, waiting.read, order) | read_before(stage);
                Self::count(
                    &mut self.pending_ticks,
                    &mut waiting.slot,
                    order.counts(stage),
                );
                at += 1;
            } else if let Some(mut waiting) = self.waiting.remove(at) {
                Self::count(&mut self.pending_ticks, &mut waiting.slot, false);
                self.free.push(waiting.slot);
            }
        }
    }

    /// Takes from `before`, the ring this one replaces, every slot of which is free: the boxes
    /// of the copies of the settings of the render its slots hold, and a box made for each set
    /// any of them holds in every slot that lacks one (those it has more), so that no image after
    /// it makes them
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A38.15 (d)); the stages it passed, and the copies of the settings they hold
    /// (A38.2 (i)): a hidden view stays passed, and holds at its return a setting changed while it
    /// was; and the steps the track went back over. Off the frame, when the ring is replaced; the two
    /// rings are in the same order (the ring that waits is ordered with the one that runs).
    pub(crate) fn take_settings_from(&mut self, before: &mut FrameRing) {
        self.gone_back = before.gone_back;
        for (slot, old) in self.free.iter_mut().zip(before.free.iter_mut()) {
            core::mem::swap(
                slot.publication.settings_mut(),
                old.publication.settings_mut(),
            );
        }
        // Every slot, those it has more than `before` and those `before` never filled: a box
        // for each set any slot holds, made now.
        let mut like = SlotSettings::default();
        for slot in &self.free {
            like.make_boxes_like(slot.publication.settings());
        }
        for slot in &mut self.free {
            slot.publication.settings_mut().make_boxes_like(&like);
        }
        debug_assert_eq!(
            self.order, before.order,
            "a ring replaced by one of its order"
        );
        if self.order != before.order {
            return;
        }
        core::mem::swap(&mut self.passed, &mut before.passed);
        core::mem::swap(&mut self.held, &mut before.held);
        core::mem::swap(&mut self.passed_settings, &mut before.passed_settings);
        self.any_passed = before.any_passed;
        before.any_passed = false;
    }

    /// Passes on every slot that changed nothing and waits for a stage that draws only on news
    /// (`news_only`, by rank in the ring): it would never be drawn there. When a stage comes to
    /// draw only on news, or the stages are ordered again. A slot never passes an older one: the
    /// slots wait in the order of their steps, and one goes no further than the stage the slots
    /// before it wait for.
    pub fn pass_unchanged(&mut self, news_only: &[bool]) {
        let mut at = 0;
        // The lowest stage the slots before `at` wait for.
        let mut older: Option<u16> = None;
        while let Some(waiting) = self.waiting.get_mut(at) {
            if !waiting.slot.changed() {
                let held = lowest(older, out_before(&self.out, waiting.slot.place()));
                let passing = Passing {
                    news_only,
                    older: held,
                    passed: &self.passed,
                    any_passed: self.any_passed,
                };
                let reads = (waiting.stage, waiting.read);
                let rank = passing.onward(reads, &waiting.slot, &mut self.passed_settings);
                if rank >= self.order.stages {
                    if let Some(Waiting { mut slot, .. }) = self.waiting.remove(at) {
                        Self::count(&mut self.pending_ticks, &mut slot, false);
                        self.free.push(slot);
                    }
                    continue;
                }
                waiting.stage = rank;
                waiting.read |= read_before(rank);
                give_passed(&mut self.passed_settings, rank, &mut waiting.slot);
                Self::count(
                    &mut self.pending_ticks,
                    &mut waiting.slot,
                    self.order.counts(rank),
                );
            }
            older = lowest(older, Some(waiting.stage));
            at += 1;
        }
    }

    /// The steps published and not yet taken by every stage that never skips: what the
    /// back-pressure counts (`002-architecture-conducteur-et-lots.md` A9.29).
    #[inline]
    pub fn pending_ticks(&self) -> u32 {
        self.pending_ticks
    }

    /// The slots free.
    pub fn free_slots(&self) -> usize {
        self.free.len()
    }

    /// Lends every free slot to the lot of service that trims
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A21.5): they move into the list the ring keeps for it (`Vec::append`, within
    /// its room), which then changes places with `into`, the empty list of the lot. Off a step:
    /// while the lot is out the track plays no lot of steps; a slot an image gives back meanwhile
    /// goes to the free ones, reserved for every slot. `reserves`, the lanes the lot brings down,
    /// follow the ring first (`PublishReserves::follow_ring`): the trim counts the slots out from
    /// all of them, those added since the last lot of steps too. No allocation, no memory given
    /// back here.
    pub(crate) fn lend_free(&mut self, into: &mut Vec<FrameSlot>, reserves: &mut PublishReserves) {
        reserves.follow_ring(self);
        // The trim brings the spares down to the backlogs of the ring (`LaneReserve::begin_trim`):
        // a stage added again after it makes its own once more.
        self.backlogs = self.deep_backlogs();
        self.lent_count = self.free.len();
        self.lent.append(&mut self.free);
        core::mem::swap(&mut self.lent, into);
    }

    /// Lends to `into`, the empty room of the lot of service that trims, what the room of the joins
    /// holds past the vectors the last launch set apart for the joins under way (`lend_pool`).
    /// Those stay while a slot they were set apart for, or one it was joined into, waits or is out
    /// in an image (`FrameSlot::joins_round`), so that the images may join it while the lot is out,
    /// and no join grows a vector at the return of an image
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// §3.9, step 5). Once no such slot is left, no join is left: the whole room goes. Its worker
    /// gives it all back below the whole share (`JoinRoom::trim`). At the launch of that lot, on
    /// the conductor, a walk of the slots that wait and of those out: the lists of `into` grow when
    /// they hold more than ever before.
    pub(crate) fn lend_room(&mut self, into: &mut JoinRoom) {
        let round = self.room.publication.round;
        let held = self
            .waiting
            .iter()
            .map(|waiting| waiting.slot.joins_round)
            .chain(self.out.iter().map(|out| out.joins_round))
            .any(|joins_round| joins_round == round)
            .then_some(round);
        lend_pool(&mut self.room.steps, &mut into.steps, held);
        self.room.publication.lend_into(&mut into.publication, held);
    }

    /// Takes back what the lot of service carried of the room of the joins, `from`, left empty
    /// with its lists. On the conductor, at the return of that lot: the lists of the ring grow
    /// when they hold more than ever before. The room moved: a slot that found nothing to trade
    /// with tries again.
    pub(crate) fn take_back_room(&mut self, from: &mut JoinRoom) {
        take_back_pool(&mut self.room.steps, &mut from.steps);
        self.room.publication.take_back(&mut from.publication);
        self.room.moved();
    }

    /// Takes back the slots the lot of service lent by `lend_free` carried, `from` its list: free
    /// again (within the room of the free list, reserved for every slot), and the list, empty,
    /// back in the ring with its room, unless the ring grew meanwhile and reserved a larger one
    /// (`grow_to`): the list of the lot keeps its room then, never given back here. No
    /// allocation.
    pub(crate) fn take_back_lent(&mut self, from: &mut Vec<FrameSlot>) {
        self.lent_count = 0;
        self.free.append(from);
        if from.capacity() >= self.lent.capacity() {
            core::mem::swap(&mut self.lent, from);
        }
    }

    /// Whether no slot of the ring is out in an image: with the lot of its track home, every slot
    /// is in the ring, and the ring may go with its track
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A46.3).
    pub(crate) fn nothing_out(&self) -> bool {
        self.out.is_empty()
    }

    /// The slots published and waiting for a stage.
    pub fn waiting_slots(&self) -> usize {
        self.waiting.len()
    }

    /// Puts the steps of `slot` in the count of pending ones, or takes them out.
    #[inline]
    fn count(pending: &mut u32, slot: &mut FrameSlot, counted: bool) {
        if slot.counted == counted {
            return;
        }
        *pending = if counted {
            pending.saturating_add(slot.ticks())
        } else {
            pending.saturating_sub(slot.ticks())
        };
        slot.counted = counted;
    }

    /// Where the last slot published and not yet taken by any stage stands, if a lot from
    /// `first` can continue it: with several stages, a slot read by the first and waiting for
    /// the next may stand behind it. Never one a stage read before the stages were ordered again,
    /// which would not read the steps added.
    #[inline]
    fn continued(&self, first: TickIndex) -> Option<usize> {
        self.waiting
            .iter()
            .enumerate()
            .rev()
            .find(|(_, waiting)| waiting.stage == 0 && waiting.read == 0)
            .filter(|(_, waiting)| waiting.slot.end_place() == self.place(first))
            .map(|(at, _)| at)
    }

    /// Whether a lot of steps from `first` finds a slot: free, to continue, or left by two slots a
    /// view has not read once joined (`take_for_steps`). Asked before the lot is planned, so
    /// that a lot without a slot asks nothing.
    #[inline]
    pub fn can_take_for_steps(&self, first: TickIndex) -> bool {
        !self.free.is_empty() || self.continued(first).is_some() || self.joinable(None).is_some()
    }

    /// Two slots next to each other that wait for a view that may skip, which may be joined: the
    /// place of the older. `but`: a stage whose slots do not count. Any two such slots join: the
    /// slots wait in the order of their steps, which never overlap (`place_of`), and their marks
    /// join whatever consumers took them (`Marks::joined`,
    /// `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A38.14 (c)).
    fn joinable(&self, but: Option<u16>) -> Option<usize> {
        let order = self.order;
        let newer = self.waiting.iter().skip(1);
        self.waiting.iter().zip(newer).position(|(older, newer)| {
            older.stage == newer.stage && order.skips(older.stage) && Some(older.stage) != but
        })
    }

    /// Joins the slot after that of place `at` to it (`joinable`), and folds it. The slot left
    /// empty.
    fn join_at(&mut self, at: usize) -> Option<FrameSlot> {
        let mut newer = self.waiting.remove(at + 1)?.slot;
        let older = self.waiting.get_mut(at)?;
        debug_assert!(
            older.slot.end_place() <= newer.place(),
            "the slots wait in step order"
        );
        older.slot.join(&mut newer, &mut self.room);
        // The join left in the room the vectors it replaced.
        self.room.moved();
        older.read |= read_before(older.stage);
        self.fold_at(at);
        Some(newer)
    }

    /// The version every view from that of rank `stage` on holds every change up to: what a step
    /// published after an older one says of nothing they miss. None while one has read nothing. A
    /// passed view counts for nothing: it starts again from a complete publication.
    fn held_from(&self, stage: u16) -> Option<PublishCursor> {
        let held = self.held.iter().zip(&self.passed).skip(usize::from(stage));
        let mut views = held.filter(|(_, passed)| !**passed).map(|(held, _)| *held);
        let first = views.next()??;
        views.try_fold(first, |oldest, held| {
            Some(PublishCursor::older(oldest, held?))
        })
    }

    /// Folds the slot of place `at`, its steps noted skipped by the stage it waits for.
    fn fold_at(&mut self, at: usize) {
        let stage = self.waiting.get(at).map(|waiting| waiting.stage);
        let held = stage.and_then(|stage| self.held_from(stage));
        let Some(waiting) = self.waiting.get_mut(at) else {
            return;
        };
        let folded = waiting.slot.fold(held);
        if folded > 0
            && let Some(count) = self.folded.get_mut(usize::from(waiting.stage))
        {
            *count = count.saturating_add(folded);
            self.any_folded = true;
        }
    }

    /// Gathers what waits for the view of rank `stage`, so that it never keeps more than a late
    /// view needs: its slots joined into the oldest when `whole`, or when more steps wait than the
    /// two states an image slides between, then folded. The slots left empty are free. One
    /// comparison per slot waiting otherwise.
    fn gather(&mut self, stage: u16, whole: bool) {
        if !self.order.skips(stage) {
            return;
        }
        let steps: usize = self
            .waiting
            .iter()
            .filter(|waiting| waiting.stage == stage)
            .map(|waiting| waiting.slot.steps.len())
            .sum();
        if !whole && steps <= STATES_KEPT {
            return;
        }
        let mut at = 0;
        while at < self.waiting.len() {
            let waits = |at: usize| {
                self.waiting
                    .get(at)
                    .filter(|waiting| waiting.stage == stage)
            };
            if waits(at).is_none() {
                at += 1;
                continue;
            }
            // Any two slots of the view join (`joinable`).
            if waits(at + 1).is_some() {
                if let Some(freed) = self.join_at(at) {
                    self.free.push(freed);
                }
            } else {
                self.fold_at(at);
                at += 1;
            }
        }
    }

    /// Where the next lot of steps must publish from for a late view: the oldest cursor its steps
    /// waiting were published after, no older than what the view holds (`held_from`): otherwise
    /// each lot would say again what the one before it said again, without end. So what it
    /// publishes says all they said, and their placements may leave (`FrameSlot::fold`). None while
    /// no view has two steps that published waiting. A complete publication is not said again:
    /// what comes after it is. `late`, given the rank of each late view. A walk of the steps
    /// waiting for the views: two at most per view, and one a view in play leaves none.
    pub(crate) fn late_since(&self, mut late: impl FnMut(u16)) -> Option<PublishCursor> {
        let mut since = None;
        let mut rank = self.order.kept;
        while rank < self.order.stages {
            let mut published = 0;
            let mut oldest = None;
            let steps = self
                .waiting
                .iter()
                .filter(|waiting| waiting.stage == rank)
                .flat_map(|waiting| &waiting.slot.steps);
            for after in steps.filter_map(|step| step.after) {
                published += 1;
                if after != PublishCursor::NEVER {
                    oldest = Some(PublishCursor::merge(oldest, after));
                }
            }
            if published >= STATES_KEPT
                && let Some(oldest) = oldest
            {
                let oldest = oldest.not_before(self.held_from(rank));
                since = Some(PublishCursor::merge(since, oldest));
                late(rank);
            }
            rank += 1;
        }
        since
    }

    /// The records of every slot that waits or is out in an image, of the placements and of the
    /// display sets: no step that says again what a late view missed (`late_since`) says more. A
    /// walk of the slots, for a lot that carries such a step only.
    fn records_not_read(&self) -> [usize; FAMILIES] {
        let waiting = self.waiting.iter().map(|waiting| records_in(&waiting.slot));
        waiting
            .chain(self.out.iter().map(|out| out.records))
            .fold([0; FAMILIES], |[transforms, sets], [more, more_sets]| {
                [transforms + more, sets + more_sets]
            })
    }

    /// Makes ready the lanes the step of a lot of `steps` steps in `slot` that says again what a
    /// late view missed goes on in (`PublishReserves::ready_pieces`). At the launch of that lot.
    pub(crate) fn ready_pieces(
        &mut self,
        slot: &mut FrameSlot,
        steps: usize,
        reserves: &mut PublishReserves,
        feed: Option<&PublishFeed>,
    ) {
        let missed = self.records_not_read();
        let room = &mut self.room.publication;
        reserves.ready_pieces(slot, (missed, steps), feed, room);
    }

    /// Whether a lot that ends at step `end` may need the room of a join (`ready_joins`): a stage
    /// may skip, and more steps than a slot holds lie between the first step of the oldest slot
    /// that waits and `end`. Otherwise `ready_joins` would make no room: each slot it makes the
    /// room of waits, so it is no older than the oldest; the steps it holds never outnumber those
    /// from its first to its end; so it and every step after it to `end` number no more than the
    /// steps from the first of the oldest to `end`, which its own vectors hold. One test when no
    /// slot waits, two in an ordinary lot.
    #[inline]
    pub(crate) fn joins_ahead(&self, end: TickIndex) -> bool {
        self.waiting.front().is_some_and(|oldest| {
            self.place(end).saturating_sub(oldest.slot.place()) > wide(self.capacity)
        }) && self.order.kept < self.order.stages
    }

    /// Makes the room, for a lot that ends at step `end`, of the slot each view that may skip joins
    /// the steps newer than it to (`gather`): the slot `join_target` names, or else the oldest that
    /// will reach it, a stage before it showing every step and handing it many slots at once. Never
    /// the newest slot: two may wait unjoined, under the two states an image slides between, and
    /// `gather` joins the newer into the older. In the room of the track, a vector for its
    /// index and for each of its vectors of lanes that the steps after it to `end` will make short,
    /// rounded up to a power of two as a growing vector doubles
    /// (`PublishReserves::hold_join_room`), and the part of each channel it holds none of. Off the
    /// steps: the join, at the return of an image, takes it and grows nothing; a delay as long as
    /// one before finds it all, the slots given back to the room what their vectors held past their
    /// own once started again (`FrameSlot::give_room_back`). Each launch is a round of its own:
    /// every slot it makes the room of has its own vectors, set apart in the room, however many
    /// views are late at once; a slot joined for several views gets them once. Called only when
    /// `joins_ahead` says a join may need it, or for a lot that says again what a late view missed
    /// (`ready_pieces`): a walk of the slots that wait, by stage that may skip.
    pub(crate) fn ready_joins(&mut self, end: TickIndex, reserves: &mut PublishReserves) {
        let end = self.place(end);
        let round = self.room.publication.round.wrapping_add(1);
        self.room.publication.round = round;
        self.room.moved();
        for rank in self.order.kept..self.order.stages {
            let target = self
                .join_target(rank)
                .or_else(|| self.waiting.iter().position(|waiting| waiting.stage < rank));
            let Some(at) = target else {
                continue;
            };
            let Some(waiting) = self
                .waiting
                .get_mut(at)
                .filter(|waiting| waiting.slot.joins_round != round)
            else {
                continue;
            };
            let slot = &mut waiting.slot;
            slot.joins_round = round;
            // Every step after it, to the end of this lot, wherever it is (a slot that waits, out
            // in an image, or this lot's), may be joined to it.
            let more = usize::try_from(end.saturating_sub(slot.end_place())).unwrap_or(usize::MAX);
            let total = slot.steps.len().saturating_add(more);
            // Within the steps of a slot, its own vectors hold the join: no view is late. The lanes
            // a step says again what a view missed in may pass them.
            if total <= slot.capacity {
                if reserves.holds_pieces() {
                    reserves.hold_lanes_room(slot, more, &mut self.room.publication);
                }
                continue;
            }
            if slot.steps.capacity() < total {
                hold_in(&mut self.room.steps, total.next_power_of_two(), 1, round);
            }
            slot.publication.channels_mut().ready_marks(0, total);
            reserves.hold_join_room(slot, more, &mut self.room.publication);
        }
    }

    /// The place of the slot the steps to come join for the view of rank `stage` (`gather`): the
    /// oldest that waits for it: any two slots of a view join (`joinable`). None when no slot
    /// waits for it. A walk of the slots that wait, to the first for it.
    fn join_target(&self, stage: u16) -> Option<usize> {
        self.waiting
            .iter()
            .position(|waiting| waiting.stage == stage)
    }

    /// Whether as many steps wait for the views as an image slides between: one may be late. One
    /// comparison per slot that waits.
    #[inline]
    pub(crate) fn views_wait(&self) -> bool {
        let order = self.order;
        let views = self
            .waiting
            .iter()
            .filter(|waiting| order.skips(waiting.stage));
        views.map(|waiting| waiting.slot.steps.len()).sum::<usize>() >= STATES_KEPT
    }

    /// The steps each stage will not show, by its rank, given to `count`, since the last call: read
    /// by the conductor after a slot is published, taken or given back. One test otherwise.
    #[inline]
    pub(crate) fn take_folded(&mut self, mut count: impl FnMut(u16, u32)) {
        if !core::mem::take(&mut self.any_folded) {
            return;
        }
        for (rank, folded) in (0_u16..).zip(&mut self.folded) {
            if *folded > 0 {
                count(rank, core::mem::take(folded));
            }
        }
    }

    /// A slot for a lot of steps from `first` (`002-architecture-conducteur-et-lots.md` A9.27): a free one, emptied,
    /// when more than one is free; otherwise the last published and not yet taken by any
    /// stage, to which the lot adds its steps (its steps leave the count of pending ones while
    /// it is written); the last free one only when none can be continued; then one left by joining
    /// two slots a view has not read. `None` when there is none of them.
    #[inline]
    pub fn take_for_steps(&mut self, first: TickIndex) -> Option<FrameSlot> {
        if self.free.len() > 1 {
            return self.take_free(first);
        }
        let Some(at) = self.continued(first) else {
            if self.free.is_empty() {
                let mut freed = self.joinable(None).and_then(|at| self.join_at(at))?;
                self.start(&mut freed, first);
                freed.give_room_on_restart(&mut self.room);
                return Some(freed);
            }
            return self.take_free(first);
        };
        let mut waiting = self.waiting.remove(at)?;
        Self::count(&mut self.pending_ticks, &mut waiting.slot, false);
        Some(waiting.slot)
    }

    /// The rank of the step `tick` in all the steps the track ever played, were it played now
    /// (`FrameSlot::place`).
    #[inline]
    fn place(&self, tick: TickIndex) -> u64 {
        tick.0.saturating_add(u64::from(self.gone_back))
    }

    /// The track, whose next step was `from`, goes back: its next step is `to`. The slots published
    /// stay, and come before those of the steps it plays from there.
    #[cfg(feature = "rollback")]
    pub(crate) fn go_back(&mut self, from: TickIndex, to: TickIndex) {
        let steps = t3dd_base::saturated_u32_of(from.0.saturating_sub(to.0));
        self.gone_back = self.gone_back.saturating_add(steps);
    }

    /// Starts `slot` again from the step `first`, at its rank.
    #[inline]
    fn start(&self, slot: &mut FrameSlot, first: TickIndex) {
        slot.restart(first);
        slot.gone_back = (self.gone_back, self.gone_back);
    }

    /// A free slot, emptied for a lot from `first`.
    #[inline]
    fn take_free(&mut self, first: TickIndex) -> Option<FrameSlot> {
        let mut slot = self.free.pop()?;
        self.start(&mut slot, first);
        // Emptied, it gives back the room a join left it, past its own.
        slot.give_room_on_restart(&mut self.room);
        Some(slot)
    }

    /// The slot of a lot of steps back: published for the first stage, or free at once when
    /// there is no stage, or when it holds no step. Also how a slot taken for a lot that did
    /// not leave comes back. A slot that changed nothing passes the stages that draw only on news
    /// (`news_only`, by rank in the ring;
    /// `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md`
    /// A22.10 (b)): a track awake that changes nothing never fills its ring for a
    /// stage that will not draw it.
    #[inline]
    pub fn publish(&mut self, mut slot: FrameSlot, news_only: &[bool]) {
        let publication = slot.publication();
        if let Some(like) = publication.transforms().family().born_as() {
            self.like = (Some(like), publication.sets().family().born_as());
        }
        if self.order.stages == 0 || slot.ticks() == 0 {
            Self::count(&mut self.pending_ticks, &mut slot, false);
            self.free.push(slot);
            return;
        }
        self.wait_from(slot, (0, 0), news_only);
    }

    /// `slot` waits for the stage of rank `rank`, or, when it changed nothing, for the first
    /// stage from there that does not draw only on news, never past the stage an older slot of
    /// the ring waits for; past the last stage, it is free. It takes its place in the order of
    /// the steps: a slot never passes an older one, so that each stage reads the steps in their
    /// order.
    #[inline]
    fn wait_from(&mut self, mut slot: FrameSlot, (rank, read): (u16, u64), news_only: &[bool]) {
        let mut rank = after_read(rank, read);
        let place = self.place_of(slot.place());
        if !slot.changed() || self.any_passed {
            // The lowest stage an older slot waits for or is out in an image of: only for a slot
            // that changed nothing, which may pass a stage that draws only on news.
            let older = if slot.changed() {
                None
            } else {
                let waiting = self
                    .waiting
                    .iter()
                    .take(place)
                    .map(|waiting| waiting.stage)
                    .min();
                lowest(waiting, out_before(&self.out, slot.place()))
            };
            let passing = Passing {
                news_only,
                older,
                passed: &self.passed,
                any_passed: self.any_passed,
            };
            rank = passing.onward((rank, read), &slot, &mut self.passed_settings);
        }
        give_passed(&mut self.passed_settings, rank, &mut slot);
        if rank < self.order.stages {
            Self::count(&mut self.pending_ticks, &mut slot, self.order.counts(rank));
            let read = read | read_before(rank);
            self.waiting.insert(place, Waiting::new(slot, rank, read));
            self.gather(rank, false);
        } else {
            Self::count(&mut self.pending_ticks, &mut slot, false);
            self.free.push(slot);
        }
    }

    /// Where a slot whose first step has the rank `place` waits, in the order of the steps: after the last older
    /// one, looked for from the newest, where a slot coming back usually goes.
    #[inline]
    fn place_of(&self, place: u64) -> usize {
        self.waiting
            .iter()
            .rposition(|waiting| waiting.slot.place() < place)
            .map_or(0, |at| at + 1)
    }

    /// The slot whose first step has the rank `place` is back from its image: the stages that read it before that
    /// one.
    #[inline]
    fn back_from_image(&mut self, place: u64) -> u64 {
        let out = self.out.iter().position(|out| out.place == place);
        out.map_or(0, |at| self.out.swap_remove(at).read)
    }

    /// Whether a slot waits for the stage of rank `stage` in the ring.
    #[inline]
    pub fn has_for(&self, stage: u16) -> bool {
        self.waiting.iter().any(|waiting| waiting.stage == stage)
    }

    /// Whether a slot that changed something waits for the stage of rank `stage`: news for a
    /// stage that draws only on news.
    #[inline]
    pub fn has_changed_for(&self, stage: u16) -> bool {
        self.waiting
            .iter()
            .any(|waiting| waiting.stage == stage && waiting.slot.changed())
    }

    /// The slots that wait for the stage of rank `stage` in the ring, oldest first, given to
    /// `take` one by one: an image takes them. Their steps leave the count of pending ones
    /// when the last stage that never skips takes them.
    ///
    /// With several stages, what waits for a view is joined first: its image holds one slot, and
    /// the track and the other stages always keep slots to write and to read.
    ///
    /// When the image of the first stage would leave the track no slot it can count on (none free,
    /// none two slots of another view give once joined), its newest slot stays behind: the track
    /// continues it if it must; otherwise the next image of the stage takes it, so that the stage
    /// still reads its steps in their order. Not for a track in `lockstep`, which waits for the
    /// image anyway: each of its images shows the steps of its turn, never two turns at once
    /// (`002-architecture-conducteur-et-lots.md` A9.32).
    #[inline]
    pub fn take_for_image(
        &mut self,
        stage: u16,
        lockstep: bool,
        mut take: impl FnMut(FrameSlot) -> Result<(), FrameSlot>,
    ) {
        let order = self.order;
        if order.stages > 1 {
            self.gather(stage, true);
        }
        let spare = stage == 0
            && !lockstep
            && self.free.is_empty()
            && self.lent_count == 0
            && self.joinable(Some(stage)).is_none();
        // The slots this image takes: all of them, or all but the newest.
        let mut left = if spare {
            let waits = self
                .waiting
                .iter()
                .filter(|waiting| waiting.stage == stage)
                .count();
            waits.saturating_sub(1)
        } else {
            usize::MAX
        };
        // Taken by this stage, its steps stay pending only while a stage after it never skips.
        let counted = order.counts(stage.saturating_add(1));
        let mut at = 0;
        while left > 0 && at < self.waiting.len() {
            let waits = self
                .waiting
                .get(at)
                .is_some_and(|waiting| waiting.stage == stage);
            if !waits {
                at += 1;
                continue;
            }
            left -= 1;
            let Some(mut waiting) = self.waiting.remove(at) else {
                break;
            };
            let before = waiting.slot.counted;
            Self::count(&mut self.pending_ticks, &mut waiting.slot, counted);
            let (place, end, read) = (waiting.slot.place(), waiting.slot.end_place(), waiting.read);
            let joins_round = waiting.slot.joins_round;
            let records = records_in(&waiting.slot);
            if let Err(mut slot) = take(waiting.slot) {
                Self::count(&mut self.pending_ticks, &mut slot, before);
                self.waiting.insert(at, Waiting::new(slot, stage, read));
                break;
            }
            if let Some(reached) = self.reached.get_mut(usize::from(stage)) {
                *reached = end;
            }
            // Within the room reserved with the slots: one entry per slot at most, never full.
            debug_assert!(
                self.out.len() < self.out.capacity(),
                "more slots out in images than the ring holds"
            );
            if self.out.len() < self.out.capacity() {
                self.out.push(Out {
                    place,
                    stage,
                    read,
                    joins_round,
                    records,
                });
            }
        }
    }

    /// Passes the stage of rank `stage`
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A38.2 (i)), a hidden view: its slots, and those that come next, go on to the
    /// next stage (past the stages that draw only on news, `news_only`, when they changed nothing),
    /// or are free after the last. On a take back that needs a slot, off the steady state: within
    /// the room of the slots.
    pub(crate) fn pass_stage(&mut self, stage: u16, news_only: &[bool]) {
        // Not while an image of the stage is out and a stage behind it reads on: a slot moved on
        // would pass an older one that image holds
        // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
        // A38.2 (i)). With every stage behind it passed too, the slots are free:
        // nothing of them is kept.
        let read_behind = self
            .passed
            .iter()
            .skip(usize::from(stage) + 1)
            .any(|&passed| !passed);
        if read_behind && self.out.iter().any(|out| out.stage == stage) {
            return;
        }
        let Some(passed) = self.passed.get_mut(usize::from(stage)) else {
            return;
        };
        if *passed {
            return;
        }
        *passed = true;
        self.any_passed = true;
        // A slot moved on takes back its place in the order of the steps, or leaves. Each search
        // starts again from the oldest: the slots it joins at the next stage (`gather`) may bring
        // one that still waits for this stage down before the place of the last. None moved on
        // waits for it again (`Passing::onward` steps over a passed stage), so the walk ends.
        while let Some(at) = self
            .waiting
            .iter()
            .position(|waiting| waiting.stage == stage)
        {
            if let Some(waiting) = self.waiting.remove(at) {
                self.wait_from(waiting.slot, (stage, waiting.read), news_only);
            }
        }
    }

    /// The stage of rank `stage` draws again: its slots wait for it again
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A38.2 (i)). One read when no stage is passed.
    #[inline]
    pub(crate) fn unpass_stage(&mut self, stage: u16) {
        if !self.any_passed {
            return;
        }
        if let Some(passed) = self.passed.get_mut(usize::from(stage)) {
            *passed = false;
        }
        self.any_passed = self.passed.contains(&true);
    }

    /// A slot an image of the stage of rank `stage` read: on to the next stage (past the stages
    /// that draw only on news, `news_only`, when it changed nothing), or free after the last.
    ///
    /// The slots that changed nothing and were held behind it stay where they are: the caller
    /// lets them pass by one `pass_unchanged`, once every slot of the image is read, when a
    /// stage draws only on news.
    #[inline]
    pub fn read_by(&mut self, slot: FrameSlot, stage: u16, news_only: &[bool]) {
        let read = self.back_from_image(slot.place()) | read_bit(stage);
        if let Some(through) = slot.publication.through()
            && let Some(held) = self.held.get_mut(usize::from(stage))
        {
            *held = Some(through);
        }
        let from = if read_bit(stage) == 0 { stage + 1 } else { 0 };
        let mut rank = after_read(from, read);
        // A view passed while the image was out, back since, read newer slots: never this one
        // after them.
        while self
            .reached
            .get(usize::from(rank))
            .is_some_and(|&reached| slot.place() < reached)
        {
            rank = after_read(rank + 1, read);
        }
        self.wait_from(slot, (rank, read), news_only);
    }

    /// A slot an image of the stage of rank `stage` took but could not leave with (the
    /// scheduler refused it): it waits again for that stage, at its place in the order of the
    /// steps, and its steps count again as pending when that stage never skips.
    #[inline]
    pub fn give_back_unread(&mut self, mut slot: FrameSlot, stage: u16) {
        let place = slot.place();
        let read = self.back_from_image(place);
        if let Some(reached) = self.reached.get_mut(usize::from(stage)) {
            *reached = (*reached).min(place);
        }
        Self::count(&mut self.pending_ticks, &mut slot, self.order.counts(stage));
        let at = self.place_of(place);
        self.waiting.insert(at, Waiting::new(slot, stage, read));
    }
}

/// What moves a slot on from a stage (`wait_from`, `pass_unchanged`): the stages that draw only
/// on news (`news_only`), passed by a slot that changed nothing, never past `older`, the lowest
/// stage an older slot waits for or is out in an image of; and the passed stages (`passed`, read
/// only when `any_passed`), passed by every slot.
struct Passing<'a> {
    news_only: &'a [bool],
    older: Option<u16>,
    passed: &'a [bool],
    any_passed: bool,
}

impl Passing<'_> {
    /// The stage `slot` waits for from the stage of rank `rank`: both passes taken in turn until
    /// neither moves it. The copies of the settings of the render of a slot that passes a passed
    /// stage go to `carried`, for the next slot that waits for that stage again.
    /// A stage that `read` the slot is passed too.
    fn onward(
        &self,
        (mut rank, read): (u16, u64),
        slot: &FrameSlot,
        carried: &mut [SlotSettings],
    ) -> u16 {
        loop {
            let before = rank;
            rank = after_read(rank, read);
            if !slot.changed() {
                rank = passed(rank, self.news_only, self.older);
            }
            while self.any_passed && self.passed.get(usize::from(rank)).copied().unwrap_or(false) {
                if let Some(carried) = carried.get_mut(usize::from(rank)) {
                    let _lost = carried.carry_from(slot.publication.settings());
                }
                rank = rank.saturating_add(1);
            }
            if rank == before {
                return rank;
            }
        }
    }
}

/// The copies of the settings of the render the slots that passed the stage of rank `rank` held
/// (`carried`, by rank), given to `slot`, which now waits for it, for the stage to read
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
/// A38.2 (i)). Spent once given; kept, to be given again, when a copy is refused.
#[inline]
fn give_passed(carried: &mut [SlotSettings], rank: u16, slot: &mut FrameSlot) {
    if let Some(carried) = carried
        .get_mut(usize::from(rank))
        .filter(|carried| carried.any_advanced())
        && slot.publication.settings_mut().carry_from(carried).is_ok()
    {
        carried.restart();
    }
}

/// No copy of the settings of the render held yet for each of `stages` stages.
fn fresh_passed_settings(stages: usize) -> Vec<SlotSettings> {
    (0..stages).map(|_| SlotSettings::default()).collect()
}

/// The first stage from that of rank `rank` that has not `read` the slot.
#[inline]
fn after_read(mut rank: u16, read: u64) -> u16 {
    while read & read_bit(rank) != 0 {
        rank += 1;
    }
    rank
}

/// The stages that `read` a slot, at their new ranks (`moved` by old rank) in `order`.
fn new_reads(moved: &[u16], read: u64, order: RingOrder) -> u64 {
    let mut reads = 0;
    for (old, &rank) in (0_u16..).zip(moved) {
        if read & read_bit(old) != 0 && rank < order.stages {
            reads |= read_bit(rank);
        }
    }
    reads
}

/// The new rank of the first stage a slot that waited for that of rank `stage`, the ones of `read`
/// having read it, still waits for; past the stages when none of them stays.
fn next_unread(moved: &[u16], (stage, read): (u16, u64), order: RingOrder) -> u16 {
    (0_u16..)
        .zip(moved)
        .filter(|&(old, &rank)| old >= stage && read & read_bit(old) == 0 && rank < order.stages)
        .map(|(_, &rank)| rank)
        .min()
        .unwrap_or(u16::MAX)
}

/// The rank, once the stages are ordered again, of the stage of rank `rank` (`moved` by old
/// rank); a rank past the stages when it was taken out.
#[inline]
fn new_rank(moved: &[u16], rank: u16) -> u16 {
    moved.get(usize::from(rank)).copied().unwrap_or(u16::MAX)
}

/// The lowest of two stages, either absent.
#[inline]
fn lowest(a: Option<u16>, b: Option<u16>) -> Option<u16> {
    a.into_iter().chain(b).min()
}

/// The lowest stage among the slots out in an image (`out`) older than a slot whose first step has
/// the rank `place`.
#[inline]
fn out_before(out: &[Out], place: u64) -> Option<u16> {
    out.iter()
        .filter(|out| out.place < place)
        .map(|out| out.stage)
        .min()
}

/// The stage a slot that changed nothing waits for, from the stage of rank `rank`: the first
/// that does not draw only on news (`news_only`), never past `older`, the lowest stage an older
/// slot waits for.
#[inline]
fn passed(mut rank: u16, news_only: &[bool], older: Option<u16>) -> u16 {
    while news_only.get(usize::from(rank)).copied().unwrap_or(false)
        && older.is_none_or(|older| rank < older)
    {
        rank = rank.saturating_add(1);
    }
    rank
}

/// The refusal of a ring of `slots` slots, fewer than `MIN_RING_SLOTS`, the lower bound of
/// `frame.pipeline.slots`: the refusal of the conductor's check, the key named from its
/// declaration.
fn too_few_slots(slots: usize) -> FrameError {
    count_out_of_range(
        FramePipelineSettings::SLOTS,
        slots,
        &FramePipelineSettings::SLOTS_RANGE,
    )
}

/// The refusal of slots of `capacity` steps, fewer than `frame.pipeline.max_pending_ticks`
/// admits: the refusal of the conductor's check, the key named from its declaration.
fn too_few_steps(capacity: usize) -> FrameError {
    count_out_of_range(
        FramePipelineSettings::MAX_PENDING_TICKS,
        capacity,
        &FramePipelineSettings::MAX_PENDING_TICKS_RANGE,
    )
}

#[cfg(test)]
mod tests {
    use t3dd_base::TrackId;

    use super::*;

    /// The ring of `TrackId::MAIN`, of `slots` slots of 16 steps, through the stages of `order`.
    fn ring_of(slots: usize, order: RingOrder) -> FrameRing {
        match FrameRing::new(TrackId::MAIN, slots, 16, order) {
            Ok(ring) => ring,
            Err(error) => panic!("a ring of {slots} slots: {error}"),
        }
    }

    /// A ring of fewer slots than `MIN_RING_SLOTS` is refused, the least cited; it used to be
    /// raised to it in silence.
    #[test]
    fn a_ring_of_too_few_slots_is_refused() {
        let fewest = usize::from(MIN_RING_SLOTS);
        let refused = FrameRing::new(TrackId::MAIN, fewest - 1, 16, ONE);
        let Err(error) = refused else {
            panic!("a ring under the fewest slots is refused");
        };
        assert_eq!(error.code, t3dd_settings::codes::OUT_OF_RANGE);
        // The key named from its declaration, and its bounds.
        let text = error.to_string();
        let slots = FramePipelineSettings::SLOTS;
        let Some(decl) = slots.decl() else {
            panic!("frame.pipeline.slots is declared");
        };
        assert!(text.contains(decl.name), "{text}");
        assert!(text.contains(&format!("{fewest} to")), "{text}");
        assert_eq!(ring_of(fewest, ONE).slots(), fewest);
    }

    /// Slots of fewer steps than `frame.pipeline.max_pending_ticks` admits are refused, the
    /// bounds cited; a slot used to be raised to one step in silence.
    #[test]
    fn a_ring_of_slots_too_small_is_refused() {
        let steps = FramePipelineSettings::MAX_PENDING_TICKS_RANGE;
        let fewest = usize::try_from(*steps.start()).unwrap_or(usize::MAX);
        let fewest_slots = usize::from(MIN_RING_SLOTS);
        let Err(error) = FrameRing::new(TrackId::MAIN, fewest_slots, fewest - 1, ONE) else {
            panic!("slots under the fewest steps are refused");
        };
        assert_eq!(error.code, t3dd_settings::codes::OUT_OF_RANGE);
        let text = error.to_string();
        assert!(
            text.contains(&format!("{} to {}", steps.start(), steps.end())),
            "{text}"
        );
        let Some(decl) = FramePipelineSettings::MAX_PENDING_TICKS.decl() else {
            panic!("frame.pipeline.max_pending_ticks is declared");
        };
        assert!(text.contains(decl.name), "{text}");
        assert!(FrameRing::new(TrackId::MAIN, fewest_slots, fewest, ONE).is_ok());
        assert_eq!(FrameSlot::new(TrackId::MAIN, 0).capacity(), 0);
    }

    /// One stage, the phase master.
    const ONE: RingOrder = RingOrder::new(1, 1);
    /// The phase master, then a stage that may skip.
    const SKIPPING: RingOrder = RingOrder::new(2, 1);
    /// The phase master, then a stage that must show every step.
    const KEPT: RingOrder = RingOrder::new(2, 2);

    /// The backlogs the reserve of the publication covers: one without a stage; the one that waits
    /// and the one read when every stage shows every step; the one that waits and one read by each
    /// stage when one may skip, never more than the slots.
    #[test]
    fn the_backlogs_a_ring_may_hold_follow_its_stages() {
        assert_eq!(ring_of(5, RingOrder::new(0, 0)).deep_backlogs(), 1);
        assert_eq!(ring_of(5, ONE).deep_backlogs(), 2);
        assert_eq!(ring_of(5, KEPT).deep_backlogs(), 2);
        assert_eq!(ring_of(5, SKIPPING).deep_backlogs(), 3);
        let mut ring = ring_of(3, ONE);
        ring.reorder(SKIPPING, &[0]);
        ring.grow_to(4);
        assert_eq!(ring.deep_backlogs(), 3);
    }

    /// A lot of `ticks` steps from `first` published in `ring`.
    fn publish_lot(ring: &mut FrameRing, first: u64, ticks: u32) {
        let Some(mut slot) = ring.take_for_steps(TickIndex(first)) else {
            panic!("a slot for steps");
        };
        for _ in 0..ticks {
            assert!(slot.close_tick(SimClock::default()).is_ok());
        }
        ring.publish(slot, &[]);
    }

    /// An image of the stage of rank `stage`, taken and read back at once.
    fn image(ring: &mut FrameRing, stage: u16) -> Vec<u64> {
        let mut read = Vec::new();
        ring.take_for_image(stage, false, |slot| {
            read.push(slot);
            Ok(())
        });
        let firsts = read.iter().map(|slot| slot.first().0).collect();
        for slot in read.drain(..) {
            ring.read_by(slot, stage, &[]);
        }
        firsts
    }

    /// A slot that changed nothing passes the stages that draw only on news, without waiting
    /// for them, and its steps are not pending; a slot that changed something waits for them; a
    /// stage that comes to draw only on news lets go of the slots of nothing that waited for it.
    #[test]
    fn a_slot_of_nothing_passes_the_stages_that_draw_on_news() {
        let mut ring = ring_of(3, KEPT);
        let news_only = [true, false];
        let Some(mut still) = ring.take_for_steps(TickIndex(0)) else {
            panic!("a slot for steps");
        };
        assert!(still.close_tick(SimClock::default()).is_ok());
        assert!(!still.changed() && still.last_change().is_none());
        ring.publish(still, &news_only);
        assert!(
            !ring.has_for(0) && ring.has_for(1),
            "past the stage on news"
        );
        assert!(!ring.has_changed_for(1));
        // A slot of a step that changed something waits for it.
        let Some(mut moved) = ring.take_for_steps(TickIndex(1)) else {
            panic!("a slot for steps");
        };
        assert!(moved.close_tick(SimClock::default()).is_ok());
        // A step with neither a record nor a value changes nothing; a value in a channel does.
        let channel = crate::test_support::test_channel("test.frame.ring");
        if let Some(lane) = moved.publication_mut().channels_mut().lane_mut(channel) {
            lane.push(7);
        }
        assert!(moved.close_tick(SimClock::default()).is_ok());
        assert_eq!(moved.last_change().map(|step| step.changed), Some(true));
        assert!(moved.changed());
        ring.publish(moved, &news_only);
        assert!(ring.has_changed_for(0));
        // The second stage comes to draw on news too: the slot of nothing waiting for it passes.
        ring.pass_unchanged(&[true, true]);
        assert!(!ring.has_for(1), "let go");
        assert!(ring.has_changed_for(0), "the slot that changed stays");
    }

    /// A slot never passes an older one of its track: the first stage draws on news, the second
    /// draws continuously; a slot A that changed something, then a slot B that changed nothing.
    /// B waits behind A for the first stage, and the second stage reads A then B, in the order
    /// of their steps.
    #[test]
    fn a_slot_of_nothing_never_passes_an_older_one() {
        let mut ring = ring_of(4, KEPT);
        let news_only = [true, false];
        let channel = crate::test_support::test_channel("test.frame.ring_order");
        let Some(mut moved) = ring.take_for_steps(TickIndex(0)) else {
            panic!("a slot for steps");
        };
        if let Some(lane) = moved.publication_mut().channels_mut().lane_mut(channel) {
            lane.push(1);
        }
        assert!(moved.close_tick(SimClock::default()).is_ok());
        ring.publish(moved, &news_only);
        let Some(mut still) = ring.take_for_steps(TickIndex(1)) else {
            panic!("a slot for steps");
        };
        assert!(still.close_tick(SimClock::default()).is_ok());
        assert!(!still.changed());
        ring.publish(still, &news_only);
        assert!(
            !ring.has_for(1),
            "the slot of nothing waits behind the older one"
        );
        assert_eq!(image(&mut ring, 1), Vec::<u64>::new());
        assert_eq!(
            image(&mut ring, 0),
            [0, 1],
            "the first stage reads both, in order"
        );
        assert_eq!(
            image(&mut ring, 1),
            [0, 1],
            "the second stage reads them in order"
        );
        assert_eq!(ring.free_slots(), 4);
    }

    /// A slot of `ring` from step `first`, of one step, that changed something when `moved`.
    fn one_step(ring: &mut FrameRing, first: u64, moved: bool) -> FrameSlot {
        let Some(mut slot) = ring.take_for_steps(TickIndex(first)) else {
            panic!("a slot for steps");
        };
        if moved {
            let channel = crate::test_support::test_channel("test.frame.ring_out");
            if let Some(lane) = slot.publication_mut().channels_mut().lane_mut(channel) {
                lane.push(1);
            }
        }
        assert!(slot.close_tick(SimClock::default()).is_ok());
        slot
    }

    /// The firsts steps of the slots that wait, in their order.
    fn waiting_firsts(ring: &FrameRing) -> Vec<u64> {
        ring.waiting
            .iter()
            .map(|waiting| waiting.slot.first().0)
            .collect()
    }

    /// A slot that changed nothing never passes an older one out in an image: A, which changed
    /// something, is out in an image of the first stage (on news) when B, which changed nothing,
    /// is published; B waits behind it, and the second stage (continuous) reads A then B.
    #[test]
    fn a_slot_of_nothing_never_passes_an_older_one_in_an_image() {
        let mut ring = ring_of(4, KEPT);
        let news_only = [true, false];
        let moved = one_step(&mut ring, 0, true);
        ring.publish(moved, &news_only);
        let mut out = Vec::new();
        ring.take_for_image(0, false, |slot| {
            out.push(slot);
            Ok(())
        });
        assert_eq!(out.len(), 1, "A in the image");
        let still = one_step(&mut ring, 1, false);
        ring.publish(still, &news_only);
        assert!(!ring.has_for(1), "B held behind A, out in its image");
        for slot in out.drain(..) {
            ring.read_by(slot, 0, &news_only);
        }
        ring.pass_unchanged(&news_only);
        assert!(!ring.has_for(0), "B passes the first stage once A is read");
        assert_eq!(
            image(&mut ring, 1),
            [0, 1],
            "the second stage reads A then B"
        );
    }

    /// A slot the scheduler refused waits again at its place in the order of the steps: A, older,
    /// waits for the third stage; B, newer, taken by the second stage, comes back behind A.
    #[test]
    fn a_slot_given_back_unread_keeps_the_order_of_the_steps() {
        let mut ring = ring_of(4, RingOrder::new(3, 3));
        let older = one_step(&mut ring, 0, true);
        ring.publish(older, &[]);
        assert_eq!(image(&mut ring, 0), [0]);
        assert_eq!(image(&mut ring, 1), [0]);
        let newer = one_step(&mut ring, 1, true);
        ring.publish(newer, &[]);
        assert_eq!(image(&mut ring, 0), [1]);
        let mut out = Vec::new();
        ring.take_for_image(1, false, |slot| {
            out.push(slot);
            Ok(())
        });
        for slot in out.drain(..) {
            ring.give_back_unread(slot, 1);
        }
        assert_eq!(
            waiting_firsts(&ring),
            [0, 1],
            "B behind A, in the order of the steps"
        );
        assert!(ring.out.is_empty(), "nothing out after the refusal");
    }

    #[test]
    fn a_slot_passes_through_every_stage_then_is_free() {
        let mut ring = ring_of(3, KEPT);
        publish_lot(&mut ring, 0, 4);
        assert_eq!(ring.pending_ticks(), 4);
        let mut read = Vec::new();
        ring.take_for_image(0, false, |slot| {
            read.push(slot);
            Ok(())
        });
        assert_eq!(ring.pending_ticks(), 4, "the second stage has not taken it");
        for slot in read.drain(..) {
            ring.read_by(slot, 0, &[]);
        }
        assert!(ring.has_for(1));
        ring.take_for_image(1, false, |slot| {
            read.push(slot);
            Ok(())
        });
        assert_eq!(ring.pending_ticks(), 0);
        for slot in read.drain(..) {
            ring.read_by(slot, 1, &[]);
        }
        assert_eq!(ring.free_slots(), 3);
    }

    #[test]
    fn without_a_free_slot_to_spare_the_last_published_is_continued() {
        let mut ring = ring_of(2, ONE);
        publish_lot(&mut ring, 0, 1);
        // One free slot left: it stays in reserve, the published one is continued.
        let Some(mut slot) = ring.take_for_steps(TickIndex(1)) else {
            panic!("the last published, continued");
        };
        assert_eq!(slot.ticks(), 1);
        assert_eq!(ring.free_slots(), 1, "the reserve");
        assert_eq!(ring.pending_ticks(), 0);
        assert!(slot.close_tick(SimClock::default()).is_ok());
        ring.publish(slot, &[]);
        assert_eq!(ring.pending_ticks(), 2);
        // Nothing to continue (a step that does not follow): the reserve is taken.
        let Some(slot) = ring.take_for_steps(TickIndex(7)) else {
            panic!("the reserve");
        };
        assert_eq!(slot.first(), TickIndex(7));
        assert_eq!(ring.free_slots(), 0);
        let mut full = FrameSlot::new(TrackId::MAIN, 1);
        assert!(full.close_tick(SimClock::default()).is_ok());
        assert_eq!(full.close_tick(SimClock::default()), Err(SegmentIndexFull));
    }

    /// Two stages, no free slot: a slot the first stage read waits for the second behind the
    /// newest slot of the first; the lot of steps continues that one.
    #[test]
    fn with_two_stages_the_newest_of_the_first_is_continued() {
        let mut ring = ring_of(2, KEPT);
        publish_lot(&mut ring, 0, 1);
        // The first stage takes the older slot; the newer is published while its image runs.
        let mut read = Vec::new();
        ring.take_for_image(0, false, |slot| {
            read.push(slot);
            Ok(())
        });
        publish_lot(&mut ring, 1, 1);
        for slot in read.drain(..) {
            ring.read_by(slot, 0, &[]);
        }
        assert_eq!(ring.free_slots(), 0);
        assert_eq!(ring.waiting_slots(), 2);
        let Some(continued) = ring.take_for_steps(TickIndex(2)) else {
            panic!("the newest slot of the first stage, continued");
        };
        assert_eq!(continued.first(), TickIndex(1));
        assert_eq!(
            ring.pending_ticks(),
            1,
            "the slot of the second stage, which never skips, still counts"
        );
        assert!(ring.has_for(1));
        // A step that does not follow it continues nothing, and the second stage never skips.
        ring.publish(continued, &[]);
        assert!(ring.take_for_steps(TickIndex(5)).is_none());
        assert!(!ring.can_take_for_steps(TickIndex(5)));
    }

    /// An image takes every slot published: the reserve is what the next lot finds, so a
    /// long image never holds the steps
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A9.27).
    #[test]
    fn an_image_never_takes_the_reserve() {
        let mut ring = ring_of(3, ONE);
        let mut first = TickIndex(0);
        // Four lots while no image runs: two slots published, one kept free.
        for _ in 0..4 {
            let Some(mut slot) = ring.take_for_steps(first) else {
                panic!("a slot");
            };
            assert!(slot.close_tick(SimClock::default()).is_ok());
            first = TickIndex(first.0 + 1);
            ring.publish(slot, &[]);
        }
        assert_eq!(ring.waiting_slots(), 2);
        assert_eq!(ring.free_slots(), 1);
        // A long image takes both; the next lot finds the reserve.
        let mut taken = Vec::new();
        ring.take_for_image(0, false, |slot| {
            taken.push(slot);
            Ok(())
        });
        assert_eq!(taken.len(), 2);
        assert!(ring.take_for_steps(first).is_some(), "never blocked");
        // Grown when a stage is added: new free slots.
        let mut ring = ring_of(3, ONE);
        ring.grow_to(4);
        assert_eq!(ring.slots(), 4);
        assert_eq!(ring.free_slots(), 4);
    }

    /// A ring grown twice between two lots, its steps having published more in between, never says
    /// the slots of the first growth were made as those of the second: the reserve makes their part
    /// (`LaneReserve::follow_ring`). Grown twice alike, it says what they were made with.
    #[test]
    fn slots_added_before_a_rise_are_never_said_made_at_it() {
        let Ok(account) = t3dd_alloc::declare_account("test.frame.ring_born") else {
            panic!("an account");
        };
        let shape = FamilyShape {
            lanes: 4,
            kept: 1,
            room: 64,
            spare: 0,
        };
        let mut ring = ring_of(3, ONE);
        ring.grow_to(4);
        ring.like = (Some((shape, account)), None);
        ring.grow_to(5);
        assert_eq!(ring.born_past(3), (None, None), "the fourth was made bare");
        assert_eq!(ring.born_past(4), (Some(shape), None));
        ring.grow_to(6);
        assert_eq!(ring.born_past(4), (Some(shape), None), "two made alike");
    }

    /// No slot free nor to continue, two slots waiting for a view: they are joined, and the one
    /// left serves the lot; the view loses no step
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A9.28).
    #[test]
    fn two_slots_waiting_for_a_view_give_one_to_the_steps() {
        let mut ring = ring_of(3, SKIPPING);
        publish_lot(&mut ring, 0, 1);
        assert_eq!(ring.pending_ticks(), 1, "the master has not taken it");
        assert_eq!(image(&mut ring, 0), vec![0]);
        assert_eq!(ring.pending_ticks(), 0, "a view never counts");
        // The steps a sleep skipped lie between them.
        publish_lot(&mut ring, 7, 1);
        assert_eq!(image(&mut ring, 0), vec![7]);
        let Some(_writing) = ring.take_for_steps(TickIndex(8)) else {
            panic!("the last free one");
        };
        assert_eq!((ring.free_slots(), ring.waiting_slots()), (0, 2));
        assert!(ring.can_take_for_steps(TickIndex(9)), "two to join");
        let Some(slot) = ring.take_for_steps(TickIndex(9)) else {
            panic!("the slot left by the join");
        };
        assert_eq!((slot.first(), slot.ticks()), (TickIndex(9), 0));
        assert_eq!(ring.waiting_slots(), 1);
        let ticks: u32 = ring
            .waiting
            .iter()
            .map(|waiting| waiting.slot.ticks())
            .sum();
        assert_eq!(ticks, 2, "no step lost");
        assert!(
            !ring.can_take_for_steps(TickIndex(10)),
            "nothing more to join"
        );
    }

    /// An image of a view holds one slot, with every step that waited for it: the others are free
    /// at once
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A9.28 and 31).
    #[test]
    fn an_image_of_a_view_holds_one_slot() {
        let mut ring = ring_of(3, SKIPPING);
        for first in 0..2 {
            publish_lot(&mut ring, first, 1);
            assert_eq!(image(&mut ring, 0), vec![first]);
        }
        let Some(_writing) = ring.take_for_steps(TickIndex(2)) else {
            panic!("the reserve");
        };
        assert_eq!(ring.free_slots(), 0);
        let mut taken = Vec::new();
        ring.take_for_image(1, false, |slot| {
            taken.push((slot.first(), slot.ticks()));
            Ok(())
        });
        assert_eq!(taken, vec![(TickIndex(0), 2)]);
        assert_eq!(ring.free_slots(), 1, "the other one");
    }

    /// A slot an image could not leave with waits again first for its stage, and counts again
    /// when that stage never skips.
    #[test]
    fn a_slot_given_back_unread_waits_first_again() {
        let mut ring = ring_of(3, ONE);
        publish_lot(&mut ring, 0, 2);
        publish_lot(&mut ring, 2, 1);
        let mut taken = Vec::new();
        ring.take_for_image(0, false, |slot| {
            taken.push(slot);
            Ok(())
        });
        assert_eq!(ring.pending_ticks(), 0);
        for slot in taken.drain(..).rev() {
            ring.give_back_unread(slot, 0);
        }
        assert_eq!(ring.pending_ticks(), 3);
        assert_eq!(image(&mut ring, 0), vec![0, 2], "in their order");
        assert_eq!(ring.pending_ticks(), 0);
    }

    /// A stage added in front (a new master, or one that must show every step): the slots
    /// waiting follow the new order, and count by their new rank (`002-architecture-conducteur-et-lots.md` A9.29).
    #[test]
    fn a_new_order_moves_the_slots_waiting() {
        let mut ring = ring_of(3, SKIPPING);
        publish_lot(&mut ring, 0, 1);
        assert_eq!(image(&mut ring, 0), vec![0]);
        publish_lot(&mut ring, 1, 2);
        assert_eq!(ring.pending_ticks(), 2, "the one waiting for the master");
        // A stage that must show every step comes second: the old second stage is third.
        ring.reorder(RingOrder::new(3, 2), &[0, 2]);
        assert_eq!(ring.order(), RingOrder::new(3, 2));
        assert!(ring.has_for(2) && !ring.has_for(1));
        assert_eq!(ring.pending_ticks(), 2);
        // Now the newer slot, read by the master, waits for a stage that never skips.
        assert_eq!(image(&mut ring, 0), vec![1]);
        assert_eq!(
            ring.pending_ticks(),
            2,
            "kept until the stage of every step takes it"
        );
        // A rank past the stages frees the slot.
        ring.reorder(RingOrder::new(1, 1), &[0, 5, 5]);
        assert_eq!(ring.waiting_slots(), 0);
        assert_eq!(ring.free_slots(), 3);
        assert_eq!(ring.pending_ticks(), 0);
    }

    /// While the free slots are lent to the lot of service that trims, the track still has
    /// them: an image of the master takes its newest slot, never leaving it behind to show a
    /// step late.
    #[test]
    fn an_image_takes_its_newest_slot_while_the_free_ones_are_lent() {
        let mut ring = ring_of(3, ONE);
        publish_lot(&mut ring, 0, 1);
        let mut lent = Vec::new();
        ring.lend_free(&mut lent, &mut PublishReserves::default());
        assert_eq!((ring.free_slots(), lent.len()), (0, 2));
        assert_eq!(image(&mut ring, 0), vec![0], "the newest slot is shown");
        ring.take_back_lent(&mut lent);
        assert_eq!(ring.free_slots(), 3);
        assert!(lent.is_empty());
    }

    /// An image of the master leaves its newest slot when it would leave the track nothing to
    /// write in: the next lot continues it, the next image takes it
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A9.30). With two slots of a view to join, it takes everything.
    #[test]
    fn an_image_of_the_master_spares_the_last_slot() {
        let mut ring = ring_of(2, ONE);
        // Two slots published for the master, steps that do not follow: nothing free.
        publish_lot(&mut ring, 0, 1);
        publish_lot(&mut ring, 5, 1);
        assert_eq!(ring.free_slots(), 0);
        let mut taken = Vec::new();
        ring.take_for_image(0, false, |slot| {
            taken.push(slot);
            Ok(())
        });
        assert_eq!(
            taken.iter().map(|slot| slot.first().0).collect::<Vec<_>>(),
            vec![0],
            "the newest stays behind"
        );
        let Some(continued) = ring.take_for_steps(TickIndex(6)) else {
            panic!("the newest slot, continued");
        };
        assert_eq!((continued.first(), continued.ticks()), (TickIndex(5), 1));
        // Two slots of a view to join: the master takes everything.
        let mut ring = ring_of(4, SKIPPING);
        for first in [0, 1] {
            publish_lot(&mut ring, first, 1);
            assert_eq!(image(&mut ring, 0), vec![first]);
        }
        publish_lot(&mut ring, 5, 1);
        publish_lot(&mut ring, 9, 1);
        assert_eq!(ring.free_slots(), 0);
        assert_eq!(image(&mut ring, 0), vec![5, 9]);
        assert!(ring.can_take_for_steps(TickIndex(10)));
    }

    /// The phase master, then two stages that may skip.
    const TWO_SKIPPING: RingOrder = RingOrder::new(3, 1);

    /// A lot of one step from `first` published in `ring`, published completely when
    /// `complete` (« never » after, through the version `first + 1`), partly otherwise.
    fn publish_marked(ring: &mut FrameRing, first: u64, complete: bool) {
        let Some(mut slot) = ring.take_for_steps(TickIndex(first)) else {
            panic!("a slot for steps");
        };
        let after = if complete {
            PublishCursor::NEVER
        } else {
            PublishCursor::at(t3dd_ecs::change::WorldVersion(first))
        };
        let through = PublishCursor::at(t3dd_ecs::change::WorldVersion(first + 1));
        slot.publication_mut().note_published(after, through);
        slot.publication_mut().note_placements(after);
        assert!(slot.close_tick(SimClock::default()).is_ok());
        ring.publish(slot, &[]);
    }

    /// The slots waiting, by first step, with the rank of the stage each waits for.
    fn waiting_stages(ring: &FrameRing) -> Vec<(u64, u16)> {
        ring.waiting
            .iter()
            .map(|waiting| (waiting.slot.first().0, waiting.stage))
            .collect()
    }

    /// A lot of one step from `first` published in `ring` after the version `after`.
    fn publish_after(ring: &mut FrameRing, first: u64, after: u64) {
        let Some(mut slot) = ring.take_for_steps(TickIndex(first)) else {
            panic!("a slot for steps");
        };
        let version = |version| PublishCursor::at(t3dd_ecs::change::WorldVersion(version));
        let publication = slot.publication_mut();
        publication.note_published(version(after), version(first + 1));
        publication.note_placements(version(after));
        assert!(slot.close_tick(SimClock::default()).is_ok());
        ring.publish(slot, &[]);
    }

    /// The only view of a track, the phase master when it may skip steps.
    const VIEW: RingOrder = RingOrder::new(1, 0);

    /// The steps a late view keeps, with the cursor each was published after and whether the
    /// steps before it left.
    fn kept_steps(ring: &FrameRing) -> Vec<(Option<u64>, bool)> {
        let steps = ring.waiting.iter().flat_map(|waiting| &waiting.slot.steps);
        steps
            .map(|step| {
                let version = |version: &u64| {
                    let at = PublishCursor::at(t3dd_ecs::change::WorldVersion(*version));
                    step.after == Some(at)
                };
                ((0..100).find(version), step.after_gap)
            })
            .collect()
    }

    /// A late view keeps the last two steps, whatever its delay: the placements of those a later
    /// step says all of leave, each counted skipped once; the first step kept says what came
    /// before it left.
    #[test]
    fn a_late_view_keeps_two_steps() {
        let mut ring = ring_of(3, VIEW);
        let (mut skipped, mut most) = (0, 0);
        for first in 0..40 {
            // What a lot launched while the view is late publishes after (`late_since`).
            let since = ring.late_since(|rank| assert_eq!(rank, 0));
            let after = (0..=first).find(|&version| {
                since == Some(PublishCursor::at(t3dd_ecs::change::WorldVersion(version)))
            });
            publish_after(&mut ring, first, after.unwrap_or(first));
            ring.take_folded(|rank, steps| {
                assert_eq!(rank, 0);
                skipped += steps;
            });
            most = most.max(kept_steps(&ring).len());
        }
        assert!(most <= STATES_KEPT + 1, "{most} steps kept");
        assert_eq!(kept_steps(&ring), vec![(Some(0), true), (Some(0), false)]);
        assert_eq!(skipped, 38);
        assert_eq!(ring.pending_ticks(), 0, "it holds no step back");
        assert_eq!(image(&mut ring, 0), vec![0]);
        assert_eq!(ring.late_since(|_| {}), None);
    }

    /// The records `records` of the display sets published at the step `tick` after the version
    /// `after`, in `ring`.
    fn publish_records(ring: &mut FrameRing, tick: u64, after: u64, records: &[TransformRecord]) {
        let Ok(account) = t3dd_alloc::declare_account("test.frame.ring_records") else {
            panic!("an account");
        };
        let Some(mut slot) = ring.take_for_steps(TickIndex(tick)) else {
            panic!("a slot for steps");
        };
        let mut case = FrameBuffer::new(account, records.len());
        for &record in records {
            case.push(record);
        }
        let version = |version| PublishCursor::at(t3dd_ecs::change::WorldVersion(version));
        let publication = slot.publication_mut();
        publication.sets_mut().exchange(&mut case);
        publication.note_published(version(after), version(tick + 1));
        publication.note_placements(version(after));
        let instant = |tick| crate::clock::SimInstant(tick * 100);
        let clock = SimClock {
            tick: TickIndex(tick),
            start: instant(tick),
            end: instant(tick + 1),
        };
        assert!(slot.close_tick(clock).is_ok());
        ring.publish(slot, &[]);
    }

    /// An entity that moved early in a delay, then rested, is shown at rest: it never slides from
    /// where the late view last saw it (`FrameSlot::after_gap`). One that moved at the last step
    /// slides into it.
    #[test]
    fn an_entity_at_rest_never_slides_after_a_delay() {
        use crate::interp::{CpuInterpolation, DisplayInstant, InterpolationMode};
        use crate::publish::flags;
        use t3dd_math::{Quat, Vec3, WorldPosition};

        let Ok(account) = t3dd_alloc::declare_account("test.frame.ring_slide") else {
            panic!("an account");
        };
        let record = |instance: u32, extra: u32, x: u32| {
            let position = WorldPosition::from_array([f64::from(x), 0.0, 0.0]);
            let set = flags::CPU_MEMBER | extra;
            TransformRecord::new(instance, set, position, Quat::IDENTITY, Vec3::ONE)
        };
        let mut ring = ring_of(4, VIEW);
        let mut interpolation = CpuInterpolation::new(TrackId::MAIN, account, 2, 16);
        let mut show = |ring: &mut FrameRing, at: u64| -> Vec<f64> {
            let mut taken = Vec::new();
            ring.take_for_image(0, false, |slot| {
                taken.push(slot);
                Ok(())
            });
            for slot in taken {
                interpolation.apply(&slot);
                ring.read_by(slot, 0, &[]);
            }
            let instant = DisplayInstant {
                tau: crate::clock::SimInstant(at),
                fraction: 0.0,
            };
            let mut out = FrameBuffer::new(account, 2);
            interpolation.sample(instant, InterpolationMode::Interpolate, &mut out);
            out.iter()
                .map(|shown| shown.position.to_array()[0])
                .collect()
        };
        let enter = [record(0, flags::CPU_IN, 0), record(1, flags::CPU_IN, 0)];
        publish_records(&mut ring, 0, 0, &enter);
        assert_eq!(show(&mut ring, 100), vec![0.0, 0.0]);
        // Late: the first moves at the step 1 and rests; the second moves at each step.
        publish_records(&mut ring, 1, 1, &[record(0, 0, 8), record(1, 0, 1)]);
        publish_records(&mut ring, 2, 2, &[record(1, 0, 2)]);
        for (step, x) in (3..6).zip(3..) {
            publish_records(&mut ring, step, 1, &[record(0, 0, 8), record(1, 0, x)]);
        }
        // Half of the step 4, the first kept, then half of the step 5.
        assert_eq!(show(&mut ring, 450), vec![8.0, 4.0]);
        assert_eq!(show(&mut ring, 550), vec![8.0, 4.5]);
    }

    /// A step published again for a late view, still away as that view reads, never brings the next
    /// ones back before what the view holds: each would say again all that the one before said.
    #[test]
    fn a_late_view_never_goes_back_before_what_it_holds() {
        let mut ring = ring_of(4, VIEW);
        for first in 0..8 {
            publish_after(&mut ring, first, 0);
        }
        assert_eq!(image(&mut ring, 0).len(), 1);
        // Two steps of lots launched while it was late.
        publish_after(&mut ring, 8, 0);
        publish_after(&mut ring, 9, 0);
        let held = PublishCursor::at(t3dd_ecs::change::WorldVersion(8));
        assert_eq!(ring.late_since(|_| {}), Some(held));
        // The next ones start from there, and say all those two said that the view misses.
        publish_after(&mut ring, 10, 8);
        publish_after(&mut ring, 11, 8);
        assert_eq!(kept_steps(&ring), vec![(Some(8), true), (Some(8), false)]);
    }

    /// Nothing leaves before a later step says all it said: a step published after a newer version
    /// covers nothing.
    #[test]
    fn nothing_folds_before_it_is_said_again() {
        let mut ring = ring_of(3, VIEW);
        for first in 0..6 {
            publish_after(&mut ring, first, first);
        }
        let whole: Vec<_> = (0..6).map(|after| (Some(after), false)).collect();
        assert_eq!(kept_steps(&ring), whole);
        publish_after(&mut ring, 6, 2);
        assert_eq!(kept_steps(&ring).len(), 7, "the last step folds nothing");
        publish_after(&mut ring, 7, 7);
        assert_eq!(
            kept_steps(&ring),
            vec![
                (Some(0), false),
                (Some(1), false),
                (Some(2), true),
                (Some(7), false)
            ]
        );
    }

    /// A complete publication waiting for a view never leaves before another: what comes after it
    /// does not say it again
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A38.2 (g)).
    #[test]
    fn a_complete_step_is_never_folded() {
        let mut ring = ring_of(4, SKIPPING);
        publish_marked(&mut ring, 0, true);
        for first in [1, 2, 3] {
            publish_after(&mut ring, first, 1);
        }
        for _ in 0..4 {
            image(&mut ring, 0);
        }
        let mut taken = Vec::new();
        ring.take_for_image(1, false, |slot| {
            taken.push(slot);
            Ok(())
        });
        let [slot] = taken.as_slice() else {
            panic!("one slot");
        };
        let complete = slot
            .steps
            .iter()
            .map(|step| step.after == Some(PublishCursor::NEVER));
        assert_eq!(complete.collect::<Vec<_>>(), vec![true, false, false]);
    }

    /// A passed stage lets its slots, and those that come next, go on to the next stage; drawn
    /// again, its slots wait for it again (`004-point-de-service-et-publication.md` A38.2 (i)).
    #[test]
    fn a_passed_stage_lets_its_slots_go_on() {
        let mut ring = ring_of(4, TWO_SKIPPING);
        publish_marked(&mut ring, 0, false);
        image(&mut ring, 0);
        assert_eq!(waiting_stages(&ring), vec![(0, 1)]);
        ring.pass_stage(1, &[]);
        assert_eq!(waiting_stages(&ring), vec![(0, 2)], "on to the next stage");
        publish_marked(&mut ring, 1, false);
        image(&mut ring, 0);
        assert_eq!(
            waiting_stages(&ring),
            vec![(0, 2), (1, 2)],
            "past the passed stage"
        );
        ring.unpass_stage(1);
        publish_marked(&mut ring, 2, false);
        image(&mut ring, 0);
        assert_eq!(waiting_stages(&ring), vec![(0, 2), (1, 2), (2, 1)]);
    }

    /// A hidden view lets every slot that waited for it go on, even when the slots it moves on are
    /// joined at the next view and those after them come down in the line (`gather`).
    #[test]
    fn a_passed_stage_lets_every_slot_go_on_through_a_join() {
        let mut ring = ring_of(6, TWO_SKIPPING);
        // Two slots read by the first view wait for the second, two wait for the first.
        for first in [0, 1] {
            publish_marked(&mut ring, first, false);
            image(&mut ring, 0);
            image(&mut ring, 1);
        }
        for first in [2, 3] {
            publish_marked(&mut ring, first, false);
            image(&mut ring, 0);
        }
        assert_eq!(waiting_stages(&ring), vec![(0, 2), (1, 2), (2, 1), (3, 1)]);
        ring.pass_stage(1, &[]);
        assert!(!ring.has_for(1), "{:?}", waiting_stages(&ring));
        assert_eq!(waiting_stages(&ring), vec![(0, 2)]);
    }

    /// A slot that passes a passed stage gives its copies of the settings of the render to the
    /// next slot that waits for that stage again: a setting changed while the view was hidden is
    /// held at its return
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A38.2 (i)).
    #[test]
    fn a_passed_stage_keeps_the_settings_its_slots_held() {
        let mut ring = ring_of(4, TWO_SKIPPING);
        ring.pass_stage(1, &[]);
        publish_with_settings(&mut ring, 0, 5);
        image(&mut ring, 0);
        assert_eq!(waiting_stages(&ring), vec![(0, 2)], "past the passed stage");
        ring.unpass_stage(1);
        publish_marked(&mut ring, 1, false);
        image(&mut ring, 0);
        assert_holds_the_copy(&ring, 1);
    }

    /// A stage is never passed while an image of it is out: a slot moved on would pass the older
    /// one that image holds, and the next stage would read the steps out of order
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A38.2 (i)).
    #[test]
    fn a_stage_with_an_image_out_is_not_passed() {
        let mut ring = ring_of(4, TWO_SKIPPING);
        publish_marked(&mut ring, 0, false);
        image(&mut ring, 0);
        let mut out = Vec::new();
        ring.take_for_image(1, false, |slot| {
            out.push(slot);
            Ok(())
        });
        ring.pass_stage(1, &[]);
        publish_marked(&mut ring, 1, false);
        image(&mut ring, 0);
        assert_eq!(
            waiting_stages(&ring),
            vec![(1, 1)],
            "the newer slot waits for the stage, behind the older one out"
        );
        for slot in out.drain(..) {
            ring.read_by(slot, 1, &[]);
        }
        assert_eq!(
            image(&mut ring, 2),
            vec![0],
            "the next stage reads the older first"
        );
    }

    /// A slot of `ring` for the steps from `first`, with a copy of the settings of the render at
    /// `version`, published.
    fn publish_with_settings(ring: &mut FrameRing, first: u64, version: u64) {
        let Some(mut slot) = ring.take_for_steps(TickIndex(first)) else {
            panic!("a slot for steps");
        };
        let budgets = crate::settings::FrameFamilyBudgets::default();
        slot.publication_mut().settings_mut().advance_for_tests(
            0,
            t3dd_ecs::change::WorldVersion(version),
            &budgets,
        );
        assert!(slot.close_tick(SimClock::default()).is_ok());
        ring.publish(slot, &[]);
    }

    /// A slot of `ring` waits for the stage of rank `stage` with the copy of the settings the
    /// slots that passed it held.
    fn assert_holds_the_copy(ring: &FrameRing, stage: u16) {
        let Some(back) = ring.waiting.iter().find(|waiting| waiting.stage == stage) else {
            panic!("a slot for the stage");
        };
        assert!(
            back.slot.publication.settings().advanced(0).is_some(),
            "the copy the passed slot held"
        );
    }

    /// An image of `stage`, its slots taken into `out`, room made beforehand: nothing allocated.
    fn image_into(ring: &mut FrameRing, stage: u16, out: &mut Vec<FrameSlot>) {
        ring.take_for_image(stage, false, |slot| {
            out.push(slot);
            Ok(())
        });
        for slot in out.drain(..) {
            ring.read_by(slot, stage, &[]);
        }
    }

    /// The stages ordered again, a stage placed before a passed one taken out: the copies of the
    /// settings the passed stage holds follow it to its new rank
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A38.2 (i)).
    #[test]
    fn a_passed_stage_keeps_its_settings_when_a_stage_before_it_goes() {
        let mut ring = ring_of(4, RingOrder::new(3, 1));
        ring.pass_stage(2, &[]);
        publish_with_settings(&mut ring, 0, 5);
        image(&mut ring, 0);
        image(&mut ring, 1);
        assert_eq!(ring.waiting_slots(), 0, "past the passed stage, free");
        // The stage of rank 1 goes: the passed one is now of rank 1.
        ring.reorder(RingOrder::new(2, 1), &[0, u16::MAX, 1]);
        publish_marked(&mut ring, 1, false);
        image(&mut ring, 0);
        assert_holds_the_copy(&ring, 1);
    }

    /// A ring replaced (`frame.pipeline.max_pending_ticks` raised): the stages passed stay passed,
    /// and the copies of the settings they hold go to the new ring
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A38.2 (i)).
    #[test]
    fn a_ring_replaced_keeps_its_passed_stages_and_their_settings() {
        let mut before = ring_of(4, TWO_SKIPPING);
        before.pass_stage(1, &[]);
        publish_with_settings(&mut before, 0, 5);
        image(&mut before, 0);
        image(&mut before, 2);
        let mut ring = ring_of(4, TWO_SKIPPING);
        ring.take_settings_from(&mut before);
        publish_marked(&mut ring, 1, false);
        image(&mut ring, 0);
        assert_eq!(
            waiting_stages(&ring),
            vec![(1, 2)],
            "still past the passed stage"
        );
        ring.unpass_stage(1);
        publish_marked(&mut ring, 2, false);
        image(&mut ring, 0);
        assert_holds_the_copy(&ring, 1);
    }

    /// A passed stage, a setting of the render changed at every step, the stage taken again now
    /// and then by a slot with no copy of its own, which the copy kept is written into: once
    /// each box is made, nothing is allocated.
    #[test]
    fn passing_with_settings_allocates_nothing() {
        let mut ring = ring_of(4, TWO_SKIPPING);
        let mut out = Vec::with_capacity(6);
        let round = |ring: &mut FrameRing, first: u64, out: &mut Vec<FrameSlot>| {
            ring.pass_stage(1, &[]);
            publish_with_settings(ring, first, first + 1);
            image_into(ring, 0, out);
            image_into(ring, 2, out);
            ring.unpass_stage(1);
            publish_marked(ring, first + 1, false);
            image_into(ring, 0, out);
            assert_holds_the_copy(ring, 1);
            image_into(ring, 1, out);
            image_into(ring, 2, out);
            // A slot with a copy of its own, the stage taken again.
            publish_with_settings(ring, first + 2, first + 3);
            image_into(ring, 0, out);
            image_into(ring, 1, out);
            image_into(ring, 2, out);
        };
        // Each slot of the ring has its box once.
        let warm = 4;
        for at in 0..warm {
            round(&mut ring, at * 3, &mut out);
        }
        let counted = t3dd_base::test_support::allocations_of!(|| {
            for at in warm..warm + 20 {
                round(&mut ring, at * 3, &mut out);
            }
        });
        assert_eq!(counted, 0, "passing with settings allocates nothing");
        assert_eq!(ring.waiting_slots(), 0);
        // The ring replaced by a larger one, off the frame: the new one takes the boxes, makes
        // those of its slots more, and allocates nothing on rounds through all its slots.
        let mut replaced = ring_of(6, TWO_SKIPPING);
        replaced.take_settings_from(&mut ring);
        let after = warm + 20;
        let counted = t3dd_base::test_support::allocations_of!(|| {
            for at in after..after + 20 {
                // Five slots at once, then a round: every slot of the ring goes through.
                let first = at * 8;
                for step in 0..5 {
                    publish_with_settings(&mut replaced, first + step, first + step + 1);
                }
                for stage in 0..3 {
                    image_into(&mut replaced, stage, &mut out);
                }
                round(&mut replaced, first + 5, &mut out);
            }
        });
        assert_eq!(counted, 0, "a ring replaced allocates nothing");
    }

    /// A lot of `ticks` steps from `first` published in `ring`, each step writing a value in a
    /// channel, so that no fold takes a step out of its slot.
    fn publish_written(ring: &mut FrameRing, first: u64, ticks: u32) {
        let Some(mut slot) = ring.take_for_steps(TickIndex(first)) else {
            panic!("a slot for steps");
        };
        let channel = crate::test_support::test_channel("test.frame.ring_joins");
        for _ in 0..ticks {
            if let Some(lane) = slot.publication_mut().channels_mut().lane_mut(channel) {
                lane.push(1);
            }
            assert!(slot.close_tick(SimClock::default()).is_ok());
        }
        ring.publish(slot, &[]);
    }

    /// The vectors a join took from the room of the track go back to it once their slot starts
    /// again, emptied: the next delay finds them, whatever slot it falls in.
    #[test]
    fn a_slot_started_again_gives_its_join_room_back() {
        let mut ring = ring_of(4, SKIPPING);
        publish_written(&mut ring, 0, 10);
        assert_eq!(image(&mut ring, 0), [0], "the oldest waits for the view");
        publish_written(&mut ring, 10, 10);
        ring.ready_joins(TickIndex(20), &mut PublishReserves::default());
        assert_eq!(image(&mut ring, 0), [10]);
        assert_eq!(
            waiting_firsts(&ring),
            [0],
            "the two slots of the view joined"
        );
        assert_eq!(image(&mut ring, 1), [0], "the view reads them at last");
        let Some(slot) = ring.take_for_steps(TickIndex(20)) else {
            panic!("a slot for steps");
        };
        let largest = ring.room.steps.iter().map(Vec::capacity).max();
        assert!(
            largest >= Some(20),
            "the index of the join back in the room: {largest:?}"
        );
        assert!(
            slot.steps.capacity() <= slot.capacity,
            "the slot keeps its own index: {}",
            slot.steps.capacity()
        );
    }

    /// The launch of a lot makes the room of the marks of the keys that take channels alone, of
    /// every step that may be joined to the slot (request 83).
    #[test]
    fn the_launch_of_a_lot_makes_the_room_of_the_marks_of_a_join() {
        let mut ring = ring_of(4, SKIPPING);
        publish_written(&mut ring, 0, 10);
        assert_eq!(image(&mut ring, 0), [0]);
        let Some(waiting) = ring.waiting.front_mut() else {
            panic!("the oldest waits for the view");
        };
        waiting.slot.ready_marks(1);
        ring.ready_joins(TickIndex(40), &mut PublishReserves::default());
        let Some(waiting) = ring.waiting.front_mut() else {
            panic!("it waits still");
        };
        let channels = waiting.slot.publication_mut().channels_mut();
        let allocated = t3dd_base::test_support::allocations_of!(|| channels.ready_marks(1, 40));
        assert_eq!(allocated, 0, "made at the launch");
    }

    /// Two views late at once, each with the slot it joins its steps to: the launch of a lot makes
    /// the room of both joins, never one for the two.
    #[test]
    fn every_late_view_gets_the_room_of_its_join() {
        let mut ring = ring_of(5, RingOrder::new(3, 1));
        publish_written(&mut ring, 0, 10);
        assert_eq!(image(&mut ring, 0), [0]);
        assert_eq!(
            image(&mut ring, 1),
            [0],
            "the oldest waits for the last view"
        );
        publish_written(&mut ring, 10, 10);
        assert_eq!(
            image(&mut ring, 0),
            [10],
            "the newest waits for the first view"
        );
        ring.ready_joins(TickIndex(30), &mut PublishReserves::default());
        let held = ring
            .room
            .steps
            .iter()
            .filter(|index| index.capacity() >= 20)
            .count();
        assert_eq!(held, 2, "an index for each join");
    }

    /// The room of the joins lent to the lot of service that trims gives back what it holds past
    /// the share kept: everything at 0, nothing at the whole share, its vectors waiting in the
    /// list of what the lot frees. The vectors the last launch set apart stay while the slot they
    /// were set apart for waits: while the room is lent, the slots of the view join in them.
    #[test]
    fn the_trim_gives_the_join_room_back() {
        for (keep, kept) in [(t3dd_base::PERMILLE_U32, 1), (0, 0)] {
            let mut ring = ring_of(4, SKIPPING);
            for _ in 0..2 {
                ring.room.steps.push(Vec::with_capacity(64));
            }
            publish_written(&mut ring, 0, 10);
            assert_eq!(image(&mut ring, 0), [0]);
            publish_written(&mut ring, 10, 10);
            // The launch sets one vector apart for the join under way.
            ring.ready_joins(TickIndex(20), &mut PublishReserves::default());
            let mut lent = JoinRoom::default();
            ring.lend_room(&mut lent);
            assert_eq!(
                lent.steps.len(),
                1,
                "lent past what the joins under way hold"
            );
            // While the room is out, the slots of the view join in the vector kept.
            assert_eq!(image(&mut ring, 0), [10]);
            assert_eq!(waiting_firsts(&ring), [0], "joined while the room is lent");
            let mut gone = GoneLanes::default();
            let given = lent.trim(keep, &mut gone);
            ring.take_back_room(&mut lent);
            assert_eq!(
                ring.room.steps.len(),
                1 + kept,
                "kept at {keep} thousandths"
            );
            assert_eq!(given > 0, kept == 0, "{given} bytes given back");
            assert_eq!(
                gone.is_empty(),
                kept > 0,
                "the vectors given up wait to be freed"
            );
        }
    }

    /// The slot a launch set room apart for, out in an image of a stage before the late view when
    /// the lot of service that trims leaves: the room set apart stays, and the join at the return
    /// of the next image grows nothing.
    #[test]
    fn the_room_set_apart_stays_while_its_slot_is_out() {
        let mut ring = ring_of(4, SKIPPING);
        publish_written(&mut ring, 0, 10);
        ring.ready_joins(TickIndex(20), &mut PublishReserves::default());
        let mut out = Vec::new();
        ring.take_for_image(0, false, |slot| {
            out.push(slot);
            Ok(())
        });
        assert_eq!(out.len(), 1, "the slot set apart for is out");
        let set_apart = |ring: &FrameRing| ring.room.steps.iter().any(|room| room.capacity() >= 20);
        let mut lent = JoinRoom::default();
        ring.lend_room(&mut lent);
        assert!(
            set_apart(&ring),
            "the room set apart stays while its slot is out"
        );
        ring.take_back_room(&mut lent);
        for slot in out.drain(..) {
            ring.read_by(slot, 0, &[]);
        }
        ring.lend_room(&mut lent);
        assert!(set_apart(&ring), "and once it waits for the late view");
        publish_written(&mut ring, 10, 10);
        assert_eq!(image(&mut ring, 0), [10]);
        assert_eq!(waiting_firsts(&ring), [0], "joined while the room is lent");
        assert!(
            ring.waiting
                .iter()
                .all(|waiting| waiting.slot.steps.capacity() == 32),
            "the join took the vector set apart, grew none"
        );
        ring.take_back_room(&mut lent);
    }

    /// The slot a launch set room apart for, joined into an older one before its own join: the
    /// older takes its round, and the room set apart stays while the lot of service trims.
    #[test]
    fn a_slot_joined_gives_its_round_to_the_older() {
        let mut ring = ring_of(4, SKIPPING);
        for first in 0..2 {
            publish_written(&mut ring, first, 1);
            assert_eq!(image(&mut ring, 0), [first]);
        }
        assert_eq!(waiting_firsts(&ring), [0, 1], "two steps wait: not joined");
        ring.ready_joins(TickIndex(30), &mut PublishReserves::default());
        publish_written(&mut ring, 2, 1);
        assert_eq!(image(&mut ring, 0), [2]);
        assert_eq!(
            waiting_firsts(&ring),
            [0],
            "the three slots joined into the oldest"
        );
        let mut lent = JoinRoom::default();
        ring.lend_room(&mut lent);
        assert!(
            ring.room.steps.iter().any(|room| room.capacity() >= 29),
            "the room set apart stays for the next joins into the oldest"
        );
        ring.take_back_room(&mut lent);
    }

    /// `ticks` steps closed in `slot`, each a complete publication: a step no fold takes out of
    /// its slot, as one that writes a channel, with nothing else to join.
    fn close_complete(slot: &mut FrameSlot, ticks: u32) {
        for _ in 0..ticks {
            slot.publication_mut().mark_complete();
            assert!(slot.close_tick(SimClock::default()).is_ok());
        }
    }

    /// Two slots of one step wait for the view, under the two states it slides between: not
    /// joined. The launch of the lot that ends at step `end` makes the room of the join that comes
    /// at the return of the next image of the first stage: every step to `end` joins the oldest,
    /// one more than the newest and the steps after it. Counted from the newest, the index set
    /// apart, rounded to a power of two, would be one short of it, and the join would grow it.
    #[test]
    fn the_join_room_counts_from_the_oldest_slot_that_waits() {
        let mut ring = ring_of(6, SKIPPING);
        let mut out = Vec::with_capacity(ring.slots());
        for first in 0..2 {
            let Some(mut slot) = ring.take_for_steps(TickIndex(first)) else {
                panic!("a slot for steps");
            };
            close_complete(&mut slot, 1);
            ring.publish(slot, &[]);
            image_into(&mut ring, 0, &mut out);
        }
        assert_eq!(waiting_firsts(&ring), [0, 1], "two steps wait: not joined");
        // A slot of 16 steps from step 2, then the lot from step 18 to 33. From the newest, 1 step
        // and 31 after it: 32, a power of two; the oldest joins 33.
        let (middle, end) = (18, 33);
        let Some(mut slot) = ring.take_for_steps(TickIndex(2)) else {
            panic!("a slot for steps");
        };
        close_complete(&mut slot, 16);
        ring.publish(slot, &[]);
        let Some(mut last) = ring.take_for_steps(TickIndex(middle)) else {
            panic!("a slot for steps");
        };
        assert!(ring.joins_ahead(TickIndex(end)), "the lot may need a join");
        ring.ready_joins(TickIndex(end), &mut PublishReserves::default());
        close_complete(&mut last, 15);
        ring.publish(last, &[]);
        let counted = t3dd_base::test_support::allocations_of!(|| {
            image_into(&mut ring, 0, &mut out);
        });
        assert_eq!(
            waiting_firsts(&ring),
            [0],
            "every slot joined into the oldest"
        );
        assert_eq!(
            ring.waiting
                .iter()
                .map(|waiting| waiting.slot.steps.len())
                .sum::<usize>(),
            33,
            "no step folded"
        );
        assert_eq!(counted, 0, "the join at the return of the image allocated");
    }

    /// Slots lent to a consumer the oldest was not lent to wait for the view: they join it all the
    /// same
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A38.14 (c)), and so do the steps to come. The oldest already holds, from the
    /// room, an index for every step to the end of the lot: the join at the return of the image
    /// grows nothing.
    #[test]
    fn slots_lent_to_another_consumer_join_the_oldest() {
        let mut ring = ring_of(6, SKIPPING);
        // The index a delay before left in the room: the oldest takes it at its join.
        ring.room.steps.push(Vec::with_capacity(128));
        let mut out = Vec::with_capacity(ring.slots());
        let lent = crate::publish::Taking {
            key: 7,
            placements: true,
            channels: crate::publish::ChannelRanks::new(),
        };
        // `ticks` steps from `first`, lent to `lent` or not, published and read by the first stage.
        let publish = |ring: &mut FrameRing, first: u64, ticks: u32, end: Option<u64>| {
            let Some(mut slot) = ring.take_for_steps(TickIndex(first)) else {
                panic!("a slot for steps");
            };
            if first > 16 {
                slot.mark_lent(&lent);
            }
            if let Some(end) = end {
                assert!(ring.joins_ahead(TickIndex(end)), "the lot may need a join");
                ring.ready_joins(TickIndex(end), &mut PublishReserves::default());
            }
            close_complete(&mut slot, ticks);
            ring.publish(slot, &[]);
        };
        publish(&mut ring, 0, 16, None);
        image_into(&mut ring, 0, &mut out);
        publish(&mut ring, 16, 1, Some(17));
        image_into(&mut ring, 0, &mut out);
        assert_eq!(waiting_firsts(&ring), [0], "the first run joined");
        publish(&mut ring, 17, 1, None);
        image_into(&mut ring, 0, &mut out);
        assert_eq!(
            waiting_firsts(&ring),
            [0],
            "a slot lent to another consumer joins"
        );
        publish(&mut ring, 18, 16, Some(34));
        let counted = t3dd_base::test_support::allocations_of!(|| {
            image_into(&mut ring, 0, &mut out);
        });
        assert_eq!(waiting_firsts(&ring), [0], "the lot joined the oldest");
        assert_eq!(counted, 0, "the join at the return of the image allocated");
    }

    /// A ring where a launch set room apart to join a late view, and the view then read the slot
    /// joined: that slot is free again, and no slot the room was set apart for still waits.
    fn ring_with_a_free_joined_slot() -> FrameRing {
        let mut ring = ring_of(4, SKIPPING);
        publish_written(&mut ring, 0, 10);
        assert_eq!(image(&mut ring, 0), [0]);
        publish_written(&mut ring, 10, 10);
        ring.ready_joins(TickIndex(20), &mut PublishReserves::default());
        assert_eq!(image(&mut ring, 0), [10]);
        assert_eq!(
            image(&mut ring, 1),
            [0],
            "the view read the slot joined: it is free"
        );
        ring
    }

    /// A free slot a long delay was joined into keeps a large index; the trim of the lot of
    /// service at 0 takes it to the room of the joins, the slot back to its own, and gives it all
    /// back, though the room kept for the joins under way held nothing to trade with.
    #[test]
    fn a_trim_at_nothing_reaches_the_join_room_of_the_free_slots() {
        let mut ring = ring_with_a_free_joined_slot();
        let mut reserves = PublishReserves::default();
        let mut slots = Vec::new();
        ring.lend_free(&mut slots, &mut reserves);
        let mut lent = JoinRoom::default();
        ring.lend_room(&mut lent);
        let mut gone = GoneLanes::default();
        for slot in &mut slots {
            slot.trim_measured(0, reserves.reserved(), &mut gone);
        }
        for slot in &mut slots {
            slot.give_room_to(&mut lent, true);
        }
        assert!(
            lent.trim(0, &mut gone) > 0,
            "the room of the join given back"
        );
        ring.take_back_room(&mut lent);
        ring.take_back_lent(&mut slots);
        let largest = ring.free.iter().map(|slot| slot.steps.capacity()).max();
        assert!(
            largest <= Some(ring.capacity),
            "no free slot keeps the index of the join: {largest:?}"
        );
    }

    /// Two whole trims of the lot of service at the same share below the whole: the first gives
    /// the room of the joins back, the second finds nothing more to give.
    #[test]
    fn two_trims_at_the_same_share_give_the_room_back_once() {
        let mut ring = ring_of(4, SKIPPING);
        for _ in 0..8 {
            ring.room.steps.push(Vec::with_capacity(4));
        }
        let half = t3dd_base::PERMILLE_U32 / 2;
        let mut lent = JoinRoom::default();
        let mut gone = GoneLanes::default();
        let mut trim = |ring: &mut FrameRing| {
            ring.lend_room(&mut lent);
            let given = lent.trim(half, &mut gone);
            ring.take_back_room(&mut lent);
            given
        };
        assert!(trim(&mut ring) > 0, "the first trim gives back");
        assert_eq!(
            trim(&mut ring),
            0,
            "the second, at the same share, nothing more"
        );
    }

    /// The index of a join left in a free slot: the trim at half a share lowers the room of the
    /// slots and of the joins together, never raises it.
    #[test]
    fn a_trim_at_half_lowers_the_join_room_of_the_free_slots() {
        let mut ring = ring_with_a_free_joined_slot();
        let room = |ring: &FrameRing| {
            let slots: usize = ring.free.iter().map(|slot| slot.steps.capacity()).sum();
            slots + ring.room.steps.iter().map(Vec::capacity).sum::<usize>()
        };
        let before = room(&ring);
        let half = t3dd_base::PERMILLE_U32 / 2;
        let mut reserves = PublishReserves::default();
        let mut slots = Vec::new();
        ring.lend_free(&mut slots, &mut reserves);
        let mut lent = JoinRoom::default();
        ring.lend_room(&mut lent);
        let mut gone = GoneLanes::default();
        for slot in &mut slots {
            slot.trim_measured(half, reserves.reserved(), &mut gone);
            slot.give_room_to(&mut lent, true);
        }
        lent.trim(half, &mut gone);
        ring.take_back_room(&mut lent);
        ring.take_back_lent(&mut slots);
        let after = room(&ring);
        assert!(
            after < before,
            "{before} elements of room before, {after} after"
        );
    }

    /// Once the view read the slot a launch set room apart for, no join is left: the lot of service
    /// that trims takes the whole room of the joins, and at 0 gives it all back.
    #[test]
    fn a_trim_once_the_joins_are_read_takes_the_whole_room() {
        let mut ring = ring_with_a_free_joined_slot();
        let mut lent = JoinRoom::default();
        ring.lend_room(&mut lent);
        assert!(
            ring.room.steps.is_empty(),
            "no join left: the whole room lent"
        );
        let mut gone = GoneLanes::default();
        assert!(lent.trim(0, &mut gone) > 0, "given back at 0");
        ring.take_back_room(&mut lent);
        assert!(ring.room.steps.is_empty(), "at 0, everything");
    }

    /// A slot that found nothing in the room of the joins to trade its room with tries again only
    /// once the room moved: a lot that takes it walks nothing else.
    #[test]
    fn a_slot_tries_its_room_again_once_the_room_moved() {
        let mut ring = ring_of(4, SKIPPING);
        let take = |ring: &mut FrameRing| {
            let Some(slot) = ring.take_for_steps(TickIndex(0)) else {
                panic!("a slot for steps");
            };
            slot
        };
        let mut slot = take(&mut ring);
        slot.steps.reserve_exact(4 * ring.capacity);
        let large = slot.steps.capacity();
        ring.free.push(slot);
        let slot = take(&mut ring);
        assert_eq!(slot.steps.capacity(), large, "nothing to trade with");
        ring.free.push(slot);
        // A vector comes in, the room not moved: no new try.
        ring.room.steps.push(Vec::with_capacity(ring.capacity));
        let slot = take(&mut ring);
        assert_eq!(slot.steps.capacity(), large, "no new try");
        ring.free.push(slot);
        ring.room.moved();
        let slot = take(&mut ring);
        assert_eq!(
            slot.steps.capacity(),
            ring.capacity,
            "a new try once the room moved"
        );
    }

    /// A slot that waits, its steps to the end of the lot within those of a slot: the launch of an
    /// ordinary lot asks no room of the joins.
    #[test]
    fn an_ordinary_lot_asks_no_join_room() {
        let mut ring = ring_of(4, SKIPPING);
        publish_written(&mut ring, 0, 2);
        assert_eq!(image(&mut ring, 0), [0], "it waits for the view");
        assert!(!ring.joins_ahead(TickIndex(4)), "a short wait asks nothing");
        assert!(
            ring.joins_ahead(TickIndex(40)),
            "a long one asks the room of its joins"
        );
    }

    /// An image of the stage of rank `stage`, its slots marked as taken by the consumer `key`, then
    /// held out in `out` until they are read back.
    fn image_taken_by(ring: &mut FrameRing, stage: u16, key: u32, out: &mut Vec<FrameSlot>) {
        let taking = crate::publish::Taking {
            key,
            placements: true,
            channels: crate::publish::ChannelRanks::new(),
        };
        ring.take_for_image(stage, false, |mut slot| {
            slot.mark_lent(&taking);
            out.push(slot);
            Ok(())
        });
    }

    /// The slots of the image `out` of the stage of rank `stage`, read by it.
    fn read_all(ring: &mut FrameRing, stage: u16, news: &[bool], out: &mut Vec<FrameSlot>) {
        for slot in out.drain(..) {
            ring.read_by(slot, stage, news);
        }
    }

    /// The steps that wait for a stage, and those `out` holds.
    fn steps_kept(ring: &FrameRing, out: &[FrameSlot]) -> u32 {
        let waiting: u32 = ring
            .waiting
            .iter()
            .map(|waiting| waiting.slot.ticks())
            .sum();
        waiting + out.iter().map(FrameSlot::ticks).sum::<u32>()
    }

    /// The consumers of B change while C, behind it, is late
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A38.14 (c)): the master draws on news, and the key of B changes at each of
    /// its images. The slots that wait for C join all the same, each step keeping the key that had
    /// it (request 61); B and C each hold an image out, and a slot of nothing waits for B. The lot
    /// finds a slot at once, and at every step after, and no step is lost.
    #[test]
    fn no_lot_lacks_a_slot_when_the_consumers_change_behind_a_late_view() {
        let mut ring = ring_of(6, RingOrder::new(3, 0));
        let news = [true, false, false];
        let (mut master, mut b, mut c) = (Vec::new(), Vec::new(), Vec::new());
        let publish = |ring: &mut FrameRing, first: u64, moved: bool| {
            let slot = one_step(ring, first, moved);
            ring.publish(slot, &news);
        };
        // C takes the first step and holds it; then three keys of B, one per step.
        for (first, key) in [(0, 1), (1, 1), (2, 2), (3, 3)] {
            publish(&mut ring, first, true);
            image_taken_by(&mut ring, 0, 0, &mut master);
            read_all(&mut ring, 0, &news, &mut master);
            image_taken_by(&mut ring, 1, key, &mut b);
            read_all(&mut ring, 1, &news, &mut b);
            if first == 0 {
                image_taken_by(&mut ring, 2, 0, &mut c);
            }
        }
        assert_eq!(c.len(), 1, "C holds the first step");
        // B takes the next step under the last key and holds it; a step of nothing follows.
        publish(&mut ring, 4, true);
        image_taken_by(&mut ring, 0, 0, &mut master);
        read_all(&mut ring, 0, &news, &mut master);
        image_taken_by(&mut ring, 1, 3, &mut b);
        publish(&mut ring, 5, false);
        assert_eq!(
            waiting_stages(&ring),
            [(1, 2), (5, 1)],
            "the steps of three keys wait for C in one slot"
        );
        let joined = ring.waiting.front().map(|waiting| {
            let steps = waiting.slot.step_index();
            steps
                .iter()
                .map(|step| step.placements_had_by)
                .collect::<Vec<_>>()
        });
        assert_eq!(
            joined,
            Some(vec![1, 2, 3]),
            "each step keeps the key that had it"
        );
        // B's image out, C still late: the lot finds a slot, and at every step after.
        assert!(ring.can_take_for_steps(TickIndex(6)), "a slot at once");
        read_all(&mut ring, 1, &news, &mut b);
        for first in 6..200 {
            assert!(
                ring.can_take_for_steps(TickIndex(first)),
                "a slot at step {first}"
            );
            publish(&mut ring, first, true);
            image_taken_by(&mut ring, 0, 0, &mut master);
            read_all(&mut ring, 0, &news, &mut master);
            image_taken_by(&mut ring, 1, 3, &mut b);
            read_all(&mut ring, 1, &news, &mut b);
        }
        // No step lost: every step waits for C, or C holds it, but the step of nothing, folded
        // since it tells C nothing.
        assert_eq!(steps_kept(&ring, &c), 199);
    }

    /// A view draws on news while the one behind it is late, and one step in two changes nothing:
    /// a slot of nothing passes the first view, unmarked, between slots its consumer took. Its
    /// placements hold nothing, and it joins them
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A38.14 (c)): no lot lacks a slot, and no step that changed something is lost.
    #[test]
    fn no_lot_lacks_a_slot_when_empty_steps_pass_a_view() {
        let mut ring = ring_of(6, RingOrder::new(3, 0));
        let news = [false, true, false];
        let (mut master, mut b, mut c) = (Vec::new(), Vec::new(), Vec::new());
        let steps = 200;
        for first in 0..steps {
            assert!(
                ring.can_take_for_steps(TickIndex(first)),
                "a slot at step {first}"
            );
            let slot = one_step(&mut ring, first, first % 2 == 0);
            ring.publish(slot, &news);
            image_taken_by(&mut ring, 0, 0, &mut master);
            read_all(&mut ring, 0, &news, &mut master);
            image_taken_by(&mut ring, 1, 1, &mut b);
            read_all(&mut ring, 1, &news, &mut b);
            ring.pass_unchanged(&news);
            if first == 0 {
                image_taken_by(&mut ring, 2, 0, &mut c);
            }
        }
        // Every step that changed something waits for C, or C holds it.
        let changed: u32 = (0..steps).map(|first| u32::from(first % 2 == 0)).sum();
        assert!(steps_kept(&ring, &c) >= changed);
    }

    /// A step that changed nothing, among the first steps a key had of a joined slot, is folded:
    /// its marks leave with it, by its placements and by its channel, the other steps keeping
    /// theirs (`SlotChannels::forget_step`,
    /// `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A38.14 (c)).
    #[test]
    fn a_step_folded_before_the_bound_lowers_what_the_key_had() {
        let channel = crate::test_support::test_channel("test.frame.ring_folded_bound");
        let mut channels = crate::publish::ChannelRanks::new();
        assert!(channels.push(channel).is_ok());
        let taking = crate::publish::Taking {
            key: 1,
            placements: true,
            channels,
        };
        let mut ring = ring_of(6, RingOrder::new(2, 0));
        let mut out = Vec::new();
        // The key takes the first two steps on the first view, the second empty; not the next two.
        for (first, moved, lent) in [
            (0, true, true),
            (1, false, true),
            (2, true, false),
            (3, true, false),
        ] {
            let Some(mut slot) = ring.take_for_steps(TickIndex(first)) else {
                panic!("a slot for steps");
            };
            if moved && let Some(lane) = slot.publication_mut().channels_mut().lane_mut(channel) {
                lane.push(1);
            }
            assert!(slot.close_tick(SimClock::default()).is_ok());
            ring.publish(slot, &[]);
            ring.take_for_image(0, false, |mut slot| {
                if lent {
                    slot.mark_lent(&taking);
                }
                out.push(slot);
                Ok(())
            });
            read_all(&mut ring, 0, &[], &mut out);
        }
        let Some(waiting) = ring.waiting.front() else {
            panic!("a slot waits for the second view");
        };
        assert_eq!(
            waiting.slot.ticks(),
            3,
            "the empty step folded: {:?}",
            waiting_stages(&ring)
        );
        let placements: Vec<_> = waiting
            .slot
            .step_index()
            .iter()
            .map(|step| step.placements_had_by)
            .collect();
        assert_eq!(placements, [1, 0, 0], "by its placements");
        let channels = waiting.slot.publication().channels();
        let had: Vec<_> = (0..3)
            .map(|step| channels.had_at(channel.rank().raw(), step, 1))
            .collect();
        assert_eq!(had, [true, false, false], "by its channel");
    }
}
