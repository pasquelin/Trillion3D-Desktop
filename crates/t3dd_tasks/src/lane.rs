//! The lanes (§3.14; amendment 21 points 10 and 11): one mechanism for a sequencer and a
//! limiter. A lane is an ordered queue of tasks of fixed payload, allocated when it opens, and
//! the most of its tasks that run together. A deposit that finds a free place posts a token of
//! drain — never a task of the reserve — in the band of the lane; the drain runs the elements
//! on the spot, in the order of deposit, one pulling the head at a time; a head whose
//! prerequisite has not ended stops the lane, which no element overtakes, and the close of that
//! run starts it again, without polling. Nothing allocates per element, nothing takes a lock.

use core::num::{NonZeroU32, NonZeroUsize};
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use atomic_refcell::AtomicRefCell;
use t3dd_alloc::{CacheAligned, TaskScratch};
use t3dd_collections::BoundedQueue;

use crate::atomics::{AtomicWord, Atomics, CountingWord, Hardware};
use crate::fixed::{TaskKind, TaskPayload};
use crate::graph::RunTicket;
use crate::job::post_background;
use crate::participant::{
    NodeRank, Shared, TaskContext, TaskError, copy_cell, notify_shelf, put_cell, read_cell,
};
use crate::queue::{Band, ParticipantMask, Shelf, TOKEN_GENERATION_MASK, TaskRef, Token, Within};

/// The settings of the lanes (§9, amendment 21 point 15).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct LaneConfig {
    /// `task.max_lanes`: the cases of the table of the lanes, made at start.
    pub max_lanes: u32,
    /// `task.max_lane_capacity`: the most elements the queue of a lane may hold, for the lanes
    /// opened after it is applied; the address space of the target may bound lower.
    pub max_lane_capacity: u32,
}

/// What a lane is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct LaneSpec {
    /// Its name, for `task.lane.list`.
    pub name: &'static str,
    /// The most of its elements that run together: 1 is a sequencer.
    pub max_concurrent: NonZeroU32,
    /// The elements its queue holds, all reserved when the lane opens: at most
    /// `task.max_lane_capacity`, and what the address space of the target holds, or the
    /// opening is refused (`task.lane_too_large`).
    pub capacity: NonZeroU32,
    /// The band its elements run in.
    pub band: Band,
}

/// What closing a lane dropped. A head a drain held stopped as the lane closed is dropped by
/// that drain, a moment after: it is counted in `LaneActivity::dropped` of the case, not here.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct LaneClosed {
    /// The elements that waited, dropped.
    pub dropped: u32,
}

/// A lane, as `task.lane.list` reads it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct LaneReading {
    /// Its name.
    pub name: &'static str,
    /// Its band.
    pub band: Band,
    /// Its places and its elements, as `task.lane.list` gives them.
    pub activity: LaneActivity,
}

/// The places and the elements of a lane: read as is by `task.lane.list`, which flattens it
/// into each of its lanes. `dropped` and `lost` count since start, never reset when the case
/// of the table opens again (amendments 24 point 7 and 48 point 5).
#[t3dd_command::command_result]
#[reflect(name = "task.lane_activity", default)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct LaneActivity {
    /// The most of its elements that run together.
    pub max_concurrent: u32,
    /// The places taken now.
    pub active: u32,
    /// The elements that wait, the head stopped included.
    pub waiting: u64,
    /// Whether its head waits for a prerequisite.
    pub stopped: bool,
    /// The elements dropped at the closes of the lanes of its case, since start.
    pub dropped: u64,
    /// The elements lost to a panic since start: the element whose call panicked, or a head a
    /// drain could not keep.
    pub lost: u64,
}

/// An element of a lane.
#[derive(Clone, Copy)]
struct LaneItem {
    kind: &'static TaskKind,
    payload: TaskPayload,
    after: Option<RunTicket>,
}

/// Fixed (structure): the bytes a place of the queue of a lane holds beyond its element, at
/// most: the 64-bit counter of a place of the bounded queue of `crossbeam-queue` 0.3.14 (read
/// in its code, at the version of the lock file) and the padding of an element aligned on 8
/// bytes at most.
const QUEUE_SLOT_OVERHEAD_BYTES: usize = 16;

// The padding `QUEUE_SLOT_OVERHEAD_BYTES` counts past the counter holds for the element: it is
// aligned on 8 bytes at most.
const _: () = assert!(
    core::mem::align_of::<LaneItem>() <= QUEUE_SLOT_OVERHEAD_BYTES - core::mem::size_of::<u64>()
);

/// Fixed (structure): the bits of the phase in the word of a case.
const PHASE_BITS: u32 = 2;
/// The mask of the phase.
const PHASE_MASK: u64 = (1 << PHASE_BITS) - 1;
/// Fixed (structure): a case free, the phase a case starts in.
const FREE: u64 = 0;
/// Fixed (structure): a case being opened.
const OPENING: u64 = 1;
/// Fixed (structure): a case open.
const OPEN: u64 = 2;
/// Fixed (structure): a case closed, whose drains leave.
const CLOSING: u64 = 3;

/// The word of generation `generation` in `phase`.
#[inline]
const fn word(generation: u64, phase: u64) -> u64 {
    (generation << PHASE_BITS) | phase
}

/// Fixed (structure): a lane running.
const RUNNING_HEAD: u64 = 0;
/// Fixed (structure): a lane whose head waits for a prerequisite.
const STOPPED_HEAD: u64 = 1;

/// The bits of the places in the word of the places, below the generation of the lane: half a
/// word.
const PLACE_BITS: u32 = crate::queue::HALF_WORD;
/// The mask of the places.
const PLACE_MASK: u64 = (1 << PLACE_BITS) - 1;

/// The word of the places of the lane of `generation`, `places` taken (amendment 24 point 4):
/// the low bits of the generation above, so that a drain or a resume of a lane closed never
/// takes nor gives back a place of the lane that opened again in its case.
#[inline]
const fn places_word(generation: u64, places: u64) -> u64 {
    ((generation & PLACE_MASK) << PLACE_BITS) | places
}

/// The places of a word of the places.
#[inline]
const fn places_of(word: u64) -> u64 {
    word & PLACE_MASK
}

/// Whether a word of the places belongs to the lane of `generation`.
#[inline]
const fn of_lane(word: u64, generation: u64) -> bool {
    word >> PLACE_BITS == generation & PLACE_MASK
}

/// One case of the table of the lanes.
struct LaneCase {
    word: AtomicU64,
    /// The places taken by drains, at most `max`, under the generation of the lane.
    active: AtomicU64,
    /// A drain pulls the head.
    pulling: AtomicBool,
    /// `STOPPED_HEAD` while the head waits for its prerequisite, under the generation of the
    /// lane (amendment 24 point 11): a resume of a lane gone never takes the stop of the lane
    /// opened again in its case.
    stopped: AtomicU64,
    max: AtomicU32,
    band: AtomicU8,
    name: AtomicRefCell<Option<&'static str>>,
    /// The queue of the lane, made when it opens, kept until the case opens again.
    queue: AtomicRefCell<Option<BoundedQueue<LaneItem>>>,
    /// The head stopped, in a queue of one place.
    head: BoundedQueue<LaneItem>,
    /// The run the head waits for.
    ticket_slot: AtomicU32,
    ticket_generation: AtomicU64,
    dropped: AtomicU64,
    /// The elements lost to a panic, since start (amendment 48 point 2 (c)).
    lost: AtomicU64,
    /// Tests only: the next pull of an element panics, the flag held (amendment 48 point 11,
    /// V6).
    #[cfg(test)]
    panics_in_pop: AtomicBool,
    /// Tests only: the next head held finds its place taken (amendment 48 point 11, V8).
    #[cfg(test)]
    refuses_head: AtomicBool,
    /// Tests only: the close of the lane holds once its phase is written, while this is set
    /// (amendment 48 point 20).
    #[cfg(test)]
    holds_close: AtomicBool,
    /// Tests only: the close of the lane is held.
    #[cfg(test)]
    close_held: AtomicBool,
}

impl LaneCase {
    fn new() -> Self {
        Self {
            word: AtomicU64::new(word(1, FREE)),
            active: AtomicU64::new(places_word(1, 0)),
            pulling: AtomicBool::new(false),
            stopped: AtomicU64::new(places_word(1, RUNNING_HEAD)),
            max: AtomicU32::new(1),
            band: AtomicU8::new(0),
            name: AtomicRefCell::new(None),
            queue: AtomicRefCell::new(None),
            head: BoundedQueue::new(NonZeroUsize::MIN),
            ticket_slot: AtomicU32::new(0),
            ticket_generation: AtomicU64::new(0),
            dropped: AtomicU64::new(0),
            lost: AtomicU64::new(0),
            #[cfg(test)]
            panics_in_pop: AtomicBool::new(false),
            #[cfg(test)]
            refuses_head: AtomicBool::new(false),
            #[cfg(test)]
            holds_close: AtomicBool::new(false),
            #[cfg(test)]
            close_held: AtomicBool::new(false),
        }
    }

    #[inline]
    fn band(&self) -> Band {
        Band::from_byte(self.band.load(Ordering::Relaxed)).unwrap_or(Band::Deferred)
    }

    #[inline]
    fn phase(&self) -> u64 {
        self.word.load(Ordering::Acquire) & PHASE_MASK
    }

