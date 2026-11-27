//! The dated queue of a track: what is applied at the boundary of a given step, in the
//! order it was dated (`docs/design/frame.md` §3.4, §3.7 node 1 (c); `reglages.md` §3.10).

use std::collections::VecDeque;

use t3dd_base::TickIndex;
use t3dd_settings::TrackDelta;

/// What waits in a dated queue for the boundary of its step.
#[derive(Debug)]
pub enum DatedItem {
    /// A version of the settings for this track: its changed fields, already resolved,
    /// applied at step 1c of the boundary (`reglages.md` §3.10, point 5).
    Settings(TrackDelta),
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
/// lot (amendment 13 point 79).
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
    /// (`docs/design/frame.md` amendment 13 point 79).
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
    /// the first not begun when that one has passed. The record of the session writes that
    /// step; a replay compares it with the step it forced.
    pub fn push_settings(&mut self, delta: TrackDelta, first_unbegun: TickIndex) -> TickIndex {
        let at = delta.at().map_or(first_unbegun, |at| at.max(first_unbegun));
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
