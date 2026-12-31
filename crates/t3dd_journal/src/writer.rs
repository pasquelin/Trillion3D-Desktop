//! The writing side: the ring of each thread, its registration, a write, the wake of the
//! idle loop.
//!
//! Each thread that writes has its own ring, one producer and one consumer: the thread
//! finds it in its local storage, encodes its record, and publishes it by a release store.
//! No cache line is shared between two writers, no compare-and-swap loop is run, nothing is
//! allocated and no lock is taken once the ring exists. Full, a ring loses the new record
//! and counts it, by level; the service turns the count into a gap of the history.
//!
//! The scheduler registers each worker and each dedicated thread when it creates it, off
//! the frame (`register_current_thread`); any other thread receives a smaller ring at its
//! first write. The rings together stay within a budget (`journal.rings_max_bytes`): past
//! it, a new ring is cut down, to `journal.min_ring_records` at least, and the journal says
//! so. There is no greatest number of writers. The ring of a thread that ended is given back
//! by the first drain that finds it empty, and its place serves again; empty at the end of its
//! thread, it leaves its room in the budget at once.

use core::cell::RefCell;
use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering, fence};
use std::sync::{LazyLock, Mutex, OnceLock};
use std::task::Waker;

use t3dd_alloc::CacheAligned;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{EncodeArg, EncodedArgs, MonotonicClock, Nanos, RawHandle, TickIndex};
use t3dd_collections::{BoundedQueue, SpscConsumer, SpscRing};

use crate::channels::JOURNAL_CHANNEL;
use crate::error::JournalError;
use crate::level::{JournalLevel, LEVEL_COUNT};
use crate::record::{Marks, RECORD_BYTES, RingSlot, WriterRecord};
use crate::service;
use crate::settings;
use crate::site::JournalSite;

/// The clock of the instants of the records: given by the facade before any thread of the
/// engine, or started by the first record written without it.
static CLOCK: OnceLock<MonotonicClock> = OnceLock::new();

/// Gives the journal the engine's monotonic clock, so that the instants of its records share
/// the origin of every other instant of the engine. Once, by the facade, at the first step of
/// the start, before any thread of the engine. Refused once the journal has a clock, given
/// or started by a first record: the records already written keep their origin.
pub fn set_clock(clock: MonotonicClock) -> Result<(), JournalError> {
    CLOCK.set(clock).map_err(|_| JournalError::ClockAlreadySet)
}

/// The clock the journal keeps, started at its first need when none was given: every host the
/// facade starts in a process reads it, so that their instants and those of the records share
/// one origin. A copy, the same origin.
pub fn shared_clock() -> MonotonicClock {
    *clock()
}

/// The clock of the journal.
pub(crate) fn clock() -> &'static MonotonicClock {
    CLOCK.get_or_init(MonotonicClock::start)
}

/// Fixed (structure): the mark of an entry whose ring holds records to drain, the lowest bit
/// of its marks.
const PENDING: u8 = 1;
/// The mark of an entry whose thread ended, the bit above `PENDING`.
const ENDED: u8 = 1 << 1;
/// The mark of an entry whose ring was cut down, and for which the service left the ring that
/// makes it whole (`RingEntry::more`).
const MORE: u8 = 1 << 2;
/// The mark of an entry whose thread ended with nothing left to drain: its bytes left the budget
/// then (`RINGS_BYTES`), and wait in `ENDED_BYTES` for the ring to be given back.
const ROOM_LEFT: u8 = 1 << 3;

/// Fixed (structure): the state of an entry of the list of rings that no thread holds.
const ENTRY_FREE: u8 = 0;
/// Fixed (structure): the state of an entry claimed by a thread being registered.
const ENTRY_CLAIMED: u8 = 1;
/// Fixed (structure): the state of a live entry, whose ring its thread writes and the
/// service drains.
const ENTRY_LIVE: u8 = 2;

/// An entry of the list of rings: what the writer, the service and the loop share of one
/// ring. Alone on its cache line: the writer stores into it, never a neighbour's.
pub(crate) struct RingEntry {
    /// Free, claimed by a thread being registered, or live.
    state: AtomicU8,
    /// The marks of the ring, one word so that each is set and read with the other: `PENDING`,
    /// set by the writer when a record makes the ring, as the service left it, non-empty, and
    /// by the end of the thread, cleared by the service before it drains, the one load per
    /// ring of the loop that asks whether a drain is worth it; `ENDED`, set with `PENDING` by
    /// the end of the thread, after its last record, cleared only when the entry is given
    /// back; `MORE`, set by the service once the rest of a ring cut down waits for its
    /// thread; `ROOM_LEFT`, set with `ENDED`. Every change is a read-modify-write, so that each
    /// publishes after the last.
    marks: AtomicU8,
    /// The number of the thread.
    thread: AtomicU32,
    /// The records lost because the ring was full, by level, since the last drain.
    lost: [AtomicU64; LEVEL_COUNT],
    /// The receiving end of the ring, from its registration to the drain that takes it.
    handoff: Mutex<Option<SpscConsumer<RingSlot>>>,
    /// The records its ring was cut down by, 0 for a whole ring.
    missing: AtomicU32,
    /// The rest of a ring cut down, made by the service once the budget has room, until its
    /// thread takes it, its first ring full, or ends.
    more: Mutex<Option<WritingEnd>>,
    /// Held by the end of the thread while it looks at what its ring holds and marks the entry,
    /// and by a drain while it looks for that end (`EndOfRing`). Never by a write: beside `more`,
    /// which a write tries without waiting, and would find taken, its record lost.
    ending: Mutex<()>,
}

impl RingEntry {
    const fn claimed() -> Self {
        Self {
            state: AtomicU8::new(ENTRY_CLAIMED),
            marks: AtomicU8::new(0),
            thread: AtomicU32::new(0),
            lost: [const { AtomicU64::new(0) }; LEVEL_COUNT],
            handoff: Mutex::new(None),
            missing: AtomicU32::new(0),
            more: Mutex::new(None),
            ending: Mutex::new(()),
        }
    }

    /// Makes the entry live for the ring of the thread numbered `thread`, cut down by `missing`,
    /// whose receiving end `consumer` the service takes.
    fn goes_live(&self, thread: u32, missing: u32, consumer: SpscConsumer<RingSlot>) {
        self.thread.store(thread, Ordering::Relaxed);
        self.missing.store(missing, Ordering::Relaxed);
        *self.handoff.locked() = Some(consumer);
        // The locks the end of the thread takes, taken once here, at the birth of the ring, off
        // the frame: where the system lock behind each is made at its first use (a POSIX mutex in
        // a box of the heap: macOS, iOS, others), it is made now, never at the end of the thread
        // (`WritingEnd`), which may come in the frame of a scheduler started after — a frame
        // worker of a stopped one. Made once per entry: the entries live as long as the process.
        // The test `the_end_of_a_thread_takes_the_lock_of_the_rest_without_an_allocation` proves
        // it on those systems; where the lock needs no box (Linux, Android, Windows), it passes
        // without these lines too. The first is needed everywhere, and before the entry is live: a
        // thread that ended with this entry, given back since, may still be about to take the rest
        // under that lock (`WritingEnd`), and must not find that of the new thread.
        drop(self.more.locked());
        drop(self.ending.locked());
        self.state.store(ENTRY_LIVE, Ordering::Release);
    }