    /// The words the protocol of the drains of the lane of `generation` moves.
    fn words<'a>(&'a self, waiting: &'a AtomicU32, generation: u64) -> LaneWords<'a, Hardware> {
        LaneWords {
            active: &self.active,
            pulling: &self.pulling,
            stopped: &self.stopped,
            waiting,
            max: self.max.load(Ordering::Relaxed),
            generation,
        }
    }
}

/// The table of the lanes.
pub(crate) struct LaneTable {
    cases: Box<[LaneCase]>,
    /// The lanes whose head waits for a prerequisite: read once by each close of a run.
    waiting: CacheAligned<AtomicU32>,
    /// Which lanes wait (amendment 24 point 5): a close of a run walks these only.
    stopped: ParticipantMask,
    /// The most elements the queue of a lane opened now may hold (`most_lane_capacity`), read
    /// relaxed at each opening, off the frame.
    most_capacity: AtomicU32,
}

// The most lanes the settings admit hold in the place of a token: a drain never names
// another lane.
const _: () = assert!(
    *crate::commands::TaskSettings::MAX_LANES_RANGE.end() as u64
        <= crate::queue::TOKEN_PLACE_MASK + 1
);

impl LaneTable {
    /// The table of `config`, made at start: `task.max_lanes` within the bounds of its
    /// declaration, which `Scheduler::start` checked first.
    pub(crate) fn new(config: &LaneConfig) -> Self {
        let max_lanes = config.max_lanes;
        let table = Self {
            cases: (0..max_lanes).map(|_| LaneCase::new()).collect(),
            waiting: CacheAligned(AtomicU32::new(0)),
            stopped: ParticipantMask::new(max_lanes as usize),
            most_capacity: AtomicU32::new(0),
        };
        table.apply(config);
        table
    }

    /// The settings that move while it runs: `task.max_lane_capacity`, within what the address
    /// space of this target holds, for the lanes opened after; a lane open keeps its queue.
    pub(crate) fn apply(&self, config: &LaneConfig) {
        let most = most_lane_capacity(
            config.max_lane_capacity,
            isize::MAX.unsigned_abs(),
            core::mem::size_of::<LaneItem>() + QUEUE_SLOT_OVERHEAD_BYTES,
        );
        self.most_capacity.store(most, Ordering::Relaxed);
    }

    /// The cases of the table: `task.max_lanes` held to its bounds.
    pub(crate) fn cases(&self) -> u32 {
        t3dd_base::saturated_u32(self.cases.len())
    }

    #[inline]
    fn case(&self, case: u32) -> Option<&LaneCase> {
        self.cases.get(usize::try_from(case).ok()?)
    }
}

/// The most elements the queue of a lane may hold: `setting`, within what `address_bytes` (the
/// most bytes one allocation may take on the target) holds of places of `slot_bytes` each (an
/// element and what its place holds beyond it). The same rule on every target: nothing is
/// bridled where the address space is wide, nothing panics where it is narrow.
fn most_lane_capacity(setting: u32, address_bytes: usize, slot_bytes: usize) -> u32 {
    address_bytes
        .checked_div(slot_bytes)
        .and_then(|fits| u32::try_from(fits).ok())
        .map_or(setting, |fits| setting.min(fits))
}

/// The words of a lane the protocol of its drains moves. Over the atomics `A`: the hardware's
/// in the engine, the model checker's in its models.
pub(crate) struct LaneWords<'a, A: Atomics> {
    pub(crate) active: &'a A::U64,
    pub(crate) pulling: &'a A::Bool,
    pub(crate) stopped: &'a A::U64,
    pub(crate) waiting: &'a A::U32,
    pub(crate) max: u32,
    /// The generation of the lane its drains and deposits belong to.
    pub(crate) generation: u64,
}

/// What a drain does with the elements of its lane: the engine's over its queues and its
/// tokens, the model checker's over its counters.
pub(crate) trait LaneOps {
    /// An element.
    type Item;
    /// The head stopped first, then the oldest of the queue.
    fn pop_item(&self) -> Option<Self::Item>;
    /// Keeps `item` at the head, its prerequisite noted.
    fn hold_head(&self, item: Self::Item);
    /// Whether an element waits, the head included.
    fn has_items(&self) -> bool;
    /// Whether the prerequisite of `item` ended (a sequentially consistent read).
    fn prerequisite_closed(&self, item: &Self::Item) -> bool;
    /// Whether the prerequisite of the head stopped ended.
    fn head_closed(&self) -> bool;
    /// Runs `item`.
    fn run(&self, item: Self::Item);
    /// Posts a token of drain, the place taken already.
    fn post_drain(&self);
    /// Whether the drain gives the hand back between two elements.
    fn should_yield(&self) -> bool;
    /// Whether the lane closes: its drains leave.
    fn closing(&self) -> bool;
    /// The lane is noted among the lanes that wait (`true`), or no longer (`false`).
    fn note_stopped(&self, stopped: bool);
    /// Drops the head stopped of a lane that closes, counted among the dropped.
    fn drop_head(&self);
}

impl<A: Atomics> LaneWords<'_, A> {
    /// The word of the stop of this lane.
    #[inline]
    const fn stopped_word(&self) -> u64 {
        places_word(self.generation, STOPPED_HEAD)
    }

    /// Whether the head of this lane is stopped.
    #[inline]
    fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst) == self.stopped_word()
    }
}

/// Starts a drain when a place is free and the head is not stopped: whether one was posted.
/// The barrier orders the deposit the caller made before the look at the places, facing a
/// drain that leaves (its place given back, a barrier, the look at the queue).
pub(crate) fn start_drain<A: Atomics>(words: &LaneWords<'_, A>, ops: &impl LaneOps) -> bool {
    A::fence(Ordering::SeqCst);
    if words.is_stopped() {
        return false;
    }
    let mut now = words.active.load(Ordering::SeqCst);
    loop {
        // A lane closed whose case opened again: its place is never taken (amendment 24
        // point 4).
        if !of_lane(now, words.generation) || places_of(now) >= u64::from(words.max) {
            return false;
        }
        match words
            .active
            .compare_exchange(now, now + 1, Ordering::SeqCst, Ordering::SeqCst)
        {
            Ok(_) => {
                ops.post_drain();
                return true;
            }
            Err(seen) => now = seen,
        }
    }
}

/// Gives back a place of the lane of `words`: never one of a lane that opened again in its
/// case. The places left, `None` for a place of a lane gone.
pub(crate) fn give_place_back<A: Atomics>(words: &LaneWords<'_, A>) -> Option<u32> {
    let mut now = words.active.load(Ordering::SeqCst);
    loop {
        if !of_lane(now, words.generation) || places_of(now) == 0 {
            return None;
        }
        match words
            .active
            .compare_exchange(now, now - 1, Ordering::SeqCst, Ordering::SeqCst)
        {
            Ok(_) => return u32::try_from(places_of(now) - 1).ok(),
            Err(seen) => now = seen,
        }
    }
}

/// A drain gives its place back, then — after a barrier — looks at the lane again and posts a
/// drain when an element waits that nobody pulls: none is forgotten. The places left; a drain
/// of a lane gone leaves nothing to free.
pub(crate) fn leave_place<A: Atomics>(words: &LaneWords<'_, A>, ops: &impl LaneOps) -> u32 {
    let Some(left) = give_place_back(words) else {
        return u32::MAX;
    };
    A::fence(Ordering::SeqCst);
    if !ops.closing()
        && !words.is_stopped()
        && !words.pulling.load(Ordering::SeqCst)
        && ops.has_items()
    {
        start_drain(words, ops);
    }
    left
}

/// How a drain ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DrainEnd {
    /// It gave its place back; the places left.
    Left(u32),
    /// It gave the hand back and posted itself again, its place kept.
    Yielded,
}

/// What a drain holds — its place, and the flag of the pull while `holding` — given back once,
/// whatever way the drain leaves (amendment 48 point 2): on a way out of its own by the code of
/// that way, which marks the guard `given` first, so that its fall writes nothing; unwound by a
/// panic, by the guard as it falls, out of line.
struct DrainHold<'g, 'w, A: Atomics, O: LaneOps> {
    words: &'g LaneWords<'w, A>,
    ops: &'g O,
    /// Whether this drain holds the flag of the pull.
    holding: bool,
    /// Whether a way out of the drain gave back what it held.
    given: bool,
}

impl<A: Atomics, O: LaneOps> DrainHold<'_, '_, A, O> {
    /// The drain leaves: the flag let go when it holds it, then its place given back and the
    /// lane looked at again; the places left.
    #[inline]
    fn leave(mut self) -> DrainEnd {
        self.given = true;
        DrainEnd::Left(give_back(self.words, self.ops, self.holding))
    }
}

/// The flag let go when the drain holds it, then its place given back and the lane looked at
/// again (`leave_place`): the places left.
#[inline]
fn give_back<A: Atomics, O: LaneOps>(words: &LaneWords<'_, A>, ops: &O, holding: bool) -> u32 {
    if holding {
        words.pulling.store(false, Ordering::SeqCst);
    }
    leave_place(words, ops)
}

impl<A: Atomics, O: LaneOps> Drop for DrainHold<'_, '_, A, O> {
    #[inline]
    fn drop(&mut self) {
        if !self.given {
            drain_unwound(self.words, self.ops, self.holding);
        }
    }
}

