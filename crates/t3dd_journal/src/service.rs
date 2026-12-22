//! The service of the journal: the drain that moves the records of every ring into the
//! numbered history, merged by instant; the table of sites; the hook of the subject
//! `journal.record`; the file of the journal.
//!
//! The drain is a task of fixed load of the service band, posted by the loop when a ring
//! holds records (`any_ring_pending`), never part of a frame. One drain runs at a time: a
//! second finds the first at work and returns at once, without waiting. The rings a thread
//! being registered gives back (`give_back_ended_rings`) are no drain: a drain waits for the
//! end of that short work, since nothing else would move the records it came for. It is the sole
//! writer of the history and of the table of sites, so a site gets its rank there, at the
//! first record of it that the drain stores: nothing on the writer's path.

use core::cmp::Reverse;
use core::fmt;
use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::collections::BinaryHeap;
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
use std::fs::{File, OpenOptions};
use std::io::{self, BufWriter, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{EncodedArgs, Nanos};
use t3dd_collections::{RingReader, SequencedRing, SpscConsumer};

use crate::channels::JOURNAL_CHANNEL;
use crate::entry::{JournalEntry, JournalGap, highest_lost};
use crate::error::JournalError;
use crate::level::{JournalLevel, LEVEL_COUNT};
use crate::record::{HistoryRecord, Marks, RingSlot, WriterRecord};
use crate::settings;
use crate::site::JournalSite;
use crate::writer::{NO_THREAD, RINGS, clock, take_unattributed_lost, wake_idle_loop};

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

/// The file of the journal, open.
struct JournalFile {
    path: PathBuf,
    out: BufWriter<FileOut>,
}

/// Where the file of the journal writes: a file of the system.
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
type FileOut = File;

/// In the browser (`wasm32-unknown-unknown`), which has no file system, no file opens
/// (`open_to_append`): a file asked for is said to fail, as any file that cannot be opened,
/// and this output is never made. The journal of a page goes to its console through the
/// observer of the records.
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
type FileOut = io::Sink;

/// Opens the file at `path` to append to it, made if missing.
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
fn open_to_append(path: &Path) -> io::Result<FileOut> {
    OpenOptions::new().create(true).append(true).open(path)
}

/// Refuses: the browser has no file system.
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
fn open_to_append(_path: &Path) -> io::Result<FileOut> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

/// What the drain touches, and a thread being registered that gives back the rings of ended
/// threads.
struct ServiceState {
    history: Option<SequencedRing<HistoryRecord>>,
    rings: Vec<Option<Drained>>,
    /// The heads of the rings, oldest on top; kept between drains for its capacity.
    heads: BinaryHeap<Reverse<Head>>,
    file: Option<JournalFile>,
    file_version: u64,
}

/// The turn of the drains: held by the one at work, from before it takes `SERVICE` to its end.
static DRAIN_TURN: Mutex<()> = Mutex::new(());

static SERVICE: Mutex<ServiceState> = Mutex::new(ServiceState {
    history: None,
    rings: Vec::new(),
    heads: BinaryHeap::new(),
    file: None,
    file_version: 0,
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

/// The file asked for (`journal.file`), the version of that request, and the version the
/// drain applied last: while they differ, the loop is asked for a drain.
static FILE_REQUEST: Mutex<Option<PathBuf>> = Mutex::new(None);
static FILE_REQUEST_VERSION: AtomicU64 = AtomicU64::new(0);
static FILE_APPLIED_VERSION: AtomicU64 = AtomicU64::new(0);

/// The site of the record that says the file of the journal cannot be written.
static FILE_FAILED: JournalSite = JournalSite::new(
    JournalLevel::Error,
    JOURNAL_CHANNEL,
    "the file of the journal {} cannot be written: {}",
    file!(),
    line!(),
);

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

/// Asks for the file of the journal (`journal.file`): `None` closes it. The drain opens it at
/// its next pass and appends each record, one per line; a file that cannot be opened or
/// written is said in the journal. The request asks for that drain at once: the loop sees it
/// pending, and is woken if idle, so that a file to close is not held open. In the browser,
/// which has no file system, a file asked for is said to fail.
pub fn set_journal_file(path: Option<&Path>) {
    *FILE_REQUEST.locked() = path.map(Path::to_path_buf);
    FILE_REQUEST_VERSION.fetch_add(1, Ordering::Release);
    wake_idle_loop();
}

/// Whether a drain is worth it: a ring holds records (one relaxed load per ring), or a request
/// for the file waits. The loop asks at each service point, and posts a drain only then.
pub fn any_ring_pending() -> bool {
    file_request_waits() || RINGS.iter().any(|(_, entry)| entry.is_pending())
}

/// Whether a request for the file waits for the next drain.
pub(crate) fn file_request_waits() -> bool {
    FILE_REQUEST_VERSION.load(Ordering::Relaxed) != FILE_APPLIED_VERSION.load(Ordering::Relaxed)
}

/// Moves the records of every ring into the history, merged by instant, and stores a gap for
/// each ring that lost records. A task of the service band, never in a frame; returns at once
/// when another drain is at work, and waits only for the rings a thread being registered gives
/// back. Allocates nothing in steady state: the history is made at
/// the first drain, a site enters its table at its first record, a ring at its first drain,
/// and the rest of a ring cut down once, when the budget has room.
pub fn drain() -> DrainReport {
    let Some((mut state, _turn)) = take_drain_turn(&DRAIN_TURN, &SERVICE) else {
        return DrainReport {
            busy: true,
            ..DrainReport::default()
        };
    };
    state.drain()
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
        self.follow_file_request();
        // Only the records written before this instant move now: one written later by a
        // thread that saw an earlier record of another is never stored before it.
        let cut = clock().now();
        self.adopt_new_rings();
        let Self {
            history,
            rings,
            heads,
            file,
            ..
        } = self;
        let history = history.get_or_insert_with(new_history);
        let mut out = Output { history, file };
        heads.clear();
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
        out.flush_file();
        report
    }

    /// Takes the receiving end of each ring registered since the last drain, and keeps room in
    /// the heap of the heads for one head per ring: a drain where many rings hold records grows
    /// nothing, only a ring new to the drain may.
    fn adopt_new_rings(&mut self) {
        for (at, entry) in RINGS.iter() {
            if self.rings.len() <= at {
                self.rings.resize_with(at + 1, || None);
            }
            if self.rings[at].is_none()
                && entry.is_live()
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
        // Cleared at each drain, the heap holds at most one head per ring.
        self.heads.reserve(self.rings.len());
    }

    /// Opens, changes or closes the file when the request changed.
    fn follow_file_request(&mut self) {
        let version = FILE_REQUEST_VERSION.load(Ordering::Acquire);
        if version == self.file_version {
            return;
        }
        self.file_version = version;
        FILE_APPLIED_VERSION.store(version, Ordering::Relaxed);
        let asked = FILE_REQUEST.locked().clone();
        if self.file.as_ref().map(|file| &file.path) == asked.as_ref() {
            return;
        }
        flush_or_close(&mut self.file);
        self.file = asked.and_then(|path| match open_to_append(&path) {
            Ok(file) => Some(JournalFile {
                path,
                out: BufWriter::new(file),
            }),
            Err(error) => {
                say_file_failed(&path, &error);
                None
            }
        });
    }
}

/// The history, made at the first drain with `journal.history_records` records.
fn new_history() -> SequencedRing<HistoryRecord> {
    let records = usize::try_from(settings::history_records()).unwrap_or(usize::MAX);
    let ring = SequencedRing::new(NonZeroUsize::new(records).unwrap_or(NonZeroUsize::MIN));
    HISTORY.get_or_init(|| ring.reader());
    ring
}

/// Where a drain stores: the history, the observer, the file.
struct Output<'a> {
    history: &'a mut SequencedRing<HistoryRecord>,
    file: &'a mut Option<JournalFile>,
}

impl Output<'_> {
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
        self.write_line(|out| entry.write_line(out));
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
        self.write_line(|out| gap.write_line(out));
        true
    }

    /// Appends a line to the file, if one is open; a failure of the file closes it and is
    /// said. A failure of the formatting alone writes no end of line and keeps the file.
    fn write_line(&mut self, line: impl FnOnce(&mut dyn fmt::Write) -> fmt::Result) {
        let Some(file) = self.file.as_mut() else {
            return;
        };
        let mut adapter = IoLine {
            out: &mut file.out,
            error: None,
        };
        if line(&mut adapter)
            .and_then(|()| fmt::Write::write_str(&mut adapter, "\n"))
            .is_ok()
        {
            return;
        }
        if let Some(error) = adapter.error {
            say_file_failed(&file.path, &error);
            discard(self.file);
        }
    }

    /// Flushes the file at the end of a drain.
    fn flush_file(&mut self) {
        flush_or_close(self.file);
    }
}