    /// Whether the ring has a thread and its receiving end may be taken.
    pub(crate) fn is_live(&self) -> bool {
        self.state.load(Ordering::Acquire) == ENTRY_LIVE
    }

    /// Takes the receiving end of a ring just registered, without waiting: `None` while its
    /// registration holds it.
    pub(crate) fn take_consumer(&self) -> Option<SpscConsumer<RingSlot>> {
        self.handoff
            .try_lock()
            .ok()
            .and_then(|mut handoff| handoff.take())
    }

    /// Whether the thread ended with every loss of its ring said.
    pub(crate) fn ended_without_loss(&self) -> bool {
        ended_with_losses_said(self)
    }

    /// Whether the thread ended with every loss of its ring said, asked by the drain after it took
    /// records or losses out of the ring.
    pub(crate) fn ended_as_it_was_drained(&self) -> bool {
        ended_as_it_was_drained(self)
    }

    /// The records its ring was cut down by, 0 for a whole ring.
    pub(crate) fn missing(&self) -> u32 {
        self.missing.load(Ordering::Relaxed)
    }

    /// Makes the ring of `missing` records that makes this ring, cut down at its birth, whole, if
    /// the budget has room for all of it, and leaves it to the thread. Says whether it did. The
    /// service alone calls it, in a drain: the thread makes nothing while it writes.
    pub(crate) fn complete(&self, missing: u32) -> bool {
        if !reserve_whole(COUNTS, missing, settings::rings_max_bytes()) {
            return false;
        }
        let Some(more) = WritingEnd::of_bytes_reserved(missing, 0, self.thread()) else {
            return false;
        };
        let mut place = self.more.locked();
        // Read under the lock: a thread that ends marks its entry and empties the place in one
        // hold of it, so that no ring is left to a thread that ended.
        if self.marks.load(Ordering::Relaxed) & ENDED != 0 {
            drop(place);
            // Ended in its turn: the next drain gives it back.
            drop(more);
            return true;
        }
        *place = Some(more);
        drop(place);
        // After the lock is let go, so that the thread that reads the mark finds it free.
        self.marks.fetch_or(MORE, Ordering::Release);
        true
    }

    /// The number of the thread.
    pub(crate) fn thread(&self) -> u32 {
        self.thread.load(Ordering::Relaxed)
    }

    /// Clears the mark of a ring with records, before the service drains it, and says whether
    /// the thread ended. A relaxed load first: an unmarked ring costs the drain no exclusive
    /// hold of the writer's line, and a load too old leaves the mark up for the next drain.
    /// Then a read-modify-write in Acquire: it reads the mark the writer set after its record,
    /// so that the drain sees the record, or the writer's comes after it and marks the ring
    /// again; and an end read here comes with the ring's last records and losses.
    pub(crate) fn take_pending(&self) -> bool {
        if self.marks.load(Ordering::Relaxed) & PENDING == 0 {
            return false;
        }
        self.marks.fetch_and(!PENDING, Ordering::Acquire) & ENDED != 0
    }

    /// Marks the ring again as holding records the drain left for the next one: a
    /// read-modify-write, never a store, which would cut the chain of what the writer published.
    pub(crate) fn mark_pending(&self) {
        self.marks.fetch_or(PENDING, Ordering::Release);
    }

    /// Whether the ring holds records: one relaxed load.
    pub(crate) fn is_pending(&self) -> bool {
        self.marks.load(Ordering::Relaxed) & PENDING != 0
    }

    /// Whether the ring is marked by a record of a thread that runs: marked, its thread not
    /// ended. One relaxed load; for the aids of the tests (`test_support`).
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub(crate) fn is_marked_by_a_record(&self) -> bool {
        self.marks.load(Ordering::Relaxed) & (PENDING | ENDED) == PENDING
    }

    /// Whether the ring is marked by the end of its thread and not taken by a drain yet. One
    /// relaxed load; for the aids of the tests (`test_support`).
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub(crate) fn is_marked_by_its_end(&self) -> bool {
        self.marks.load(Ordering::Relaxed) & (PENDING | ENDED) == PENDING | ENDED
    }

    /// Takes the counts of the records lost since the last call, by level.
    pub(crate) fn take_lost(&self) -> [u64; LEVEL_COUNT] {
        take_counts(&self.lost)
    }

    /// Gives the entry back once its thread ended and its ring is empty: the bytes of this ring
    /// of `capacity` records leave the count that holds them, and the place serves a thread
    /// registered later.
    pub(crate) fn release(&self, capacity: usize) {
        ring_given_back(self, COUNTS, bytes_of_capacity(capacity));
        self.state.store(ENTRY_FREE, Ordering::Release);
    }
}

/// What the end of a thread and the drains share of a ring to count its bytes. The functions
/// below are written over it, so that the engine runs them on an entry and the model checker on
/// its own atomics (`ring_end_model`).
trait EndOfRing {
    /// Runs `look` while no other end or drain looks at this ring.
    fn alone<R>(&self, look: impl FnOnce() -> R) -> R;
    /// Whether every loss of the ring was said.
    fn losses_said(&self) -> bool;
    /// The marks, in Acquire: an end read here comes with the ring's last records and losses.
    fn marks_now(&self) -> u8;
    /// Adds `marks`, in Release.
    fn raise(&self, marks: u8);
    /// Clears the marks, and gives those there were.
    fn clear(&self) -> u8;
}

impl EndOfRing for RingEntry {
    fn alone<R>(&self, look: impl FnOnce() -> R) -> R {
        let _ending = self.ending.locked();
        look()
    }

    fn losses_said(&self) -> bool {
        self.lost
            .iter()
            .all(|count| count.load(Ordering::Relaxed) == 0)
    }

    fn marks_now(&self) -> u8 {
        self.marks.load(Ordering::Acquire)
    }

    fn raise(&self, marks: u8) {
        self.marks.fetch_or(marks, Ordering::Release);
    }

    fn clear(&self) -> u8 {
        self.marks.swap(0, Ordering::Relaxed)
    }
}

/// The end of the thread of a ring of `bytes`: the marks in one write, so that no drain sees one
/// without the others. A ring empty (`is_empty`, asked by the thread that alone fills it, so that
/// it stays so), its losses said, leaves its room in the budget here, not when it is given back.
fn ring_ends<B: RingsBytes>(
    ring: &impl EndOfRing,
    (used, ended): (&B, &B),
    bytes: u64,
    is_empty: impl FnOnce() -> bool,
) {
    ring.alone(|| {
        let mut marks = PENDING | ENDED;
        if is_empty() && ring.losses_said() {
            marks |= ROOM_LEFT;
            // Into the one count before out of the other: a birth that reads the room left reads
            // these bytes among those that wait (`reserve_ring`). Both before the marks, which
            // who gives the ring back acquires: it never takes out bytes not counted yet.
            ended.add(bytes);
            used.take_out(bytes);
        }
        ring.raise(marks);
    });
}

/// Whether the thread of a ring ended with every loss said.
fn ended_with_losses_said(ring: &impl EndOfRing) -> bool {
    ring.marks_now() & ENDED != 0 && ring.losses_said()
}