/// A drain was unwound by a panic — of the element, or of the code of the drain: in this order,
/// the flag let go if it holds it (never one another drain holds), its place given back and the
/// lane looked at again (`leave_place`: the lane goes on at the next drain). The case of a lane
/// closed is freed after, by `run_drain`, once the borrow of its queue fell (`CaseRelease`).
/// Given values, not the guard, so that the guard is never stored for it. Atomic operations, a
/// barrier and at most the post of a token: nothing in it can panic.
#[cold]
#[inline(never)]
fn drain_unwound<A: Atomics, O: LaneOps>(words: &LaneWords<'_, A>, ops: &O, holding: bool) {
    give_back(words, ops, holding);
}

/// The drain of a lane (amendment 21 point 10), its place taken: it pulls the head under the
/// flag, runs the elements in the order of deposit, stops at a head whose prerequisite has not
/// ended, gives the hand back when `should_yield` says so. A panic gives back what it held
/// (`DrainHold`).
pub(crate) fn drain<A: Atomics, O: LaneOps>(words: &LaneWords<'_, A>, ops: &O) -> DrainEnd {
    let mut hold = DrainHold {
        words,
        ops,
        holding: false,
        given: false,
    };
    loop {
        if ops.closing() {
            return hold.leave();
        }
        // The flag taken by an exchange that writes nothing when another holds it.
        if !hold.holding
            && words
                .pulling
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_err()
        {
            // Another pulls: it gives the hand back, and whoever lets the flag go looks again.
            return hold.leave();
        }
        hold.holding = true;
        if words.is_stopped() {
            return hold.leave();
        }
        let Some(item) = ops.pop_item() else {
            return hold.leave();
        };
        if !ops.prerequisite_closed(&item) {
            // The head stops: noted, counted among the lanes that wait, a barrier, then the
            // close of the lane and the end of its run read again. Closed meanwhile, the head
            // is given back and dropped (amendment 24 point 4): facing the close — its phase
            // written, a barrier, the head looked at — one of the two sees the other. Its run
            // ended meanwhile, it goes on itself (one winner).
            ops.hold_head(item);
            words.stopped.store(words.stopped_word(), Ordering::SeqCst);
            // The stop written, a barrier, then the bit: facing a resume that clears the bit,
            // a barrier, then reads the stop — one of the two sees the other.
            A::fence(Ordering::SeqCst);
            ops.note_stopped(true);
            words.waiting.fetch_add(1, Ordering::SeqCst);
            A::fence(Ordering::SeqCst);
            if ops.closing() {
                resume_stopped(words, ops);
                ops.drop_head();
                return hold.leave();
            }
            if ops.head_closed() && resume_stopped(words, ops) {
                continue;
            }
            return hold.leave();
        }
        words.pulling.store(false, Ordering::SeqCst);
        hold.holding = false;
        // The flag let go: another drain for the next element, when a place is free. A
        // sequencer has one place, held by this drain: no barrier paid per element for nothing.
        if words.max > 1 && ops.has_items() {
            start_drain(words, ops);
        }
        ops.run(item);
        if ops.should_yield() {
            // The place passes to the token posted again: given before it is posted, so that
            // a panic of the post never gives it back a second time.
            hold.given = true;
            ops.post_drain();
            return DrainEnd::Yielded;
        }
    }
}

/// The bit of the case taken out of the mask of the lanes that wait, a barrier, then the stop
/// of the case read again — whatever its generation: the bit is the case's, and a lane opened
/// again in it since may have stopped — and the bit put back if it is (amendment 24 points 12
/// and 13). Either a new stop sets its bit after this clears it, or this read sees that stop.
/// Whether the bit was put back: a stop seen again, which its caller looks at as one found in
/// the mask (amendment 24 point 14).
pub(crate) fn clear_stop_bit<A: Atomics>(words: &LaneWords<'_, A>, ops: &impl LaneOps) -> bool {
    ops.note_stopped(false);
    A::fence(Ordering::SeqCst);
    if places_of(words.stopped.load(Ordering::SeqCst)) == STOPPED_HEAD {
        ops.note_stopped(true);
        return true;
    }
    false
}

/// One visit of a close of a run to a lane found in the mask of the lanes that wait
/// (amendment 24 point 14). A bit left for a lane not stopped is cleared — on the `first`
/// visit only. A lane stopped whose condition is closed goes on: resumed, its drain posted.
/// Whether to look again, the generation of the case read again: the bit was put back for a
/// stop seen anew, which nobody else may look at — a close that walked the mask meanwhile did
/// not see it. On a look again only, before the look at the condition, a barrier: facing the
/// close of that run — its run written closed, the lanes that wait counted, a barrier, its walk
/// of the mask (`runs_closed`) — either the close sees the bit put back, or this look sees the
/// run closed. The first look needs none: whoever set the bit it found — the drain that
/// stopped, or a visit that put it back and looks again itself — pays that barrier. The common
/// visit, a lane stopped on a run still open, is two reads.
pub(crate) fn visit_stopped<A: Atomics>(
    words: &LaneWords<'_, A>,
    ops: &impl LaneOps,
    first: bool,
) -> bool {
    if !words.is_stopped() {
        return first && clear_stop_bit(words, ops);
    }
    if !first {
        // Redundant in the memory model of the language — the bit put back and the read of
        // the end of the run are sequentially consistent, in one total order with the barrier
        // of the close — and kept so the checker, which treats such accesses as acquire and
        // release only, can prove it.
        A::fence(Ordering::SeqCst);
    }
    if !ops.head_closed() {
        return false;
    }
    match resume_looking(words, ops) {
        Some(put_back) => {
            start_drain(words, ops);
            put_back
        }
        None => false,
    }
}

/// A head stopped goes on: the one exchange that wins — on the stop of this generation only —
/// takes it out of the lanes that wait. Its bit cleared, the stop is read again: stopped anew
/// meanwhile (a drain that ran the head and stopped on the next), the bit is put back
/// (amendment 24 point 11). All in sequential consistency: either the new stop sets its bit
/// after this clears it, or this read sees the new stop.
pub(crate) fn resume_stopped<A: Atomics>(words: &LaneWords<'_, A>, ops: &impl LaneOps) -> bool {
    resume_looking(words, ops).is_some()
}

/// `resume_stopped`, saying when it won whether the bit was put back for a new stop.
fn resume_looking<A: Atomics>(words: &LaneWords<'_, A>, ops: &impl LaneOps) -> Option<bool> {
    if words
        .stopped
        .compare_exchange(
            words.stopped_word(),
            places_word(words.generation, RUNNING_HEAD),
            Ordering::SeqCst,
            Ordering::SeqCst,
        )
        .is_err()
    {
        return None;
    }
    let put_back = clear_stop_bit(words, ops);
    words.waiting.fetch_sub(1, Ordering::SeqCst);
    Some(put_back)
}

/// A lane, owned by its module: closed when dropped.
pub struct Lane {
    shared: Arc<Shared>,
    case: u32,
    generation: u64,
    closed: bool,
}

/// A lane of the engine, as its drains and its deposits see it.
struct EngineLane<'a> {
    shared: &'a Shared,
    case: &'a LaneCase,
    index: u32,
    generation: u64,
    queue: Option<&'a BoundedQueue<LaneItem>>,
    ctx: Option<&'a TaskContext<'a>>,
}

impl LaneOps for EngineLane<'_> {
    type Item = LaneItem;

    fn pop_item(&self) -> Option<LaneItem> {
        // A fault of the drain a test posed: the code of the drain panics here, the flag held.
        #[cfg(test)]
        panic_tests::fault_in_pop(self.case);
        self.case
            .head
            .pop()
            .or_else(|| self.queue.and_then(BoundedQueue::pop))
    }

    fn hold_head(&self, item: LaneItem) {
        if let Some(ticket) = item.after {
            self.case.ticket_slot.store(ticket.slot, Ordering::Release);
            self.case
                .ticket_generation
                .store(ticket.generation, Ordering::Release);
        }
        // A head refused by a fault a test posed, as if its place were taken.
        #[cfg(test)]
        let refused = panic_tests::head_refused(self.case);
        #[cfg(not(test))]
        let refused = false;
        // The head was taken out by this drain, under the flag: its place is free.
        let kept = !refused && self.case.head.push(item).is_ok();
        if !kept {
            // Counted before the check, which a build of publication does not hold: the head
            // is lost either way (amendment 48 point 3 (d)).
            self.case.lost.fetch_add(1, Ordering::Relaxed);
        }
        debug_assert!(kept, "the head is held by one drain at a time");
    }

    fn has_items(&self) -> bool {
        !self.case.head.is_empty() || self.queue.is_some_and(|queue| !queue.is_empty())
    }

    fn prerequisite_closed(&self, item: &LaneItem) -> bool {
        item.after
            .is_none_or(|ticket| crate::graph::run_closed(self.shared, ticket))
    }

    fn head_closed(&self) -> bool {
        crate::graph::run_closed(self.shared, head_ticket(self.case))
    }

    fn run(&self, item: LaneItem) {
        if let Some(ctx) = self.ctx {
            // A panic of the element is one of the application (amendment 48 point 3): the
            // element is counted lost and the thread marked, then the guard of the drain gives
            // the lane back.
            let call = ElementCall {
                lost: &self.case.lost,
                returned: false,
            };
            (item.kind.run)(ctx, item.payload);
            call.returned();
        }
    }

    fn post_drain(&self) {
        post_drain_token(self.shared, self.case, self.index, self.generation);
    }

    fn should_yield(&self) -> bool {
        self.ctx.is_some_and(TaskContext::should_yield)
    }

    fn closing(&self) -> bool {
        self.case.phase() != OPEN
    }

    fn note_stopped(&self, stopped: bool) {
        let mask = &self.shared.lanes.stopped;
        let at = self.index as usize;
        if stopped {
            mask.insert(at, Ordering::SeqCst);
        } else {
            mask.remove(at, Ordering::SeqCst);
        }
    }

    fn drop_head(&self) {
        let mut dropped = 0;
        while self.case.head.pop().is_some() {
            dropped += 1;
        }
        self.case.dropped.fetch_add(dropped, Ordering::Relaxed);
    }
}

