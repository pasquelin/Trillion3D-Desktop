//! The map of a projection (docs/design/scene.md §3.11): for one document projected into one
//! world, the entity of each object, by its final identity, and the hierarchy of the objects
//! projected — each linked to its parent and to its siblings both ways — so that a removal
//! walks only what it removes, one object at a time. An object whose parent is not in the map
//! waits in a table of orphans, by its parent, and is adopted when that parent comes. A
//! document has one map per world it is projected into; no map knows the others. A map is
//! made off the frame (`ProjectionPlan::map_of`), parents first.

use t3dd_base::StableId;
use t3dd_collections::FastMap;
use t3dd_ecs::EntityHandle;

/// One object projected.
#[derive(Clone, Copy, Debug)]
struct Entry {
    entity: EntityHandle,
    /// Its rank in `order`.
    rank: u32,
    /// Its parent, as the plan gives it, in the map or not yet.
    parent: Option<StableId>,
    /// Its first child, and its siblings — under its parent, or among the orphans of its
    /// parent while that parent is not in the map.
    first_child: Option<StableId>,
    previous: Option<StableId>,
    next: Option<StableId>,
}

impl Entry {
    /// Its entity, unless it is a mark: a row the world refused (`EntityHandle::DANGLING`).
    fn live(&self) -> Option<EntityHandle> {
        (self.entity != EntityHandle::DANGLING).then_some(self.entity)
    }
}

/// A step of a removal: an object to take out, and whether its next sibling goes too (every
/// object under a root named, never a sibling of the root).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Taking {
    /// The object.
    pub(crate) id: StableId,
    /// Whether it lies under an object taken out: its links are not mended, they go with it.
    pub(crate) under: bool,
}

/// The entities of the objects of one document in one world.
#[derive(Clone, Default)]
pub struct ProjectionMap {
    by_id: FastMap<StableId, Entry>,
    /// The objects projected: what an unloading walks, never the world.
    order: Vec<StableId>,
    /// The first object waiting for each parent that is not in the map.
    orphans: FastMap<StableId, StableId>,
    /// The entries that are marks: rows the world refused.
    marks: usize,
}

impl ProjectionMap {
    /// An empty map.
    pub fn new() -> Self {
        Self::default()
    }

    /// The count of objects projected: their entities live, the marks of the rows the world
    /// refused left out.
    pub fn len(&self) -> usize {
        self.order.len().saturating_sub(self.marks)
    }

    /// Whether no object is projected.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether the map holds nothing at all, marks included.
    pub(crate) fn is_drained(&self) -> bool {
        self.order.is_empty()
    }

    /// The entity of the object `id`, when it is projected (never for a mark).
    pub fn entity(&self, id: StableId) -> Option<EntityHandle> {
        self.by_id.get(&id).and_then(Entry::live)
    }

    /// Turns the entry at `rank` into a mark: a row the world refused, which holds no entity but
    /// keeps its place in the hierarchy, so that the objects under it are still reached from
    /// its parent. Constant work, the order unchanged.
    pub(crate) fn mark_at(&mut self, rank: usize) {
        let Some(id) = self.order.get(rank) else {
            return;
        };
        if let Some(entry) = self.by_id.get_mut(id)
            && entry.entity != EntityHandle::DANGLING
        {
            entry.entity = EntityHandle::DANGLING;
            self.marks += 1;
        }
    }

    /// Whether the object `id` is projected: its entity lives. A mark (a row the world
    /// refused) is not, and can be asked again.
    pub fn contains(&self, id: StableId) -> bool {
        self.entity(id).is_some()
    }

    /// Records the entity of the object `id`, under `parent`: linked under it when the map
    /// holds it, kept among its orphans otherwise. An object that was waiting for `id` is
    /// adopted. An object already projected takes the new entity and keeps its place. Constant
    /// work, whatever the count of children. Whether a mark came back to life with objects
    /// under it: their entities still name the entity the world refused, and are to be linked
    /// to the new one.
    pub fn insert(&mut self, id: StableId, entity: EntityHandle, parent: Option<StableId>) -> bool {
        if let Some(found) = self.by_id.get_mut(&id) {
            let was_mark = found.entity == EntityHandle::DANGLING;
            let is_mark = entity == EntityHandle::DANGLING;
            found.entity = entity;
            let has_children = found.first_child.is_some();
            match (was_mark, is_mark) {
                (true, false) => self.marks = self.marks.saturating_sub(1),
                (false, true) => self.marks += 1,
                _ => {}
            }
            return was_mark && !is_mark && has_children;
        }
        let next = match parent {
            Some(parent) => match self.by_id.get_mut(&parent) {
                Some(found) => found.first_child.replace(id),
                None => self.orphans.insert(parent, id),
            },
            None => None,
        };
        if let Some(next) = next.and_then(|next| self.by_id.get_mut(&next)) {
            next.previous = Some(id);
        }
        if entity == EntityHandle::DANGLING {
            self.marks += 1;
        }
        let rank = t3dd_base::noise::saturated_u32(self.order.len());
        self.by_id.insert(
            id,
            Entry {
                entity,
                rank,
                parent,
                first_child: self.orphans.remove(&id),
                previous: None,
                next,
            },
        );
        self.order.push(id);
        false
    }

