//! The store of the pairs of one type of link between entities (docs/design/ecs.md §3.18),
//! outside the archetypes, so that linking fragments none and moves no entity: a dense array
//! of pairs `{ source, target, next and previous of the same source, next and previous of the
//! same target }` and their payloads, and two page tables indexed by the index of an entity —
//! the first pair of a source, the first pair of a target (the inverse index). Each list is a
//! ring, so that its last pair is the previous of its first: appending is O(1). Linking or
//! unlinking a pair costs O(1); listing the targets of a source, or the sources of a target,
//! costs their count. The sources of a target of an ordered link are kept in the order of the
//! key of their payload, then in the order they were linked.

use core::any::Any;

use t3dd_alloc::MemoryAccount;
use t3dd_reflect::{Reflect, Reflected};

use crate::entity::EntityHandle;
use crate::entity::pages::{PageTable, entry_of_rank, rank_of_entry};
use crate::registry::decl::{BundleValue, OnTargetDestroyed, RelationTargets};
use crate::registry::detached::value_from_source;
use crate::registry::error::EcsError;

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
    fn trim(&mut self) -> u64;
    /// The bytes the store holds.
    fn bytes(&self) -> u64;
}

/// The store of pairs of a link whose payload is `T`.
struct PairStore<T> {
    pairs: Vec<Pair>,
    payloads: Vec<T>,
    sources: PageTable,
    targets: PageTable,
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
    })
}

/// A rank of the dense array as a link of a ring.
fn link_of(rank: usize) -> u32 {
    u32::try_from(rank).unwrap_or(u32::MAX)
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
        let head = self.head(Ring::Source, source)?;
        let mut at = head;
        loop {
            let pair = self.pairs.get(at)?;
            if pair.target == target {
                return Some(at);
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
    /// its place.
    fn remove_pair(&mut self, rank: usize) {
        let Some(&pair) = self.pairs.get(rank) else {
            return;
        };
        self.remove_from(Ring::Source, pair.source, rank);
        if pair.in_target_ring() {
            self.remove_from(Ring::Target, pair.target, rank);
        }
        let last = self.pairs.len().saturating_sub(1);
        self.pairs.swap_remove(rank);
        drop(self.payloads.swap_remove(rank));
        if rank == last {
            return;
        }
        // The pair that was last is now at `rank`: its neighbors and heads point to it again.
        let Some(&moved) = self.pairs.get(rank) else {
            return;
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
            if let Some(slot) = self.payloads.get_mut(rank) {
                *slot = payload;
            }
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
            self.remove_pair(head);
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
        Ok(outcome)
    }

    fn unlink(&mut self, source: EntityHandle, target: EntityHandle) -> bool {
        match self.find(source, target) {
            Some(rank) => {
                self.remove_pair(rank);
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
            self.remove_pair(head);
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
                    self.remove_pair(head);
                }
            }
            OnTargetDestroyed::KeepDangling => {
                // Every pair of the ring dangles: no pair is relinked, the head alone cleared.
                let Some(head) = self.head(Ring::Target, target) else {
                    return;
                };
                let mut at = head;
                while let Some(pair) = self.pairs.get_mut(at) {
                    f(pair.source);
                    pair.target = EntityHandle::DANGLING;
                    at = rank_of(pair.next_of_target);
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

    fn trim(&mut self) -> u64 {
        let spare_pairs =
            (self.pairs.capacity() - self.pairs.len()).saturating_mul(size_of::<Pair>());
        let spare_payloads =
            (self.payloads.capacity() - self.payloads.len()).saturating_mul(size_of::<T>());
        self.pairs.shrink_to_fit();
        self.payloads.shrink_to_fit();
        self.sources
            .trim()
            .saturating_add(self.targets.trim())
            .saturating_add(
                u64::try_from(spare_pairs.saturating_add(spare_payloads)).unwrap_or(u64::MAX),
            )
    }

    fn bytes(&self) -> u64 {
        let pairs = self.pairs.capacity().saturating_mul(size_of::<Pair>());
        let payloads = self.payloads.capacity().saturating_mul(size_of::<T>());
        u64::try_from(pairs.saturating_add(payloads))
            .unwrap_or(u64::MAX)
            .saturating_add(self.sources.bytes())
            .saturating_add(self.targets.bytes())
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU32;

    use t3dd_base::RawHandle;

    use super::*;

    /// A link without a payload.
    #[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "pairs.mark")]
    struct Mark;

    /// The live entity of index `index`.
    fn entity(index: u32) -> EntityHandle {
        EntityHandle::from_raw(RawHandle::new(index, NonZeroU32::MIN))
    }

    /// Every pair of a target left dangling leaves its ring, whose head goes: once the sources
    /// are gone too, no page of the store is left.
    #[test]
    fn a_target_left_dangling_keeps_no_page() -> Result<(), EcsError> {
        let account =
            t3dd_alloc::declare_account("test.ecs.pairs").map_err(|_| EcsError::NoMemoryAccount)?;
        let mut store = pair_column_for::<Mark>(1024, account);
        let (target, sources) = (entity(0), [entity(1), entity(2), entity(3)]);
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
        store.trim();
        assert_eq!(store.bytes(), 0);
        Ok(())
    }
}