/// The observer, while someone subscribes.
fn observed() -> Option<&'static dyn RecordObserver> {
    if SUBSCRIBERS.load(Ordering::Relaxed) == 0 {
        return None;
    }
    OBSERVER.get().map(|observer| &**observer)
}

/// Flushes the file open in `slot`, if any; a failure is said in the journal and closes it.
fn flush_or_close(slot: &mut Option<JournalFile>) {
    if let Some(file) = slot.as_mut()
        && let Err(error) = file.out.flush()
    {
        say_file_failed(&file.path, &error);
        discard(slot);
    }
}

/// Closes the file in `slot`, whose writing failed, and throws away what its buffer still
/// holds: dropped whole, the buffer would try to write it again, to a disk that just failed.
fn discard(slot: &mut Option<JournalFile>) {
    if let Some(file) = slot.take() {
        drop(file.out.into_parts());
    }
}

/// Says in the journal that the file at `path` cannot be written.
fn say_file_failed(path: &Path, error: &io::Error) {
    if FILE_FAILED.is_enabled() {
        let path = path.display().to_string();
        let error = error.to_string();
        crate::writer::write_record(&FILE_FAILED, &[&path, &error]);
    }
}

/// Formatted text into the buffer of the file, keeping the first error of the file.
struct IoLine<'a> {
    out: &'a mut BufWriter<FileOut>,
    error: Option<io::Error>,
}

impl fmt::Write for IoLine<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.out.write_all(text.as_bytes()).map_err(|error| {
            self.error = Some(error);
            fmt::Error
        })
    }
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
