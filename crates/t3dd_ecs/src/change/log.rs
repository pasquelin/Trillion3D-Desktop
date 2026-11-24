//! The structure log (docs/design/ecs.md §3.6): a record of 16 bytes for each change of
//! structure, in segments, one per step, never cut inside a step.
//!
//! In a step, its segment grows as much as needed and loses nothing: the readers of the same
//! step read everything, whatever the rate. From one step to the next, the last
//! `ecs.log.retained_ticks` segments are kept (or more, when a reader asks for a longer window,
//! `World::require_log_window`), and at most `ecs.log.max_bytes` bytes of records: past that,
//! the oldest segments go, never the segment of the step under way. A reader older than the
//! oldest record kept receives a gap — the first and the last version lost —, never a silence,
//! and the gap is counted. A segment that alone passes the bound is kept until its step ends,
//! counted, and goes at the next step. Out of a step (a world that never steps: a tool, a
//! test), the bound holds record by record.
//!
//! The segments are marks in one ring of records whose room is kept: once its high mark is
//! reached, the log allocates nothing, however many steps go by; a loader makes room before a
//! batch (`World::reserve_log`).

use std::collections::VecDeque;

use t3dd_alloc::MemoryAccount;

use crate::change::{VersionRange, WorldVersion};
use crate::entity::observer::StructureRecord;

/// The memory account of the structure log: the room of its ring of records.
pub(crate) const LOG_ACCOUNT: &str = "ecs.log";

/// The bytes of one record (§9: the format of the segments).
const RECORD_BYTES: u64 = 16;

/// The bytes of `records` records.
fn records_bytes(records: usize) -> u64 {
    u64::try_from(records)
        .unwrap_or(u64::MAX)
        .saturating_mul(RECORD_BYTES)
}

/// Who asks the log to keep a window: the replication, the rollback, a tool. A stable name, so
/// that a reader that asks again replaces its own request.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct LogReaderId(pub &'static str);

/// What a read of the log found besides its records.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct LogRead {
    /// The versions lost to the reader, when the oldest record kept comes after its version:
    /// it then walks the whole world again.
    pub gap: Option<VersionRange>,
    /// The records given.
    pub records: u64,
}

/// One segment: the records of one step, and those made out of a step after it.
#[derive(Clone, Copy, Debug)]
struct Segment {
    /// The base of versions of the step: the version of a record is the base plus its node.
    base: u64,
    /// Its records, the first ones of the ring after those of the older segments.
    len: usize,
}

impl Segment {
    /// The version of `record`, one of the records of this segment.
    fn version_of(&self, record: &StructureRecord) -> u64 {
        self.base.saturating_add(u64::from(record.node()))
    }
}

/// The structure log of a world.
pub(crate) struct StructureLog {
    /// The records of the segments kept, the oldest first.
    records: VecDeque<StructureRecord>,
    /// The segments kept, the oldest first.
    segments: VecDeque<Segment>,
    /// The windows asked by the readers, in steps.
    windows: Vec<(LogReaderId, u32)>,
    /// The versions under this one are lost.
    lost_until: u64,
    /// The segments that passed the bound alone.
    oversized: u64,
    /// The bytes of the room of the ring the account holds now: one block.
    counted: usize,
    /// The memory account of the ring.
    account: MemoryAccount,
}

impl StructureLog {
    /// An empty log, its ring counted in `account` as one block. Nothing allocated.
    pub(crate) fn new(account: MemoryAccount) -> Self {
        account.block_taken(0);
        Self {
            records: VecDeque::new(),
            segments: VecDeque::new(),
            windows: Vec::new(),
            lost_until: 0,
            oversized: 0,
            counted: 0,
            account,
        }
    }

    /// The bytes of the room of the ring and of the table of the segments.
    fn room(&self) -> usize {
        self.records
            .capacity()
            .saturating_mul(size_of::<StructureRecord>())
            .saturating_add(
                self.segments
                    .capacity()
                    .saturating_mul(size_of::<Segment>()),
            )
    }

    /// Counts the room again in the account, when it changed.
    fn count(&mut self) {
        let room = self.room();
        if room != self.counted {
            self.account.block_given_back(self.counted);
            self.account.block_taken(room);
            self.counted = room;
        }
    }

