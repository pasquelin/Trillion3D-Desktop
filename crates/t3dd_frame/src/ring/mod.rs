//! The ring of frame slots, each owned by one stage at a time and handed from the step
//! lots to the output.
//!
//! Written by the lot frame-L2 (`docs/design/frame.md` §3.6).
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
//! stays in reserve (`frame.md` amendment 9, point 27). A lot of steps takes a free slot only
//! when more than one is free, or when no slot published and not yet taken can be continued;
//! otherwise it takes back the last slot published and not yet taken, and adds its steps to
//! it. So an image never takes every slot, and a long image never holds the steps.
//!
//! With several output stages, a published slot passes through them in the order of the ring
//! (`RingOrder`, amendment 9, point 29): the phase master first, then the stages that must
//! show every step, then the stages that may skip steps; each image takes what the stage
//! before has read. A stage that may skip never holds the track (point 28): a lot that finds
//! no slot free nor to continue takes back the oldest slot waiting for such a stage, which
//! skips its steps. A stage that never skips holds the track by two back-pressures, counted
//! apart (point 30): the count of steps published and not yet taken by every such stage,
//! which the track's clock keeps under `max_pending_ticks`, and the want of a slot when they
//! are all out. Without any stage, a slot is free again as soon as it is published.

use std::collections::VecDeque;

use t3dd_alloc::{FrameBuffer, MemoryAccount};
use t3dd_base::{TickIndex, TrackId};

use crate::clock::{RealAnchor, SimClock};
use crate::conductor::{count_out_of_range, wide};
use crate::publish::{
    FamilyShape, GoneLanes, KeptLanes, PublishCursor, PublishReserves, PublishedSteps, Reserved,
    SegmentEnds, SlotPublication, SlotSettings, TransformRecord, TrimShare,
};
use crate::settings::FramePipelineSettings;
use crate::track::FrameError;

/// Fixed (structure): the fewest slots of a ring, one in a lot of steps, one published for
/// the output. With fewer, every lot would wait for an image to give its slot back. The
/// lower bound of `frame.pipeline.slots` names it, in the type of that setting.
pub const MIN_RING_SLOTS: u16 = 2;

/// A step a slot holds, in its index: its clock, the real anchor of the lot that played it, and
/// where its segments end in the lanes. The one index of the steps of a slot (`frame.md`
/// §3.6).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SlotStep {
    /// The step and its instants.
    pub clock: SimClock,
    /// The real anchor of its lot, when the conductor gave one.
    pub real: Option<RealAnchor>,
    /// Where its segments end in the two families of lanes.
    pub ends: SegmentEnds,
    /// Whether it is a complete publication, which opens a run of publications.
    pub complete: bool,
    /// Whether it changed anything an image shows: a segment of its own in the lanes, a value
    /// in a channel, a set of settings of the render copied (`frame.md` amendment 22 point 10
    /// (b)). A step that changed nothing cannot change an image.
    pub changed: bool,
}

/// A slot of frame: the steps it holds, the index of their segments, and what they published.
#[derive(Debug)]
pub struct FrameSlot {
    track: TrackId,
    first: TickIndex,
    steps: Vec<SlotStep>,
    capacity: usize,
    /// Whether its steps are in the count of pending ones of its ring.
    counted: bool,
    /// The rank in its index of the last step that changed anything an image shows.
    last_changed: Option<usize>,
    /// The share of the need of its last lot its lanes keep, in thousandths, when a trim gave
    /// their room back since that lot (`release_capacity_keeping`); none until then.
    trimmed_at: Option<u32>,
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
            steps: Vec::with_capacity(capacity),
            capacity,
            counted: false,
            last_changed: None,
            trimmed_at: None,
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

    /// The steps it holds at most: its segment index, reserved once.
    #[inline]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Whether its index has no room for one more step: `close_tick` would refuse it.
    #[inline]
    pub(crate) fn is_full(&self) -> bool {
        self.steps.len() >= self.capacity
    }

    /// The step after the last it holds.
    #[inline]
    pub fn end(&self) -> TickIndex {
        TickIndex(self.first.0.saturating_add(u64::from(self.ticks())))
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
        self.steps.get(self.last_changed?)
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
    /// ready (`frame.md` amendment 71), with what it keeps of each family the reserve brings
    /// (`reserved`), for the trim of the reserve (`PublishReserves::trim`). A slot whose last lot
    /// closed a step, at its first trim since: what that lot needed is read before the slot
    /// starts again — the most lanes one step wrote, and the part `keep_permille` keeps of the
    /// most values node 10 noted in a case it exchanged —; the lanes of the channels, and of a
    /// family the reserve does not bring, give back their room above that part of their need;
    /// those of a family the reserve brings are left to it, never shrunk here first. Otherwise —
    /// a lot that closed no step (refused, or failed before its first step entered the index:
    /// its room stands for its need), or a second trim at a lower share — the trim of the slot
    /// is `release_capacity_keeping`'s for every family, and what the lanes of a family the
    /// reserve brings kept is what the reserve comes down to. A second trim at a share as high,
    /// or a slot without a step at the whole share, gives nothing and keeps nothing. The bytes
    /// given back, the buffers given up left in `gone`, and what each family the reserve brings keeps.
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
        self.restart_keeping(first, false);
    }

    /// The same slot, its steps to come due under `real`, the real anchor of the lot of steps
    /// that takes it: given by the conductor at the launch of each lot.
    #[inline]
    #[must_use]
    pub fn anchored(mut self, real: RealAnchor) -> Self {
        self.publication.set_real_anchor(real);
        self
    }

