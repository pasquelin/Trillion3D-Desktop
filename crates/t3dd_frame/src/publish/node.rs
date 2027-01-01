//! Node 9 of the step, the publication (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` §3.7, §3.9), and what it shares
//! with node 1, which hands it its settings, and with node 10, which exchanges what it wrote
//! against the lanes of the slot.
//!
//! - **One walk.** One query reads, with each row the step changed (its global placement, or
//!   its membership of a display set), the switches of the two display sets and the bit of the
//!   jump; the jump is cleared in the same walk, once the record is written. A block where no
//!   switch is on nor marked pays no test per row for it.
//! - **As many parts as threads.** The plan cuts the blocks of the query into at most
//!   `frame.publish.threads` contiguous parts; each part writes its own case, and node 10 reads
//!   the cases in the order of the parts, which is the order of the blocks: the records come in
//!   the same order whatever the threads.
//! - **Nothing on a step where nothing moved.** The plan first compares the versions of the
//!   three types it watches with the version last published: none moved, no task, no borrow,
//!   no setting read.
//! - **Every run of publications opens complete.** A cursor « never » (a feed just made) makes
//!   the plan walk every placed row by a second query, without a filter of change: a row
//!   marked at the first version of the world is published too. Its records carry the flags of
//!   membership, never those of entry or exit, and node 10 marks the step « complete »: its
//!   consumers replace their state of the track by it.
//! - **What is gone is said, read in the removals of the structure log.** A plan that has work
//!   after a cursor reads the removals after it (`StorageShare::removals_since`: one word
//!   without a removal, never the births): the disappearance of each entity destroyed or whose
//!   global placement was removed, in both families, and the exit of each display set removed,
//!   in that of the sets, written by the plan at the head of the first case, which node 10
//!   hands over first: in a step the disappearance of an index always comes before the record
//!   of its new owner, and the lanes of a slot keep their place from one lot to the next.
//!   A gap of the log makes the publication complete: nothing is lost, nothing guessed.
//! - **Its settings handed by node 1.** After the version due at the step is applied, node 1
//!   reads the tolerance of the shear and the threads in the copies of the world when they
//!   changed, or when it never read them, and posts them under a generation; the plan reads them
//!   only when the generation moved. The first step of a track never publishes under the
//!   defaults.

use core::num::NonZeroU32;
use core::ops::Range;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use atomic_refcell::{AtomicRef, AtomicRefCell, AtomicRefMut};
use t3dd_alloc::{FrameBuffer, MemoryAccount, declare_account};
use t3dd_base::{ErrorCode, HasErrorCode};
use t3dd_ecs::change::{LogRead, VersionRange, WorldVersion};
use t3dd_ecs::query::{
    AnyRowsChanged, QueryRun, QueryState, RowFilter, Switch, SwitchMut, SwitchRun,
};
use t3dd_ecs::settings::EcsSpatialSettings;
use t3dd_ecs::spatial::{GlobalPlacement, Placement};
use t3dd_ecs::{
    AccessKey, AccessList, Component, ComponentKey, EcsError, FrozenTypes, StorageBinding,
    StorageShare, StructureKind, StructureRecord, World, WorldId,
};
use t3dd_tasks::{
    AccessSet, BindError, BlockOutput, FrameTask, NodeSpec, OutputError, PlanInput, TaskContext,
    TaskFault, WorkPlan,
};

use super::channel_out::ChannelRounds;
use super::channel_reserve::ChannelsReserve;
use super::join_room::{PublicationRoom, hold_in};
use super::lanes::{
    FAMILIES, GoneLanes, KeptLanes, LaneReserve, Lanes, Reserved, SlotPublication, TrimBytes,
    WindowBytes,
};
use super::pieces::{CaseLanes, PieceList, Pieces};
use super::record::{TransformRecord, flags};
use super::sets::{CpuInterpolated, LatePresented};
use crate::ring::{FrameRing, FrameSlot};
use crate::settings::{
    FramePipelineSettings, FramePublishSettings, publish_threads, read_copy, trim_keep_permille,
};
use crate::step::PublishPolicy;

/// Fixed (format): the name of node 9, as `task.graph.get` shows it.
pub(crate) const PUBLISH_NODE: &str = "frame.step.publish";

/// Fixed (format): the account of the memory of the cases of the publication.
const PUBLISH_ACCOUNT: &str = "frame.publish";

/// What the walk reads of a row, and the bit of the jump it clears.
type Walked = (
    &'static GlobalPlacement,
    Switch<LatePresented>,
    Switch<CpuInterpolated>,
    SwitchMut<Placement>,
);

/// The rows the walk keeps: those whose global placement, or membership of a display set,
/// changed since the last publication.
type Moved = AnyRowsChanged<(GlobalPlacement, LatePresented, CpuInterpolated)>;

/// The query of the publication.
type PublishQuery = QueryState<Walked, Moved>;

/// The query of a complete publication: the same accesses, every row.
type CompleteQuery = QueryState<Walked>;

/// How the plan of the tests reads the removals of the structure log after a version: the
/// share of the storage (`StorageShare::removals_since`), or a reader that counts or refuses.
#[cfg(test)]
type ReadRemovals = fn(
    &StorageShare,
    WorldVersion,
    &mut dyn FnMut(WorldVersion, &StructureRecord),
) -> Result<LogRead, EcsError>;

/// Fixed (structure): the types whose versions say whether a row to publish moved: the three
/// whose changes the walk keeps.
const WATCHED_TYPES: usize = 3;

/// Fixed (format): the value of the bit of the jump of a row that jumped, as the declaration of
/// `Placement` says it: the value of its switch at birth is « no jump ».
const JUMPED: bool = Placement::DECL.switched_off_at_birth;

/// Fixed (format): the flags that put a record in the lanes of the display sets.
const SET_FLAGS: u32 = flags::LATE_MEMBER
    | flags::CPU_MEMBER
    | flags::LATE_IN
    | flags::LATE_OUT
    | flags::CPU_IN
    | flags::CPU_OUT;

/// The cursor of the publication: the version after which the next walk keeps the rows
/// changed, or « never », older than every version: a run of publications not yet opened.
/// Every merge of two cursors goes through `older`, so a complete publication waiting is never
/// lost.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct PublishCursor(u64);

impl PublishCursor {
    /// Fixed (format): « never published », as the atomic of the feed holds it: no version of
    /// the world reaches it, its 64 bits never wrap.
    pub(crate) const NEVER: Self = Self(u64::MAX);

    /// The cursor after `version`.
    #[inline]
    pub(crate) const fn at(version: WorldVersion) -> Self {
        Self(version.0)
    }

    /// The cursor `raw` holds, as the atomic of the feed keeps it.
    #[inline]
    pub(crate) const fn of_raw(raw: u64) -> Self {
        Self(raw)
    }

    /// The word the atomic of the feed keeps.
    #[inline]
    pub(crate) const fn raw(self) -> u64 {
        self.0
    }

    /// The version after which the walk keeps the rows changed; none for « never ».
    #[inline]
    pub(crate) fn since(self) -> Option<WorldVersion> {
        (self != Self::NEVER).then_some(WorldVersion(self.0))
    }

    /// The older of `a` and `b`: « never » when either is, the older version otherwise.
    pub(crate) fn older(a: Self, b: Self) -> Self {
        match (a.since(), b.since()) {
            (Some(a), Some(b)) => Self::at(a.min(b)),
            _ => Self::NEVER,
        }
    }

    /// Whether a run published after `self` starts no later than one published after `other`:
    /// « never » starts before every version, and is no later than itself.
    #[inline]
    pub(crate) fn no_later_than(self, other: Self) -> bool {
        Self::older(self, other) == self
    }

    /// The newer of `cursor` and `held`, the version a reader holds everything up to, when it holds
    /// one; « never » stays, a complete publication being read whole.
    #[inline]
    pub(crate) fn not_before(self, held: Option<Self>) -> Self {
        match held {
            Some(held) if self.no_later_than(held) && self != Self::NEVER => held,
            _ => self,
        }
    }

    /// `cursor` merged into `held`, a resume that may wait already: the older of both, by
    /// `older`, or `cursor` alone.
    #[inline]
    pub(crate) fn merge(held: Option<Self>, cursor: Self) -> Self {
        held.map_or(cursor, |held| Self::older(held, cursor))
    }
}

/// The case of one part: the records of its blocks, those of the display sets apart, and the
/// rows it published sheared. The first case holds, at its head, the disappearances and the
/// exits by removal the plan read (`notices` of its transforms, `set_notices` of its sets, counted
/// for a round of cases of one lane).
pub(crate) struct PartCase {
    transforms: CaseLanes,
    sets: CaseLanes,
    sheared: u64,
    notices: usize,
    set_notices: usize,
}

impl PartCase {
    /// An empty case, under `account`.
    fn new(account: MemoryAccount) -> Self {
        Self {
            transforms: CaseLanes::new(FrameBuffer::new(account, 0)),
            sets: CaseLanes::new(FrameBuffer::new(account, 0)),
            sheared: 0,
            notices: 0,
            set_notices: 0,
        }
    }

    /// Empties the case for its part, its capacity kept.
    #[inline]
    fn restart(&mut self) {
        self.transforms.restart();
        self.sets.restart();
        self.sheared = 0;
        self.notices = 0;
        self.set_notices = 0;
    }

