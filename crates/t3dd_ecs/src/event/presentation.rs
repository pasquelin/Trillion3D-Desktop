//! The stable key of an event of presentation (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/010-grands-mondes-interface-effets-et-son.md §3.22.5;
//! docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/011-api-publique.md amendment 24 point 28). Lot L10b.
//!
//! A step simulated again emits its events of presentation again: the consumer knows them by
//! their key, and plays each once. The key is made of what the two runs of the step share: the
//! source, the type, the step of the track, and the rank of the event among those of the same
//! source and type in the step, in the order of the deferred changes. An event that vanishes
//! moves the ranks of its own source only.
//!
//! The rank is counted when the event enters the ring, in one table of counts by source, emptied
//! (its room kept) when a track opens another step: one read of a table per event, and no walk of
//! the events before it. An event ranged at the boundary (a command of node 1, played before its
//! step opens) is of the step that opens next: its key is made again then, before those of the
//! systems (`SourceRanks::key_boundary`), so that a command played again gives it the same.
//! Until then, or read before, it goes on from the ranks of the step before: never a key twice. Every part here holds nothing and does nothing for an event that is
//! not of presentation, and without the option `rollback`.

use t3dd_base::StableId;
#[cfg(feature = "rollback")]
use t3dd_base::TickIndex;
#[cfg(feature = "rollback")]
use t3dd_collections::FastMap;

use crate::change::step::RunVersions;
#[cfg(feature = "rollback")]
use crate::registry::error::EcsError;
use crate::room_to_free::RoomToFree;

/// What names an event of presentation, the same each time its step is simulated.
#[cfg(feature = "rollback")]
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct PresentationKey {
    /// The entity or the object the event comes from, by its stable identity; `None` for an
    /// event sent without a source, ranked among those of its type sent so in its step.
    pub source: Option<StableId>,
    /// The stable name of the type of the event.
    pub event: &'static str,
    /// The step of the track that simulated it.
    pub step: TickIndex,
    /// Its rank among the events of the same source and type of the step, from zero, in the
    /// order of the deferred changes.
    pub rank: u32,
}

/// The step an event is ranged in: the last one the track opened, and that opening in this
/// world, which no other ever shares.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct RangedAt {
    #[cfg(feature = "rollback")]
    tick: TickIndex,
    #[cfg(feature = "rollback")]
    opened: u64,
    /// Whether a step is open: an event ranged out of one is of the next.
    #[cfg(feature = "rollback")]
    in_step: bool,
}

impl RangedAt {
    /// The last step the track opened in `versions`; `in_step` says whether a step is open.
    pub(crate) fn of(versions: &RunVersions, in_step: bool) -> Self {
        #[cfg(feature = "rollback")]
        let at = Self {
            tick: versions.tick(),
            opened: versions.track_opening(),
            in_step,
        };
        #[cfg(not(feature = "rollback"))]
        let at = {
            let _ = (versions, in_step);
            Self {}
        };
        at
    }
}

/// The sources of the events of one type a lane recorded, in the order of their records: kept
/// for an event of presentation only.
#[derive(Default)]
pub(crate) struct LaneSources {
    #[cfg(feature = "rollback")]
    kept: Option<Vec<Option<StableId>>>,
}

impl LaneSources {
    /// The sources of a queue of events, of presentation when `presentation` says so.
    pub(crate) fn new(presentation: bool) -> Self {
        #[cfg(feature = "rollback")]
        let sources = Self {
            kept: presentation.then(Vec::new),
        };
        #[cfg(not(feature = "rollback"))]
        let sources = {
            let _ = presentation;
            Self {}
        };
        sources
    }

    /// Notes the source of the event just pushed.
    #[inline]
    pub(crate) fn push(&mut self, source: Option<StableId>) {
        #[cfg(feature = "rollback")]
        if let Some(kept) = &mut self.kept {
            kept.push(source);
        }
        #[cfg(not(feature = "rollback"))]
        let _ = source;
    }

