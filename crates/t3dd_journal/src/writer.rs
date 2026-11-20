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
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::task::Waker;

use t3dd_alloc::CacheAligned;
use t3dd_base::{EncodeArg, EncodedArgs, MonotonicClock, TickIndex};
use t3dd_collections::{SpscConsumer, SpscRing};

use crate::channels::JOURNAL_CHANNEL;
use crate::error::JournalError;
use crate::level::{JournalLevel, LEVEL_COUNT};
use crate::record::{Marks, RECORD_BYTES, WriterRecord};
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

/// The states of an entry of the list of rings.
const ENTRY_FREE: u8 = 0;
const ENTRY_CLAIMED: u8 = 1;
const ENTRY_LIVE: u8 = 2;

/// An entry of the list of rings: what the writer, the service and the loop share of one
/// ring. Alone on its cache line: the writer stores into it, never a neighbour's.
pub(crate) struct RingEntry {
    /// Free, claimed by a thread being registered, or live.
    state: AtomicU8,
    /// Set by the writer after each record, cleared by the service before it drains: the one
    /// load per ring of the loop that asks whether a drain is worth it.
    pending: AtomicBool,
    /// The number of the thread.
    thread: AtomicU32,
    /// The records lost because the ring was full, by level, since the last drain.
    lost: [AtomicU64; LEVEL_COUNT],
    /// The receiving end of the ring, from its registration to the drain that takes it.
    handoff: Mutex<Option<SpscConsumer<WriterRecord>>>,
}

