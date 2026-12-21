//! The channels a module writes from its systems (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 57): a
//! channel named by a type (`ChannelValue`), the parameter that writes it (`ChannelOut`), the
//! cases it writes into, and the cursor of the channels the graph of a step keeps
//! (`ChannelRounds`).
//!
//! - **One case per block.** A writer holds one case per block of the query of its system, and a
//!   head case. Each case is written by the walk of its own block only, the block named by the
//!   view of the query (`ChunkView::block`), and node 10 reads the cases in the order of the
//!   blocks: the values come in the order of the rows, whatever the grouping of the blocks into
//!   tasks, so whatever the workers (as an output indexed by block: Rayon's `collect_into_vec`, a
//!   stream of one buffer per index with one writer each).
//! - **Reserved at the plan, never grown in a task.** The plan reserves each case for the rows of
//!   a block of its own archetype times the values a row gives at most, plus what it missed at its
//!   last round, and the head case for the removals after the cursor: a task writes in that room
//!   only. A value past it is lost, counted, and repaired by a complete publication at the next
//!   step, whose cases have grown by what they missed: nothing is ever approached.
//! - **Handed over without a copy.** Node 10 exchanges each case that holds values of the round
//!   against the next lane of its family in the slot, the head case in the head family, the block
//!   cases in that of the blocks: three words per case, no value copied.
//! - **The cursor of the channels.** A word of the feed of the publication, which nodes 1 and 10
//!   move: just before the version of the first writer of the graph once a round is handed over;
//!   « never » after a loss, so that the next round is a complete publication, as a delta is
//!   encoded against a baseline its reader holds, or not at all.

use core::marker::PhantomData;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use atomic_refcell::{AtomicRef, AtomicRefCell};
use t3dd_alloc::{CacheAligned, FrameBuffer, MemoryAccount};
use t3dd_base::{HasErrorCode, ModuleName, NameKey};
use t3dd_ecs::change::{RemovalsAfter, VersionRange, WorldVersion};
use t3dd_ecs::{EcsError, NeedBuild, NeedPlan, RunCtx, StorageShare, StructureRecord, SystemNeed};

use t3dd_tasks::{BlockOutput, OutputError};

use super::channel::{PublishChannel, SlotChannels};
use super::channel_reserve::{ChannelRooms, ChannelsReserve};
use super::lanes::{LaneFamily, LaneReserve, TrimShare};
use super::node::{PublishCursor, PublishFeed};
use super::registry::ChannelRegistry;
use crate::conductor::OutputBoard;
use crate::ring::FrameSlot;
use crate::step::PhaseName;

/// A channel of a module, named by a type of its own (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 57 point 2): the
/// stable name of the channel, the account of its lanes, and the shape of what a writer puts in
/// it, data of the format of the channel declared with its type, on which its cases are reserved.
pub trait ChannelValue: 'static {
    /// The values of the channel: plain data, read by the consumers where the writers wrote them.
    type Value: Copy + Send + Sync + 'static;
    /// The stable name of the channel, checked at compile time (`NameKey::new`).
    const NAME: NameKey;
    /// The memory account of its lanes: that of its module.
    const ACCOUNT: &'static str;
    /// The values a writer gives at most for a row it walks.
    const MOST_PER_ROW: u32;
    /// Fixed (format): none by default, a channel that says no removal. The values a writer
    /// gives at most for a removal, in its head case.
    const PER_REMOVAL: u32 = 0;
    /// Fixed (format): none by default, a channel without a head. The values of the head of a
    /// step a writer gives, in its head case: the head of the step, which says « complete ».
    const HEAD: u32 = 0;
}

/// Fixed (format): why `ChannelOut` or `PublishSince` is refused outside the phase `publish`.
const OUTSIDE_PUBLISH: &str = "it writes a channel, which only a system of the phase publish does: declare the system in the phase publish (phase = \"publish\")";

/// Fixed (format): why `ChannelOut` or `PublishSince` is refused in a family.
const IN_A_FAMILY: &str = "it writes a channel, which a member of a family may miss the complete publication of: declare the system outside a family";

/// Fixed (format): why `ChannelOut` is refused before the query that gives its blocks.
const BEFORE_ITS_QUERY: &str = "it writes one case per block of its query, which no query built before it gives: write ChannelOut after the query that gives its blocks";

/// Fixed (format): why `ChannelOut` is refused when every rank of the registry is taken.
const CHANNELS_FULL_REASON: &str =
    "every rank of the registry of the channels is taken: raise frame.channels.max";

/// Fixed (format): why `ChannelOut` is refused when its channel is declared with another type.
const TYPE_MISMATCH_REASON: &str = "its channel is declared under its name with another type of values: name the channel by one type";

/// Fixed (format): why `ChannelOut` is refused when the memory account of its channel cannot be
/// declared.
const ACCOUNT_REFUSED_REASON: &str =
    "the memory account of its channel cannot be declared: declare fewer accounts";

/// Fixed (format): a round never filled: no version of a step is 0.
const NEVER_FILLED: u64 = 0;

/// One case of a writer: its values, kept with their capacity from round to round, the round it
/// was last filled in, and what it missed at that round for want of room.
pub(crate) struct ChannelCase<T> {
    values: FrameBuffer<T>,
    tag: u64,
    missed: usize,
}

impl<T> ChannelCase<T> {
    /// An empty case, counted under `account`.
    fn new(account: MemoryAccount) -> Self {
        Self {
            values: FrameBuffer::new(account, 0),
            tag: NEVER_FILLED,
            missed: 0,
        }
    }

    /// Makes room for `need` values, plus what it missed at its last round, which it keeps until
    /// its next filling (`for_round`): a plan that fails after it reserves the same again. Grown,
    /// it holds `room` values at least, what the lanes of its channel hold, so that it is never
    /// handed over short of them; `asked` keeps the most values asked of a case. Whether it was
    /// grown. Its values are never read before its next filling: a case smaller than its
    /// need is made again, empty. At the plan, off the image.
    fn reserve(&mut self, need: usize, room: usize, asked: &mut usize) -> bool {
        let need = need.saturating_add(self.missed);
        *asked = need.max(*asked);
        if self.values.capacity() >= need {
            return false;
        }
        self.values = FrameBuffer::new(self.values.account(), need.max(room));
        true
    }

    /// Makes it again at `room` when it holds less, its values, already handed over or of a round
    /// gone, dropped. When the room of the lanes of its channel rose only, at the end of the step
    /// that raised it. Whether it was grown.
    #[cold]
    fn raise_to(&mut self, room: usize) -> bool {
        let short = self.values.capacity() < room;
        if short {
            self.values = FrameBuffer::new(self.values.account(), room);
        }
        short
    }

    /// Gives back the room past `keep` values plus what it missed at its last round, its values
    /// emptied: what `reserve` asks for `keep` stays, never given back to grow again at once. At
    /// the first plan after a trim of the world, off the image.
    #[cold]
    fn give_room_back(&mut self, keep: usize) {
        self.values.recycle();
        let _ = self
            .values
            .release_capacity(keep.saturating_add(self.missed));
    }

    /// Gives back all its room, and forgets what it missed: a case past the blocks of the plan,
    /// never filled again while the world does not grow back, keeps nothing for a round it will
    /// not see. At the first plan after a trim of the world, off the image.
    #[cold]
    fn give_all_room_back(&mut self) {
        self.missed = 0;
        self.give_room_back(0);
    }

    /// The case, for a filling of the round `round`: emptied first when it was last filled in
    /// another round, so that values of a round never handed over never pass into another.
    #[inline]
    fn for_round(&mut self, round: u64) -> &mut Self {
        if self.tag != round {
            self.values.recycle();
            self.missed = 0;
            self.tag = round;
        }
        self
    }

    /// Fills it by `f`, in the room reserved; what it could not take is counted, for the case and
    /// for the writer.
    #[inline]
    fn fill<R>(&mut self, lost: &AtomicU64, f: impl FnOnce(&mut ChannelFill<'_, T>) -> R) -> R {
        let mut fill = ChannelFill {
            values: &mut self.values,
            lost: 0,
        };
        let result = f(&mut fill);
        let missed = fill.lost;
        if missed > 0 {
            self.missed = self.missed.saturating_add(missed);
            count_lost(lost, missed);
        }
        result
    }

    /// Hands its values over to `family` when it was filled in the round `round` and holds any:
    /// exchanged against the next lane, a spare of `reserve` past the highest mark of the slot,
    /// three words, no value copied. `need`, the values the cases of the round were reserved for,
    /// is the need of the family: a case written short of its room never brings it down. The
    /// values handed.
    #[inline]
    fn hand_to(
        &mut self,
        round: u64,
        family: &mut LaneFamily<T>,
        need: usize,
        reserve: &mut LaneReserve<T>,
    ) -> u64 {
        if self.tag != round || self.values.is_empty() {
            return 0;
        }
        let values = u64::try_from(self.values.len()).unwrap_or(u64::MAX);
        family.exchange_reserved(&mut self.values, need, reserve);
        reserve.note_case(need);
        values
    }
}

/// Counts `values` values lost by a writer. On the path of a loss only.
#[cold]
#[inline(never)]
fn count_lost(lost: &AtomicU64, values: usize) {
    lost.fetch_add(u64::try_from(values).unwrap_or(u64::MAX), Ordering::Relaxed);
}

/// What a writer fills: the case of a block, or its head case, in the room its plan reserved.
/// Nothing grows here: a value past the room is lost, counted, and repaired.
pub struct ChannelFill<'f, T> {
    values: &'f mut FrameBuffer<T>,
    lost: usize,
}

impl<T> ChannelFill<'_, T> {
    /// Writes `value` in the room reserved: whether it was taken. A value past it is lost,
    /// counted, and repaired by a complete publication at the next step.
    #[inline]
    pub fn push(&mut self, value: T) -> bool {
        // One comparison with the room, never a growth.
        let taken = self.values.push_within_capacity(value).is_ok();
        if !taken {
            self.lost = self.lost.saturating_add(1);
        }
        taken
    }

    /// The values the room still takes.
    #[inline]
    pub fn remaining(&self) -> usize {
        self.values.capacity().saturating_sub(self.values.len())
    }

    /// The values the case holds in this round.
    #[inline]
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Whether the case holds no value in this round.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

/// The cases of one writer (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 57 point 4 (a)): its head case, its output
/// ranged by block, the channel and the rank of its node, the round of its last plan, and the
/// values it lost in that round. Shared by its parameter and by node 10, which hands its cases
/// over.
pub(crate) struct WriterCases<T: Copy + Send + Sync + 'static> {
    channel: PublishChannel<T>,
    head: CacheAligned<AtomicRefCell<ChannelCase<T>>>,
    blocks: AtomicRefCell<BlockOutput<ChannelCase<T>>>,
    /// The version of its last plan: the round its cases are filled in.
    round: AtomicU64,
    /// The values lost since node 10 last read them.
    lost: AtomicU64,
    /// The values its last plan reserved its head case for, and the largest of its block cases.
    needs: RoomWords,
    /// The rooms of the lanes of its channel, posted by node 10 and by the trim of the lot of
    /// service when they move: what its plans make a case at.
    rooms: RoomWords,
}

/// One count of values per family of a channel, written by the exclusive nodes and the plan of a
/// writer, the edges of the graph ordering them: `Relaxed`.
#[derive(Debug, Default)]
struct RoomWords {
    head: AtomicUsize,
    blocks: AtomicUsize,
}

impl RoomWords {
    /// The two counts.
    #[inline]
    fn read(&self) -> ChannelRooms {
        ChannelRooms {
            head: self.head.load(Ordering::Relaxed),
            blocks: self.blocks.load(Ordering::Relaxed),
        }
    }

    /// Posts the two counts.
    fn post(&self, rooms: ChannelRooms) {
        self.head.store(rooms.head, Ordering::Relaxed);
        self.blocks.store(rooms.blocks, Ordering::Relaxed);
    }
}

impl<T: Copy + Send + Sync + 'static> WriterCases<T> {
    /// The cases of a writer of `channel`: an empty head case and one case of block, grown at its
    /// plans. Off the frame.
    fn new(channel: PublishChannel<T>) -> Self {
        let account = channel.account();
        Self {
            channel,
            head: CacheAligned(AtomicRefCell::new(ChannelCase::new(account))),
            blocks: AtomicRefCell::new(BlockOutput::with_capacity(1, || ChannelCase::new(account))),
            round: AtomicU64::new(NEVER_FILLED),
            lost: AtomicU64::new(0),
            needs: RoomWords::default(),
            rooms: RoomWords::default(),
        }
    }
}

/// What node 10 did with the cases of one writer.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Handed {
    /// The values handed over, when its round is of the step; none for a round of another step.
    values: Option<u64>,
    /// The values it lost since node 10 last read them.
    lost: u64,
}

/// A writer of the graph, its type erased: what node 10 hands over (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 57
/// point 15, D14: the core is without type, the filling and the exchange alone are typed).
pub(crate) trait ChannelWriter: Send + Sync {
    /// The rank of the channel it writes.
    fn rank(&self) -> u16;

    /// Hands the cases of its round over to `channels` when the round is of `step`: the head case
    /// first, if it holds values of the round, then each case of block of the round that holds
    /// any, in the order of the blocks. A case still borrowed, a fault of construction, is lost
    /// and counted, never waited for. The lanes come from the reserve of its channel in
    /// `reserves`: nothing is allocated while a spare is left.
    fn hand_over(
        &self,
        channels: &mut SlotChannels,
        step: VersionRange,
        reserves: &mut ChannelsReserve,
    ) -> Handed;

    /// Posts the rooms of the lanes of its channel, which its next plans make a case at.
    fn post_rooms(&self, rooms: ChannelRooms);

    /// `post_rooms`, and raises to them the cases of its last round and those an older round used,
    /// which keep nothing to hand over: at the end of the step that moved them, so that none is
    /// short when it is handed over. The cases grown.
    fn raise_cases(&self, rooms: ChannelRooms) -> u64;
}