    /// `restart`, the copies of the settings of the render kept when `keep_settings`: a slot
    /// taken back from a stage that may skip, which still needs them.
    #[inline]
    fn restart_keeping(&mut self, first: TickIndex, keep_settings: bool) {
        self.first = first;
        self.steps.clear();
        self.last_changed = None;
        self.trimmed_at = None;
        self.publication.restart(keep_settings);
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
            self.last_changed = Some(self.steps.len());
        }
        self.steps.push(SlotStep {
            clock,
            real,
            ends: closed.ends,
            complete: closed.complete,
            changed: closed.changed,
        });
        Ok(())
    }
}

/// A step that a slot had no room for: refused rather than grown.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SegmentIndexFull;

/// The order of the output stages in the rings (`frame.md` amendment 9, point 29): the stages a
/// published slot passes through, and how many of the first never skip a step. The phase
/// master is the first, then the stages that must show every step, then those that may skip,
/// in the order they were added: the rank of a stage in the ring is not the rank it was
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

    /// Whether the stage of rank `rank` in the ring may skip steps: never the first.
    #[inline]
    pub const fn skips(self, rank: u16) -> bool {
        rank >= self.kept && rank >= 1 && rank < self.stages
    }

    /// Whether the steps of a slot that waits for the stage of rank `rank` are pending.
    #[inline]
    const fn counts(self, rank: u16) -> bool {
        rank < self.kept
    }
}