    /// Hands the case over to `publication`: each family that holds a record exchanged against
    /// one lane, a spare of `reserves` past the highest mark of the slot, after the lanes of
    /// `pieces` it filled before; what the step wrote noted in `wrote`, the rows published sheared
    /// counted, then the case emptied.
    ///
    /// # Errors
    ///
    /// `task.output_busy`: a lane of `pieces` still borrowed, a fault of construction.
    #[inline]
    fn hand_to(
        &mut self,
        publication: &mut SlotPublication,
        (reserves, pieces): (&mut PublishReserves, &Pieces),
        wrote: &mut StepWrote,
    ) -> Result<(), OutputError> {
        hand_family(
            (&mut self.transforms, &pieces.transforms),
            (publication.transforms_mut(), &mut reserves.transforms),
            &mut wrote.transforms,
        )?;
        hand_family(
            (&mut self.sets, &pieces.sets),
            (publication.sets_mut(), &mut reserves.sets),
            &mut wrote.sets,
        )?;
        publication.count_sheared(self.sheared);
        self.restart();
        Ok(())
    }

    /// Raises each buffer of the case, emptied, below the room of its family in `reserves`, so
    /// that a part which writes again after empty steps never grows its case in the walk. When
    /// a mark of the reserves rose only: a case is never shrunk nor freed in a step; one past
    /// the room gives its buffer to a lane at its next exchange, which the trim of the lot of
    /// service reaches.
    #[cold]
    #[inline(never)]
    fn raise_to(&mut self, reserves: &PublishReserves) {
        raise_buffer(&mut self.transforms.open, reserves.transforms.room());
        raise_buffer(&mut self.sets.open, reserves.sets.room());
    }

    /// `raise_to` for a case past the parts of the round: a buffer never used is not made.
    fn raise_used_to(&mut self, reserves: &PublishReserves) {
        raise_used(&mut self.transforms.open, reserves.transforms.room());
        raise_used(&mut self.sets.open, reserves.sets.room());
    }
}

/// Hands `case`, one family of a case, over to the lanes `lanes` of a slot: the lanes of `pieces` it
/// filled, then the one it wrote last, exchanged against `reserve`. Past the lanes a step writes,
/// which the slot keeps, that last one is exchanged against a lane of `pieces` too.
#[inline]
fn hand_family(
    (case, pieces): (&mut CaseLanes, &PieceList),
    (lanes, reserve): (&mut Lanes, &mut LaneReserve<TransformRecord>),
    wrote: &mut FamilyWrote,
) -> Result<(), OutputError> {
    if case.open.is_empty() {
        return Ok(());
    }
    wrote.lanes += 1;
    if wrote.lanes > reserve.marks().width && !pieces.is_empty() {
        case.go_on(pieces);
    }
    case.each_filled(pieces, |lane| {
        wrote.need = wrote.need.max(lane.len());
        lanes.family_mut().take_piece(lane);
    })?;
    if !case.open.is_empty() {
        wrote.need = wrote.need.max(case.open.len());
        lanes.exchange_reserved(&mut case.open, reserve);
    }
    Ok(())
}

/// Makes `buffer`, empty, again at `room` when it holds less, unless it was never used.
fn raise_used(buffer: &mut FrameBuffer<TransformRecord>, room: usize) {
    if buffer.capacity() > 0 {
        raise_buffer(buffer, room);
    }
}

/// Makes `buffer`, empty, again at `room` when it holds less.
fn raise_buffer(buffer: &mut FrameBuffer<TransformRecord>, room: usize) {
    if buffer.capacity() < room {
        *buffer = FrameBuffer::new(buffer.account(), room);
    }
}

/// The lanes the publication of the steps of a track keeps ready, by family
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md` `010-reglages.md` A71):
/// made ahead at the room the cases reached, they go round between the cases, the slots and
/// the consumers, so that a slot which holds more steps than it ever did takes a spare instead of
/// making a lane in the step, and a case never gets back a buffer smaller than what it wrote.
/// Carried by the input of the lots of the track (`TrackLot`): node 10 of each step marks it, the
/// trim of the lot of service (node S5) brings it down, off the steps.
#[derive(Default)]
pub(crate) struct PublishReserves {
    transforms: LaneReserve<TransformRecord>,
    sets: LaneReserve<TransformRecord>,
    /// Those of the channels the systems of the modules write.
    channels: ChannelsReserve,
    /// The lanes the next step that says again what a late view missed goes on in: filled at the
    /// launch of its lot (`ready_pieces`), lent to the feed by its node 1 (`PublishFeed::rejoin`),
    /// given back by its node 10 (`PublishFeed::give_pieces`).
    pieces: Pieces,
    /// Whether a mark rose, or a slot held lanes of a peak, since it was last asked
    /// (`take_moved`).
    moved: bool,
}

impl PublishReserves {
    /// Marks the reserve of the placements as a step of one lane of `records` records does, and
    /// makes its spares.
    #[cfg(test)]
    pub(crate) fn mark_placements(&mut self, records: usize, account: MemoryAccount) {
        self.transforms.note_step(1, records, account);
        let _made = self.transforms.fill(1);
    }

    /// The families a step marked, which the trim brings (`FrameSlot::trim_measured`).
    #[inline]
    pub(crate) fn reserved(&self) -> Reserved {
        Reserved {
            transforms: self.transforms.marked(),
            sets: self.sets.marked(),
            channels: !self.channels.is_empty(),
        }
    }

    /// Follows the ring of the track (`LaneReserve::follow_ring`), each family by the shape the
    /// slots added since were made with, the backlogs it may hold at once
    /// (`LaneReserve::follow_backlogs`); then takes back from each free slot the lanes of a backlog
    /// already read (`LaneFamily::give_idle_lanes`), so that the next backlog finds them whatever
    /// slot it falls in. At the launch of each lot of steps, and of each lot of service that trims.
    /// Moves and counts only: nothing allocated nor freed; one comparison per family of a free
    /// slot without such a lane. The lanes made ready for a step that never came (its lot cut short)
    /// go back first.
    #[inline]
    pub(crate) fn follow_ring(&mut self, ring: &mut FrameRing) {
        if self.holds_pieces() {
            self.pieces.give_back(&mut self.transforms, &mut self.sets);
        }
        let (transforms, sets) = ring.born_past(self.transforms.slots());
        let (slots, backlogs) = (ring.slots(), ring.deep_backlogs());
        self.transforms.follow_ring(slots, transforms);
        self.sets.follow_ring(slots, sets);
        self.channels.follow_ring(slots, backlogs);
        let ahead = ring.ahead_mut();
        self.transforms.follow_backlogs(backlogs, &mut ahead.0);
        self.sets.follow_backlogs(backlogs, &mut ahead.1);
        ring.note_backlogs(self.transforms.backlogs());
        for slot in ring.free_mut() {
            let publication = slot.publication_mut();
            publication
                .transforms_mut()
                .family_mut()
                .give_idle_lanes(&mut self.transforms);
            publication
                .sets_mut()
                .family_mut()
                .give_idle_lanes(&mut self.sets);
            self.channels.take_idle(publication.channels_mut());
        }
    }

    /// Makes the lanes a consumer took from `slot` and gave none for, those of the placements and
    /// of each channel (`LaneFamily::make_missing`), at the launch of the lot that writes in it.
    #[inline]
    pub(crate) fn make_missing(&mut self, slot: &mut FrameSlot) {
        let publication = slot.publication_mut();
        let transforms = publication.transforms_mut().family_mut();
        transforms.make_missing(&mut self.transforms);
        let sets = publication.sets_mut().family_mut();
        sets.make_missing(&mut self.sets);
        self.channels.make_missing(publication.channels_mut());
    }

    /// Lanes for `steps` more steps in `slot`, by family and by channel, at their room
    /// (`LaneFamily::make_ready`): before a lot leaves while a view is late, which keeps the lanes
    /// of the slots it has not read. Off the steps.
    pub(crate) fn make_ready(&mut self, slot: &mut FrameSlot, steps: usize) {
        let publication = slot.publication_mut();
        let transforms = publication.transforms_mut().family_mut();
        transforms.make_ready(&mut self.transforms, steps);
        let sets = publication.sets_mut().family_mut();
        sets.make_ready(&mut self.sets, steps);
        self.channels.make_ready(publication.channels_mut(), steps);
    }

    /// The lanes the step of a lot of `steps` steps in `slot` that says again what a late view
    /// missed will go on in, by family, and their room in the slot. Such a step says no more than the
    /// steps the view did not read, `missed` records (`FrameRing::records_not_read`), and those of
    /// its own lot. A case takes a lane once its own is full: the lanes those records fill are
    /// enough, whatever part writes them, with one for each part past the lanes a step writes, since
    /// more parts hold a record in what several steps said. Those `feed` still holds, for want of a
    /// step that published, first. None at no room (a trim gave everything back): the step that
    /// writes raises the marks. Off the steps, before the lot leaves.
    pub(crate) fn ready_pieces(
        &mut self,
        slot: &mut FrameSlot,
        ([transforms, sets], steps): ([usize; FAMILIES], usize),
        feed: Option<&PublishFeed>,
        room: &mut PublicationRoom,
    ) {
        let mut parts = 0;
        if let Some(feed) = feed {
            feed.take_pieces(self);
            parts = feed.last_parts.load(Ordering::Relaxed) as usize;
        }
        for (missed, family, reserve, pieces) in [
            (
                transforms,
                Family::Transforms,
                &mut self.transforms,
                &mut self.pieces.transforms,
            ),
            (sets, Family::Sets, &mut self.sets, &mut self.pieces.sets),
        ] {
            if reserve.room() == 0 {
                continue;
            }
            let lanes = family.of(slot).family_mut();
            let held = missed.saturating_add(lanes.records());
            let width = reserve.marks().width;
            let wanted = held
                .div_ceil(reserve.room())
                .saturating_add(steps.saturating_mul(width))
                .saturating_add(parts.saturating_sub(width));
            pieces.fill(wanted, reserve);
        }
        let pieces = [self.pieces.transforms.len(), self.pieces.sets.len()];
        slot.publication_mut().ready_pieces(pieces, room);
    }

    /// Whether lanes wait for a step that says again what a late view missed.
    #[inline]
    pub(crate) fn holds_pieces(&self) -> bool {
        !self.pieces.is_empty()
    }

    /// Makes, in `room`, the room of the joins `slot`, one a late view joins `steps` more steps
    /// to, will need: a vector for each family of the placements that will be short
    /// (`hold_lanes_room`), and those of the channels (`ChannelsReserve::hold_join_room`).
    /// At the launch of a lot, off the steps (`FrameRing::ready_joins`).
    pub(crate) fn hold_join_room(
        &mut self,
        slot: &mut FrameSlot,
        steps: usize,
        room: &mut PublicationRoom,
    ) {
        self.hold_lanes_room(slot, steps, room);
        self.channels
            .hold_join_room(slot.publication_mut().channels_mut(), steps, room);
    }

    /// The part of `hold_join_room` for the placements: a vector for each family that will be short
    /// (`LaneFamily::room_wanted`), the lanes of a step that says again counted.
    pub(crate) fn hold_lanes_room(
        &self,
        slot: &FrameSlot,
        steps: usize,
        room: &mut PublicationRoom,
    ) {
        let (publication, round) = (slot.publication(), room.round);
        for (lanes, reserve, pieces, room) in [
            (
                publication.transforms(),
                &self.transforms,
                &self.pieces.transforms,
                &mut room.transforms,
            ),
            (
                publication.sets(),
                &self.sets,
                &self.pieces.sets,
                &mut room.sets,
            ),
        ] {
            if let Some(total) = lanes.family().room_wanted(reserve, steps, pieces.len()) {
                hold_in(room, total, 1, round);
            }
        }
    }

    /// Whether the memory it keeps is to be watched: a mark rose, or a slot held lanes of a peak
    /// a trim did not reach, since the last call. Two tests of a flag.
    #[inline]
    pub(crate) fn take_moved(&mut self) -> bool {
        core::mem::take(&mut self.moved) | self.channels.take_moved()
    }

    /// Opens a window: what its steps need is noted anew, by family
    /// (`LaneReserve::open_window`).
    pub(crate) fn open_window(&mut self) {
        self.transforms.open_window();
        self.sets.open_window();
        self.channels.open_window();
    }

    /// What the window under way says of the memory of every family, at its end only: one look per
    /// family.
    pub(crate) fn window_bytes(&self) -> WindowBytes {
        let mut bytes = self.transforms.window_bytes();
        bytes.add(self.sets.window_bytes());
        bytes.add(self.channels.window_bytes());
        bytes
    }

    /// The trim of the lot of service, node S5, off the steps
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md`
    /// `010-reglages.md` A71): the free slots it trimmed keep `transforms` and `sets`
    /// (`FrameSlot::trim_measured`: the part `frame.pipeline.trim_keep_permille` keeps of what
    /// their last lots needed, or of their room; none for a family no slot measured). For each
    /// family measured, its marks come down to that part (`LaneReserve::lower_marks`), the lanes of
    /// each slot of `slots` are brought to them (`LaneFamily::bring_to`), the spares last
    /// (`LaneReserve::settle_spares`), then the cases of the publication `feed` the track last
    /// published by (`PublishFeed::bring_cases`); a family no slot measured comes down to the share
    /// `keep_permille` of the need its steps marked (`LaneReserve::unmeasured`), at 0 to nothing,
    /// its lanes brought to the marks all the same, so that no step raises one because of a trim; a
    /// family no step marked is left as it is. After a peak (`after_peak`), each family comes down
    /// to what the window saw instead (`LaneReserve::kept_after_peak`): the last lot of a slot may
    /// be the peak itself. And each slot is given the shape the families its consumers give it must
    /// have now. Every buffer the trim gives up, shrinks or makes, here, never in a step; those it
    /// gives up wait in `take_gone`. What was freed and made.
    pub(crate) fn trim(
        &mut self,
        (transforms, sets): (Option<KeptLanes>, Option<KeptLanes>),
        (keep_permille, after_peak): (u32, bool),
        slots: &mut [FrameSlot],
        feed: Option<&PublishFeed>,
    ) -> TrimBytes {
        let mut bytes = TrimBytes::default();
        if let Some(feed) = feed.filter(|feed| !feed.rejoins()) {
            feed.take_pieces(self);
        }
        for (reserve, kept, family, pieces) in [
            (
                &mut self.transforms,
                transforms,
                Family::Transforms,
                &mut self.pieces.transforms,
            ),
            (&mut self.sets, sets, Family::Sets, &mut self.pieces.sets),
        ] {
            if !reserve.marked() {
                continue;
            }
            let kept = if after_peak {
                Some(reserve.kept_after_peak(keep_permille))
            } else {
                kept
            };
            reserve.begin_trim(kept, slots.len(), keep_permille);
            for lane in pieces.drain() {
                bytes.freed = bytes.freed.saturating_add(reserve.take_back_or_free(lane));
            }
            for slot in slots.iter_mut() {
                bytes.add(family.of(slot).family_mut().bring_to(reserve));
            }
            bytes.add(reserve.settle_spares());
        }
        bytes.add(self.channels.trim(slots, keep_permille, after_peak));
        if let Some(feed) = feed {
            bytes.add(feed.bring_cases(self));
            feed.rounds().post_rooms(&self.channels);
        }
        if self.transforms.marked() {
            for slot in slots {
                let shape = self.transforms.shape(slot.capacity());
                slot.publication_mut()
                    .transforms_mut()
                    .family_mut()
                    .set_shape(shape);
            }
        }
        bytes
    }

    /// Moves the buffers its trims gave up, whose room the bytes of `trim` count, into `gone`:
    /// freed where they fall.
    pub(crate) fn take_gone(&mut self, gone: &mut GoneLanes) {
        self.transforms.take_gone(gone);
        self.sets.take_gone(gone);
        self.channels.take_gone(gone);
    }
}

