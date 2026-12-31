//! The service of the journal: the drain that moves the records of every ring into the
//! numbered history, merged by instant; the table of sites; the hook of the subject
//! `journal.record`. The file of the journal follows the history (`crate::file`).
//!
//! The drain is a task of fixed load of the service band, posted by the loop, in play and at
//! rest, when a ring holds records (`any_ring_pending`), never part of a frame. It grows no table
//! of the rings (`make_history`, `make_room_for`). One drain runs at a time: a
//! second finds the first at work and returns at once, without waiting. The rings a thread
//! being registered gives back (`give_back_ended_rings`) are no drain: a drain waits for the
//! end of that short work, since nothing else would move the records it came for. It is the sole
//! writer of the history and of the table of sites, so a site gets its rank there, at the
//! first record of it that the drain stores: nothing on the writer's path.

use core::cmp::Reverse;
use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::collections::BinaryHeap;
use std::sync::{Mutex, MutexGuard, OnceLock};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{EncodedArgs, Nanos};
use t3dd_collections::{RingReader, SequencedRing, SpscConsumer};

use crate::entry::{JournalEntry, JournalGap, highest_lost};
use crate::error::JournalError;
use crate::level::LEVEL_COUNT;
use crate::record::{HistoryRecord, Marks, RingSlot, WriterRecord};
use crate::settings;
use crate::site::JournalSite;
use crate::writer::{NO_THREAD, RINGS, clock, take_unattributed_lost};

/// What sees each record the drain stores, for the subject `journal.record`: given once by
/// the facade, called by the drain only, and only while someone subscribes.
pub trait RecordObserver: Send + Sync {
    /// A record, numbered and stored.
    fn record(&self, entry: &JournalEntry<'_>);
    /// A gap, numbered and stored: records a ring lost.
    fn gap(&self, gap: &JournalGap);
}

/// What a drain did.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DrainReport {
    /// Another drain was at work: this one did nothing.
    pub busy: bool,
    /// Records moved into the history.
    pub records: u64,
    /// Gaps stored, one per ring that lost records.
    pub gaps: u64,
    /// Rings given back, their thread ended.
    pub rings_released: u32,
}

/// The ring of a thread, as the drain holds it.
struct Drained {
    consumer: SpscConsumer<RingSlot>,
    thread: u32,
    /// The drain read the end of the thread, with the clearing of its mark or once it took what
    /// the ring held: no record and no loss can come any more.
    ended: bool,
    /// This drain took records out of the ring.
    emptied: bool,
    /// The records the ring was cut down by and that no drain gave it yet, 0 for a whole ring.
    missing: u32,
}

/// The next record of a ring, for the merge: ordered by instant, then, of the two rings of one
/// thread, the one it left first, then by ring.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Head {
    instant: Nanos,
    /// Its thread went to this ring to write it: the other holds what it wrote before.
    changes_ring: bool,
    ring: usize,
}

impl Head {
    fn of(record: &WriterRecord, ring: usize) -> Self {
        Self {
            instant: record.instant,
            changes_ring: record.marks.changes_ring(),
            ring,
        }
    }

    /// Whether its record is to be stored before that of `next`, the ring that runs: the order
    /// of the heads but for the rings, so that a tie between two threads changes no ring.
    fn is_before(&self, next: &Self) -> bool {
        (self.instant, self.changes_ring) < (next.instant, next.changes_ring)
    }
}

/// What the drain touches, and a thread being registered that gives back the rings of ended
/// threads.
struct ServiceState {
    history: Option<SequencedRing<HistoryRecord>>,
    rings: Vec<Option<Drained>>,
    /// The heads of the rings, oldest on top; kept between drains for its capacity.
    heads: BinaryHeap<Reverse<Head>>,
}

/// Room for the tables of the drain, by place of ring, made by a thread being registered: the drain
/// moves its tables there, so that it grows none itself, in the middle of the images.
struct Room {
    rings: Vec<Option<Drained>>,
    heads: BinaryHeap<Reverse<Head>>,
}

/// The room that waits for the next drain, held only for the time of an exchange.
static ROOM: Mutex<Option<Room>> = Mutex::new(None);

/// The places of rings a room was made for, whether or not a drain took it yet.
static PLACES_WITH_ROOM: AtomicUsize = AtomicUsize::new(0);