impl<T: Copy + Send + Sync + 'static> ChannelWriter for WriterCases<T> {
    fn rank(&self) -> u16 {
        self.channel.rank().raw()
    }

    fn post_rooms(&self, rooms: ChannelRooms) {
        self.rooms.post(rooms);
    }

    #[cold]
    #[inline(never)]
    fn raise_cases(&self, rooms: ChannelRooms) -> u64 {
        self.rooms.post(rooms);
        let mut grown = 0;
        // A case still borrowed is a fault of construction, counted at the hand over: it grows at
        // a later plan at worst.
        if let Ok(mut head) = self.head.0.try_borrow_mut() {
            grown += u64::from(head.raise_to(rooms.head));
        }
        if let Ok(mut output) = self.blocks.try_borrow_mut() {
            let cases = output.cases() as usize;
            for (at, (_, case)) in output.cases_mut().enumerate() {
                // Past the round, a case never used, or given back by a trim, is not made.
                if at < cases || case.values.capacity() > 0 {
                    grown += u64::from(case.raise_to(rooms.blocks));
                }
            }
        }
        grown
    }

    fn hand_over(
        &self,
        channels: &mut SlotChannels,
        step: VersionRange,
        reserves: &mut ChannelsReserve,
    ) -> Handed {
        // Node 10 is exclusive, the tasks done: a read, and a write only after a loss.
        let mut lost = self.lost.load(Ordering::Relaxed);
        if lost > 0 {
            self.lost.store(0, Ordering::Relaxed);
        }
        let round = self.round.load(Ordering::Relaxed);
        if !step.contains(WorldVersion(round)) {
            return Handed { values: None, lost };
        }
        // The registry gave the channel its type: the conversion never fails.
        let reserve = reserves.of(self.channel);
        let Some((lanes, reserve)) = reserve.and_then(|reserve| {
            let lanes = channels.lanes_mut(self.channel, reserve)?;
            Some((lanes, reserve))
        }) else {
            return Handed { values: None, lost };
        };
        let needs = self.needs.read();
        let mut values = 0_u64;
        match self.head.0.try_borrow_mut() {
            Ok(mut head) => {
                values += head.hand_to(round, &mut lanes.head, needs.head, &mut reserve.head);
            }
            Err(_) => lost = lost.saturating_add(1),
        }
        // Node 10 is exclusive, the tasks of the step done: the output is held alone, its cases
        // walked without a borrow each, those the round did not write skipped.
        match self.blocks.try_borrow_mut() {
            Ok(mut output) => {
                let cases = output.cases() as usize;
                for (_, case) in output
                    .cases_mut()
                    .take(cases)
                    .filter(|(written, _)| *written)
                {
                    values = values.saturating_add(case.hand_to(
                        round,
                        &mut lanes.blocks,
                        needs.blocks,
                        &mut reserve.blocks,
                    ));
                }
            }
            Err(_) => lost = lost.saturating_add(1),
        }
        Handed {
            values: Some(values),
            lost,
        }
    }
}

/// A writer, as the list of the graph holds it.
pub(crate) type Writer = Arc<dyn ChannelWriter>;

/// The writers of a graph, sealed after its assembly, in the order of the ranks of their nodes
/// then of the places of their parameters, with what node 10 keeps of each channel.
struct Sealed {
    writers: Box<[Writer]>,
    /// For each writer, the rank of its channel, read once at the seal.
    ranks: Box<[u16]>,
    /// For each writer, the place of the first writer of its channel: the one that says its
    /// values at the last step.
    leads: Box<[usize]>,
    /// For each lead, the values the writers of its channel handed over at this step;
    /// `u64::MAX` for none.
    handed: Box<[AtomicU64]>,
    /// For each lead, the values its channel received at the last step this graph said.
    said: Box<[AtomicU64]>,
    /// The smallest rank of a writer or of a `PublishSince`.
    first_rank: u32,
    /// The board whose registry counts what the writers did.
    board: OutputBoard,
}

/// The cursor of the channels and its rounds (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 57 point 6): a field of the
/// feed of the publication, written by the exclusive nodes 1 and 10 only, read by the plans of
/// the parameters; all its words in `Relaxed` order, the edges of the graph ordering them.
pub(crate) struct ChannelRounds {
    /// The cursor of the channels: what the writers read the changes after.
    cursor: AtomicU64,
    /// Whether node 1 opened the step to the writers: a slot, and a step that publishes.
    open: AtomicBool,
    /// The rounds owed: each writer runs again when it moved since its last plan.
    owed: AtomicU64,
    /// The version of the last round a writer opened.
    opened: AtomicU64,
    /// The version of the last round node 10 handed over.
    handed: AtomicU64,
    /// Whether node 10 ever handed a round over: a feed that did never takes a resume as it is.
    handed_once: AtomicBool,
    /// The removals after the cursor at this step (`removals`): 0 when no writer read them yet,
    /// emptied by node 1 at each step.
    removals: AtomicU64,
    /// `frame.pipeline.trim_keep_permille`, posted by node 1: what the plan of a writer keeps of
    /// the room of its cases after a trim.
    trim_keep_permille: AtomicU32,
    /// The writers of the graph, sealed after its assembly; none for a graph without a writer.
    sealed: OnceLock<Sealed>,
}

/// Fixed (format): the bits of the word of the removals that hold their count.
const REMOVALS_COUNT: u64 = u32::MAX as u64;
/// Fixed (format): the bit of the word of the removals that says the log keeps them all.
const REMOVALS_KEPT: u64 = 1 << 32;
/// Fixed (format): the bit of the word of the removals that says a writer read them this step.
const REMOVALS_READ: u64 = 1 << 33;

impl ChannelRounds {
    /// The rounds of a feed just made: the cursor « never », nothing owed, no writer yet.
    pub(crate) fn new(trim_keep_permille: u32) -> Self {
        Self {
            cursor: AtomicU64::new(PublishCursor::NEVER.raw()),
            open: AtomicBool::new(false),
            owed: AtomicU64::new(0),
            opened: AtomicU64::new(NEVER_FILLED),
            handed: AtomicU64::new(NEVER_FILLED),
            handed_once: AtomicBool::new(false),
            removals: AtomicU64::new(0),
            trim_keep_permille: AtomicU32::new(trim_keep_permille),
            sealed: OnceLock::new(),
        }
    }

    /// The cursor of the channels.
    #[inline]
    pub(crate) fn cursor(&self) -> PublishCursor {
        PublishCursor::of_raw(self.cursor.load(Ordering::Relaxed))
    }

    /// The rounds owed.
    #[inline]
    fn owed(&self) -> u64 {
        self.owed.load(Ordering::Relaxed)
    }

    /// One round more owed: every writer runs at its next plan.
    #[cold]
    #[inline(never)]
    fn owe(&self) {
        self.owed.fetch_add(1, Ordering::Relaxed);
    }

    /// Posts `frame.pipeline.trim_keep_permille`: by node 1, when it reads the copies of the world.
    pub(crate) fn post_trim_keep(&self, keep_permille: u32) {
        self.trim_keep_permille
            .store(keep_permille, Ordering::Relaxed);
    }

    /// Node 1, at each step it opens: the step is open to the writers when the graph has one, the
    /// lot has a slot and the step publishes (`publishes`: every step, or the last of its lot);
    /// a round opened and never handed over — the step failed after the plan of a writer — is
    /// owed. A graph without a writer stores one word.
    #[inline]
    pub(crate) fn follow(&self, slot: bool, publishes: bool) {
        let writers = self.sealed.get().is_some();
        self.open
            .store(writers && slot && publishes, Ordering::Relaxed);
        if writers {
            // The removals of this step are read again by its first writer that asks.
            self.removals.store(0, Ordering::Relaxed);
            let opened = self.opened.load(Ordering::Relaxed);
            if opened > self.handed.load(Ordering::Relaxed) {
                self.owe();
                self.handed.store(opened, Ordering::Relaxed);
            }
        }
    }

    /// Node 1, at the first step of a lot that carries a resume (`PublishFeed::resume`). A feed
    /// that took none (`fresh`) and never handed a round over — a graph that takes the place of
    /// another — keeps its cursor « never »: a new feed always opens its channels complete,
    /// whatever the graph before, so that no system of a channel added, nor any change made while
    /// another graph ran, is ever missed (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 58 point 13 (c)). Any other feed
    /// takes the older of the resume and its cursor; a cursor that goes back owes a round, so
    /// that each writer reads again from it even when nothing it watches moved.
    #[cold]
    #[inline(never)]
    pub(crate) fn resume(&self, resume: PublishCursor, fresh: bool) {
        let held = self.cursor();
        if fresh && !self.handed_once.load(Ordering::Relaxed) {
            return;
        }
        let cursor = PublishCursor::older(held, resume);
        self.cursor.store(cursor.raw(), Ordering::Relaxed);
        if cursor != held {
            self.owe();
        }
    }

    /// At most how many removals the structure log holds after the cursor, and whether it keeps
    /// them all: read once per step, by the first writer that asks, then shared by every writer of
    /// the step (the cursor moves only at nodes 1 and 10, and no removal is applied in the phase
    /// `publish`). `ecs.busy` when the log refused its borrow, a fault of construction.
    fn removals(
        &self,
        share: &StorageShare,
        since: WorldVersion,
    ) -> Result<RemovalsAfter, EcsError> {
        let held = self.removals.load(Ordering::Relaxed);
        if held & REMOVALS_READ != 0 {
            return Ok(RemovalsAfter {
                count: t3dd_base::saturated_u32_of(held & REMOVALS_COUNT),
                kept: held & REMOVALS_KEPT != 0,
            });
        }
        let after = share.removals_after(since)?;
        let kept = if after.kept { REMOVALS_KEPT } else { 0 };
        self.removals.store(
            REMOVALS_READ | kept | u64::from(after.count),
            Ordering::Relaxed,
        );
        Ok(after)
    }

    /// Posts to the writers of the graph the rooms the trim of the lot of service left the lanes of
    /// their channels (`ChannelsReserve::trim`): their next plans make no case past them, and give
    /// back what a case holds past them. Off the steps.
    pub(crate) fn post_rooms(&self, reserves: &ChannelsReserve) {
        let Some(sealed) = self.sealed.get() else {
            return;
        };
        for (writer, &rank) in sealed.writers.iter().zip(&sealed.ranks) {
            if let Some(rooms) = reserves.rooms(rank) {
                writer.post_rooms(rooms);
            }
        }
    }

    /// Ends the step for each channel its writers wrote (`ChannelsReserve::end_step`), and raises
    /// the cases of its writers when the room of its lanes moved, each growth counted.
    #[inline]
    fn end_channels(
        (sealed, registry): (&Sealed, &ChannelRegistry),
        channels: &mut SlotChannels,
        reserves: &mut ChannelsReserve,
        spare_steps: usize,
    ) {
        let leads = sealed.leads.iter().zip(&sealed.ranks).zip(&sealed.handed);
        for (at, ((&lead, &rank), handed)) in leads.enumerate() {
            if lead != at || handed.load(Ordering::Relaxed) == u64::MAX {
                continue;
            }
            if let Some(rooms) = reserves.end_step(rank, channels, spare_steps) {
                let writers = sealed.writers.iter().zip(&sealed.ranks);
                let grown = writers
                    .filter(|&(_, &of)| of == rank)
                    .map(|(writer, _)| writer.raise_cases(rooms))
                    .sum();
                registry.note_grown(rank, grown);
            }
        }
    }

    /// Seals the writers of the graph, `first_rank` the smallest rank of a writer or of a
    /// `PublishSince`, their counts written in the registry of `board`. Once, after the assembly.
    fn seal(&self, writers: Vec<Writer>, first_rank: u32, board: OutputBoard) {
        let ranks: Box<[u16]> = writers.iter().map(|writer| writer.rank()).collect();
        let leads: Box<[usize]> = ranks
            .iter()
            .enumerate()
            .map(|(at, rank)| ranks.iter().position(|other| other == rank).unwrap_or(at))
            .collect();
        let count = writers.len();
        let _ = self.sealed.set(Sealed {
            writers: writers.into_boxed_slice(),
            ranks,
            leads,
            handed: (0..count).map(|_| AtomicU64::new(u64::MAX)).collect(),
            said: (0..count).map(|_| AtomicU64::new(u64::MAX)).collect(),
            first_rank,
            board,
        });
    }

    /// Node 10 of the step `step`: with the step open, hands the cases of each writer whose round
    /// is of the step over to the slot, then moves the cursor just before the version of the
    /// first writer of the graph — or, when a writer lost a value, to « never », a round owed, so
    /// that the next step is a complete publication — and notes the rounds handed over. Returns
    /// the cursor before and after, for the slot to note the publication of the step through the
    /// older of the cursors of the placements and of the channels (`PublishFeed::hand_over`,
    /// `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 58 point 13); none when nothing was handed over. The lanes come from
    /// `reserves`, which keeps `spare_steps` steps of them ready for each backlog. A step not open
    /// reads one word.
    #[inline]
    pub(crate) fn hand_over(
        &self,
        slot: Option<&mut FrameSlot>,
        step: Option<VersionRange>,
        (reserves, spare_steps): (&mut ChannelsReserve, usize),
    ) -> Option<(PublishCursor, PublishCursor)> {
        if !self.open.load(Ordering::Relaxed) {
            return None;
        }
        let (Some(sealed), Some(slot), Some(step)) = (self.sealed.get(), slot, step) else {
            return None;
        };
        let before = self.cursor();
        let registry = sealed.board.channels();
        let channels = slot.publication_mut().channels_mut();
        reserves.ready_table(channels);
        let mut lost_any = false;
        let writers = sealed.writers.iter().zip(&sealed.ranks).zip(&sealed.leads);
        for (at, ((writer, &rank), &lead)) in writers.enumerate() {
            let given = writer.hand_over(channels, step, reserves);
            // The values of the writers of a channel summed into its lead, which comes first.
            if let Some(into) = sealed.handed.get(lead) {
                if lead == at {
                    into.store(given.values.unwrap_or(u64::MAX), Ordering::Relaxed);
                } else if let Some(values) = given.values {
                    let held = into.load(Ordering::Relaxed);
                    let sum = if held == u64::MAX {
                        values
                    } else {
                        held.saturating_add(values)
                    };
                    into.store(sum, Ordering::Relaxed);
                }
            }
            if given.lost > 0 {
                registry.note_lost(rank, given.lost);
                lost_any = true;
            }
        }
        Self::end_channels((sealed, registry), channels, reserves, spare_steps);
        say_values(sealed, registry);
        let cursor = if lost_any {
            self.owe();
            PublishCursor::NEVER
        } else {
            // The version of a node is the base of the step plus its rank, the base being that
            // of node 1, one before the start of the step: just before the first writer.
            let base = step.start.0.saturating_sub(1);
            let first = base.saturating_add(u64::from(sealed.first_rank));
            PublishCursor::at(WorldVersion(first.saturating_sub(1)))
        };
        self.cursor.store(cursor.raw(), Ordering::Relaxed);
        self.handed
            .store(self.opened.load(Ordering::Relaxed), Ordering::Relaxed);
        // Node 10 is exclusive: a read, and a write the first time only.
        if !self.handed_once.load(Ordering::Relaxed) {
            self.handed_once.store(true, Ordering::Relaxed);
        }
        Some((before, cursor))
    }
}

