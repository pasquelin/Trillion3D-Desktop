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
//! by the first drain that finds it empty, and its place serves again.

use core::cell::RefCell;
use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering, fence};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::task::Waker;

use t3dd_alloc::CacheAligned;
use t3dd_base::{EncodeArg, EncodedArgs, MonotonicClock, Nanos, RawHandle, TickIndex};
use t3dd_collections::{SpscConsumer, SpscRing};

use crate::channels::JOURNAL_CHANNEL;
use crate::error::JournalError;
use crate::level::{JournalLevel, LEVEL_COUNT};
use crate::record::{Marks, RECORD_BYTES, RingSlot, WriterRecord};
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

/// The clock of the journal.
pub(crate) fn clock() -> &'static MonotonicClock {
    CLOCK.get_or_init(MonotonicClock::start)
}

/// Fixed (structure): the mark of an entry whose ring holds records to drain, the lowest bit
/// of its marks.
const PENDING: u8 = 1;
/// The mark of an entry whose thread ended, the bit above `PENDING`.
const ENDED: u8 = 1 << 1;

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
    /// the end of the thread, after its ring is let go, cleared only when the entry is given
    /// back. Every change is a read-modify-write, so that each publishes after the last.
    marks: AtomicU8,
    /// The number of the thread.
    thread: AtomicU32,
    /// The records lost because the ring was full, by level, since the last drain.
    lost: [AtomicU64; LEVEL_COUNT],
    /// The receiving end of the ring, from its registration to the drain that takes it.
    handoff: Mutex<Option<SpscConsumer<RingSlot>>>,
}

