//! The structure log (docs/design/ecs.md §3.6): a record of 16 bytes for each change of
//! structure, in segments, one per step, never cut inside a step.
//!
//! In a step, its segment grows as much as needed and loses nothing: the readers of the same
//! step read everything, whatever the rate. The changes made at once out of a step, at the
//! version of the boundary, have a segment of their own at that version, which no step holds.
//! From one step to the next, the segments of the last `ecs.log.retained_ticks` steps finished
//! are kept (or more, when a reader asks for a longer window, `World::require_log_window`, at
//! most the bound of that rule), and at most `ecs.log.max_bytes` bytes of records and of the
//! table of the segments: past that, the oldest segments go, never the segment of the step
//! under way. A reader older than the oldest record kept receives a gap — the first and the
//! last version lost —, never a silence, and the gap is counted. A segment that alone passes
//! the bound is kept until its step ends, counted, and goes at the next step. Out of a step (a
//! world that never steps: a tool, a test), the bound holds record by record.
//!
//! The segments are marks in one ring of records whose room is kept: once its high mark is
//! reached, the log allocates nothing, however many steps go by; a loader makes room before a
//! batch (`World::reserve_rows`, `World::reserve_log`).

use crate::held::bytes_of;
use core::sync::atomic::{AtomicU64, Ordering};
use std::collections::VecDeque;

use t3dd_alloc::MemoryAccount;
use t3dd_settings::SettingRef;

use crate::change::{VersionRange, WorldVersion};
use crate::entity::observer::StructureRecord;
use crate::registry::KeyMap;
use crate::registry::error::{BoundValue, EcsError};
use crate::settings::EcsLogSettings;

/// The memory account of the structure log: the room of its ring of records.
pub(crate) const LOG_ACCOUNT: &str = "ecs.log";

/// Fixed (structure): the segments of steps the table holds past the window of steps
/// finished: the one of the step under way, and the one that opens before the oldest goes.
const STEPS_PAST_WINDOW: usize = 2;

/// Fixed (structure): the segments the table holds for each step: its own, and one of the
/// boundary before it (out of a step, the version moves only when a step ends).
const SEGMENTS_PER_STEP: usize = 2;

/// Fixed (structure): the segments the next step may add before the oldest go: the one of
/// the boundary before it and its own, as for each step of the window. A trim keeps that room
/// past the segments held, so that the step after it allocates nothing.
const NEXT_STEP_SEGMENTS: usize = SEGMENTS_PER_STEP;

/// Fixed (structure): the segment of the boundary after the last step.
const LAST_BOUNDARY: usize = 1;

/// Fixed (structure): the segment of the step that opens, kept even past `ecs.log.max_bytes`:
/// a step never drops its own.
const SEGMENT_PAST_BOUND: usize = 1;

/// Fixed (format): the bytes of one record (§9: the format of the segments).
const RECORD_BYTES: usize = 16;

// The bound of the log counts the records at the size they have.
const _: () = assert!(size_of::<StructureRecord>() == RECORD_BYTES);

/// Fixed (structure): the factor by which the ring grows out of a step when it is full,
/// under the bound: the growth by doubling a `VecDeque` makes by itself, kept, so that a
/// world that changes at its boundary grows its ring a logarithmic count of times, never past
/// the bound.
const RING_GROWTH: usize = 2;

/// Refuses a window `value` a reader of the structure log asks for past `most`, the bound of
/// `setting`: the refusal says the range of a request, from the least value of the type (0
/// withdraws a request), formed on the refusal only.
fn at_most(setting: SettingRef, value: u32, most: u32) -> Result<(), EcsError> {
    if value <= most {
        return Ok(());
    }
    Err(EcsError::WindowOutOfRange {
        setting: setting.name(),
        value: BoundValue(f64::from(value)),
        min: BoundValue(f64::from(u32::MIN)),
        max: BoundValue(f64::from(most)),
    })
}

/// Who asks the log to keep a window: the replication, the rollback, a tool. A stable name, so
/// that a reader that asks again replaces its own request.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct LogReaderId(pub &'static str);

/// A place in the log: the record of rank `rank` among those of the version `version`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct LogPosition {
    /// The version.
    pub(crate) version: WorldVersion,
    /// The rank among the records of that version.
    pub(crate) rank: u32,
}

/// What a read of the log found besides its records.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct LogRead {
    /// The versions lost to the reader, when the oldest record kept comes after its version:
    /// it then walks the whole world again.
    pub gap: Option<VersionRange>,
    /// The records given.
    pub records: u64,
}

