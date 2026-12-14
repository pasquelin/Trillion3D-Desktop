//! The channels a module writes from its systems (`docs/design/frame.md` amendment 57): a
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
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use atomic_refcell::{AtomicRef, AtomicRefCell};
use t3dd_alloc::{CacheAligned, FrameBuffer, MemoryAccount};
use t3dd_base::{ModuleName, NameKey};
use t3dd_ecs::change::{VersionRange, WorldVersion};
use t3dd_ecs::{EcsError, NeedBuild, NeedPlan, RunCtx, StorageShare, StructureRecord, SystemNeed};
use t3dd_tasks::BlockOutput;

use super::channel::{PublishChannel, SlotChannels};
use super::lanes::TrimShare;
use super::node::{PublishCursor, PublishFeed};
use crate::conductor::OutputBoard;
use crate::ring::FrameSlot;
use crate::step::PhaseName;

/// A channel of a module, named by a type of its own (`frame.md` amendment 57 point 2): the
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
    /// The values a writer gives at most for a removal, in its head case.
    const PER_REMOVAL: u32 = 0;
    /// The values of the head of a step a writer gives, in its head case: the head of the step,
    /// which says « complete ».
    const HEAD: u32 = 0;
}

/// Fixed (format): why `ChannelOut` or `PublishSince` is refused outside the phase `publish`.
const OUTSIDE_PUBLISH: &str = "it writes a channel, which only a system of the phase publish does: declare the system in the phase publish (phase = \"publish\")";

/// Fixed (format): why `ChannelOut` or `PublishSince` is refused in a family.
const IN_A_FAMILY: &str = "it writes a channel, which a member of a family may miss the complete publication of: declare the system outside a family";

/// Fixed (format): why `ChannelOut` is refused before the query that gives its blocks.
const BEFORE_ITS_QUERY: &str = "it writes one case per block of its query, which no query built before it gives: write ChannelOut after the query that gives its blocks";

/// Fixed (format): why `ChannelOut` is refused when the registry refuses its channel.
const CHANNEL_REFUSED: &str = "the registry of the channels refuses its channel (frame.channels_full: raise frame.channels.max; frame.channel_type_mismatch: name the channel by one type of values)";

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

    /// Makes room for `need` values, plus what it missed at its last round, which it forgets:
    /// whether it was grown. Its values are never read before its next filling: a case smaller
    /// than its need is made again, empty. At the plan, off the image.
    fn reserve(&mut self, need: usize) -> bool {
        let need = need.saturating_add(core::mem::take(&mut self.missed));
        if self.values.capacity() >= need {
            return false;
        }
        self.values = FrameBuffer::new(self.values.account(), need);
        true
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
    /// exchanged against the next lane, three words, no value copied. The values handed.
    #[inline]
    fn hand_to(&mut self, round: u64, family: &mut super::lanes::LaneFamily<T>) -> u64 {
        if self.tag != round || self.values.is_empty() {
            return 0;
        }
        let values = u64::try_from(self.values.len()).unwrap_or(u64::MAX);
        family.exchange(&mut self.values);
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
        if self.values.len() < self.values.capacity() {
            self.values.push(value);
            true
        } else {
            self.lost = self.lost.saturating_add(1);
            false
        }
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

/// The cases of one writer (`frame.md` amendment 57 point 4 (a)): its head case, its output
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
        }
    }
}

/// What node 10 did with the cases of one writer.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Handed {
    /// The values handed over, when its round is of the step; none for a round of another step.
    values: Option<u64>,
    /// The values it lost since node 10 last read them.
    lost: u64,
}

/// A writer of the graph, its type erased: what node 10 hands over (`frame.md` amendment 57
/// point 15, D14: the core is without type, the filling and the exchange alone are typed).
pub(crate) trait ChannelWriter: Send + Sync {
    /// The rank of the channel it writes.
    fn rank(&self) -> u16;