/// One family of the lanes of a slot, as the trim walks them.
#[derive(Clone, Copy)]
enum Family {
    Transforms,
    Sets,
}

impl Family {
    /// The lanes of this family of `slot`.
    fn of(self, slot: &mut FrameSlot) -> &mut Lanes {
        match self {
            Self::Transforms => slot.publication_mut().transforms_mut(),
            Self::Sets => slot.publication_mut().sets_mut(),
        }
    }
}

/// What one family of a step wrote: the cases that held a record, and the most records one of their
/// lanes held.
#[derive(Clone, Copy, Default)]
struct FamilyWrote {
    lanes: usize,
    need: usize,
}

impl FamilyWrote {
    /// What the marks of `reserve` are raised by: nothing past them for a round `pieces` covered,
    /// whose lanes hold what several steps said, more of them and longer than those of one step.
    #[inline]
    fn to_mark(self, pieces: &PieceList, reserve: &LaneReserve<TransformRecord>) -> Self {
        if !pieces.covers_round() {
            return self;
        }
        let marks = reserve.marks();
        Self {
            lanes: self.lanes.min(marks.width),
            need: self.need.min(marks.need),
        }
    }
}

/// What a step wrote, by family.
#[derive(Clone, Copy, Default)]
struct StepWrote {
    transforms: FamilyWrote,
    sets: FamilyWrote,
}

/// What nodes 1, 9 and 10 of the graph of a step share: the settings node 1 hands node 9, under
/// a generation; the cases node 9 writes by part, which node 10 exchanges, the first headed by
/// the disappearances and the exits by removal its plan read; the version node 9
/// planned to publish, which node 10 makes the version published once the records are in the
/// slot. Made by the template, one per graph: not a datum of the game.
pub(crate) struct PublishFeed {
    policy: PublishPolicy,
    /// Raised by node 1 after it posted new values: the plan reads them only when it moved.
    generation: AtomicU64,
    /// `ecs.spatial.shear_tolerance`, as the bits of an `f64`.
    tolerance: AtomicU64,
    /// `frame.publish.threads`.
    threads: AtomicU32,
    /// `frame.publish.reserve_ticks`, `RESERVE_AUTO` for its rule `auto`.
    reserve_ticks: AtomicU32,
    /// Under `PublishPolicy::LastOfLot`: whether the step is the last of its lot.
    last_of_lot: AtomicBool,
    /// Where the next step that publishes starts from for a late view (`rejoin`); « never » when
    /// none is late.
    rejoin: AtomicU64,
    /// The lanes the cases of the step of `rejoin` go on in once full; none otherwise.
    pieces: AtomicRefCell<Pieces>,
    /// One past the highest version of the copies of the world node 1 read at; 0 while it never
    /// read them, so that the version 0 is never taken for « read ».
    read_through: AtomicU64,
    /// The records of the step, by part; the first case headed by the disappearances and the
    /// exits by removal the plan read in the structure log.
    output: BlockOutput<PartCase>,
    /// The version node 9 planned to publish at.
    planned: AtomicU64,
    /// The parts of the last round handed over: the cases a plan of the track writes, which the
    /// trim of the lot of service raises to the room; those past them it only gives back down
    /// (`bring_cases`).
    last_parts: AtomicU32,
    /// What the round planned is (`ROUND_COMPLETE`, `ROUND_CARRIES`): one word node 10 reads
    /// once.
    round: AtomicU32,
    /// The entities whose jump a round never handed over published (by their index): the walk
    /// cleared their bit, so the round handed over next carries their jump. Grown only after a
    /// fault.
    carried: AtomicRefCell<FrameBuffer<u32>>,
    /// The cursor (`PublishCursor`): the version of the last publication handed over, what the
    /// next walk keeps the rows changed after.
    published: AtomicU64,
    /// Whether the feed has taken no resume yet: the first it takes is its cursor. A feed is
    /// born « never » with its graph; the graph of steps that takes the place of another for the
    /// same world goes on with the run of the one before, from the resume the conductor gives
    /// it
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A21.4 (c), A38.1). Every later resume is merged by
    /// `PublishCursor::older`.
    fresh: AtomicBool,
    /// The account the room of the cases is counted under, given back when the feed falls.
    account: MemoryAccount,
    /// The cursor of the channels the systems of the modules write, and its rounds
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A57.6).
    rounds: ChannelRounds,
}