/// Writes, for each channel whose writers handed values over at this step, the values it
/// received, in `registry`, when they differ from what this graph wrote before: a comparison of
/// words of the graph, no shared write otherwise.
#[inline]
fn say_values(sealed: &Sealed, registry: &ChannelRegistry) {
    let leads = sealed.leads.iter().zip(&sealed.ranks);
    let channels = leads.zip(sealed.handed.iter().zip(&sealed.said));
    for (at, ((&lead, &rank), (handed, said))) in channels.enumerate() {
        if lead != at {
            continue;
        }
        let values = handed.load(Ordering::Relaxed);
        if values != u64::MAX && said.load(Ordering::Relaxed) != values {
            said.store(values, Ordering::Relaxed);
            registry.note_values_last_step(rank, values);
        }
    }
}

/// What the template lends the building of each system of a graph (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 57
/// point 3, `SystemSetup::with_host`): the feed of the publication of the world, the board of the
/// outputs, and the parameters of the channels made so far, sealed into the feed after the last
/// system.
pub(crate) struct ChannelHost {
    feed: Option<Arc<PublishFeed>>,
    board: Option<OutputBoard>,
    /// The writers made, in the order of their making: the ranks of their nodes, then the places
    /// of their parameters. Borrowed by each building, the assembly being on one thread.
    writers: AtomicRefCell<Vec<Writer>>,
    /// The ranks of the nodes of every `ChannelOut` and `PublishSince` built.
    ranks: AtomicRefCell<Vec<u32>>,
    /// Whether the graph said a parameter of a channel rests.
    idle_said: AtomicBool,
}

/// Where the lists of a host stood before a system was built: what a system the graph leaves
/// out takes back.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HostMark {
    writers: usize,
    ranks: usize,
}

impl ChannelHost {
    /// The host of a graph whose world publishes through `feed` (none for a world that publishes
    /// nothing), its channels declared in the registry of `board` (none without
    /// `StepTemplate::with_channels`).
    pub(crate) fn new(feed: Option<Arc<PublishFeed>>, board: Option<OutputBoard>) -> Self {
        Self {
            feed,
            board,
            writers: AtomicRefCell::new(Vec::new()),
            ranks: AtomicRefCell::new(Vec::new()),
            idle_said: AtomicBool::new(false),
        }
    }

    /// Where its lists stand.
    pub(crate) fn mark(&self) -> HostMark {
        HostMark {
            writers: self.writers.try_borrow().map_or(0, |writers| writers.len()),
            ranks: self.ranks.try_borrow().map_or(0, |ranks| ranks.len()),
        }
    }

    /// Takes back what was made since `mark`: a system the graph leaves out takes no rank, its
    /// writers never run.
    pub(crate) fn take_back(&self, mark: HostMark) {
        if let Ok(mut writers) = self.writers.try_borrow_mut() {
            writers.truncate(mark.writers);
        }
        if let Ok(mut ranks) = self.ranks.try_borrow_mut() {
            ranks.truncate(mark.ranks);
        }
    }

    /// Seals the writers into the feed, after the last system: their list, and the smallest rank
    /// of a writer or of a `PublishSince`. Nothing for a graph where none was made.
    pub(crate) fn seal(self) {
        let (Some(feed), Some(board)) = (self.feed, self.board) else {
            return;
        };
        let Some(first_rank) = self.ranks.into_inner().into_iter().min() else {
            return;
        };
        feed.rounds()
            .seal(self.writers.into_inner(), first_rank, board);
    }

    /// Notes the rank of a node of a parameter of a channel.
    fn note_rank(&self, rank: u32) {
        if let Ok(mut ranks) = self.ranks.try_borrow_mut() {
            ranks.push(rank);
        }
    }

    /// Keeps a writer.
    fn keep(&self, writer: Writer) {
        if let Ok(mut writers) = self.writers.try_borrow_mut() {
            writers.push(writer);
        }
    }
}

/// The host, its feed and its board, when a host has both; otherwise the parameter of the
/// system `system` (its name and the rank of its node) rests, said in the journal
/// (`frame.channel_out_idle`) once per graph, or without a host once per building of a system.
fn lend<'h>(
    host: Option<&'h ChannelHost>,
    system: (&'static str, u32),
) -> Option<(&'h ChannelHost, &'h Arc<PublishFeed>, &'h OutputBoard)> {
    let lent = host.and_then(|host| {
        let (feed, board) = host.feed.as_ref().zip(host.board.as_ref())?;
        Some((host, feed, board))
    });
    if lent.is_none() {
        let _ = say_idle(host, system);
    }
    lent
}

thread_local! {
    /// The system, by its name and the rank of its node, whose building said last, on this
    /// thread, that a parameter of a channel rests without a host: its other parameters say it
    /// no more (a building is on one thread).
    static IDLE_SAID_FOR: core::cell::Cell<Option<(&'static str, u32)>> =
        const { core::cell::Cell::new(None) };
}

/// Says once per graph, or without a host once per building of the system `system`, that a
/// parameter of a channel rests: its gate stays shut, its system never runs. Whether it said it.
/// Off the frame.
fn say_idle(host: Option<&ChannelHost>, system: (&'static str, u32)) -> bool {
    let said = match host {
        Some(host) => host.idle_said.swap(true, Ordering::Relaxed),
        None => IDLE_SAID_FOR.with(|last| last.replace(Some(system)) == Some(system)),
    };
    if said {
        return false;
    }
    t3dd_journal::journal!(
        info,
        crate::CHANNEL,
        code = super::codes::CHANNEL_OUT_IDLE,
        "a system writes a channel in a graph without the publication of its world or without the board of the outputs (StepTemplate::with_channels): it rests, and never runs"
    );
    true
}

/// What a parameter of a channel keeps of the rounds from one plan to the next (`ChannelOut` and
/// `PublishSince`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 57 points 4 and 5): the feed of its graph, none when it
/// rests; the rounds owed at its last plan; and the version its run reads after.
pub struct RoundWatch {
    feed: Option<Arc<PublishFeed>>,
    owed: u64,
    /// The version after which its run reads the changes; none for a complete publication.
    since: Option<WorldVersion>,
    /// At most how many removals the structure log holds after `since`, read by the plan: what
    /// the head case is reserved for.
    removals: u32,
}

impl RoundWatch {
    /// The watch of a parameter that rests: its gate never opens.
    fn resting() -> Self {
        Self {
            feed: None,
            owed: 0,
            since: None,
            removals: 0,
        }
    }

    /// The watch of a parameter of the graph of `feed`.
    fn of(feed: &Arc<PublishFeed>) -> Self {
        Self {
            owed: feed.rounds().owed(),
            feed: Some(Arc::clone(feed)),
            since: None,
            removals: 0,
        }
    }

    /// Whether node 1 opened the step to the writers. One word; shut for a parameter that rests.
    #[inline]
    pub(crate) fn gate(&self) -> bool {
        self.feed
            .as_ref()
            .is_some_and(|feed| feed.rounds().open.load(Ordering::Relaxed))
    }

    /// Whether the parameter asks its node to run although nothing it watches moved: a round owed
    /// since its last plan, a cursor « never », or a removal after the cursor — a world that loses
    /// its rows has no query that moves, and their disappearances must go.
    #[inline]
    pub(crate) fn asks_run(&self, share: &StorageShare) -> bool {
        let Some(feed) = &self.feed else {
            return false;
        };
        let rounds = feed.rounds();
        if rounds.owed() != self.owed {
            return true;
        }
        // A log that refuses its borrow, a fault of construction, lets the plan say it.
        rounds
            .cursor()
            .since()
            .is_none_or(|since| match rounds.removals(share, since) {
                Ok(after) => after.count > 0 || !after.kept,
                Err(_) => true,
            })
    }

    /// Plans a run: the version it reads the changes after — « never » for a cursor « never » or
    /// for a gap of the log after the cursor, so that the publication is complete — given to the
    /// run, which reads every row then (version 0). The rounds owed it saw, which the parameter
    /// keeps (`keep_owed`) only once its whole plan succeeded: a plan that fails runs again.
    ///
    /// # Errors
    ///
    /// `ecs.busy`: the log refused its shared borrow, a fault of construction, never a wait.
    pub(crate) fn plan(&mut self, plan: &mut NeedPlan<'_>) -> Result<u64, EcsError> {
        let Some(feed) = &self.feed else {
            return Ok(self.owed);
        };
        let rounds = feed.rounds();
        let (since, removals) = match rounds.cursor().since() {
            Some(since) => match rounds.removals(plan.share(), since)? {
                after if after.kept => (Some(since), after.count),
                _ => (None, 0),
            },
            None => (None, 0),
        };
        plan.read_changes_since(since.unwrap_or(WorldVersion(0)));
        self.since = since;
        self.removals = removals;
        Ok(rounds.owed())
    }

    /// Keeps `owed`, the rounds owed its plan saw, once the plan succeeded: whether a round owed
    /// made it run again.
    #[inline]
    pub(crate) fn keep_owed(&mut self, owed: u64) -> bool {
        core::mem::replace(&mut self.owed, owed) != owed
    }

    /// The version after which its run reads the changes; none for a complete publication.
    #[inline]
    pub(crate) fn since(&self) -> Option<WorldVersion> {
        self.since
    }
}

/// The refusals both parameters of a channel share (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 57 point 4 (a)): outside
/// the phase `publish`, and in a family; and the call even without a block, which the world
/// refuses to a system that changes the structure. The host lent, if any.
pub(crate) fn build_watch<'s>(
    need: &mut NeedBuild<'s>,
) -> Result<Option<&'s ChannelHost>, EcsError> {
    if PhaseName::of_system(need.phase()) != Some(PhaseName::Publish) {
        return Err(EcsError::DeclarationRefused {
            ty: need.system(),
            reason: OUTSIDE_PUBLISH,
        });
    }
    if need.family().is_some() {
        return Err(EcsError::DeclarationRefused {
            ty: need.system(),
            reason: IN_A_FAMILY,
        });
    }
    need.call_without_blocks();
    let host = need
        .host()
        .and_then(|host| host.downcast_ref::<ChannelHost>());
    Ok(host)
}

/// The watch of a `PublishSince` built for `need` with `host`: its rank noted among those of the
/// graph, or resting without the feed or the board.
pub(crate) fn since_watch(need: &NeedBuild<'_>, host: Option<&ChannelHost>) -> RoundWatch {
    let Some((host, feed, _)) = lend(host, (need.system(), need.rank().0)) else {
        return RoundWatch::resting();
    };
    host.note_rank(need.rank().0);
    RoundWatch::of(feed)
}

/// The cases of a writer, as its parameter holds them between its plans.
struct WriterLink<T: Copy + Send + Sync + 'static> {
    cases: Arc<WriterCases<T>>,
    board: OutputBoard,
    /// The trims of the world its last plan saw (`StorageShare::trims`).
    trims: u64,
    /// The room its head case was reserved for at its last plan.
    head_need: usize,
}

/// What `ChannelOut` keeps from one run to the next: its rounds, and the cases of its writer;
/// none for a parameter that rests.
pub struct ChannelOutState<C: ChannelValue> {
    watch: RoundWatch,
    link: Option<WriterLink<C::Value>>,
}

/// The parameter that writes the channel `C` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 57 point 4): one case per
/// block of the query of its system, written by the walk of that block, named by the view of the
/// query (`ChunkView::block`), and a head case, taken by the task whose blocks start at the first
/// one. Taken once per task; nothing grows in a task.
pub struct ChannelOut<'w, C: ChannelValue> {
    cases: Option<&'w WriterCases<C::Value>>,
    output: Option<AtomicRef<'w, BlockOutput<ChannelCase<C::Value>>>>,
    blocks: core::ops::Range<u32>,
    round: u64,
    share: &'w StorageShare,
    since: Option<WorldVersion>,
    _channel: PhantomData<fn() -> C>,
}

impl<'w, C: ChannelValue> ChannelOut<'w, C> {
    /// Fills the case of `block` by `f`, the rank the view of the query that gives the blocks says
    /// (`ChunkView::block`): taken once per run of rows the walk gives, so several times for a
    /// block given in several runs, the case keeping what it took in the round. `None` for a block
    /// outside the blocks of the task, or a case refused (a fault of construction): what it would
    /// have taken is lost, counted, and repaired by a complete publication at the next step.
    #[inline]
    pub fn fill<R>(
        &mut self,
        block: u32,
        f: impl FnOnce(&mut ChannelFill<'_, C::Value>) -> R,
    ) -> Option<R> {
        let cases = self.cases?;
        // A writer whose output was refused at its taking loses what it would have taken.
        let Some(output) = self
            .output
            .as_deref()
            .filter(|_| self.blocks.contains(&block))
        else {
            count_lost(&cases.lost, 1);
            return None;
        };
        let round = self.round;
        match output.write(block, |case| case.for_round(round).fill(&cases.lost, f)) {
            Ok(result) => Some(result),
            Err(_) => {
                count_lost(&cases.lost, 1);
                None
            }
        }
    }

    /// Writes `value` in the case of `block` (`fill` of one value): whether it was taken.
    #[inline]
    pub fn push(&mut self, block: u32, value: C::Value) -> bool {
        self.fill(block, |fill| fill.push(value)) == Some(true)
    }

    /// Fills the head case by `f`: the head of the step and the removals, written once per step,
    /// by the task whose blocks start at the first one (or the call without a block). `None` for
    /// another task, or a case refused, counted as a loss.
    #[inline]
    pub fn head<R>(&mut self, f: impl FnOnce(&mut ChannelFill<'_, C::Value>) -> R) -> Option<R> {
        let cases = self.cases?;
        if self.blocks.start != 0 {
            return None;
        }
        let round = self.round;
        match cases.head.0.try_borrow_mut() {
            Ok(mut head) => Some(head.for_round(round).fill(&cases.lost, f)),
            Err(_) => {
                count_lost(&cases.lost, 1);
                None
            }
        }
    }

    /// The removals of the structure log after the version the run reads the changes after:
    /// what the head case says is gone. None for a complete publication.
    #[inline]
    pub fn removals(&self) -> ChannelRemovals<'w> {
        ChannelRemovals {
            share: self.share,
            since: self.since,
            lost: self.cases.map(|cases| &cases.lost),
        }
    }
}

/// The removals a writer says in its head case (`ChannelOut::removals`): those of the structure
/// log after the version its run reads the changes after.
#[derive(Clone, Copy)]
pub struct ChannelRemovals<'r> {
    share: &'r StorageShare,
    since: Option<WorldVersion>,
    lost: Option<&'r AtomicU64>,
}

