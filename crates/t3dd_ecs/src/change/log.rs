//! The structure log (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.6): a record of 16 bytes for each change of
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
//! The segments are marks in two rings of records — every record, and the removals again —
//! whose room is kept: once their high marks are reached, the log allocates nothing, however
//! many steps go by; a loader makes room before a batch (`World::reserve_rows`,
//! `World::reserve_log`).
//!
//! The removals — the destructions and the components removed — are written a second time in a
//! ring of their own, segmented by the same marks, kept on the same window, counted in the same
//! bound and read with the same rule of the gap (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md precision 31 point 45): a
//! reader of the removals alone (`World::removals_since`) walks them only, never the creations,
//! the additions or the links. A creation writes nothing more.

use crate::held::bytes_of;
use crate::room_to_free::RoomToFree;
use core::sync::atomic::{AtomicU64, Ordering};
use std::collections::VecDeque;

use t3dd_alloc::MemoryAccount;
use t3dd_settings::SettingRef;

use crate::change::{VersionRange, WorldVersion};
use crate::entity::observer::{StructureKind, StructureRecord};
use crate::registry::KeyMap;
use crate::registry::error::{BoundValue, EcsError};
use crate::settings::EcsLogSettings;

/// The memory account of the structure log: the room of its two rings of records and of the
/// table of its segments.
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

/// What a cut out of a step leaves at most: the bytes of the bound, and the records of each
/// ring, by its rank (`Ring::rank`).
#[derive(Clone, Copy, Debug)]
struct CutLimits {
    bytes: u64,
    records: [usize; Ring::COUNT],
}

impl CutLimits {
    /// The bound of bytes alone.
    const fn bytes(bytes: u64) -> Self {
        Self {
            bytes,
            records: [usize::MAX; Ring::COUNT],
        }
    }
}

/// Sets the room of `ring` to `room` records, out of a step: grown when it is more, given back
/// when it is less (its records then fit in it); nothing when it is the room it has. Growth the
/// memory refuses leaves the room as it was: `StructureLog::write_records` judges what comes.
fn set_room(ring: &mut VecDeque<StructureRecord>, room: usize) {
    if room > ring.capacity() {
        let _ = ring.try_reserve_exact(room - ring.len());
    } else if room < ring.capacity() {
        ring.shrink_to(room.max(ring.len()));
    }
}

/// The records at the end of `records` that hold, their removals counted twice (they are
/// written in both rings), in `most` records.
fn tail_within(records: &[StructureRecord], most: usize) -> usize {
    let mut taken = 0_usize;
    records
        .iter()
        .rev()
        .take_while(|record| {
            taken = taken.saturating_add(1 + usize::from(is_removal(record)));
            taken <= most
        })
        .count()
}