/// The same, asked by the drain that just took records or losses out of the ring. Alone, as the
/// end of the thread looks at its ring: that end came before, and is read here, or it comes
/// after, finds the ring as this drain left it, and leaves its room itself. Never neither.
fn ended_as_it_was_drained(ring: &impl EndOfRing) -> bool {
    ring.alone(|| ended_with_losses_said(ring))
}

/// The ring of `bytes` of an ended thread is given back: its bytes leave the count that holds
/// them, that of the budget unless the end of the thread took them out of it. The caller read the
/// end in Acquire, so its marks and its counts come before these.
fn ring_given_back<B: RingsBytes>(ring: &impl EndOfRing, (used, ended): (&B, &B), bytes: u64) {
    let holds = if ring.clear() & ROOM_LEFT != 0 {
        ended
    } else {
        used
    };
    holds.take_out(bytes);
}

/// The rings of every thread that writes or wrote: append-only, read without a lock; a place
/// given back serves again.
pub(crate) static RINGS: boxcar::Vec<CacheAligned<RingEntry>> = boxcar::Vec::new();

/// The bytes of the rings against `journal.rings_max_bytes`: those of every ring that exists,
/// but the empty ones of ended threads (`ENDED_BYTES`).
static RINGS_BYTES: AtomicU64 = AtomicU64::new(0);

/// The bytes of the empty rings of ended threads not given back yet: room for a new ring already,
/// so that its birth depends on no other thread at work on them; up to a whole budget of them,
/// past which they count (`taken`).
static ENDED_BYTES: AtomicU64 = AtomicU64::new(0);

/// The two counts of the bytes of the rings: against the budget, and waiting to be given back.
const COUNTS: (&AtomicU64, &AtomicU64) = (&RINGS_BYTES, &ENDED_BYTES);

/// Fixed (structure): the number that names no thread: the gap of the records written where
/// no ring could hold them carries it. The threads are numbered from the next one.
pub const NO_THREAD: u32 = 0;

/// The number of the next thread registered.
static NEXT_THREAD: AtomicU32 = AtomicU32::new(NO_THREAD + 1);

/// The records lost without a ring to count them in, by level: written while the thread's
/// local storage is being torn down, or while its writer is in use by the journal itself.
static UNATTRIBUTED_LOST: CacheAligned<[AtomicU64; LEVEL_COUNT]> =
    CacheAligned([const { AtomicU64::new(0) }; LEVEL_COUNT]);

/// Takes the counts of the records lost without a ring, by level.
pub(crate) fn take_unattributed_lost() -> [u64; LEVEL_COUNT] {
    take_counts(&UNATTRIBUTED_LOST)
}

/// Takes `counts`, by level, and sets them back to zero.
fn take_counts(counts: &[AtomicU64; LEVEL_COUNT]) -> [u64; LEVEL_COUNT] {
    counts
        .each_ref()
        .map(|count| count.swap(0, Ordering::Relaxed))
}

/// Fixed (structure): the bit of the word of the wake that says the loop rests: the first
/// record written into an empty ring wakes it. Set by the loop when it goes idle, cleared when
/// it starts a batch again or by the one writer that takes it.
pub(crate) const WAKE_ARMED: u8 = 1;
/// Fixed (structure): the bit that says a writer took the waker out of its place and is waking
/// the loop: while it is set, no other writer touches the place.
pub(crate) const WAKER_OUT: u8 = 1 << 1;
/// Fixed (structure): the bit that says another writer took `WAKE_ARMED` while the waker was
/// out: the writer that holds it wakes the loop once more before it gives it back.
pub(crate) const WAKE_MISSED: u8 = 1 << 2;

/// A waker of the idle loop in its place, with the generation of the hold that gave it.
pub(crate) type PlacedWaker = (u64, Waker);

/// What the wake of the idle loop is made of: one word of state, the generation of the hold,
/// the place of the waker. The functions of the wake are written over it, so that the engine
/// runs them on the hardware's atomics and its bounded queue, and the model checker on its
/// own (`writer::idle_wake_model`): a model calls them, it does not copy them.
pub(crate) trait IdleWakeParts {
    /// A full barrier.
    fn full_fence(&self);
    /// Loads the word of state.
    fn load_word(&self, order: Ordering) -> u8;
    /// Changes the word of state from `current` to `new`, if it holds `current`; may fail while
    /// it does. The only way the word changes.
    fn exchange_word(
        &self,
        current: u8,
        new: u8,
        success: Ordering,
        failure: Ordering,
    ) -> Result<u8, u8>;
    /// Loads the generation.
    fn generation(&self, order: Ordering) -> u64;
    /// Moves the generation on, by one.
    fn advance_generation(&self, order: Ordering);
    /// Takes the waker out of its place, if one is there.
    fn take_waker(&self) -> Option<PlacedWaker>;
    /// Puts a waker in its place, or gives it back when the place is full.
    fn put_waker(&self, placed: PlacedWaker) -> Result<(), PlacedWaker>;
}

/// The wake of the idle loop of the process.
struct IdleWake {
    /// The word of state: `WAKE_ARMED`, `WAKER_OUT`, `WAKE_MISSED`. Read by every record kept;
    /// changed only by an exchange, at a rest, at a batch and at a wake; alone on its line.
    word: CacheAligned<AtomicU8>,
    /// The generation of the hold of the waker: moved on when a hold is let go, so that a
    /// waker of a hold let go is never put back in its place.
    generation: AtomicU64,
    /// The place of the waker, one slot, made at the first hold of the process.
    place: LazyLock<BoundedQueue<PlacedWaker>>,
}

impl IdleWakeParts for IdleWake {
    #[inline]
    fn full_fence(&self) {
        fence(Ordering::SeqCst);
    }

    #[inline]
    fn load_word(&self, order: Ordering) -> u8 {
        self.word.load(order)
    }

    #[inline]
    fn exchange_word(
        &self,
        current: u8,
        new: u8,
        success: Ordering,
        failure: Ordering,
    ) -> Result<u8, u8> {
        self.word
            .compare_exchange_weak(current, new, success, failure)
    }

    fn generation(&self, order: Ordering) -> u64 {
        self.generation.load(order)
    }

    fn advance_generation(&self, order: Ordering) {
        self.generation.fetch_add(1, order);
    }

    /// Never makes the place: before the first hold, there is no waker to take.
    fn take_waker(&self) -> Option<PlacedWaker> {
        LazyLock::get(&self.place).and_then(BoundedQueue::pop)
    }

    fn put_waker(&self, placed: PlacedWaker) -> Result<(), PlacedWaker> {
        LazyLock::force(&self.place).push(placed)
    }
}

/// Makes the place of the waker: one slot.
fn waker_place() -> BoundedQueue<PlacedWaker> {
    BoundedQueue::new(NonZeroUsize::MIN)
}

/// The wake of the idle loop of the process.
static IDLE_WAKE: IdleWake = IdleWake {
    word: CacheAligned(AtomicU8::new(0)),
    generation: AtomicU64::new(0),
    place: LazyLock::new(waker_place),
};

