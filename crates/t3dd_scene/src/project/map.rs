//! The map of a projection (docs/design/scene.md §3.11): for one document projected into one
//! world, the entity of each object, by its final identity, and the hierarchy of the objects
//! projected — each linked to its parent and to its siblings both ways — so that a removal
//! walks only what it removes. A document has one map per world it is projected into; no map
//! knows the others. A map is made off the frame (`ProjectionPlan::map_of`), parents first.

use t3dd_base::StableId;
use t3dd_collections::FastMap;
use t3dd_ecs::EntityHandle;

/// One object projected.
#[derive(Clone, Copy, Debug)]
struct Entry {
    entity: EntityHandle,
    /// Its rank in `order`.
    rank: u32,
    /// Its parent, as the plan gives it, in the map or not yet: an object projected on demand
    /// is linked under it when it is installed.
    parent: Option<StableId>,
    /// Its first child and its siblings: objects of the map.
    first_child: Option<StableId>,
    previous: Option<StableId>,
    next: Option<StableId>,
}

/// The entities of the objects of one document in one world.
#[derive(Clone, Default)]
pub struct ProjectionMap {
    by_id: FastMap<StableId, Entry>,
    /// The objects projected: what an unloading walks, never the world.
    order: Vec<StableId>,
}

impl ProjectionMap {
    /// An empty map.
    pub fn new() -> Self {
        Self::default()
    }

    /// The count of objects projected.
    pub fn len(&self) -> usize {
        self.order.len()
    }

    /// Whether no object is projected.
    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// The entity of the object `id`, when it is projected.
    pub fn entity(&self, id: StableId) -> Option<EntityHandle> {
        self.by_id.get(&id).map(|entry| entry.entity)
    }

    /// Whether the object `id` is projected.
    pub fn contains(&self, id: StableId) -> bool {
        self.by_id.contains_key(&id)
    }

    /// The objects projected and their entities.
    pub(crate) fn entries(&self) -> impl Iterator<Item = (StableId, EntityHandle)> + '_ {
        self.order
            .iter()
            .filter_map(|id| self.by_id.get(id).map(|entry| (*id, entry.entity)))
    }

    /// Records the entity of the object `id`, under `parent` when the map holds it; an object
    /// already projected takes the new entity and keeps its place.
    pub fn insert(&mut self, id: StableId, entity: EntityHandle, parent: Option<StableId>) {
        if let Some(found) = self.by_id.get_mut(&id) {
            found.entity = entity;
            return;
        }
        let linked = parent.filter(|parent| self.by_id.contains_key(parent));
        let next = linked.and_then(|parent| self.by_id.get(&parent)?.first_child);
        if let Some(parent) = linked.and_then(|parent| self.by_id.get_mut(&parent)) {
            parent.first_child = Some(id);
        }
        if let Some(next) = next.and_then(|next| self.by_id.get_mut(&next)) {
            next.previous = Some(id);
        }
        let rank = t3dd_base::noise::saturated_u32(self.order.len());
        self.by_id.insert(
            id,
            Entry {
                entity,
                rank,
                parent,
                first_child: None,
                previous: None,
                next,
            },
        );
        self.order.push(id);
    }

    /// The entry at `rank` of the order: its identity, entity and parent; what an
    /// installation walks with a cursor, parents first.
    pub(crate) fn entry_at(
        &self,
        rank: usize,
    ) -> Option<(StableId, EntityHandle, Option<StableId>)> {
        let id = *self.order.get(rank)?;
        self.by_id
            .get(&id)
            .map(|entry| (id, entry.entity, entry.parent))
    }

    /// Forgets the object `id`, as `remove`, its children first given to `children`: what a
    /// removal walks, one object at a time, never the map.
    pub(crate) fn take(
        &mut self,
        id: StableId,
        children: &mut Vec<StableId>,
    ) -> Option<EntityHandle> {
        let mut child = self.by_id.get(&id)?.first_child;
        while let Some(at) = child {
            children.push(at);
            child = self.by_id.get(&at).and_then(|entry| entry.next);
        }
        self.remove(id)
    }

    /// Forgets the object `id`: its entity, when it had one. Its siblings are linked past it;
    /// its children, if any are left, have no parent in the map. The last object takes its
    /// place in the order: no walk.
    pub fn remove(&mut self, id: StableId) -> Option<EntityHandle> {
        let entry = self.by_id.remove(&id)?;
        if let Some(previous) = entry.previous.and_then(|at| self.by_id.get_mut(&at)) {
            previous.next = entry.next;
        } else if let Some(parent) = entry.parent.and_then(|at| self.by_id.get_mut(&at))
            && parent.first_child == Some(id)
        {
            parent.first_child = entry.next;
        }
        if let Some(next) = entry.next.and_then(|at| self.by_id.get_mut(&at)) {
            next.previous = entry.previous;
        }
        let mut child = entry.first_child;
        while let Some(at) = child.and_then(|at| self.by_id.get_mut(&at)) {
            at.parent = None;
            child = at.next;
        }
        let at = entry.rank as usize;
        self.order.swap_remove(at);
        if let Some(moved) = self.order.get(at)
            && let Some(found) = self.by_id.get_mut(moved)
        {
            found.rank = entry.rank;
        }
        Some(entry.entity)
    }

    /// An object projected and its entity, taken out of the map: what an unloading destroys,
    /// one at a time.
    pub fn pop(&mut self) -> Option<(StableId, EntityHandle)> {
        let id = *self.order.last()?;
        self.remove(id).map(|entity| (id, entity))
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::RawHandle;

    use super::*;

    fn entity(index: u32) -> EntityHandle {
        EntityHandle::from_raw(RawHandle::new(index, core::num::NonZeroU32::MIN))
    }

    /// Takes `id` and everything under it, as a removal does: what it took, in order.
    fn take_under(map: &mut ProjectionMap, id: StableId) -> Vec<StableId> {
        let mut pending = vec![id];
        let mut taken = Vec::new();
        while let Some(at) = pending.pop() {
            if map.take(at, &mut pending).is_some() {
                taken.push(at);
            }
        }
        taken
    }

    #[test]
    fn a_map_takes_out_a_subtree_without_a_walk_of_the_rest() {
        let mut map = ProjectionMap::new();
        let ids = [1_u128, 2, 3, 4, 5, 6].map(StableId::from_bits);
        let [root, left, right, leaf, other, late] = ids;
        map.insert(root, entity(0), None);
        map.insert(left, entity(1), Some(root));
        map.insert(right, entity(2), Some(root));
        map.insert(leaf, entity(3), Some(left));
        map.insert(other, entity(4), None);
        // An object whose parent comes later is not linked, and never unlinks another child.
        map.insert(late, entity(5), Some(StableId::from_bits(9)));
        assert_eq!(
            map.entry_at(5),
            Some((late, entity(5), Some(StableId::from_bits(9))))
        );
        assert_eq!(take_under(&mut map, left), [left, leaf]);
        assert_eq!(take_under(&mut map, root), [root, right]);
        assert_eq!(map.remove(other), Some(entity(4)));
        assert_eq!(map.remove(other), None);
        let mut seen: Vec<_> = core::iter::from_fn(|| map.pop()).collect();
        seen.sort_by_key(|(id, _)| *id);
        assert_eq!(seen, [(late, entity(5))]);
        assert!(map.is_empty());
    }
}