    /// The window kept, in steps: the rule's, or a longer one a reader asked for.
    fn window(&self, retained_ticks: u32) -> usize {
        let asked = self
            .windows
            .iter()
            .map(|(_, ticks)| *ticks)
            .max()
            .unwrap_or(0);
        usize::try_from(retained_ticks.max(asked).max(1)).unwrap_or(usize::MAX)
    }

    /// A reader asks for a window of `ticks` steps at least; 0 withdraws its request.
    pub(crate) fn require_window(&mut self, reader: LogReaderId, ticks: u32) {
        self.windows.retain(|(asked, _)| *asked != reader);
        if ticks > 0 {
            self.windows.push((reader, ticks));
        }
    }

    /// Makes room for `records` records more, without an allocation later: a loader before its
    /// batch, out of a frame.
    pub(crate) fn reserve(&mut self, records: usize) {
        self.records.reserve(records);
        // And the mark of the segment they may start.
        self.segments.reserve(1);
        self.count();
    }

    /// A step opens at `base`: its segment starts (the segment of the changes made out of a
    /// step at this very version, if any, becomes it), and the oldest segments past the window
    /// or past `max_bytes` go, never the new one.
    pub(crate) fn open_step(&mut self, base: u64, retained_ticks: u32, max_bytes: u64) {
        if self.segments.back().is_none_or(|last| last.base != base) {
            if self
                .segments
                .back()
                .is_some_and(|last| records_bytes(last.len) > max_bytes)
            {
                self.oversized += 1;
            }
            self.segments.push_back(Segment { base, len: 0 });
        }
        let window = self.window(retained_ticks);
        while self.segments.len() > window
            || (records_bytes(self.records.len()) > max_bytes && self.segments.len() > 1)
        {
            self.drop_oldest();
        }
        self.count();
    }

    /// Lets the oldest segment go: its versions are lost, its room kept.
    fn drop_oldest(&mut self) {
        let Some(oldest) = self.segments.pop_front() else {
            return;
        };
        self.records.drain(..oldest.len.min(self.records.len()));
        // A segment goes only while another is kept after it: the versions lost end where the
        // next starts.
        self.lost_until = self
            .segments
            .front()
            .map_or(self.lost_until.max(oldest.base), |next| next.base);
    }

    /// Appends the records of one application, made at `version`: in the segment of the
    /// step, or of the last step when out of one; a new segment when none can hold it. Out of
    /// a step (`bound` given), the oldest records past the bound go, one by one when the
    /// segment is alone.
    pub(crate) fn append(&mut self, version: u64, records: &[StructureRecord], bound: Option<u64>) {
        if records.is_empty() {
            return;
        }
        let fits = self.segments.back().is_some_and(|last| {
            version
                .checked_sub(last.base)
                .is_some_and(|node| u32::try_from(node).is_ok())
        });
        if !fits {
            self.segments.push_back(Segment {
                base: version,
                len: 0,
            });
        }
        let Some(last) = self.segments.back_mut() else {
            return;
        };
        let node = u32::try_from(version.saturating_sub(last.base)).unwrap_or(u32::MAX);
        last.len = last.len.saturating_add(records.len());
        self.records
            .extend(records.iter().map(|record| record.at_node(node)));
        if let Some(max_bytes) = bound {
            self.bound_out_of_step(max_bytes);
        }
        self.count();
    }

    /// Out of a step: the oldest segments past `max_bytes` go, then, the last one alone, its
    /// oldest records.
    fn bound_out_of_step(&mut self, max_bytes: u64) {
        while records_bytes(self.records.len()) > max_bytes {
            if self.segments.len() > 1 {
                self.drop_oldest();
                continue;
            }
            let Some(segment) = self.segments.front_mut() else {
                return;
            };
            let Some(record) = self.records.pop_front() else {
                return;
            };
            segment.len = segment.len.saturating_sub(1);
            let version = segment.version_of(&record);
            self.lost_until = self.lost_until.max(version.saturating_add(1));
        }
    }