impl ChannelRemovals<'_> {
    /// Calls `f` with each removal after the version the run reads after — an entity destroyed,
    /// or a component removed: the log does not say which types an entity had —, nothing for a
    /// complete publication. A gap of the log, which the plan did not see, is a loss: counted,
    /// and repaired by a complete publication at the next step.
    ///
    /// # Errors
    ///
    /// `ecs.busy`: the log refused its shared borrow, a fault of construction, never a wait.
    pub fn read(&self, f: &mut dyn FnMut(&StructureRecord)) -> Result<(), EcsError> {
        let Some(since) = self.since else {
            return Ok(());
        };
        let read = self
            .share
            .removals_since(since, &mut |_, record| f(record))?;
        if read.gap.is_some()
            && let Some(lost) = self.lost
        {
            count_lost(lost, 1);
        }
        Ok(())
    }
}

impl<C: ChannelValue> SystemNeed for ChannelOut<'_, C> {
    type State = ChannelOutState<C>;
    type Item<'a, 'b>
        = ChannelOut<'a, C>
    where
        'b: 'a;

    fn build(need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        let host = build_watch(need)?;
        if !need.blocks_claimed() {
            return Err(EcsError::DeclarationRefused {
                ty: need.system(),
                reason: BEFORE_ITS_QUERY,
            });
        }
        need.want_block_runs();
        let Some((host, feed, board)) = lend(host, (need.system(), need.rank().0)) else {
            return Ok(ChannelOutState {
                watch: RoundWatch::resting(),
                link: None,
            });
        };
        let channel = board
            .channels()
            .declare_value::<C>(ModuleName(need.module()))
            .map_err(|refused| channel_refused(&refused))?;
        let cases = Arc::new(WriterCases::new(channel));
        host.keep(Arc::clone(&cases) as Writer);
        host.note_rank(need.rank().0);
        Ok(ChannelOutState {
            watch: RoundWatch::of(feed),
            link: Some(WriterLink {
                cases,
                board: board.clone(),
                trims: 0,
                head_need: 0,
            }),
        })
    }

    fn plan(state: &mut Self::State, plan: &mut NeedPlan<'_>) -> Result<(), EcsError> {
        let owed = state.watch.plan(plan)?;
        let (Some(link), Some(feed)) = (&mut state.link, &state.watch.feed) else {
            let _ = state.watch.keep_owed(owed);
            return Ok(());
        };
        let rank = link.cases.channel.rank().raw();
        let rounds = feed.rounds();
        let blocks = plan.blocks().unwrap_or(0);
        let version = plan.version().0;
        // The first plan after a trim of the world gives back the room the cases held past their
        // need, by `frame.pipeline.trim_keep_permille`.
        let trims = plan.share().trims();
        let trimmed =
            (trims != link.trims).then(|| rounds.trim_keep_permille.load(Ordering::Relaxed));
        // The rounds owed are kept, and the trim noted, only once every case is reserved: a plan
        // that fails runs again, and reserves again what its cases missed.
        let grown = reserve_blocks::<C>(&link.cases, plan, blocks, trimmed.is_some())?
            + reserve_head::<C>(link, state.watch.removals, trimmed)?;
        link.trims = trims;
        link.cases.round.store(version, Ordering::Relaxed);
        rounds.opened.fetch_max(version, Ordering::Relaxed);
        let registry = link.board.channels();
        if grown > 0 {
            registry.note_grown(rank, grown);
        }
        if state.watch.keep_owed(owed) {
            registry.note_redone(rank);
        }
        Ok(())
    }

    fn gate(state: &Self::State, plan: &NeedPlan<'_>) -> bool {
        let _ = plan;
        state.watch.gate()
    }

    fn asks_run(state: &Self::State, plan: &NeedPlan<'_>) -> bool {
        state.watch.asks_run(plan.share())
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        state: &'a Self::State,
        ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        let cases = state.link.as_ref().map(|link| &*link.cases);
        Ok(ChannelOut {
            cases,
            // A case borrowed elsewhere is a fault of construction: its values are lost and
            // counted, never waited for.
            output: cases.and_then(|cases| cases.blocks.try_borrow().ok()),
            blocks: ctx.blocks(),
            round: cases.map_or(NEVER_FILLED, |cases| cases.round.load(Ordering::Relaxed)),
            share: ctx.share(),
            since: state.watch.since(),
            _channel: PhantomData,
        })
    }
}

/// Fixed (format): why the plan of a writer fails when its cases could not grow.
const OUTPUT_NEEDS_GROWTH_REASON: &str = "the cases of a writer of a channel could not grow to the blocks of its query: the memory was refused; the plan runs again at the next step";

/// Fixed (format): why the plan of a writer fails when a case past the round is asked of its
/// output, a fault of construction.
const CASE_OUT_OF_RANGE_REASON: &str = "a case past the blocks of the round is asked of the output of a writer of a channel, a fault of construction: the plan runs again at the next step";

/// Fixed (format): why the plan of a writer fails when one of its cases is still borrowed.
const CASE_BORROWED_REASON: &str = "a case of a writer of a channel is still borrowed at its plan, a fault of construction: nothing waits; the plan runs again at the next step";

/// Fixed (format): why `ChannelOut` is refused when the registry refuses its channel for another
/// reason than those it names.
const CHANNEL_REFUSED_REASON: &str =
    "the registry of the channels refuses its channel: read the code, and the channels";

/// The error of the plan for a round that passes the capacity of the output of the cases, its
/// growth refused (what `BlockOutput::begin_exclusive` gives): the code of `t3dd_tasks`
/// (`task.output_needs_growth`), carried through the world (`EcsError::Refused`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`
/// amendment 71), with why; a case past the round its own code; a case borrowed `case_borrowed`.
fn output_refused(error: OutputError) -> EcsError {
    match error {
        OutputError::NeedsGrowth { .. } => EcsError::Refused {
            code: error.code(),
            reason: OUTPUT_NEEDS_GROWTH_REASON,
        },
        OutputError::OutOfRange { .. } => EcsError::Refused {
            code: error.code(),
            reason: CASE_OUT_OF_RANGE_REASON,
        },
        OutputError::Busy => case_borrowed(),
    }
}

/// The error of the plan for a case of the writer still borrowed, its head case or its output: a
/// fault of construction, `task.output_busy`, never a wait.
fn case_borrowed() -> EcsError {
    EcsError::Refused {
        code: OutputError::Busy.code(),
        reason: CASE_BORROWED_REASON,
    }
}

/// The error of the building of a `ChannelOut` whose channel the registry refuses: the code the
/// registry gave (`frame.channels_full`, `frame.channel_type_mismatch`, `memory.accounts_full`,
/// or another), carried through the world (`EcsError::Refused`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` amendment 71), with its
/// remedy (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 57 point 4 (a), amendment 58 point 3).
fn channel_refused(refused: &crate::track::FrameError) -> EcsError {
    let reason = if refused.code == super::codes::CHANNELS_FULL {
        CHANNELS_FULL_REASON
    } else if refused.code == super::codes::CHANNEL_TYPE_MISMATCH {
        TYPE_MISMATCH_REASON
    } else if refused.code == t3dd_alloc::codes::ACCOUNTS_FULL {
        ACCOUNT_REFUSED_REASON
    } else {
        CHANNEL_REFUSED_REASON
    };
    EcsError::Refused {
        code: refused.code,
        reason,
    }
}

/// Reserves the cases of the blocks of a run (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 57 point 4 (d)): the output
/// grown to `blocks` cases, each case of a block reserved for the rows of a block of its own
/// archetype times the values a row gives at most, plus what it missed at its last round. After
/// a trim of the world (`trimmed`), the cases past `blocks` give their room back, and the others
/// the room past their need: any share of it would grow again at this plan (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment
/// 58 point 14). Held alone between node 10 of the step before and the tasks of this one: the cases are
/// walked without a borrow each, a case whose room suffices costs one read. The cases grown. At
/// the plan, the only moment a case allocates.
fn reserve_blocks<C: ChannelValue>(
    cases: &WriterCases<C::Value>,
    plan: &NeedPlan<'_>,
    blocks: u32,
    trimmed: bool,
) -> Result<u64, EcsError> {
    let account = cases.channel.account();
    let mut output = cases.blocks.try_borrow_mut().map_err(|_| case_borrowed())?;
    if output.capacity() < blocks {
        output.grow(blocks, || ChannelCase::new(account));
    }
    output.begin_exclusive(blocks).map_err(output_refused)?;
    let per_row = usize::try_from(C::MOST_PER_ROW).unwrap_or(usize::MAX);
    let (room, mut asked) = (cases.rooms.read().blocks, 0);
    // The need of each block, archetype by archetype in the order of the query: the runs cover
    // the blocks of the plan, in order.
    let needs = plan.block_runs().iter().flat_map(|run| {
        let need = usize::try_from(run.rows_per_block)
            .unwrap_or(usize::MAX)
            .saturating_mul(per_row);
        run.blocks.clone().map(move |_| need)
    });
    let mut held = output.cases_mut().map(|(_, case)| case);
    let mut grown = 0_u64;
    for (need, case) in needs.zip(held.by_ref()) {
        if trimmed {
            // Never under the room of the lanes it is exchanged against.
            case.give_room_back(need.max(room));
        }
        grown += u64::from(case.reserve(need, room, &mut asked));
    }
    // After a trim, the cases past the blocks of the plan give all their room back.
    if trimmed {
        held.for_each(ChannelCase::give_all_room_back);
    }
    cases.needs.blocks.store(asked, Ordering::Relaxed);
    Ok(grown)
}

/// Reserves the head case (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 57 point 4 (d), point 10): for `removals`, the
/// removals the log holds at most after the version the run reads after (none for a complete
/// publication), times the values of a removal, plus the head of the step. At the first plan
/// after a trim of the world (`trimmed`, the thousandths kept), the room past that share of what
/// the head of the last step needed is given back first, never under this need: a burst of
/// removals does not keep its room. The case grown, 1 or 0.
fn reserve_head<C: ChannelValue>(
    link: &mut WriterLink<C::Value>,
    removals: u32,
    trimmed: Option<u32>,
) -> Result<u64, EcsError> {
    let need = usize::try_from(removals)
        .unwrap_or(usize::MAX)
        .saturating_mul(usize::try_from(C::PER_REMOVAL).unwrap_or(usize::MAX))
        .saturating_add(usize::try_from(C::HEAD).unwrap_or(usize::MAX));
    let mut head = link
        .cases
        .head
        .0
        .try_borrow_mut()
        .map_err(|_| case_borrowed())?;
    let (room, mut asked) = (link.cases.rooms.read().head, 0);
    if let Some(keep_permille) = trimmed {
        let keep = TrimShare::OfNeed { keep_permille }
            .kept(link.head_need, 0)
            .max(need)
            .max(room);
        head.give_room_back(keep);
    }
    link.head_need = need;
    let grown = head.reserve(need, room, &mut asked);
    link.cases.needs.head.store(asked, Ordering::Relaxed);
    Ok(u64::from(grown))
}

#[cfg(test)]
mod tests {
    //! The channels of a module on the test's thread (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 57 point 12): what a
    //! writer hands over at each step, in which order, after which cursor, at what cost; the graph
    //! runs where the allocations are counted.

    use core::sync::atomic::{AtomicU64, Ordering};
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use t3dd_alloc::{TrimReport, TrimScope};
    use t3dd_base::test_support::Outcome;
    use t3dd_base::{TickIndex, TrackId};
    use t3dd_ecs::change::{VersionRange, WorldVersion};
    use t3dd_ecs::query::{QueryState, RowsChanged};
    use t3dd_ecs::settings::EcsSpatialSettings;
    use t3dd_ecs::spatial::{GlobalPlacement, Placement, SPATIAL_RESOURCES, SPATIAL_TYPES};
    use t3dd_ecs::{
        Component, ComponentSet, DeferredWriter, EcsError, EntityHandle, Query, ReflectedValues,
        StructureKind, SystemSetup, TypeRegistry, World, component_set, system,
    };
    use t3dd_tasks::{GraphSlot, NodeRank, RunInput, RunOutcome, VersionBase};

    use super::super::{DISPLAY_SET_TYPES, PublishCursor, PublishFeed};
    use super::{ChannelOut, ChannelValue, Writer, WriterCases};
    use crate::conductor::{OutputBoard, TrackLot, WakeHandle};
    use crate::publish::{PublishChannel, PublishSince, SlotChannels};
    use crate::settings::{FramePublishSettings, OutputBoardSettings};
    use crate::step::tests::settings::TrialSettings;
    use crate::step::tests::{TestScheduler, arm, lot_in, play, scheduler, step_lot};
    use crate::step::{
        PublishPolicy, STEP_RESOURCES, StepSystem, StepTarget, StepTemplate, StepVariant,
    };

    /// A cache of first level small enough that a few hundred entities fill several blocks.
    const SMALL_L1D: u32 = 4 * 1024;

    /// The module of the tests.
    const MODULE: t3dd_base::ModuleName = t3dd_base::ModuleName("channel_test");