/// Makes sure the tables of the drain have room for a ring at `place`, on the thread being
/// registered, off the frame, before its ring is live: the drain that takes the ring in finds the
/// room made. Doubled each time, so that a birth in two, in four, then in more, makes one.
pub(crate) fn make_room_for(place: usize) {
    // Acquire: with the room a thread left before for this place too, which the drain that sees
    // this ring live then sees.
    if place < PLACES_WITH_ROOM.load(Ordering::Acquire) {
        return;
    }
    let least = place.saturating_add(1);
    let places = least.checked_next_power_of_two().unwrap_or(least);
    // Made before the lock is taken: a drain never waits for an allocation.
    let made = Room {
        rings: Vec::with_capacity(places),
        heads: BinaryHeap::with_capacity(places),
    };
    let unused = {
        let mut room = ROOM.locked();
        let unused = match room.as_ref() {
            Some(waiting) if waiting.rings.capacity() >= places => Some(made),
            _ => room.replace(made),
        };
        // Release, under the lock: whoever reads these places finds the room left.
        PLACES_WITH_ROOM.fetch_max(places, Ordering::Release);
        unused
    };
    // Given back once the lock is let go.
    drop(unused);
}

/// The turn of the drains: held by the one at work, from before it takes `SERVICE` to its end.
static DRAIN_TURN: Mutex<()> = Mutex::new(());

/// Whether a drain has the turn, for a loop that asks without a lock (`drain_at_work`).
static DRAIN_AT_WORK: AtomicBool = AtomicBool::new(false);

/// The drain at work said so, from its turn taken to its end, a panic of the observer included.
struct AtWork;

impl AtWork {
    fn said() -> Self {
        DRAIN_AT_WORK.store(true, Ordering::Relaxed);
        Self
    }
}

impl Drop for AtWork {
    fn drop(&mut self) {
        DRAIN_AT_WORK.store(false, Ordering::Relaxed);
    }
}

static SERVICE: Mutex<ServiceState> = Mutex::new(ServiceState {
    history: None,
    rings: Vec::new(),
    heads: BinaryHeap::new(),
});

/// The reading end of the history, for any thread.
static HISTORY: OnceLock<RingReader<HistoryRecord>> = OnceLock::new();

/// The table of sites, by rank: append-only, read without a lock.
static SITES: boxcar::Vec<&'static JournalSite> = boxcar::Vec::new();

/// The channels of the sites the service met, by rank: append-only, read without a lock. A
/// reader that filters by channel finds its rank here once, then compares ranks.
static CHANNEL_NAMES: boxcar::Vec<&'static str> = boxcar::Vec::new();

/// The observer of the records, and the subscribers of `journal.record`.
static OBSERVER: OnceLock<Box<dyn RecordObserver>> = OnceLock::new();
static SUBSCRIBERS: AtomicU32 = AtomicU32::new(0);

/// The reading end of the history, once the first drain made it.
pub(crate) fn history() -> Option<&'static RingReader<HistoryRecord>> {
    HISTORY.get()
}

/// The site of rank `rank`, if the table holds it.
pub(crate) fn site_of(rank: u32) -> Option<&'static JournalSite> {
    let index = usize::try_from(rank.checked_sub(1)?).ok()?;
    SITES.get(index).copied()
}

/// How many channels the service met: a channel met later has a greater rank.
pub(crate) fn channels_met() -> u32 {
    t3dd_base::saturated_u32(CHANNEL_NAMES.count())
}

/// The rank of the channel `name` among those the service met; `None` when no record of it
/// was ever stored. A short walk, once per read.
pub(crate) fn channel_rank_of(name: &str) -> Option<u32> {
    CHANNEL_NAMES
        .iter()
        .find(|(_, known)| **known == name)
        .and_then(|(index, _)| u32::try_from(index + 1).ok())
}

/// Gives the journal the observer of its records, for the subject `journal.record`. Once, by
/// the facade.
pub fn set_record_observer(observer: Box<dyn RecordObserver>) -> Result<(), JournalError> {
    OBSERVER
        .set(observer)
        .map_err(|_| JournalError::ObserverAlreadySet)
}

/// Says how many subscribe to `journal.record`: the drain calls the observer only while
/// there is one. Read by the drain, never by a writer.
pub fn set_record_subscribers(count: u32) {
    SUBSCRIBERS.store(count, Ordering::Relaxed);
}

