//! The store of the pairs of one type of link between entities (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.18),
//! outside the archetypes, so that linking fragments none and moves no entity: a dense array
//! of pairs `{ source, target, next and previous of the same source, next and previous of the
//! same target }` and their payloads, and two page tables indexed by the index of an entity —
//! the first pair of a source, the first pair of a target (the inverse index). Each list is a
//! ring, so that its last pair is the previous of its first: appending is O(1). Linking or
//! unlinking a pair costs O(1); listing the targets of a source, or the sources of a target,
//! costs their count. The sources of a target of an ordered link are kept in the order of the
//! key of their payload, then in the order they were linked.

use core::any::Any;
use core::mem;

use t3dd_alloc::MemoryAccount;
use t3dd_reflect::{Reflect, Reflected};

use crate::entity::EntityHandle;
use crate::entity::pages::{PageTable, entry_of_rank, rank_of_entry};
use crate::registry::decl::{BundleValue, OnTargetDestroyed, RelationTargets};
use crate::registry::detached::value_from_source;
use crate::registry::error::EcsError;
#[cfg(feature = "rollback")]
use crate::rollback::links::{LinkOp, LinkUndo, Links, Place};
use crate::room_to_free::RoomToFree;

/// One pair, and its places in the two rings. A pair kept with a dangling target is out of the
/// ring of its target: its links of that ring are stale and never read (`in_target_ring`
/// guards each walk of it).
#[derive(Clone, Copy, Debug)]
struct Pair {
    source: EntityHandle,
    target: EntityHandle,
    next_of_source: u32,
    previous_of_source: u32,
    next_of_target: u32,
    previous_of_target: u32,
}

impl Pair {
    /// Whether the pair is in the ring of its target: a pair kept with a dangling target is
    /// not, and no pair is ever linked to `EntityHandle::DANGLING`.
    fn in_target_ring(&self) -> bool {
        self.target != EntityHandle::DANGLING
    }
}

/// What linking did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Linked {
    /// A new pair.
    New,
    /// The pair existed: its payload was replaced.
    Replaced,
    /// The source holds one target: its pair to this other target was replaced.
    ReplacedTarget(EntityHandle),
}

/// What the world calls on a store of pairs, without knowing the type of its payload.
pub(crate) trait PairColumn: Any + Send + Sync {
    /// Links `source` to `target` with `payload`.
    fn link(
        &mut self,
        source: EntityHandle,
        target: EntityHandle,
        payload: BundleValue<'_>,
        targets: RelationTargets,
        order_of: Option<fn(&dyn Any) -> Option<u32>>,
    ) -> Result<Linked, EcsError>;
    /// Unlinks `source` from `target`; returns whether they were linked.
    fn unlink(&mut self, source: EntityHandle, target: EntityHandle) -> bool;
    /// Calls `f` with each target of `source` and its payload, in the order of their links.
    fn targets_of(&self, source: EntityHandle, f: &mut dyn FnMut(EntityHandle, &dyn Reflect));
    /// Calls `f` with each source of `target` and its payload, in the order of the ring.
    fn sources_of(&self, target: EntityHandle, f: &mut dyn FnMut(EntityHandle, &dyn Reflect));
    /// Unlinks every pair of the source `source`, calling `f` with the target of each, in the
    /// order of the links.
    fn unlink_source(&mut self, source: EntityHandle, f: &mut dyn FnMut(EntityHandle));
    /// Takes every pair of the destroyed target `target` out of its ring under `rule`, calling
    /// `f` with the source of each, in the order of the ring: unlinked (`Remove`,
    /// `DestroySource`), each at the head of the ring, O(1); or kept, its target dangling
    /// (`KeepDangling`), the ring walked once.
    fn release_target(
        &mut self,
        target: EntityHandle,
        rule: OnTargetDestroyed,
        f: &mut dyn FnMut(EntityHandle),
    );
    /// Whether `source` is the source of a pair: the head of its ring, one read.
    fn has_targets(&self, source: EntityHandle) -> bool;
    /// Whether `target` is the target of a pair: the head of its ring, one read.
    fn has_sources(&self, target: EntityHandle) -> bool;
    /// The count of pairs.
    fn len(&self) -> usize;
    /// Gives back the empty index pages and the spare room; returns the bytes given back.
    fn trim(&mut self, gone: &mut RoomToFree) -> u64;
    /// The bytes the store holds.
    fn bytes(&self) -> u64;
    /// The links this store made and undid, for the going back.
    #[cfg(feature = "rollback")]
    fn journal(&self) -> &dyn crate::rollback::links::LinkJournal;
    /// The same, to change.
    #[cfg(feature = "rollback")]
    fn journal_mut(&mut self) -> &mut dyn crate::rollback::links::LinkJournal;
    /// Undoes what the journal kept under `label`, the newest first: each pair goes back to its
    /// place in its two rings. Calls `f` with the two ends of each pair made (`true`) or undone
    /// again; returns how many changes were undone. A change whose ends are not both in the
    /// world is passed over: a pair has no place without them.
    #[cfg(feature = "rollback")]
    fn undo_links(
        &mut self,
        label: u64,
        cx: &LinkUndo<'_>,
        f: &mut dyn FnMut(EntityHandle, EntityHandle, bool),
    ) -> u32;
}