    /// What the writers of the tests say: the head of a step, a removal, or a row.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    struct Said {
        kind: u32,
        index: u32,
    }

    /// Fixed (test): the head of a step that publishes the changes after a version.
    const HEAD_SINCE: u32 = 0;
    /// Fixed (test): the head of a complete publication.
    const HEAD_COMPLETE: u32 = 1;
    /// Fixed (test): an entity destroyed.
    const GONE: u32 = 2;
    /// Fixed (test): a row changed.
    const ROW: u32 = 3;

    /// The glow of an entity, marked by row: what the writers of the tests publish, and the extra
    /// values a row says past its shape (a writer that passes its form).
    #[derive(Clone, Copy, Default, PartialEq, t3dd_reflect::Reflect, Component)]
    #[reflect(name = "channel_test.glow")]
    #[component(tracking = "rows")]
    struct Glow {
        level: u32,
        extra: u32,
    }

    /// The types of the tests.
    static GLOW_TYPES: ComponentSet = component_set!(channel_test: Glow);

    /// The channel of the glows: one value a row, one a removal, one head of a step.
    struct Glows;

    impl ChannelValue for Glows {
        type Value = Said;
        const NAME: t3dd_base::NameKey = match t3dd_base::NameKey::new("channel_test_glows") {
            Ok(name) => name,
            Err(_) => panic!("the name of the channel of the tests"),
        };
        const ACCOUNT: &'static str = "channel_test.glows";
        const MOST_PER_ROW: u32 = 1;
        const PER_REMOVAL: u32 = 1;
        const HEAD: u32 = 1;
    }

    /// The channel of a burst of removals, under an account of its own: what its bytes say.
    struct Bursts;

    impl ChannelValue for Bursts {
        type Value = Said;
        const NAME: t3dd_base::NameKey = match t3dd_base::NameKey::new("channel_test_bursts") {
            Ok(name) => name,
            Err(_) => panic!("the name of the channel of the tests"),
        };
        const ACCOUNT: &'static str = "channel_test.bursts";
        const MOST_PER_ROW: u32 = 1;
        const PER_REMOVAL: u32 = 1;
        const HEAD: u32 = 1;
    }

    /// Writes the head of the step and the removals in the head case of `out`, then each row
    /// `rows` keeps in the case of its block, by run of rows: the index of each, plus its extra
    /// values.
    fn write<C: ChannelValue<Value = Said>>(
        rows: &mut Query<'_, &Glow, RowsChanged<Glow>>,
        since: PublishSince,
        out: &mut ChannelOut<'_, C>,
    ) -> Result<(), EcsError> {
        let gone = out.removals();
        let mut read = Ok(());
        out.head(|fill| {
            let kind = if since.since().is_none() {
                HEAD_COMPLETE
            } else {
                HEAD_SINCE
            };
            fill.push(Said { kind, index: 0 });
            read = gone.read(&mut |record| {
                if record.kind() == StructureKind::Destroy {
                    fill.push(Said {
                        kind: GONE,
                        index: record.entity().raw().index(),
                    });
                }
            });
        });
        read?;
        rows.for_each_run(|view| {
            let block = view.block();
            let entities = view.entities();
            let glows = view.split();
            out.fill(block, |fill| {
                for (entity, glow) in entities.iter().zip(glows) {
                    for _ in 0..=glow.extra {
                        fill.push(Said {
                            kind: ROW,
                            index: entity.raw().index(),
                        });
                    }
                }
            });
        })
    }

    /// The writer of the glows.
    #[system(module = "channel_test", phase = "publish")]
    fn write_glows(
        mut rows: Query<'_, &Glow, RowsChanged<Glow>>,
        since: PublishSince,
        mut out: ChannelOut<'_, Glows>,
    ) -> Result<(), EcsError> {
        write(&mut rows, since, &mut out)
    }

    /// The allocations the tasks of `write_bursts` made, its body counted alone.
    static BURST_TASK_ALLOCATIONS: AtomicU64 = AtomicU64::new(0);

    /// The writer of the bursts, the allocations of its body counted.
    #[system(module = "channel_test", phase = "publish")]
    fn write_bursts(
        mut rows: Query<'_, &Glow, RowsChanged<Glow>>,
        since: PublishSince,
        mut out: ChannelOut<'_, Bursts>,
    ) -> Result<(), EcsError> {
        let mut written = Ok(());
        let counted = t3dd_base::test_support::allocations_of!(
            || written = write(&mut rows, since, &mut out)
        );
        BURST_TASK_ALLOCATIONS.fetch_add(counted, Ordering::Relaxed);
        written
    }

    /// The step at which `glow_late` changes the glow of the entities of index 1.
    const LATE_TICK: u64 = 5;

    /// Changes the glow of the entity of index 1 at `LATE_TICK`, after the writers: in the phase
    /// `send`.
    #[system(module = "channel_test", phase = "send")]
    fn glow_late(
        clock: t3dd_ecs::ResourceRead<'_, crate::clock::SimClock>,
        mut rows: Query<'_, &mut Glow>,
    ) -> Result<(), EcsError> {
        if clock.tick.0 != LATE_TICK {
            return Ok(());
        }
        rows.for_each_chunk(|view| {
            let entities = view.entities();
            let mut glows = view.split();
            for (at, entity) in entities.iter().enumerate() {
                if entity.raw().index() == 1
                    && let Some(mut row) = glows.row_mut(at)
                {
                    let mut glow = *row;
                    glow.level += 1;
                    row.set_if_changed(glow);
                }
            }
        })
    }

    /// The step at which `break_late` fails its step, after the writers: the first of the second
    /// lot of eight steps.
    const BREAK_TICK: u64 = 8;

    /// Every third row brighter, at each step.
    #[system(module = "channel_test", always)]
    fn brighten_thirds(mut rows: Query<'_, &mut Glow>) -> Result<(), EcsError> {
        rows.for_each_chunk(|view| {
            let entities = view.entities();
            let mut glows = view.split();
            for (at, entity) in entities.iter().enumerate() {
                if entity.raw().index() % 3 == 0
                    && let Some(mut row) = glows.row_mut(at)
                {
                    let mut glow = *row;
                    glow.level += 1;
                    row.set_if_changed(glow);
                }
            }
        })
    }

    /// Fails the step `BREAK_TICK`, after the writers: in the phase `send`.
    #[system(module = "channel_test", phase = "send")]
    fn break_late(
        clock: t3dd_ecs::ResourceRead<'_, crate::clock::SimClock>,
    ) -> Result<(), EcsError> {
        if clock.tick.0 == BREAK_TICK {
            return Err(EcsError::Full);
        }
        Ok(())
    }

    /// A writer outside the phase `publish`.
    #[system(module = "channel_test")]
    fn writes_in_simulate(rows: Query<'_, &Glow>, _out: ChannelOut<'_, Glows>) {
        let _ = rows;
    }

    /// A writer in a family.
    #[system(
        module = "channel_test",
        phase = "publish",
        family = "channel_test_crowd"
    )]
    fn writes_in_a_family(rows: Query<'_, &Glow>, _out: ChannelOut<'_, Glows>) {
        let _ = rows;
    }

    /// A writer before its query.
    #[system(module = "channel_test", phase = "publish")]
    fn writes_before_its_query(_out: ChannelOut<'_, Glows>, rows: Query<'_, &Glow>) {
        let _ = rows;
    }

    /// A writer that changes the structure.
    #[system(module = "channel_test", phase = "publish")]
    fn writes_and_destroys(
        rows: Query<'_, &Glow>,
        _out: ChannelOut<'_, Glows>,
        _deferred: &mut DeferredWriter<'_>,
    ) {
        let _ = rows;
    }

    /// A bench whose step writes the glows (`WRITE_GLOWS`) on the world of `scene(rows, 0)`, and
    /// the entities of that world.
    fn glow_bench(rows: u32) -> Outcome<(Bench, Vec<EntityHandle>)> {
        let (world, entities) = scene(rows, 0)?;
        Ok((
            Bench::of(world, &[StepSystem::core(&WRITE_GLOWS)])?,
            entities,
        ))
    }

    /// A world of the placement, the display sets, the glows and the resources of the step, its
    /// blocks sized for a small cache: `first` entities of one archetype, then `second` of another
    /// (their global placement left out), each with a glow. The world and its entities.
    fn scene(first: u32, second: u32) -> Outcome<(World, Vec<EntityHandle>)> {
        let mut types = TypeRegistry::new();
        types.declare(&SPATIAL_TYPES);
        types.declare_resources(&SPATIAL_RESOURCES);
        types.declare(&DISPLAY_SET_TYPES);
        types.declare(&GLOW_TYPES);
        types.declare_resources(&STEP_RESOURCES);
        let mut world = World::new(
            &types.freeze()?,
            &t3dd_ecs::test_support::test_rules_with_l1d(SMALL_L1D),
        )?;
        let mut entities = Vec::new();
        for _ in 0..first {
            entities.push(world.create_now(&mut ReflectedValues(&[
                (Placement::DECL, &Placement::default()),
                (GlobalPlacement::DECL, &GlobalPlacement::default()),
                (Glow::DECL, &Glow::default()),
            ]))?);
        }
        for _ in 0..second {
            entities.push(world.create_now(&mut ReflectedValues(&[
                (Placement::DECL, &Placement::default()),
                (Glow::DECL, &Glow::default()),
            ]))?);
        }
        Ok((world, entities))
    }

    /// Changes the glow of `entities` of `world` by `change`, out of a step.
    fn glow(
        world: &mut World,
        entities: &BTreeSet<EntityHandle>,
        change: fn(&mut Glow),
    ) -> Outcome {
        let mut query = QueryState::<&mut Glow>::new(world.types())?;
        let since = world.version();
        world.query(&mut query, since)?.for_each_chunk(|view| {
            let rows = view.entities();
            let mut glows = view.split();
            for (at, entity) in rows.iter().enumerate() {
                if entities.contains(entity)
                    && let Some(mut row) = glows.row_mut(at)
                {
                    let mut changed = *row;
                    change(&mut changed);
                    row.set_if_changed(changed);
                }
            }
        })?;
        Ok(())
    }

    /// One more level.
    fn brighter(glow: &mut Glow) {
        glow.level += 1;
    }

    /// What a step handed over of a channel: its head values, the values of its blocks, and its
    /// lanes of blocks.
    #[derive(Clone, Debug, Default, PartialEq)]
    struct StepSeen {
        head: Vec<Said>,
        blocks: Vec<Said>,
        block_lanes: Vec<usize>,
        head_rooms: Vec<usize>,
    }

    impl StepSeen {
        /// The indices of the rows its blocks say, in their order.
        fn rows(&self) -> Vec<u32> {
            self.blocks
                .iter()
                .filter(|said| said.kind == ROW)
                .map(|said| said.index)
                .collect()
        }

        /// Whether its head says a complete publication.
        fn complete(&self) -> bool {
            self.head
                .first()
                .is_some_and(|said| said.kind == HEAD_COMPLETE)
        }
    }

    /// The graph of `template` with `systems`, assembled, compiled, bound for `world` and
    /// installed on `test`: its slot and its feed.
    fn install(
        test: &TestScheduler,
        template: StepTemplate,
        world: &mut World,
        systems: &[StepSystem],
    ) -> Outcome<(GraphSlot, Arc<PublishFeed>)> {
        let graph = template.assemble(&StepTarget::of(world), systems)?;
        let feed = Arc::clone(graph.publication().ok_or("a world that publishes")?);
        let bound = graph
            .compile(&test.0, None)?
            .bind(world)
            .map_err(|refused| refused.error.to_string())?;
        let slot = test.0.reserve_graph_slot()?;
        if test.0.install_graph(slot, bound).is_err() {
            return Err("the graph was not installed".into());
        }
        Ok((slot, feed))
    }

    /// A graph of steps with channels on the test's thread, and the lot it plays.
    struct Bench {
        test: TestScheduler,
        graph: GraphSlot,
        input: Option<Box<dyn RunInput>>,
        base: VersionBase,
        next: u64,
        feed: Arc<PublishFeed>,
        board: OutputBoard,
    }

    impl Bench {
        /// The graph of `template` (`with_channels` given the board when `channels`) with
        /// `systems` in `world`, its copies of the settings of the publication installed.
        fn new(
            mut world: World,
            template: StepTemplate,
            channels: bool,
            systems: &[StepSystem],
        ) -> Outcome<Self> {
            let mut registry = TrialSettings::of(&[
                ("frame", FramePublishSettings::DECL),
                ("ecs", EcsSpatialSettings::DECL),
            ]);
            let copies = registry.track_born(TrackId::MAIN, "channel_world");
            world.install_settings(copies, registry.decl_index())?;
            let board = OutputBoard::new(
                WakeHandle::of_current_thread(),
                t3dd_base::MonotonicClock::start(),
                0,
                &OutputBoardSettings::default(),
            );
            let template = if channels {
                template.with_channels(board.clone())
            } else {
                template
            };
            let test = scheduler()?;
            let base = world.version().0;
            let (slot, feed) = install(&test, template, &mut world, systems)?;
            let mut lot = step_lot(world);
            // The reserves follow the ring of the track, as at the launch of each lot.
            let steps = lot
                .slot
                .as_ref()
                .map_or(0, crate::ring::FrameSlot::capacity);
            let order = crate::ring::RingOrder::new(0, 0);
            let mut ring = crate::ring::FrameRing::new(TrackId::MAIN, 3, steps, order)?;
            lot.reserves.follow_ring(&mut ring);
            Ok(Self {
                test,
                graph: slot,
                input: Some(Box::new(lot)),
                base: VersionBase(base),
                next: 0,
                feed,
                board,
            })
        }

        /// The ordinary graph with channels of `systems` in `world`.
        fn of(world: World, systems: &[StepSystem]) -> Outcome<Self> {
            Self::new(world, StepTemplate::ordinary(), true, systems)
        }

        /// The lot of the bench.
        fn lot(&mut self) -> Outcome<&mut TrackLot> {
            lot_in(&mut **self.input.as_mut().ok_or("the lot is home")?)
        }

        /// Plays a lot of `ticks` steps, `before` given the lot first, off the count: how it
        /// ended, and the allocations it made.
        fn launch(
            &mut self,
            ticks: u32,
            before: impl FnOnce(&mut TrackLot) -> Outcome,
        ) -> Outcome<(RunOutcome, u64)> {
            let first = TickIndex(self.next);
            let lot = self.lot()?;
            arm(lot, first, ticks);
            before(lot)?;
            let input = self.input.take().ok_or("the lot is home")?;
            let (_, me, port, keep) = &mut self.test;
            let (graph, base) = (self.graph, self.base);
            let mut back = None;
            let counted = t3dd_base::test_support::allocations_of!(|| {
                back = Some(play(me, *port, keep, graph, base, input));
            });
            let back = back.ok_or("the lot came back")??;
            self.base = back.report.version_base_end;
            self.input = Some(back.input);
            self.next += u64::from(ticks);
            Ok((back.outcome, counted))
        }

        /// Plays a lot of `ticks` steps, `before` given the lot first: what each step handed over
        /// of the channel `channel`, and the allocations of the lot.
        fn play<C: ChannelValue<Value = Said>>(
            &mut self,
            ticks: u32,
            before: impl FnOnce(&mut TrackLot) -> Outcome,
        ) -> Outcome<(Vec<StepSeen>, u64)> {
            let (outcome, allocations) = self.launch(ticks, before)?;
            if !matches!(outcome, RunOutcome::Done) {
                return Err(format!("the lot ended in {outcome:?}").into());
            }
            let channel = self.channel::<C>()?;
            Ok((self.seen(channel)?, allocations))
        }

        /// What each step of the slot of the lot handed over of `channel`.
        fn seen(&mut self, channel: PublishChannel<Said>) -> Outcome<Vec<StepSeen>> {
            let slot = self.lot()?.slot.as_ref().ok_or("the slot of the lot")?;
            let channels = slot.publication().channels();
            Ok(slot
                .steps()
                .map(|step| {
                    let lanes = channels.of_step(channel, step.rank);
                    StepSeen {
                        head: lanes
                            .head
                            .iter()
                            .flat_map(|lane| lane.iter().copied())
                            .collect(),
                        blocks: lanes
                            .blocks
                            .iter()
                            .flat_map(|lane| lane.iter().copied())
                            .collect(),
                        block_lanes: lanes.blocks.iter().map(|lane| lane.capacity()).collect(),
                        head_rooms: lanes.head.iter().map(|lane| lane.capacity()).collect(),
                    }
                })
                .collect())
        }

        /// The channel of `C` in the registry of the board.
        fn channel<C: ChannelValue<Value = Said>>(&self) -> Outcome<PublishChannel<Said>> {
            Ok(self.board.channels().declare_value::<C>(MODULE)?)
        }

        /// The four counts of the channel of `C`.
        fn tally<C: ChannelValue<Value = Said>>(
            &self,
        ) -> Outcome<super::super::registry::ChannelTally> {
            let channel = self.channel::<C>()?;
            Ok(self.board.channels().tally(channel.rank().raw()))
        }

        /// Replaces the graph of the bench by a new graph of the ordinary template with channels
        /// of `systems`, compiled and bound for the world of its lot, as the conductor installs a
        /// graph that takes the place of another: a new feed, the lot kept.
        fn replace(&mut self, systems: &[StepSystem]) -> Outcome {
            let template = StepTemplate::ordinary().with_channels(self.board.clone());
            let lot = lot_in(&mut **self.input.as_mut().ok_or("the lot is home")?)?;
            let (slot, feed) = install(&self.test, template, &mut lot.world, systems)?;
            // The graph before leaves its slot, as the conductor releases a graph replaced.
            let before = core::mem::replace(&mut self.graph, slot);
            self.test.0.release_graph_slot(before)?;
            self.feed = feed;
            Ok(())
        }

        /// Trims the world of the lot, the lanes of its slot and its reserves, keeping nothing, as the lot of
        /// service does at its node S5 with its slots free.
        fn trim(&mut self) -> Outcome {
            let feed = Arc::clone(&self.feed);
            let lot = self.lot()?;
            let mut report = TrimReport::new();
            lot.world.trim(TrimScope::All, &mut report)?;
            let slot = lot.slot.as_mut().ok_or("the slot of the lot")?;
            let (_, transforms, sets) = slot.trim_measured(
                0,
                lot.reserves.reserved(),
                &mut crate::publish::GoneLanes::default(),
            );
            let slots = core::slice::from_mut(slot);
            let _ = lot
                .reserves
                .trim((transforms, sets), (0, false), slots, Some(&feed));
            lot.reserves
                .take_gone(&mut crate::publish::GoneLanes::default());
            Ok(())
        }
    }

    /// Nothing before a lot.
    fn nothing(_: &mut TrackLot) -> Outcome {
        Ok(())
    }

    /// Fixed (test): the lots that warm a writer: each case of block takes the buffers of its own
    /// column of lanes in turn, one more each lot, until every one has its room.
    const WARM_LOTS: u32 = 12;

    #[test]
    fn channel_out_allocates_nothing_once_warm() -> Outcome {
        let (world, entities) = scene(600, 60)?;
        let mut gone = entities.iter().rev().copied();
        let mut bench = Bench::of(
            world,
            &[
                StepSystem::core(&BRIGHTEN_THIRDS),
                StepSystem::core(&WRITE_GLOWS),
            ],
        )?;
        // Each step: every third row brighter (several runs of rows in a block, by `fill`); each
        // lot: two entities destroyed (the head case says them).
        let mut lot_of = |bench: &mut Bench, before: &mut dyn FnMut(&mut TrackLot) -> Outcome| {
            let mut doomed = [None, None];
            for place in &mut doomed {
                *place = gone.next();
            }
            bench.play::<Glows>(8, |lot| {
                for entity in doomed.into_iter().flatten() {
                    lot.world.destroy_now(entity)?;
                }
                before(lot)
            })
        };
        for _ in 0..WARM_LOTS {
            let _ = lot_of(&mut bench, &mut nothing)?;
        }
        let (seen, allocations) = lot_of(&mut bench, &mut nothing)?;
        assert!(
            seen.iter().all(|step| !step.blocks.is_empty()),
            "every step wrote rows"
        );
        assert!(
            seen.first().is_some_and(|step| step.head.len() == 3),
            "the head and two removals"
        );
        assert_eq!(allocations, 0, "a lot once warm");
        // A complete publication posed after the warmth: its cases already hold the rows of their
        // blocks.
        let (seen, allocations) = lot_of(&mut bench, &mut |lot| {
            lot.set_resume(PublishCursor::NEVER);
            Ok(())
        })?;
        assert!(seen.first().is_some_and(StepSeen::complete), "{seen:?}");
        assert_eq!(allocations, 0, "a complete publication once warm");
        // The trim of the point of service: the lanes that come back to the cases are completed at
        // the plans of the lots of steps, each growth counted, never in a task nor an image; the
        // growths stop, and the lots after allocate nothing.
        let grown = bench.tally::<Glows>()?.cases_grown;
        bench.trim()?;
        let mut lots = Vec::new();
        for _ in 0..WARM_LOTS {
            let before = bench.tally::<Glows>()?.cases_grown;
            let (_, allocations) = lot_of(&mut bench, &mut nothing)?;
            let growths = bench.tally::<Glows>()?.cases_grown - before;
            lots.push((allocations, growths));
        }
        assert!(
            bench.tally::<Glows>()?.cases_grown > grown,
            "the cases reserved again"
        );
        let first_still = lots
            .iter()
            .position(|&(allocations, _)| allocations == 0)
            .ok_or_else(|| format!("the growths never stop: {lots:?}"))?;
        assert!(
            lots.get(first_still..)
                .is_some_and(|after| after.iter().all(|&(allocations, _)| allocations == 0)),
            "{lots:?}"
        );
        assert!(
            lots.iter()
                .all(|&(allocations, growths)| allocations == 0 || growths > 0),
            "every allocation after the trim is a growth counted: {lots:?}"
        );
        assert_eq!(bench.tally::<Glows>()?.values_lost, 0);
        Ok(())
    }

    /// A slot that holds more steps of a channel than it ever did (a backlog) takes the lanes the
    /// reserve of the channel made ahead: no step allocates, its head and its blocks written at
    /// each of them.
    #[test]
    fn a_channel_under_a_backlog_allocates_nothing() -> Outcome {
        let (world, _) = scene(600, 60)?;
        let mut bench = Bench::of(
            world,
            &[
                StepSystem::core(&BRIGHTEN_THIRDS),
                StepSystem::core(&WRITE_GLOWS),
            ],
        )?;
        for _ in 0..WARM_LOTS {
            let _ = bench.play::<Glows>(1, nothing)?;
        }
        let (seen, allocations) = bench.play::<Glows>(16, nothing)?;
        assert!(
            seen.iter()
                .all(|step| !step.blocks.is_empty() && !step.head.is_empty()),
            "every step wrote its head and its rows"
        );
        assert_eq!(allocations, 0, "a backlog made its lanes in the steps");
        Ok(())
    }

    /// The step whose need passes the room of a channel makes everything the steps after it take:
    /// the cases of its writers come out of it at the room, and the calm steps after a burst of
    /// removals allocate nothing.
    #[test]
    fn the_steps_after_a_burst_allocate_nothing() -> Outcome {
        let (world, entities) = scene(600, 60)?;
        let mut bench = Bench::of(
            world,
            &[
                StepSystem::core(&BRIGHTEN_THIRDS),
                StepSystem::core(&WRITE_GLOWS),
            ],
        )?;
        for _ in 0..WARM_LOTS {
            let _ = bench.play::<Glows>(1, nothing)?;
        }
        let (seen, _) = bench.play::<Glows>(1, |lot| {
            for &entity in entities.iter().rev().take(300) {
                lot.world.destroy_now(entity)?;
            }
            Ok(())
        })?;
        assert!(seen.first().is_some_and(|step| step.head.len() > 300));
        let mut after = Vec::new();
        for _ in 0..WARM_LOTS {
            after.push(bench.play::<Glows>(1, nothing)?.1);
        }
        assert!(
            after.iter().all(|&allocations| allocations == 0),
            "{after:?}"
        );
        Ok(())
    }

    #[test]
    fn the_channel_cursor_stops_before_the_first_writer() -> Outcome {
        let (world, entities) = scene(40, 0)?;
        let mut bench = Bench::of(
            world,
            &[StepSystem::core(&WRITE_GLOWS), StepSystem::core(&GLOW_LATE)],
        )?;
        let late = entities.get(1).ok_or("an entity of index 1")?.raw().index();
        // The step `LATE_TICK` changes a glow after the writer: the step after it reads it.
        let (seen, _) = bench.play::<Glows>(8, nothing)?;
        let tick = usize::try_from(LATE_TICK).unwrap_or(usize::MAX);
        let after = seen.get(tick + 1).ok_or("the step after the late change")?;
        assert_eq!(after.rows(), [late], "{seen:?}");
        // The cursor is just before the version of the writer at the last step.
        let cursor = bench.feed.rounds().cursor().since().ok_or("a cursor")?;
        let end = bench.lot()?.world.version();
        assert!(cursor < end);
        Ok(())
    }

    #[test]
    fn a_round_never_handed_is_written_again() -> Outcome {
        let (world, entities) = scene(40, 0)?;
        let mut bench = Bench::of(
            world,
            &[
                StepSystem::core(&WRITE_GLOWS),
                StepSystem::core(&BREAK_LATE),
            ],
        )?;
        let _ = bench.play::<Glows>(8, nothing)?;
        // The step `BREAK_TICK` fails after the writer ran: its round is never handed over.
        let changed = BTreeSet::from([*entities.get(4).ok_or("an entity")?]);
        let (outcome, _) = bench.launch(8, |lot| glow(&mut lot.world, &changed, brighter))?;
        assert!(!matches!(outcome, RunOutcome::Done), "{outcome:?}");
        // The hook of end of a lot leaves the step its world is still in, as the conductor does.
        bench.lot()?.world.abandon_step();
        let redone = bench.tally::<Glows>()?.rounds_redone;
        // Nothing moves any more: the writer runs again all the same, and says the row.
        let (seen, _) = bench.play::<Glows>(1, nothing)?;
        let index = entities.get(4).ok_or("an entity")?.raw().index();
        assert_eq!(
            seen.first().map(StepSeen::rows),
            Some(vec![index]),
            "{seen:?}"
        );
        assert!(bench.tally::<Glows>()?.rounds_redone > redone);
        Ok(())
    }

    #[test]
    fn channel_writers_rest_with_nothing_to_write() -> Outcome {
        // Without a slot, the step is never open to the writers.
        let (mut bench, entities) = glow_bench(40)?;
        let all: BTreeSet<EntityHandle> = entities.iter().copied().collect();
        let (outcome, _) = bench.launch(4, |lot| {
            lot.slot = None;
            glow(&mut lot.world, &all, brighter)
        })?;
        assert!(matches!(outcome, RunOutcome::Done), "{outcome:?}");
        assert_eq!(
            bench.feed.rounds().opened.load(Ordering::Relaxed),
            0,
            "no round opened without a slot"
        );
        // Under « the last step of a lot », the writer runs at that step only.
        let (world, entities) = scene(40, 0)?;
        let all: BTreeSet<EntityHandle> = entities.iter().copied().collect();
        let variant = StepVariant {
            publish: PublishPolicy::LastOfLot,
            ..StepVariant::default()
        };
        let mut bench = Bench::new(
            world,
            StepTemplate::new(variant),
            true,
            &[StepSystem::core(&WRITE_GLOWS)],
        )?;
        let _ = bench.play::<Glows>(4, nothing)?;
        let (seen, _) = bench.play::<Glows>(4, |lot| glow(&mut lot.world, &all, brighter))?;
        let wrote: Vec<bool> = seen.iter().map(|step| !step.head.is_empty()).collect();
        assert_eq!(wrote, [false, false, false, true]);
        assert_eq!(seen.last().map(|step| step.rows().len()), Some(all.len()));
        Ok(())
    }

    #[test]
    fn a_channel_after_a_gap_of_the_log_is_complete() -> Outcome {
        let (mut bench, entities) = glow_bench(40)?;
        let _ = bench.play::<Glows>(4, nothing)?;
        // A removal after the cursor, then more steps than the log keeps, the writer shut out by
        // lots without a slot: the log loses the removal.
        let doomed = *entities.first().ok_or("an entity")?;
        let window = bench.lot()?.world.rules().log_window();
        let mut first = true;
        for _ in 0..=window / 8 + 1 {
            let (outcome, _) = bench.launch(8, |lot| {
                lot.slot = None;
                if core::mem::take(&mut first) {
                    lot.world.destroy_now(doomed)?;
                }
                Ok(())
            })?;
            assert!(matches!(outcome, RunOutcome::Done), "{outcome:?}");
        }
        let (seen, _) = bench.play::<Glows>(1, |lot| {
            let mut slot = crate::ring::FrameSlot::new(TrackId::MAIN, 64);
            slot.restart(lot.plan.first);
            lot.slot = Some(slot);
            Ok(())
        })?;
        let step = seen.first().ok_or("a step")?;
        assert!(step.complete(), "{seen:?}");
        assert_eq!(step.rows().len(), entities.len() - 1, "every row");
        Ok(())
    }

    #[test]
    fn a_world_that_empties_says_its_step() -> Outcome {
        let (mut world, entities) = scene(12, 0)?;
        // An entity the query of the writer never sees: its removal moves none of its types.
        let stranger = world.create_now(&mut ReflectedValues(&[(
            Placement::DECL,
            &Placement::default(),
        )]))?;
        let mut bench = Bench::of(world, &[StepSystem::core(&WRITE_GLOWS)])?;
        let _ = bench.play::<Glows>(2, nothing)?;
        // A removal alone asks the writer to run: its head says it.
        let (seen, _) = bench.play::<Glows>(1, |lot| Ok(lot.world.destroy_now(stranger)?))?;
        let step = seen.first().ok_or("a step")?;
        assert_eq!(
            step.head.get(1),
            Some(&Said {
                kind: GONE,
                index: stranger.raw().index()
            }),
            "{seen:?}"
        );
        // Every entity destroyed: no block is left, the writer is called once, without a row,
        // and its head says the step and the removals.
        let (seen, _) = bench.play::<Glows>(1, |lot| {
            for &entity in &entities {
                lot.world.destroy_now(entity)?;
            }
            Ok(())
        })?;
        let step = seen.first().ok_or("a step")?;
        assert!(step.blocks.is_empty());
        assert_eq!(step.head.first().map(|said| said.kind), Some(HEAD_SINCE));
        let gone: BTreeSet<u32> = step
            .head
            .iter()
            .filter(|said| said.kind == GONE)
            .map(|said| said.index)
            .collect();
        let all: BTreeSet<u32> = entities.iter().map(|entity| entity.raw().index()).collect();
        assert_eq!(gone, all);
        // A complete publication of the empty world: its head alone, which says « complete ».
        let (seen, _) = bench.play::<Glows>(1, |lot| {
            lot.set_resume(PublishCursor::NEVER);
            Ok(())
        })?;
        let step = seen.first().ok_or("a step")?;
        assert_eq!(
            step.head,
            [Said {
                kind: HEAD_COMPLETE,
                index: 0
            }]
        );
        assert!(step.blocks.is_empty());
        Ok(())
    }

    #[test]
    fn many_removals_fit_the_head_case() -> Outcome {
        let burst = 3_000;
        let (world, entities) = scene(burst + 40, 0)?;
        let account = t3dd_alloc::declare_account(Bursts::ACCOUNT)?;
        let mut bench = Bench::of(world, &[StepSystem::core(&WRITE_BURSTS)])?;
        let _ = bench.play::<Bursts>(2, nothing)?;
        let before = account.stats().reserved_bytes;
        let doomed: Vec<EntityHandle> = entities.iter().take(3_000).copied().collect();
        let before_burst = BURST_TASK_ALLOCATIONS.load(Ordering::Relaxed);
        let room_of_burst = usize::try_from(burst / 2).unwrap_or(usize::MAX);
        let (seen, _) = bench.play::<Bursts>(2, |lot| {
            for &entity in &doomed {
                lot.world.destroy_now(entity)?;
            }
            Ok(())
        })?;
        let step = seen.first().ok_or("a step")?;
        let gone = step.head.iter().filter(|said| said.kind == GONE).count();
        assert_eq!(gone, doomed.len(), "every removal in the head case");
        assert_eq!(bench.tally::<Bursts>()?.values_lost, 0, "nothing lost");
        assert_eq!(
            BURST_TASK_ALLOCATIONS.load(Ordering::Relaxed),
            before_burst,
            "nothing allocated in the task: the head case reserved at the plan"
        );
        // A lot that writes at each step: the buffer of the burst comes back to the head case.
        let rest: BTreeSet<EntityHandle> = entities.iter().skip(doomed.len()).copied().collect();
        let _ = bench.play::<Bursts>(2, |lot| glow(&mut lot.world, &rest, brighter))?;
        let peak = account.stats().reserved_bytes;
        assert!(peak > before, "the head reserved for the burst");
        // The trim of the point of service gives the room of the burst back: the lanes of the slot
        // at the trim, the head case at the first plan after it; no head lane holds it after.
        bench.trim()?;
        let (seen, _) = bench.play::<Bursts>(2, |lot| glow(&mut lot.world, &rest, brighter))?;
        let rooms: Vec<usize> = seen
            .iter()
            .flat_map(|step| step.head_rooms.iter().copied())
            .collect();
        assert!(!rooms.is_empty(), "the writer ran after the trim");
        assert!(
            rooms.iter().all(|&room| room < room_of_burst),
            "a head that keeps the room of a burst: {rooms:?}"
        );
        assert!(account.stats().reserved_bytes < peak);
        Ok(())
    }

    #[test]
    fn a_lost_value_is_repaired_by_a_complete_publication() -> Outcome {
        let (mut bench, entities) = glow_bench(200)?;
        let all: BTreeSet<EntityHandle> = entities.iter().copied().collect();
        let _ = bench.play::<Glows>(2, nothing)?;
        let grown = bench.tally::<Glows>()?.cases_grown;
        // Every row brighter, and one row that says far more than its shape: the values past the
        // room of its case are lost, counted, and the next step is a complete publication, which
        // fits its grown case and is not repeated.
        let loud = BTreeSet::from([*entities.get(3).ok_or("an entity")?]);
        let (seen, _) = bench.play::<Glows>(3, |lot| {
            glow(&mut lot.world, &all, brighter)?;
            glow(&mut lot.world, &loud, |glow| glow.extra = 1_000)
        })?;
        let lost = bench.tally::<Glows>()?.values_lost;
        assert!(lost > 0, "values lost");
        let completes: Vec<bool> = seen.iter().map(StepSeen::complete).collect();
        assert_eq!(completes, [false, true, false], "{seen:?}");
        assert_eq!(
            bench.tally::<Glows>()?.values_lost,
            lost,
            "the repair lost nothing"
        );
        assert!(
            bench.tally::<Glows>()?.cases_grown > grown,
            "the case grew by what it missed"
        );
        let repaired = seen.get(1).ok_or("the repair")?;
        assert!(
            repaired.rows().len() >= entities.len(),
            "every row, the loud one too"
        );
        // The loss is said once, by the conductor between two cycles, never by node 10.
        let mut said = Vec::new();
        bench
            .board
            .channels()
            .say_losses(&mut |channel, values| said.push((channel.rank, values)));
        assert_eq!(said.len(), 1, "{said:?}");
        let mut again = 0;
        bench.board.channels().say_losses(&mut |_, _| again += 1);
        assert_eq!(again, 0, "said once per run of losses");
        Ok(())
    }

    #[test]
    fn two_runs_of_a_block_fill_one_case() -> Outcome {
        let (mut bench, entities) = glow_bench(40)?;
        let _ = bench.play::<Glows>(2, nothing)?;
        let picked: Vec<EntityHandle> = [2, 3, 7, 8]
            .iter()
            .filter_map(|&at| entities.get(at).copied())
            .collect();
        let changed: BTreeSet<EntityHandle> = picked.iter().copied().collect();
        let (seen, _) = bench.play::<Glows>(1, |lot| glow(&mut lot.world, &changed, brighter))?;
        let step = seen.first().ok_or("a step")?;
        let indices: Vec<u32> = picked.iter().map(|entity| entity.raw().index()).collect();
        assert_eq!(step.rows(), indices, "both runs, in order");
        assert_eq!(step.block_lanes.len(), 1, "one case, one lane");
        assert_eq!(
            step.blocks.len(),
            indices.len(),
            "the length of the lane is their count"
        );
        Ok(())
    }

    #[test]
    fn head_and_block_lanes_never_mix() -> Outcome {
        let burst = 2_000_usize;
        let (mut bench, entities) = glow_bench(2_100)?;
        let rest: BTreeSet<EntityHandle> = entities.iter().skip(burst).copied().collect();
        let _ = bench.play::<Glows>(2, nothing)?;
        let doomed: Vec<EntityHandle> = entities.iter().take(burst).copied().collect();
        let _ = bench.play::<Glows>(8, |lot| {
            for &entity in &doomed {
                lot.world.destroy_now(entity)?;
            }
            Ok(())
        })?;
        for _ in 0..4 {
            let (seen, _) = bench.play::<Glows>(8, |lot| glow(&mut lot.world, &rest, brighter))?;
            for step in &seen {
                assert!(
                    step.block_lanes.iter().all(|&room| room < burst),
                    "a lane of blocks with the room of a head: {:?}",
                    step.block_lanes
                );
            }
        }
        Ok(())
    }

    /// The error of assembling `system` in a world of the tests with channels.
    fn refused(system: &'static t3dd_ecs::SystemDecl) -> Outcome<t3dd_base::EngineError> {
        let (world, _) = scene(4, 0)?;
        // The family of the writer declared in a family, so that it is built and refused there.
        let mut families = crate::family::Families::new();
        crate::test_support::declare_test_family(
            &mut families,
            MODULE,
            t3dd_base::test_support::name_key("channel_test_crowd"),
            crate::family::FamilyCadence::EveryStep,
            None,
        )?;
        let template = StepTemplate::ordinary().with_families(families);
        match template.assemble(&StepTarget::of(&world), &[StepSystem::core(system)]) {
            Ok(_) => Err(format!("{} is refused", system.name).into()),
            Err(error) => Ok(error),
        }
    }

    #[test]
    fn channel_out_outside_publish_in_a_family_before_its_query_or_in_a_structural_system_is_refused()
    -> Outcome {
        let (world, _) = scene(4, 0)?;
        for (system, reason) in [
            (&WRITES_IN_SIMULATE, super::OUTSIDE_PUBLISH),
            (&WRITES_IN_A_FAMILY, super::IN_A_FAMILY),
            (&WRITES_BEFORE_ITS_QUERY, super::BEFORE_ITS_QUERY),
        ] {
            let setup = SystemSetup::new(world.id(), world.types(), NodeRank(1));
            let Err(error) = system.build_for(&setup) else {
                return Err(format!("{} is refused", system.name).into());
            };
            assert_eq!(
                error,
                EcsError::DeclarationRefused {
                    ty: system.name,
                    reason
                }
            );
        }
        let setup = SystemSetup::new(world.id(), world.types(), NodeRank(1));
        let built = WRITES_AND_DESTROYS.build_for(&setup);
        assert!(
            matches!(built, Err(EcsError::DeclarationRefused { .. })),
            "a system that changes the structure is not called without blocks"
        );
        Ok(())
    }

    #[test]
    fn a_refused_channel_out_says_what_to_change() -> Outcome {
        for (system, remedy) in [
            (
                &WRITES_IN_SIMULATE,
                "declare the system in the phase publish",
            ),
            (
                &WRITES_BEFORE_ITS_QUERY,
                "write ChannelOut after the query that gives its blocks",
            ),
            (&WRITES_IN_A_FAMILY, "declare the system outside a family"),
            (
                &WRITES_AND_DESTROYS,
                "write the structure in another system",
            ),
        ] {
            let error = refused(system)?;
            assert_eq!(error.code, t3dd_ecs::codes::DECLARATION_REFUSED);
            let text = error.to_string();
            assert!(
                text.contains(system.name) && text.contains(remedy),
                "{text}"
            );
            assert!(!text.contains("take the quota away"), "{text}");
            assert_eq!(
                error.message.template().hint,
                Some("the reason says what to change")
            );
        }
        Ok(())
    }

    #[test]
    fn a_channel_out_without_a_host_rests() -> Outcome {
        let (world, entities) = scene(40, 0)?;
        let all: BTreeSet<EntityHandle> = entities.iter().copied().collect();
        // A template not given the board: the writer is built at rest, the graph assembled.
        let mut bench = Bench::new(
            world,
            StepTemplate::ordinary(),
            false,
            &[StepSystem::core(&WRITE_GLOWS)],
        )?;
        let (seen, _) = bench.play::<Glows>(4, |lot| glow(&mut lot.world, &all, brighter))?;
        assert!(
            seen.iter()
                .all(|step| step.head.is_empty() && step.blocks.is_empty())
        );
        assert_eq!(
            bench.feed.rounds().opened.load(Ordering::Relaxed),
            0,
            "it never ran"
        );
        Ok(())
    }

    #[test]
    fn node_ten_hands_the_cases_over_without_a_copy() -> Outcome {
        let account = t3dd_alloc::declare_account("channel_test.exchange")?;
        let registry = super::super::ChannelRegistry::new(1);
        let channel = registry.declare::<u32>(Glows::NAME, MODULE, account)?;
        let cases = WriterCases::new(channel);
        let round = 7_u64;
        cases.round.store(round, Ordering::Relaxed);
        let mut written = Vec::new();
        {
            let mut output = cases.blocks.try_borrow_mut().map_err(|_| "the output")?;
            output.grow(3, || super::ChannelCase::new(account));
            output.begin(3)?;
            for block in 0..3_u32 {
                output.write(block, |case| {
                    let _ = case.reserve(4, 0, &mut 0);
                    let case = case.for_round(round);
                    case.values.push(block);
                    case.values.push(block + 10);
                    written.push(case.values.as_ptr().addr());
                })?;
            }
        }
        let writer: Writer = Arc::new(cases);
        let mut slot = SlotChannels::new(2);
        let handed = writer.hand_over(
            &mut slot,
            VersionRange {
                start: WorldVersion(round),
                end: WorldVersion(round + 1),
            },
            &mut super::ChannelsReserve::default(),
        );
        assert_eq!(handed.values, Some(6));
        let lanes = slot.lane(channel);
        let given: Vec<usize> = lanes
            .blocks
            .iter()
            .map(|lane| lane.as_ptr().addr())
            .collect();
        assert_eq!(given, written, "the very buffers the writer filled");
        assert!(lanes.values().copied().eq([0, 10, 1, 11, 2, 12]));
        Ok(())
    }

    /// A step of fewer blocks raises the room: the cases past its blocks, which a later step of
    /// more blocks hands over, hold it too, so that no lane below the room goes round; a case never
    /// used is not made.
    #[test]
    fn the_cases_past_the_blocks_of_a_rise_hold_the_room() -> Outcome {
        let account = t3dd_alloc::declare_account("channel_test.idle_cases")?;
        let registry = super::super::ChannelRegistry::new(1);
        let channel = registry.declare::<u32>(Glows::NAME, MODULE, account)?;
        let cases = WriterCases::new(channel);
        {
            let mut output = cases.blocks.try_borrow_mut().map_err(|_| "the output")?;
            output.grow(4, || super::ChannelCase::new(account));
            for (_, case) in output.cases_mut().take(3) {
                let _ = case.reserve(4, 0, &mut 0);
            }
            output.begin_exclusive(1)?;
        }
        let grown = super::ChannelWriter::raise_cases(
            &cases,
            super::ChannelRooms {
                head: 0,
                blocks: 64,
            },
        );
        assert_eq!(grown, 3);
        let mut output = cases.blocks.try_borrow_mut().map_err(|_| "the output")?;
        let rooms: Vec<usize> = output
            .cases_mut()
            .map(|(_, case)| case.values.capacity())
            .collect();
        assert_eq!(rooms, [64, 64, 64, 0]);
        Ok(())
    }

    /// The channel of a world that shrinks, under an account of its own: what its bytes say.
    struct Shrinks;

    impl ChannelValue for Shrinks {
        type Value = Said;
        const NAME: t3dd_base::NameKey = match t3dd_base::NameKey::new("channel_test_shrinks") {
            Ok(name) => name,
            Err(_) => panic!("the name of the channel of the tests"),
        };
        const ACCOUNT: &'static str = "channel_test.shrinks";
        const MOST_PER_ROW: u32 = 1;
        const PER_REMOVAL: u32 = 1;
        const HEAD: u32 = 1;
    }

    /// The writer of the shrinks.
    #[system(module = "channel_test", phase = "publish")]
    fn write_shrinks(
        mut rows: Query<'_, &Glow, RowsChanged<Glow>>,
        since: PublishSince,
        mut out: ChannelOut<'_, Shrinks>,
    ) -> Result<(), EcsError> {
        write(&mut rows, since, &mut out)
    }

    /// A feed that handed rounds over goes back on a resume and owes a round: the first graph of
    /// a world, whose slots were taken back, has its writers read again from the resume although
    /// nothing they watch moved since (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 58 point 13).
    #[test]
    fn a_resume_on_a_feed_that_handed_rounds_reads_again() -> Outcome {
        let (mut bench, entities) = glow_bench(40)?;
        let _ = bench.play::<Glows>(2, nothing)?;
        let resume = bench.lot()?.world.version();
        let changed = BTreeSet::from([*entities.get(5).ok_or("an entity")?]);
        let (seen, _) = bench.play::<Glows>(2, |lot| glow(&mut lot.world, &changed, brighter))?;
        let index = entities.get(5).ok_or("an entity")?.raw().index();
        assert_eq!(seen.first().map(StepSeen::rows), Some(vec![index]));
        // The slot that held that step was taken back: the lot carries the resume, nothing moves.
        let (seen, _) = bench.play::<Glows>(1, |lot| {
            lot.set_resume(PublishCursor::at(WorldVersion(resume.0.saturating_sub(1))));
            Ok(())
        })?;
        assert_eq!(
            seen.first().map(StepSeen::rows),
            Some(vec![index]),
            "read again from the resume: {seen:?}"
        );
        Ok(())
    }

    /// What a slot says it published is never later than the cursor of the channels: a resume
    /// read from it makes the channels publish again all that a stage lost (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment
    /// 58 point 13).
    #[test]
    fn the_slot_never_says_later_than_the_channels() -> Outcome {
        let (mut bench, entities) = glow_bench(40)?;
        let all: BTreeSet<EntityHandle> = entities.iter().copied().collect();
        for _ in 0..3 {
            let _ = bench.play::<Glows>(2, |lot| glow(&mut lot.world, &all, brighter))?;
            let through = bench
                .lot()?
                .slot
                .as_ref()
                .and_then(|slot| slot.publication().through())
                .ok_or("the slot published")?;
            let cursor = bench.feed.rounds().cursor();
            assert!(
                through.no_later_than(cursor),
                "{through:?} later than {cursor:?}"
            );
        }
        Ok(())
    }

    /// A plan that fails keeps the rounds owed it saw unkept: its next plan runs again
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 58 point 16).
    #[test]
    fn a_plan_that_fails_keeps_no_round_owed() -> Outcome {
        let (bench, _) = glow_bench(4)?;
        let mut watch = super::RoundWatch::of(&bench.feed);
        let rounds = bench.feed.rounds();
        rounds.owe();
        let owed = rounds.owed();
        // The plan failed: nothing kept, the watch still sees a round owed.
        assert_ne!(watch.owed, owed);
        assert!(watch.keep_owed(owed), "kept once the plan succeeds");
        assert!(!watch.keep_owed(owed), "and only once");
        Ok(())
    }

    /// The cases of the blocks give their room back at the first plan after a trim: a world grown
    /// then emptied keeps none of the room of its biggest step (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 58 point 14).
    #[test]
    fn the_cases_of_blocks_give_their_room_back_after_a_trim() -> Outcome {
        let (world, entities) = scene(3_000, 0)?;
        let account = t3dd_alloc::declare_account(Shrinks::ACCOUNT)?;
        let mut bench = Bench::of(world, &[StepSystem::core(&WRITE_SHRINKS)])?;
        let _ = bench.play::<Shrinks>(2, nothing)?;
        let peak = account.stats().reserved_bytes;
        let kept: BTreeSet<EntityHandle> = entities.iter().skip(2_960).copied().collect();
        let _ = bench.play::<Shrinks>(2, |lot| {
            for entity in entities.iter().take(2_960) {
                lot.world.destroy_now(*entity)?;
            }
            Ok(())
        })?;
        bench.trim()?;
        let _ = bench.play::<Shrinks>(2, |lot| glow(&mut lot.world, &kept, brighter))?;
        let after = account.stats().reserved_bytes;
        assert!(
            after < peak / 4,
            "the room of the biggest step kept: {peak} {after}"
        );
        Ok(())
    }

    /// A channel the registry refuses says the code the registry gave and its remedy.
    #[test]
    fn a_channel_refused_by_the_registry_says_its_code() -> Outcome {
        let (world, _) = scene(4, 0)?;
        let board = OutputBoard::new(
            WakeHandle::of_current_thread(),
            t3dd_base::MonotonicClock::start(),
            0,
            &OutputBoardSettings::default(),
        );
        let account = t3dd_alloc::declare_account("channel_test.full")?;
        for at in 0..crate::settings::FrameChannelSettings::default().max {
            let name = format!("filler_{at}");
            board.channels().declare::<u32>(
                t3dd_base::test_support::name_key(&name),
                MODULE,
                account,
            )?;
        }
        let refused = StepTemplate::ordinary()
            .with_channels(board)
            .assemble(&StepTarget::of(&world), &[StepSystem::core(&WRITE_GLOWS)]);
        let Err(error) = refused else {
            return Err("a full registry refuses the channel".into());
        };
        // The very code of the registry, the system named, and the remedy.
        assert_eq!(error.code, super::super::codes::CHANNELS_FULL);
        let text = error.to_string();
        assert!(
            text.contains(WRITE_GLOWS.name) && text.contains("raise frame.channels.max"),
            "{text}"
        );
        assert_eq!(
            error.message.template().hint,
            Some("the reason says what to change")
        );
        Ok(())
    }

    /// What the output of the cases refuses carries the code of `t3dd_tasks` through the world: a
    /// room refused is `task.output_needs_growth`, a case borrowed `task.output_busy`.
    #[test]
    fn a_refusal_of_the_output_keeps_its_kind() {
        use t3dd_base::HasErrorCode;
        let refused = t3dd_tasks::OutputError::NeedsGrowth {
            wanted: 2,
            capacity: 1,
        };
        let error = super::output_refused(refused);
        assert_eq!(error.code(), refused.code());
        assert!(matches!(error, EcsError::Refused { .. }), "{error:?}");
        assert_eq!(
            super::case_borrowed().code(),
            t3dd_tasks::OutputError::Busy.code(),
            "a case borrowed says task.output_busy"
        );
    }

    /// Without a host, a system whose parameters rest says it once per building of the system.
    #[test]
    fn a_system_at_rest_says_it_once() {
        assert!(super::say_idle(None, ("channel_test.once", 3)));
        assert!(
            !super::say_idle(None, ("channel_test.once", 3)),
            "its other parameter"
        );
        assert!(
            super::say_idle(None, ("channel_test.once", 4)),
            "another node"
        );
    }

    /// A loss of a channel never makes a slot say a complete publication: the repair of the
    /// channel alone leaves the `after` of the placements, so that a view that waits for its
    /// complete publication never opens on that slot (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 58 point 13 (d)).
    #[test]
    fn a_loss_of_a_channel_never_says_a_complete_slot() -> Outcome {
        let (mut bench, entities) = glow_bench(200)?;
        let all: BTreeSet<EntityHandle> = entities.iter().copied().collect();
        let loud = BTreeSet::from([*entities.get(3).ok_or("an entity")?]);
        let _ = bench.play::<Glows>(2, nothing)?;
        // A step that loses values: the cursor of the channels goes to « never ».
        let _ = bench.play::<Glows>(1, |lot| {
            glow(&mut lot.world, &all, brighter)?;
            glow(&mut lot.world, &loud, |glow| glow.extra = 1_000)
        })?;
        assert!(bench.tally::<Glows>()?.values_lost > 0, "values lost");
        // The repair: a complete publication of the channel, not of the placements.
        let (seen, _) = bench.play::<Glows>(1, nothing)?;
        assert!(seen.first().is_some_and(StepSeen::complete), "{seen:?}");
        let after = bench
            .lot()?
            .slot
            .as_ref()
            .and_then(|slot| slot.publication().after())
            .ok_or("the slot noted its publication")?;
        assert_ne!(after, PublishCursor::NEVER, "never a complete slot");
        Ok(())
    }

    /// A case past the blocks of the plan, never filled again, gives all its room back at a trim,
    /// what it missed at its last round forgotten (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 58 point 14).
    #[test]
    fn a_case_past_the_blocks_forgets_what_it_missed() -> Outcome {
        let account = t3dd_alloc::declare_account("channel_test.past_blocks")?;
        let mut case = super::ChannelCase::<Said>::new(account);
        case.values = t3dd_alloc::FrameBuffer::new(account, 10);
        case.missed = 50;
        case.give_all_room_back();
        assert_eq!(case.values.capacity(), 0);
        assert_eq!(case.missed, 0);
        Ok(())
    }

    /// A system that defers changes of the structure, in the phase `publish`: they wait for a point
    /// of application, none of which comes in or after the phase within the step.
    #[system(module = "channel_test", phase = "publish")]
    fn defers_in_publish(rows: Query<'_, &Glow>, _deferred: &mut DeferredWriter<'_>) {
        let _ = rows;
    }

    /// An exclusive system in the phase `publish`: it would change the world at once.
    #[system(module = "channel_test", exclusive, phase = "publish")]
    fn exclusive_in_publish(world: &mut World) -> Result<(), EcsError> {
        let _ = world;
        Ok(())
    }

    /// An exclusive system of the phase `publish` is refused at the assembly, with what to change;
    /// a system that defers its changes of the structure is not (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 58 point
    /// 22).
    #[test]
    fn an_exclusive_system_in_publish_is_refused() -> Outcome {
        let (world, _) = scene(4, 0)?;
        let refused = StepTemplate::ordinary().assemble(
            &StepTarget::of(&world),
            &[StepSystem::core(&EXCLUSIVE_IN_PUBLISH)],
        );
        let Err(error) = refused else {
            return Err("an exclusive system of publication is refused".into());
        };
        assert_eq!(error.code, crate::step::codes::STRUCTURE_IN_PUBLISH);
        let text = error.to_string();
        assert!(text.contains(EXCLUSIVE_IN_PUBLISH.name), "{text}");
        assert!(
            error.message.template().hint.is_some(),
            "it says what to change"
        );
        let deferred = StepTemplate::ordinary().assemble(
            &StepTarget::of(&world),
            &[StepSystem::core(&DEFERS_IN_PUBLISH)],
        );
        assert!(deferred.is_ok(), "a change deferred passes");
        Ok(())
    }

    /// What `reads_since` saw at its last run: 0 never run, 1 the changes after a version, 2 a
    /// complete publication.
    static SINCE_SEEN: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(0);

    /// A system with a `PublishSince` alone: it notes what it was told.
    #[system(module = "channel_test", phase = "publish")]
    fn reads_since(since: PublishSince) {
        let seen = if since.since().is_none() { 2 } else { 1 };
        SINCE_SEEN.store(seen, Ordering::Relaxed);
    }

    /// A graph that takes the place of another with a system more that has a `PublishSince`
    /// alone, given the resume of the graph before: that system is told a complete publication, as
    /// every new feed opens its channels complete (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 58 point 13 (c)).
    #[test]
    fn a_graph_that_adds_a_system_of_publish_since_alone_publishes_complete() -> Outcome {
        let (mut bench, _) = glow_bench(40)?;
        let _ = bench.play::<Glows>(4, nothing)?;
        let through = bench
            .lot()?
            .slot
            .as_ref()
            .and_then(|slot| slot.publication().through())
            .ok_or("the slot published")?;
        bench.replace(&[
            StepSystem::core(&WRITE_GLOWS),
            StepSystem::core(&READS_SINCE),
        ])?;
        let _ = bench.play::<Glows>(1, |lot| {
            lot.set_resume(through);
            Ok(())
        })?;
        assert_eq!(SINCE_SEEN.load(Ordering::Relaxed), 2, "since() is None");
        Ok(())
    }

    /// A graph without a parameter of a channel between two graphs of the same writers: the
    /// third opens its channels complete, and its consumer receives what changed while the second
    /// ran (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 58 point 13 (c)).
    #[test]
    fn a_graph_after_a_graph_without_writers_publishes_what_changed_meanwhile() -> Outcome {
        let (mut bench, entities) = glow_bench(40)?;
        let _ = bench.play::<Glows>(4, nothing)?;
        bench.replace(&[])?;
        let changed = BTreeSet::from([*entities.get(6).ok_or("an entity")?]);
        let (outcome, _) = bench.launch(2, |lot| glow(&mut lot.world, &changed, brighter))?;
        assert!(matches!(outcome, RunOutcome::Done), "{outcome:?}");
        // Where the graph after goes on: past the change made while the second graph ran.
        let resume = PublishCursor::at(bench.lot()?.world.version());
        bench.replace(&[StepSystem::core(&WRITE_GLOWS)])?;
        let (seen, _) = bench.play::<Glows>(1, |lot| {
            lot.set_resume(resume);
            Ok(())
        })?;
        let step = seen.first().ok_or("a step")?;
        let index = entities.get(6).ok_or("an entity")?.raw().index();
        assert!(step.complete(), "{seen:?}");
        assert!(step.rows().contains(&index), "{seen:?}");
        Ok(())
    }
}