    /// The source of the event of rank `at`.
    #[inline]
    fn get(&self, at: usize) -> Option<StableId> {
        #[cfg(feature = "rollback")]
        let source = self
            .kept
            .as_ref()
            .and_then(|kept| kept.get(at).copied().flatten());
        #[cfg(not(feature = "rollback"))]
        let source = {
            let _ = at;
            None
        };
        source
    }

    /// Empties the sources, their room kept.
    pub(crate) fn clear(&mut self) {
        #[cfg(feature = "rollback")]
        if let Some(kept) = &mut self.kept {
            kept.clear();
        }
    }

    /// The bytes they hold.
    pub(crate) fn held(&self) -> u64 {
        #[cfg(feature = "rollback")]
        let held = self.kept.as_ref().map_or(0, crate::held::held_by);
        #[cfg(not(feature = "rollback"))]
        let held = 0;
        held
    }

    /// Empties them and gives back their room; returns the bytes given back.
    pub(crate) fn trim(&mut self, gone: &mut RoomToFree) -> u64 {
        #[cfg(feature = "rollback")]
        let given = self.kept.as_mut().map_or(0, |kept| gone.empty(kept));
        #[cfg(not(feature = "rollback"))]
        let given = {
            let _ = gone;
            0
        };
        given
    }
}

/// The part of a key that a ring keeps beside each of its events: the type is the ring's.
#[cfg(feature = "rollback")]
#[derive(Clone, Copy)]
struct KeptKey {
    source: Option<StableId>,
    step: TickIndex,
    rank: u32,
}

/// The keys of the events of one queue of a ring, in their order.
#[derive(Default)]
pub(crate) struct QueueKeys {
    #[cfg(feature = "rollback")]
    kept: Vec<KeptKey>,
}

impl QueueKeys {
    /// Room for `more` events of `ranks`.
    pub(crate) fn reserve(&mut self, ranks: &SourceRanks, more: usize) {
        #[cfg(feature = "rollback")]
        if ranks.counted.is_some() {
            self.kept.reserve(more);
        }
        #[cfg(not(feature = "rollback"))]
        let _ = (ranks, more);
    }

    /// Notes the key of the event just pushed, of rank `at` in the lane of `sources`.
    #[inline]
    pub(crate) fn push(
        &mut self,
        ranks: &mut SourceRanks,
        sources: Option<(&LaneSources, usize)>,
        ranged: RangedAt,
    ) {
        #[cfg(feature = "rollback")]
        if let Some(counted) = &mut ranks.counted {
            let source = sources.and_then(|(sources, at)| sources.get(at));
            if !ranged.in_step && counted.boundary.is_none() {
                counted.boundary = Some(self.kept.len());
            }
            self.kept.push(KeptKey {
                source,
                step: ranged.tick,
                rank: counted.next(source, ranged.opened),
            });
        }
        #[cfg(not(feature = "rollback"))]
        let _ = (ranks, sources.map(|(sources, at)| sources.get(at)), ranged);
    }

    /// The key of the event of rank `at`, of the type named `event`.
    #[cfg(feature = "rollback")]
    #[inline]
    pub(crate) fn get(&self, at: usize, event: &'static str) -> Option<PresentationKey> {
        let kept = self.kept.get(at)?;
        Some(PresentationKey {
            source: kept.source,
            event,
            step: kept.step,
            rank: kept.rank,
        })
    }

    /// Empties the keys, their room kept.
    pub(crate) fn clear(&mut self) {
        #[cfg(feature = "rollback")]
        self.kept.clear();
    }

    /// The bytes they hold.
    pub(crate) fn held(&self) -> u64 {
        #[cfg(feature = "rollback")]
        let held = crate::held::held_by(&self.kept);
        #[cfg(not(feature = "rollback"))]
        let held = 0;
        held
    }