    /// The first object under `id` in the map, then each next one by `next_of`: the chain a
    /// mark brought back to life walks to link what lies under it.
    pub(crate) fn first_child_of(&self, id: StableId) -> Option<StableId> {
        self.by_id.get(&id).and_then(|entry| entry.first_child)
    }

    /// The object after `id` among the children of its parent.
    pub(crate) fn next_of(&self, id: StableId) -> Option<StableId> {
        self.by_id.get(&id).and_then(|entry| entry.next)
    }

    /// The entry at `rank` of the order: its identity, entity and parent; what an
    /// installation walks with a cursor.
    pub(crate) fn entry_at(
        &self,
        rank: usize,
    ) -> Option<(StableId, EntityHandle, Option<StableId>)> {
        let id = *self.order.get(rank)?;
        self.by_id
            .get(&id)
            .map(|entry| (id, entry.entity, entry.parent))
    }

    /// Takes out the object of `taking`, one step of a removal, constant work: its first child
    /// and, under a root, its next sibling go to `pending`. A root is unlinked from its
    /// siblings and its parent; an object under it is not, its links going with it.
    pub(crate) fn take(
        &mut self,
        taking: Taking,
        pending: &mut Vec<Taking>,
    ) -> Option<EntityHandle> {
        let entry = *self.by_id.get(&taking.id)?;
        if let Some(child) = entry.first_child {
            pending.push(Taking {
                id: child,
                under: true,
            });
        }
        if taking.under {
            if let Some(next) = entry.next {
                pending.push(Taking {
                    id: next,
                    under: true,
                });
            }
            self.forget(taking.id, entry.rank);
            entry.live()
        } else {
            // Its children go with it: none is left an orphan.
            if let Some(found) = self.by_id.get_mut(&taking.id) {
                found.first_child = None;
            }
            self.remove(taking.id)
        }
    }

    /// Forgets the object `id`: its entity, when it had one (never for a mark). Its siblings are
    /// linked past it;
    /// its children, if it has any, wait for it among the orphans. Constant work.
    pub fn remove(&mut self, id: StableId) -> Option<EntityHandle> {
        let entry = *self.by_id.get(&id)?;
        if let Some(previous) = entry.previous.and_then(|at| self.by_id.get_mut(&at)) {
            previous.next = entry.next;
        } else if let Some(parent) = entry.parent {
            match self.by_id.get_mut(&parent) {
                Some(found) if found.first_child == Some(id) => found.first_child = entry.next,
                None if self.orphans.get(&parent) == Some(&id) => match entry.next {
                    Some(next) => {
                        self.orphans.insert(parent, next);
                    }
                    None => {
                        self.orphans.remove(&parent);
                    }
                },
                Some(_) | None => {}
            }
        }
        if let Some(next) = entry.next.and_then(|at| self.by_id.get_mut(&at)) {
            next.previous = entry.previous;
        }
        if let Some(child) = entry.first_child {
            self.orphans.insert(id, child);
        }
        self.forget(id, entry.rank);
        entry.live()
    }

    /// Takes the object `id`, at `rank`, out of the table and of the order: the last object
    /// takes its place in the order, no walk.
    fn forget(&mut self, id: StableId, rank: u32) {
        if self
            .by_id
            .remove(&id)
            .is_some_and(|entry| entry.entity == EntityHandle::DANGLING)
        {
            self.marks = self.marks.saturating_sub(1);
        }
        let at = rank as usize;
        self.order.swap_remove(at);
        if let Some(moved) = self.order.get(at)
            && let Some(found) = self.by_id.get_mut(moved)
        {
            found.rank = rank;
        }
    }

