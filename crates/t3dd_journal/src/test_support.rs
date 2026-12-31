//! What the tests of this crate and of the crates that read the journal share, and nothing the
//! crate ships (docs/regles/07-conventions-rust.md, the section on the test aids shared between
//! crates): the drains that settle the history (`drain_until_idle`, `settle`, `settle_within`),
//! and five readings of it: the messages of a channel (`messages_after`), the lines written from
//! an instant (`lines_since`), the instants of a channel (`instants_after`), the records a filter
//! keeps (`count_matching`) and those that hold a text (`count_after`); and whether something
//! written waits for a drain the loop at rest must be woken for (`record_waits_for_a_drain`), and
//! whether the ring of a thread is marked by its end (`ring_thread_of_the_current_thread`,
//! `ring_marked_by_its_end`).

use core::time::Duration;
use std::time::Instant;

use crate::{JournalEntry, JournalFilter, JournalGap, JournalSink, ReadReport, drain, read_after};

/// Fixed (structure): the drains a settling waits for, each one not overlapping another: the
/// second starts after the first has ended, past any record written before the call.
const SETTLING_DRAINS: u32 = 2;

/// Fixed (structure): the pause after each drain of a settling, so that a drain of another
/// thread of the process ends too.
const SETTLING_PAUSE: Duration = Duration::from_millis(1);

/// What a read of the journal keeps: the text of each message, in the order of the history.
#[derive(Default)]
struct Messages(Vec<String>);

impl JournalSink for Messages {
    fn record(&mut self, entry: &JournalEntry<'_>) {
        let mut message = String::new();
        if entry.write_message(&mut message).is_ok() {
            self.0.push(message);
        }
    }

    fn gap(&mut self, _gap: &JournalGap) {}
}

/// What a read of the journal counts: the messages that hold `text`.
struct TextSearch<'a> {
    /// The text a message must hold.
    text: &'a str,
    /// The messages read that hold it.
    found: usize,
}

impl<'a> TextSearch<'a> {
    /// A search of `text`, nothing found yet.
    fn new(text: &'a str) -> Self {
        Self { text, found: 0 }
    }
}

impl JournalSink for TextSearch<'_> {
    fn record(&mut self, entry: &JournalEntry<'_>) {
        let mut message = String::new();
        if entry.write_message(&mut message).is_ok() && message.contains(self.text) {
            self.found += 1;
        }
    }

    fn gap(&mut self, _gap: &JournalGap) {}
}

/// Drains the journal until a drain finds nothing more to take, yielding the core meanwhile: a
/// mark taken after it is past every record this thread wrote before.
pub fn drain_until_idle() {
    let _idle = drain_until_idle_by(None);
}

/// [`drain_until_idle`] until `deadline` at most (none: no bound): whether the journal was idle
/// by then.
fn drain_until_idle_by(deadline: Option<Instant>) -> bool {
    while drain().busy {
        if deadline.is_some_and(|deadline| Instant::now() > deadline) {
            return false;
        }
        std::thread::yield_now();
    }
    true
}

/// Drains the journal until two drains of this thread ended one after the other: every record
/// written before the call is then in the history.
pub fn settle() {
    let _ = settle_within(Duration::MAX);
}

/// Drains the journal as [`settle`] does, for at most `limit`: whether every record written
/// before the call is in the history by then. Waits for drains, never for a time, but the bound.
pub fn settle_within(limit: Duration) -> bool {
    let deadline = Instant::now().checked_add(limit);
    for _ in 0..SETTLING_DRAINS {
        if !drain_until_idle_by(deadline) {
            return false;
        }
        std::thread::sleep(SETTLING_PAUSE);
    }
    true
}

/// The messages of the channel `channel` (of every channel when `None`) numbered past `after`, in
/// the order of the history, and what the read did (its `missed` says the records the history
/// overwrote before they were read). Read as it stands, as [`count_after`].
pub fn messages_after(after: u64, channel: Option<&str>) -> (Vec<String>, ReadReport) {
    let filter = JournalFilter {
        channel,
        ..JournalFilter::ALL
    };
    let mut messages = Messages::default();
    let read = read_after(after, &filter, &mut messages);
    (messages.0, read)
}

/// What a read of the journal keeps when it keeps whole lines: the line of each record written
/// from the instant `since`, in the order of the history.
struct LinesSince(Vec<String>, t3dd_base::Nanos);