/// Whether a drain is worth it: a ring holds records (one relaxed load per ring), or a request
/// for the file waits. The loop asks at the end of each cycle that plays, and as it goes to rest.
pub fn any_ring_pending() -> bool {
    crate::file::file_request_waits() || RINGS.iter().any(|(_, entry)| entry.is_pending())
}

/// Moves the records of every ring into the history, merged by instant, and stores a gap for
/// each ring that lost records. A task of the service band, never in a frame; returns at once
/// when another drain is at work, and waits only for the rings a thread being registered gives
/// back. Allocates nothing in steady state: the history is made at the first drain
/// (`make_history`), the room of a ring in the tables by its thread as it is registered
/// (`make_room_for`), and the rest of a ring cut down once, when the budget has room. A site
/// enters its table at its first record: that table has room for the first ones with the
/// history, then doubles.
pub fn drain() -> DrainReport {
    let Some((mut state, _turn)) = take_drain_turn(&DRAIN_TURN, &SERVICE) else {
        return DrainReport {
            busy: true,
            ..DrainReport::default()
        };
    };
    // Dropped before the turn is given back: it never hides the drain that takes it next.
    let _at_work = AtWork::said();
    state.drain()
}

/// Whether a drain is at work: one asked for now would find it and do nothing. One relaxed load,
/// a hint: the drain may end or start as it is read, so whoever reads it looks again later.
pub fn drain_at_work() -> bool {
    DRAIN_AT_WORK.load(Ordering::Relaxed)
}

/// Makes the history and the first room of the table of sites, by a first drain, unless a drain made
/// them: a loop calls it as it is made, before it plays, so that no drain makes them in the middle
/// of its images. The size of the history (`journal.history_records`) is read here: called once the
/// settings are applied. With another drain at work, that drain makes them. Off the frame.
pub fn make_history() {
    if HISTORY.get().is_none() {
        let _first = drain();
    }
}

/// Takes the turn of the drains, then the state they work on; `None` while another drain has
/// the turn. The turn taken, only a thread that gives back rings may hold the state, for a
/// short work that waits for nothing: waited for, never taken for a drain that would look at
/// the marks of the rings again at its end.
fn take_drain_turn<'a, S>(
    turn: &'a Mutex<()>,
    state: &'a Mutex<S>,
) -> Option<(MutexGuard<'a, S>, MutexGuard<'a, ()>)> {
    let turn = turn.try_locked()?;
    Some((state.locked(), turn))
}

/// Gives back the rings of ended threads that are empty, their losses said: a thread being
/// registered asks it when they would pass the budget of the rings with its own. Moves no record,
/// so calls no observer and writes no file; never waits: with a drain at work, that drain or the
/// next gives them back. The size of the new ring does not depend on it, up to a whole budget of
/// them: their bytes left the budget at the end of their threads.
pub(crate) fn give_back_ended_rings() {
    if let Some(mut state) = SERVICE.try_locked() {
        state.give_back_ended_rings();
    }
}

impl ServiceState {
    fn give_back_ended_rings(&mut self) {
        self.adopt_new_rings();
        for (at, slot) in self.rings.iter_mut().enumerate() {
            // The end is read first: an ended thread writes no more, so a ring seen empty after
            // it stays empty.
            if let (Some(ring), Some(entry)) = (slot.as_ref(), RINGS.get(at))
                && entry.ended_without_loss()
                && ring.consumer.is_empty()
            {
                entry.release(ring.consumer.capacity());
                *slot = None;
            }
        }
    }