impl RingEntry {
    const fn claimed() -> Self {
        Self {
            state: AtomicU8::new(ENTRY_CLAIMED),
            marks: AtomicU8::new(0),
            thread: AtomicU32::new(0),
            lost: [const { AtomicU64::new(0) }; LEVEL_COUNT],
            handoff: Mutex::new(None),
        }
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

    /// Takes the counts of the records lost since the last call, by level.
    pub(crate) fn take_lost(&self) -> [u64; LEVEL_COUNT] {
        take_counts(&self.lost)
    }

    /// Gives the entry back once its thread ended and its ring is empty: the bytes of the
    /// ring return to the budget, and the place serves a thread registered later.
    pub(crate) fn release(&self, ring_records: u32) {
        self.marks.store(0, Ordering::Relaxed);
        RINGS_BYTES.fetch_sub(ring_bytes(ring_records), Ordering::Relaxed);
        self.state.store(ENTRY_FREE, Ordering::Release);
    }
}

/// The rings of every thread that writes or wrote: append-only, read without a lock; a place
/// given back serves again.
pub(crate) static RINGS: boxcar::Vec<CacheAligned<RingEntry>> = boxcar::Vec::new();

/// The bytes of the rings that exist, against `journal.rings_max_bytes`.
static RINGS_BYTES: AtomicU64 = AtomicU64::new(0);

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

/// "Wake armed": set by the loop when it goes idle, cleared when it starts a batch again or
/// by the one writer that wakes it. Read by every record kept; written only at those
/// moments, alone on its line.
static IDLE_WAKE_ARMED: CacheAligned<AtomicBool> = CacheAligned(AtomicBool::new(false));

/// The waker of the idle loop, given once by the facade.
static IDLE_WAKER: OnceLock<Waker> = OnceLock::new();

/// Gives the journal the waker of the idle loop, made by the facade from the loop's wake
/// handle. Once, at start.
pub fn set_idle_waker(waker: Waker) -> Result<(), JournalError> {
    IDLE_WAKER
        .set(waker)
        .map_err(|_| JournalError::IdleWakerAlreadySet)
}

/// Arms the wake: the loop goes idle, no batch is in flight. The first record written into
/// an empty ring wakes it, once. Arming ends with a full barrier, and the loop then asks
/// `any_ring_pending` once more before it sleeps: a record written while it armed either
/// wakes it or is seen by that question, never neither.
pub fn arm_idle_wake() {
    IDLE_WAKE_ARMED.store(true, Ordering::Release);
    fence(Ordering::SeqCst);
}

/// Wakes the idle loop if it is armed, once: the one writer, request or ending thread that
/// takes the armed mark calls the waker.
pub(crate) fn wake_idle_loop() {
    if take_idle_wake() {
        call_idle_waker();
    }
}

/// Takes the armed mark, if it is set: says whether this caller is the one to wake the loop.
/// The caller has just written what the loop is to see (a mark, a request); the full barrier
/// keeps that write before the read of "wake armed", as the loop keeps its arming before its
/// read of the marks. Then a relaxed load, so that the exchange is tried only while the loop
/// is idle.
#[inline]
fn take_idle_wake() -> bool {
    fence(Ordering::SeqCst);
    IDLE_WAKE_ARMED.load(Ordering::Relaxed) && IDLE_WAKE_ARMED.swap(false, Ordering::AcqRel)
}

/// Calls the waker of the idle loop, if the facade gave one.
fn call_idle_waker() {
    if let Some(waker) = IDLE_WAKER.get() {
        waker.wake_by_ref();
    }
}

/// Disarms the wake: the loop starts a batch again, and drains at its service points.
pub fn disarm_idle_wake() {
    IDLE_WAKE_ARMED.store(false, Ordering::Release);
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

/// `RECORD_BYTES`, as the budget counts bytes.
const RECORD_BYTES_WIDE: u64 = RECORD_BYTES as u64;

/// The site of the record that says a ring, at its least already, takes the rings past their
/// budget.
static RING_PAST_BUDGET: JournalSite = JournalSite::new(
    JournalLevel::Warning,
    JOURNAL_CHANNEL,
    "the ring of thread {} holds {} records, the least, past `journal.rings_max_bytes` ({} bytes)",
    file!(),
    line!(),
);

/// The site of the record that says a ring was cut down.
static RING_CUT_DOWN: JournalSite = JournalSite::new(
    JournalLevel::Warning,
    JOURNAL_CHANNEL,
    "the ring of thread {} holds {} records instead of {}: `journal.rings_max_bytes` ({} bytes) is reached",
    file!(),
    line!(),
);

/// What a thread that writes keeps in its local storage. Its fields drop in their order:
/// the ring first, then the marks of the entry, which ask the next drain to give the ring
/// back, even when the thread never wrote.
struct ThreadWriter {
    ring: SpscRing<RingSlot>,
    entry: EndOfThread,
}

/// The entry of a thread's ring, marked when the thread ends.
struct EndOfThread(&'static RingEntry);

impl Drop for EndOfThread {
    /// After the ring is let go: both marks in one write, so that no drain sees one without
    /// the other; then the idle loop is woken, so that the ring and its bytes come back even
    /// while nothing else runs.
    fn drop(&mut self) {
        self.0.marks.fetch_or(PENDING | ENDED, Ordering::Release);
        wake_idle_loop();
    }
}

thread_local! {
    static WRITER: RefCell<Option<ThreadWriter>> = const { RefCell::new(None) };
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
        let (records, past_budget) = reserve_ring(wanted, least, budget);
        let capacity = NonZeroUsize::new(usize::try_from(records).unwrap_or(usize::MAX))
            .unwrap_or(NonZeroUsize::MIN);
        let (ring, consumer) = SpscRing::new(capacity);
        let thread = NEXT_THREAD
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |next| {
                Some(next.saturating_add(1))
            })
            .unwrap_or(u32::MAX);
        let Some(entry) = claim_entry() else {
            RINGS_BYTES.fetch_sub(ring_bytes(records), Ordering::Relaxed);
            return None;
        };
        entry.thread.store(thread, Ordering::Relaxed);
        *entry.handoff.lock().unwrap_or_else(PoisonError::into_inner) = Some(consumer);
        entry.state.store(ENTRY_LIVE, Ordering::Release);
        let mut writer = Self {
            ring,
            entry: EndOfThread(entry),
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
            _ => false,
        };
        Some((writer, wake))
    }

    /// Publishes `record`, or counts it lost when the ring is full. Says whether the idle
    /// loop is to be woken.
    #[inline]
    fn push(&mut self, record: WriterRecord) -> bool {
        let entry = self.entry.0;
        match self.ring.push(CacheAligned(record)) {
            Ok(()) => {
                // A read-modify-write, on a line the thread mostly holds alone: it reads the
                // latest mark, never an old one. Marked already, the ring is the loop's to
                // drain: nothing more. Unmarked, the record makes the ring, as the service left
                // it, non-empty: the one branch that may wake the idle loop.
                if entry.marks.fetch_or(PENDING, Ordering::Release) & PENDING != 0 {
                    return false;
                }
                take_idle_wake()
            }
            Err(record) => {
                entry.lost[record.site.level().index()].fetch_add(1, Ordering::Relaxed);
                false
            }
        }
    }
}

/// Reserves the bytes of a ring of `wanted` records, cut down to what remains of `budget`,
/// never under `least`. Returns the records of the ring, and whether it takes the rings past
/// the budget.
fn reserve_ring(wanted: u32, least: u32, budget: u64) -> (u32, bool) {
    let records_for = |used: u64| {
        let room = budget.saturating_sub(used) / RECORD_BYTES_WIDE;
        u32::try_from(room).unwrap_or(u32::MAX).clamp(least, wanted)
    };
    let reserved = RINGS_BYTES.try_update(Ordering::Relaxed, Ordering::Relaxed, |used| {
        Some(used.saturating_add(ring_bytes(records_for(used))))
    });
    // The closure always gives a value: `Ok` holds the bytes used before this ring.
    let (Ok(used) | Err(used)) = reserved;
    let records = records_for(used);
    (records, used.saturating_add(ring_bytes(records)) > budget)
}

/// Claims a free entry of the list of rings, or appends one. A live entry is passed over by a
/// relaxed load: only a free one is tried by an exchange.
fn claim_entry() -> Option<&'static RingEntry> {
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
        Some((_, entry)) => Some(entry),
        None => RINGS
            .get(RINGS.push(CacheAligned(RingEntry::claimed())))
            .map(|entry| &**entry),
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
            UNATTRIBUTED_LOST[site.level().index()].fetch_add(1, Ordering::Relaxed);
        }
    }
}