impl JournalSink for LinesSince {
    fn record(&mut self, entry: &JournalEntry<'_>) {
        if entry.instant() < self.1 {
            return;
        }
        let mut line = String::new();
        // A line cut by a failed write still says the record was written.
        let _written = entry.write_line(&mut line);
        self.0.push(line);
    }

    fn gap(&mut self, _gap: &JournalGap) {}
}

/// The whole lines of the records of every channel numbered past `after` and written from the
/// instant `since` (on the clock of the journal): what a window that should write nothing wrote.
/// A record written before `since` and drained after is left out. Read as it stands, as
/// [`count_after`].
pub fn lines_since(after: u64, since: t3dd_base::Nanos) -> Vec<String> {
    let mut lines = LinesSince(Vec::new(), since);
    let _read = read_after(after, &JournalFilter::ALL, &mut lines);
    lines.0
}

/// What a read of the journal keeps of each record: its instant.
struct Instants(Vec<t3dd_base::Nanos>);

impl JournalSink for Instants {
    fn record(&mut self, entry: &JournalEntry<'_>) {
        self.0.push(entry.instant());
    }

    fn gap(&mut self, _gap: &JournalGap) {}
}

/// The instants of the records of the channel `channel` (of every channel when `None`) numbered
/// past `after`, in the order of the history. Read as it stands, as [`count_after`].
pub fn instants_after(after: u64, channel: Option<&str>) -> Vec<t3dd_base::Nanos> {
    let filter = JournalFilter {
        channel,
        ..JournalFilter::ALL
    };
    let mut instants = Instants(Vec::new());
    let _read = read_after(after, &filter, &mut instants);
    instants.0
}

/// What a read of the journal counts: every record it gives.
struct Counted(usize);

impl JournalSink for Counted {
    fn record(&mut self, _entry: &JournalEntry<'_>) {
        self.0 += 1;
    }

    fn gap(&mut self, _gap: &JournalGap) {}
}

/// How many records numbered past `after` `filter` keeps, and what the read did. Read as it
/// stands, as [`count_after`].
pub fn count_matching(after: u64, filter: &JournalFilter<'_>) -> (usize, ReadReport) {
    let mut counted = Counted(0);
    let read = read_after(after, filter, &mut counted);
    (counted.0, read)
}

/// The records of the channel `channel` (of every channel when `None`) numbered past `after`
/// that hold `text`, and what the
/// read did (its `missed` says the records the history overwrote before they were read). Read
/// as it stands: a caller that wants every record written before settles first
/// ([`settle_within`]).
pub fn count_after(after: u64, channel: Option<&str>, text: &str) -> (usize, ReadReport) {
    let filter = JournalFilter {
        channel,
        ..JournalFilter::ALL
    };
    let mut search = TextSearch::new(text);
    let read = read_after(after, &filter, &mut search);
    (search.found, read)
}

/// Whether something written waits for a drain the loop at rest must be woken for: a request
/// for the file, or a ring marked by a record of a thread that runs. A ring whose thread ended
/// is not counted, whether it still holds records or not: its end alone wakes nothing, and the ring
/// comes back at the next drain, whatever wakes it
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/005-core-t3dd-journal-le-journal-du-moteu.md`
/// §3.5), so that a loop rests with it. A record marks its ring when written, which either wakes
/// the loop at rest or is seen by the arming of the rest; but a drain that leaves records past its
/// cut marks the ring again without a wake (`mark_pending`, in the drain of `service`). So an ended
/// ring that still holds records is not counted as waiting either: it happens only when a record is
/// written after the drain took the mark (`take_pending`) and its thread ends after. The receiving
/// end of a ring lives in the drain, so this aid cannot tell such a ring from an empty one.
pub fn record_waits_for_a_drain() -> bool {
    crate::file::file_request_waits()
        || crate::writer::RINGS
            .iter()
            .any(|(_, entry)| entry.is_marked_by_a_record())
}

/// The number of the thread of the ring the current thread writes to, `None` before it has one:
/// what [`ring_marked_by_its_end`] looks for.
pub fn ring_thread_of_the_current_thread() -> Option<u32> {
    crate::writer::current_ring_thread()
}

/// Whether the ring of the thread `thread` is marked by the end of that thread and not taken by a
/// drain yet: it comes back at the next drain, whatever wakes it
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/005-core-t3dd-journal-le-journal-du-moteu.md`
/// §3.5). Only that ring is read, so that the end of a thread of another host does not count.
pub fn ring_marked_by_its_end(thread: u32) -> bool {
    crate::writer::RINGS
        .iter()
        .any(|(_, entry)| entry.thread() == thread && entry.is_marked_by_its_end())
}