/// The call of an element of a lane: unwound by a panic, it counts the element lost and marks
/// the thread with the number of that panic, a panic of the application (§3.24 « 1 bis »);
/// `returned` once the element returned, when it falls without a write.
struct ElementCall<'a> {
    /// The elements lost of the case of the lane.
    lost: &'a AtomicU64,
    /// Whether the element returned.
    returned: bool,
}

impl ElementCall<'_> {
    /// The element returned: the guard falls without a write.
    #[inline]
    fn returned(mut self) {
        self.returned = true;
    }
}

impl Drop for ElementCall<'_> {
    #[inline]
    fn drop(&mut self) {
        if !self.returned {
            element_unwound(self.lost);
        }
    }
}

/// An element of a lane was unwound by a panic: it is counted lost — never run again, its call
/// may have written half — then the thread is marked with the number of that panic. Given the
/// count, not the guard, so that the guard is never stored for it. An atomic addition and an
/// access local to the thread: nothing in it can panic.
#[cold]
#[inline(never)]
fn element_unwound(lost: &AtomicU64) {
    lost.fetch_add(1, Ordering::Relaxed);
    crate::diagnostics::mark_application_panic();
}

/// The run the head of `case` waits for.
fn head_ticket(case: &LaneCase) -> RunTicket {
    RunTicket {
        slot: case.ticket_slot.load(Ordering::Acquire),
        generation: case.ticket_generation.load(Ordering::Acquire),
    }
}

/// Posts a token of drain of the lane of `index`, its place taken: on the shelf of its band
/// and, refused there, in the list of resumes of that shelf (`post_background`) — at most one
/// per lane. With another drain in flight, a refused token gives its place back instead (that
/// drain takes the elements). A lane of a band of a frame, whose shelf has no list, takes the
/// list of the band `Service`.
fn post_drain_token(shared: &Shared, case: &LaneCase, index: u32, generation: u64) {
    let token = TaskRef::token(Token::Lane {
        case: index,
        generation: generation & TOKEN_GENERATION_MASK,
    });
    let band = case.band();
    let shelf = Shelf::Band(band);
    let start = index as usize;
    if shared.globals.push(shelf, token).is_ok() {
        notify_shelf(shared, shelf, start, false);
        return;
    }
    let mut now = case.active.load(Ordering::SeqCst);
    while of_lane(now, generation) && places_of(now) > 1 {
        match case
            .active
            .compare_exchange(now, now - 1, Ordering::SeqCst, Ordering::SeqCst)
        {
            Ok(_) => return,
            Err(seen) => now = seen,
        }
    }
    let listed = if band.is_frame() {
        Shelf::Band(Band::Service)
    } else {
        shelf
    };
    post_background(shared, listed, token, start, true);
}

/// The case of a drain unwound by a panic: freed as the drain falls, after the borrow of its
/// queue fell — dropped after it — when the lane closed and no place is left, the rule of
/// `close_case`; one winner. On the return the drain frees the case itself: the guard is marked
/// `returned` and falls without a read (amendment 48 point 2 (b) (3)).
struct CaseRelease<'a> {
    case: &'a LaneCase,
    /// The generation of the lane of the drain: never a lane opened again in the case since.
    generation: u64,
    /// Whether the drain returned.
    returned: bool,
}

impl Drop for CaseRelease<'_> {
    #[inline]
    fn drop(&mut self) {
        if !self.returned {
            case_unwound(self.case, self.generation);
        }
    }
}

/// A drain of `case` was unwound by a panic, its place given back and the borrow of its queue
/// fallen: the case of the lane of `generation`, closed, whose last place it was is freed — never
/// a lane opened again in the case since, whose word and places carry another generation. Given
/// values, not the guard. Atomic reads and an exchange: nothing in it can panic.
#[cold]
#[inline(never)]
fn case_unwound(case: &LaneCase, generation: u64) {
    let places = case.active.load(Ordering::SeqCst);
    if of_lane(places, generation) && places_of(places) == 0 {
        free_case(case, generation);
    }
}

/// Frees `case` once closed and its last drain gone: one winner.
fn free_case(case: &LaneCase, generation: u64) {
    let _ = case.word.compare_exchange(
        word(generation, CLOSING),
        word(generation + 1, FREE),
        Ordering::AcqRel,
        Ordering::Acquire,
    );
}

/// Runs the drain of the lane of `index` whose token is `generation`, on participant
/// `participant`, in `band`, with the arena lent as `scratch`.
pub(crate) fn run_drain(
    shared: &Shared,
    participant: usize,
    band: Band,
    scratch: &TaskScratch<'_>,
    index: u32,
    generation: u64,
) {
    let table = &shared.lanes;
    let Some(case) = table.case(index) else {
        return;
    };
    let now = case.word.load(Ordering::Acquire);
    let full = now >> PHASE_BITS;
    if full & TOKEN_GENERATION_MASK != generation {
        return;
    }
    let ctx = TaskContext {
        shared,
        participant,
        band,
        scratch,
        pooled: None,
        started: (!band.is_frame()).then(|| shared.clock.now()),
        node_rank: NodeRank::default(),
        version: 0,
        node: None,
        job: None,
    };
    // Declared before the borrow of the queue, so that it falls after it.
    let mut release = CaseRelease {
        case,
        generation: full,
        returned: false,
    };
    let queue = case.queue.try_borrow().ok();
    let lane = EngineLane {
        shared,
        case,
        index,
        generation: full,
        queue: queue.as_ref().and_then(|queue| queue.as_ref()),
        ctx: Some(&ctx),
    };
    let words = case.words(&table.waiting, full);
    let end = drain(&words, &lane);
    release.returned = true;
    if let DrainEnd::Left(0) = end
        && case.phase() == CLOSING
    {
        drop(queue);
        free_case(case, full);
    }
}

/// After the close of a run (amendment 21 point 11, amendment 24 point 5): one read when no
/// lane waits; otherwise a barrier, then only the lanes that wait are walked. The run written
/// closed, the barrier, the walk: facing a visit that puts a bit back, a barrier, then looks at
/// the condition, either this walk sees the bit or that look sees the run closed. Each case
/// found is visited (amendment 24 points 12 to 14): a bit left for a lane no longer stopped —
/// closed, or opened again since — is cleared, on the first visit only, the stop of the case
/// read again after; a lane whose prerequisite ended goes on, by one exchange, and a drain is
/// posted — of its own generation, read before the exchange: a lane closed meanwhile and
/// opened again never takes the place. A bit put back by the visit is a stop seen anew that a
/// walk meanwhile missed: the case is visited again, its generation read again, until none is.
pub(crate) fn runs_closed(shared: &Shared) {
    let table = &shared.lanes;
    if table.waiting.load(Ordering::SeqCst) == 0 {
        return;
    }
    Hardware::fence(Ordering::SeqCst);
    table
        .stopped
        .each_from(0, usize::MAX, Within::All, |index| {
            let Some(case) = table.cases.get(index) else {
                return true;
            };
            let mut first = true;
            loop {
                let generation = case.word.load(Ordering::Acquire) >> PHASE_BITS;
                let words = case.words(&table.waiting, generation);
                // A visit never reads the queue: the stop, the mask, the count of the lanes
                // that wait, the places and the token posted. No borrow paid for it.
                let lane = EngineLane {
                    shared,
                    case,
                    index: t3dd_base::saturated_u32(index),
                    generation,
                    queue: None,
                    ctx: None,
                };
                if !visit_stopped(&words, &lane, first) {
                    return true;
                }
                first = false;
            }
        });
}