    fn drain(&mut self) -> DrainReport {
        let mut report = DrainReport::default();
        // Only the records written before this instant move now: one written later by a
        // thread that saw an earlier record of another is never stored before it.
        let cut = clock().now();
        self.adopt_new_rings();
        let Self {
            history,
            rings,
            heads,
        } = self;
        let history = history.get_or_insert_with(new_history);
        let mut out = Output::of(history);
        for (at, ring) in rings.iter_mut().enumerate() {
            let Some(ring) = ring else { continue };
            // The end is read with the clearing of the mark, and kept; read again after the merge
            // for a ring this drain took from.
            if let Some(entry) = RINGS.get(at) {
                ring.ended |= entry.take_pending();
            }
            ring.emptied = false;
            if let Some(next) = ring.consumer.peek()
                && next.instant < cut
            {
                ring.emptied = true;
                heads.push(Reverse(Head::of(next, at)));
            }
        }
        // The merge: the ring of the oldest head gives its records in a run, up to the oldest
        // head of the others. A ring is in order already: a run costs one look at the top of
        // the heap per record, and the heap is reordered only when another ring takes over.
        while let Some(Reverse(head)) = heads.pop() {
            let Some(ring) = rings.get_mut(head.ring).and_then(Option::as_mut) else {
                continue;
            };
            while let Some(record) = ring.consumer.pop() {
                out.store(&record, ring.thread);
                report.records += 1;
                let Some(next) = ring.consumer.peek() else {
                    break;
                };
                if next.instant >= cut {
                    break;
                }
                let next = Head::of(next, head.ring);
                if heads
                    .peek()
                    .is_some_and(|Reverse(other)| other.is_before(&next))
                {
                    heads.push(Reverse(next));
                    break;
                }
            }
        }
        // Losses, records left for the next drain, rings whose thread ended.
        for (at, slot) in rings.iter_mut().enumerate() {
            let (Some(ring), Some(entry)) = (slot.as_mut(), RINGS.get(at)) else {
                continue;
            };
            let lost = out.store_gap(ring.thread, entry.take_lost(), cut);
            if lost {
                report.gaps += 1;
            }
            // A thread that ended while this drain took what its ring held did not find it empty:
            // looked for again, or the ring, empty, would hold its bytes until another drain.
            if !ring.ended && (ring.emptied || lost) {
                ring.ended = entry.ended_as_it_was_drained();
            }
            // The end was read before: no record and no loss can come since, so a ring seen
            // empty now stays empty, and is given back with every loss said.
            if !ring.consumer.is_empty() {
                entry.mark_pending();
            } else if ring.ended {
                entry.release(ring.consumer.capacity());
                *slot = None;
                report.rings_released += 1;
            }
        }
        // The bytes of the rings given back make whole the rings cut down at the birth of their
        // threads, each when all that it misses fits in the budget.
        for (at, slot) in rings.iter_mut().enumerate() {
            if let (Some(ring), Some(entry)) = (slot.as_mut(), RINGS.get(at))
                && ring.missing != 0
                && !ring.ended
                && entry.complete(ring.missing)
            {
                ring.missing = 0;
            }
        }
        if out.store_gap(NO_THREAD, take_unattributed_lost(), cut) {
            report.gaps += 1;
        }
        // Off the file when a thread serves it: it is woken.
        crate::file::follow_drain(out.unwritten > 0);
        report
    }

    /// Takes the receiving end of each ring registered since the last drain, in the room its
    /// thread made for it, and keeps room in the heap of the heads for one head per ring: no drain
    /// grows a table.
    fn adopt_new_rings(&mut self) {
        for (at, entry) in RINGS.iter() {
            // Looked at first: only the thread of a live ring made room for it.
            if !entry.is_live() {
                continue;
            }
            if self.rings.len() <= at {
                self.take_room(at);
                self.rings.resize_with(at + 1, || None);
            }
            if self.rings[at].is_none()
                && let Some(consumer) = entry.take_consumer()
            {
                self.rings[at] = Some(Drained {
                    consumer,
                    thread: entry.thread(),
                    ended: false,
                    emptied: false,
                    missing: entry.missing(),
                });
            }
        }
        // Cleared at each drain, the heap holds at most one head per ring. It has the room of the
        // rings already: nothing is made here.
        self.heads.clear();
        self.heads.reserve(self.rings.len());
    }

    /// Moves the tables into the room that waits, when theirs has no place `at`.
    fn take_room(&mut self, at: usize) {
        if at < self.rings.capacity() {
            return;
        }
        let Some(mut room) = ROOM.locked().take() else {
            return;
        };
        room.rings.append(&mut self.rings);
        self.rings = room.rings;
        self.heads = room.heads;
    }
}

/// The history, made at the first drain with `journal.history_records` records.
fn new_history() -> SequencedRing<HistoryRecord> {
    let records = usize::try_from(settings::history_records()).unwrap_or(usize::MAX);
    let ring = SequencedRing::new(NonZeroUsize::new(records).unwrap_or(NonZeroUsize::MIN));
    HISTORY.get_or_init(|| ring.reader());
    // The first records of sites and channels, written in play, find their places made.
    SITES.reserve(1);
    CHANNEL_NAMES.reserve(1);
    ring
}

/// Fixed (structure): the part of the history a drain stores before the file follows it on the way:
/// a half, so that the file misses none.
const FILE_FOLLOWS_AT: usize = 2;