/// The store of pairs of a link whose payload is `T`.
struct PairStore<T> {
    pairs: Vec<Pair>,
    payloads: Vec<T>,
    sources: PageTable,
    targets: PageTable,
    /// What the going back undoes (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.18).
    #[cfg(feature = "rollback")]
    journal: Links<T>,
}

/// An empty store of pairs of `T`, whose index pages are `page_bytes` long, counted in
/// `account`.
pub(crate) fn pair_column_for<T: Reflected>(
    page_bytes: u32,
    account: MemoryAccount,
) -> Box<dyn PairColumn> {
    Box::new(PairStore::<T> {
        pairs: Vec::new(),
        payloads: Vec::new(),
        sources: PageTable::new(page_bytes, account),
        targets: PageTable::new(page_bytes, account),
        #[cfg(feature = "rollback")]
        journal: Links::default(),
    })
}

/// A rank of the dense array as a link of a ring.
fn link_of(rank: usize) -> u32 {
    t3dd_base::saturated_u32(rank)
}

/// A link of a ring as a rank of the dense array.
fn rank_of(link: u32) -> usize {
    usize::try_from(link).unwrap_or(usize::MAX)
}

/// The two rings a pair belongs to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ring {
    Source,
    Target,
}

impl<T: Reflected> PairStore<T> {
    /// The index of the heads of the rings on `ring`.
    fn heads(&self, ring: Ring) -> &PageTable {
        match ring {
            Ring::Source => &self.sources,
            Ring::Target => &self.targets,
        }
    }

    /// The head of the ring of `entity` on `ring`.
    fn head(&self, ring: Ring, entity: EntityHandle) -> Option<usize> {
        let head = rank_of_entry(self.heads(ring).get(entity.raw().index()))?;
        let pair = self.pairs.get(head)?;
        let owner = match ring {
            Ring::Source => pair.source,
            Ring::Target => pair.target,
        };
        (owner == entity).then_some(head)
    }

    /// Sets the head of the ring of `entity` on `ring`.
    fn set_head(&mut self, ring: Ring, entity: EntityHandle, head: Option<usize>) {
        let entry = head.and_then(entry_of_rank).unwrap_or(0);
        match ring {
            Ring::Source => self.sources.set(entity.raw().index(), entry),
            Ring::Target => self.targets.set(entity.raw().index(), entry),
        }
    }

    /// The next and previous links of `rank` on `ring`.
    fn links(&self, ring: Ring, rank: usize) -> Option<(u32, u32)> {
        let pair = self.pairs.get(rank)?;
        Some(match ring {
            Ring::Source => (pair.next_of_source, pair.previous_of_source),
            Ring::Target => (pair.next_of_target, pair.previous_of_target),
        })
    }

    /// Sets the next link of `rank` on `ring`.
    fn set_next(&mut self, ring: Ring, rank: usize, next: u32) {
        if let Some(pair) = self.pairs.get_mut(rank) {
            match ring {
                Ring::Source => pair.next_of_source = next,
                Ring::Target => pair.next_of_target = next,
            }
        }
    }

    /// Sets the previous link of `rank` on `ring`.
    fn set_previous(&mut self, ring: Ring, rank: usize, previous: u32) {
        if let Some(pair) = self.pairs.get_mut(rank) {
            match ring {
                Ring::Source => pair.previous_of_source = previous,
                Ring::Target => pair.previous_of_target = previous,
            }
        }
    }