/// Arms the wake on `parts`: the loop rests. Already armed, nothing changes, and a writer that
/// takes it wakes the loop once. Then a full barrier: the loop asks once more whether a ring
/// holds records, and a record written while it armed is either seen by that question or
/// wakes it, never neither.
pub(crate) fn arm<P: IdleWakeParts>(parts: &P) {
    // Relaxed: the value read is only the first guess of the exchange.
    let mut word = parts.load_word(Ordering::Relaxed);
    while word & WAKE_ARMED == 0 {
        // Release: the arming comes after everything the loop did before its rest. Relaxed on
        // failure: the value read is the next guess.
        match parts.exchange_word(
            word,
            word | WAKE_ARMED,
            Ordering::Release,
            Ordering::Relaxed,
        ) {
            Ok(_) => break,
            Err(now) => word = now,
        }
    }
    parts.full_fence();
}

/// Disarms the wake on `parts`: the loop starts a batch again. One relaxed load when it is not
/// armed, the case of every batch the journal did not wake. A load that misses an arming made
/// meanwhile by another thread (a drain at rest arms too) places this disarming before it, as
/// a store would have been: that arming stands, as it did.
pub(crate) fn disarm<P: IdleWakeParts>(parts: &P) {
    let mut word = parts.load_word(Ordering::Relaxed);
    while word & WAKE_ARMED != 0 {
        // Release, as the arming; Relaxed on failure: the value read is the next guess.
        match parts.exchange_word(
            word,
            word & !WAKE_ARMED,
            Ordering::Release,
            Ordering::Relaxed,
        ) {
            Ok(_) => return,
            Err(now) => word = now,
        }
    }
}

/// Takes the armed mark on `parts`, if it is set: says whether this caller holds the waker now
/// and is to wake the loop (`wake_taken`). The caller has just written what the loop is to see
/// (a mark, a request); the full barrier keeps that write before the read of the word, as the
/// loop keeps its arming before its read of the marks. Then a relaxed load, the one access of
/// a record kept while the loop runs: the exchange is tried only while the loop rests.
#[inline]
pub(crate) fn take_wake<P: IdleWakeParts>(parts: &P) -> bool {
    parts.full_fence();
    let word = parts.load_word(Ordering::Relaxed);
    word & WAKE_ARMED != 0 && take_armed(parts, word)
}

/// The armed mark seen: takes it. With the waker in its place, this caller takes the waker
/// out (`WAKER_OUT`) and wakes the loop; with the waker out already, it leaves the wake to the
/// writer that holds it (`WAKE_MISSED`) and is done. One exchange of the word does either, so
/// that the holder, which gives the waker back by an exchange too, always reads the mark.
#[cold]
fn take_armed<P: IdleWakeParts>(parts: &P, mut word: u8) -> bool {
    while word & WAKE_ARMED != 0 {
        let out = word & WAKER_OUT != 0;
        let taken = if out {
            (word & !WAKE_ARMED) | WAKE_MISSED
        } else {
            (word & !WAKE_ARMED) | WAKER_OUT
        };
        // AcqRel: the release publishes this caller's record to the writer that reads
        // `WAKE_MISSED` and wakes the loop for it; the acquire reads the place as the last
        // writer that gave the waker back left it. Relaxed on failure: the next guess.
        match parts.exchange_word(word, taken, Ordering::AcqRel, Ordering::Relaxed) {
            Ok(_) => return !out,
            Err(now) => word = now,
        }
    }
    false
}

/// Wakes the loop as the writer that holds the waker (`take_wake` said so): takes the waker out
/// of its place, wakes the loop, puts it back unless its hold was let go meanwhile (`put_back`),
/// then gives the waker back by an exchange of the word. A `WAKE_MISSED` read by that exchange
/// is a rest another writer found while the waker was out: it is cleared, and the loop woken
/// once more.
/// Each turn answers a rest of its own: the loop is never woken more often than it rested, a
/// writer wakes it at most twice in one rest, and no writer waits for another.
pub(crate) fn wake_taken<P: IdleWakeParts>(parts: &P) {
    loop {
        if let Some(placed) = parts.take_waker() {
            placed.1.wake_by_ref();
            put_back(parts, placed);
        }
        // Relaxed: the first guess of the exchange.
        let mut word = parts.load_word(Ordering::Relaxed);
        loop {
            let missed = word & WAKE_MISSED != 0;
            let given = if missed {
                word & !WAKE_MISSED
            } else {
                word & !WAKER_OUT
            };
            // AcqRel: the acquire reads the record of the writer that set `WAKE_MISSED`, which
            // the next wake makes the loop see; the release gives the place, as this writer left
            // it, to the next writer that takes the waker out. Relaxed on failure: the next
            // guess.
            match parts.exchange_word(word, given, Ordering::AcqRel, Ordering::Relaxed) {
                Ok(_) if missed => break,
                Ok(_) => return,
                Err(now) => word = now,
            }
        }
    }
}

/// Lets go of the hold whose waker is in `parts`: the generation moves on, then the waker
/// leaves its place. A writer that holds it at that moment drops it instead of putting it
/// back, or, past its first look at the generation, takes it out again (`put_back`).
pub(crate) fn let_go<P: IdleWakeParts>(parts: &P) {
    // Release: a writer that reads the new generation (in acquire) drops the waker it holds.
    parts.advance_generation(Ordering::Release);
    // A full barrier between the move and the take, as a writer has one between its put and
    // its second look at the generation: a waker put back in the race is taken here, or taken
    // out again by its writer.
    parts.full_fence();
    drop(parts.take_waker());
}

/// Puts back in its place the waker a writer took out, unless its hold was let go: no waker of a
/// hold let go stays there. After each put, a second look at the generation: moved on, the
/// waker in the place is taken out again, and dropped, or put back by the same rule when it is of
/// the hold of now, which may be let go in its turn. One more turn only for one more hold let go
/// meanwhile.
pub(crate) fn put_back<P: IdleWakeParts>(parts: &P, mut placed: PlacedWaker) {
    loop {
        let generation = placed.0;
        // Acquire: pairs with the release of the generation when the hold is let go. Full, the
        // place holds the waker of a later hold: this one is dropped too.
        if parts.generation(Ordering::Acquire) != generation || parts.put_waker(placed).is_err() {
            return;
        }
        // A full barrier between the put and the second look, as `let_go` has one between its
        // move of the generation and its take: either its take finds this waker, or this look
        // finds its generation.
        parts.full_fence();
        if parts.generation(Ordering::Acquire) == generation {
            return;
        }
        match parts.take_waker() {
            Some(found) => placed = found,
            None => return,
        }
    }
}

/// Puts `waker`, of the hold of `generation`, in its place. A waker found there is of a hold let
/// go, put back by a writer in a race with that release, or the one this hold gave before: it
/// is dropped. Never waits: each writer puts back at most one waker of a past hold.
pub(crate) fn place_waker<P: IdleWakeParts>(parts: &P, generation: u64, waker: Waker) {
    let mut placed = (generation, waker);
    while let Err(back) = parts.put_waker(placed) {
        drop(parts.take_waker());
        placed = back;
    }
}

/// Fixed (structure): the hold of the waker free, as `IDLE_WAKER_HELD` holds it; held, it holds
/// the rank of the name of its holder in `IDLE_WAKER_HOLDERS`, plus one.
const HOLD_FREE: usize = 0;