/// Where a drain stores: the history, which the file follows, and the observer.
struct Output<'a> {
    history: &'a mut SequencedRing<HistoryRecord>,
    /// The records and the gaps stored since the file was asked to follow.
    unwritten: usize,
}

impl<'a> Output<'a> {
    fn of(history: &'a mut SequencedRing<HistoryRecord>) -> Self {
        Self {
            history,
            unwritten: 0,
        }
    }

    /// One more record or gap stored: a drain that stores more than the history keeps has the file
    /// follow on the way, each half of it, so that the file misses none.
    fn stored(&mut self) {
        self.unwritten += 1;
        if self.unwritten > self.history.capacity() / FILE_FOLLOWS_AT {
            crate::file::follow_drain(true);
            self.unwritten = 0;
        }
    }

    /// Stores a record of the ring of `thread`: its site takes its rank first, if it has none.
    fn store(&mut self, record: &WriterRecord, thread: u32) {
        let rank = match record.site.rank() {
            0 => {
                // The site enters its table before its record enters the history: a reader
                // that finds the record finds the site, and the rank of its channel.
                let channel = record.site.channel();
                let channel_rank = match channel_rank_of(channel) {
                    Some(rank) => rank,
                    None => t3dd_base::saturated_u32(CHANNEL_NAMES.push(channel) + 1),
                };
                let rank = t3dd_base::saturated_u32(SITES.push(record.site) + 1);
                record.site.set_ranks(rank, channel_rank);
                rank
            }
            rank => rank,
        };
        let stored = HistoryRecord {
            instant: record.instant,
            rank,
            thread,
            marks: record.marks.for_the_history(),
            args: record.args,
        };
        let sequence = self.history.push(stored);
        let entry = JournalEntry::new(sequence, &stored, Some(record.site));
        if let Some(observer) = observed() {
            observer.record(&entry);
        }
        self.stored();
    }

    /// Stores a gap when `thread` lost records: the records of each level it lost, dated
    /// `instant`, the cut of the drain, so that it never follows a record written later. Says
    /// whether it lost any.
    fn store_gap(&mut self, thread: u32, lost: [u64; LEVEL_COUNT], instant: Nanos) -> bool {
        let Some(highest) = highest_lost(&lost) else {
            return false;
        };
        let mut args = EncodedArgs::EMPTY;
        {
            let mut writer = args.writer();
            for count in lost {
                writer.unsigned(count);
            }
        }
        let stored = HistoryRecord {
            instant,
            rank: 0,
            thread,
            marks: Marks::of(highest).as_gap(),
            args,
        };
        let sequence = self.history.push(stored);
        let gap = JournalGap::new(sequence, &stored);
        if let Some(observer) = observed() {
            observer.gap(&gap);
        }
        self.stored();
        true
    }
}

/// The observer, while someone subscribes.
fn observed() -> Option<&'static dyn RecordObserver> {
    if SUBSCRIBERS.load(Ordering::Relaxed) == 0 {
        return None;
    }
    OBSERVER.get().map(|observer| &**observer)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::mpsc::{RecvTimeoutError, channel};
    use std::time::Duration;

    use t3dd_base::sync::MutexThroughPoison as _;
    use t3dd_base::test_support::TEST_WAIT_LIMIT;

    use super::take_drain_turn;

    /// Fixed (test): the time a drain that does not wait has to show it.
    const SHOWN_WITHIN: Duration = Duration::from_millis(50);

    /// A drain that finds the state held by a thread that gives back rings waits for it and
    /// works; said busy, the loop would rest without looking at the marks, and the records
    /// written before would wait for another wake. Before another drain, it returns at once.
    #[test]
    fn a_drain_waits_for_rings_given_back_and_is_busy_before_a_drain_only() {
        let (turn, state) = (Mutex::new(()), Mutex::new(0_u32));
        let (said, heard) = channel();
        std::thread::scope(|scope| {
            let giving_back = state.locked();
            scope.spawn(|| said.send(take_drain_turn(&turn, &state).is_some()));
            let early = heard.recv_timeout(SHOWN_WITHIN);
            drop(giving_back);
            assert_eq!(early, Err(RecvTimeoutError::Timeout));
            assert_eq!(heard.recv_timeout(TEST_WAIT_LIMIT), Ok(true));
        });
        let at_work = take_drain_turn(&turn, &state);
        assert!(at_work.is_some());
        assert!(take_drain_turn(&turn, &state).is_none());
    }
}