/// Fixed (format): the bit of the word of a round that says it is a complete publication,
/// which node 10 marks in its step.
const ROUND_COMPLETE: u32 = 1 << 0;

/// Fixed (format): the bit of the word of a round that says it carries the jumps of a round
/// never handed over.
const ROUND_CARRIES: u32 = 1 << 1;

/// Fixed (format): `frame.publish.reserve_ticks` empty, its rule `auto`, as the atomic of the
/// feed holds it: no count of steps a slot holds reaches it.
const RESERVE_AUTO: u32 = u32::MAX;

impl PublishFeed {
    /// The feed of a graph whose steps publish under `policy`, its `cases` cases made once
    /// and counted under `account`: never grown. The room is taken even when the world never
    /// publishes: a fixed reserve, off the frame; the records of the cases grow only by
    /// publishing.
    fn new(policy: PublishPolicy, cases: NonZeroU32, account: MemoryAccount) -> Self {
        let output = BlockOutput::with_capacity(cases.get(), || PartCase::new(account));
        account.block_taken(output.room());
        Self {
            policy,
            generation: AtomicU64::new(0),
            tolerance: AtomicU64::new(EcsSpatialSettings::default().shear_tolerance.to_bits()),
            // Never published under: node 1 reads the copy before the first plan, or the step
            // fails.
            threads: AtomicU32::new(publish_threads(None, None, None)),
            reserve_ticks: AtomicU32::new(RESERVE_AUTO),
            last_of_lot: AtomicBool::new(false),
            read_through: AtomicU64::new(0),
            output,
            planned: AtomicU64::new(0),
            last_parts: AtomicU32::new(0),
            round: AtomicU32::new(0),
            carried: AtomicRefCell::new(FrameBuffer::new(account, 0)),
            published: AtomicU64::new(PublishCursor::NEVER.raw()),
            rejoin: AtomicU64::new(PublishCursor::NEVER.raw()),
            pieces: AtomicRefCell::new(Pieces::default()),
            fresh: AtomicBool::new(true),
            account,
            rounds: ChannelRounds::new(FramePipelineSettings::default().trim_keep_permille),
        }
    }

    /// The cursor of the channels and its rounds.
    #[inline]
    pub(crate) fn rounds(&self) -> &ChannelRounds {
        &self.rounds
    }

    /// The cursor of the publication.
    #[inline]
    pub(crate) fn cursor(&self) -> PublishCursor {
        PublishCursor::of_raw(self.published.load(Ordering::Relaxed))
    }

    /// Moves the cursor of the publication to `cursor`.
    #[inline]
    fn move_cursor(&self, cursor: PublishCursor) {
        self.published.store(cursor.raw(), Ordering::Relaxed);
    }

