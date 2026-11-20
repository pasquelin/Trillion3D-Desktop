//! Reading the history: from any thread, after a number, without a lock shared with the
//! frame; formatting happens here, on the reader's side (`journal.read`, `journal.clear`).

use core::ops::ControlFlow;
use core::sync::atomic::{AtomicU64, Ordering};

use t3dd_base::{RawHandle, TickIndex};

use crate::entry::{JournalEntry, JournalGap};
use crate::level::JournalLevel;
use crate::record::HistoryRecord;
use crate::service::{channel_rank_of, history, site_of};
use crate::site::JournalSite;

/// What a reader of the history keeps (`journal.read`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct JournalFilter<'a> {
    /// The least level kept. A gap is kept when it lost a record of this level or above.
    pub level: JournalLevel,
    /// The one channel kept, if any. Gaps are kept whatever their channel.
    pub channel: Option<&'a str>,
    /// The one subject kept, if any: a handle, or a step. Gaps are kept whatever their
    /// subject.
    pub subject: Option<SubjectFilter>,
    /// The most records and gaps given.
    pub limit: usize,
}

impl JournalFilter<'static> {
    /// Keeps everything.
    pub const ALL: Self = Self {
        level: JournalLevel::Trace,
        channel: None,
        subject: None,
        limit: usize::MAX,
    };
}

/// The subject a reader keeps: the object a record names, or the step it was written at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SubjectFilter {
    /// The records about this handle.
    Handle(RawHandle),
    /// The records about any subject, written at this step.
    Tick(TickIndex),
}

/// What receives what a read finds, in the order of the history.
pub trait JournalSink {
    /// A record kept by the filter.
    fn record(&mut self, entry: &JournalEntry<'_>);
    /// A gap kept by the filter: records a ring lost.
    fn gap(&mut self, gap: &JournalGap);
}

/// What a read did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ReadReport {
    /// The number to read after next time: the last one looked at.
    pub last: u64,
    /// Records after the number asked that the history overwrote before they were read.
    pub missed: u64,
    /// Records and gaps given to the sink.
    pub delivered: usize,
}

/// Where a read without a number starts: moved by `clear`.
static READ_MARK: AtomicU64 = AtomicU64::new(0);

/// Reads the history after the number `sequence`, oldest first, and gives what `filter`
/// keeps to `out`, up to its limit; `last` then names the last record looked at. From any
/// thread; never waits for the service, allocates nothing. Records the history overwrote
/// before they were read are counted, not given. A limit of zero reads nothing.
pub fn read_after(
    sequence: u64,
    filter: &JournalFilter<'_>,
    out: &mut dyn JournalSink,
) -> ReadReport {
    let mut report = ReadReport {
        last: sequence,
        missed: 0,
        delivered: 0,
    };
    let Some(history) = history() else {
        return report;
    };
    if filter.limit == 0 {
        return report;
    }
    // The channel is looked up once, by its text; each record is then a comparison of ranks.
    // A channel the service never met keeps no record, only gaps.
    let channel = match filter.channel {
        None => WantedChannel::Any,
        Some(name) => channel_rank_of(name).map_or(WantedChannel::Absent, WantedChannel::Rank),
    };
    let mut delivered = 0;
    let read = history.read_after_while(sequence, |number, record| {
        if give(number, &record, filter, channel, out) {
            delivered += 1;
        }
        if delivered >= filter.limit {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    });
    report.last = read.last;
    report.missed = read.missed;
    report.delivered = delivered;
    report
}

/// The channel a read keeps.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum WantedChannel {
    /// Every channel.
    Any,
    /// The channel of this rank.
    Rank(u32),
    /// A channel no record has.
    Absent,
}

/// Gives the record numbered `number` to `out` if `filter` keeps it; says whether it did.
fn give(
    number: u64,
    record: &HistoryRecord,
    filter: &JournalFilter<'_>,
    channel: WantedChannel,
    out: &mut dyn JournalSink,
) -> bool {
    if record.marks.is_gap() {
        let gap = JournalGap::new(number, record);
        let kept = gap
            .highest_level()
            .is_some_and(|level| level >= filter.level);
        if kept {
            out.gap(&gap);
        }
        return kept;
    }
    let entry = JournalEntry::new(number, record, site_of(record.rank));
    let kept = entry.level() >= filter.level
        && match channel {
            WantedChannel::Any => true,
            WantedChannel::Rank(rank) => entry.site().map(JournalSite::channel_rank) == Some(rank),
            WantedChannel::Absent => false,
        }
        && filter.subject.is_none_or(|subject| match subject {
            SubjectFilter::Handle(handle) => entry.subject() == Some(handle),
            SubjectFilter::Tick(tick) => entry.tick() == Some(tick),
        });
    if kept {
        out.record(&entry);
    }
    kept
}

/// The number of the newest record of the history; zero before the first.
pub fn newest_sequence() -> u64 {
    history().map_or(0, |history| history.newest())
}

/// Where a read without a number starts (`journal.read` without `after`).
pub fn read_mark() -> u64 {
    READ_MARK.load(Ordering::Relaxed)
}

/// Moves the mark of reading to the newest record and returns it (`journal.clear`). Nothing
/// is erased: a read after a number still finds what the history holds, and the numbers go
/// on.
pub fn clear() -> u64 {
    let newest = newest_sequence();
    READ_MARK.fetch_max(newest, Ordering::Relaxed).max(newest)
}