/// One segment: the records of one step, or those made out of a step at one version of a
/// boundary. Every version of a segment comes before the base of the next one.
#[derive(Clone, Copy, Debug)]
struct Segment {
    /// The base of versions of the segment: the version of a record is the base plus its
    /// node (0 out of a step).
    base: u64,
    /// Its records, the first ones of the ring after those of the older segments.
    len: usize,
    /// Whether it is the segment of a step, which the window counts.
    step: bool,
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
    /// The segments of steps among them, the step under way included.
    steps: usize,
    /// The windows asked by the readers, in steps.
    windows: Vec<(LogReaderId, u32)>,
    /// The versions under this one are lost.
    lost_until: u64,
    /// The steps whose segment passed the bound alone, counted when each ends: the log is
    /// only read then, shared.
    oversized: AtomicU64,
    /// The records a loader made room for, not written yet.
    promised: usize,
    /// The segments the table keeps room for: those of the current window (the rule of the
    /// world and the readers living) and of the boundaries between its steps, never past what
    /// `ecs.log.max_bytes` holds; set when the log is made and when a reader widens or
    /// narrows the window, kept by `trim`, so that opening a step never allocates (amendment
    /// 24 points 19 and 20).
    segment_room: usize,
    /// The bytes of the room of the ring the account holds now: one block.
    counted: usize,
    /// The memory account of the ring.
    account: MemoryAccount,
    /// The versions `any_in` and `read_since` read, for the tests of their cost.
    #[cfg(test)]
    reads: AtomicU64,
}

impl StructureLog {
    /// An empty log, its ring counted in `account` as one block, its table of segments made
    /// room for the window of `retained_ticks` steps, bounded by `max_bytes`: when the world is
    /// made, out of a frame. `Full` when the memory refuses that room.
    pub(crate) fn new(
        account: MemoryAccount,
        retained_ticks: u32,
        max_bytes: u64,
    ) -> Result<Self, EcsError> {
        account.block_taken(0);
        let mut log = Self {
            records: VecDeque::new(),
            segments: VecDeque::new(),
            steps: 0,
            windows: Vec::new(),
            lost_until: 0,
            oversized: AtomicU64::new(0),
            promised: 0,
            segment_room: 0,
            counted: 0,
            account,
            #[cfg(test)]
            reads: AtomicU64::new(0),
        };
        log.reserve_window(retained_ticks, max_bytes)?;
        Ok(log)
    }