    /// The next entry of a map emptied whole (an unloading), taken out: its entity, `None` for
    /// a mark. Its links are not mended, every object going.
    pub(crate) fn drain_next(&mut self) -> Option<Option<EntityHandle>> {
        let id = self.order.pop()?;
        if self.order.is_empty() {
            self.orphans.clear();
        }
        let entity = self.by_id.remove(&id).and_then(|entry| entry.live());
        if entity.is_none() {
            self.marks = self.marks.saturating_sub(1);
        }
        Some(entity)
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::RawHandle;

    use super::*;

    fn entity(index: u32) -> EntityHandle {
        EntityHandle::from_raw(RawHandle::new(index, core::num::NonZeroU32::MIN))
    }

    /// Takes `id` and everything under it, as a removal does: what it took, and the most steps
    /// a single object cost (the objects it pushed).
    fn take_under(map: &mut ProjectionMap, id: StableId) -> (Vec<StableId>, usize) {
        let mut pending = vec![Taking { id, under: false }];
        let mut taken = Vec::new();
        let mut most = 0;
        while let Some(at) = pending.pop() {
            let before = pending.len();
            if map.take(at, &mut pending).is_some() {
                taken.push(at.id);
            }
            most = most.max(pending.len().saturating_sub(before));
        }
        (taken, most)
    }

    #[test]
    fn a_map_takes_out_a_subtree_without_a_walk_of_the_rest() {
        let mut map = ProjectionMap::new();
        let ids = [1_u128, 2, 3, 4, 5].map(StableId::from_bits);
        let [root, left, right, leaf, other] = ids;
        map.insert(root, entity(0), None);
        map.insert(left, entity(1), Some(root));
        map.insert(right, entity(2), Some(root));
        map.insert(leaf, entity(3), Some(left));
        map.insert(other, entity(4), None);
        let (mut taken, _) = take_under(&mut map, left);
        taken.sort();
        assert_eq!(taken, [left, leaf]);
        let (mut taken, _) = take_under(&mut map, root);
        taken.sort();
        assert_eq!(taken, [root, right]);
        assert_eq!(map.remove(other), Some(entity(4)));
        assert_eq!(map.remove(other), None);
        assert!(map.is_empty());
    }

    #[test]
    fn an_object_installed_before_its_parent_is_adopted() {
        let mut map = ProjectionMap::new();
        let [parent, first, second, top] = [1_u128, 2, 3, 4].map(StableId::from_bits);
        map.insert(first, entity(1), Some(parent));
        map.insert(second, entity(2), Some(parent));
        map.insert(top, entity(3), None);
        map.insert(parent, entity(0), Some(top));
        let (mut taken, _) = take_under(&mut map, top);
        taken.sort();
        assert_eq!(taken, [parent, first, second, top]);
        assert!(map.is_empty());
    }

    /// A root of 200 000 direct children: each step of its removal costs the same, constant
    /// work — never a walk of the children.
    #[test]
    fn a_step_of_a_removal_costs_the_same_whatever_the_children() {
        let mut map = ProjectionMap::new();
        let root = StableId::from_bits(1);
        map.insert(root, entity(0), None);
        for index in 1..=200_000_u32 {
            map.insert(
                StableId::from_bits(u128::from(index) + 1),
                entity(index),
                Some(root),
            );
        }
        let (taken, most) = take_under(&mut map, root);
        assert_eq!(taken.len(), 200_001);
        assert!(most <= 2, "a step pushed {most} objects");
        assert!(map.is_empty());
    }

    /// A row the world refused, between a root and a leaf, is a mark: it counts for nothing,
    /// gives no entity, and the leaf is still reached from the root.
    #[test]
    fn a_mark_keeps_what_lies_under_it_reachable() {
        let mut map = ProjectionMap::new();
        let [root, middle, leaf] = [1_u128, 2, 3].map(StableId::from_bits);
        map.insert(root, entity(0), None);
        map.insert(middle, entity(1), Some(root));
        map.insert(leaf, entity(2), Some(middle));
        map.mark_at(1);
        map.mark_at(1);
        assert_eq!(map.len(), 2);
        assert_eq!(map.entity(middle), None);
        let (mut taken, _) = take_under(&mut map, root);
        taken.sort();
        assert_eq!(taken, [root, leaf]);
        assert!(map.is_drained());
        // Emptied whole, a mark gives no entity.
        map.insert(root, entity(0), None);
        map.insert(middle, EntityHandle::DANGLING, Some(root));
        assert_eq!(map.len(), 1);
        let mut drained = Vec::new();
        while let Some(entity) = map.drain_next() {
            drained.push(entity);
        }
        assert_eq!(drained, [None, Some(entity(0))]);
        assert!(map.is_empty() && map.is_drained());
    }
}