/// Whether a hold of the waker lives, and the rank of its holder: taken by an exchange, so that
/// one hold lives at a time in the process.
static IDLE_WAKER_HELD: AtomicUsize = AtomicUsize::new(HOLD_FREE);

/// The names of the holders of the process: read without a lock by a refusal, which names the
/// holder. A name is added the first time a hold is asked for it, refused or not, off any frame
/// (twice when two first asks of one name race: the first found serves): a process asks for a
/// few, the kinds and profiles of its hosts.
static IDLE_WAKER_HOLDERS: boxcar::Vec<&'static str> = boxcar::Vec::new();

/// Fixed (format): the name said of a holder whose name cannot be read, which does not happen:
/// a rank is published only once its name is in the list.
const UNNAMED_HOLDER: &str = "a host";

/// The hold of the waker of the idle loop: one at a time in the process, by the host that runs.
/// The waker given through it wakes the loop of that host; let go, the generation moves on and
/// the waker leaves its place.
#[derive(Debug)]
pub struct IdleWakerHold {
    /// Who holds it.
    holder: &'static str,
    /// The generation of the hold.
    generation: u64,
}

/// Takes the hold of the waker of the idle loop for `holder`, the host that starts, named by
/// its kind and profile: the first step of its start, before anything of the process is
/// touched. The waker is given once the loop exists ([`IdleWakerHold::set_waker`]); the hold
/// is let go when it is dropped (the stop, a failed start, a panic).
///
/// # Errors
///
/// `journal.idle_waker_already_set`, naming the holder, while another hold lives: one host
/// runs at a time in a process.
pub fn hold_idle_waker(holder: &'static str) -> Result<IdleWakerHold, JournalError> {
    let rank = IDLE_WAKER_HOLDERS
        .iter()
        .find(|(_, name)| **name == holder)
        .map_or_else(|| IDLE_WAKER_HOLDERS.push(holder), |(rank, _)| rank);
    // AcqRel: the acquire puts this hold after the release of the last one, its generation
    // moved on and its waker out of the place; the release publishes the name of this holder,
    // pushed above, with its rank. Acquire on failure: the rank read comes with its name.
    match IDLE_WAKER_HELD.compare_exchange(
        HOLD_FREE,
        rank.saturating_add(1),
        Ordering::AcqRel,
        Ordering::Acquire,
    ) {
        Ok(_) => {}
        Err(held) => {
            let holder = held
                .checked_sub(1)
                .and_then(|rank| IDLE_WAKER_HOLDERS.get(rank))
                .map_or(UNNAMED_HOLDER, |name| *name);
            return Err(JournalError::IdleWakerAlreadySet { holder });
        }
    }
    // The place is made here, once in the process, so that a write never makes it.
    let _place = LazyLock::force(&IDLE_WAKE.place);
    Ok(IdleWakerHold {
        holder,
        // Relaxed: the generation was moved on before the release this hold acquired.
        generation: IDLE_WAKE.generation(Ordering::Relaxed),
    })
}

impl IdleWakerHold {
    /// Gives the journal the waker of the loop of the host, made from the loop's wake handle,
    /// once the loop exists: once per hold, before its loop first rests. A waker found in the
    /// place is dropped; given again while a writer holds the waker out, it would make that
    /// writer find the place empty and lose the wake of that rest.
    pub fn set_waker(&self, waker: Waker) {
        place_waker(&IDLE_WAKE, self.generation, waker);
    }

    /// Who holds it.
    pub fn holder(&self) -> &'static str {
        self.holder
    }
}

impl Drop for IdleWakerHold {
    /// The generation moves on, the waker leaves its place, then the hold is free.
    fn drop(&mut self) {
        let_go(&IDLE_WAKE);
        // Release: the next hold, which acquires it, comes after this release.
        IDLE_WAKER_HELD.store(HOLD_FREE, Ordering::Release);
    }
}

/// Arms the wake: the loop goes idle, no batch is in flight. The first record written into
/// an empty ring wakes it, once. Arming ends with a full barrier, and the loop then asks
/// `any_ring_pending` once more before it sleeps: a record written while it armed either
/// wakes it or is seen by that question, never neither.
pub fn arm_idle_wake() {
    arm(&IDLE_WAKE);
}

/// Whether the wake is armed: the loop rests, and no wake of this rest is on its way, since a
/// writer that takes it lowers it. One relaxed load of the word of state, for a reader that
/// tells a loop at rest from one woken and not yet running.
pub fn idle_wake_armed() -> bool {
    IDLE_WAKE.load_word(Ordering::Relaxed) & WAKE_ARMED != 0
}

/// Wakes the idle loop if it is armed: the writer or request that takes the armed mark wakes
/// it, or leaves it to the writer that holds the waker. Public for the loop's own drain at
/// rest, which wakes through it the loop the log wakes when its next drain is refused: one
/// source for every wake of the rest.
pub fn wake_idle_loop() {
    if take_idle_wake() {
        call_idle_waker();
    }
}

/// Takes the armed mark, if it is set: says whether this caller holds the waker and is to
/// wake the loop.
#[inline]
fn take_idle_wake() -> bool {
    take_wake(&IDLE_WAKE)
}

/// Wakes the idle loop as the writer that holds the waker.
fn call_idle_waker() {
    wake_taken(&IDLE_WAKE);
}

/// Disarms the wake: the loop starts a batch again, and drains at its service points.
pub fn disarm_idle_wake() {
    disarm(&IDLE_WAKE);
}

/// The kind of thread a ring is made for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum RingKind {
    /// A worker or a dedicated thread, registered by the scheduler.
    Engine,
    /// Any other thread, at its first write.
    Other,
}

/// The bytes a ring of `records` records takes.
fn ring_bytes(records: u32) -> u64 {
    u64::from(records).saturating_mul(RECORD_BYTES_WIDE)
}

/// The bytes a ring made takes, from its capacity: the same when its thread ends and when it is
/// given back.
fn bytes_of_capacity(capacity: usize) -> u64 {
    ring_bytes(t3dd_base::saturated_u32(capacity))
}

/// `RECORD_BYTES`, as the budget counts bytes.
const RECORD_BYTES_WIDE: u64 = RECORD_BYTES as u64;

/// The site of the record that says a ring, at its least already, takes the rings past their
/// budget.
static RING_PAST_BUDGET: JournalSite = JournalSite::new(
    JournalLevel::Warning,
    JOURNAL_CHANNEL,
    t3dd_base::joined_text!(
        "the ring of thread {} holds {} records, the least, past `",
        crate::settings::names::JOURNAL_RINGS_MAX_BYTES,
        "` ({} bytes)"
    ),
    file!(),
    line!(),
);

/// The site of the record that says a ring was cut down.
static RING_CUT_DOWN: JournalSite = JournalSite::new(
    JournalLevel::Warning,
    JOURNAL_CHANNEL,
    t3dd_base::joined_text!(
        "the ring of thread {} holds {} records instead of {}: `",
        crate::settings::names::JOURNAL_RINGS_MAX_BYTES,
        "` ({} bytes) is reached"
    ),
    file!(),
    line!(),
);