    /// Inserts the pair `rank` into the ring of `owner` on `ring`, before `before` (at the end
    /// when `None`).
    fn insert(&mut self, ring: Ring, owner: EntityHandle, rank: usize, before: Option<usize>) {
        match self.head(ring, owner) {
            None => {
                self.set_next(ring, rank, link_of(rank));
                self.set_previous(ring, rank, link_of(rank));
                self.set_head(ring, owner, Some(rank));
            }
            Some(head) => {
                let next = before.unwrap_or(head);
                let previous = self
                    .links(ring, next)
                    .map_or(link_of(next), |(_, previous)| previous);
                self.set_next(ring, rank, link_of(next));
                self.set_previous(ring, rank, previous);
                self.set_next(ring, rank_of(previous), link_of(rank));
                self.set_previous(ring, next, link_of(rank));
                if before == Some(head) {
                    self.set_head(ring, owner, Some(rank));
                }
            }
        }
    }

    /// Takes the pair `rank` out of the ring of `owner` on `ring`.
    fn remove_from(&mut self, ring: Ring, owner: EntityHandle, rank: usize) {
        let Some((next, previous)) = self.links(ring, rank) else {
            return;
        };
        if rank_of(next) == rank {
            self.set_head(ring, owner, None);
            return;
        }
        self.set_next(ring, rank_of(previous), next);
        self.set_previous(ring, rank_of(next), previous);
        if self.head(ring, owner) == Some(rank) {
            self.set_head(ring, owner, Some(rank_of(next)));
        }
    }

    /// The rank of the pair of `source` to `target`.
    fn find(&self, source: EntityHandle, target: EntityHandle) -> Option<usize> {
        self.find_nth(source, target, 0)
    }

    /// The rank of the pair of `source` to `target` that `before` others come before: only pairs
    /// kept with a dangling target are several.
    fn find_nth(&self, source: EntityHandle, target: EntityHandle, before: u32) -> Option<usize> {
        let mut before = before;
        let head = self.head(Ring::Source, source)?;
        let mut at = head;
        loop {
            let pair = self.pairs.get(at)?;
            if pair.target == target {
                match before.checked_sub(1) {
                    Some(left) => before = left,
                    None => return Some(at),
                }
            }
            at = rank_of(pair.next_of_source);
            if at == head {
                return None;
            }
        }
    }

    /// Where the pair of payload key `key` goes in the ring of `target`: before the first
    /// pair whose key is greater.
    fn ordered_place(
        &self,
        target: EntityHandle,
        key: u32,
        order_of: fn(&dyn Any) -> Option<u32>,
    ) -> Option<usize> {
        let head = self.head(Ring::Target, target)?;
        let mut at = head;
        loop {
            let payload = self.payloads.get(at)?;
            if order_of(payload).is_some_and(|other| other > key) {
                return Some(at);
            }
            at = rank_of(self.pairs.get(at)?.next_of_target);
            if at == head {
                return None;
            }
        }
    }

    /// Removes the pair `rank` from both rings and from the dense array; the last pair takes
    /// its place. Returns its payload.
    fn remove_pair(&mut self, rank: usize) -> Option<T> {
        let &pair = self.pairs.get(rank)?;
        self.remove_from(Ring::Source, pair.source, rank);
        if pair.in_target_ring() {
            self.remove_from(Ring::Target, pair.target, rank);
        }
        let last = self.pairs.len().saturating_sub(1);
        self.pairs.swap_remove(rank);
        let payload = self.payloads.swap_remove(rank);
        if rank == last {
            return Some(payload);
        }
        // The pair that was last is now at `rank`: its neighbors and heads point to it again.
        let Some(&moved) = self.pairs.get(rank) else {
            return Some(payload);
        };
        let rings: &[Ring] = if moved.in_target_ring() {
            &[Ring::Source, Ring::Target]
        } else {
            &[Ring::Source]
        };
        for &ring in rings {
            let (owner, next, previous) = match ring {
                Ring::Source => (moved.source, moved.next_of_source, moved.previous_of_source),
                Ring::Target => (moved.target, moved.next_of_target, moved.previous_of_target),
            };
            if rank_of(next) == last {
                // Alone in its ring: it points to itself.
                self.set_next(ring, rank, link_of(rank));
                self.set_previous(ring, rank, link_of(rank));
            } else {
                self.set_next(ring, rank_of(previous), link_of(rank));
                self.set_previous(ring, rank_of(next), link_of(rank));
            }
            if rank_of_entry(self.heads(ring).get(owner.raw().index())) == Some(last) {
                self.set_head(ring, owner, Some(rank));
            }
        }
        Some(payload)
    }