    /// Hands the cases of its round over to `channels` when the round is of `step`: the head case
    /// first, if it holds values of the round, then each case of block of the round that holds
    /// any, in the order of the blocks. A case still borrowed, a fault of construction, is lost
    /// and counted, never waited for.
    fn hand_over(&self, channels: &mut SlotChannels, step: VersionRange) -> Handed;
}

impl<T: Copy + Send + Sync + 'static> ChannelWriter for WriterCases<T> {
    fn rank(&self) -> u16 {
        self.channel.rank().raw()
    }

    fn hand_over(&self, channels: &mut SlotChannels, step: VersionRange) -> Handed {
        let mut lost = self.lost.swap(0, Ordering::Relaxed);
        let round = self.round.load(Ordering::Relaxed);
        if !step.contains(WorldVersion(round)) {
            return Handed { values: None, lost };
        }
        // The registry gave the channel its type: the conversion never fails.
        let Some(lanes) = channels.lanes_mut(self.channel) else {
            return Handed { values: None, lost };
        };
        let mut values = 0_u64;
        match self.head.0.try_borrow_mut() {
            Ok(mut head) => values += head.hand_to(round, lanes.head),
            Err(_) => lost = lost.saturating_add(1),
        }
        match self.blocks.try_borrow() {
            Ok(output) => {
                for block in 0..output.cases() {
                    match output.write(block, |case| case.hand_to(round, lanes.blocks)) {
                        Ok(handed) => values = values.saturating_add(handed),
                        Err(_) => lost = lost.saturating_add(1),
                    }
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
    /// For each writer, the place of the first writer of its channel: the one that says its
    /// values at the last step.
    leads: Box<[usize]>,
    /// For each writer, the values it handed over at this step; `u64::MAX` for none.
    handed: Box<[AtomicU64]>,
    /// For each lead, the values its channel received at the last step this graph said.
    said: Box<[AtomicU64]>,
    /// The smallest rank of a writer or of a `PublishSince`.
    first_rank: u32,
    /// The board whose registry counts what the writers did.
    board: OutputBoard,
}

/// The cursor of the channels and its rounds (`frame.md` amendment 57 point 6): a field of the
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
    /// `frame.pipeline.trim_keep_permille`, posted by node 1: what the plan of a writer keeps of
    /// the room of its head case after a trim.
    trim_keep_permille: AtomicU32,
    /// The writers of the graph, sealed after its assembly; none for a graph without a writer.
    sealed: OnceLock<Sealed>,
}

impl ChannelRounds {
    /// The rounds of a feed just made: the cursor « never », nothing owed, no writer yet.
    pub(crate) fn new(trim_keep_permille: u32) -> Self {
        Self {
            cursor: AtomicU64::new(PublishCursor::NEVER.raw()),
            open: AtomicBool::new(false),
            owed: AtomicU64::new(0),
            opened: AtomicU64::new(0),
            handed: AtomicU64::new(0),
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
            let opened = self.opened.load(Ordering::Relaxed);
            if opened > self.handed.load(Ordering::Relaxed) {
                self.owe();
                self.handed.store(opened, Ordering::Relaxed);
            }
        }
    }

    /// Node 1, at the first step of a lot that carries a resume (`PublishFeed::resume`): the
    /// cursor of the channels taken as `resume` by a feed that took none (`fresh`), the older of
    /// both otherwise; a cursor that goes back owes a round, so that each writer reads again from
    /// it even when nothing it watches moved.
    #[cold]
    #[inline(never)]
    pub(crate) fn resume(&self, resume: PublishCursor, fresh: bool) {
        let held = self.cursor();
        let cursor = if fresh {
            resume
        } else {
            PublishCursor::older(held, resume)
        };
        self.cursor.store(cursor.raw(), Ordering::Relaxed);
        if !fresh && cursor != held {
            self.owe();
        }
    }

    /// Seals the writers of the graph, `first_rank` the smallest rank of a writer or of a
    /// `PublishSince`, their counts written in the registry of `board`. Once, after the assembly.
    fn seal(&self, writers: Vec<Writer>, first_rank: u32, board: OutputBoard) {
        let leads: Box<[usize]> = writers
            .iter()
            .enumerate()
            .map(|(at, writer)| {
                writers
                    .iter()
                    .position(|other| other.rank() == writer.rank())
                    .unwrap_or(at)
            })
            .collect();
        let count = writers.len();
        let _ = self.sealed.set(Sealed {
            writers: writers.into_boxed_slice(),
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
    /// that the next step is a complete publication — and notes the rounds handed over. A step
    /// not open reads one word.
    #[inline]
    pub(crate) fn hand_over(&self, slot: Option<&mut FrameSlot>, step: Option<VersionRange>) {
        if !self.open.load(Ordering::Relaxed) {
            return;
        }
        let (Some(sealed), Some(slot), Some(step)) = (self.sealed.get(), slot, step) else {
            return;
        };
        let registry = sealed.board.channels();
        let channels = slot.publication_mut().channels_mut();
        let mut lost_any = false;
        for (writer, handed) in sealed.writers.iter().zip(sealed.handed.iter()) {
            let given = writer.hand_over(channels, step);
            handed.store(given.values.unwrap_or(u64::MAX), Ordering::Relaxed);
            if given.lost > 0 {
                registry.note_lost(writer.rank(), given.lost);
                lost_any = true;
            }
        }
        say_values(sealed);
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
    }
}

/// Writes, for each channel whose writers handed values over at this step, the values it
/// received, in the registry, when they differ from what this graph wrote before: a comparison of
/// words of the graph, no shared write otherwise.
#[inline]
fn say_values(sealed: &Sealed) {
    for (lead, said) in sealed.said.iter().enumerate() {
        if sealed.leads.get(lead) != Some(&lead) {
            continue;
        }
        let mut wrote = false;
        let mut values = 0_u64;
        for (at, handed) in sealed.handed.iter().enumerate() {
            if sealed.leads.get(at) != Some(&lead) {
                continue;
            }
            let handed = handed.load(Ordering::Relaxed);
            if handed != u64::MAX {
                wrote = true;
                values = values.saturating_add(handed);
            }
        }
        if wrote && said.swap(values, Ordering::Relaxed) != values {
            if let Some(writer) = sealed.writers.get(lead) {
                sealed
                    .board
                    .channels()
                    .note_values_last_step(writer.rank(), values);
            }
        }
    }
}

/// What the template lends the building of each system of a graph (`frame.md` amendment 57
/// point 3, `SystemSetup::with_host`): the feed of the publication of the world, the board of the
/// outputs, and the writers made so far, sealed into the feed after the last system.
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
        let first_rank = self.ranks.into_inner().into_iter().min();
        let Some(first_rank) = first_rank else {
            return;
        };
        feed.rounds()
            .seal(self.writers.into_inner(), first_rank, board);
    }

    /// The feed and the board, when the host has both; otherwise the parameter rests, said once
    /// per graph in the journal (`frame.channel_out_idle`).
    fn lent(&self) -> Option<(&Arc<PublishFeed>, &OutputBoard)> {
        let lent = self.feed.as_ref().zip(self.board.as_ref());
        if lent.is_none() {
            say_idle(Some(self));
        }
        lent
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

/// Says once per graph (once per host; once per building without one) that a parameter of a
/// channel rests: its gate stays shut, its system never runs. Off the frame.
fn say_idle(host: Option<&ChannelHost>) {
    if host.is_some_and(|host| host.idle_said.swap(true, Ordering::Relaxed)) {
        return;
    }
    t3dd_journal::journal!(
        info,
        "frame",
        "{}: a system writes a channel in a graph without the publication of its world or without the board of the outputs (StepTemplate::with_channels): it rests, and never runs",
        super::codes::CHANNEL_OUT_IDLE.as_str()
    );
}

/// What a parameter of a channel keeps of the rounds from one plan to the next (`ChannelOut` and
/// `PublishSince`, `frame.md` amendment 57 points 4 and 5): the feed of its graph, none when it
/// rests; the rounds owed at its last plan; and the version its run reads after.
pub struct RoundWatch {
    feed: Option<Arc<PublishFeed>>,
    owed: u64,
    /// The version after which its run reads the changes; none for a complete publication.
    since: Option<WorldVersion>,
}

impl RoundWatch {
    /// The watch of a parameter that rests: its gate never opens.
    fn resting() -> Self {
        Self {
            feed: None,
            owed: 0,
            since: None,
        }
    }

    /// The watch of a parameter of the graph of `feed`.
    fn of(feed: &Arc<PublishFeed>) -> Self {
        Self {
            owed: feed.rounds().owed(),
            feed: Some(Arc::clone(feed)),
            since: None,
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
            .is_none_or(|since| match share.removals_after(since) {
                Ok(after) => after.count > 0 || !after.kept,
                Err(_) => true,
            })
    }

    /// Plans a run: the version it reads the changes after — « never » for a cursor « never » or
    /// for a gap of the log after the cursor, so that the publication is complete — given to the
    /// run, which reads every row then (version 0). Whether a round owed made it run again.
    ///
    /// # Errors
    ///
    /// `ecs.busy`: the log refused its shared borrow, a fault of construction, never a wait.
    pub(crate) fn plan(&mut self, plan: &mut NeedPlan<'_>) -> Result<bool, EcsError> {
        let Some(feed) = &self.feed else {
            return Ok(false);
        };
        let rounds = feed.rounds();
        let since = match rounds.cursor().since() {
            Some(since) if plan.share().removals_after(since)?.kept => Some(since),
            _ => None,
        };
        plan.read_changes_since(since.unwrap_or(WorldVersion(0)));
        self.since = since;
        let owed = rounds.owed();
        let redone = owed != self.owed;
        self.owed = owed;
        Ok(redone)
    }

    /// The version after which its run reads the changes; none for a complete publication.
    #[inline]
    pub(crate) fn since(&self) -> Option<WorldVersion> {
        self.since
    }
}

/// The refusals both parameters of a channel share (`frame.md` amendment 57 point 4 (a)): outside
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
    let Some((feed, _)) = host.and_then(ChannelHost::lent) else {
        if host.is_none() {
            say_idle(None);
        }
        return RoundWatch::resting();
    };
    if let Some(host) = host {
        host.note_rank(need.rank().0);
    }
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

/// The parameter that writes the channel `C` (`frame.md` amendment 57 point 4): one case per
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

impl<C: ChannelValue> ChannelOut<'_, C> {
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
        let (Some(cases), Some(output)) = (self.cases, self.output.as_deref()) else {
            return None;
        };
        if !self.blocks.contains(&block) {
            count_lost(&cases.lost, 1);
            return None;
        }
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
    pub fn removals(&self) -> ChannelRemovals<'_> {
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
        let Some((host, (feed, board))) =
            host.and_then(|host| host.lent().map(|lent| (host, lent)))
        else {
            if host.is_none() {
                say_idle(None);
            }
            return Ok(ChannelOutState {
                watch: RoundWatch::resting(),
                link: None,
            });
        };
        let channel = board
            .channels()
            .declare_value::<C>(ModuleName(need.module()))
            .map_err(|_| EcsError::DeclarationRefused {
                ty: need.system(),
                reason: CHANNEL_REFUSED,
            })?;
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
        let redone = state.watch.plan(plan)?;
        let Some(link) = &mut state.link else {
            return Ok(());
        };
        let Some(feed) = &state.watch.feed else {
            return Ok(());
        };
        let rank = link.cases.channel.rank().raw();
        if redone {
            link.board.channels().note_redone(rank);
        }
        let rounds = feed.rounds();
        let blocks = plan.blocks().unwrap_or(0);
        let version = plan.version().0;
        let keep_permille = rounds.trim_keep_permille.load(Ordering::Relaxed);
        let grown = reserve_blocks::<C>(&link.cases, plan, blocks)?
            + reserve_head::<C>(link, plan.share(), state.watch.since(), keep_permille)?;
        if grown > 0 {
            link.board.channels().note_grown(rank, grown);
        }
        link.cases.round.store(version, Ordering::Relaxed);
        rounds.opened.fetch_max(version, Ordering::Relaxed);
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

/// Reserves the cases of the blocks of a run (`frame.md` amendment 57 point 4 (d)): the output
/// grown to `blocks` cases, each case of a block reserved for the rows of a block of its own
/// archetype times the values a row gives at most, plus what it missed at its last round. A case
/// whose room suffices costs one read. The cases grown. At the plan, the only moment a case
/// allocates.
fn reserve_blocks<C: ChannelValue>(
    cases: &WriterCases<C::Value>,
    plan: &NeedPlan<'_>,
    blocks: u32,
) -> Result<u64, EcsError> {
    let account = cases.channel.account();
    // Free between node 10 of the step before and the tasks of this one: never a wait.
    let mut output = cases.blocks.try_borrow_mut().map_err(|_| EcsError::Busy)?;
    if output.capacity() < blocks {
        output.grow(blocks, || ChannelCase::new(account));
    }
    output.begin(blocks).map_err(|_| EcsError::Busy)?;
    let per_row = usize::try_from(C::MOST_PER_ROW).unwrap_or(usize::MAX);
    let mut grown = 0_u64;
    for run in plan.block_runs() {
        let need = usize::try_from(run.rows_per_block)
            .unwrap_or(usize::MAX)
            .saturating_mul(per_row);
        for block in run.blocks.clone() {
            let made = output
                .write(block, |case| case.reserve(need))
                .map_err(|_| EcsError::Busy)?;
            grown += u64::from(made);
        }
    }
    Ok(grown)
}

/// Reserves the head case (`frame.md` amendment 57 point 4 (d), point 10): for the removals the
/// log holds after `since` at most, times the values of a removal, plus the head of the step; the
/// head of the step alone for a complete publication. At the first plan after a trim of the world,
/// the room past what the head of the last step needed is given back first, by
/// `frame.pipeline.trim_keep_permille` (`keep_permille`). The case grown, 1 or 0.
fn reserve_head<C: ChannelValue>(
    link: &mut WriterLink<C::Value>,
    share: &StorageShare,
    since: Option<WorldVersion>,
    keep_permille: u32,
) -> Result<u64, EcsError> {
    let removals = match since {
        Some(since) => share.removals_after(since)?.count,
        None => 0,
    };
    let need = usize::try_from(removals)
        .unwrap_or(usize::MAX)
        .saturating_mul(usize::try_from(C::PER_REMOVAL).unwrap_or(usize::MAX))
        .saturating_add(usize::try_from(C::HEAD).unwrap_or(usize::MAX));
    let mut head = link
        .cases
        .head
        .0
        .try_borrow_mut()
        .map_err(|_| EcsError::Busy)?;
    let trims = share.trims();
    if trims != link.trims {
        link.trims = trims;
        give_head_room_back(&mut head, link.head_need, need, keep_permille);
    }
    link.head_need = need;
    Ok(u64::from(head.reserve(need)))
}

/// The cold path of `reserve_head`: the room of the head case past `keep_permille` thousandths of
/// what the head of the last step needed (`last`) given back, never under `need`, as the trim of
/// the lot of service gives back the room of the lanes of a free slot. A burst of removals does
/// not keep its room.
#[cold]
#[inline(never)]
fn give_head_room_back<T>(head: &mut ChannelCase<T>, last: usize, need: usize, keep_permille: u32) {
    let keep = TrimShare::OfNeed { keep_permille }.kept(last, 0).max(need);
    head.values.recycle();
    let _ = head.values.release_capacity(keep);
}