/// What a thread that writes keeps in its local storage: its ring, and the rest of it when it was
/// cut down and the budget has room since. Each is a ring in the order of its instants: the
/// drain merges the two as it merges those of two threads. The thread writes into one until it is
/// full, then goes to the other: the first record there says so (`Marks::changing_ring`), so that
/// the drain keeps the order of two records of one instant, one in each ring.
struct ThreadWriter {
    /// The ring it writes into.
    end: WritingEnd,
    /// The other: the rest of a ring cut down, then whichever it left full.
    more: Option<WritingEnd>,
}

/// The writing end of a ring and its entry, marked when the thread ends.
struct WritingEnd {
    ring: SpscRing<RingSlot>,
    entry: &'static RingEntry,
}

impl WritingEnd {
    /// Makes a ring of `records` records, whose bytes are reserved, cut down by `missing`, and
    /// its live entry, for the thread numbered `thread`. `None`, the bytes given back, when no
    /// entry can be had.
    fn of_bytes_reserved(records: u32, missing: u32, thread: u32) -> Option<Self> {
        let capacity = NonZeroUsize::new(usize::try_from(records).unwrap_or(usize::MAX))
            .unwrap_or(NonZeroUsize::MIN);
        let (ring, consumer) = SpscRing::new(capacity);
        let Some((place, entry)) = claim_entry() else {
            RINGS_BYTES.take_out(ring_bytes(records));
            return None;
        };
        // Before the entry is live: the drain that takes the ring in finds the room made.
        service::make_room_for(place);
        entry.goes_live(thread, missing, consumer);
        Some(Self { ring, entry })
    }

    /// Marks the ring as holding the record just written. Says whether the idle loop is to be
    /// woken.
    #[inline]
    fn mark_written(&self) -> bool {
        // A read-modify-write, on a line the thread mostly holds alone: it reads the latest
        // mark, never an old one. Marked already, the ring is the loop's to drain: nothing
        // more. Unmarked, the record makes the ring, as the service left it, non-empty: the one
        // branch that may wake the idle loop.
        self.entry.marks.fetch_or(PENDING, Ordering::Release) & PENDING == 0 && take_idle_wake()
    }
}

impl Drop for WritingEnd {
    /// The marks of the end ask the next drain to give the ring back, even when the thread never
    /// wrote. A ring empty leaves its room in the budget here (`ring_ends`): a ring born meanwhile
    /// is not cut down because another thread is at work on the rings. The idle loop is not woken:
    /// an end says nothing to drain — the records the thread wrote woke the loop already, when
    /// they marked its ring —, and an empty journal wakes nothing at rest. The ring and its bytes
    /// come back at the next drain that finds the ring empty, whatever wakes it, or before, empty,
    /// at the birth of a ring that would exceed the budget with them
    /// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/005-core-t3dd-journal-le-journal-du-moteu.md`
    /// §3.5); a thread of a host stopped earlier, ending late, no longer wakes the host that runs
    /// now.
    fn drop(&mut self) {
        let capacity = self.ring.capacity();
        let untaken = {
            // Held over the marks and the take: once marked, the entry may be given back and serve
            // another thread at once, whose rest this thread must never take. `goes_live` waits
            // for this lock, so the entry serves again only after the take. And the service leaves
            // no rest to an entry marked ended (`RingEntry::complete`).
            let mut place = self.entry.more.locked();
            ring_ends(self.entry, COUNTS, bytes_of_capacity(capacity), || {
                self.ring.free_slots() == capacity
            });
            place.take()
        };
        // The rest of its ring, never taken, ends with it, the lock let go.
        drop(untaken);
    }
}

thread_local! {
    static WRITER: RefCell<Option<ThreadWriter>> = const { RefCell::new(None) };
}

/// The number of the thread of the ring the current thread writes to, `None` before it has one.
/// For the aids of the tests (`test_support`).
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub(crate) fn current_ring_thread() -> Option<u32> {
    WRITER
        .try_with(|slot| {
            slot.try_borrow()
                .ok()
                .and_then(|slot| slot.as_ref().map(|writer| writer.end.entry.thread()))
        })
        .ok()
        .flatten()
}

impl ThreadWriter {
    /// Makes the ring of the current thread, within the budget, and its entry. Off the
    /// frame: at the creation of a worker, or at the first write of another thread. Cold: it
    /// stays out of the body of a write. A ring cut down says so by a first record, dated
    /// `instant`, the instant of the record that made the ring, so that the ring stays in the
    /// order of its instants. Returns the writer, and whether the idle loop is to be woken.
    #[cold]
    fn register(kind: RingKind, instant: Nanos) -> Option<(Self, bool)> {
        let wanted = match kind {
            RingKind::Engine => settings::thread_ring_records(),
            RingKind::Other => settings::other_thread_ring_records(),
        };
        let least = settings::min_ring_records().min(wanted);
        let budget = settings::rings_max_bytes();
        let (records, past_budget) = reserve_new_ring(
            COUNTS,
            wanted,
            least,
            budget,
            service::give_back_ended_rings,
        );
        let thread = NEXT_THREAD
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |next| {
                Some(next.saturating_add(1))
            })
            .unwrap_or(u32::MAX);
        let missing = wanted.saturating_sub(records);
        let mut writer = Self {
            end: WritingEnd::of_bytes_reserved(records, missing, thread)?,
            more: None,
        };
        // A ring cut down says so; a ring past the budget without being cut down, its size
        // already the least, says so too. A new ring holds at least one record: the note is
        // never lost.
        let mut args = EncodedArgs::EMPTY;
        let note = if records < wanted {
            args.writer()
                .write_all(&[&thread, &records, &wanted, &budget]);
            Some(&RING_CUT_DOWN)
        } else if past_budget {
            args.writer().write_all(&[&thread, &records, &budget]);
            Some(&RING_PAST_BUDGET)
        } else {
            None
        };
        let wake = match note {
            Some(site) if site.is_enabled() => writer.push(WriterRecord {
                site,
                instant,
                marks: Marks::of(site.level()),
                args,
            }),
            // Unsaid, its level turned off: the ring asks for a drain all the same, which gives
            // back the rings of ended threads and makes this one whole.
            Some(_) => writer.end.mark_written(),
            None => false,
        };
        Some((writer, wake))
    }

    /// Publishes `record`, or counts it lost when the ring is full. Says whether the idle
    /// loop is to be woken.
    #[inline]
    fn push(&mut self, record: WriterRecord) -> bool {
        match self.end.ring.push(CacheAligned(record)) {
            Ok(()) => self.end.mark_written(),
            Err(record) => self.push_past_full(record),
        }
    }

    /// The ring full: goes to the other, when it was cut down and the service made its rest since,
    /// and publishes `record` there, or counts it lost. Neither makes a ring nor waits. Says
    /// whether the idle loop is to be woken.
    #[cold]
    fn push_past_full(&mut self, mut record: RingSlot) -> bool {
        let entry = self.end.entry;
        if self.more.is_none() && entry.marks.load(Ordering::Relaxed) & MORE != 0 {
            self.more = entry.more.try_locked().and_then(|mut more| more.take());
        }
        if let Some(more) = &mut self.more {
            record.marks = record.marks.changing_ring();
            match more.ring.push(record) {
                Ok(()) => {
                    core::mem::swap(&mut self.end, more);
                    return self.end.mark_written();
                }
                Err(back) => record = back,
            }
        }
        entry.lost[record.site.level().rank()].fetch_add(1, Ordering::Relaxed);
        false
    }
}