    /// Node 1, at the first step of a lot that carries a resume (`TrackLot::add_resume`): a run of
    /// publications broken, which the conductor repairs
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A21.4). The next walk keeps the rows changed after `resume`, or every placed
    /// row for « never ». Merged with the cursor by `PublishCursor::older`, so that a complete
    /// publication waiting is never lost; taken as it is by a feed that took none yet, whose «
    /// never » is that of its birth. Never on a lot without a resume.
    #[cold]
    #[inline(never)]
    pub(crate) fn resume(&self, resume: PublishCursor) {
        let fresh = self.fresh.swap(false, Ordering::Relaxed);
        let cursor = if fresh {
            resume
        } else {
            PublishCursor::older(self.cursor(), resume)
        };
        self.move_cursor(cursor);
        // The cursor of the channels follows the same resume
        // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
        // A57.6 (b)).
        self.rounds.resume(resume, fresh);
    }

    /// Node 1 of a step played again: the next walk keeps the rows changed after `resume`, whatever
    /// this feed published before, which the graph of the steps went on from.
    #[cfg(feature = "rollback")]
    #[cold]
    #[inline(never)]
    pub(crate) fn start_from(&self, resume: PublishCursor) {
        self.fresh.store(true, Ordering::Relaxed);
        self.resume(resume);
    }

    /// Node 1, at one of the last steps of a lot that leaves while a view is late
    /// (`TrackLot::set_rejoin`): the next walk keeps the rows changed after `since`, what the steps
    /// that wait for the view were published after, so that it says all they said
    /// (`FrameSlot::fold`). Kept for the next step whose types moved (`plan_at`): while nothing
    /// changes, nothing is said again. The cursor of the channels stays: their values all reach the
    /// view, once. It publishes what several steps did: its cases, once full, go on in the lanes
    /// `reserves` holds for it (`PublishReserves::ready_pieces`), exchanged against those here.
    #[inline]
    pub(crate) fn rejoin(&self, since: PublishCursor, reserves: &mut PublishReserves) {
        self.rejoin.store(since.raw(), Ordering::Relaxed);
        // An exclusive node: no part holds them, or the cases grow.
        if let Ok(mut pieces) = self.pieces.try_borrow_mut() {
            core::mem::swap(&mut *pieces, &mut reserves.pieces);
        }
    }

    /// Whether a step that says again what a late view missed is still to come.
    pub(crate) fn rejoins(&self) -> bool {
        PublishCursor::of_raw(self.rejoin.load(Ordering::Relaxed)) != PublishCursor::NEVER
    }

    /// Gives the lanes a step did not take back to `reserves` (`give_pieces`), between two lots: the
    /// launch of the next lot of a late view, and the trim. The round of a step that failed keeps
    /// its records in them: thrown first, so that the jumps it published are carried.
    pub(crate) fn take_pieces(&self, reserves: &mut PublishReserves) {
        if self.pieces().is_ok_and(|pieces| pieces.is_empty()) {
            return;
        }
        let left = self.output.cases();
        if left == 0 || self.throw_round(left).is_ok() {
            self.give_pieces(reserves);
        }
    }

    /// Gives the lanes the cases did not take back to `reserves`: node 10 once the round is handed
    /// over, and `take_pieces`. One test without any. Moves only, nothing allocated nor freed.
    #[inline]
    fn give_pieces(&self, reserves: &mut PublishReserves) {
        let Ok(mut pieces) = self.pieces.try_borrow_mut() else {
            return;
        };
        if pieces.is_empty() {
            return;
        }
        pieces.give_back(&mut reserves.transforms, &mut reserves.sets);
        // Lanes made past the spares, by a delay longer than they cover: watched as a peak.
        reserves.moved |= !pieces.is_empty();
        if reserves.pieces.is_empty() {
            core::mem::swap(&mut *pieces, &mut reserves.pieces);
        }
    }

    /// The lanes of `rejoin`, for the parts of a round to share.
    fn pieces(&self) -> Result<AtomicRef<'_, Pieces>, OutputError> {
        self.pieces.try_borrow().map_err(|_| OutputError::Busy)
    }

    /// The cursor a step that publishes starts from, `cursor` being that of the feed: moved back to
    /// the one a late view asks (`rejoin`), spent. One read otherwise.
    #[inline]
    fn rejoined(&self, cursor: PublishCursor) -> PublishCursor {
        let asked = PublishCursor::of_raw(self.rejoin.load(Ordering::Relaxed));
        if asked == PublishCursor::NEVER {
            return cursor;
        }
        self.rejoin
            .store(PublishCursor::NEVER.raw(), Ordering::Relaxed);
        let from = PublishCursor::older(cursor, asked);
        self.move_cursor(from);
        from
    }

    /// Node 1, after the version due at the step is applied: notes whether the step is the last
    /// of its lot (`ticks_left`, the steps of the lot from this one, under
    /// `PublishPolicy::LastOfLot` only), opens the step to the writers of the channels when the
    /// lot has a slot (`slot`) and the step publishes (`ChannelRounds::follow`), then reads the
    /// tolerance of the shear and the threads in the copies of `world` when they changed since
    /// its last read, or when it never read them, and posts them. A step where nothing changed
    /// costs two atomic reads (the version of the copies, and that of the last read), the store of
    /// the word of the channels, and one store under `PublishPolicy::LastOfLot`.
    ///
    /// # Errors
    ///
    /// `frame.publish_settings_missing`: the world holds no copy of `frame.publish`, a fault of
    /// its construction; nothing is posted, nor noted read, and the step fails.
    #[inline]
    pub(crate) fn follow(
        &self,
        world: &World,
        ticks_left: u32,
        slot: bool,
    ) -> Result<(), TaskFault> {
        let last = ticks_left == 1;
        if self.policy == PublishPolicy::LastOfLot {
            self.last_of_lot.store(last, Ordering::Relaxed);
        }
        self.rounds
            .follow(slot, self.policy == PublishPolicy::EveryStep || last);
        let changed = world.settings_changed_at().0;
        if changed < self.read_through.load(Ordering::Relaxed) {
            return Ok(());
        }
        self.read_settings(world, changed)
    }

    /// The cold path of `follow`: the two settings read in the copies of `world`, posted. The
    /// default of the threads is derived from facts the world does not hold: without its copy,
    /// a fault, never a value made up; the tolerance of the shear keeps its fixed default.
    #[cold]
    #[inline(never)]
    fn read_settings(&self, world: &World, changed: u64) -> Result<(), TaskFault> {
        // An exclusive node holds the world: its copies are never borrowed elsewhere.
        let tolerance = world.spatial_rules().unwrap_or_default().shear_tolerance;
        let (threads, reserve_ticks) = read_copy(world, FramePublishSettings::DECL, |copy| {
            t3dd_reflect::value_as::<FramePublishSettings>(copy)
                .map(|values| (values.threads, values.reserve_ticks))
        })
        .ok_or(TaskFault {
            code: super::codes::PUBLISH_SETTINGS_MISSING,
        })?;
        // What the writers of the channels keep of the room of their head case after a trim: the
        // share the trim of the lot of service keeps of the lanes
        // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
        // A57.10), its declared default where the world holds no copy.
        self.rounds.post_trim_keep(trim_keep_permille(world));
        self.tolerance.store(tolerance.to_bits(), Ordering::Relaxed);
        self.threads.store(threads, Ordering::Relaxed);
        self.reserve_ticks.store(
            reserve_ticks.map_or(RESERVE_AUTO, |ticks| ticks.min(RESERVE_AUTO - 1)),
            Ordering::Relaxed,
        );
        self.read_through
            .store(changed.saturating_add(1), Ordering::Relaxed);
        self.generation.fetch_add(1, Ordering::Release);
        Ok(())
    }

    /// Node 10 of the step whose versions are `step`: exchanges the cases node 9 wrote at this
    /// step against the lanes of `slot`, in the order of the parts, the first headed by its
    /// notices, each case that holds a record one lane of its family, counts the rows published
    /// sheared, marks the step « complete » when the round is a complete publication, even
    /// without a record, and moves the cursor to the version planned. A step where node 9
    /// planned nothing costs one atomic read. Without a slot, the records are thrown and the
    /// version published stays: the next publication gives them again. So are the records of a
    /// step that failed after its node 9 and never reached its node 10: planned out of `step`,
    /// they are never handed over. The jumps a thrown round published are carried to the round
    /// handed over next, whose walk finds their bit cleared. Returns the rows of the round
    /// handed over published sheared: none for a round not handed over.
    ///
    /// # Errors
    ///
    /// `task.output_busy`: a case, or the jumps carried, still borrowed, a fault of
    /// construction.
    ///
    /// Then the channels of the modules (`ChannelRounds::hand_over`): with the step open, the
    /// cases of each writer whose round is of the step, exchanged against the lanes of their
    /// channel in the slot, and the cursor of the channels moved; a step not open reads one word.
    #[inline]
    pub(crate) fn hand_over(
        &self,
        mut slot: Option<&mut FrameSlot>,
        step: Option<VersionRange>,
        reserves: &mut PublishReserves,
    ) -> Result<u64, OutputError> {
        let before = self.cursor();
        let (sheared, placed) = self.hand_placements(slot.as_deref_mut(), step, reserves)?;
        let spare_steps = slot
            .as_deref()
            .map_or(0, |slot| self.spare_steps(slot.capacity()));
        let channels = self.rounds.hand_over(
            slot.as_deref_mut(),
            step,
            (&mut reserves.channels, spare_steps),
        );
        // The slot holds every change after the oldest cursor of its rounds, up to this one:
        // what a stage that may skip reads to know whether it goes on from where it was. Noted
        // once, through the older of the cursors of the placements and of the channels, so that a
        // resume read from the slot is never later than what the channels published
        // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` A58.13).
        // An `after` « never » says a complete publication to the stages that read the
        // slot: it is noted only when the placements are complete too, never for the repair of a
        // channel alone after a loss.
        let placements_complete = placed.is_some_and(|(_, complete)| complete);
        let noted = match channels {
            Some((channels_before, channels_after)) => {
                let after = if channels_before == PublishCursor::NEVER && !placements_complete {
                    before
                } else {
                    PublishCursor::older(before, channels_before)
                };
                Some((after, PublishCursor::older(self.cursor(), channels_after)))
            }
            None => placed.map(|(through, _)| (before, through)),
        };
        if let (Some((after, through)), Some(slot)) = (noted, slot) {
            let publication = slot.publication_mut();
            publication.note_published(after, through);
            if placed.is_some() {
                publication.note_placements(before);
            }
        }
        Ok(sheared)
    }

    /// The placements part of `hand_over`: the rows published sheared, and the cursor the
    /// placements published through when they handed a round over, and whether it was a
    /// complete publication, for the slot to note.
    #[inline]
    fn hand_placements(
        &self,
        slot: Option<&mut FrameSlot>,
        step: Option<VersionRange>,
        reserves: &mut PublishReserves,
    ) -> Result<(u64, Option<(PublishCursor, bool)>), OutputError> {
        let parts = self.output.cases();
        if parts == 0 {
            return Ok((0, None));
        }
        self.last_parts.store(parts, Ordering::Relaxed);
        let planned = WorldVersion(self.planned.load(Ordering::Relaxed));
        let Some(slot) = slot.filter(|_| step.is_some_and(|step| step.contains(planned))) else {
            // Nothing given, the cursor where it was; the round closed.
            self.throw_round(parts)?;
            return Ok((0, None));
        };
        let round = self.round.load(Ordering::Relaxed);
        let mut carried = if round & ROUND_CARRIES == 0 {
            None
        } else {
            Some(self.sorted_carried()?)
        };
        if let Some(carried) = carried.as_deref() {
            self.give_carried_jumps(carried, parts)?;
        }
        // The most lanes a slot holds, one step of each family per step of its index; the spares
        // kept, the steps past the one a slot started again keeps.
        let steps = slot.capacity();
        let spare_steps = self.spare_steps(steps);
        {
            let publication = slot.publication_mut();
            publication
                .transforms_mut()
                .family_mut()
                .settle(&mut reserves.transforms, steps);
            publication
                .sets_mut()
                .family_mut()
                .settle(&mut reserves.sets, steps);
        }
        let mut sheared = 0_u64;
        let mut wrote = StepWrote::default();
        {
            let pieces = self.pieces()?;
            for part in 0..parts {
                self.output.write(part, |case| {
                    sheared = sheared.saturating_add(case.sheared);
                    case.hand_to(slot.publication_mut(), (reserves, &pieces), &mut wrote)
                })??;
            }
            wrote.transforms = wrote
                .transforms
                .to_mark(&pieces.transforms, &reserves.transforms);
            wrote.sets = wrote.sets.to_mark(&pieces.sets, &reserves.sets);
        }
        self.give_pieces(reserves);
        reserves
            .transforms
            .note_step(wrote.transforms.lanes, wrote.transforms.need, self.account);
        reserves
            .sets
            .note_step(wrote.sets.lanes, wrote.sets.need, self.account);
        // A mark moved: the spares made again, and the cases of the round raised to the room,
        // before the round closes; a case not raised is counted, never a fault of the step.
        let made = reserves.transforms.fill(spare_steps) | reserves.sets.fill(spare_steps);
        reserves.moved |=
            made | reserves.transforms.take_left_rose() | reserves.sets.take_left_rose();
        if made {
            reserves
                .pieces
                .transforms
                .hold(reserves.transforms.most_pieces());
            reserves.pieces.sets.hold(reserves.sets.most_pieces());
            reserves.pieces.transforms.raise(reserves.transforms.room());
            reserves.pieces.sets.raise(reserves.sets.room());
            let raised = self.raise_cases(reserves, parts);
            // A case still borrowed is a fault of construction: the step goes on, such a case
            // grows in a walk later at worst.
            debug_assert!(raised.is_ok(), "a case of the round still borrowed");
        }
        // The jumps carried are in the slot: the next round carries none.
        if let Some(carried) = carried.as_mut() {
            carried.recycle();
        }
        // The round is over: the next step that plans nothing hands over nothing.
        self.close_round();
        let publication = slot.publication_mut();
        if round & ROUND_COMPLETE != 0 {
            publication.mark_complete();
        }
        let through = PublishCursor::at(planned);
        self.move_cursor(through);
        Ok((sheared, Some((through, round & ROUND_COMPLETE != 0))))
    }

    /// The steps of spares kept, for a slot of `steps` steps: `frame.publish.reserve_ticks`, or
    /// by its rule `auto` every step past the one a slot started again keeps, never more.
    #[inline]
    fn spare_steps(&self, steps: usize) -> usize {
        let most = steps.saturating_sub(1);
        match self.reserve_ticks.load(Ordering::Relaxed) {
            RESERVE_AUTO => most,
            set => usize::try_from(set).map_or(most, |set| set.min(most)),
        }
    }

    /// The trim of the lot of service, node S5, off the steps: the cases of the last plan, the
    /// parts it wrote, brought to the room of `reserves` (`LaneReserve::bring`), raised below it
    /// and given back down to it past twice it; the cases past them, which a plan of this many
    /// parts never writes, only given back down to the room, never made (`LaneReserve::lower`);
    /// each family only when a step marked its reserve. Nothing when a round
    /// is left open (a step that failed after node 9, whose cases the next plan throws). What
    /// was freed and made.
    pub(crate) fn bring_cases(&self, reserves: &mut PublishReserves) -> TrimBytes {
        let Reserved {
            transforms, sets, ..
        } = reserves.reserved();
        let mut bytes = TrimBytes::default();
        if self.output.cases() != 0 {
            return bytes;
        }
        let cases = self.output.capacity();
        if self.output.begin(cases).is_err() {
            return bytes;
        }
        let written = self.last_parts.load(Ordering::Relaxed);
        for part in 0..cases {
            let _brought = self.output.write(part, |case| {
                if part < written {
                    if transforms {
                        bytes.add(reserves.transforms.bring(&mut case.transforms.open));
                    }
                    if sets {
                        bytes.add(reserves.sets.bring(&mut case.sets.open));
                    }
                } else {
                    if transforms {
                        bytes.freed = bytes
                            .freed
                            .saturating_add(reserves.transforms.lower(&mut case.transforms.open));
                    }
                    if sets {
                        bytes.freed = bytes
                            .freed
                            .saturating_add(reserves.sets.lower(&mut case.sets.open));
                    }
                }
            });
        }
        self.close_round();
        bytes
    }

    /// Raises the first `parts` cases, emptied, to the room of `reserves` (`PartCase::raise_to`),
    /// and every buffer an older round used in the cases past them, so that a later round of more
    /// parts hands none over below the room. When a mark of the reserves moved only, before its
    /// round closes: the round is every case after it.
    ///
    /// # Errors
    ///
    /// `task.output_busy`: a case still borrowed, a fault of construction.
    #[cold]
    #[inline(never)]
    fn raise_cases(&self, reserves: &PublishReserves, parts: u32) -> Result<(), OutputError> {
        let cases = self.output.capacity();
        self.output.begin(cases)?;
        for part in 0..cases {
            self.output.write(part, |case| {
                if part < parts {
                    case.raise_to(reserves);
                } else {
                    case.raise_used_to(reserves);
                }
            })?;
        }
        Ok(())
    }

    /// Throws the first `parts` cases of a round never handed over, notices included: their
    /// records dropped, their capacity kept, the jumps they published carried, since the walk
    /// cleared their bit, and the round closed, so that node 10 walks no empty case after it.
    /// The cursor stays: the next publication reads the removals again from it. Whether a jump
    /// is carried. After a fault only.
    ///
    /// # Errors
    ///
    /// `task.output_busy`: a case, or the jumps carried, still borrowed: a fault of
    /// construction.
    #[cold]
    #[inline(never)]
    fn throw_round(&self, parts: u32) -> Result<bool, OutputError> {
        let (mut carried, pieces) = (self.carried_mut()?, self.pieces()?);
        let mut carry = |lane: &mut FrameBuffer<TransformRecord>| {
            for record in lane.iter() {
                if record.has(flags::TELEPORT) {
                    carried.push(record.instance);
                }
            }
        };
        for part in 0..parts {
            self.output.write(part, |case| {
                case.transforms
                    .each_filled(&pieces.transforms, &mut carry)?;
                carry(&mut case.transforms.open);
                case.restart();
                Ok(())
            })??;
        }
        self.close_round();
        Ok(!carried.is_empty())
    }

    /// Closes the round: a round of no case checks no case and passes no capacity, so that
    /// `BlockOutput::begin` never refuses it.
    #[inline]
    fn close_round(&self) {
        let closed = self.output.begin(0);
        debug_assert!(closed.is_ok(), "a round of no case is never refused");
    }

    /// Forgets the jumps carried: the rows they were carried for are not published anymore.
    /// After a fault only.
    #[cold]
    #[inline(never)]
    fn forget_carried(&self) -> Result<(), OutputError> {
        self.carried_mut()?.recycle();
        Ok(())
    }

    /// The jumps carried, sorted to be searched: for a round that carries them, after a fault
    /// only.
    #[cold]
    #[inline(never)]
    fn sorted_carried(&self) -> Result<AtomicRefMut<'_, FrameBuffer<u32>>, OutputError> {
        let mut carried = self.carried_mut()?;
        carried.sort_unstable();
        Ok(carried)
    }

    /// The jumps carried, borrowed alone: `task.output_busy` when they still are, a fault of
    /// construction, never a wait.
    #[inline]
    fn carried_mut(&self) -> Result<AtomicRefMut<'_, FrameBuffer<u32>>, OutputError> {
        self.carried.try_borrow_mut().map_err(|_| OutputError::Busy)
    }

    /// Gives the jumps `carried` (sorted indices) to the records the walk wrote in the first
    /// `parts` cases of the round, but to an index the first case says vanished: the record
    /// after its disappearance is an entry, which never slides, and the jump carried was that of
    /// the entity gone. The order of the disappearances says nothing: they are sorted to be
    /// searched. For a round that carries jumps, after a fault only: each of its cases is one lane
    /// (`Pieces::start`).
    ///
    /// # Errors
    ///
    /// `task.output_busy`: a case still borrowed, a fault of construction.
    #[cold]
    #[inline(never)]
    fn give_carried_jumps(&self, carried: &[u32], parts: u32) -> Result<(), OutputError> {
        self.output.write(0, |first| {
            let (vanished, walked) = first.transforms.open.split_at_mut(first.notices);
            vanished.sort_unstable_by_key(|record| record.instance);
            give_jumps(carried, vanished, walked);
            let vanished: &[TransformRecord] = vanished;
            give_jumps(
                carried,
                vanished,
                first.sets.open.split_at_mut(first.set_notices).1,
            );
            for part in 1..parts {
                self.output.write(part, |case| {
                    give_jumps(carried, vanished, &mut case.transforms.open);
                    give_jumps(carried, vanished, &mut case.sets.open);
                })?;
            }
            Ok(())
        })?
    }

    /// The generation of the settings node 1 posted: what the tests count the reads by.
    #[cfg(test)]
    pub(crate) fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }
}