    /// Gives back the room past the keys.
    pub(crate) fn trim(&mut self, gone: &mut RoomToFree) {
        #[cfg(feature = "rollback")]
        gone.shrink(&mut self.kept, 0);
        #[cfg(not(feature = "rollback"))]
        let _ = gone;
    }
}

/// The counts of the ranks of a ring: none for a type that is not of presentation.
#[derive(Default)]
pub(crate) struct SourceRanks {
    #[cfg(feature = "rollback")]
    counted: Option<Counted>,
}

/// The next rank of each source since the opening `opened` of a step.
#[cfg(feature = "rollback")]
#[derive(Default)]
struct Counted {
    opened: Option<u64>,
    next: FastMap<Option<StableId>, u32>,
    /// The rank, in the queue being built, of the first event ranged at the boundary: those from
    /// it on are given their keys when the step opens.
    boundary: Option<usize>,
}

#[cfg(feature = "rollback")]
impl Counted {
    /// The rank of one more event of `source` since the opening `opened`.
    #[inline]
    fn next(&mut self, source: Option<StableId>, opened: u64) -> u32 {
        if self.opened != Some(opened) {
            self.next.clear();
            self.opened = Some(opened);
        }
        let next = self.next.entry(source).or_insert(0);
        let rank = *next;
        *next = next.saturating_add(1);
        rank
    }
}

impl SourceRanks {
    /// The counts of a ring of events, of presentation when `presentation` says so.
    pub(crate) fn new(presentation: bool) -> Self {
        #[cfg(feature = "rollback")]
        let ranks = Self {
            counted: presentation.then(Counted::default),
        };
        #[cfg(not(feature = "rollback"))]
        let ranks = {
            let _ = presentation;
            Self {}
        };
        ranks
    }

    /// The step `at` opens: the events of `keys`, the queue being built, ranged at the boundary
    /// take their keys in it, in their order. One read when there is none.
    #[cfg(feature = "rollback")]
    pub(crate) fn key_boundary(&mut self, keys: &mut QueueKeys, at: RangedAt) {
        let Some(counted) = &mut self.counted else {
            return;
        };
        let Some(first) = counted.boundary.take() else {
            return;
        };
        for kept in keys.kept.iter_mut().skip(first) {
            kept.step = at.tick;
            kept.rank = counted.next(kept.source, at.opened);
        }
    }

    /// The queues turn: what the queue left had from the boundary keeps its keys.
    pub(crate) fn turn(&mut self) {
        #[cfg(feature = "rollback")]
        if let Some(counted) = &mut self.counted {
            counted.boundary = None;
        }
    }

    /// `WrongType` for a ring that keeps no key: its events are not of presentation.
    #[cfg(feature = "rollback")]
    pub(crate) fn keyed(&self) -> Result<(), EcsError> {
        self.counted.as_ref().map(|_| ()).ok_or(EcsError::WrongType)
    }

    /// The bytes they hold.
    pub(crate) fn held(&self) -> u64 {
        #[cfg(feature = "rollback")]
        let held = self
            .counted
            .as_ref()
            .map_or(0, |counted| crate::held::held_by_table(&counted.next));
        #[cfg(not(feature = "rollback"))]
        let held = 0;
        held
    }

    /// Gives back the room past the sources counted: the counts stay, a step under way goes on
    /// from them.
    pub(crate) fn trim(&mut self, gone: &mut RoomToFree) {
        #[cfg(feature = "rollback")]
        if let Some(counted) = &mut self.counted
            && counted.next.capacity() > counted.next.len()
        {
            let mut kept = FastMap::default();
            if kept.try_reserve(counted.next.len()).is_ok()
                && kept.allocation_size() < counted.next.allocation_size()
            {
                kept.extend(counted.next.iter().map(|(source, next)| (*source, *next)));
                gone.keep(core::mem::replace(&mut counted.next, kept));
            }
        }
        #[cfg(not(feature = "rollback"))]
        let _ = gone;
    }
}