/// A count of bytes of rings: the engine's atomic, or the one of the model checker
/// (`ring_budget_model`, `ring_end_model`).
trait RingsBytes {
    /// The bytes counted now.
    fn now(&self) -> u64;
    /// Counts `bytes` more.
    fn add(&self, bytes: u64);
    /// Counts `bytes` less, in Release: who reads the room left (`update`) reads what this thread
    /// counted before.
    fn take_out(&self, bytes: u64);
    /// Replaces the bytes used by what `next` makes of them, in one atomic step; leaves them when
    /// it gives nothing. Returns the bytes used before, `Err` when they were left. `next` is given
    /// bytes read in Acquire, after `take_out`.
    fn update(&self, next: impl FnMut(u64) -> Option<u64>) -> Result<u64, u64>;
}

impl RingsBytes for AtomicU64 {
    fn now(&self) -> u64 {
        self.load(Ordering::Relaxed)
    }

    fn add(&self, bytes: u64) {
        self.fetch_add(bytes, Ordering::Relaxed);
    }

    fn take_out(&self, bytes: u64) {
        self.fetch_sub(bytes, Ordering::Release);
    }

    fn update(&self, next: impl FnMut(u64) -> Option<u64>) -> Result<u64, u64> {
        self.try_update(Ordering::Relaxed, Ordering::Acquire, next)
    }
}

/// The bytes a new ring finds taken when `used` count against `budget`: those, and the bytes of
/// the empty rings of ended threads past a whole budget of them. While one thread is at work on
/// the rings, none is given back: without this bound, threads born and ended meanwhile would hold
/// memory without end. So the rings together never hold more than twice the budget, but for rings
/// of the least size and for one ring per other thread being registered at the same instant.
fn taken(used: u64, ended: &impl RingsBytes, budget: u64) -> u64 {
    used.saturating_add(ended.now().saturating_sub(budget))
}

/// Reserves in `bytes` the ring of a thread being registered, cut down to what remains of `budget`,
/// never under `least`. The room is read by the reservation itself, in one atomic step on one
/// count: the empty rings of ended threads, in `ended`, left it at the end of their threads, so
/// whether the ring is whole does not depend on a thread that gives them back, up to a whole budget
/// of them (`taken`). Past it, `give_back` gives them back first, when no other thread is at work
/// on them. Then, when those rings and this one together pass the budget, `give_back` gives them
/// back, before this one is made: without waiting, so while another thread is at work on them they
/// may stay a little longer past the budget. Returns the records of the ring, and whether the rings
/// of the threads that live pass the budget with it.
fn reserve_new_ring<B: RingsBytes>(
    (bytes, ended): (&B, &B),
    wanted: u32,
    least: u32,
    budget: u64,
    mut give_back: impl FnMut(),
) -> (u32, bool) {
    // Past a whole budget, the rings that wait would cut this one down: given back first, when no
    // other thread is at work on them.
    if ended.now() > budget {
        give_back();
    }
    let (records, used) = reserve_ring((bytes, ended), wanted, least, budget);
    // Relaxed: a count read too old leaves the rings to the next birth or the next drain.
    let waiting = ended.now();
    if waiting != 0 && used.saturating_add(waiting) > budget {
        give_back();
    }
    (records, used > budget)
}

/// Reserves the bytes of a ring of `records` records when the whole of it fits in `budget`. Says
/// whether it did.
fn reserve_whole<B: RingsBytes>((bytes, ended): (&B, &B), records: u32, budget: u64) -> bool {
    let ring = ring_bytes(records);
    bytes
        .update(|used| {
            let fits = taken(used, ended, budget).saturating_add(ring) <= budget;
            fits.then(|| used.saturating_add(ring))
        })
        .is_ok()
}

/// Reserves the bytes of a ring of `wanted` records, cut down to what remains of `budget`,
/// never under `least`. Returns the records of the ring, and the bytes used with it.
fn reserve_ring<B: RingsBytes>(
    (bytes, ended): (&B, &B),
    wanted: u32,
    least: u32,
    budget: u64,
) -> (u32, u64) {
    let mut records = least;
    let reserved = bytes.update(|used| {
        let room = budget.saturating_sub(taken(used, ended, budget)) / RECORD_BYTES_WIDE;
        records = t3dd_base::saturated_u32_of(room).clamp(least, wanted);
        Some(used.saturating_add(ring_bytes(records)))
    });
    // The closure always gives a value: `Ok` holds the bytes used before this ring, and `records`
    // what it read them to give.
    let (Ok(used) | Err(used)) = reserved;
    (records, used.saturating_add(ring_bytes(records)))
}

/// Claims a free entry of the list of rings, or appends one, and gives it with its place. A live
/// entry is passed over by a relaxed load: only a free one is tried by an exchange.
fn claim_entry() -> Option<(usize, &'static RingEntry)> {
    let free = RINGS.iter().find(|(_, entry)| {
        entry.state.load(Ordering::Relaxed) == ENTRY_FREE
            && entry
                .state
                .compare_exchange(
                    ENTRY_FREE,
                    ENTRY_CLAIMED,
                    Ordering::Acquire,
                    Ordering::Relaxed,
                )
                .is_ok()
    });
    match free {
        Some((place, entry)) => Some((place, &**entry)),
        None => {
            let place = RINGS.push(CacheAligned(RingEntry::claimed()));
            RINGS.get(place).map(|entry| (place, &**entry))
        }
    }
}

/// Registers the current thread with the journal: makes its ring, of
/// `journal.thread_ring_records` records. The scheduler calls it for each worker and each
/// dedicated thread when it creates it, off the frame. A thread registered already, or that
/// wrote already, keeps its ring.
pub fn register_current_thread() -> Result<(), JournalError> {
    let wake = WRITER
        .try_with(|slot| {
            let mut slot = slot
                .try_borrow_mut()
                .map_err(|_| JournalError::ThreadWithoutRing)?;
            if slot.is_some() {
                return Ok(false);
            }
            let (writer, wake) = ThreadWriter::register(RingKind::Engine, clock().now())
                .ok_or(JournalError::ThreadWithoutRing)?;
            *slot = Some(writer);
            Ok(wake)
        })
        .unwrap_or(Err(JournalError::ThreadWithoutRing))?;
    if wake {
        call_idle_waker();
    }
    Ok(())
}

/// Writes a record of `site`: reads the instant, encodes `values`, and publishes it in the
/// ring of the current thread. Called by `journal!` once the site's gate kept the record.
#[doc(hidden)]
pub fn write_record(site: &'static JournalSite, values: &[&dyn EncodeArg]) {
    let instant = clock().now();
    let mut args = EncodedArgs::EMPTY;
    args.writer().write_all(values);
    publish(WriterRecord {
        site,
        instant,
        marks: Marks::of(site.level()),
        args,
    });
}