    /// Sets the room of the table of segments to the current window, that of the rule of the
    /// world `retained_ticks` or the longer one a reader living asked for: the segments of its
    /// steps finished, of the step under way and of the one that opens before the oldest goes,
    /// one of the boundary before each and one after the last; never past the segments
    /// `max_bytes` holds. A room that grows is reserved now, `Full` when the memory refuses it,
    /// the room left as it was (docs/design/ecs.md amendment 25 point 34 (b)); one that
    /// shrinks is given back by the next `trim`. Out of a frame: when the world is made, when a
    /// reader asks, and when the world takes rules that move the window (`World::apply_rules`,
    /// `World::apply_step_facts`).
    pub(crate) fn reserve_window(
        &mut self,
        retained_ticks: u32,
        max_bytes: u64,
    ) -> Result<(), EcsError> {
        let steps = self
            .window(retained_ticks)
            .saturating_add(STEPS_PAST_WINDOW);
        let most = max_bytes
            .checked_div(bytes_of(1, size_of::<Segment>()))
            .and_then(|segments| usize::try_from(segments).ok())
            .unwrap_or(usize::MAX)
            .saturating_add(SEGMENT_PAST_BOUND);
        let room = steps
            .saturating_mul(SEGMENTS_PER_STEP)
            .saturating_add(LAST_BOUNDARY)
            .min(most);
        let wanted = room.saturating_sub(self.segments.len());
        let reserved = if room <= self.segment_room {
            Ok(())
        } else {
            self.segments.try_reserve_exact(wanted)
        };
        // The room taken is counted, a refusal included.
        self.count();
        reserved.map_err(|_| EcsError::Full)?;
        self.segment_room = room;
        Ok(())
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

    /// The bytes the bound counts: the records kept and the table of their segments.
    fn bound_bytes(&self) -> u64 {
        bytes_of(self.records.len(), RECORD_BYTES)
            .saturating_add(bytes_of(self.segments.len(), size_of::<Segment>()))
    }

    /// Counts the room again in the account, when it changed.
    fn count(&mut self) {
        let room = self.room();
        self.account.block_resized(self.counted, room);
        self.counted = room;
    }

    /// The window kept, in steps finished: the rule's, or a longer one a reader asked for.
    fn window(&self, retained_ticks: u32) -> usize {
        let asked = self
            .windows
            .iter()
            .map(|(_, ticks)| *ticks)
            .max()
            .unwrap_or(0);
        usize::try_from(retained_ticks.max(asked).max(1)).unwrap_or(usize::MAX)
    }

    /// A reader asks for a window of `ticks` steps finished at least; 0 withdraws its request.
    /// Longer than the bound of `ecs.log.retained_ticks`, it is refused (`WindowOutOfRange`) with
    /// that setting, the value and the range of a request, its request before left in place: a
    /// window brought back in silence would let it believe it has steps the log does not keep
    /// (docs/design/ecs.md amendment 25 point 33 (c)). The room of the table follows the window
    /// then, the rule of the world `rule_ticks` and the readers living, up or down, bounded by
    /// `max_bytes`: out of a frame.
    pub(crate) fn require_window(
        &mut self,
        reader: LogReaderId,
        ticks: u32,
        rule_ticks: u32,
        max_bytes: u64,
    ) -> Result<(), EcsError> {
        at_most(
            EcsLogSettings::RETAINED_TICKS,
            ticks,
            *EcsLogSettings::RETAINED_TICKS_RANGE.end(),
        )?;
        let before = self
            .windows
            .iter()
            .position(|(asked, _)| *asked == reader)
            .map(|at| self.windows.swap_remove(at));
        if ticks > 0 {
            self.windows.push((reader, ticks));
        }
        if let Err(refused) = self.reserve_window(rule_ticks, max_bytes) {
            // The memory refused: the request of the reader before stays, as it was.
            self.windows.retain(|(asked, _)| *asked != reader);
            self.windows.extend(before);
            return Err(refused);
        }
        Ok(())
    }

    /// Makes room for `records` records more than those already made room for, without an
    /// allocation later: a loader before its batch, out of a frame. The room asked, no more: a
    /// large ring is not doubled for a small batch; and never past the records `max_bytes`
    /// holds, which the log never keeps out of a step. `Full` when the memory is refused,
    /// never an end of the program.
    pub(crate) fn reserve(&mut self, records: usize, max_bytes: u64) -> Result<(), EcsError> {
        // The table of the segments counts in the bound, the segment they may start with it.
        let room = self
            .most_records(max_bytes, self.segments.len().saturating_add(1))
            .saturating_sub(self.records.len());
        let promised = self.promised.saturating_add(records).min(room);
        // The records, and the mark of the segment they may start.
        let reserved = self
            .records
            .try_reserve_exact(promised)
            .and_then(|()| self.segments.try_reserve(1));
        // The room taken is counted, even when the second reserve is refused after the first.
        self.count();
        reserved.map_err(|_| EcsError::Full)?;
        // Written once both are made: a refusal promises nothing.
        self.promised = promised;
        Ok(())
    }

    /// The records made room for and not written yet: what a loader keeps to give its promise
    /// back (`withdraw_promise`) when the rest of its reserve fails.
    pub(crate) fn promised(&self) -> usize {
        self.promised
    }

    /// Gives the promise back to `promised`, a value `promised` returned: the room stays, until
    /// the next trim, but is no more counted as promised.
    pub(crate) fn withdraw_promise(&mut self, promised: usize) {
        self.promised = self.promised.min(promised);
    }

    /// The most records `max_bytes` holds beside a table of `segments` segments.
    fn most_records(&self, max_bytes: u64, segments: usize) -> usize {
        let table = bytes_of(segments, size_of::<Segment>());
        usize::try_from(max_bytes.saturating_sub(table)).unwrap_or(usize::MAX) / RECORD_BYTES
    }

    /// The step under way ends: it is counted when its segment alone passed `max_bytes`. Read
    /// shared, at the end of the step.
    pub(crate) fn end_step(&self, max_bytes: u64) {
        let last_step = self.segments.iter().rev().find(|segment| segment.step);
        if last_step.is_some_and(|last| bytes_of(last.len, RECORD_BYTES) > max_bytes) {
            self.oversized.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// A step opens at `base`, after every version of the log: its segment starts, and the
    /// oldest segments past the window of steps finished or past `max_bytes` go, never the
    /// new one.
    pub(crate) fn open_step(&mut self, base: u64, retained_ticks: u32, max_bytes: u64) {
        self.segments.push_back(Segment {
            base,
            len: 0,
            step: true,
        });
        self.steps += 1;
        let window = self.window(retained_ticks);
        while self.steps > window.saturating_add(1)
            || (self.bound_bytes() > max_bytes && self.segments.len() > 1)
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
        if oldest.step {
            self.steps -= 1;
        }
        self.records.drain(..oldest.len.min(self.records.len()));
        // A segment goes only while another is kept after it: the versions lost end where the
        // next starts, or later when a later cut said so; they never go back, so that a gap
        // once said is never withdrawn.
        let next = self.segments.front().map_or(oldest.base, |next| next.base);
        self.lost_until = self.lost_until.max(next);
    }

    /// Appends the records of one application, made at `version`: in the segment of the step
    /// (`bound` none); out of a step (`bound` given), in the segment of that version of the
    /// boundary, made when there is none, the bound held before they come: only the end of
    /// them it keeps, and room made by the oldest records first.
    pub(crate) fn append(&mut self, version: u64, records: &[StructureRecord], bound: Option<u64>) {
        if records.is_empty() {
            return;
        }
        let fits = self.segments.back().is_some_and(|last| match bound {
            None => version
                .checked_sub(last.base)
                .is_some_and(|node| u32::try_from(node).is_ok()),
            Some(_) => last.base == version && !last.step,
        });
        let mut records = records;
        if let Some(max_bytes) = bound {
            // Out of a step, only the end the bound keeps comes in: the records before it are
            // lost at once, their version said lost to the readers; and the oldest records go
            // before the new come, so that the ring never grows past the bound.
            let segments = self.segments.len().saturating_add(usize::from(!fits));
            let most = self.most_records(max_bytes, segments);
            if records.len() > most {
                records = records.get(records.len() - most..).unwrap_or_default();
                self.lost_until = self.lost_until.max(version.saturating_add(1));
            }
            let mark = if fits { 0 } else { size_of::<Segment>() };
            let incoming = bytes_of(records.len(), RECORD_BYTES).saturating_add(bytes_of(1, mark));
            self.bound_out_of_step(max_bytes.saturating_sub(incoming));
            if records.is_empty() {
                self.count();
                return;
            }
            // The ring grows as it would, but never past the records the bound holds.
            let needed = self.records.len().saturating_add(records.len());
            if needed > self.records.capacity() {
                let grown = self
                    .records
                    .capacity()
                    .saturating_mul(RING_GROWTH)
                    .clamp(needed, most.max(needed));
                self.records.reserve_exact(grown - self.records.len());
            }
        }
        if !fits {
            self.segments.push_back(Segment {
                base: version,
                len: 0,
                step: false,
            });
        }
        let Some(last) = self.segments.back_mut() else {
            return;
        };
        let node = t3dd_base::noise::saturated_u32_of(version.saturating_sub(last.base));
        last.len = last.len.saturating_add(records.len());
        self.records
            .extend(records.iter().map(|record| record.at_node(node)));
        self.promised = self.promised.saturating_sub(records.len());
        if let Some(max_bytes) = bound {
            self.bound_out_of_step(max_bytes);
        }
        self.count();
    }

    /// Out of a step: the oldest segments past `max_bytes` go, but the segment of the last step
    /// and the last segment, which lose only the oldest records the bound asks for: a step that
    /// passed the bound alone keeps its newest records for the readers of the boundary.
    fn bound_out_of_step(&mut self, max_bytes: u64) {
        loop {
            let over = self.bound_bytes().saturating_sub(max_bytes);
            if over == 0 {
                return;
            }
            let alone = self.segments.len() == 1;
            let steps = self.steps;
            let Some(segment) = self.segments.front_mut() else {
                return;
            };
            if !alone && (!(segment.step && steps == 1) || segment.len == 0) {
                self.drop_oldest();
                continue;
            }
            // The oldest records the bound asks for, in one cut: the versions of a segment
            // only grow, so the last one cut is the newest lost.
            let cut = usize::try_from(over)
                .unwrap_or(usize::MAX)
                .div_ceil(RECORD_BYTES)
                .min(segment.len);
            let Some(newest) = cut.checked_sub(1).and_then(|last| self.records.get(last)) else {
                return;
            };
            let version = segment.version_of(newest);
            self.records.drain(..cut);
            segment.len -= cut;
            self.lost_until = self.lost_until.max(version.saturating_add(1));
        }
    }

    /// The versions of the records, the newest first.
    fn versions_newest_first(&self) -> impl Iterator<Item = u64> + '_ {
        let mut next = self.records.len();
        self.segments.iter().rev().flat_map(move |segment| {
            let end = next;
            let start = end.saturating_sub(segment.len);
            next = start;
            self.records.range(start..end).rev().map(move |record| {
                // Counted for the test of the cost of `any_in`.
                #[cfg(test)]
                self.reads.fetch_add(1, Ordering::Relaxed);
                segment.version_of(record)
            })
        })
    }

    /// Whether a record of the log has its version in `range`: the records from the newest,
    /// those at or past its end skipped, the first one under its end answering (the versions
    /// of the log only grow). O(1) for the step under way, whatever the steps before wrote.
    pub(crate) fn any_in(&self, range: VersionRange) -> bool {
        self.versions_newest_first()
            .find(|&version| version < range.end.0)
            .is_some_and(|version| version >= range.start.0)
    }

    /// The rank in the ring of the first record of `segment`, whose first record is at `first`,
    /// made after `since`: `first` when the segment starts after `since`, its end when its last
    /// record is at or before it (a reader that reads at each step), else a search by halves, as
    /// the versions of a segment only grow.
    fn first_after(&self, segment: &Segment, first: usize, since: u64) -> usize {
        let mut low = first;
        let mut high = first.saturating_add(segment.len);
        if segment.base > since || low == high {
            return low;
        }
        // Counted for the test of the cost of `read_since`.
        #[cfg(test)]
        self.reads.fetch_add(1, Ordering::Relaxed);
        let last = self.records.get(high - 1);
        if last.is_some_and(|record| segment.version_of(record) <= since) {
            return high;
        }
        // The last record is after `since`: the answer is at most its rank, never read again.
        high -= 1;
        while low < high {
            let middle = low.midpoint(high);
            // Counted for the test of the cost of `read_since`.
            #[cfg(test)]
            self.reads.fetch_add(1, Ordering::Relaxed);
            match self.records.get(middle) {
                Some(record) if segment.version_of(record) <= since => low = middle + 1,
                _ => high = middle,
            }
        }
        low
    }

    /// Calls `f` with each record made after `since`, in the order of the log, with its
    /// version; says the gap when versions after `since` are lost. The segment that may hold
    /// the first record after `since` is found by halves among the bases of the segments, that
    /// record by halves in it (the bases of the segments and the versions of a segment only
    /// grow): the cost is the records given and the segments they are in, plus two searches by
    /// halves, never a walk of the records at or before `since`. What the tests of the log
    /// read; the world reads through `read_since_while`.
    #[cfg(test)]
    pub(crate) fn read_since(
        &self,
        since: WorldVersion,
        f: &mut dyn FnMut(WorldVersion, &StructureRecord),
    ) -> LogRead {
        self.read_from_while(
            LogPosition {
                version: WorldVersion(since.0.saturating_add(1)),
                rank: 0,
            },
            &mut |version, record| {
                f(version, record);
                true
            },
        )
    }

    /// Calls `f` with each record from `at` on — the record of rank `at.rank` among those of
    /// the version `at.version`, then every later one — in the order of the log, with its
    /// version, until `f` answers `false`: a reader that has what it wants (a page of
    /// `world.change.list`) reads no record more, and the next page starts at the position of
    /// the record it stopped at, found by the same searches by halves, the records of the pages
    /// before never read again. Says the gap when versions from `at.version` are lost.
    pub(crate) fn read_from_while(
        &self,
        at: LogPosition,
        f: &mut dyn FnMut(WorldVersion, &StructureRecord) -> bool,
    ) -> LogRead {
        let mut read = LogRead::default();
        let first_wanted = at.version.0;
        if first_wanted < self.lost_until {
            read.gap = Some(VersionRange {
                start: WorldVersion(first_wanted),
                end: WorldVersion(self.lost_until),
            });
        }
        // A segment whose next starts at or before the version wanted holds nothing new: the
        // first segment read is the last one that starts at or before it, or the first.
        let start = self
            .segments
            .partition_point(|segment| segment.base <= first_wanted)
            .saturating_sub(1);
        // The records of the segments read are the last ones of the ring.
        let after: usize = self
            .segments
            .range(start..)
            .map(|segment| segment.len)
            .sum();
        let mut first = self.records.len().saturating_sub(after);
        // Only the first segment read may hold records before the position: the first record of
        // its version, then `at.rank` further when they all are of that version (the records of
        // one version are side by side), else the first record of a later version.
        let from = self.segments.get(start).map_or(first, |segment| {
            let of_version = match first_wanted.checked_sub(1) {
                Some(since) => self.first_after(segment, first, since),
                None => first,
            };
            let rank = usize::try_from(at.rank).unwrap_or(usize::MAX);
            let end = first.saturating_add(segment.len);
            let jumped = of_version.saturating_add(rank);
            let within = rank == 0
                || (jumped <= end
                    && self
                        .records
                        .get(jumped - 1)
                        .is_some_and(|record| segment.version_of(record) == first_wanted));
            if within {
                jumped
            } else {
                self.first_after(segment, first, first_wanted)
            }
        });
        for segment in self.segments.range(start..) {
            let end = first.saturating_add(segment.len);
            for record in self.records.range(first.max(from)..end) {
                // Counted for the test of the cost of `read_since`.
                #[cfg(test)]
                self.reads.fetch_add(1, Ordering::Relaxed);
                let go_on = f(WorldVersion(segment.version_of(record)), record);
                read.records += 1;
                if !go_on {
                    return read;
                }
            }
            first = end;
        }
        read
    }

    /// Writes every record kept again at the new key of its type (`World::rekey`), in place:
    /// the versions, the segments and the windows of the readers stay, so that a reader reads
    /// after the new keys what it would have read before, at them, without a gap. A record of a
    /// type the new keys forget is kept and names no type. Returns the records written, and
    /// those of them that lost their type. Linear in the records kept; nothing allocated,
    /// nothing that can fail.
    pub(crate) fn rekey(&mut self, map: &KeyMap) -> (u64, u64) {
        let mut untyped = 0_u64;
        for record in self.records.iter_mut() {
            let rekeyed = record.rekeyed(map);
            untyped += u64::from(record.key().is_some() && rekeyed.key().is_none());
            *record = rekeyed;
        }
        (
            u64::try_from(self.records.len()).unwrap_or(u64::MAX),
            untyped,
        )
    }

    /// The steps whose segment passed `ecs.log.max_bytes` alone.
    pub(crate) fn oversized(&self) -> u64 {
        self.oversized.load(Ordering::Relaxed)
    }

    /// The bytes the log holds: the room of its ring and of its table.
    pub(crate) fn held(&self) -> u64 {
        u64::try_from(self.room()).unwrap_or(u64::MAX)
    }

    /// Gives back the room of the ring and of the table past what they hold, the room made for
    /// a loader with it; returns the bytes given back. Out of a frame (`World::trim`).
    pub(crate) fn trim(&mut self) -> u64 {
        let before = self.room();
        self.records.shrink_to_fit();
        // The room of the window stays, and never less than the segments held and those the
        // next step adds before the oldest go: a step opened after a trim allocates nothing,
        // even when the window was narrowed and is still full of the wider one.
        self.segments.shrink_to(
            self.segment_room
                .max(self.segments.len().saturating_add(NEXT_STEP_SEGMENTS)),
        );
        self.windows.shrink_to_fit();
        self.promised = 0;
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
    use crate::registry::error::BoundValue;

    /// What a test of the log returns.
    type Outcome = Result<(), Box<dyn std::error::Error>>;

    /// The fewest steps the log keeps, the lower bound of `ecs.log.retained_ticks`.
    const FEWEST_STEPS: u32 = *EcsLogSettings::RETAINED_TICKS_RANGE.start();

    /// The most steps the log keeps, the upper bound of `ecs.log.retained_ticks`.
    const MOST_STEPS: u32 = *EcsLogSettings::RETAINED_TICKS_RANGE.end();

    fn record() -> StructureRecord {
        record_of(EntityHandle::DANGLING)
    }

    /// A record of the creation of `entity`.
    fn record_of(entity: EntityHandle) -> StructureRecord {
        StructureRecord::new(entity, None, StructureKind::Create, 0)
    }

    /// The versions the log read since the last call, for the tests of its cost.
    fn taken_reads(log: &StructureLog) -> u64 {
        log.reads.swap(0, Ordering::Relaxed)
    }

    fn log(name: &'static str) -> Result<StructureLog, Box<dyn std::error::Error>> {
        Ok(StructureLog::new(
            t3dd_alloc::declare_account(name)?,
            FEWEST_STEPS,
            u64::MAX,
        )?)
    }

    fn range(start: u64, end: u64) -> VersionRange {
        VersionRange {
            start: WorldVersion(start),
            end: WorldVersion(end),
        }
    }

    #[test]
    fn a_step_reader_reads_everything_an_old_reader_a_gap() -> Outcome {
        let mut log = log("test.ecs.log")?;
        // Three steps of ten nodes, a window of two steps, a tiny bound of bytes.
        for step in 0..3_u64 {
            let base = step * 10;
            log.open_step(base, 2, 16);
            log.append(base + 4, &[record(); 3], None);
            log.end_step(16);
        }
        let mut seen = Vec::new();
        let read = log.read_since(WorldVersion(19), &mut |version, _| seen.push(version.0));
        assert_eq!(seen, [24, 24, 24]);
        assert_eq!(read.gap, None);
        let read = log.read_since(WorldVersion(0), &mut |_, _| {});
        assert_eq!(read.gap, Some(range(1, 20)));
        assert!(log.any_in(range(20, 30)));
        assert!(!log.any_in(range(25, 30)));
        // Each step passed the bound alone, counted once when it ended.
        assert_eq!(log.oversized(), 3);
        Ok(())
    }

    #[test]
    fn out_of_a_step_the_bound_holds_record_by_record() -> Outcome {
        let mut log = log("test.ecs.log.bound")?;
        // Four records and the mark of their segment.
        let bound = bytes_of(4, RECORD_BYTES) + bytes_of(1, size_of::<Segment>());
        for _ in 0..10 {
            log.append(7, &[record(); 2], Some(bound));
        }
        let read = log.read_since(WorldVersion(6), &mut |_, _| {});
        assert_eq!(read.records, 4);
        assert_eq!(read.gap, Some(range(7, 8)));
        Ok(())
    }

    #[test]
    fn the_boundary_has_a_segment_of_its_own() -> Outcome {
        let mut log = log("test.ecs.log.boundary")?;
        log.open_step(10, 2, u64::MAX);
        log.append(12, &[record()], None);
        // The step ends at 14: a change of the boundary, then the next step after it.
        log.append(14, &[record()], Some(u64::MAX));
        log.append(14, &[record()], Some(u64::MAX));
        log.open_step(15, 2, u64::MAX);
        log.append(16, &[record()], None);
        let mut seen = Vec::new();
        log.read_since(WorldVersion(13), &mut |version, _| seen.push(version.0));
        assert_eq!(seen, [14, 14, 16]);
        assert!(!log.any_in(range(15, 15)));
        assert!(log.any_in(range(15, 19)));
        assert!(log.any_in(range(14, 15)));
        // A window of two steps finished: the first step goes, the boundary after it stays
        // with the step it comes before.
        log.open_step(20, 2, u64::MAX);
        log.open_step(25, 2, u64::MAX);
        let read = log.read_since(WorldVersion(13), &mut |_, _| {});
        assert_eq!((read.gap, read.records), (None, 3));
        // One step more: the boundary and the step 15 go; the gap ends where the log starts.
        log.open_step(30, 2, u64::MAX);
        let read = log.read_since(WorldVersion(13), &mut |_, _| {});
        assert_eq!((read.gap, read.records), (Some(range(14, 20)), 0));
        Ok(())
    }

    #[test]
    fn any_in_stops_at_the_first_record_older_than_the_step() -> Outcome {
        let mut log = log("test.ecs.log.cost")?;
        // A step of 200 000 records, then a step of none: one version read.
        log.open_step(10, 2, u64::MAX);
        for _ in 0..200 {
            log.append(12, &[record(); 1000], None);
        }
        log.open_step(20, 2, u64::MAX);
        taken_reads(&log);
        assert!(!log.any_in(range(20, 25)));
        assert_eq!(taken_reads(&log), 1);
        // Records at or past the end of the range are skipped, the first one under it answers.
        log.append(22, &[record(); 3], None);
        assert!(log.any_in(range(20, 25)));
        assert_eq!(taken_reads(&log), 1);
        assert!(!log.any_in(range(15, 20)));
        assert_eq!(taken_reads(&log), 4);
        Ok(())
    }

    /// The records after `since`, each with its version, by a walk of every record of the log.
    fn walked_since(log: &StructureLog, since: u64) -> Vec<(u64, StructureRecord)> {
        let mut found = Vec::new();
        let mut first = 0_usize;
        for segment in &log.segments {
            let end = first + segment.len;
            for record in log.records.range(first..end) {
                let version = segment.version_of(record);
                if version > since {
                    found.push((version, *record));
                }
            }
            first = end;
        }
        // The segments cover the ring, which the rank from its end `read_since` starts at needs.
        assert_eq!(first, log.records.len(), "the lengths of the segments");
        found
    }

    /// The records `read_since` gives after `since`, each with its version, and what it found.
    fn read_all(log: &StructureLog, since: u64) -> (Vec<(u64, StructureRecord)>, LogRead) {
        let mut seen = Vec::new();
        let read = log.read_since(WorldVersion(since), &mut |version, record| {
            seen.push((version.0, *record));
        });
        (seen, read)
    }

    /// `count` records told apart by the index of their entity, from `from`, so that the order
    /// shows.
    fn numbered(count: usize, from: usize) -> Vec<StructureRecord> {
        (from..from + count)
            .map(|position| {
                let index = t3dd_base::noise::saturated_u32(position);
                record_of(EntityHandle::first_of(index))
            })
            .collect()
    }

    #[test]
    fn read_since_gives_what_a_walk_of_every_record_gives() -> Outcome {
        let mut log = log("test.ecs.log.read_order")?;
        // A boundary before any step, a step of several versions, an empty step, the boundary
        // after it, then a step of one version.
        log.append(3, &numbered(2, 0), Some(u64::MAX));
        log.open_step(10, 2, u64::MAX);
        for node in 0..20_u64 {
            let at = usize::try_from(node).unwrap_or(usize::MAX);
            log.append(10 + 2 * node, &numbered(3, 10 * at), None);
        }
        log.open_step(60, 2, u64::MAX);
        log.append(70, &numbered(4, 500), Some(u64::MAX));
        log.open_step(80, 2, u64::MAX);
        log.append(85, &numbered(5, 600), None);
        // Before everything, at a record, between two records of a step, at the end of a
        // segment, in the holes between the segments, at the last record, after everything.
        for since in [0, 2, 3, 9, 10, 25, 28, 48, 49, 55, 60, 69, 70, 84, 85, 1000] {
            let (seen, read) = read_all(&log, since);
            let walked = walked_since(&log, since);
            assert_eq!(seen, walked, "since {since}");
            assert_eq!(read.records, u64::try_from(walked.len())?);
            assert_eq!(read.gap, None);
        }
        // Once the oldest segments go, the gap and the records are those of the walk too.
        log.open_step(90, 2, u64::MAX);
        log.open_step(95, 2, u64::MAX);
        for since in [0, 20, 69, 84, 90] {
            let (seen, read) = read_all(&log, since);
            assert_eq!(seen, walked_since(&log, since), "since {since}");
            let lost = (since + 1 < log.lost_until).then(|| range(since + 1, log.lost_until));
            assert_eq!(read.gap, lost);
        }
        Ok(())
    }

    /// The probes a search by halves makes in `len` records, at most.
    fn halving_probes(len: usize) -> u64 {
        u64::from(usize::BITS - len.leading_zeros())
    }

    #[test]
    fn read_since_reads_only_the_records_after_it() -> Outcome {
        let mut log = log("test.ecs.log.read_cost")?;
        // A step of 1000 versions of 100 records each, then a step of three records.
        const VERSIONS: u64 = 1000;
        const PER_VERSION: usize = 100;
        log.open_step(10, 2, u64::MAX);
        for node in 0..VERSIONS {
            log.append(10 + node, &[record(); PER_VERSION], None);
        }
        log.open_step(2000, 2, u64::MAX);
        log.append(2001, &[record(); 3], None);
        let big = usize::try_from(VERSIONS)? * PER_VERSION;
        // From the middle of the large segment: its last record, then a search by halves.
        taken_reads(&log);
        let mut versions = Vec::new();
        let read = log.read_since(WorldVersion(1008), &mut |version, _| {
            versions.push(version.0);
        });
        let last = 10 + VERSIONS - 1;
        let mut expected = vec![last; PER_VERSION];
        expected.extend([2001; 3]);
        assert_eq!(versions, expected);
        assert_eq!(read.records, 103);
        // The records given, each read once, and the probes of the search: its last record,
        // then a search among the records before it. This bound keeps the cost of the search
        // logarithmic; that the last record is never read again is kept by the exact counts of
        // `a_search_that_finds_only_the_last_record_new_never_reads_it_again`.
        assert!(taken_reads(&log) <= read.records + 1 + halving_probes(big - 1));
        // After every version: nothing given, the last record read and no more.
        let read = log.read_since(WorldVersion(2001), &mut |_, _| {});
        assert_eq!(read.records, 0);
        assert_eq!(taken_reads(&log), 1);
        // In the hole between the two steps: the last record of the large segment, no search,
        // then the records given.
        let read = log.read_since(WorldVersion(1500), &mut |_, _| {});
        assert_eq!(read.records, 3);
        assert_eq!(taken_reads(&log), 1 + read.records);
        // A read allocates nothing.
        let allocations = allocation_counter::measure(|| {
            log.read_since(WorldVersion(1008), &mut |_, _| {});
        })
        .count_total;
        assert_eq!(allocations, 0);
        Ok(())
    }

    /// The probes a search by halves makes in `len` records all at or before the version it
    /// looks past: each probe moves its low end past the middle.
    fn probes_among_older(len: usize) -> u64 {
        let (mut low, mut probes) = (0_usize, 0_u64);
        while low < len {
            low = low.midpoint(len) + 1;
            probes += 1;
        }
        probes
    }

    #[test]
    fn a_search_that_finds_only_the_last_record_new_never_reads_it_again() -> Outcome {
        // A step of `older` records at one version, then one record at the next: since the
        // first version, the last record read, then a search among the records before it. At
        // each size, a search that took the last record in would make one probe more.
        for older in [1_usize, 2, 4, 99, 999, 100_000] {
            let mut log = log("test.ecs.log.last_new")?;
            log.open_step(10, 2, u64::MAX);
            log.append(10, &vec![record(); older], None);
            log.append(11, &[record()], None);
            taken_reads(&log);
            let (seen, read) = read_all(&log, 10);
            let versions: Vec<u64> = seen.iter().map(|&(version, _)| version).collect();
            assert_eq!(versions, [11], "older {older}");
            // The record given, the last record, the search among those before it: exactly.
            assert_eq!(read.records, 1, "older {older}");
            assert_eq!(
                taken_reads(&log),
                1 + 1 + probes_among_older(older),
                "older {older}"
            );
        }
        Ok(())
    }

    /// A window asked past the bound of `ecs.log.retained_ticks` is refused with the setting,
    /// the value and the range admitted, the request before left in place; the bound itself is taken
    /// (amendment 25 point 33 (c)).
    #[test]
    fn a_window_asked_past_the_bound_is_refused() -> Outcome {
        let mut log = log("test.ecs.log.window")?;
        let reader = LogReaderId("test.reader");
        let asked = FEWEST_STEPS.saturating_mul(8);
        assert_eq!(
            log.require_window(reader, asked, FEWEST_STEPS, u64::MAX),
            Ok(())
        );
        let past = MOST_STEPS.saturating_add(1);
        assert_eq!(
            log.require_window(reader, past, FEWEST_STEPS, u64::MAX),
            Err(EcsError::WindowOutOfRange {
                setting: "ecs.log.retained_ticks",
                value: BoundValue(f64::from(past)),
                // The range admitted: 0 withdraws a request, 1 is taken.
                min: BoundValue(f64::from(u32::MIN)),
                max: BoundValue(f64::from(MOST_STEPS)),
            })
        );
        let ticks = |ticks: u32| usize::try_from(ticks).unwrap_or(usize::MAX);
        assert_eq!(log.window(FEWEST_STEPS), ticks(asked));
        assert_eq!(
            log.require_window(reader, MOST_STEPS, FEWEST_STEPS, u64::MAX),
            Ok(())
        );
        assert_eq!(log.window(FEWEST_STEPS), ticks(MOST_STEPS));
        assert_eq!(
            log.require_window(reader, 0, FEWEST_STEPS, u64::MAX),
            Ok(())
        );
        assert_eq!(log.window(FEWEST_STEPS), ticks(FEWEST_STEPS));
        Ok(())
    }

    #[test]
    fn a_window_narrowed_and_trimmed_opens_its_next_step_without_allocating() -> Outcome {
        let mut log = log("test.ecs.log.narrowed")?;
        let reader = LogReaderId("test.reader");
        let wide = FEWEST_STEPS.saturating_mul(64);
        // A reader widens the window, and the steps fill it, none of them gone yet: the table
        // holds them in one run.
        assert_eq!(
            log.require_window(reader, wide, FEWEST_STEPS, u64::MAX),
            Ok(())
        );
        for base in 1..=u64::from(wide) {
            log.open_step(base, FEWEST_STEPS, u64::MAX);
        }
        // The reader withdraws, then a trim: the table keeps room for the next step and the
        // segment of the boundary before it, made out of the measure by a change at the
        // boundary.
        assert_eq!(
            log.require_window(reader, 0, FEWEST_STEPS, u64::MAX),
            Ok(())
        );
        log.trim();
        log.append(u64::from(wide), &[record()], Some(u64::MAX));
        let next = u64::from(wide).saturating_add(1);
        let allocations = allocation_counter::measure(|| {
            log.open_step(next, FEWEST_STEPS, u64::MAX);
        })
        .count_total;
        assert_eq!(allocations, 0);
        Ok(())
    }

    #[test]
    fn the_room_never_passes_max_bytes_by_more_than_one_segment() -> Outcome {
        let segment = bytes_of(1, size_of::<Segment>());
        // A bound of a few segments, above the room of the window of the rule.
        let max_bytes = segment.saturating_mul(64);
        let mut log = StructureLog::new(
            t3dd_alloc::declare_account("test.ecs.log.room")?,
            FEWEST_STEPS,
            max_bytes,
        )?;
        // A reader asks for the widest window: the room stops at the bound and the segment
        // of the step that opens past it, as the steps can never hold more.
        assert_eq!(
            log.require_window(
                LogReaderId("test.reader"),
                MOST_STEPS,
                FEWEST_STEPS,
                max_bytes,
            ),
            Ok(())
        );
        assert!(log.held() >= max_bytes);
        assert!(log.held() <= max_bytes.saturating_add(segment));
        Ok(())
    }
}