/// Opens a lane (`Scheduler::open_lane`): its capacity within its bound, its queue allocated,
/// then a free case. Off the frame.
pub(crate) fn open_lane(shared: &Arc<Shared>, spec: LaneSpec) -> Result<Lane, TaskError> {
    if shared.stopping.load(Ordering::Acquire) {
        return Err(TaskError::Stopping);
    }
    let table = &shared.lanes;
    let most = table.most_capacity.load(Ordering::Relaxed);
    if spec.capacity.get() > most {
        return Err(TaskError::LaneTooLarge {
            capacity: spec.capacity.get(),
            most,
        });
    }
    // A table full refuses before the queue is made: a read of each case, no allocation for
    // nothing. A case taken meanwhile by another opening still lets the queue go below.
    if !table
        .cases
        .iter()
        .any(|case| case.word.load(Ordering::Acquire) & PHASE_MASK == FREE)
    {
        return Err(TaskError::LaneTableFull);
    }
    // The queue made before a case is taken: whatever its allocation does, no case is left
    // opening. A table found full after it lets it go.
    let capacity = NonZeroUsize::new(spec.capacity.get() as usize).unwrap_or(NonZeroUsize::MIN);
    let queue = BoundedQueue::new(capacity);
    for (index, case) in table.cases.iter().enumerate() {
        let now = case.word.load(Ordering::Acquire);
        if now & PHASE_MASK != FREE {
            continue;
        }
        let generation = now >> PHASE_BITS;
        if case
            .word
            .compare_exchange(
                now,
                word(generation, OPENING),
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_err()
        {
            continue;
        }
        // A drain that just left, a deposit, a close or a listing may hold the old queue a
        // moment: the new one waits out those borrows. A visit of `runs_closed` holds none: a
        // late resume never touches the lane opened again, its stop and its places carrying its
        // generation.
        drop(put_cell(&case.queue, Some(queue)));
        put_cell(&case.name, Some(spec.name));
        while case.head.pop().is_some() {}
        case.max.store(spec.max_concurrent.get(), Ordering::Relaxed);
        case.band.store(spec.band.byte(), Ordering::Relaxed);
        // A head left stopped leaves the lanes that wait by the same way (amendment 24 point 4).
        let lane = EngineLane {
            shared,
            case,
            index: t3dd_base::saturated_u32(index),
            generation,
            queue: None,
            ctx: None,
        };
        // The stop of the lane before, if one was left, then a word of this generation.
        resume_stopped(
            &case.words(&table.waiting, generation.wrapping_sub(1)),
            &lane,
        );
        case.stopped
            .swap(places_word(generation, RUNNING_HEAD), Ordering::SeqCst);
        case.pulling.store(false, Ordering::SeqCst);
        // A word of the places of this generation: a drain or a resume of the lane before
        // never takes nor gives back a place of this one.
        case.active
            .swap(places_word(generation, 0), Ordering::SeqCst);
        case.word.store(word(generation, OPEN), Ordering::Release);
        return Ok(Lane {
            shared: Arc::clone(shared),
            case: t3dd_base::saturated_u32(index),
            generation,
            closed: false,
        });
    }
    Err(TaskError::LaneTableFull)
}

/// The lanes open (`Scheduler::lane_list`). Off the frame: it allocates. Each line read
/// describes one generation of its lane: the word of phase and generation is read before the
/// values and again after them, and a case whose word moved meanwhile — its lane closed, and
/// perhaps opened again — is left out, the lane listed no longer being the one open. A word
/// grows with each close, so an unchanged word means no close began in between.
pub(crate) fn lane_list(shared: &Shared) -> Vec<LaneReading> {
    shared
        .lanes
        .cases
        .iter()
        .filter_map(|case| {
            let seen = case.word.load(Ordering::Acquire);
            if seen & PHASE_MASK != OPEN {
                return None;
            }
            let reading = LaneReading {
                name: copy_cell(&case.name).unwrap_or(""),
                band: case.band(),
                activity: LaneActivity {
                    max_concurrent: case.max.load(Ordering::Relaxed),
                    active: u32::try_from(places_of(case.active.load(Ordering::Acquire)))
                        .unwrap_or(0),
                    // The queue read under a borrow that waits out an opening, which holds it
                    // for one write: the count is never a zero taken for a queue being replaced.
                    waiting: crate::diagnostics::wide(
                        case.head.len()
                            + read_cell(&case.queue, |queue| {
                                queue.as_ref().map_or(0, BoundedQueue::len)
                            }),
                    ),
                    stopped: places_of(case.stopped.load(Ordering::Acquire)) == STOPPED_HEAD,
                    dropped: case.dropped.load(Ordering::Relaxed),
                    lost: case.lost.load(Ordering::Relaxed),
                },
            };
            // The reads above kept before the word is read again: a value written by a close
            // or an opening that followed is seen with the word it moved.
            core::sync::atomic::fence(Ordering::Acquire);
            (case.word.load(Ordering::Relaxed) == seen).then_some(reading)
        })
        .collect()
}

impl Lane {
    #[inline]
    fn case(&self) -> Option<&LaneCase> {
        self.shared.lanes.case(self.case)
    }

    /// Deposits a task of fixed payload, to run after `after` when given: no allocation. A
    /// free place posts a drain.
    ///
    /// # Errors
    ///
    /// `task.lane_full`: the queue of the lane is full, the caller keeps the element.
    pub fn push(
        &self,
        kind: &'static TaskKind,
        payload: TaskPayload,
        after: Option<RunTicket>,
    ) -> Result<(), TaskError> {
        let shared = self.shared.as_ref();
        let Some(case) = self.case() else {
            return Err(TaskError::LaneFull);
        };
        let queue = case.queue.try_borrow().map_err(|_| TaskError::LaneFull)?;
        let Some(queue) = queue.as_ref() else {
            return Err(TaskError::LaneFull);
        };
        queue
            .push(LaneItem {
                kind,
                payload,
                after,
            })
            .map_err(|_| TaskError::LaneFull)?;
        let lane = EngineLane {
            shared,
            case,
            index: self.case,
            generation: self.generation,
            queue: Some(queue),
            ctx: None,
        };
        start_drain(&case.words(&shared.lanes.waiting, self.generation), &lane);
        Ok(())
    }

    /// Closes the lane (at the step `stop` of its module): no more deposit; the elements that
    /// wait are dropped and counted; the drains running finish; the case is free again with
    /// the last that leaves. Nothing is freed nor waited for here.
    pub fn close(mut self) -> LaneClosed {
        self.closed = true;
        close_case(&self.shared, self.case, self.generation)
    }
}

impl Drop for Lane {
    fn drop(&mut self) {
        if !self.closed {
            close_case(&self.shared, self.case, self.generation);
        }
    }
}

/// Closes the lane of case `index`, of generation `generation`.
fn close_case(shared: &Shared, index: u32, generation: u64) -> LaneClosed {
    let table = &shared.lanes;
    let Some(case) = table.case(index) else {
        return LaneClosed { dropped: 0 };
    };
    // The queue borrowed before the lane is closed, and kept until the end of its emptying: a
    // drain may free the case as soon as it is closed, and an opening that takes it again waits
    // out this borrow before it touches the case (`put_cell`), so that nothing of the lane
    // opened again is ever dropped here.
    let queue = case.queue.try_borrow().ok();
    if case
        .word
        .compare_exchange(
            word(generation, OPEN),
            word(generation, CLOSING),
            Ordering::SeqCst,
            Ordering::Acquire,
        )
        .is_err()
    {
        return LaneClosed { dropped: 0 };
    }
    // The phase written, a barrier, then the head looked at: facing a drain that stops — the
    // head noted, a barrier, the phase read — one of the two sees the other (amendment 24
    // point 4).
    core::sync::atomic::fence(Ordering::SeqCst);
    #[cfg(test)]
    crate::participant::hold_at_point(&case.holds_close, &case.close_held);
    let words = case.words(&table.waiting, generation);
    let lane = EngineLane {
        shared,
        case,
        index,
        generation,
        queue: None,
        ctx: None,
    };
    // A head stopped leaves the lanes that wait.
    resume_stopped(&words, &lane);
    let mut dropped = 0_u32;
    while case.head.pop().is_some() {
        dropped += 1;
    }
    if let Some(queue) = queue.as_ref().and_then(|queue| queue.as_ref()) {
        while queue.pop().is_some() {
            dropped += 1;
        }
    }
    // Emptied: nothing below touches the queue. A case taken again from here on carries
    // another generation, and the free below fails on it without a write.
    drop(queue);
    case.dropped
        .fetch_add(u64::from(dropped), Ordering::Relaxed);
    core::sync::atomic::fence(Ordering::SeqCst);
    if places_of(case.active.load(Ordering::SeqCst)) == 0 {
        free_case(case, generation);
    }
    LaneClosed { dropped }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use loom::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
    use loom::sync::{Arc, Mutex};
    use loom::thread;

    use super::{
        DrainEnd, LaneOps, LaneWords, RUNNING_HEAD, STOPPED_HEAD, drain, give_place_back,
        leave_place, places_word, resume_stopped, start_drain, visit_stopped,
    };
    use crate::atomics::{Explored, checker};

    /// A lane of the model: its words, its elements (numbers, in the order of deposit), the
    /// prerequisite of element 0, what ran, and the drains posted.
    struct ModelLane {
        active: AtomicU64,
        pulling: AtomicBool,
        stopped: AtomicU64,
        /// The bit of the lane in the mask of the lanes that wait.
        marked: AtomicBool,
        waiting: AtomicU32,
        max: u32,
        items: Mutex<VecDeque<u32>>,
        head: Mutex<Option<u32>>,
        closed: AtomicBool,
        ran: Mutex<Vec<u32>>,
        posted: AtomicU32,
        /// The lane closes.
        closing: AtomicBool,
        /// The elements dropped.
        dropped: AtomicU32,
    }

    impl ModelLane {
        fn new(max: u32, items: &[u32], closed: bool) -> Self {
            Self {
                active: AtomicU64::new(places_word(1, 0)),
                pulling: AtomicBool::new(false),
                stopped: AtomicU64::new(places_word(1, RUNNING_HEAD)),
                marked: AtomicBool::new(false),
                waiting: AtomicU32::new(0),
                max,
                items: Mutex::new(items.iter().copied().collect()),
                head: Mutex::new(None),
                closed: AtomicBool::new(closed),
                ran: Mutex::new(Vec::new()),
                posted: AtomicU32::new(0),
                closing: AtomicBool::new(false),
                dropped: AtomicU32::new(0),
            }
        }

        fn words(&self) -> LaneWords<'_, Explored> {
            self.words_of(1)
        }

        /// The words as the lane of `generation` sees them.
        fn words_of(&self, generation: u64) -> LaneWords<'_, Explored> {
            LaneWords {
                active: &self.active,
                pulling: &self.pulling,
                stopped: &self.stopped,
                waiting: &self.waiting,
                max: self.max,
                generation,
            }
        }

        /// `close_case`: the phase written, a barrier, the head stopped resumed and dropped,
        /// what waits dropped.
        fn close(&self) {
            self.closing.store(true, Ordering::SeqCst);
            loom::sync::atomic::fence(Ordering::SeqCst);
            resume_stopped(&self.words(), self);
            self.drop_head();
            if let Ok(mut items) = self.items.lock() {
                let left = u32::try_from(items.len()).unwrap_or(0);
                items.clear();
                self.dropped.fetch_add(left, Ordering::SeqCst);
            }
        }

        /// Runs a drain for each token posted, until none is left.
        fn drain_posted(&self) {
            while self
                .posted
                .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |posted| {
                    posted.checked_sub(1)
                })
                .is_ok()
            {
                // Its elements never ask it to give the hand back: every drain leaves.
                assert!(matches!(drain(&self.words(), self), DrainEnd::Left(_)));
            }
        }
    }

    impl LaneOps for ModelLane {
        type Item = u32;

        fn pop_item(&self) -> Option<u32> {
            if let Ok(mut head) = self.head.lock()
                && let Some(item) = head.take()
            {
                return Some(item);
            }
            self.items.lock().ok()?.pop_front()
        }

        fn hold_head(&self, item: u32) {
            if let Ok(mut head) = self.head.lock() {
                *head = Some(item);
            }
        }

        fn has_items(&self) -> bool {
            self.head.lock().is_ok_and(|head| head.is_some())
                || self.items.lock().is_ok_and(|items| !items.is_empty())
        }

        fn prerequisite_closed(&self, item: &u32) -> bool {
            *item != 0 || self.closed.load(Ordering::SeqCst)
        }

        fn head_closed(&self) -> bool {
            self.closed.load(Ordering::SeqCst)
        }

        fn run(&self, item: u32) {
            if let Ok(mut ran) = self.ran.lock() {
                ran.push(item);
            }
        }

        fn post_drain(&self) {
            self.posted.fetch_add(1, Ordering::SeqCst);
        }

        fn should_yield(&self) -> bool {
            false
        }

        fn closing(&self) -> bool {
            self.closing.load(Ordering::SeqCst)
        }

        fn note_stopped(&self, stopped: bool) {
            self.marked.store(stopped, Ordering::SeqCst);
        }

        fn drop_head(&self) {
            if let Ok(mut head) = self.head.lock()
                && head.take().is_some()
            {
                self.dropped.fetch_add(1, Ordering::SeqCst);
            }
        }
    }

    /// What a run that closes does for the lanes (`runs_closed`), in the orders of the engine:
    /// the run written closed, the lanes that wait read — none, nothing more —, a barrier, the
    /// walk of the mask by acquiring reads, each bit read once. In the engine the write of the
    /// run and the read of the count are both sequentially consistent, so one total order
    /// holds them with the count moved by the drain that stops, which reads the run after a
    /// barrier: one of the two sees the other. The checker treats such accesses as acquire and
    /// release only; the read of the count is an exchange that adds nothing here, which gives
    /// the same either-or (it reads the latest count) and no barrier: the walk of the mask
    /// keeps only the barrier of the engine. In the checker the exchange makes a link — read
    /// from, or read by, the exchange of the drain — that the engine has from the one total
    /// order of sequentially consistent accesses. Two conditions keep the model true to the
    /// engine: every write of the count is a sequentially consistent exchange (the drain that
    /// stops, the resume that takes the lane out), and every read of the end of a run is
    /// sequentially consistent (`closed_past` of the table of the graphs).
    fn close_run(lane: &ModelLane) {
        lane.closed.store(true, Ordering::SeqCst);
        if lane.waiting.fetch_add(0, Ordering::SeqCst) == 0 {
            return;
        }
        loom::sync::atomic::fence(Ordering::SeqCst);
        if lane.marked.load(Ordering::Acquire) {
            visit(lane);
        }
    }

    /// The visits of `runs_closed` to the lane (generation 1), until none is to be made again.
    fn visit(lane: &ModelLane) {
        let mut first = true;
        while visit_stopped(&lane.words(), lane, first) {
            first = false;
        }
    }

    /// A lane whose head waits for a run, while the run closes: the head runs once, the
    /// lane is no longer counted as waiting, nothing is forgotten.
    #[test]
    fn lane_stopped_head_races_the_close_of_its_run() {
        checker().check(|| {
            let lane = Arc::new(ModelLane::new(1, &[0, 1], false));
            assert!(start_drain(&lane.words(), lane.as_ref()));
            let closer = {
                let lane = Arc::clone(&lane);
                thread::spawn(move || close_run(&lane))
            };
            lane.drain_posted();
            assert!(closer.join().is_ok());
            lane.drain_posted();
            let ran = lane.ran.lock().map(|ran| ran.clone()).unwrap_or_default();
            assert_eq!(ran, [0, 1], "a lane forgot or doubled an element");
            assert_eq!(lane.waiting.load(Ordering::SeqCst), 0);
        });
    }

    /// Two drains of a lane of two places, the head stopped on a run that closes meanwhile:
    /// no element passes the head, every element runs once.
    #[test]
    fn lane_pull_flag_keeps_the_order_at_two_places() {
        checker().check(|| {
            let lane = Arc::new(ModelLane::new(2, &[0, 1], false));
            let other = {
                let lane = Arc::clone(&lane);
                thread::spawn(move || {
                    if start_drain(&lane.words(), lane.as_ref()) {
                        lane.posted.fetch_sub(1, Ordering::SeqCst);
                        drain(&lane.words(), lane.as_ref());
                    }
                })
            };
            if start_drain(&lane.words(), lane.as_ref()) {
                lane.posted.fetch_sub(1, Ordering::SeqCst);
                drain(&lane.words(), lane.as_ref());
            }
            assert!(other.join().is_ok());
            let before = lane.ran.lock().map(|ran| ran.clone()).unwrap_or_default();
            assert!(
                before.is_empty(),
                "an element passed a head stopped: {before:?}"
            );
            close_run(&lane);
            lane.drain_posted();
            let ran = lane.ran.lock().map(|ran| ran.clone()).unwrap_or_default();
            assert_eq!(ran, [0, 1], "a lane forgot or doubled an element");
            assert_eq!(lane.active.load(Ordering::SeqCst), places_word(1, 0));
        });
    }

    /// A lane closes while its drain stops on a head (amendment 24 point 4): the head is
    /// dropped and counted, the lane never stays among the lanes that wait.
    #[test]
    fn lane_closes_while_its_drain_stops() {
        checker().check(|| {
            let lane = Arc::new(ModelLane::new(1, &[0, 1], false));
            assert!(start_drain(&lane.words(), lane.as_ref()));
            let closer = {
                let lane = Arc::clone(&lane);
                thread::spawn(move || lane.close())
            };
            lane.drain_posted();
            assert!(closer.join().is_ok());
            assert_eq!(
                lane.stopped.load(Ordering::SeqCst),
                places_word(1, RUNNING_HEAD),
                "a lane closed stays stopped"
            );
            assert_eq!(lane.waiting.load(Ordering::SeqCst), 0);
            assert_eq!(
                lane.dropped.load(Ordering::SeqCst),
                2,
                "an element of the lane closed was neither run nor dropped"
            );
        });
    }

    /// The close of a run resumes a lane as it closes and its case opens again (amendment 24
    /// point 4): the drain of the old lane never takes nor gives back a place of the new one.
    #[test]
    fn lane_resume_of_a_lane_gone_never_touches_the_new_one() {
        checker().check(|| {
            let lane = Arc::new(ModelLane::new(1, &[], false));
            lane.stopped
                .store(places_word(1, STOPPED_HEAD), Ordering::SeqCst);
            lane.marked.store(true, Ordering::SeqCst);
            lane.waiting.store(1, Ordering::SeqCst);
            let resumer = {
                let lane = Arc::clone(&lane);
                thread::spawn(move || {
                    if resume_stopped(&lane.words(), lane.as_ref()) {
                        start_drain(&lane.words(), lane.as_ref());
                    }
                })
            };
            // Closed, freed and opened again: generation 2, no place taken.
            resume_stopped(&lane.words(), lane.as_ref());
            lane.active.swap(places_word(2, 0), Ordering::SeqCst);
            assert!(resumer.join().is_ok());
            assert_eq!(
                lane.active.load(Ordering::SeqCst),
                places_word(2, 0),
                "the resume of the lane gone took a place of the new one"
            );
            // A drain of the old lane that was posted leaves.
            while lane
                .posted
                .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |posted| {
                    posted.checked_sub(1)
                })
                .is_ok()
            {
                leave_place(&lane.words(), lane.as_ref());
            }
            assert_eq!(
                lane.active.load(Ordering::SeqCst),
                places_word(2, 0),
                "the lane opened again lost or gained a place"
            );
            assert_eq!(lane.waiting.load(Ordering::SeqCst), 0);
            // The new lane holds no place that would wait for a drain.
            assert!(give_place_back(&lane.words_of(2)).is_none());
        });
    }

    /// A stop resumed while the lane stops anew (amendment 24 point 11): the lane stopped is
    /// never left out of the mask of the lanes that wait.
    #[test]
    fn lane_resume_races_a_new_stop() {
        checker().check(|| {
            let lane = Arc::new(ModelLane::new(1, &[], false));
            lane.stopped
                .store(places_word(1, STOPPED_HEAD), Ordering::SeqCst);
            lane.marked.store(true, Ordering::SeqCst);
            lane.waiting.store(1, Ordering::SeqCst);
            let restops = {
                let lane = Arc::clone(&lane);
                thread::spawn(move || {
                    // A drain that ran the head resumed and stops on the next: as `drain`.
                    while lane.words().is_stopped() {
                        thread::yield_now();
                    }
                    lane.stopped
                        .store(lane.words().stopped_word(), Ordering::SeqCst);
                    loom::sync::atomic::fence(Ordering::SeqCst);
                    lane.note_stopped(true);
                    lane.waiting.fetch_add(1, Ordering::SeqCst);
                })
            };
            assert!(resume_stopped(&lane.words(), lane.as_ref()));
            assert!(restops.join().is_ok());
            assert!(lane.words().is_stopped());
            assert!(
                lane.marked.load(Ordering::SeqCst),
                "a lane stopped left out of the mask of the lanes that wait"
            );
            assert_eq!(lane.waiting.load(Ordering::SeqCst), 1);
        });
    }

    /// A resume of the lane gone races the lane opened again, which stops (amendment 24 point
    /// 11): the stop of the new lane is never consumed.
    #[test]
    fn lane_stale_resume_never_takes_the_stop_of_the_new_lane() {
        checker().check(|| {
            let lane = Arc::new(ModelLane::new(1, &[], false));
            lane.stopped
                .store(places_word(1, STOPPED_HEAD), Ordering::SeqCst);
            lane.marked.store(true, Ordering::SeqCst);
            lane.waiting.store(1, Ordering::SeqCst);
            let stale = {
                let lane = Arc::clone(&lane);
                thread::spawn(move || resume_stopped(&lane.words_of(1), lane.as_ref()))
            };
            // Closed (its stop resumed), opened again in generation 2, which stops.
            resume_stopped(&lane.words_of(1), lane.as_ref());
            lane.stopped
                .swap(places_word(2, STOPPED_HEAD), Ordering::SeqCst);
            loom::sync::atomic::fence(Ordering::SeqCst);
            lane.note_stopped(true);
            lane.waiting.fetch_add(1, Ordering::SeqCst);
            assert!(stale.join().is_ok());
            assert!(
                lane.words_of(2).is_stopped(),
                "the stop of the lane opened again was taken"
            );
            assert!(
                lane.marked.load(Ordering::SeqCst),
                "the lane opened again left the mask of the lanes that wait"
            );
            assert_eq!(lane.waiting.load(Ordering::SeqCst), 1);
        });
    }

    /// The close of a run visits a bit left for a lane no longer stopped, as the lane closes,
    /// its case opens again and the new lane stops (amendment 24 point 13): the bit of the new
    /// lane is never taken away.
    #[test]
    fn lane_stale_bit_never_takes_the_bit_of_the_new_lane() {
        checker().check(|| {
            // Generation 1, not stopped, its bit left set; an element whose run is open.
            let lane = Arc::new(ModelLane::new(1, &[0], false));
            lane.marked.store(true, Ordering::SeqCst);
            let visitor = {
                let lane = Arc::clone(&lane);
                thread::spawn(move || visit_stopped(&lane.words_of(1), lane.as_ref(), true))
            };
            // Closed, opened again in generation 2, whose drain stops on its head.
            lane.stopped
                .swap(places_word(2, RUNNING_HEAD), Ordering::SeqCst);
            lane.active.swap(places_word(2, 0), Ordering::SeqCst);
            assert!(start_drain(&lane.words_of(2), lane.as_ref()));
            lane.posted.fetch_sub(1, Ordering::SeqCst);
            assert!(matches!(
                drain(&lane.words_of(2), lane.as_ref()),
                DrainEnd::Left(_)
            ));
            assert!(visitor.join().is_ok());
            assert!(
                lane.marked.load(Ordering::SeqCst),
                "the bit of the lane opened again was taken away"
            );
            assert_eq!(lane.waiting.load(Ordering::SeqCst), 1);
        });
    }

    /// A visit of a bit left for a lane no longer stopped, as the lane stops on a run which then
    /// closes and walks the mask (amendment 24 point 14): a lane whose condition closed never
    /// stays stopped.
    #[test]
    fn lane_stale_visit_never_hides_a_stop_from_its_close() {
        checker().check(|| {
            // Not stopped, its bit left set; an element whose run is open.
            let lane = Arc::new(ModelLane::new(1, &[0], false));
            lane.marked.store(true, Ordering::SeqCst);
            let visitor = {
                let lane = Arc::clone(&lane);
                thread::spawn(move || visit(&lane))
            };
            let closer = {
                let lane = Arc::clone(&lane);
                thread::spawn(move || close_run(&lane))
            };
            // The drain stops on the head, its run still open — or runs it, closed already.
            if start_drain(&lane.words(), lane.as_ref()) {
                lane.posted.fetch_sub(1, Ordering::SeqCst);
                drain(&lane.words(), lane.as_ref());
            }
            assert!(visitor.join().is_ok() && closer.join().is_ok());
            lane.drain_posted();
            assert!(
                !lane.words().is_stopped(),
                "a lane stays stopped although its condition closed"
            );
            assert_eq!(lane.waiting.load(Ordering::SeqCst), 0);
            let ran = lane.ran.lock().map(|ran| ran.clone()).unwrap_or_default();
            assert_eq!(ran, [0], "a head forgotten or resumed twice");
        });
    }
}