    /// Undoes the pair `rank`: `remove_pair`, kept by the journal of the going back while it is
    /// open.
    fn undo_pair(&mut self, rank: usize) {
        #[cfg(feature = "rollback")]
        if self.journal.open
            && let Some(&pair) = self.pairs.get(rank)
        {
            let of_source = self.place(Ring::Source, rank);
            let of_target = if pair.in_target_ring() {
                self.place(Ring::Target, rank)
            } else {
                Place::End
            };
            if let Some(payload) = self.remove_pair(rank) {
                self.journal.push(
                    pair.source,
                    pair.target,
                    LinkOp::Undone {
                        payload,
                        of_source,
                        of_target,
                    },
                );
            }
            return;
        }
        drop(self.remove_pair(rank));
    }

    /// The place of the pair `rank` in its ring on `ring`: the pair it comes before.
    #[cfg(feature = "rollback")]
    fn place(&self, ring: Ring, rank: usize) -> Place {
        let (Some(pair), Some((next, _))) = (self.pairs.get(rank), self.links(ring, rank)) else {
            return Place::End;
        };
        let owner = match ring {
            Ring::Source => pair.source,
            Ring::Target => pair.target,
        };
        let next = rank_of(next);
        if self.head(ring, owner) == Some(next) {
            return Place::End;
        }
        let Some(after) = self.pairs.get(next) else {
            return Place::End;
        };
        match ring {
            Ring::Source => {
                // The pair itself is gone when its place is read again: never counted.
                let itself = u32::from(!pair.in_target_ring() && !after.in_target_ring());
                let before = self.rank_among_same(next).saturating_sub(itself);
                Place::Before(after.target, before)
            }
            Ring::Target => Place::Before(after.source, 0),
        }
    }

    /// How many pairs of the source of `rank` with the same target come before it: none, but for
    /// the pairs kept with a dangling target.
    #[cfg(feature = "rollback")]
    fn rank_among_same(&self, rank: usize) -> u32 {
        let Some(&pair) = self.pairs.get(rank) else {
            return 0;
        };
        if pair.in_target_ring() {
            return 0;
        }
        let mut before = 0_u32;
        let mut at = self.head(Ring::Source, pair.source);
        while let Some(here) = at.filter(|here| *here != rank) {
            let Some(other) = self.pairs.get(here) else {
                break;
            };
            before = before.saturating_add(u32::from(!other.in_target_ring()));
            at = Some(rank_of(other.next_of_source));
        }
        before
    }

    /// The pair the place `place` comes before in the ring of `owner` on `ring`, if it is still
    /// there.
    #[cfg(feature = "rollback")]
    fn before_of(&self, ring: Ring, owner: EntityHandle, place: Place) -> Option<usize> {
        match (place, ring) {
            (Place::End, _) => None,
            (Place::Before(target, before), Ring::Source) => self.find_nth(owner, target, before),
            (Place::Before(source, _), Ring::Target) => self.find(source, owner),
        }
    }

    /// Puts the pair `rank` back in the ring of its target at `place`; an ordered link whose
    /// neighbor is gone takes the place of its key.
    #[cfg(feature = "rollback")]
    fn back_to_target(
        &mut self,
        rank: usize,
        target: EntityHandle,
        place: Place,
        cx: &LinkUndo<'_>,
    ) {
        let before = self.before_of(Ring::Target, target, place).or_else(|| {
            let order_of = cx.order_of?;
            let key = order_of(self.payloads.get(rank)?)?;
            self.ordered_place(target, key, order_of)
        });
        self.insert(Ring::Target, target, rank, before);
    }