impl Drop for PublishFeed {
    fn drop(&mut self) {
        self.account.block_given_back(self.output.room());
    }
}

/// Says once in the journal, off the frame, that a publication of `cases` cases is compiled
/// for a scheduler of `places` places of participants: it runs in fewer parts than it could.
/// Whether it said it.
pub(crate) fn say_cases_short(cases: NonZeroU32, places: u32) -> bool {
    let short = cases.get() < places;
    if short {
        t3dd_journal::journal!(
            info,
            crate::CHANNEL,
            code = super::codes::PUBLISH_CASES_SHORT,
            "the publication of a graph of steps holds {} cases for {} places of participants: it runs in {} parts at most",
            cases.get(),
            places,
            cases.get()
        );
    }
    short
}

/// Gives the jumps `carried` (sorted indices) to `records`, walked rows of one family: rows the
/// walk published again after a round never handed over, their bit already cleared; never to an
/// index of `vanished` (sorted by instance), whose record is an entry.
#[cold]
#[inline(never)]
fn give_jumps(carried: &[u32], vanished: &[TransformRecord], records: &mut [TransformRecord]) {
    for record in records {
        let instance = record.instance;
        if carried.binary_search(&instance).is_ok()
            && vanished
                .binary_search_by_key(&instance, |gone| gone.instance)
                .is_err()
        {
            record.flags |= flags::TELEPORT;
        }
    }
}

/// What a plan that has work leaves to its tasks.
struct PlanState {
    query: PublishQuery,
    /// The query of a complete publication, planned only for a cursor « never ».
    complete: CompleteQuery,
    /// The generation of the settings last taken.
    generation: u64,
    tolerance: f64,
    threads: u32,
    /// The blocks of the query at this plan, and the parts they are cut into.
    blocks: u32,
    parts: u32,
    version: WorldVersion,
    /// The version after which the rows changed are kept; none for a complete publication.
    since: Option<WorldVersion>,
    /// The version of the last round opened: one node 10 did not hand over when the cursor is
    /// not there, the round of a step that failed after node 9.
    opened: Option<WorldVersion>,
    /// What the plan failed with: the one task of the run gives it as its fault.
    failure: Option<TaskFault>,
}

/// Node 9 of the graph of a step: the query of the publication and the state of its plan, its
/// share of the storage from the binding, the three types whose versions say whether anything
/// moved, and the feed it shares with nodes 1 and 10.
pub(crate) struct PublishNode {
    world: WorldId,
    /// The freeze of the types its queries were made on (`FrozenTypes::stamp`): a binding of a
    /// world whose types took new keys since is refused (`ecs.types_changed`).
    stamp: u64,
    feed: Arc<PublishFeed>,
    watched: [ComponentKey; WATCHED_TYPES],
    share: Option<StorageShare>,
    /// How the plan of the tests reads the removals; elsewhere it calls
    /// `StorageShare::removals_since`.
    #[cfg(test)]
    removals: ReadRemovals,
    state: AtomicRefCell<PlanState>,
    /// Whether the last plan found its state borrowed: a fault of construction, given by the
    /// one task of its run.
    refused: AtomicBool,
}

/// Fixed (structure): the plan of a run whose one task gives its fault.
const ONE_BLOCK: WorkPlan = WorkPlan {
    blocks: 1,
    rows: None,
};

/// The blocks of part `part` of `parts` over `blocks` blocks: contiguous, in order, each block
/// in one part.
#[inline]
fn part_blocks(part: u32, parts: u32, blocks: u32) -> Range<u32> {
    let edge = |part: u32| {
        let at = u64::from(part) * u64::from(blocks) / u64::from(parts.max(1));
        u32::try_from(at).unwrap_or(blocks)
    };
    edge(part)..edge(part.saturating_add(1))
}