#[cfg(test)]
mod capacity_tests {
    use super::{LaneItem, QUEUE_SLOT_OVERHEAD_BYTES, most_lane_capacity};

    /// The bound of a lane holds its queue in the address space of the target: on a target of
    /// 32 bits, the largest capacity whose places fit, the next one not; a smaller setting
    /// wins; on a target of 64 bits, the setting alone bounds.
    #[test]
    fn a_lane_queue_fits_the_address_space() {
        let narrow = i32::MAX.unsigned_abs() as usize;
        let slot = 72;
        let most = most_lane_capacity(u32::MAX, narrow, slot);
        let bytes = |capacity: u32| u64::from(capacity) * slot as u64;
        assert!(bytes(most) <= narrow as u64, "{most} places do not fit");
        assert!(
            bytes(most + 1) > narrow as u64,
            "{} places fit, past the bound {most}",
            most + 1
        );
        assert_eq!(most_lane_capacity(1_000, narrow, slot), 1_000);
        if cfg!(target_pointer_width = "64") {
            let here = core::mem::size_of::<LaneItem>() + QUEUE_SLOT_OVERHEAD_BYTES;
            assert_eq!(
                most_lane_capacity(u32::MAX, isize::MAX.unsigned_abs(), here),
                u32::MAX
            );
        }
    }
}