    /// The segments, the oldest first, each with the rank of its first record in the ring.
    fn spans(&self) -> impl Iterator<Item = (Segment, usize)> + '_ {
        let mut start = 0_usize;
        self.segments.iter().map(move |segment| {
            let first = start;
            start = start.saturating_add(segment.len);
            (*segment, first)
        })
    }

    /// Whether a record of the log has its version in `range`.
    pub(crate) fn any_in(&self, range: VersionRange) -> bool {
        let start = range.start.0;
        let mut first = self.records.len();
        for segment in self.segments.iter().rev() {
            first = first.saturating_sub(segment.len);
            let found = self
                .records
                .range(first..first.saturating_add(segment.len))
                .rev()
                .any(|record| range.contains(WorldVersion(segment.version_of(record))));
            if found {
                return true;
            }
            if segment.base < start {
                break;
            }
        }
        false
    }

    /// Calls `f` with each record made after `since`, in the order of the log, with its
    /// version; says the gap when versions after `since` are lost.
    pub(crate) fn read_since(
        &self,
        since: WorldVersion,
        f: &mut dyn FnMut(WorldVersion, &StructureRecord),
    ) -> LogRead {
        let mut read = LogRead::default();
        let first_wanted = since.0.saturating_add(1);
        if first_wanted < self.lost_until {
            read.gap = Some(VersionRange {
                start: WorldVersion(first_wanted),
                end: WorldVersion(self.lost_until),
            });
        }
        let mut spans = self.spans().peekable();
        while let Some((segment, first)) = spans.next() {
            // A segment whose next starts at or before the version wanted holds nothing new.
            if spans
                .peek()
                .is_some_and(|(next, _)| next.base <= first_wanted)
            {
                continue;
            }
            for record in self.records.range(first..first.saturating_add(segment.len)) {
                let version = segment.version_of(record);
                if version > since.0 {
                    f(WorldVersion(version), record);
                    read.records += 1;
                }
            }
        }
        read
    }

    /// The segments that passed `ecs.log.max_bytes` alone.
    pub(crate) fn oversized(&self) -> u64 {
        self.oversized
    }

    /// The bytes the log holds: the room of its ring and of its table.
    pub(crate) fn held(&self) -> u64 {
        u64::try_from(self.room()).unwrap_or(u64::MAX)
    }

    /// Gives back the room of the ring and of the table past what they hold; returns the bytes
    /// given back. Out of a frame (`World::trim`).
    pub(crate) fn trim(&mut self) -> u64 {
        let before = self.room();
        self.records.shrink_to_fit();
        self.segments.shrink_to_fit();
        self.windows.shrink_to_fit();
        self.count();
        u64::try_from(before.saturating_sub(self.room())).unwrap_or(u64::MAX)
    }
}

impl Drop for StructureLog {
    /// The room still held goes back to the account with the log.
    fn drop(&mut self) {
        self.account.block_given_back(self.counted);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::EntityHandle;
    use crate::entity::observer::StructureKind;

    fn record() -> StructureRecord {
        StructureRecord::new(EntityHandle::DANGLING, None, StructureKind::Create, 0)
    }

    #[test]
    fn a_step_reader_reads_everything_an_old_reader_a_gap() -> Result<(), t3dd_alloc::AccountsFull>
    {
        let mut log = StructureLog::new(t3dd_alloc::declare_account("test.ecs.log")?);
        // Three steps of ten nodes, a window of two steps, a tiny bound of bytes.
        for step in 0..3_u64 {
            let base = step * 10;
            log.open_step(base, 2, 16);
            log.append(base + 4, &[record(); 3], None);
        }
        let mut seen = Vec::new();
        let read = log.read_since(WorldVersion(19), &mut |version, _| seen.push(version.0));
        assert_eq!(seen, [24, 24, 24]);
        assert_eq!(read.gap, None);
        let read = log.read_since(WorldVersion(0), &mut |_, _| {});
        assert_eq!(
            read.gap,
            Some(VersionRange {
                start: WorldVersion(1),
                end: WorldVersion(20),
            })
        );
        assert!(log.any_in(VersionRange {
            start: WorldVersion(20),
            end: WorldVersion(30),
        }));
        assert!(!log.any_in(VersionRange {
            start: WorldVersion(25),
            end: WorldVersion(30),
        }));
        assert!(log.oversized() >= 1);
        Ok(())
    }

    #[test]
    fn out_of_a_step_the_bound_holds_record_by_record() -> Result<(), t3dd_alloc::AccountsFull> {
        let mut log = StructureLog::new(t3dd_alloc::declare_account("test.ecs.log.bound")?);
        for _ in 0..10 {
            log.append(7, &[record(); 2], Some(4 * RECORD_BYTES));
        }
        let read = log.read_since(WorldVersion(6), &mut |_, _| {});
        assert_eq!(read.records, 4);
        assert_eq!(
            read.gap,
            Some(VersionRange {
                start: WorldVersion(7),
                end: WorldVersion(8),
            })
        );
        Ok(())
    }
}