impl PublishNode {
    /// The plan of a run at `version`: nothing when no type it watches moved since the cursor,
    /// or, under `PublishPolicy::LastOfLot`, before the last step of the lot; every placed row
    /// when the cursor is « never », or when the removals after it lost versions to a gap. A
    /// plan that has work — a disappearance or an exit to tell, a complete publication, rows to
    /// walk — opens the round, with one case at least even without a part, and leaves the
    /// cursor to node 10; a plan whose types moved without anything to publish moves the cursor
    /// itself. The round of a step that failed after node 9, never handed over, is thrown here,
    /// its jumps carried to the round it opens.
    fn plan_at(&self, version: WorldVersion) -> WorkPlan {
        let Some(share) = &self.share else {
            // Unbound: the task runs and gives `ecs.node_not_bound`.
            return ONE_BLOCK;
        };
        let feed = &*self.feed;
        if feed.policy == PublishPolicy::LastOfLot && !feed.last_of_lot.load(Ordering::Relaxed) {
            return WorkPlan::default();
        }
        // The word already read decides first: « never » opens a complete publication, before
        // any version of a type is read.
        let cursor = feed.cursor();
        let mut since = cursor.since();
        if let Some(from) = since {
            let moved = self
                .watched
                .iter()
                .any(|&key| share.type_version(key).is_ok_and(|at| at > from));
            if !moved {
                return WorkPlan::default();
            }
            since = feed.rejoined(cursor).since();
        } else {
            // A complete publication says every row: nothing is left to say again.
            feed.rejoin
                .store(PublishCursor::NEVER.raw(), Ordering::Relaxed);
        }
        // The plan runs alone for its node: its state is free, or a task of a run before still
        // holds it, a fault of construction, never a wait.
        let Ok(mut state) = self.state.try_borrow_mut() else {
            self.refused.store(true, Ordering::Relaxed);
            return ONE_BLOCK;
        };
        state.failure = None;
        // The jumps of a round never handed over carry to this one; a word and a version
        // already in hand compared, nothing more on a step without a fault.
        let left = state
            .opened
            .is_some_and(|opened| cursor != PublishCursor::at(opened));
        let carries = if left {
            match feed.throw_round(feed.output.cases()) {
                Ok(carries) => carries,
                Err(error) => {
                    // The round left open, its jumps uncarried yet: the next plan throws it.
                    state.failure = Some(TaskFault { code: error.code() });
                    return ONE_BLOCK;
                }
            }
        } else {
            false
        };
        let generation = feed.generation.load(Ordering::Acquire);
        if generation != state.generation {
            state.generation = generation;
            state.tolerance = f64::from_bits(feed.tolerance.load(Ordering::Relaxed));
            state.threads = feed.threads.load(Ordering::Relaxed);
        }
        match feed.pieces() {
            // The jumps carried are given to cases of one lane.
            Ok(pieces) => pieces.start(!carries),
            Err(error) => return self.fail(&mut state, error.code()),
        }
        // What is gone since the cursor, at the head of the first case, emptied first; a gap of
        // the log makes the publication complete.
        let (since, told) = match self.tell_removals(share, since) {
            Ok(told) => told,
            Err(code) => return self.fail(&mut state, code),
        };
        let planned = match since {
            Some(_) => state.query.plan(share),
            None => state.complete.plan(share),
        };
        let blocks = match planned {
            Ok(plan) => plan.blocks,
            Err(error) => return self.fail(&mut state, error.code()),
        };
        let parts = state.threads.min(feed.output.capacity()).min(blocks);
        // No row to walk: no record for a jump carried to go to, whatever is told. Rows without
        // room for their parts are walked again once the room is back: their jumps are kept.
        let carries = if blocks == 0 && carries {
            if let Err(error) = feed.forget_carried() {
                return self.fail(&mut state, error.code());
            }
            false
        } else {
            carries
        };
        if blocks == 0 && since.is_some() && !told {
            // No row to publish at all, nothing gone: nothing to hand over, the round closed,
            // the cursor moves here. Rows to publish without room for a case fail the step at
            // its round below, the cursor kept.
            feed.close_round();
            state.opened = None;
            feed.move_cursor(PublishCursor::at(version));
            return WorkPlan::default();
        }
        // One case at least: a plan that has work without a part (a complete publication of a
        // world without a placed row, disappearances alone) still hands its step over. The first
        // case keeps the notices the plan wrote in it.
        if let Err(error) = feed.output.begin(parts.max(1)) {
            return self.fail(&mut state, error.code());
        }
        feed.planned.store(version.0, Ordering::Relaxed);
        let complete = if since.is_none() { ROUND_COMPLETE } else { 0 };
        let carried = if carries { ROUND_CARRIES } else { 0 };
        feed.round.store(complete | carried, Ordering::Relaxed);
        state.opened = Some(version);
        state.blocks = blocks;
        state.parts = parts;
        state.version = version;
        state.since = since;
        WorkPlan {
            blocks: parts,
            rows: None,
        }
    }

    /// Writes at the head of the first case, emptied first, what is gone after `since`, read in the
    /// removals of the structure log in series on the thread of the plan: the disappearance
    /// (`VANISHED`) of each entity destroyed, placed or not — the log does not say —, or whose
    /// global placement was removed, in both families; the exit (`LATE_OUT`, `CPU_OUT`) of each
    /// display set removed, in that of the sets. Without a removal after `since`, one word read,
    /// the log not borrowed. Returns the version after which the walk keeps the rows changed —
    /// none, a complete publication, for a cursor « never », where the log is not read, or for
    /// a gap of the log, whose records are dropped — and whether the first case holds a notice.
    /// It opens the round, of one case.
    ///
    /// # Errors
    ///
    /// `ecs.busy`: the log refused its borrow, a fault of construction: never a log skipped,
    /// never a wait. `task.output_busy`: the first case still borrowed, a fault of construction.
    fn tell_removals(
        &self,
        share: &StorageShare,
        since: Option<WorldVersion>,
    ) -> Result<(Option<WorldVersion>, bool), ErrorCode> {
        let output = &self.feed.output;
        if output.capacity() == 0 {
            // The cases refused their room: no round opened, nothing written; whether there is
            // anything to tell, so that a step with nothing to publish still moves its cursor,
            // and one with something fails at its round.
            return self.tell_into(share, since, None);
        }
        output
            .begin(1)
            .and_then(|()| output.write(0, |first| self.tell_into(share, since, Some(first))))
            .map_err(|error| error.code())?
    }

    /// The removals of the structure log after `since`, each given to `f`: one word read without
    /// one (`StorageShare::removals_since`).
    #[cfg(not(test))]
    #[inline]
    fn read_removals(
        &self,
        share: &StorageShare,
        since: WorldVersion,
        f: &mut dyn FnMut(WorldVersion, &StructureRecord),
    ) -> Result<LogRead, EcsError> {
        share.removals_since(since, f)
    }

    /// The removals of the structure log after `since`, each given to `f`, by the reader of the
    /// test.
    #[cfg(test)]
    #[inline]
    fn read_removals(
        &self,
        share: &StorageShare,
        since: WorldVersion,
        f: &mut dyn FnMut(WorldVersion, &StructureRecord),
    ) -> Result<LogRead, EcsError> {
        (self.removals)(share, since, f)
    }

    /// `tell_removals` into `first`, the first case of the round, or nowhere without one.
    fn tell_into(
        &self,
        share: &StorageShare,
        since: Option<WorldVersion>,
        mut first: Option<&mut PartCase>,
    ) -> Result<(Option<WorldVersion>, bool), ErrorCode> {
        if let Some(first) = first.as_deref_mut() {
            first.restart();
        }
        let Some(after) = since else {
            return Ok((None, false));
        };
        let [global, late, cpu] = self.watched;
        let pieces = self.feed.pieces().map_err(|error| error.code())?;
        let mut told = false;
        let read = self
            .read_removals(share, after, &mut |_, record| {
                let said = match record.kind() {
                    StructureKind::Destroy => flags::VANISHED,
                    StructureKind::Remove => match record.key() {
                        Some(key) if key == global => flags::VANISHED,
                        Some(key) if key == late => flags::LATE_OUT,
                        Some(key) if key == cpu => flags::CPU_OUT,
                        _ => return,
                    },
                    _ => return,
                };
                told = true;
                let Some(first) = first.as_deref_mut() else {
                    return;
                };
                let notice = TransformRecord::notice(record.entity().raw().index(), said);
                if said == flags::VANISHED {
                    first.transforms.push(notice, &pieces.transforms);
                }
                first.sets.push(notice, &pieces.sets);
            })
            .map_err(|error| error.code())?;
        if read.gap.is_some() {
            if let Some(first) = first {
                first.restart();
            }
            return Ok((None, false));
        }
        if let Some(first) = first {
            first.notices = first.transforms.open.len();
            first.set_notices = first.sets.open.len();
        }
        Ok((Some(after), told))
    }

    /// Notes `code`, what the plan failed with, which the one task of the run gives, and closes
    /// the round left open, if there is one: no node 10 hands it over.
    #[cold]
    #[inline(never)]
    fn fail(&self, state: &mut PlanState, code: ErrorCode) -> WorkPlan {
        self.feed.close_round();
        state.failure = Some(TaskFault { code });
        ONE_BLOCK
    }