#[cfg(test)]
mod panic_tests {
    use core::num::NonZeroU32;
    use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};

    use t3dd_base::NanoDuration;
    use t3dd_base::sync::MutexThroughPoison;
    use t3dd_topology::CpuTopology;

    use super::{
        CLOSING, FREE, Lane, LaneCase, LaneSpec, case_unwound, free_case, places_word, word,
    };
    use crate::participant::until;
    use crate::test_support::{exclusive_node, installed, start_without_workers};
    use crate::{
        AttachedRole, Band, CoreOccupancy, ExclusiveOutcome, GraphSpec, NoThreads, RunTicket,
        Scheduler, SchedulerConfig, TaskContext, TaskError, TaskKind, TaskPayload, VersionBase,
    };

    /// The elements the queue of a lane of the tests holds.
    const CAPACITY: u32 = 8;

    /// Tests only: the code of the drain panics here, the flag held, once, when a test posed the
    /// fault on `case`.
    pub(super) fn fault_in_pop(case: &LaneCase) {
        if case.panics_in_pop.load(Ordering::Relaxed)
            && case.panics_in_pop.swap(false, Ordering::AcqRel)
        {
            panic!("a fault of the drain of a lane posed by a test");
        }
    }

    /// Tests only: whether the head held finds its place taken, once, when a test posed the
    /// fault on `case`.
    pub(super) fn head_refused(case: &LaneCase) -> bool {
        case.refuses_head.load(Ordering::Relaxed) && case.refuses_head.swap(false, Ordering::AcqRel)
    }

    /// A sequencer of the band `Service`.
    fn sequencer(name: &'static str) -> LaneSpec {
        LaneSpec {
            name,
            max_concurrent: NonZeroU32::MIN,
            capacity: NonZeroU32::new(CAPACITY).unwrap_or(NonZeroU32::MIN),
            band: Band::Service,
        }
    }

    /// The case of `lane` on `scheduler`.
    fn case_of<'a>(scheduler: &'a Scheduler, lane: &Lane) -> &'a LaneCase {
        scheduler
            .shared
            .lanes
            .case(lane.case)
            .unwrap_or_else(|| panic!("the lane has no case"))
    }

    /// The elements lost of the one lane open on `scheduler`.
    fn lost(scheduler: &Scheduler) -> Option<u64> {
        scheduler.lane_list().first().map(|lane| lane.activity.lost)
    }

    static AFTER_FAULT_RAN: AtomicU64 = AtomicU64::new(0);

    fn after_fault(_: &TaskContext<'_>, _: TaskPayload) {
        AFTER_FAULT_RAN.fetch_add(1, Ordering::AcqRel);
    }

    static AFTER_FAULT: TaskKind = TaskKind {
        name: "test.after_fault",
        run: after_fault,
    };

    /// V6 (amendment 48 point 11): the code of the drain panics, the flag held, on one of two
    /// workers of service. The worker is not taken up — a panic of the engine — and the flag is
    /// given back with the place: the element, never taken out of the queue, runs on the other
    /// worker, and nothing is lost.
    #[test]
    fn a_panic_of_the_drain_is_not_taken_up_and_lets_the_flag_go() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(t3dd_topology::test_support::TEST_CORES)?;
        let scheduler = Scheduler::start(&SchedulerConfig::for_tests(0, 2), &topology)?;
        assert!(until(|| scheduler.status().live_workers == 2));
        let lane = scheduler.open_lane(sequencer("test.drain_fault"))?;
        case_of(&scheduler, &lane)
            .panics_in_pop
            .store(true, Ordering::Release);
        lane.push(&AFTER_FAULT, TaskPayload::default(), None)?;
        assert!(
            until(|| AFTER_FAULT_RAN.load(Ordering::Acquire) == 1),
            "the element never ran: the flag or the place stayed held"
        );
        assert!(
            until(|| scheduler.status().live_workers == 1),
            "the panic of the drain was taken up"
        );
        let status = scheduler.status();
        assert_eq!(
            (
                status.worker_panics_application,
                status.worker_panics_engine
            ),
            (0, 1)
        );
        assert_eq!(lost(&scheduler), Some(0));
        drop(lane);
        Ok(())
    }

    static NEVER_KEPT_RAN: AtomicU64 = AtomicU64::new(0);

    fn never_kept(_: &TaskContext<'_>, _: TaskPayload) {
        NEVER_KEPT_RAN.fetch_add(1, Ordering::AcqRel);
    }

    static NEVER_KEPT: TaskKind = TaskKind {
        name: "test.never_kept",
        run: never_kept,
    };

    /// V8 (amendment 48 point 11): a scheduler without a worker; another attached thread holds
    /// a run open, and the head deposited waits for it; the drain finds the place of the head
    /// taken. With the debug assertions, the check of `hold_head` panics out of `pump`; without
    /// them, `pump` returns; either way the head is counted lost, the count written before the
    /// check (amendment 48 point 3 (d)).
    #[test]
    fn a_head_a_drain_cannot_keep_is_counted_lost() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(t3dd_topology::test_support::TEST_CORES)?;
        let scheduler = start_without_workers(&topology, Box::new(NoThreads))?;
        let inside = Arc::new(AtomicBool::new(false));
        let release = Arc::new(AtomicBool::new(false));
        let slot = scheduler
            .reserve_graph_slot()
            .unwrap_or_else(|error| panic!("a slot: {error}"));
        let node = {
            let inside = Arc::clone(&inside);
            let release = Arc::clone(&release);
            exclusive_node(
                "test.held_open",
                t3dd_base::test_support::TEST_MODULE,
                move |_, _| {
                    inside.store(true, Ordering::Release);
                    t3dd_base::test_support::held_until(&release);
                    Ok(ExclusiveOutcome::Continue)
                },
            )
        };
        installed(
            &scheduler,
            slot,
            GraphSpec::new("test.held_open", vec![node]),
        );
        let ticket: Mutex<Option<RunTicket>> = Mutex::new(None);
        let pumped = std::thread::scope(|scope| {
            // The run held open on a thread of its own, attached, which pumps it.
            let holder = scope.spawn(|| -> Result<(), TaskError> {
                let mut holder = scheduler.attach_current_thread(
                    AttachedRole::Participant("test.holder"),
                    CoreOccupancy::Sleeping,
                )?;
                let started = holder
                    .run_graph(slot, Band::Frame, VersionBase(0))
                    .unwrap_or_else(|error| panic!("the run starts: {error}"));
                *ticket.locked() = Some(started);
                holder.pump(NanoDuration(u64::MAX))?;
                Ok(())
            });
            // The run let go whatever way the test leaves, so that the scope never waits on it.
            let released = t3dd_base::test_support::Lift::releasing(&release);
            assert!(
                until(|| inside.load(Ordering::Acquire)),
                "the run never began"
            );
            let after = *ticket.locked();
            let pumped = (|| -> Result<bool, TaskError> {
                let mut me = scheduler.attach_current_thread(
                    AttachedRole::Participant("test"),
                    CoreOccupancy::Sleeping,
                )?;
                let lane = scheduler.open_lane(sequencer("test.head_lost"))?;
                case_of(&scheduler, &lane)
                    .refuses_head
                    .store(true, Ordering::Release);
                lane.push(&NEVER_KEPT, TaskPayload::default(), after)?;
                let pumped = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
                    me.pump(NanoDuration(u64::MAX))
                }));
                if let Ok(Err(refused)) = pumped {
                    panic!("the pump was refused: {refused}");
                }
                assert_eq!(lost(&scheduler), Some(1), "the head lost was not counted");
                drop(lane);
                Ok(pumped.is_err())
            })();
            drop(released);
            assert!(
                matches!(holder.join(), Ok(Ok(()))),
                "the thread that held the run failed"
            );
            pumped
        })?;
        assert_eq!(
            pumped,
            cfg!(debug_assertions),
            "the check of the head panicked out of the pump without the debug assertions, or did not with them"
        );
        assert_eq!(NEVER_KEPT_RAN.load(Ordering::Acquire), 0, "a head lost ran");
        Ok(())
    }

    /// Amendment 48 point 20: a drain unwound frees the case of its own lane only, and only when
    /// no place of that lane is left — never while another drain holds one, never a lane opened
    /// again in the case since, closed in its turn with no place.
    #[test]
    fn a_drain_unwound_frees_only_the_last_place_of_its_own_lane() {
        let case = LaneCase::new();
        let lane = 1;
        case.word.store(word(lane, CLOSING), Ordering::SeqCst);
        case.active.store(places_word(lane, 1), Ordering::SeqCst);
        case_unwound(&case, lane);
        assert_eq!(
            case.word.load(Ordering::SeqCst),
            word(lane, CLOSING),
            "the case was freed while another drain held a place"
        );
        case.word.store(word(lane + 1, CLOSING), Ordering::SeqCst);
        case.active
            .store(places_word(lane + 1, 0), Ordering::SeqCst);
        case_unwound(&case, lane);
        assert_eq!(
            case.word.load(Ordering::SeqCst),
            word(lane + 1, CLOSING),
            "a drain of the lane gone freed the lane opened again in its case"
        );
        case.word.store(word(lane, CLOSING), Ordering::SeqCst);
        case.active.store(places_word(lane, 0), Ordering::SeqCst);
        case_unwound(&case, lane);
        assert_eq!(
            case.word.load(Ordering::SeqCst),
            word(lane + 1, FREE),
            "the last drain unwound left its case closed"
        );
    }

    /// How long the opening of the case is left to go on while the close is held: a bound, not
    /// a wait for a fact, since what it shows is that nothing happens — the opening waits.
    const SETTLE: core::time::Duration = core::time::Duration::from_millis(100);

    static OPENED_AGAIN: TaskKind = TaskKind {
        name: "test.opened_again",
        run: never_kept,
    };

    /// Amendment 48 point 20: a lane closes; once its phase is written, its last drain frees the
    /// case, and an opening takes it again and deposits. The close, which borrowed the queue
    /// before it wrote the phase, empties the queue of the lane closed only: the opening waits
    /// out that borrow, and the element of the lane opened again waits in it.
    #[test]
    fn a_close_never_drops_an_element_of_the_lane_opened_again() -> Result<(), TaskError> {
        let topology = CpuTopology::given_one_level(t3dd_topology::test_support::TEST_CORES)?;
        let mut config = SchedulerConfig::for_tests(0, 0);
        config.lanes.max_lanes = 1;
        let scheduler = Scheduler::start_with(&config, &topology, Box::new(NoThreads))?;
        let lane = scheduler.open_lane(sequencer("test.closes"))?;
        let generation = lane.generation;
        let case = case_of(&scheduler, &lane);
        let pushed = AtomicBool::new(false);
        let (closed, again) = std::thread::scope(|scope| {
            // Lowered as the guard falls, whatever way the test ends: inside the scope, so that a
            // failure lets the close go before the scope joins it.
            let close_held = t3dd_base::test_support::Lift::holding(&case.holds_close);
            let closer = scope.spawn(|| lane.close());
            assert!(
                until(|| case.close_held.load(Ordering::Acquire)),
                "the close never held"
            );
            // The last drain of the lane closed leaves, and frees the case.
            free_case(case, generation);
            let opener = scope.spawn(|| -> Result<Lane, TaskError> {
                let again = scheduler.open_lane(sequencer("test.again"))?;
                again.push(&OPENED_AGAIN, TaskPayload::default(), None)?;
                pushed.store(true, Ordering::Release);
                Ok(again)
            });
            let went_on = t3dd_base::test_support::until_within(
                SETTLE,
                t3dd_base::test_support::TEST_PAUSE,
                &mut || pushed.load(Ordering::Acquire),
            );
            // The close let go before any check, so that a test that fails never leaves it held.
            drop(close_held);
            assert!(
                !went_on,
                "the opening did not wait out the borrow of the close"
            );
            (closer.join(), opener.join())
        });
        let closed = closed.unwrap_or_else(|_| panic!("the close panicked"));
        let again = again.unwrap_or_else(|_| panic!("the opening panicked"))?;
        assert_eq!(
            closed.dropped, 0,
            "the close dropped an element of the lane opened again"
        );
        assert_eq!(
            scheduler
                .lane_list()
                .first()
                .map(|lane| lane.activity.waiting),
            Some(1),
            "the element of the lane opened again was lost"
        );
        drop(again);
        Ok(())
    }
}
