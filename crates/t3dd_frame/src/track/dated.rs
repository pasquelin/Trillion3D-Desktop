//! The dated queue of a track: what is applied at the boundary of a given step, in the
//! order it was dated (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` §3.4, §3.7 node 1 (c); `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.10).
//! And the values of steps a replay gives a track: the
//! quota of a family and the duration of a variable step, as the history recorded them, which
//! node 1 applies in place of computing them, in the order of their steps among the entries of
//! the queue (spec 343, precision 10).

use std::collections::VecDeque;

use t3dd_base::TickIndex;
use t3dd_settings::TrackDelta;

/// What waits in a dated queue for the boundary of its step.
#[derive(Debug)]
pub enum DatedItem {
    /// A version of the settings for this track: its changed fields, already resolved,
    /// applied at step 1c of the boundary (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.10, point 5).
    Settings(TrackDelta),
}

/// A value of a step, as the history of a track recorded it and a replay gives it back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StepValue {
    /// From its step on, the family of this rank in the graph of the steps takes this quota
    /// (a record of `t3dd.frame.quota.v1`), until another value of it; no quota gives the
    /// family back to its regulator, which computes its quota again from that step.
    Quota {
        /// The rank of the family in the graph of the steps of the track.
        family: u16,
        /// The units of all its nodes at each step; none, the quota its regulator computes.
        quota: Option<u32>,
    },
    /// The duration of its step, in nanoseconds, when the track plays at a variable step (the
    /// last word of a record of `t3dd.frame.record.v1`). A track at a fixed step ignores it.
    Duration(u64),
}

/// An entry of a dated queue: an item and the step at whose boundary it applies.
#[derive(Debug)]
pub struct DatedEntry {
    /// The step at whose boundary it applies.
    pub at: TickIndex,
    /// What applies.
    pub item: DatedItem,
}

/// The dated queue of a track: entries ordered by their step, and, for one step, by the
/// order they were dated in. It moves into the lot of steps with the world; node 1 of
/// step k takes the entries of steps up to k, in that order. The queue of a track is reserved at
/// its birth and never grows: when it is full, the versions wait in the mailbox for the next
/// lot (`002-architecture-conducteur-et-lots.md` A13.79).
#[derive(Debug, Default)]
pub struct DatedQueue {
    entries: VecDeque<DatedEntry>,
}

impl DatedQueue {
    /// An empty queue, holding no memory.
    pub const fn new() -> Self {
        Self {
            entries: VecDeque::new(),
        }
    }

    /// An empty queue reserved for `capacity` entries: the queue of a track, reserved at its
    /// birth, which node 1 fills no further than this room, so that a step never makes it grow
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A13.79).
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            entries: VecDeque::with_capacity(capacity),
        }
    }

    /// The entries it takes before it would grow.
    #[inline]
    pub fn free(&self) -> usize {
        self.entries.capacity().saturating_sub(self.entries.len())
    }

    /// A version of the settings for this track (entry « version v »): dated at the first
    /// step the track has not begun, `first_unbegun`, unless the version carries its own
    /// step — values imposed by an authority, or the step a replay forces, which is the one
    /// the record wrote. Gives back the step at whose boundary it applies: its own step, or
    /// the first not begun when that one has passed; never before a version dated already, which an
    /// older one would otherwise undo. The record of the session writes that
    /// step; a replay compares it with the step it forced.
    pub fn push_settings(&mut self, delta: TrackDelta, first_unbegun: TickIndex) -> TickIndex {
        let mut versions = self.entries.iter().rev();
        let newest = versions.find(|entry| matches!(entry.item, DatedItem::Settings(_)));
        let first = newest.map_or(first_unbegun, |entry| entry.at.max(first_unbegun));
        let at = delta.at().map_or(first, |at| at.max(first));
        self.push(at, DatedItem::Settings(delta));
        at
    }

    /// Places `item` for the boundary of step `at`, after every entry already dated at or
    /// before it.
    fn push(&mut self, at: TickIndex, item: DatedItem) {
        let place = self.entries.partition_point(|entry| entry.at <= at);
        self.entries.insert(place, DatedEntry { at, item });
    }

    /// The next entry due at the boundary of step `tick`: the earliest one dated at or
    /// before it. Node 1 takes them one by one until none is left; no allocation.
    #[inline]
    pub fn pop_due(&mut self, tick: TickIndex) -> Option<DatedEntry> {
        if self.entries.front()?.at <= tick {
            self.entries.pop_front()
        } else {
            None
        }
    }

    /// The step of the earliest entry: where a sleeping track that runs as fast as
    /// possible jumps to (§3.11).
    #[inline]
    pub fn next_at(&self) -> Option<TickIndex> {
        self.entries.front().map(|entry| entry.at)
    }

    /// The entries waiting.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether nothing waits.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The entries waiting, in the order they apply: what `frame.track.describe` lists.
    pub fn iter(&self) -> impl Iterator<Item = &DatedEntry> {
        self.entries.iter()
    }
}

/// The values of steps a replay gives a track, in the order of their steps: a resource of the
/// world of the track, filled by the replay (its host, or one of its systems), reserved once and
/// never grown. At each boundary, node 1 applies those due straight from here, in the order of
/// their steps among the entries of the dated queue: they take no room in the queue, so a full
/// queue never puts one off.
#[derive(Debug, Default)]
pub struct ReplayedValues {
    entries: VecDeque<(TickIndex, StepValue)>,
}

impl ReplayedValues {
    /// An empty list reserved for `capacity` values: off the steps, never grown.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            entries: VecDeque::with_capacity(capacity),
        }
    }

    /// Gives `value` for the boundary of step `at`, after every value already given at or
    /// before it. Full, gives it back: the list never grows.
    ///
    /// # Errors
    ///
    /// The value, when the list holds as many values as it was reserved for.
    pub fn push(&mut self, at: TickIndex, value: StepValue) -> Result<(), StepValue> {
        if self.entries.len() >= self.entries.capacity() {
            return Err(value);
        }
        let place = self.entries.partition_point(|(dated, _)| *dated <= at);
        self.entries.insert(place, (at, value));
        Ok(())
    }

    /// The earliest value and its step, left in place. No allocation.
    #[inline]
    pub(crate) fn front(&self) -> Option<(TickIndex, StepValue)> {
        self.entries.front().copied()
    }

    /// Takes the earliest value out: node 1 applied it, or dropped it late. No allocation.
    #[inline]
    pub(crate) fn drop_front(&mut self) {
        let _ = self.entries.pop_front();
    }
}