/// The backlogs a ring of `slots` slots ordered by `order` may hold at once, each as deep as a
/// slot holds steps (`max_pending_ticks`). Without a stage, one: a slot is free again as soon as it
/// is published. When every stage must show every step, two: the steps that wait for them, every
/// slot together, never pass one backlog (`FrameRing::pending_ticks`), and the last of them reads
/// one more. With a stage that may skip, whose slots wait uncounted, every slot may hold one.
#[inline]
fn deep_backlogs(slots: usize, order: RingOrder) -> usize {
    /// Fixed (structure): the backlog that waits, and the one the last stage reads.
    const WAITING_AND_READ: usize = 2;
    if order.stages == 0 {
        1
    } else if order.kept == order.stages {
        WAITING_AND_READ.min(slots)
    } else {
        slots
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
    slots: usize,
    capacity: usize,
    order: RingOrder,
    pending_ticks: u32,
    /// The slots out in an image: the first step of each and the rank of the stage whose image
    /// took it, from the take to its `read_by` or `give_back_unread`. A slot that changed nothing
    /// never passes the stage of an older slot out, as it never passes one that waits. Its room,
    /// one per slot, reserved with the slots.
    out: Vec<(TickIndex, u16)>,
    /// What the slots freed unread had published, since the conductor last read it
    /// (`take_skipped`).
    skipped: SkippedRun,
    /// By rank in the ring, whether the stage is passed (`pass_stage`): its slots go on to the
    /// next stage, or are free. One place per stage, made with the order.
    passed: Vec<bool>,
    /// Whether any stage is passed: what `wait_from` reads first.
    any_passed: bool,
    /// By rank, the copies of the settings of the render the slots that passed a passed stage
    /// held: given to the next slot that waits for it again (`frame.md` amendment 38 point 2
    /// (i)). One place per stage, made with the order.
    passed_settings: Vec<SlotSettings>,
    /// The list `reorder` exchanges with `passed_settings`: a stage taken out, in a cycle,
    /// orders the stages again without allocating.
    passed_spare: Vec<SlotSettings>,
    /// By rank, scratch of `doomed`: the place of the newest slot waiting for the stage, and of
    /// its oldest kept one. Made with the order: one walk of the waiting slots each, no search
    /// within a search.
    newest_of: Vec<Option<usize>>,
    kept_of: Vec<Option<usize>>,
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

/// What slots freed unread had published (`FrameRing::take_skipped`): the latest version one
/// published through, none when none published, and whether the slot a lot took back was kept
/// for a view that waits for its complete publication (a forced take back, `frame.md` amendment
/// 38 point 2 (h)).
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct SkippedRun {
    pub(crate) through: Option<PublishCursor>,
    pub(crate) forced: bool,
}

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
            slots,
            capacity,
            order,
            pending_ticks: 0,
            out: Vec::with_capacity(slots),
            skipped: SkippedRun::default(),
            passed: vec![false; usize::from(order.stages())],
            any_passed: false,
            passed_settings: fresh_passed_settings(usize::from(order.stages())),
            // Room for the order of its making: a stage taken out reorders within it.
            passed_spare: Vec::with_capacity(usize::from(order.stages())),
            newest_of: vec![None; usize::from(order.stages())],
            kept_of: vec![None; usize::from(order.stages())],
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
    /// never grows them: when a stage is added, off the steady state (amendment 9, points 27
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

    /// Passes the slots through the stages of `order` from now on, when a stage is added, off
    /// the steady state (amendment 9, point 29). A slot waiting for the stage of rank `r`
    /// waits for the rank `moved[r]` (a rank past the stages frees it); its steps count as
    /// pending by its new rank. A slot in an image goes on by the new order when the image
    /// comes back.
    pub fn reorder(&mut self, order: RingOrder, moved: &[u16]) {
        self.order = order;
        // The ranks change: no stage stays passed; a stage still hidden is passed again at the
        // next take back that needs it.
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
        self.newest_of.resize(stages, None);
        self.kept_of.resize(stages, None);
        for (_, stage) in &mut self.out {
            *stage = new_rank(moved, *stage);
        }
        let mut at = 0;
        while let Some(waiting) = self.waiting.get_mut(at) {
            let stage = new_rank(moved, waiting.stage);
            if stage < order.stages {
                waiting.stage = stage;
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
    /// it makes them (`frame.md` amendment 38 point 15 (d)); the stages it passed, and the
    /// copies of the settings they hold (point 2 (i)): a hidden view stays passed, and holds at
    /// its return a setting changed while it was. Off the frame, when the ring is replaced; the
    /// two rings are in the same order (the ring that waits is ordered with the one that runs).
    pub(crate) fn take_settings_from(&mut self, before: &mut FrameRing) {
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
                let held = lowest(older, out_before(&self.out, waiting.slot.first()));
                let passing = Passing {
                    news_only,
                    older: held,
                    passed: &self.passed,
                    any_passed: self.any_passed,
                };
                let rank = passing.onward(waiting.stage, &waiting.slot, &mut self.passed_settings);
                if rank >= self.order.stages {
                    if let Some(Waiting { mut slot, .. }) = self.waiting.remove(at) {
                        Self::count(&mut self.pending_ticks, &mut slot, false);
                        self.free.push(slot);
                    }
                    continue;
                }
                waiting.stage = rank;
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
    /// back-pressure counts (amendment 9, point 29).
    #[inline]
    pub fn pending_ticks(&self) -> u32 {
        self.pending_ticks
    }

    /// The slots free.
    pub fn free_slots(&self) -> usize {
        self.free.len()
    }

    /// Lends every free slot to the lot of service that trims (`frame.md` amendment 21 point 5):
    /// they move into the list the ring keeps for it (`Vec::append`, within its room), which then
    /// changes places with `into`, the empty list of the lot. Off a step: while the lot is out the
    /// track plays no lot of steps; a slot an image gives back meanwhile goes to the free ones,
    /// reserved for every slot. `reserves`, the lanes the lot brings down, follow the ring first
    /// (`PublishReserves::follow_ring`): the trim counts the slots out from all of them, those
    /// added since the last lot of steps too. No allocation, no memory given back here.
    pub(crate) fn lend_free(&mut self, into: &mut Vec<FrameSlot>, reserves: &mut PublishReserves) {
        reserves.follow_ring(self);
        // The trim brings the spares down to the backlogs of the ring (`LaneReserve::begin_trim`):
        // a stage added again after it makes its own once more.
        self.backlogs = self.deep_backlogs();
        self.lent_count = self.free.len();
        self.lent.append(&mut self.free);
        core::mem::swap(&mut self.lent, into);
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
    /// is in the ring, and the ring may go with its track (`frame.md` amendment 46).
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
    /// the next may stand behind it.
    #[inline]
    fn continued(&self, first: TickIndex) -> Option<usize> {
        self.waiting
            .iter()
            .enumerate()
            .rev()
            .find(|(_, waiting)| waiting.stage == 0)
            .filter(|(_, waiting)| waiting.slot.end() == first)
            .map(|(at, _)| at)
    }

    /// Whether a lot of steps from `first` finds a slot: free, to continue, or to take back
    /// (`take_for_steps`, then `take_back_for_steps`). Asked before the lot is planned, so
    /// that a lot without a slot asks nothing.
    #[inline]
    pub fn can_take_for_steps(&self, first: TickIndex) -> bool {
        let order = self.order;
        !self.free.is_empty()
            || self.continued(first).is_some()
            || self
                .waiting
                .iter()
                .any(|waiting| order.skips(waiting.stage))
    }

    /// A slot for a lot of steps from `first` (amendment 9, point 27): a free one, emptied,
    /// when more than one is free; otherwise the last published and not yet taken by any
    /// stage, to which the lot adds its steps (its steps leave the count of pending ones while
    /// it is written); the last free one only when none can be continued. `None` when no slot
    /// is free nor to continue.
    #[inline]
    pub fn take_for_steps(&mut self, first: TickIndex) -> Option<FrameSlot> {
        if self.free.len() > 1 {
            return self.take_free(first);
        }
        let Some(at) = self.continued(first) else {
            return self.take_free(first);
        };
        let mut waiting = self.waiting.remove(at)?;
        Self::count(&mut self.pending_ticks, &mut waiting.slot, false);
        Some(waiting.slot)
    }

    /// Without a free slot nor one to continue: a slot waiting for a stage that may skip steps,
    /// and not yet taken, emptied for a lot from `first` (amendment 9, point 28), none kept for
    /// a view that waits (`take_back_for_steps_kept`). That stage and the ones after it in the
    /// ring skip its steps; gives the slot, the rank of the stage it waited for, and the steps
    /// skipped. Never a slot of the phase master or of a stage that must show every step. What
    /// the tests ask; the conductor takes back through `take_back_for_steps_kept`.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    #[inline]
    pub fn take_back_for_steps(&mut self, first: TickIndex) -> Option<(FrameSlot, u16, u32)> {
        self.take_back_for_steps_kept(first, None)
    }

    /// `take_back_for_steps`, the complete slots that wait for a stage of rank at most
    /// `awaiting_last` kept (`frame.md` amendment 38 point 2 (g), (h)): first the oldest slot
    /// doomed (not kept, older than the newest slot of its stage and than its oldest kept one:
    /// the image of that stage would free it unread); else the oldest slot not kept of the
    /// stage of lowest rank, which every slot passes first; a kept slot only when there is no
    /// other, a forced take back that `take_skipped` says.
    pub(crate) fn take_back_for_steps_kept(
        &mut self,
        first: TickIndex,
        awaiting_last: Option<u16>,
    ) -> Option<(FrameSlot, u16, u32)> {
        let at = self.doomed(awaiting_last).or_else(|| {
            self.lowest_not_kept(awaiting_last)
                .or_else(|| self.oldest_kept(awaiting_last))
        })?;
        let mut waiting = self.waiting.remove(at)?;
        let ticks = waiting.slot.ticks();
        Self::count(&mut self.pending_ticks, &mut waiting.slot, false);
        self.note_skipped(&waiting.slot);
        self.skipped.forced |= kept(&waiting, awaiting_last);
        let mut slot = waiting.slot;
        // Its copies of the settings of the render go to the next slot that stage reads; with
        // none, the slot keeps them for it.
        let stage = waiting.stage;
        let next = self
            .waiting
            .iter_mut()
            .skip(at)
            .find(|later| later.stage == stage);
        let kept = match next {
            Some(later) => Self::carry_settings(&slot, &mut later.slot),
            None => true,
        };
        slot.restart_keeping(first, kept);
        Some((slot, stage, ticks))
    }

    /// Gives the copies of the settings of the render of `skipped`, a slot a stage skips, to
    /// `next`, the slot it reads after; `true` when some could not be written, so that
    /// `skipped` keeps them. Costs nothing when `skipped` holds none.
    #[inline]
    fn carry_settings(skipped: &FrameSlot, next: &mut FrameSlot) -> bool {
        next.publication
            .settings_mut()
            .carry_from(skipped.publication.settings())
            .is_err()
    }

    /// A free slot, emptied for a lot from `first`.
    #[inline]
    fn take_free(&mut self, first: TickIndex) -> Option<FrameSlot> {
        let mut slot = self.free.pop()?;
        slot.restart(first);
        Some(slot)
    }

    /// The slot of a lot of steps back: published for the first stage, or free at once when
    /// there is no stage, or when it holds no step. Also how a slot taken for a lot that did
    /// not leave comes back. A slot that changed nothing passes the stages that draw only on news
    /// (`news_only`, by rank in the ring; `frame.md` amendment 22 point 10 (b)): a track awake
    /// that changes nothing never fills its ring for a stage that will not draw it.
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
        self.wait_from(slot, 0, news_only);
    }

    /// `slot` waits for the stage of rank `rank`, or, when it changed nothing, for the first
    /// stage from there that does not draw only on news, never past the stage an older slot of
    /// the ring waits for; past the last stage, it is free. It takes its place in the order of
    /// the steps: a slot never passes an older one, so that each stage reads the steps in their
    /// order.
    #[inline]
    fn wait_from(&mut self, mut slot: FrameSlot, mut rank: u16, news_only: &[bool]) {
        let place = self.place_of(slot.first());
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
                lowest(waiting, out_before(&self.out, slot.first()))
            };
            let passing = Passing {
                news_only,
                older,
                passed: &self.passed,
                any_passed: self.any_passed,
            };
            rank = passing.onward(rank, &slot, &mut self.passed_settings);
        }
        give_passed(&mut self.passed_settings, rank, &mut slot);
        if rank < self.order.stages {
            Self::count(&mut self.pending_ticks, &mut slot, self.order.counts(rank));
            self.waiting.insert(place, Waiting { slot, stage: rank });
        } else {
            Self::count(&mut self.pending_ticks, &mut slot, false);
            self.free.push(slot);
        }
    }

    /// Where a slot of first step `first` waits, in the order of the steps: after the last older
    /// one, looked for from the newest, where a slot coming back usually goes.
    #[inline]
    fn place_of(&self, first: TickIndex) -> usize {
        self.waiting
            .iter()
            .rposition(|waiting| waiting.slot.first() < first)
            .map_or(0, |at| at + 1)
    }

    /// The slot of first step `first` is back from its image.
    #[inline]
    fn back_from_image(&mut self, first: TickIndex) {
        if let Some(at) = self.out.iter().position(|&(out, _)| out == first) {
            self.out.swap_remove(at);
        }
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
    /// A stage that may skip steps takes only its newest slot (amendment 9, point 31): the
    /// older ones are free at once, their steps skipped; gives the steps so skipped. It never
    /// holds more than one slot, and the track and the master always keep slots to write and
    /// to read.
    ///
    /// When that stage may skip steps (point 28), or is the phase master (point 30), and the
    /// image would leave the track no slot it can count on (none free, none another stage that
    /// may skip could give back: a slot waiting for an earlier stage is that stage's to take),
    /// its newest slot stays behind: the track takes it back (a stage that may skip) or
    /// continues it (the master) if it must; otherwise the next image of the stage takes it,
    /// so that the stage still reads its steps in their order. What the tests ask; the
    /// conductor takes through `take_for_image_kept`.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    #[inline]
    pub fn take_for_image(
        &mut self,
        stage: u16,
        take: impl FnMut(FrameSlot) -> Result<(), FrameSlot>,
    ) -> u32 {
        self.take_for_image_of(stage, true, true, None, take)
    }

    /// `take_for_image`, or, when `lockstep`, the same for a track in lockstep, which waits for
    /// the image anyway: the master leaves it no slot behind, and each of its images shows the
    /// steps of its turn, never two turns at once (amendment 9, point 32); the complete slots that
    /// wait for a stage of rank at most `awaiting_last` kept from the skip (`frame.md` amendment
    /// 38 point 2 (g)): a stage that may skip takes its newest slot and every slot from its
    /// oldest kept one, and frees only the older ones.
    #[inline]
    pub(crate) fn take_for_image_kept(
        &mut self,
        stage: u16,
        lockstep: bool,
        awaiting_last: Option<u16>,
        take: impl FnMut(FrameSlot) -> Result<(), FrameSlot>,
    ) -> u32 {
        self.take_for_image_of(stage, !lockstep, true, awaiting_last, take)
    }

    /// Every slot waiting for the stage of rank `stage`, in their order, none skipped, even for a
    /// stage that may skip: when its track plays no step (paused or asleep: `frame.md` amendment
    /// 38 point 2 (j)). The newest still stays behind when the track would have no slot left, as
    /// `take_for_image` says (amendment 38 point 11 (d)); `master_spares` as `take_for_image_of`
    /// says. Gives no step skipped.
    #[inline]
    pub(crate) fn take_all_for_image(
        &mut self,
        stage: u16,
        master_spares: bool,
        take: impl FnMut(FrameSlot) -> Result<(), FrameSlot>,
    ) -> u32 {
        self.take_for_image_of(stage, master_spares, false, None, take)
    }

    /// What the slots freed unread since the last call had published (`frame.md` amendment 38
    /// point 5): what a stage that skipped them, or whose slot a lot took back, lost. Read by the
    /// conductor after each such passage.
    #[inline]
    pub(crate) fn take_skipped(&mut self) -> SkippedRun {
        core::mem::take(&mut self.skipped)
    }

    /// Notes what `slot`, freed unread, had published.
    #[inline]
    fn note_skipped(&mut self, slot: &FrameSlot) {
        if let Some(through) = slot.publication.through() {
            self.skipped.through = Some(
                self.skipped
                    .through
                    .map_or(through, |held| PublishCursor::later(held, through)),
            );
        }
    }

    /// Passes the stage of rank `stage` (`frame.md` amendment 38 point 2 (i)), a hidden view: its
    /// slots, and those that come next, go on to the next stage (past the stages that draw only
    /// on news, `news_only`, when they changed nothing), or are free after the last. On a take
    /// back that needs a slot, off the steady state: within the room of the slots.
    pub(crate) fn pass_stage(&mut self, stage: u16, news_only: &[bool]) {
        // Not while an image of the stage is out: a slot moved on would pass an older one that
        // image holds (`frame.md` amendment 38 point 2 (i)).
        if self.out.iter().any(|&(_, out)| out == stage) {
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
        // A slot moved on takes back its place in the order of the steps, or leaves: none before
        // `from` waits for the stage, so each search goes on from the last one.
        let mut from = 0;
        while let Some(at) = self
            .waiting
            .iter()
            .skip(from)
            .position(|waiting| waiting.stage == stage)
            .map(|found| found + from)
        {
            if let Some(waiting) = self.waiting.remove(at) {
                self.wait_from(waiting.slot, stage, news_only);
            }
            from = at;
        }
    }

    /// The stage of rank `stage` draws again: its slots wait for it again (`frame.md` amendment
    /// 38 point 2 (i)). One read when no stage is passed.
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

    /// The oldest doomed slot: waiting for a stage that may skip, not kept, older than the newest
    /// slot of its stage and than the oldest kept slot of its stage.
    fn doomed(&mut self, awaiting_last: Option<u16>) -> Option<usize> {
        let order = self.order;
        self.newest_of.fill(None);
        self.kept_of.fill(None);
        for (at, waiting) in self.waiting.iter().enumerate() {
            let rank = usize::from(waiting.stage);
            if let Some(newest) = self.newest_of.get_mut(rank) {
                *newest = Some(at);
            }
            if kept(waiting, awaiting_last)
                && let Some(oldest) = self.kept_of.get_mut(rank)
                && oldest.is_none()
            {
                *oldest = Some(at);
            }
        }
        self.waiting.iter().enumerate().position(|(at, waiting)| {
            let rank = usize::from(waiting.stage);
            order.skips(waiting.stage)
                && !kept(waiting, awaiting_last)
                && self
                    .newest_of
                    .get(rank)
                    .copied()
                    .flatten()
                    .is_some_and(|newest| newest > at)
                && self
                    .kept_of
                    .get(rank)
                    .copied()
                    .flatten()
                    .is_none_or(|kept| kept > at)
        })
    }

    /// The oldest slot not kept of the stage of lowest rank that may skip and has one.
    fn lowest_not_kept(&self, awaiting_last: Option<u16>) -> Option<usize> {
        let order = self.order;
        let lowest = self
            .waiting
            .iter()
            .filter(|waiting| order.skips(waiting.stage) && !kept(waiting, awaiting_last))
            .map(|waiting| waiting.stage)
            .min()?;
        self.waiting
            .iter()
            .position(|waiting| waiting.stage == lowest && !kept(waiting, awaiting_last))
    }

    /// The oldest kept slot waiting for a stage that may skip.
    fn oldest_kept(&self, awaiting_last: Option<u16>) -> Option<usize> {
        let order = self.order;
        self.waiting
            .iter()
            .position(|waiting| order.skips(waiting.stage) && kept(waiting, awaiting_last))
    }

    /// `take_for_image`, the master leaving its newest slot behind when `master_spares`, a stage
    /// that may skip taking every slot when `may_skip` is false, and the complete slots that
    /// wait for a stage of rank at most `awaiting_last` kept from the skip.
    #[inline]
    fn take_for_image_of(
        &mut self,
        stage: u16,
        master_spares: bool,
        may_skip: bool,
        awaiting_last: Option<u16>,
        mut take: impl FnMut(FrameSlot) -> Result<(), FrameSlot>,
    ) -> u32 {
        let order = self.order;
        let skips = may_skip && order.skips(stage);
        let skipped = if skips {
            self.free_all_but_newest(stage, awaiting_last)
        } else {
            0
        };
        // The newest slot stays behind for a stage that may skip even when it takes every slot,
        // so that the track keeps one to write (amendment 9 point 28).
        let spare = (order.skips(stage) || (stage == 0 && master_spares))
            && self.free.is_empty()
            && self.lent_count == 0
            && !self
                .waiting
                .iter()
                .any(|waiting| order.skips(waiting.stage) && waiting.stage != stage);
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
            let first = waiting.slot.first();
            if let Err(mut slot) = take(waiting.slot) {
                Self::count(&mut self.pending_ticks, &mut slot, before);
                self.waiting.insert(at, Waiting { slot, stage });
                break;
            }
            // Within the room reserved with the slots: one entry per slot at most, never full.
            debug_assert!(
                self.out.len() < self.out.capacity(),
                "more slots out in images than the ring holds"
            );
            if self.out.len() < self.out.capacity() {
                self.out.push((first, stage));
            }
        }
        skipped
    }

    /// Frees every slot waiting for the stage of rank `stage` but the newest: that stage skips
    /// their steps (amendment 9, point 31). A complete slot that waits for a stage of rank at
    /// most `awaiting_last` is kept, and every slot after it: only the slots older than it are
    /// freed (`frame.md` amendment 38 point 2 (g)). Gives the steps skipped.
    #[inline]
    fn free_all_but_newest(&mut self, stage: u16, awaiting_last: Option<u16>) -> u32 {
        let Some(newest) = self
            .waiting
            .iter()
            .rposition(|waiting| waiting.stage == stage)
        else {
            return 0;
        };
        let newest = self
            .waiting
            .iter()
            .position(|waiting| waiting.stage == stage && kept(waiting, awaiting_last))
            .map_or(newest, |kept| kept.min(newest));
        let mut skipped = 0_u32;
        let mut at = 0;
        let mut end = newest;
        while at < end {
            let older = self
                .waiting
                .get(at)
                .is_some_and(|waiting| waiting.stage == stage);
            if !older {
                at += 1;
                continue;
            }
            let Some(mut waiting) = self.waiting.remove(at) else {
                break;
            };
            skipped = skipped.saturating_add(waiting.slot.ticks());
            self.note_skipped(&waiting.slot);
            Self::count(&mut self.pending_ticks, &mut waiting.slot, false);
            end -= 1;
            // The newest gets its copies of the settings of the render; one that cannot be
            // written is lost with the slot, said by the extraction's own refusal of the same
            // field.
            if let Some(newest) = self.waiting.get_mut(end) {
                let _lost = Self::carry_settings(&waiting.slot, &mut newest.slot);
            }
            self.free.push(waiting.slot);
        }
        skipped
    }

    /// A slot an image of the stage of rank `stage` read: on to the next stage (past the stages
    /// that draw only on news, `news_only`, when it changed nothing), or free after the last.
    ///
    /// The slots that changed nothing and were held behind it stay where they are: the caller
    /// lets them pass by one `pass_unchanged`, once every slot of the image is read, when a
    /// stage draws only on news.
    #[inline]
    pub fn read_by(&mut self, slot: FrameSlot, stage: u16, news_only: &[bool]) {
        self.back_from_image(slot.first());
        self.wait_from(slot, stage.saturating_add(1), news_only);
    }

    /// A slot an image of the stage of rank `stage` took but could not leave with (the
    /// scheduler refused it): it waits again for that stage, at its place in the order of the
    /// steps, and its steps count again as pending when that stage never skips.
    #[inline]
    pub fn give_back_unread(&mut self, mut slot: FrameSlot, stage: u16) {
        self.back_from_image(slot.first());
        Self::count(&mut self.pending_ticks, &mut slot, self.order.counts(stage));
        let place = self.place_of(slot.first());
        self.waiting.insert(place, Waiting { slot, stage });
    }
}

/// Whether `waiting` is kept for a view that waits for its complete publication: a complete slot
/// waiting for a stage of rank at most `awaiting_last` (`frame.md` amendment 38 point 2 (g)).
#[inline]
fn kept(waiting: &Waiting, awaiting_last: Option<u16>) -> bool {
    awaiting_last.is_some_and(|last| waiting.stage <= last)
        && waiting.slot.publication.after() == Some(PublishCursor::NEVER)
        && waiting.slot.publication.through().is_some()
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
    fn onward(&self, mut rank: u16, slot: &FrameSlot, carried: &mut [SlotSettings]) -> u16 {
        loop {
            let before = rank;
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
/// (`frame.md` amendment 38 point 2 (i)). Spent once given; kept, to be given again, when a
/// copy is refused.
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

/// The lowest stage among the slots out in an image (`out`) older than a slot of first step
/// `first`.
#[inline]
fn out_before(out: &[(TickIndex, u16)], first: TickIndex) -> Option<u16> {
    out.iter()
        .filter(|&&(out, _)| out < first)
        .map(|&(_, stage)| stage)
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
    /// and the one read when every stage shows every step; one per slot when a stage may skip.
    #[test]
    fn the_backlogs_a_ring_may_hold_follow_its_stages() {
        assert_eq!(ring_of(5, RingOrder::new(0, 0)).deep_backlogs(), 1);
        assert_eq!(ring_of(5, ONE).deep_backlogs(), 2);
        assert_eq!(ring_of(5, KEPT).deep_backlogs(), 2);
        assert_eq!(ring_of(5, SKIPPING).deep_backlogs(), 5);
        let mut ring = ring_of(3, ONE);
        ring.reorder(SKIPPING, &[0]);
        ring.grow_to(4);
        assert_eq!(ring.deep_backlogs(), 4);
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
        ring.take_for_image(stage, |slot| {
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
        ring.take_for_image(0, |slot| {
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
        ring.take_for_image(1, |slot| {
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
        ring.take_for_image(0, |slot| {
            read.push(slot);
            Ok(())
        });
        assert_eq!(ring.pending_ticks(), 4, "the second stage has not taken it");
        for slot in read.drain(..) {
            ring.read_by(slot, 0, &[]);
        }
        assert!(ring.has_for(1));
        ring.take_for_image(1, |slot| {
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
        ring.take_for_image(0, |slot| {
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
        assert!(ring.take_back_for_steps(TickIndex(5)).is_none());
    }

    /// An image takes every slot published: the reserve is what the next lot finds, so a
    /// long image never holds the steps (`frame.md` amendment 9, point 27).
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
        ring.take_for_image(0, |slot| {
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

    /// No slot free nor to continue, a slot waiting for the second stage: it is taken back,
    /// the second stage skips its steps (`frame.md` amendment 9, point 28); its steps never
    /// counted as pending (point 29).
    #[test]
    fn a_slot_waiting_for_a_later_stage_is_taken_back() {
        let mut ring = ring_of(2, SKIPPING);
        publish_lot(&mut ring, 0, 1);
        assert_eq!(ring.pending_ticks(), 1, "the master has not taken it");
        // The master reads it: it waits for the second stage, and no longer counts.
        assert_eq!(image(&mut ring, 0), vec![0]);
        assert_eq!(ring.pending_ticks(), 0);
        // The other slot in a lot: nothing free, nothing to continue.
        let Some(_writing) = ring.take_for_steps(TickIndex(1)) else {
            panic!("the reserve");
        };
        assert!(ring.take_for_steps(TickIndex(2)).is_none());
        assert!(ring.can_take_for_steps(TickIndex(2)), "one to take back");
        let Some((slot, stage, skipped)) = ring.take_back_for_steps(TickIndex(2)) else {
            panic!("the slot waiting for the second stage");
        };
        assert_eq!(
            (slot.first(), slot.ticks(), stage, skipped),
            (TickIndex(2), 0, 1, 1)
        );
        assert_eq!(ring.pending_ticks(), 0);
        assert!(!ring.has_for(1));
        assert!(!ring.can_take_for_steps(TickIndex(2)));
    }

    /// An image of a stage that may skip takes only its newest slot: the older ones are free
    /// at once, their steps skipped (`frame.md` amendment 9, point 31). When even that one would
    /// leave the track nothing to write in, it stays behind (point 28).
    #[test]
    fn an_image_of_a_later_stage_takes_only_its_newest_slot() {
        let mut ring = ring_of(3, SKIPPING);
        // Two slots read by the master, waiting for the second stage; the third in a lot.
        for first in 0..2 {
            publish_lot(&mut ring, first * 10, 1);
            assert_eq!(image(&mut ring, 0), vec![first * 10]);
        }
        let Some(mut writing) = ring.take_for_steps(TickIndex(30)) else {
            panic!("the reserve");
        };
        assert_eq!(ring.free_slots(), 0);
        let mut taken = Vec::new();
        let skipped = ring.take_for_image(1, |slot| {
            taken.push(slot.first());
            Ok(())
        });
        assert_eq!((taken.clone(), skipped), (vec![TickIndex(10)], 1));
        assert_eq!(ring.free_slots(), 1, "the older one, free at once");
        // The lot published and read by the master; the next lot takes the free slot.
        assert!(writing.close_tick(SimClock::default()).is_ok());
        ring.publish(writing, &[]);
        assert_eq!(image(&mut ring, 0), vec![30]);
        let Some(_next) = ring.take_for_steps(TickIndex(40)) else {
            panic!("the free slot");
        };
        assert_eq!(ring.free_slots(), 0);
        // Its one slot is all the track could take back: it stays behind.
        taken.clear();
        let skipped = ring.take_for_image(1, |slot| {
            taken.push(slot.first());
            Ok(())
        });
        assert_eq!(skipped, 0);
        assert!(taken.is_empty(), "the newest stays behind");
        let taken_back = ring.take_back_for_steps(TickIndex(41));
        assert_eq!(
            taken_back.map(|(_, stage, ticks)| (stage, ticks)),
            Some((1, 1))
        );
        assert!(!ring.has_for(1));
    }

    /// A slot an image could not leave with waits again first for its stage, and counts again
    /// when that stage never skips.
    #[test]
    fn a_slot_given_back_unread_waits_first_again() {
        let mut ring = ring_of(3, ONE);
        publish_lot(&mut ring, 0, 2);
        publish_lot(&mut ring, 2, 1);
        let mut taken = Vec::new();
        ring.take_for_image(0, |slot| {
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
    /// waiting follow the new order, and count by their new rank (amendment 9, point 29).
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
    /// write in: the next lot continues it, the next image takes it (`frame.md` amendment 9,
    /// point 30). With a slot the track may take back, it takes everything.
    #[test]
    fn an_image_of_the_master_spares_the_last_slot() {
        let mut ring = ring_of(2, ONE);
        // Two slots published for the master, steps that do not follow: nothing free.
        publish_lot(&mut ring, 0, 1);
        publish_lot(&mut ring, 5, 1);
        assert_eq!(ring.free_slots(), 0);
        let mut taken = Vec::new();
        ring.take_for_image(0, |slot| {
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
        // A slot of a stage that may skip to take back: the master takes everything.
        let mut ring = ring_of(3, SKIPPING);
        publish_lot(&mut ring, 0, 1);
        assert_eq!(image(&mut ring, 0), vec![0]);
        publish_lot(&mut ring, 1, 1);
        publish_lot(&mut ring, 5, 1);
        assert_eq!(ring.free_slots(), 0);
        assert_eq!(image(&mut ring, 0), vec![1, 5]);
        assert!(ring.take_back_for_steps(TickIndex(6)).is_some());
    }

    /// A stage that may skip, taking every slot before its run opens, still leaves its newest
    /// one when the track would have none to write in: the track takes it back if it must, and
    /// the master is never held (`frame.md` amendment 9 point 28, amendment 38 point 11 (d)).
    #[test]
    fn taking_every_slot_still_spares_the_last() {
        let mut ring = ring_of(3, SKIPPING);
        // Three lots read by the master, steps that do not follow: all wait for the second
        // stage, nothing free.
        for first in [0, 5, 9] {
            publish_lot(&mut ring, first, 1);
            assert_eq!(image(&mut ring, 0), vec![first]);
        }
        assert_eq!(ring.free_slots(), 0);
        let mut taken = Vec::new();
        let skipped = ring.take_all_for_image(1, true, |slot| {
            taken.push(slot);
            Ok(())
        });
        assert_eq!(skipped, 0, "nothing skipped");
        assert_eq!(
            taken.iter().map(|slot| slot.first().0).collect::<Vec<_>>(),
            vec![0, 5],
            "the newest stays behind"
        );
        assert!(
            ring.take_back_for_steps(TickIndex(10)).is_some(),
            "the track still finds a slot"
        );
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

    /// An image of a stage that may skip never frees a complete slot kept for a view that waits:
    /// it takes it and every slot after it (`frame.md` amendment 38 point 2 (g)).
    #[test]
    fn a_skipping_stage_never_frees_a_kept_complete() {
        let mut ring = ring_of(4, SKIPPING);
        publish_marked(&mut ring, 0, true);
        for first in [1, 2] {
            publish_marked(&mut ring, first, false);
        }
        for _ in 0..3 {
            image(&mut ring, 0);
        }
        assert_eq!(waiting_stages(&ring), vec![(0, 1), (1, 1), (2, 1)]);
        let mut taken = Vec::new();
        let skipped = ring.take_for_image_kept(1, false, Some(1), |slot| {
            taken.push(slot);
            Ok(())
        });
        assert_eq!(skipped, 0, "nothing freed");
        assert_eq!(
            taken.iter().map(|slot| slot.first().0).collect::<Vec<_>>(),
            vec![0, 1, 2]
        );
    }

    /// A lot takes back first a doomed slot, one the image of its stage would free unread,
    /// before the only slot of a later stage (amendment 38 point 2 (h)).
    #[test]
    fn a_doomed_slot_is_taken_back_first() {
        let mut ring = ring_of(3, TWO_SKIPPING);
        for first in [0, 1] {
            publish_marked(&mut ring, first, false);
            image(&mut ring, 0);
            image(&mut ring, 1);
        }
        publish_marked(&mut ring, 2, false);
        image(&mut ring, 0);
        assert_eq!(waiting_stages(&ring), vec![(0, 2), (1, 2), (2, 1)]);
        let Some((_, stage, _)) = ring.take_back_for_steps_kept(TickIndex(3), None) else {
            panic!("a slot taken back");
        };
        assert_eq!(stage, 2, "the doomed slot, of the later stage");
        assert_eq!(waiting_firsts(&ring), vec![1, 2], "the doomed slot 0 went");
    }

    /// Without a doomed slot, the stage of lowest rank gives its slot before a later one: every
    /// slot passes it first (amendment 38 point 2 (h)).
    #[test]
    fn the_lowest_stage_gives_its_slot_before_a_later_one() {
        let mut ring = ring_of(2, TWO_SKIPPING);
        publish_marked(&mut ring, 0, false);
        image(&mut ring, 0);
        image(&mut ring, 1);
        publish_marked(&mut ring, 1, false);
        image(&mut ring, 0);
        assert_eq!(waiting_stages(&ring), vec![(0, 2), (1, 1)]);
        let Some((_, stage, _)) = ring.take_back_for_steps_kept(TickIndex(2), None) else {
            panic!("a slot taken back");
        };
        assert_eq!(stage, 1, "the stage of lowest rank");
        assert_eq!(waiting_firsts(&ring), vec![0]);
    }

    /// A complete slot kept for a view that waits is taken back last, the take back then said
    /// forced (amendment 38 point 2 (h)).
    #[test]
    fn a_kept_complete_is_taken_back_last() {
        let mut ring = ring_of(2, TWO_SKIPPING);
        publish_marked(&mut ring, 0, false);
        image(&mut ring, 0);
        image(&mut ring, 1);
        publish_marked(&mut ring, 1, true);
        image(&mut ring, 0);
        assert_eq!(waiting_stages(&ring), vec![(0, 2), (1, 1)]);
        let kept = Some(1);
        let Some((_, stage, _)) = ring.take_back_for_steps_kept(TickIndex(2), kept) else {
            panic!("a slot taken back");
        };
        assert_eq!(stage, 2, "the slot not kept, of a later stage");
        assert!(!ring.take_skipped().forced);
        let Some((_, stage, _)) = ring.take_back_for_steps_kept(TickIndex(3), kept) else {
            panic!("the kept slot, at last");
        };
        assert_eq!(stage, 1);
        assert!(ring.take_skipped().forced, "a forced take back");
    }

    /// A passed stage lets its slots, and those that come next, go on to the next stage; drawn
    /// again, its slots wait for it again (amendment 38 point 2 (i)).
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

    /// A slot that passes a passed stage gives its copies of the settings of the render to the
    /// next slot that waits for that stage again: a setting changed while the view was hidden is
    /// held at its return (`frame.md` amendment 38 point 2 (i)).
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
    /// one that image holds, and the next stage would read the steps out of order (`frame.md`
    /// amendment 38 point 2 (i)).
    #[test]
    fn a_stage_with_an_image_out_is_not_passed() {
        let mut ring = ring_of(4, TWO_SKIPPING);
        publish_marked(&mut ring, 0, false);
        image(&mut ring, 0);
        let mut out = Vec::new();
        ring.take_for_image(1, |slot| {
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
        ring.take_for_image(stage, |slot| {
            out.push(slot);
            Ok(())
        });
        for slot in out.drain(..) {
            ring.read_by(slot, stage, &[]);
        }
    }

    /// The stages ordered again, a stage placed before a passed one taken out: the copies of the
    /// settings the passed stage holds follow it to its new rank (`frame.md` amendment 38 point
    /// 2 (i)).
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
    /// and the copies of the settings they hold go to the new ring (`frame.md` amendment 38
    /// point 2 (i)).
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
}