/// Writes a record of `site` about the handle `subject` at the step `tick`: both take the
/// first two places of the values, one each, and the marks say they are there. Called by
/// `journal!`, which turns the subject into its handle.
#[doc(hidden)]
pub fn write_record_about(
    site: &'static JournalSite,
    subject: RawHandle,
    tick: TickIndex,
    values: &[&dyn EncodeArg],
) {
    let instant = clock().now();
    let mut args = EncodedArgs::EMPTY;
    {
        let mut writer = args.writer();
        writer.handle(subject);
        writer.tick(tick);
        writer.write_all(values);
    }
    publish(WriterRecord {
        site,
        instant,
        marks: Marks::of(site.level()).with_subject(),
        args,
    });
}

/// Publishes `record` in the ring of the current thread, made at its first write if it has
/// none; wakes the idle loop when the record, or the note of a ring cut down, is the one to
/// do it.
fn publish(record: WriterRecord) {
    let site = record.site;
    let published = WRITER.try_with(|slot| {
        // Borrowed already: the journal itself is using the writer of this thread.
        let mut slot = slot.try_borrow_mut().ok()?;
        let woke_at_registration = if slot.is_none() {
            let (writer, wake) = ThreadWriter::register(RingKind::Other, record.instant)?;
            *slot = Some(writer);
            wake
        } else {
            false
        };
        let writer = slot.as_mut()?;
        Some(writer.push(record) || woke_at_registration)
    });
    match published {
        Ok(Some(wake)) => {
            if wake {
                call_idle_waker();
            }
        }
        Ok(None) | Err(_) => {
            UNATTRIBUTED_LOST[site.level().rank()].fetch_add(1, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod idle_wake_model;

#[cfg(test)]
mod ring_budget_model;

#[cfg(test)]
mod ring_end_model;

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::TEST_WAIT_LIMIT;

    use super::*;
    use crate::test_support::{messages_after, settle};

    /// Fixed (test): how far ahead the instant several records share is: a drain before it takes
    /// none of them.
    const AHEAD: t3dd_base::NanoDuration = t3dd_base::NanoDuration::from_millis(200);

    static NUMBERED: JournalSite =
        JournalSite::new(JournalLevel::Info, "test.two_rings", "{}", file!(), line!());

    /// The two rings of one thread, two records each, hold records of one instant: they come out
    /// in the order the thread wrote them, whichever entry each ring has, when it goes from the
    /// first to the second and when the first has room again.
    #[test]
    fn records_of_one_instant_in_the_two_rings_of_a_thread_keep_their_order() {
        let ring = |thread| {
            RINGS_BYTES.fetch_add(ring_bytes(2), Ordering::Relaxed);
            WritingEnd::of_bytes_reserved(2, 0, thread)
        };
        for rest_first in [true, false] {
            let (one, other) = (ring(u32::MAX), ring(u32::MAX));
            let (Some(one), Some(other)) = (one, other) else {
                panic!("two entries are had");
            };
            let (end, more) = if rest_first {
                (other, one)
            } else {
                (one, other)
            };
            let mut writer = ThreadWriter {
                end,
                more: Some(more),
            };
            let mut write = |number: u32, instant| {
                let mut args = EncodedArgs::EMPTY;
                args.writer().write_all(&[&number]);
                writer.push(WriterRecord {
                    site: &NUMBERED,
                    instant,
                    marks: Marks::of(JournalLevel::Info),
                    args,
                });
            };
            let before = crate::newest_sequence();
            let now = clock().now();
            let shared = now.saturating_add(AHEAD);
            write(0, now);
            write(1, shared);
            write(2, shared);
            // The first is taken: the ring it was in has room again.
            settle();
            write(3, shared);
            let waited = std::time::Instant::now();
            while clock().now() <= shared {
                assert!(waited.elapsed() < TEST_WAIT_LIMIT);
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            settle();
            let (said, _) = messages_after(before, Some("test.two_rings"));
            assert_eq!(said, ["0", "1", "2", "3"], "{rest_first}");
        }
    }

    /// A write past a full ring takes the rest of it while a drain looks for the end of its thread:
    /// that look holds a lock no write tries. Fault seen failing: the look holds the lock of the
    /// rest, the write finds it taken, and its record is lost.
    #[test]
    fn a_write_takes_the_rest_of_its_ring_while_a_drain_looks_for_its_end() {
        static PAST_FULL: JournalSite =
            JournalSite::new(JournalLevel::Info, "test.past_full", "", file!(), line!());
        let ring = || {
            RINGS_BYTES.add(ring_bytes(1));
            WritingEnd::of_bytes_reserved(1, 0, u32::MAX)
        };
        let (Some(end), Some(rest)) = (ring(), ring()) else {
            panic!("two entries are had");
        };
        let entry = end.entry;
        *entry.more.locked() = Some(rest);
        entry.raise(MORE);
        let mut writer = ThreadWriter { end, more: None };
        entry.alone(|| {
            writer.push_past_full(CacheAligned(WriterRecord {
                site: &PAST_FULL,
                instant: clock().now(),
                marks: Marks::of(JournalLevel::Info),
                args: EncodedArgs::EMPTY,
            }))
        });
        assert!(writer.more.is_some(), "the rest of the ring was not taken");
    }

    /// While nothing gives the empty rings of ended threads back, threads that are born and end one
    /// after the other hold at most twice the budget, and one ring of the least size each past it.
    /// Fault seen failing: the bytes that wait never count, and every ring is whole.
    #[test]
    fn rings_that_wait_to_be_given_back_hold_at_most_one_more_budget() {
        const BIRTHS: u64 = 32;
        const WANTED: u32 = 64;
        const LEAST: u32 = 16;
        let budget = 4 * ring_bytes(WANTED);
        let (used, ended) = (AtomicU64::new(0), AtomicU64::new(0));
        let mut whole = 0;
        for _ in 0..BIRTHS {
            let (records, _) = reserve_new_ring((&used, &ended), WANTED, LEAST, budget, || {});
            whole += u64::from(records == WANTED);
            ended.add(ring_bytes(records));
            used.take_out(ring_bytes(records));
        }
        assert_eq!(whole, 8, "the whole rings of two budgets");
        assert_eq!(
            ended.now(),
            2 * budget + (BIRTHS - whole) * ring_bytes(LEAST)
        );
        // Once a birth can give them back, they cut it down no more. Fault seen failing: given back
        // after the reservation only.
        let (records, _) = reserve_new_ring((&used, &ended), WANTED, LEAST, budget, || {
            ended.take_out(ended.now());
        });
        assert_eq!(records, WANTED, "a ring cut down with room");
    }

    /// The end of a thread takes the locks of its entry without an allocation: an entry made live
    /// has made them already, even where the system lock behind each is a box of the heap made at
    /// its first use (a POSIX mutex: macOS, iOS, others).
    #[test]
    fn the_end_of_a_thread_takes_the_lock_of_the_rest_without_an_allocation() {
        let entry = RingEntry::claimed();
        let (_ring, consumer) = SpscRing::new(NonZeroUsize::MIN);
        entry.goes_live(u32::MAX, 0, consumer);
        let allocations = t3dd_base::test_support::allocations_of!(|| {
            drop(entry.more.locked());
            drop(entry.ending.locked());
        });
        assert_eq!(allocations, 0, "the end of a thread allocated");
    }
}