/// Refuses a window `value` a reader of the structure log asks for past `most`, the bound of
/// `setting`: the refusal says the range of a request, from the least value of the type (0
/// withdraws a request), formed on the refusal only.
fn at_most(setting: SettingRef, value: u32, most: u32) -> Result<(), EcsError> {
    if value <= most {
        return Ok(());
    }
    Err(EcsError::WindowOutOfRange {
        setting: setting.name(),
        value: BoundValue::Whole(u64::from(value)),
        min: BoundValue::Whole(u64::from(u32::MIN)),
        max: BoundValue::Whole(u64::from(most)),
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

/// How far a reader read the records the log was given, whatever their versions: the next one it
/// wants, and the losses it knows (`WorldCells::log_mark`). Counted from the making of the log, so
/// that a record read is never read twice, nor one lost said twice, while the version stays.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct LogMark {
    /// The records written in the log before the next one wanted, those let go since included.
    pub(crate) records: u64,
    /// The applications too large for the bound it knows (`StructureLog::shortened`).
    pub(crate) shortened: u64,
    /// The applications the log did not take it knows (`WorldCells::log_refusals`).
    pub(crate) refused: u64,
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

/// Whether `record` says a removal: an entity destroyed or a component removed, what the
/// second ring of the log keeps; never a creation, an addition or a link.
pub(crate) fn is_removal(record: &StructureRecord) -> bool {
    matches!(
        record.kind(),
        StructureKind::Destroy | StructureKind::Remove
    )
}

/// A count of records, as a `LogMark` holds it.
fn count_of(records: usize) -> u64 {
    u64::try_from(records).unwrap_or(u64::MAX)
}

/// The removals among `records`.
fn removals_in(records: &[StructureRecord]) -> usize {
    records.iter().filter(|record| is_removal(record)).count()
}

/// Makes the place of `more` records in `ring`: one compare when it has it. `Full` when the
/// memory refuses it, or when `refused` says that it would.
fn reserve_in(
    ring: &mut VecDeque<StructureRecord>,
    more: usize,
    refused: bool,
) -> Result<(), EcsError> {
    if ring.capacity() - ring.len() >= more {
        return Ok(());
    }
    if refused {
        return Err(EcsError::Full);
    }
    ring.try_reserve(more).map_err(|_| EcsError::Full)
}

/// The version of the last removal the log was given, in a word of the storage read without
/// borrowing the log: a reader of the removals with nothing after its version returns at once
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md precision 31 point 45). Written by the exclusive code once the records
/// are in the log, or said a gap when the log could not take them; it only grows.
#[derive(Debug, Default)]
pub(crate) struct LastRemoval(AtomicU64);

impl LastRemoval {
    /// A removal was given to the log at `version`.
    pub(crate) fn note(&self, version: u64) {
        self.0.fetch_max(version, Ordering::Release);
    }

    /// Whether a removal was given to the log after `since`: one atomic load.
    pub(crate) fn after(&self, since: WorldVersion) -> bool {
        self.0.load(Ordering::Acquire) > since.0
    }
}

/// One of the two rings of the log, its rank the index of what the log keeps per ring.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Ring {
    /// Every record.
    Changes,
    /// The removals alone, written a second time.
    Removals,
}

t3dd_base::define_choice_table!(pub(crate) Ring { Changes, Removals });

impl Ring {
    /// The rings of the log: a removal is written in each, so a record cut frees at most this
    /// many.
    const COUNT: usize = Ring::ALL.len();

    /// The other ring.
    const fn other(self) -> Ring {
        match self {
            Ring::Changes => Ring::Removals,
            Ring::Removals => Ring::Changes,
        }
    }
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
    /// Its removals, the first ones of the ring of the removals after those of the older
    /// segments: each also one of its records.
    removals: usize,
    /// Whether it is the segment of a step, which the window counts.
    step: bool,
}

impl Segment {
    /// The version of `record`, one of the records of this segment.
    fn version_of(&self, record: &StructureRecord) -> u64 {
        self.base.saturating_add(u64::from(record.node()))
    }

    /// Its records in `ring`.
    fn len_in(&self, ring: Ring) -> usize {
        match ring {
            Ring::Changes => self.len,
            Ring::Removals => self.removals,
        }
    }
}

/// The structure log of a world.
pub(crate) struct StructureLog {
    /// The records of the segments kept, the oldest first.
    records: VecDeque<StructureRecord>,
    /// The removals among them, written a second time, the oldest first.
    removals: VecDeque<StructureRecord>,
    /// The segments kept, the oldest first.
    segments: VecDeque<Segment>,
    /// The segments of steps among them, the step under way included.
    steps: usize,
    /// The windows asked by the readers, in steps.
    windows: Vec<(LogReaderId, u32)>,
    /// The versions under this one are lost.
    lost_until: u64,
    /// The records written then let go, since the log was made.
    gone: u64,
    /// The applications too large for the bound, whose oldest records were never written.
    shortened: u64,
    /// The steps whose segment passed the bound alone, counted when each ends: the log is
    /// only read then, shared.
    oversized: AtomicU64,
    /// The records a loader made room for, not written yet.
    promised: usize,
    /// The removals a loader made room for in their ring, not written yet.
    promised_removals: usize,
    /// The segments the table keeps room for: those of the current window (the rule of the
    /// world and the readers living) and of the boundaries between its steps, never past what
    /// `ecs.log.max_bytes` holds; set when the log is made and when a reader widens or
    /// narrows the window, kept by `trim`, so that opening a step never allocates (`011-api-publique.md` precision 24 points 19 and 20).
    segment_room: usize,
    /// The bytes of the room of the ring the account holds now: one block.
    counted: usize,
    /// The memory account of the ring.
    account: MemoryAccount,
    /// The versions `any_in` and `read_since` read, for the tests of their cost.
    #[cfg(test)]
    reads: AtomicU64,
    /// Whether the memory refuses the room the log asks for, for the tests of a refusal.
    #[cfg(test)]
    refused: bool,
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
            removals: VecDeque::new(),
            segments: VecDeque::new(),
            steps: 0,
            windows: Vec::new(),
            lost_until: 0,
            gone: 0,
            shortened: 0,
            oversized: AtomicU64::new(0),
            promised: 0,
            promised_removals: 0,
            segment_room: 0,
            counted: 0,
            account,
            #[cfg(test)]
            reads: AtomicU64::new(0),
            #[cfg(test)]
            refused: false,
        };
        log.reserve_window(retained_ticks, max_bytes)?;
        Ok(log)
    }

    /// Sets the room of the table of segments to the current window, that of the rule of the
    /// world `retained_ticks` or the longer one a reader living asked for: the segments of its
    /// steps finished, of the step under way and of the one that opens before the oldest goes,
    /// one of the boundary before each and one after the last; never past the segments
    /// `max_bytes` holds. A room that grows is reserved now, `Full` when the memory refuses it,
    /// the room left as it was (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/003-architecture-crates-identites-et-stockage.md precision 25 point 34 (b)); one that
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

    /// The bytes of the room of the two rings and of the table of the segments.
    fn room(&self) -> usize {
        self.records
            .capacity()
            .saturating_add(self.removals.capacity())
            .saturating_mul(size_of::<StructureRecord>())
            .saturating_add(
                self.segments
                    .capacity()
                    .saturating_mul(size_of::<Segment>()),
            )
    }

    /// The records of the two rings: those the bound counts.
    fn kept(&self) -> usize {
        self.records.len().saturating_add(self.removals.len())
    }

    /// The bytes the bound counts: the records of the two rings and the table of their
    /// segments.
    fn bound_bytes(&self) -> u64 {
        bytes_of(self.kept(), RECORD_BYTES)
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
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 25 point 33 (c)). The room of the table follows the window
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
        self.windows.try_reserve(1).map_err(|_| EcsError::Full)?;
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
            .room_for_records(max_bytes)
            .saturating_sub(self.promised_removals);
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

    /// The records `max_bytes` holds past those the two rings keep, beside the table of the
    /// segments and the segment a batch may start.
    fn room_for_records(&self, max_bytes: u64) -> usize {
        self.most_records(max_bytes, self.segments.len().saturating_add(1))
            .saturating_sub(self.kept())
    }

    /// Makes room for a batch of `records` records that may all be removals — destructions,
    /// components removed —, each in both rings, without an allocation later: a loader before
    /// its batch, out of a frame (`World::reserve_log`); a batch of creations makes room in the
    /// first ring alone (`reserve`). The two promises together never pass the records
    /// `max_bytes` holds, each record of the batch counted twice. `Full` when the memory is
    /// refused, nothing promised then.
    pub(crate) fn reserve_with_removals(
        &mut self,
        records: usize,
        max_bytes: u64,
    ) -> Result<(), EcsError> {
        let free = self
            .room_for_records(max_bytes)
            .saturating_sub(self.promised.saturating_add(self.promised_removals));
        // The first ring first, a removal being one of its records; the second with what is
        // left.
        let changes = records.min(free);
        let removals = records.min(free - changes);
        let promised = self.promised.saturating_add(changes);
        let promised_removals = self.promised_removals.saturating_add(removals);
        let reserved = self
            .records
            .try_reserve_exact(promised)
            .and_then(|()| self.removals.try_reserve_exact(promised_removals))
            .and_then(|()| self.segments.try_reserve(1));
        // The room taken is counted, a refusal included.
        self.count();
        reserved.map_err(|_| EcsError::Full)?;
        // Written once all are made: a refusal promises nothing.
        self.promised = promised;
        self.promised_removals = promised_removals;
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
        self.bound_promises();
    }

    /// Each removal promised is also a record promised: when the promise of the first ring
    /// goes down, that of the second never stays above it.
    fn bound_promises(&mut self) {
        self.promised_removals = self.promised_removals.min(self.promised);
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
        if last_step.is_some_and(|last| {
            bytes_of(last.len.saturating_add(last.removals), RECORD_BYTES) > max_bytes
        }) {
            self.oversized.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// A step opens at `base`, after every version of the log: its segment starts, and the
    /// oldest segments past the window of steps finished or past `max_bytes` go, never the
    /// new one. When the memory refuses the place of the segment, the oldest goes for it; with
    /// none to go, the step has no segment: its records start one as they come.
    pub(crate) fn open_step(&mut self, base: u64, retained_ticks: u32, max_bytes: u64) {
        if self.reserve_segment().is_err() {
            self.drop_oldest();
        }
        if self.reserve_segment().is_ok() {
            self.segments.push_back(Segment {
                base,
                len: 0,
                removals: 0,
                step: true,
            });
            self.steps += 1;
        }
        let window = self.window(retained_ticks);
        while self.steps > window.saturating_add(1)
            || (self.bound_bytes() > max_bytes && self.segments.len() > 1)
        {
            self.drop_oldest();
        }
        self.count();
    }

    /// Makes the place of one segment more in the table, whose room (`segment_room`) holds it in
    /// the ordinary case. `Full` when the memory refuses it.
    fn reserve_segment(&mut self) -> Result<(), EcsError> {
        if self.segments.len() < self.segments.capacity() {
            return Ok(());
        }
        if self.refuses() {
            return Err(EcsError::Full);
        }
        self.segments.try_reserve(1).map_err(|_| EcsError::Full)
    }

    /// Writes `records` in the two rings at the node `node` of their segment, in one walk: each
    /// in the first, a removal in the second too; returns the count of the removals. `Full` when
    /// the memory refuses a place: the two rings then hold what they held.
    fn write_records(&mut self, records: &[StructureRecord], node: u32) -> Result<usize, EcsError> {
        let refuses = self.refuses();
        reserve_in(&mut self.records, records.len(), refuses)?;
        let held = (self.records.len(), self.removals.len());
        for record in records {
            let record = record.at_node(node);
            self.records.push_back(record);
            if is_removal(&record) {
                if let Err(refused) = reserve_in(&mut self.removals, 1, refuses) {
                    self.records.truncate(held.0);
                    self.removals.truncate(held.1);
                    return Err(refused);
                }
                self.removals.push_back(record);
            }
        }
        Ok(self.removals.len() - held.1)
    }

    /// Whether a test has the memory refuse all growth.
    fn refuses(&self) -> bool {
        #[cfg(test)]
        {
            self.refused
        }
        #[cfg(not(test))]
        false
    }

    /// Lets the oldest segment go: its versions are lost, its room kept.
    fn drop_oldest(&mut self) {
        let Some(oldest) = self.segments.pop_front() else {
            return;
        };
        if oldest.step {
            self.steps -= 1;
        }
        let cut = oldest.len.min(self.records.len());
        self.records.drain(..cut);
        self.let_go(cut);
        self.removals
            .drain(..oldest.removals.min(self.removals.len()));
        // A segment goes only while another is kept after it: the versions lost end where the
        // next starts, or later when a later cut said so; they never go back, so that a gap
        // once said is never withdrawn.
        let next = self.segments.front().map_or(oldest.base, |next| next.base);
        self.lost_until = self.lost_until.max(next);
    }

    /// Counts `cut` records let go, the oldest of the ring.
    fn let_go(&mut self, cut: usize) {
        self.gone = self.gone.saturating_add(count_of(cut));
    }

    /// Appends the records of one application, made at `version`: in the segment of the step
    /// (`bound` none); out of a step (`bound` given), in the segment of that version of the
    /// boundary, made when there is none, the bound held before they come: only the end of
    /// them it keeps, and room made by the oldest records first. Its removals are written a
    /// second time, in their ring. Returns whether `records` held a removal, kept or said lost
    /// in the gap: what the version of the last removal follows (`LastRemoval`). `Full`, none of
    /// them written, when the memory refuses their room: the caller says them lost. In a step the
    /// log is then as it was. Out of a step, the oldest records the bound let go for them are gone
    /// already, said lost to the readers by a gap: the room asked before they go would take the
    /// rings past the bound.
    pub(crate) fn append(
        &mut self,
        version: u64,
        records: &[StructureRecord],
        bound: Option<u64>,
    ) -> Result<bool, EcsError> {
        if records.is_empty() {
            return Ok(false);
        }
        // Out of a step the bound counts the removals before they come; in a step they are
        // counted as they are written, in one walk.
        let given = bound.map_or(0, |_| removals_in(records));
        let mut removals = given;
        let fits = self.segments.back().is_some_and(|last| match bound {
            None => version
                .checked_sub(last.base)
                .is_some_and(|node| u32::try_from(node).is_ok()),
            Some(_) => last.base == version && !last.step,
        });
        let mut records = records;
        if let Some(max_bytes) = bound {
            // Out of a step, only the end the bound keeps comes in, its removals counted twice:
            // the records before it are lost at once, their version said lost to the readers;
            // and the oldest records go before the new come, so that the rings never grow past
            // the bound.
            let segments = self.segments.len().saturating_add(usize::from(!fits));
            let most = self.most_records(max_bytes, segments);
            if records.len().saturating_add(removals) > most {
                let kept = tail_within(records, most);
                records = records.get(records.len() - kept..).unwrap_or_default();
                removals = removals_in(records);
                self.lost_until = self.lost_until.max(version.saturating_add(1));
                self.shortened = self.shortened.saturating_add(1);
            }
            let mark = if fits { 0 } else { size_of::<Segment>() };
            let incoming = bytes_of(records.len().saturating_add(removals), RECORD_BYTES)
                .saturating_add(bytes_of(1, mark));
            let bytes = max_bytes.saturating_sub(incoming);
            self.cut_oldest(CutLimits::bytes(bytes));
            if records.is_empty() {
                self.count();
                return Ok(given > 0);
            }
            self.make_room([records.len(), removals], bytes, most);
        }
        // The segment they start, put in the table once they are written: a refusal of the memory
        // leaves the log as it is here.
        let base = match self.segments.back() {
            Some(last) if fits => last.base,
            _ => version,
        };
        let node = t3dd_base::saturated_u32_of(version.saturating_sub(base));
        let place = if fits { Ok(()) } else { self.reserve_segment() };
        let written = match place.and_then(|()| self.write_records(records, node)) {
            Ok(written) => written,
            Err(refused) => {
                self.count();
                return Err(refused);
            }
        };
        if !fits {
            self.segments.push_back(Segment {
                base: version,
                len: 0,
                removals: 0,
                step: false,
            });
        }
        let Some(last) = self.segments.back_mut() else {
            return Ok(given > 0);
        };
        last.len = last.len.saturating_add(records.len());
        last.removals = last.removals.saturating_add(written);
        self.promised = self.promised.saturating_sub(records.len());
        self.promised_removals = self.promised_removals.saturating_sub(written);
        self.bound_promises();
        if let Some(max_bytes) = bound {
            self.cut_oldest(CutLimits::bytes(max_bytes));
        }
        self.count();
        Ok(given > 0 || written > 0)
    }

    /// Out of a step, before `incoming` records come in each ring, by its rank (`Ring::rank`):
    /// sets the room of the two rings, together within `most` records, and lets the oldest
    /// records go, within `bytes` too, until each ring holds its own in its room.
    ///
    /// No room goes under what comes and what is promised: what comes in a ring and the
    /// promise a loader made it past that (`promised`, `promised_removals`). Where the two
    /// together would pass the bound, what comes wins and the rest of the promise is withdrawn,
    /// as `bound_promises` does; the oldest records go for the rest. A ring that needs more
    /// doubles (`RING_GROWTH`), up to the bound less what the other must take: a long run of
    /// changes at the boundary moves the rings a logarithmic count of times. It takes the room
    /// the other holds past its own needs only when that room makes a whole doubling, never a
    /// record at a time; and when it cannot even take what comes, the other keeps only what
    /// comes in it and its promise. Once a long run of one kind of change has cut the records
    /// of the other kind, the log so keeps about the whole bound in records. Past the bound
    /// still (a step too large, a bound lowered), the ring that does not grow gives back down
    /// to its needs, or to what the other leaves.
    fn make_room(&mut self, incoming: [usize; Ring::COUNT], bytes: u64, most: usize) {
        let (changes, removals) = (Ring::Changes.rank(), Ring::Removals.rank());
        // The promise that outlives this append, withdrawn first in the ring of the removals
        // where it would pass the bound beside what comes.
        let mut survives = [0; Ring::COUNT];
        survives[changes] = self.promised.saturating_sub(incoming[changes]);
        survives[removals] = self.promised_removals.saturating_sub(incoming[removals]);
        let mut over = incoming[changes]
            .saturating_add(incoming[removals])
            .saturating_add(survives[changes])
            .saturating_add(survives[removals])
            .saturating_sub(most);
        for at in [removals, changes] {
            let withdrawn = over.min(survives[at]);
            survives[at] -= withdrawn;
            over -= withdrawn;
        }
        let least: [usize; Ring::COUNT] =
            core::array::from_fn(|at| incoming[at].saturating_add(survives[at]));
        self.promised = self.promised.min(least[changes]);
        self.promised_removals = self.promised_removals.min(least[removals]);
        self.bound_promises();
        let mut lens = [0; Ring::COUNT];
        let mut room = [0; Ring::COUNT];
        for ring in Ring::ALL {
            let records = self.ring(ring);
            lens[ring.rank()] = records.len();
            room[ring.rank()] = records.capacity();
        }
        let need: [usize; Ring::COUNT] =
            core::array::from_fn(|at| lens[at].saturating_add(least[at]));
        let mut grows = [false; Ring::COUNT];
        for (ring, other) in Ring::ALL
            .iter()
            .map(|ring| (ring.rank(), ring.other().rank()))
        {
            if need[ring] <= room[ring] {
                continue;
            }
            grows[ring] = true;
            let want = room[ring]
                .saturating_mul(RING_GROWTH)
                .min(most.saturating_sub(least[other]))
                .max(need[ring]);
            let free = most.saturating_sub(room[other]);
            if want > free {
                if most.saturating_sub(need[other]) >= want {
                    // The room the other holds past its needs makes the whole doubling.
                    room[other] = most - want;
                } else if free < least[ring] {
                    // This ring cannot even take what comes: the other keeps only its own.
                    room[other] = most.saturating_sub(want).max(least[other]);
                }
            }
            room[ring] = room[ring].max(want.min(most.saturating_sub(room[other])));
        }
        for (ring, other) in Ring::ALL
            .iter()
            .rev()
            .map(|ring| (ring.rank(), ring.other().rank()))
        {
            if !grows[ring] && room[ring].saturating_add(room[other]) > most {
                room[ring] = room[ring].min(need[ring].max(most.saturating_sub(room[other])));
            }
        }
        self.cut_oldest(CutLimits {
            bytes,
            records: core::array::from_fn(|at| room[at].saturating_sub(least[at])),
        });
        if self.refuses() {
            return;
        }
        set_room(&mut self.records, room[changes]);
        set_room(&mut self.removals, room[removals]);
    }

    /// Out of a step: the oldest segments past `limits` go, but the segment of the last step
    /// and the last segment, which lose only the oldest records the limits ask for: a step that
    /// passed the bound alone keeps its newest records for the readers of the boundary.
    fn cut_oldest(&mut self, limits: CutLimits) {
        loop {
            let over = self.bound_bytes().saturating_sub(limits.bytes);
            let over_changes = self
                .records
                .len()
                .saturating_sub(limits.records[Ring::Changes.rank()]);
            let over_removals = self
                .removals
                .len()
                .saturating_sub(limits.records[Ring::Removals.rank()]);
            if over == 0 && over_changes == 0 && over_removals == 0 {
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
            // The oldest records the limits ask for, in one cut, a removal freeing its second
            // record too: the versions of a segment only grow, so the last one cut is the
            // newest lost. The removals among them are the first ones of their ring. A record
            // cut frees at most two records, one of each ring: the first `least` go whatever
            // they are, read once in a tight pass for the count of their removals; the rest is
            // read one by one, until the cut frees enough.
            let len = segment.len.min(self.records.len());
            let least = usize::try_from(over.div_ceil(bytes_of(Ring::COUNT, RECORD_BYTES)))
                .unwrap_or(usize::MAX)
                .max(over_changes)
                .max(over_removals)
                .min(len);
            let mut cut_removals = self
                .records
                .range(..least)
                .filter(|record| is_removal(record))
                .count();
            let mut cut = least;
            let mut freed = bytes_of(least.saturating_add(cut_removals), RECORD_BYTES);
            for record in self.records.range(least..len) {
                if freed >= over && cut_removals >= over_removals {
                    break;
                }
                let removal = usize::from(is_removal(record));
                freed = freed.saturating_add(bytes_of(1 + removal, RECORD_BYTES));
                cut += 1;
                cut_removals += removal;
            }
            let cut_removals = cut_removals.min(segment.removals);
            let Some(newest) = cut.checked_sub(1).and_then(|last| self.records.get(last)) else {
                return;
            };
            let version = segment.version_of(newest);
            self.records.drain(..cut);
            self.removals.drain(..cut_removals);
            segment.len -= cut;
            segment.removals -= cut_removals;
            self.let_go(cut);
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

    /// The mark of a reader that read every record up to now and knows `refused` applications
    /// the log did not take.
    pub(crate) fn mark(&self, refused: u64) -> LogMark {
        LogMark {
            records: self.gone.saturating_add(count_of(self.records.len())),
            shortened: self.shortened,
            refused,
        }
    }

    /// Calls `f` with each record written since `mark`, in the order of the log, with its
    /// version, until `f` answers `false`. Whether records given to the log since were lost:
    /// let go before they were read, or never written. The first segment is found from the
    /// newest: the cost is the records given and the segments they are in, whatever was read
    /// before.
    pub(crate) fn read_past(
        &self,
        mark: LogMark,
        f: &mut dyn FnMut(WorldVersion, &StructureRecord) -> bool,
    ) -> bool {
        let lost = mark.records < self.gone || mark.shortened < self.shortened;
        let first = usize::try_from(mark.records.saturating_sub(self.gone)).unwrap_or(usize::MAX);
        let mut start = self.segments.len();
        let mut begin = self.records.len();
        for segment in self.segments.iter().rev() {
            if begin <= first {
                break;
            }
            start -= 1;
            begin = begin.saturating_sub(segment.len);
        }
        for segment in self.segments.range(start..) {
            let end = begin.saturating_add(segment.len);
            for record in self.records.range(first.max(begin)..end) {
                if !f(WorldVersion(segment.version_of(record)), record) {
                    return lost;
                }
            }
            begin = end;
        }
        lost
    }

    /// One of the two rings.
    fn ring(&self, ring: Ring) -> &VecDeque<StructureRecord> {
        match ring {
            Ring::Changes => &self.records,
            Ring::Removals => &self.removals,
        }
    }

    /// The rank in `ring` of the first record of `segment`, whose first record there is at
    /// `first`, made after `since`: `first` when the segment starts after `since`, its end
    /// when its last record is at or before it (a reader that reads at each step), else a
    /// search by halves, as the versions of a segment only grow.
    fn first_after(&self, ring: Ring, segment: &Segment, first: usize, since: u64) -> usize {
        let records = self.ring(ring);
        let mut low = first;
        let mut high = first.saturating_add(segment.len_in(ring));
        if segment.base > since || low == high {
            return low;
        }
        // Counted for the test of the cost of `read_since`.
        #[cfg(test)]
        self.reads.fetch_add(1, Ordering::Relaxed);
        let last = records.get(high - 1);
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
            match records.get(middle) {
                Some(record) if segment.version_of(record) <= since => low = middle + 1,
                _ => high = middle,
            }
        }
        low
    }

    /// Calls `f` with each record of `ring` made after `since` — every record, or the removals
    /// alone (an entity destroyed, a component removed) —, in the order of the log, with its
    /// version; says the gap when versions after `since` are lost. The segment that may hold the
    /// first record after `since` is found by halves among the bases of the segments, that
    /// record by halves in it (the bases of the segments and the versions of a segment only
    /// grow): the cost is the records given and the segments they are in, plus two searches by
    /// halves, never a walk of the records at or before `since`; in the ring of the removals,
    /// the creations, the additions and the links after `since` cost nothing. The world reads
    /// so every record or the removals after a version; a page that stops reads through
    /// `read_from_while`.
    pub(crate) fn read_since(
        &self,
        ring: Ring,
        since: WorldVersion,
        f: &mut dyn FnMut(WorldVersion, &StructureRecord),
    ) -> LogRead {
        self.read_ring_while(
            ring,
            LogPosition {
                version: since.next(),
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
        self.read_ring_while(Ring::Changes, at, f)
    }

    /// `read_from_while` in `ring`. Generic, and private, so that the reader that never stops
    /// (`read_since`) has its answer `true` folded into the walk: one call through `f` a record,
    /// not two.
    fn read_ring_while<F>(&self, ring: Ring, at: LogPosition, f: &mut F) -> LogRead
    where
        F: FnMut(WorldVersion, &StructureRecord) -> bool + ?Sized,
    {
        let mut read = LogRead::default();
        let first_wanted = at.version.0;
        if first_wanted < self.lost_until {
            read.gap = Some(VersionRange {
                start: WorldVersion(first_wanted),
                end: WorldVersion(self.lost_until),
            });
        }
        let records = self.ring(ring);
        let start = self.first_segment(first_wanted);
        // The records of the segments read are the last ones of the ring.
        let after: usize = self
            .segments
            .range(start..)
            .map(|segment| segment.len_in(ring))
            .sum();
        let mut first = records.len().saturating_sub(after);
        // Only the first segment read may hold records before the position: the first record of
        // its version, then `at.rank` further when they all are of that version (the records of
        // one version are side by side), else the first record of a later version.
        let from = self.segments.get(start).map_or(first, |segment| {
            let of_version = match first_wanted.checked_sub(1) {
                Some(since) => self.first_after(ring, segment, first, since),
                None => first,
            };
            let rank = usize::try_from(at.rank).unwrap_or(usize::MAX);
            let end = first.saturating_add(segment.len_in(ring));
            let jumped = of_version.saturating_add(rank);
            let within = rank == 0
                || (jumped <= end
                    && records
                        .get(jumped - 1)
                        .is_some_and(|record| segment.version_of(record) == first_wanted));
            if within {
                jumped
            } else {
                self.first_after(ring, segment, first, first_wanted)
            }
        });
        for segment in self.segments.range(start..) {
            let end = first.saturating_add(segment.len_in(ring));
            for record in records.range(first.max(from)..end) {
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

    /// At most how many removals the log holds after `since`, and whether it keeps every
    /// version after it: the removals of the segments that may hold a version after `since`,
    /// summed from their counts (the segment that holds `since + 1`, or the last one that starts
    /// before it, counts whole: a bound from above), and whether `since + 1` is at or past the
    /// versions lost. No record is read: the cost is the segments after `since`.
    pub(crate) fn removals_after(&self, since: WorldVersion) -> (usize, bool) {
        let first_wanted = since.next().0;
        let count = self
            .segments
            .range(self.first_segment(first_wanted)..)
            .fold(0_usize, |count, segment| {
                count.saturating_add(segment.len_in(Ring::Removals))
            });
        (count, first_wanted >= self.lost_until)
    }

    /// The first segment that may hold a record at or after the version `first_wanted`: a
    /// segment whose next starts at or before it holds nothing new, so the last one that starts
    /// at or before it, or the first.
    fn first_segment(&self, first_wanted: u64) -> usize {
        self.segments
            .partition_point(|segment| segment.base <= first_wanted)
            .saturating_sub(1)
    }

    /// Writes every record kept again at the new key of its type (`World::rekey`), in place:
    /// the versions, the segments and the windows of the readers stay, so that a reader reads
    /// after the new keys what it would have read before, at them, without a gap. A record of a
    /// type the new keys forget is kept and names no type. The removals are written again with
    /// them, counted once. Returns the records written, and those of them that lost their type.
    /// Linear in the records kept; nothing allocated, nothing that can fail.
    pub(crate) fn rekey(&mut self, map: &KeyMap) -> (u64, u64) {
        let mut untyped = 0_u64;
        for record in self.records.iter_mut() {
            let rekeyed = record.rekeyed(map);
            untyped += u64::from(record.key().is_some() && rekeyed.key().is_none());
            *record = rekeyed;
        }
        for removal in self.removals.iter_mut() {
            *removal = removal.rekeyed(map);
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

    /// The bytes the log holds: the room of its rings and of its table.
    pub(crate) fn held(&self) -> u64 {
        u64::try_from(self.room()).unwrap_or(u64::MAX)
    }

    /// Gives back the room of the rings and of the table past what they hold, the room made for
    /// a loader with it; returns the bytes given back. Out of a frame (`World::trim`).
    pub(crate) fn trim(&mut self, gone: &mut RoomToFree) -> u64 {
        let before = self.room();
        gone.shrink_queue(&mut self.records, 0);
        gone.shrink_queue(&mut self.removals, 0);
        // The room of the window stays, and never less than the segments held and those the
        // next step adds before the oldest go: a step opened after a trim allocates nothing,
        // even when the window was narrowed and is still full of the wider one.
        let segments = self
            .segment_room
            .max(self.segments.len().saturating_add(NEXT_STEP_SEGMENTS));
        gone.shrink_queue(&mut self.segments, segments);
        gone.shrink(&mut self.windows, 0);
        self.promised = 0;
        self.promised_removals = 0;
        self.count();
        let given = u64::try_from(before.saturating_sub(self.room())).unwrap_or(u64::MAX);
        gone.count_until_freed(self.account, given);
        given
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
    use crate::test_support::step_versions;

    use t3dd_base::test_support::Outcome;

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

    fn log(name: &'static str) -> Outcome<StructureLog> {
        Ok(StructureLog::new(
            t3dd_alloc::declare_account(name)?,
            FEWEST_STEPS,
            u64::MAX,
        )?)
    }

    /// The memory that refuses the room of the records refuses them whole, in a step and out of
    /// one, the log as it was: nothing stops, and the log takes the next ones once it has room.
    #[test]
    fn records_the_memory_refuses_leave_the_log_whole() -> Outcome {
        let removal = StructureRecord::new(EntityHandle::DANGLING, None, StructureKind::Destroy, 0);
        for bound in [None, Some(u64::MAX)] {
            let mut log = log("test.ecs.log.refused")?;
            log.open_step(10, 2, u64::MAX);
            log.append(11, &[removal], None)?;
            log.refused = true;
            let many = vec![removal; log.records.capacity() + 1];
            assert_eq!(log.append(12, &many, bound), Err(EcsError::Full));
            assert_eq!((log.records.len(), log.removals.len()), (1, 1));
            assert!(!log.any_in(step_versions(12, 1)));
            log.refused = false;
            assert_eq!(log.append(12, &many, bound), Ok(true));
            assert_eq!(log.removals.len(), many.len() + 1);
        }
        Ok(())
    }

    /// A reader goes on from its mark at one version: each record once, a loss said once, and one
    /// of records it had read already never.
    #[test]
    fn a_mark_reads_each_record_once_and_says_a_loss_once() -> Outcome {
        let mut log = log("test.ecs.log.mark")?;
        let bound = Some(bytes_of(4, RECORD_BYTES) + bytes_of(1, size_of::<Segment>()));
        let mut mark = LogMark::default();
        let mut read = |log: &StructureLog| {
            let mut records = 0;
            let lost = log.read_past(mark, &mut |version, _| {
                assert_eq!(version.0, 7);
                records += 1;
                true
            });
            mark = log.mark(0);
            (records, lost)
        };
        log.append(7, &[record(); 4], bound)?;
        assert_eq!(read(&log), (4, false));
        // The records read make room for these.
        log.append(7, &[record(); 3], bound)?;
        assert_eq!(read(&log), (3, false));
        // Two applications, the first let go in part before it is read.
        log.append(7, &[record(); 3], bound)?;
        log.append(7, &[record(); 3], bound)?;
        assert_eq!(read(&log), (4, true));
        assert_eq!(read(&log), (0, false));
        // One larger than the bound: its oldest records never written.
        log.append(7, &[record(); 5], bound)?;
        assert_eq!(read(&log), (4, true));
        log.append(7, &[record()], bound)?;
        assert_eq!(read(&log), (1, false));
        Ok(())
    }

    /// A removal whose ring the memory refuses to grow, met once records are written already:
    /// they are taken back from both rings.
    #[test]
    fn a_removal_the_memory_refuses_takes_back_the_records_written() -> Outcome {
        let mut log = log("test.ecs.log.refused_removal")?;
        log.open_step(10, 2, u64::MAX);
        log.append(11, &[record()], None)?;
        log.records.reserve(100);
        log.refused = true;
        assert_eq!(log.removals.capacity(), 0);
        assert_eq!(log.append(12, &mixed(6, 0, 3), None), Err(EcsError::Full));
        assert_eq!((log.records.len(), log.removals.len()), (1, 0));
        assert!(!log.any_in(step_versions(12, 1)));
        log.refused = false;
        assert_eq!(log.append(12, &mixed(6, 0, 3), None), Ok(true));
        Ok(())
    }

    /// A step opens whatever the memory refuses: the oldest segment gives its place, its versions
    /// lost.
    #[test]
    fn a_step_opens_in_the_place_of_the_oldest_when_the_memory_refuses() -> Outcome {
        let mut log = log("test.ecs.log.refused_step")?;
        log.refused = true;
        let most = u64::try_from(log.segments.capacity())?;
        for step in 0..=most {
            log.open_step(step * 10, MOST_STEPS, u64::MAX);
        }
        assert_eq!(u64::try_from(log.segments.len())?, most);
        assert_eq!(log.steps, log.segments.len());
        assert_eq!(log.lost_until, 10);
        log.refused = false;
        log.append(most * 10, &[record()], None)?;
        Ok(())
    }

    #[test]
    fn a_step_reader_reads_everything_an_old_reader_a_gap() -> Outcome {
        let mut log = log("test.ecs.log")?;
        // Three steps of ten nodes, a window of two steps, a tiny bound of bytes.
        for step in 0..3_u64 {
            let base = step * 10;
            log.open_step(base, 2, 16);
            log.append(base + 4, &[record(); 3], None)?;
            log.end_step(16);
        }
        let mut seen = Vec::new();
        let read = log.read_since(Ring::Changes, WorldVersion(19), &mut |version, _| {
            seen.push(version.0)
        });
        assert_eq!(seen, [24, 24, 24]);
        assert_eq!(read.gap, None);
        let read = log.read_since(Ring::Changes, WorldVersion(0), &mut |_, _| {});
        assert_eq!(read.gap, Some(step_versions(1, 19)));
        assert!(log.any_in(step_versions(20, 10)));
        assert!(!log.any_in(step_versions(25, 5)));
        // Each step passed the bound alone, counted once when it ended.
        assert_eq!(log.oversized(), 3);
        Ok(())
    }

    /// The removals after a version are counted from the segments, never from a record read:
    /// the segment that holds the version counts whole, a bound from above; a version the log
    /// lost says so, as a read of the log would.
    #[test]
    fn the_log_counts_its_removals_and_says_its_gap() -> Outcome {
        let mut log = log("test.ecs.log.removals_after")?;
        let removal = StructureRecord::new(EntityHandle::DANGLING, None, StructureKind::Destroy, 0);
        // Two removals in the step from 10, three and a creation in the step from 20.
        log.open_step(10, 2, u64::MAX);
        log.append(12, &[removal; 2], None)?;
        log.open_step(20, 2, u64::MAX);
        log.append(24, &[removal, record(), removal, removal], None)?;
        taken_reads(&log);
        assert_eq!(log.removals_after(WorldVersion(9)), (5, true));
        assert_eq!(log.removals_after(WorldVersion(19)), (3, true));
        // Inside the step from 20: counted whole.
        assert_eq!(log.removals_after(WorldVersion(22)), (3, true));
        assert_eq!(log.removals_after(WorldVersion(24)), (3, true));
        assert_eq!(taken_reads(&log), 0, "no record read");
        // A window of two steps: the step from 10 goes, its versions lost.
        log.open_step(30, 2, u64::MAX);
        log.open_step(40, 2, u64::MAX);
        for (since, kept) in [(9, false), (18, false), (19, true), (25, true)] {
            assert_eq!(
                log.removals_after(WorldVersion(since)).1,
                kept,
                "after {since}"
            );
            let read = log.read_since(Ring::Removals, WorldVersion(since), &mut |_, _| {});
            assert_eq!(read.gap.is_none(), kept, "the gap of a read after {since}");
        }
        assert_eq!(log.removals_after(WorldVersion(9)).0, 3);
        Ok(())
    }

    #[test]
    fn out_of_a_step_the_bound_holds_record_by_record() -> Outcome {
        let mut log = log("test.ecs.log.bound")?;
        // Four records and the mark of their segment.
        let bound = bytes_of(4, RECORD_BYTES) + bytes_of(1, size_of::<Segment>());
        for _ in 0..10 {
            log.append(7, &[record(); 2], Some(bound))?;
        }
        let read = log.read_since(Ring::Changes, WorldVersion(6), &mut |_, _| {});
        assert_eq!(read.records, 4);
        assert_eq!(read.gap, Some(step_versions(7, 1)));
        Ok(())
    }

    #[test]
    fn the_boundary_has_a_segment_of_its_own() -> Outcome {
        let mut log = log("test.ecs.log.boundary")?;
        log.open_step(10, 2, u64::MAX);
        log.append(12, &[record()], None)?;
        // The step ends at 14: a change of the boundary, then the next step after it.
        log.append(14, &[record()], Some(u64::MAX))?;
        log.append(14, &[record()], Some(u64::MAX))?;
        log.open_step(15, 2, u64::MAX);
        log.append(16, &[record()], None)?;
        let mut seen = Vec::new();
        log.read_since(Ring::Changes, WorldVersion(13), &mut |version, _| {
            seen.push(version.0)
        });
        assert_eq!(seen, [14, 14, 16]);
        assert!(!log.any_in(step_versions(15, 0)));
        assert!(log.any_in(step_versions(15, 4)));
        assert!(log.any_in(step_versions(14, 1)));
        // A window of two steps finished: the first step goes, the boundary after it stays
        // with the step it comes before.
        log.open_step(20, 2, u64::MAX);
        log.open_step(25, 2, u64::MAX);
        let read = log.read_since(Ring::Changes, WorldVersion(13), &mut |_, _| {});
        assert_eq!((read.gap, read.records), (None, 3));
        // One step more: the boundary and the step 15 go; the gap ends where the log starts.
        log.open_step(30, 2, u64::MAX);
        let read = log.read_since(Ring::Changes, WorldVersion(13), &mut |_, _| {});
        assert_eq!((read.gap, read.records), (Some(step_versions(14, 6)), 0));
        Ok(())
    }

    #[test]
    fn any_in_stops_at_the_first_record_older_than_the_step() -> Outcome {
        let mut log = log("test.ecs.log.cost")?;
        // A step of 200 000 records, then a step of none: one version read.
        log.open_step(10, 2, u64::MAX);
        for _ in 0..200 {
            log.append(12, &[record(); 1000], None)?;
        }
        log.open_step(20, 2, u64::MAX);
        taken_reads(&log);
        assert!(!log.any_in(step_versions(20, 5)));
        assert_eq!(taken_reads(&log), 1);
        // Records at or past the end of the range are skipped, the first one under it answers.
        log.append(22, &[record(); 3], None)?;
        assert!(log.any_in(step_versions(20, 5)));
        assert_eq!(taken_reads(&log), 1);
        assert!(!log.any_in(step_versions(15, 5)));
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

    /// The records `read_since` gives after `since` in `ring`, each with its version, and what
    /// it found.
    fn read_ring(
        log: &StructureLog,
        ring: Ring,
        since: u64,
    ) -> (Vec<(u64, StructureRecord)>, LogRead) {
        let mut seen = Vec::new();
        let read = log.read_since(ring, WorldVersion(since), &mut |version, record| {
            seen.push((version.0, *record));
        });
        (seen, read)
    }

    /// `count` records told apart by the index of their entity, from `from`, so that the order
    /// shows.
    fn numbered(count: usize, from: usize) -> Vec<StructureRecord> {
        (from..from + count)
            .map(|position| {
                let index = t3dd_base::saturated_u32(position);
                record_of(EntityHandle::first_of(index))
            })
            .collect()
    }

    #[test]
    fn read_since_gives_what_a_walk_of_every_record_gives() -> Outcome {
        let mut log = log("test.ecs.log.read_order")?;
        // A boundary before any step, a step of several versions, an empty step, the boundary
        // after it, then a step of one version.
        log.append(3, &numbered(2, 0), Some(u64::MAX))?;
        log.open_step(10, 2, u64::MAX);
        for node in 0..20_u64 {
            let at = usize::try_from(node).unwrap_or(usize::MAX);
            log.append(10 + 2 * node, &numbered(3, 10 * at), None)?;
        }
        log.open_step(60, 2, u64::MAX);
        log.append(70, &numbered(4, 500), Some(u64::MAX))?;
        log.open_step(80, 2, u64::MAX);
        log.append(85, &numbered(5, 600), None)?;
        // Before everything, at a record, between two records of a step, at the end of a
        // segment, in the holes between the segments, at the last record, after everything.
        for since in [0, 2, 3, 9, 10, 25, 28, 48, 49, 55, 60, 69, 70, 84, 85, 1000] {
            let (seen, read) = read_ring(&log, Ring::Changes, since);
            let walked = walked_since(&log, since);
            assert_eq!(seen, walked, "since {since}");
            assert_eq!(read.records, u64::try_from(walked.len())?);
            assert_eq!(read.gap, None);
        }
        // Once the oldest segments go, the gap and the records are those of the walk too.
        log.open_step(90, 2, u64::MAX);
        log.open_step(95, 2, u64::MAX);
        for since in [0, 20, 69, 84, 90] {
            let (seen, read) = read_ring(&log, Ring::Changes, since);
            assert_eq!(seen, walked_since(&log, since), "since {since}");
            let lost = (since + 1 < log.lost_until)
                .then(|| step_versions(since + 1, log.lost_until - since - 1));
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
            log.append(10 + node, &[record(); PER_VERSION], None)?;
        }
        log.open_step(2000, 2, u64::MAX);
        log.append(2001, &[record(); 3], None)?;
        let big = usize::try_from(VERSIONS)? * PER_VERSION;
        // From the middle of the large segment: its last record, then a search by halves.
        taken_reads(&log);
        let mut versions = Vec::new();
        let read = log.read_since(Ring::Changes, WorldVersion(1008), &mut |version, _| {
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
        let read = log.read_since(Ring::Changes, WorldVersion(2001), &mut |_, _| {});
        assert_eq!(read.records, 0);
        assert_eq!(taken_reads(&log), 1);
        // In the hole between the two steps: the last record of the large segment, no search,
        // then the records given.
        let read = log.read_since(Ring::Changes, WorldVersion(1500), &mut |_, _| {});
        assert_eq!(read.records, 3);
        assert_eq!(taken_reads(&log), 1 + read.records);
        // A read allocates nothing.
        let allocations = t3dd_base::test_support::allocations_of!(|| {
            log.read_since(Ring::Changes, WorldVersion(1008), &mut |_, _| {});
        });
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
            log.append(10, &vec![record(); older], None)?;
            log.append(11, &[record()], None)?;
            taken_reads(&log);
            let (seen, read) = read_ring(&log, Ring::Changes, 10);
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
    /// (`013-surface-de-commande.md` precision 25 point 33 (c)).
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
                setting: EcsLogSettings::RETAINED_TICKS_NAME,
                value: BoundValue::Whole(u64::from(past)),
                // The range admitted: 0 withdraws a request, 1 is taken.
                min: BoundValue::Whole(u64::from(u32::MIN)),
                max: BoundValue::Whole(u64::from(MOST_STEPS)),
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
        // The trim frees nothing itself: the table of the segments leaves whole, and the account
        // counts what it gave up until it is freed apart.
        let counted = log.account.stats().reserved_bytes;
        let mut gone = RoomToFree::default();
        let mut given = 0;
        let trimmed = allocation_counter::measure(|| given = log.trim(&mut gone));
        assert!(given > 0);
        assert!(
            trimmed.bytes_current >= 0,
            "{} bytes freed",
            trimmed.bytes_current
        );
        assert_eq!(log.account.stats().reserved_bytes, counted);
        drop(gone);
        assert_eq!(log.account.stats().reserved_bytes, counted - given);
        log.append(u64::from(wide), &[record()], Some(u64::MAX))?;
        let next = u64::from(wide).saturating_add(1);
        let allocations = t3dd_base::test_support::allocations_of!(|| {
            log.open_step(next, FEWEST_STEPS, u64::MAX);
        });
        assert_eq!(allocations, 0);
        Ok(())
    }

    /// `count` records told apart by the index of their entity, from `from`, one destruction
    /// in every `every`, the others creations.
    fn mixed(count: usize, from: usize, every: usize) -> Vec<StructureRecord> {
        (from..from + count)
            .map(|position| {
                let entity = EntityHandle::first_of(t3dd_base::saturated_u32(position));
                let kind = if position % every == 0 {
                    StructureKind::Destroy
                } else {
                    StructureKind::Create
                };
                StructureRecord::new(entity, None, kind, 0)
            })
            .collect()
    }

    /// The removals among the records `read_since` gives after `since`.
    fn removals_read(log: &StructureLog, since: u64) -> Vec<(u64, StructureRecord)> {
        let mut found = read_ring(log, Ring::Changes, since).0;
        found.retain(|(_, record)| is_removal(record));
        found
    }

    /// The ring of the removals holds the removals of the records of `log`, segment by segment,
    /// and gives after each of `sinces` what a walk of every record gives, with the same gap.
    fn check_removals(log: &StructureLog, sinces: &[u64]) {
        let counted: usize = log.segments.iter().map(|segment| segment.removals).sum();
        assert_eq!(counted, log.removals.len(), "the removals of the segments");
        for &since in sinces {
            let (seen, read) = read_ring(log, Ring::Removals, since);
            assert_eq!(seen, removals_read(log, since), "since {since}");
            assert_eq!(read.records, u64::try_from(seen.len()).unwrap_or(u64::MAX));
            assert_eq!(
                read.gap,
                read_ring(log, Ring::Changes, since).1.gap,
                "since {since}"
            );
        }
    }

    /// The ring of the removals holds the removals of the records, segment by segment, the
    /// same gap said: in steps, at the boundaries, when the oldest segments go and when the
    /// bound cuts records out of a step.
    #[test]
    fn the_removals_follow_the_records() -> Outcome {
        let mut log = log("test.ecs.log.removals")?;
        let sinces = [0, 2, 3, 10, 12, 25, 40, 59, 60, 69, 70, 80, 1000];
        log.append(3, &mixed(6, 0, 3), Some(u64::MAX))?;
        log.open_step(10, 2, u64::MAX);
        for node in 0..20_usize {
            let version = 10 + 2 * u64::try_from(node)?;
            log.append(version, &mixed(5, 10 * node, 2 + node % 3), None)?;
        }
        // A step of creations alone: its segment holds no removal.
        log.open_step(60, 2, u64::MAX);
        log.append(61, &mixed(4, 400, usize::MAX), None)?;
        log.append(70, &mixed(4, 500, 1), Some(u64::MAX))?;
        check_removals(&log, &sinces);
        // The oldest segments go.
        log.open_step(80, 2, u64::MAX);
        log.open_step(90, 2, u64::MAX);
        check_removals(&log, &sinces);
        // Out of a step, a bound of a few records: the oldest records go with their removals,
        // and a batch past it keeps only its end, its removals counted twice.
        let bound = bytes_of(6, RECORD_BYTES) + bytes_of(2, size_of::<Segment>());
        log.append(95, &mixed(3, 700, 2), Some(bound))?;
        check_removals(&log, &sinces);
        assert!(log.bound_bytes() <= bound);
        log.append(96, &mixed(9, 800, 2), Some(bound))?;
        check_removals(&log, &[0, 94, 95, 96]);
        assert!(log.bound_bytes() <= bound);
        let (seen, read) = read_ring(&log, Ring::Removals, 95);
        assert!(!seen.is_empty());
        assert_eq!(read.gap, Some(step_versions(96, 1)));
        Ok(())
    }

    /// Out of a step, a burst of creations fills the first ring to the bound, then destructions
    /// come: the room of the two rings together never passes `ecs.log.max_bytes`, the first
    /// ring giving back what the second needs. The room of the table of the segments, made for
    /// the window when the log is made, comes on top, as it did before the second ring.
    #[test]
    fn the_two_rings_hold_no_more_than_the_bound_out_of_a_step() -> Outcome {
        let max_bytes = bytes_of(4096, RECORD_BYTES);
        let mut log = StructureLog::new(
            t3dd_alloc::declare_account("test.ecs.log.two_rings")?,
            FEWEST_STEPS,
            max_bytes,
        )?;
        // The bound, and the room of the table of the segments.
        let most = |log: &StructureLog| {
            max_bytes.saturating_add(bytes_of(log.segments.capacity(), size_of::<Segment>()))
        };
        for batch in 0..64 {
            log.append(1, &mixed(128, 128 * batch, usize::MAX), Some(max_bytes))?;
        }
        assert!(log.held() <= most(&log), "{} bytes", log.held());
        for batch in 0..64 {
            log.append(2, &mixed(128, 10_000 + 128 * batch, 1), Some(max_bytes))?;
            assert!(log.held() <= most(&log), "{} bytes", log.held());
        }
        // The rings still say what they keep.
        check_removals(&log, &[0, 1, 2]);
        Ok(())
    }

    /// The moves of the rings, out of a step at the bound, while `run` appends each its
    /// records at the same version of the boundary: the allocations counted, each move of a
    /// ring one of them; the room held checked after each.
    fn moves_of(
        log: &mut StructureLog,
        run: usize,
        records: &[StructureRecord],
        max_bytes: u64,
    ) -> u64 {
        let table = bytes_of(log.segments.capacity(), size_of::<Segment>());
        let mut held_most = 0_u64;
        let moves = t3dd_base::test_support::allocations_of!(|| {
            for _ in 0..run {
                assert!(log.append(1, records, Some(max_bytes)).is_ok());
                held_most = held_most.max(log.held());
            }
        });
        assert!(held_most <= max_bytes + table, "{held_most} bytes");
        moves
    }

    /// Out of a step at the bound, a long run of destructions of one record each, then a long
    /// run of creations alone, moves the rings a logarithmic count of times, never once per
    /// change: a ring that grows doubles, the other gives its room back only once per doubling,
    /// and a ring that takes nothing keeps its room.
    #[test]
    fn a_long_run_at_the_bound_moves_the_rings_a_logarithmic_count_of_times() -> Outcome {
        const RUN: usize = 100_000;
        const MOST: usize = 4096;
        let max_bytes = bytes_of(MOST, RECORD_BYTES);
        let mut log = StructureLog::new(
            t3dd_alloc::declare_account("test.ecs.log.moves")?,
            FEWEST_STEPS,
            max_bytes,
        )?;
        // Each ring moves once per doubling up to the bound, log2 of it, and gives its room back
        // at most once per doubling of the other: twice that for each of the two rings.
        let logarithmic = 4 * u64::from(MOST.ilog2());
        let destroyed = mixed(1, 0, 1);
        let moves = moves_of(&mut log, RUN, &destroyed, max_bytes);
        assert!(moves <= logarithmic, "{moves} moves for the destructions");
        let born = mixed(1, 1, usize::MAX);
        let moves = moves_of(&mut log, RUN, &born, max_bytes);
        assert!(moves <= logarithmic, "{moves} moves for the creations");
        // The destructions cut, the creations hold about the whole bound: the ring of every
        // record took the room of the other by whole doublings.
        let records = log.kept();
        assert!(
            records >= MOST - MOST / 8,
            "{records} records kept of {MOST}"
        );
        // The rings still say what they keep.
        check_removals(&log, &[0, 1]);
        Ok(())
    }

    /// A loader promises half the bound to a batch of removals, then creations come out of a
    /// step, three quarters of the bound: what comes wins over the promise, and the room of
    /// the rings never passes the bound.
    #[test]
    fn what_comes_wins_over_a_promise_at_the_bound() -> Outcome {
        const MOST: usize = 4096;
        let max_bytes = bytes_of(MOST, RECORD_BYTES);
        let mut log = StructureLog::new(
            t3dd_alloc::declare_account("test.ecs.log.promise")?,
            FEWEST_STEPS,
            max_bytes,
        )?;
        log.reserve_with_removals(MOST / 2, max_bytes)?;
        let born = mixed(1, 1, usize::MAX);
        let moves = moves_of(&mut log, MOST * 3 / 4, &born, max_bytes);
        assert!(moves <= 4 * u64::from(MOST.ilog2()), "{moves} moves");
        assert!(
            log.promised + log.kept() <= MOST,
            "the promise past the bound"
        );
        Ok(())
    }

    /// A batch of creations writes nothing in the ring of the removals, and says it held none.
    #[test]
    fn a_creation_writes_nothing_more() -> Outcome {
        let mut log = log("test.ecs.log.births")?;
        log.open_step(10, 2, u64::MAX);
        assert!(!log.append(11, &[record(); 1000], None)?);
        assert_eq!((log.removals.len(), log.removals.capacity()), (0, 0));
        assert!(log.append(12, &mixed(2, 0, 2), None)?);
        assert_eq!(log.removals.len(), 1);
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