    /// Writes the cases of the parts `parts`, each by one walk of its blocks.
    fn run_parts(&self, parts: Range<u32>) -> Result<(), TaskFault> {
        let share = self.share.as_ref().ok_or(TaskFault {
            code: EcsError::NodeNotBound.code(),
        })?;
        let busy = TaskFault {
            code: EcsError::Busy.code(),
        };
        // Read first: the line the parts share is written only when the flag is raised.
        if self.refused.load(Ordering::Relaxed) && self.refused.swap(false, Ordering::Relaxed) {
            return Err(busy);
        }
        let state = self.state.try_borrow().map_err(|_| busy)?;
        if let Some(failure) = state.failure {
            return Err(failure);
        }
        for part in parts {
            match state.since {
                Some(_) => self.run_part(share, &state, &state.query, part),
                None => self.run_part(share, &state, &state.complete, part),
            }?;
        }
        Ok(())
    }

    /// Writes the case of part `part` by one walk of its blocks in `query`.
    #[inline]
    fn run_part<F: RowFilter>(
        &self,
        share: &StorageShare,
        state: &PlanState,
        query: &QueryState<Walked, F>,
        part: u32,
    ) -> Result<(), TaskFault> {
        let run = QueryRun {
            version: state.version,
            since: state.since.unwrap_or_default(),
            blocks: part_blocks(part, state.parts, state.blocks),
        };
        let mut query = share
            .query(query, run)
            .map_err(|error| TaskFault { code: error.code() })?;
        let pieces = self
            .feed
            .pieces()
            .map_err(|error| TaskFault { code: error.code() })?;
        let walked = self.feed.output.write(part, |case| {
            // The first case holds the notices of the plan, which emptied it.
            if part > 0 {
                case.restart();
            }
            walk(&mut query, (case, &pieces), state.tolerance, state.since)
        });
        walked
            .map_err(|error| TaskFault { code: error.code() })?
            .map_err(|error| TaskFault { code: error.code() })
    }
}

/// Walks the rows `query` keeps into `case`: the record of each, its flags read with the row,
/// the jump cleared once the record is written. `since` is the cursor of the publication: the
/// flags of entry and exit say a flip after it; none, a complete publication, which says
/// membership alone.
#[inline]
fn walk<F: RowFilter>(
    query: &mut t3dd_ecs::Query<'_, Walked, F>,
    (case, pieces): (&mut PartCase, &Pieces),
    tolerance: f64,
    since: Option<WorldVersion>,
) -> Result<(), EcsError> {
    query.for_each_run(|view| {
        let entities = view.entities();
        let (placed, late, cpu, mut jump) = view.split();
        // A run where no switch of a set is on nor marked pays no test per row for that set; a
        // run whose bit of the jump cannot be set pays none for it.
        let late_may = may_hold(&late, since);
        let cpu_may = may_hold(&cpu, since);
        let jumps = jump.present() && (!JUMPED || jump.any_on());
        for (at, (entity, global)) in entities.iter().zip(placed).enumerate() {
            let decomposed = global.linear.to_scale_rotation(tolerance);
            let mut bits = 0;
            if decomposed.sheared {
                bits |= flags::SHEARED;
                case.sheared += 1;
            }
            if late_may {
                bits |= LATE_BITS.of(&late, at, since);
            }
            if cpu_may {
                bits |= CPU_BITS.of(&cpu, at, since);
            }
            let jumped = jumps && jump.is_on(at) == JUMPED;
            if jumped {
                bits |= flags::TELEPORT;
            }
            let record = TransformRecord::new(
                entity.raw().index(),
                bits,
                global.position,
                decomposed.rotation,
                decomposed.scale,
            );
            case.transforms.push(record, &pieces.transforms);
            if bits & SET_FLAGS != 0 {
                case.sets.push(record, &pieces.sets);
            }
            if jumped {
                jump.set(at, !JUMPED);
            }
        }
    })
}

/// Whether a row of the run of `set` may be in it, or have entered or left it after `since`.
#[inline]
fn may_hold(set: &SwitchRun<'_>, since: Option<WorldVersion>) -> bool {
    set.any_on() || since.is_some_and(|since| set.any_marked_since(since))
}

/// The flags of one display set in a record.
struct SetBits {
    member: u32,
    entered: u32,
    left: u32,
}

/// Fixed (format): the flags of the set the output presents late.
const LATE_BITS: SetBits = SetBits {
    member: flags::LATE_MEMBER,
    entered: flags::LATE_IN,
    left: flags::LATE_OUT,
};

/// Fixed (format): the flags of the set the processor interpolates.
const CPU_BITS: SetBits = SetBits {
    member: flags::CPU_MEMBER,
    entered: flags::CPU_IN,
    left: flags::CPU_OUT,
};

impl SetBits {
    /// The flags of the row `at` for the set of `run`: a member when its switch is on, entered
    /// or left when it was flipped after `since`; membership alone for a complete
    /// publication (`since` none).
    #[inline]
    fn of(&self, run: &SwitchRun<'_>, at: usize, since: Option<WorldVersion>) -> u32 {
        let on = run.is_on(at);
        let mut bits = if on { self.member } else { 0 };
        if since.is_some_and(|since| run.marked_since(at, since)) {
            bits |= if on { self.entered } else { self.left };
        }
        bits
    }
}

impl FrameTask for PublishNode {
    fn plan(&self, input: &PlanInput) -> WorkPlan {
        self.plan_at(WorldVersion(input.version))
    }

    fn run(&self, _ctx: &TaskContext<'_>, parts: Range<u32>) -> Result<(), TaskFault> {
        self.run_parts(parts)
    }

    fn bind(&mut self, binding: &mut dyn core::any::Any) -> Result<(), BindError> {
        self.share = Some(StorageBinding::for_node(binding, self.world, self.stamp)?.share());
        Ok(())
    }
}

/// The two queries of the publication in `types`: the walk of the rows changed, and that of a
/// complete publication.
fn queries(types: &FrozenTypes) -> Result<(PublishQuery, CompleteQuery), EcsError> {
    Ok((PublishQuery::new(types)?, CompleteQuery::new(types)?))
}

/// The publication of a graph of steps, as the template assembles it: node 9, until it is
/// placed, its accesses, and the feed nodes 1 and 10 are given.
pub(crate) struct Publication {
    node: Option<PublishNode>,
    access: AccessSet,
    feed: Arc<PublishFeed>,
}

impl Publication {
    /// The publication of the world `world` of the types `types`, its steps publishing under
    /// `policy` in at most `cases` parts; none for a world without the types it reads (the
    /// placement and the display sets): it has nothing to publish, said in the journal. Off
    /// the frame: it allocates.
    ///
    /// # Errors
    ///
    /// The refusal of its queries by a world that has its types (said in the journal too);
    /// `ecs.no_memory_account` when the account of its cases cannot be declared.
    pub(crate) fn of(
        types: &FrozenTypes,
        world: WorldId,
        policy: PublishPolicy,
        cases: NonZeroU32,
    ) -> Result<Option<Self>, EcsError> {
        Self::of_queries(types, world, policy, cases, queries)
    }

    /// `of`, its queries made by `make`: any refusal of theirs refuses the publication, never
    /// taken for a world that publishes nothing.
    fn of_queries(
        types: &FrozenTypes,
        world: WorldId,
        policy: PublishPolicy,
        cases: NonZeroU32,
        make: fn(&FrozenTypes) -> Result<(PublishQuery, CompleteQuery), EcsError>,
    ) -> Result<Option<Self>, EcsError> {
        let (Some(global), Some(late), Some(cpu), Some(_)) = (
            types.key_of::<GlobalPlacement>(),
            types.key_of::<LatePresented>(),
            types.key_of::<CpuInterpolated>(),
            types.key_of::<Placement>(),
        ) else {
            t3dd_journal::journal!(
                info,
                crate::CHANNEL,
                code = super::codes::PUBLISH_ABSENT,
                "a world without the placement or the display sets publishes nothing: its graph of steps holds no publication"
            );
            return Ok(None);
        };
        let (query, complete) = make(types).inspect_err(|error| {
            t3dd_journal::journal!(
                error,
                crate::CHANNEL,
                "the publication of a world could not be made: its query was refused ({})",
                error.code().as_str()
            );
        })?;
        let mut accesses = AccessList::new();
        query.accesses(&mut |key, mode| accesses.push(AccessKey::Component(key), mode));
        let account = declare_account(PUBLISH_ACCOUNT).map_err(|_| EcsError::NoMemoryAccount)?;
        let feed = Arc::new(PublishFeed::new(policy, cases, account));
        let defaults = &*feed;
        let state = PlanState {
            query,
            complete,
            generation: 0,
            tolerance: f64::from_bits(defaults.tolerance.load(Ordering::Relaxed)),
            threads: defaults.threads.load(Ordering::Relaxed),
            blocks: 0,
            parts: 0,
            version: WorldVersion(0),
            since: None,
            opened: None,
            failure: None,
        };
        Ok(Some(Self {
            node: Some(PublishNode {
                world,
                stamp: types.stamp(),
                feed: Arc::clone(&feed),
                watched: [global, late, cpu],
                share: None,
                #[cfg(test)]
                removals: StorageShare::removals_since,
                state: AtomicRefCell::new(state),
                refused: AtomicBool::new(false),
            }),
            access: accesses.to_access_set(),
            feed,
        }))
    }

    /// Node 9, made by `parallel` under its name and given its accesses: once.
    pub(crate) fn node(
        &mut self,
        parallel: fn(&'static str, Box<dyn FrameTask>) -> NodeSpec,
    ) -> Option<NodeSpec> {
        let node = self.node.take()?;
        let mut spec = parallel(PUBLISH_NODE, Box::new(node));
        spec.access = core::mem::take(&mut self.access);
        Some(spec)
    }

    /// The feed nodes 1 and 10 are given.
    pub(crate) fn feed(&self) -> Arc<PublishFeed> {
        Arc::clone(&self.feed)
    }
}

#[cfg(test)]
mod tests;