impl RingEntry {
    const fn claimed() -> Self {
        Self {
            state: AtomicU8::new(ENTRY_CLAIMED),
            pending: AtomicBool::new(false),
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
    pub(crate) fn take_consumer(&self) -> Option<SpscConsumer<WriterRecord>> {
        self.handoff
            .try_lock()
            .ok()
            .and_then(|mut handoff| handoff.take())
    }

    /// The number of the thread.
    pub(crate) fn thread(&self) -> u32 {
        self.thread.load(Ordering::Relaxed)
    }

    /// Clears the mark of a ring with records, before the service drains it. Acquire: it
    /// reads the last mark a writer set after its record, so that the drain sees the record.
    pub(crate) fn clear_pending(&self) {
        self.pending.swap(false, Ordering::Acquire);
    }

    /// Marks the ring as holding records the drain left for the next one.
    pub(crate) fn mark_pending(&self) {
        self.pending.store(true, Ordering::Release);
    }

    /// Whether the ring holds records: one relaxed load.
    pub(crate) fn is_pending(&self) -> bool {
        self.pending.load(Ordering::Relaxed)
    }

    /// Takes the counts of the records lost since the last call, by level.
    pub(crate) fn take_lost(&self) -> [u64; LEVEL_COUNT] {
        take_counts(&self.lost)
    }

    /// Gives the entry back once its thread ended and its ring is empty: the bytes of the
    /// ring return to the budget, and the place serves a thread registered later.
    pub(crate) fn release(&self, ring_records: usize) {
        self.pending.store(false, Ordering::Relaxed);
        RINGS_BYTES.fetch_sub(ring_bytes(ring_records), Ordering::Relaxed);
        self.state.store(ENTRY_FREE, Ordering::Release);
    }
}

/// The rings of every thread that writes or wrote: append-only, read without a lock; a place
/// given back serves again.
pub(crate) static RINGS: boxcar::Vec<CacheAligned<RingEntry>> = boxcar::Vec::new();

/// The bytes of the rings that exist, against `journal.rings_max_bytes`.
static RINGS_BYTES: AtomicU64 = AtomicU64::new(0);

/// The number of the next thread registered, from 1; zero names no thread.
static NEXT_THREAD: AtomicU32 = AtomicU32::new(1);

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
    counts.each_ref().map(|count| count.swap(0, Ordering::Relaxed))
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
/// an empty ring wakes it, once. The loop asks `any_ring_pending` once more after arming,
/// before it sleeps: a record written while it armed is drained then.
pub fn arm_idle_wake() {
    IDLE_WAKE_ARMED.store(true, Ordering::Release);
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
fn ring_bytes(records: usize) -> u64 {
    u64::try_from(records)
        .unwrap_or(u64::MAX)
        .saturating_mul(RECORD_BYTES_WIDE)
}

/// `RECORD_BYTES`, as the budget counts bytes.
const RECORD_BYTES_WIDE: u64 = RECORD_BYTES as u64;

/// The site of the record that says a ring was cut down.
static RING_CUT_DOWN: JournalSite = JournalSite::new(
    JournalLevel::Warning,
    JOURNAL_CHANNEL,
    "the ring of thread {} holds {} records instead of {}: `journal.rings_max_bytes` ({} bytes) is reached",
    file!(),
    line!(),
);

/// What a thread that writes keeps in its local storage.
struct ThreadWriter {
    ring: SpscRing<WriterRecord>,
    entry: &'static RingEntry,
    thread: u32,
}

thread_local! {
    static WRITER: RefCell<Option<ThreadWriter>> = const { RefCell::new(None) };
}

impl ThreadWriter {
    /// Makes the ring of the current thread, within the budget, and its entry. Off the
    /// frame: at the creation of a worker, or at the first write of another thread. Cold: it
    /// stays out of the body of a write.
    #[cold]
    fn register(kind: RingKind) -> Option<Self> {
        let wanted = match kind {
            RingKind::Engine => settings::thread_ring_records(),
            RingKind::Other => settings::other_thread_ring_records(),
        };
        let least = settings::min_ring_records().min(wanted);
        let budget = settings::rings_max_bytes();
        let records = reserve_ring(wanted, least, budget);
        let capacity = NonZeroUsize::new(usize::try_from(records).unwrap_or(usize::MAX))
            .unwrap_or(NonZeroUsize::MIN);
        let (ring, consumer) = SpscRing::new(capacity);
        let thread = NEXT_THREAD
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |next| {
                Some(next.saturating_add(1))
            })
            .unwrap_or(u32::MAX);
        let Some(entry) = claim_entry() else {
            RINGS_BYTES.fetch_sub(ring_bytes(capacity.get()), Ordering::Relaxed);
            return None;
        };
        entry.thread.store(thread, Ordering::Relaxed);
        *entry.handoff.lock().unwrap_or_else(PoisonError::into_inner) = Some(consumer);
        entry.state.store(ENTRY_LIVE, Ordering::Release);
        let mut writer = Self {
            ring,
            entry,
            thread,
        };
        if records < wanted && RING_CUT_DOWN.is_enabled() {
            let mut args = EncodedArgs::EMPTY;
            args.writer()
                .write_all(&[&thread, &records, &wanted, &budget]);
            let record = WriterRecord {
                site: &RING_CUT_DOWN,
                instant: clock().now(),
                thread,
                marks: Marks::of(RING_CUT_DOWN.level()),
                args,
            };
            // A new ring holds at least one record: this one is never lost.
            writer.push(record);
        }
        Some(writer)
    }

    /// Publishes `record`, or counts it lost when the ring is full. Says whether the idle
    /// loop is to be woken.
    #[inline]
    fn push(&mut self, record: WriterRecord) -> bool {
        match self.ring.push(record) {
            Ok(()) => {
                self.entry.pending.store(true, Ordering::Release);
                // Woken only when the loop is idle, by the record that fills an empty ring,
                // and by one writer only.
                IDLE_WAKE_ARMED.load(Ordering::Relaxed)
                    && self.ring.free_slots() + 1 == self.ring.capacity()
                    && IDLE_WAKE_ARMED.swap(false, Ordering::AcqRel)
            }
            Err(record) => {
                self.entry.lost[record.site.level().index()].fetch_add(1, Ordering::Relaxed);
                false
            }
        }
    }
}

/// Reserves the bytes of a ring of `wanted` records, cut down to what remains of `budget`,
/// never under `least`. Returns the records of the ring.
fn reserve_ring(wanted: u32, least: u32, budget: u64) -> u32 {
    let records_for = |used: u64| {
        let room = budget.saturating_sub(used) / RECORD_BYTES_WIDE;
        u32::try_from(room).unwrap_or(u32::MAX).clamp(least, wanted)
    };
    let reserved = RINGS_BYTES.try_update(Ordering::Relaxed, Ordering::Relaxed, |used| {
        let records = usize::try_from(records_for(used)).unwrap_or(usize::MAX);
        Some(used.saturating_add(ring_bytes(records)))
    });
    // The closure always gives a value: `Ok` holds the bytes used before this ring.
    match reserved {
        Ok(used) | Err(used) => records_for(used),
    }
}

/// Claims a free entry of the list of rings, or appends one.
fn claim_entry() -> Option<&'static RingEntry> {
    let free = RINGS.iter().find(|(_, entry)| {
        entry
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
    WRITER
        .try_with(|slot| {
            let mut slot = slot
                .try_borrow_mut()
                .map_err(|_| JournalError::ThreadWithoutRing)?;
            if slot.is_none() {
                *slot = Some(
                    ThreadWriter::register(RingKind::Engine)
                        .ok_or(JournalError::ThreadWithoutRing)?,
                );
            }
            Ok(())
        })
        .unwrap_or(Err(JournalError::ThreadWithoutRing))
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
        thread: 0,
        marks: Marks::of(site.level()),
        args,
    });
}

/// Writes a record of `site` about `subject` at the step `tick`: both take the first two
/// places of the values, and the marks say they are there. Called by `journal!`.
#[doc(hidden)]
pub fn write_record_about(
    site: &'static JournalSite,
    subject: &dyn EncodeArg,
    tick: TickIndex,
    values: &[&dyn EncodeArg],
) {
    let instant = clock().now();
    let mut args = EncodedArgs::EMPTY;
    args.writer().write_all(&[subject, &tick]);
    let mut marks = Marks::of(site.level());
    // A subject whose encoding wrote no value, or more than one, is dropped, and so is every
    // value after it: the record then says nothing of a subject.
    if !args.view().dropped() {
        marks = marks.with_subject();
    }
    args.writer().write_all(values);
    publish(WriterRecord {
        site,
        instant,
        thread: 0,
        marks,
        args,
    });
}

/// Publishes `record` in the ring of the current thread, made at its first write if it has
/// none; wakes the idle loop when the record is the one to do it.
fn publish(mut record: WriterRecord) {
    let site = record.site;
    let published = WRITER.try_with(|slot| {
        // Borrowed already: the journal itself is using the writer of this thread.
        let mut slot = slot.try_borrow_mut().ok()?;
        if slot.is_none() {
            *slot = ThreadWriter::register(RingKind::Other);
        }
        let writer = slot.as_mut()?;
        record.thread = writer.thread;
        Some(writer.push(record))
    });
    match published {
        Ok(Some(wake)) => {
            if wake && let Some(waker) = IDLE_WAKER.get() {
                waker.wake_by_ref();
            }
        }
        Ok(None) | Err(_) => {
            UNATTRIBUTED_LOST[site.level().index()].fetch_add(1, Ordering::Relaxed);
        }
    }
}