    /// Undoes one change of the journal; whether it did, and whether a pair was made again
    /// (`Some(true)`) or undone (`Some(false)`).
    #[cfg(feature = "rollback")]
    fn undo_one(
        &mut self,
        source: EntityHandle,
        target: EntityHandle,
        op: LinkOp<T>,
        cx: &LinkUndo<'_>,
    ) -> (bool, Option<bool>) {
        if !(cx.live)(source) {
            return (false, None);
        }
        let gone = target != EntityHandle::DANGLING && !(cx.live)(target);
        // A pair undone comes back without its target when its type keeps such pairs.
        let target = match op {
            LinkOp::Undone { .. } if gone && cx.dangles => EntityHandle::DANGLING,
            _ => target,
        };
        let dangling = target == EntityHandle::DANGLING;
        match op {
            // The pair went with a target whose birth is undone. With another it dangles, the
            // last of its source: a source followed has every pair made after it undone. Its end
            // was told when its target was destroyed.
            LinkOp::Made if gone && (cx.never_born)(target) => (true, None),
            LinkOp::Made if gone => {
                let last = self
                    .head(Ring::Source, source)
                    .and_then(|head| self.links(Ring::Source, head))
                    .map(|(_, previous)| rank_of(previous));
                if let Some(rank) = last.filter(|rank| {
                    self.pairs
                        .get(*rank)
                        .is_some_and(|pair| !pair.in_target_ring())
                }) {
                    drop(self.remove_pair(rank));
                }
                (true, None)
            }
            _ if gone && !dangling => (false, None),
            LinkOp::Made => match self.find(source, target) {
                Some(rank) => {
                    drop(self.remove_pair(rank));
                    (true, Some(false))
                }
                None => (false, None),
            },
            LinkOp::Undone {
                payload,
                of_source,
                of_target,
            } => {
                // A type not predicted may have been linked again since: what it holds now stays.
                let taken = match cx.targets {
                    RelationTargets::One => self.has_targets(source),
                    RelationTargets::Many => !dangling && self.find(source, target).is_some(),
                };
                let rank = self.pairs.len();
                if taken || entry_of_rank(rank).is_none() {
                    return (false, None);
                }
                self.pairs.push(Pair {
                    source,
                    target,
                    next_of_source: link_of(rank),
                    previous_of_source: link_of(rank),
                    next_of_target: link_of(rank),
                    previous_of_target: link_of(rank),
                });
                self.payloads.push(payload);
                let before = self.before_of(Ring::Source, source, of_source);
                self.insert(Ring::Source, source, rank, before);
                if !dangling {
                    self.back_to_target(rank, target, of_target, cx);
                }
                // Without its target, there is no link to tell.
                (true, (!dangling).then_some(true))
            }
            LinkOp::Replaced { payload, of_target } => {
                let Some(rank) = self.find(source, target) else {
                    return (false, None);
                };
                if let Some(slot) = self.payloads.get_mut(rank) {
                    *slot = payload;
                }
                if let Some(place) = of_target {
                    self.remove_from(Ring::Target, target, rank);
                    self.back_to_target(rank, target, place, cx);
                }
                (true, None)
            }
            LinkOp::LeftDangling { before, of_target } => {
                let Some(rank) = self.find_nth(source, EntityHandle::DANGLING, before) else {
                    return (false, None);
                };
                if let Some(pair) = self.pairs.get_mut(rank) {
                    pair.target = target;
                }
                self.back_to_target(rank, target, of_target, cx);
                (true, Some(true))
            }
        }
    }

    /// Walks the ring of `owner` on `ring`.
    fn walk(&self, ring: Ring, owner: EntityHandle, f: &mut dyn FnMut(EntityHandle, &dyn Reflect)) {
        let Some(head) = self.head(ring, owner) else {
            return;
        };
        let mut at = head;
        loop {
            let (Some(pair), Some(payload)) = (self.pairs.get(at), self.payloads.get(at)) else {
                return;
            };
            let other = match ring {
                Ring::Source => pair.target,
                Ring::Target => pair.source,
            };
            f(other, payload);
            at = match ring {
                Ring::Source => rank_of(pair.next_of_source),
                Ring::Target => rank_of(pair.next_of_target),
            };
            if at == head {
                return;
            }
        }
    }
}

