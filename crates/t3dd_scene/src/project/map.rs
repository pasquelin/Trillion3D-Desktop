//! The map of a projection (docs/design/scene.md §3.11): for one document projected into one
//! world, the entity of each object, by its final identity. A document has one map per world
//! it is projected into; no map knows the others.

use t3dd_base::StableId;
use t3dd_collections::FastMap;
use t3dd_ecs::EntityHandle;

/// The entities of the objects of one document in one world.
#[derive(Default)]
pub struct ProjectionMap {
    /// The entity of each object projected, by final identity, with its rank in `order`.
    by_id: FastMap<StableId, (EntityHandle, u32)>,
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
        self.by_id.get(&id).map(|(entity, _)| *entity)
    }

    /// Whether the object `id` is projected.
    pub fn contains(&self, id: StableId) -> bool {
        self.by_id.contains_key(&id)
    }

    /// The objects projected and their entities.
    pub fn entries(&self) -> impl Iterator<Item = (StableId, EntityHandle)> + '_ {
        self.order
            .iter()
            .filter_map(|id| self.by_id.get(id).map(|(entity, _)| (*id, *entity)))
    }

    /// Records the entity of the object `id`; an object already projected takes the new
    /// entity.
    pub fn insert(&mut self, id: StableId, entity: EntityHandle) {
        let rank = t3dd_base::noise::saturated_u32(self.order.len());
        match self.by_id.get_mut(&id) {
            Some(found) => found.0 = entity,
            None => {
                self.by_id.insert(id, (entity, rank));
                self.order.push(id);
            }
        }
    }

    /// Forgets the object `id`: its entity, when it had one. The last object takes its place
    /// in the order: no walk.
    pub fn remove(&mut self, id: StableId) -> Option<EntityHandle> {
        let (entity, rank) = self.by_id.remove(&id)?;
        let at = rank as usize;
        self.order.swap_remove(at);
        if let Some(moved) = self.order.get(at)
            && let Some(found) = self.by_id.get_mut(moved)
        {
            found.1 = rank;
        }
        Some(entity)
    }

    /// An object projected and its entity, taken out of the map: what an unloading destroys,
    /// one at a time.
    pub fn pop(&mut self) -> Option<(StableId, EntityHandle)> {
        let id = self.order.pop()?;
        self.by_id.remove(&id).map(|(entity, _)| (id, entity))
    }

    /// Forgets every object, keeping the room.
    pub fn clear(&mut self) {
        self.by_id.clear();
        self.order.clear();
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU32;

    use t3dd_base::RawHandle;

    use super::*;

    fn entity(index: u32) -> EntityHandle {
        EntityHandle::from_raw(RawHandle::new(index, NonZeroU32::MIN))
    }

    #[test]
    fn a_map_forgets_an_object_without_a_walk_and_gives_back_the_rest() {
        let mut map = ProjectionMap::new();
        let ids = [1_u128, 2, 3, 4].map(StableId::from_bits);
        for (index, id) in (0_u32..).zip(ids) {
            map.insert(id, entity(index));
        }
        assert_eq!(map.len(), 4);
        assert_eq!(map.entity(ids[1]), Some(entity(1)));
        assert_eq!(map.remove(ids[0]), Some(entity(0)));
        assert_eq!(map.remove(ids[0]), None);
        assert!(!map.contains(ids[0]));
        // The last object took the place of the one removed, and is still found by its rank.
        assert_eq!(map.remove(ids[3]), Some(entity(3)));
        map.insert(ids[2], entity(9));
        let mut seen: Vec<_> = core::iter::from_fn(|| map.pop()).collect();
        seen.sort_by_key(|(id, _)| *id);
        assert_eq!(seen, [(ids[1], entity(1)), (ids[2], entity(9))]);
        assert!(map.is_empty());
    }
}