impl<T: Reflected> PairColumn for PairStore<T> {
    fn link(
        &mut self,
        source: EntityHandle,
        target: EntityHandle,
        payload: BundleValue<'_>,
        targets: RelationTargets,
        order_of: Option<fn(&dyn Any) -> Option<u32>>,
    ) -> Result<Linked, EcsError> {
        let payload = value_from_source::<T>(payload)?;
        if let Some(rank) = self.find(source, target) {
            // An ordered link whose key of order changes moves among the siblings of its
            // target (lot L5, `ordered_relation_keeps_sibling_order`).
            let moved = match order_of {
                Some(order_of) if target != EntityHandle::DANGLING => {
                    let key = order_of(&payload);
                    let old = self.payloads.get(rank).and_then(|old| order_of(old));
                    key.filter(|key| Some(*key) != old)
                        .map(|key| (key, order_of))
                }
                _ => None,
            };
            #[cfg(feature = "rollback")]
            let of_target =
                (self.journal.open && moved.is_some()).then(|| self.place(Ring::Target, rank));
            let old = self
                .payloads
                .get_mut(rank)
                .map(|slot| mem::replace(slot, payload));
            #[cfg(feature = "rollback")]
            if self.journal.open
                && let Some(payload) = old
            {
                self.journal
                    .push(source, target, LinkOp::Replaced { payload, of_target });
            }
            #[cfg(not(feature = "rollback"))]
            drop(old);
            if let Some((key, order_of)) = moved {
                self.remove_from(Ring::Target, target, rank);
                let before = self.ordered_place(target, key, order_of);
                self.insert(Ring::Target, target, rank, before);
            }
            return Ok(Linked::Replaced);
        }
        let mut outcome = Linked::New;
        let previous = match targets {
            RelationTargets::One => self
                .head(Ring::Source, source)
                .and_then(|head| self.pairs.get(head).map(|old| (head, old.target))),
            RelationTargets::Many => None,
        };
        if let Some((head, old_target)) = previous {
            outcome = Linked::ReplacedTarget(old_target);
            self.undo_pair(head);
        }
        let rank = self.pairs.len();
        if entry_of_rank(rank).is_none() {
            return Err(EcsError::ColumnFull);
        }
        let before = match order_of {
            Some(order_of) => {
                order_of(&payload).and_then(|key| self.ordered_place(target, key, order_of))
            }
            None => None,
        };
        self.pairs.push(Pair {
            source,
            target,
            next_of_source: link_of(rank),
            previous_of_source: link_of(rank),
            next_of_target: link_of(rank),
            previous_of_target: link_of(rank),
        });
        self.payloads.push(payload);
        self.insert(Ring::Source, source, rank, None);
        self.insert(Ring::Target, target, rank, before);
        #[cfg(feature = "rollback")]
        if self.journal.open {
            self.journal.push(source, target, LinkOp::Made);
        }
        Ok(outcome)
    }

    fn unlink(&mut self, source: EntityHandle, target: EntityHandle) -> bool {
        match self.find(source, target) {
            Some(rank) => {
                self.undo_pair(rank);
                true
            }
            None => false,
        }
    }

    fn targets_of(&self, source: EntityHandle, f: &mut dyn FnMut(EntityHandle, &dyn Reflect)) {
        self.walk(Ring::Source, source, f);
    }

    fn sources_of(&self, target: EntityHandle, f: &mut dyn FnMut(EntityHandle, &dyn Reflect)) {
        self.walk(Ring::Target, target, f);
    }

    fn unlink_source(&mut self, source: EntityHandle, f: &mut dyn FnMut(EntityHandle)) {
        while let Some(head) = self.head(Ring::Source, source) {
            if let Some(pair) = self.pairs.get(head) {
                f(pair.target);
            }
            self.undo_pair(head);
        }
    }

    fn release_target(
        &mut self,
        target: EntityHandle,
        rule: OnTargetDestroyed,
        f: &mut dyn FnMut(EntityHandle),
    ) {
        match rule {
            OnTargetDestroyed::Remove | OnTargetDestroyed::DestroySource => {
                while let Some(head) = self.head(Ring::Target, target) {
                    if let Some(pair) = self.pairs.get(head) {
                        f(pair.source);
                    }
                    self.undo_pair(head);
                }
            }
            OnTargetDestroyed::KeepDangling => {
                // Every pair of the ring dangles: no pair is relinked, the head alone cleared.
                let Some(head) = self.head(Ring::Target, target) else {
                    return;
                };
                let mut at = head;
                while let Some(pair) = self.pairs.get_mut(at) {
                    let source = pair.source;
                    f(source);
                    pair.target = EntityHandle::DANGLING;
                    #[cfg(feature = "rollback")]
                    let rank = at;
                    at = rank_of(pair.next_of_target);
                    #[cfg(feature = "rollback")]
                    if self.journal.open {
                        // The ring is still whole, its head read here: its pairs dangle one by
                        // one.
                        let of_target = match self.pairs.get(at) {
                            Some(next) if at != head => Place::Before(next.source, 0),
                            _ => Place::End,
                        };
                        let before = self.rank_among_same(rank);
                        self.journal.push(
                            source,
                            target,
                            LinkOp::LeftDangling { before, of_target },
                        );
                    }
                    if at == head {
                        break;
                    }
                }
                self.set_head(Ring::Target, target, None);
            }
        }
    }

    fn has_targets(&self, source: EntityHandle) -> bool {
        self.head(Ring::Source, source).is_some()
    }

    fn has_sources(&self, target: EntityHandle) -> bool {
        self.head(Ring::Target, target).is_some()
    }

    fn len(&self) -> usize {
        self.pairs.len()
    }

    fn trim(&mut self, gone: &mut RoomToFree) -> u64 {
        gone.shrink(&mut self.pairs, 0)
            .saturating_add(gone.shrink(&mut self.payloads, 0))
            .saturating_add(self.sources.trim(gone))
            .saturating_add(self.targets.trim(gone))
    }

    fn bytes(&self) -> u64 {
        crate::held::held_by(&self.pairs)
            .saturating_add(crate::held::held_by(&self.payloads))
            .saturating_add(self.sources.bytes())
            .saturating_add(self.targets.bytes())
    }

    #[cfg(feature = "rollback")]
    fn journal(&self) -> &dyn crate::rollback::links::LinkJournal {
        &self.journal
    }

    #[cfg(feature = "rollback")]
    fn journal_mut(&mut self) -> &mut dyn crate::rollback::links::LinkJournal {
        &mut self.journal
    }

    #[cfg(feature = "rollback")]
    fn undo_links(
        &mut self,
        label: u64,
        cx: &LinkUndo<'_>,
        f: &mut dyn FnMut(EntityHandle, EntityHandle, bool),
    ) -> u32 {
        let mut undone = 0_u32;
        while let Some((source, target, op)) = self.journal.pop(label) {
            let (done, made) = self.undo_one(source, target, op, cx);
            undone = undone.saturating_add(u32::from(done));
            if let Some(made) = made {
                f(source, target, made);
            }
        }
        undone
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A link without a payload.
    #[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "pairs.mark")]
    struct Mark;

    /// Every pair of a target left dangling leaves its ring, whose head goes: once the sources
    /// are gone too, no page of the store is left.
    #[test]
    fn a_target_left_dangling_keeps_no_page() -> Result<(), EcsError> {
        let account =
            t3dd_alloc::declare_account("test.ecs.pairs").map_err(|_| EcsError::NoMemoryAccount)?;
        let mut store = pair_column_for::<Mark>(1024, account);
        let (target, sources) = (
            EntityHandle::first_of(0),
            [
                EntityHandle::first_of(1),
                EntityHandle::first_of(2),
                EntityHandle::first_of(3),
            ],
        );
        for source in sources {
            store.link(
                source,
                target,
                BundleValue::Reflected(&Mark),
                RelationTargets::Many,
                None,
            )?;
        }
        let mut released = Vec::new();
        store.release_target(target, OnTargetDestroyed::KeepDangling, &mut |source| {
            released.push(source);
        });
        assert_eq!(released, sources);
        assert!(!store.has_sources(target));
        for source in sources {
            let mut kept = Vec::new();
            store.targets_of(source, &mut |target, _| kept.push(target));
            assert_eq!(kept, [EntityHandle::DANGLING]);
            store.unlink_source(source, &mut |_| {});
        }
        assert_eq!(store.len(), 0);
        store.trim(&mut RoomToFree::default());
        assert_eq!(store.bytes(), 0);
        Ok(())
    }
}
