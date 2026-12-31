//! The index of the stable identities of a world: `StableId → EntityHandle`, a table with open
//! addressing kept by the world, for the entities that carry `StableIdentity` only. It never
//! replaces: an identity already present is refused (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/003-architecture-crates-identites-et-stockage.md §3.3). An identity is
//! unique within one world only: the worlds of a process share nothing.

use t3dd_base::StableId;
use t3dd_collections::FastMap;

use crate::entity::EntityHandle;
use crate::registry::error::EcsError;
use crate::room_to_free::RoomToFree;

/// The index of the stable identities of one world.
#[derive(Debug, Default)]
pub(crate) struct StableIndex {
    entities: FastMap<StableId, EntityHandle>,
}

impl StableIndex {
    /// The entity that holds `id`.
    pub(crate) fn find(&self, id: StableId) -> Option<EntityHandle> {
        self.entities.get(&id).copied()
    }

    /// Fails with `IdentityTaken` when another entity holds `id`.
    pub(crate) fn check_free(&self, id: StableId, entity: EntityHandle) -> Result<(), EcsError> {
        match self.find(id) {
            Some(existing) if existing != entity => Err(EcsError::IdentityTaken { existing }),
            _ => Ok(()),
        }
    }

    /// Gives `id` to `entity`; refused, nothing changed, when another entity holds it.
    pub(crate) fn insert(&mut self, id: StableId, entity: EntityHandle) -> Result<(), EcsError> {
        self.check_free(id, entity)?;
        self.entities.insert(id, entity);
        Ok(())
    }

    /// Takes `id` back from `entity`, if it holds it.
    pub(crate) fn remove(&mut self, id: StableId, entity: EntityHandle) {
        if self.find(id) == Some(entity) {
            self.entities.remove(&id);
        }
    }

    /// The count of identities.
    pub(crate) fn len(&self) -> usize {
        self.entities.len()
    }

    /// Every identity and its entity, in no order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (StableId, EntityHandle)> + '_ {
        self.entities.iter().map(|(id, entity)| (*id, *entity))
    }

    /// Gives back the spare room of the table; returns the bytes given back. The table is made
    /// again only in a block at most half as large as its own, so the new one, held beside the
    /// old for the time of the move, never takes more than what the trim gives back; nothing
    /// moves when no smaller block holds the identities.
    pub(crate) fn trim(&mut self, gone: &mut RoomToFree) -> u64 {
        let before = self.bytes();
        // What a table made for the identities held takes, its control bytes included, known
        // without making it.
        type Entry = (StableId, EntityHandle);
        let need = u64::try_from(t3dd_collections::table_bytes(
            self.entities.len(),
            size_of::<Entry>(),
            align_of::<Entry>(),
        ))
        .unwrap_or(u64::MAX);
        let mut made = FastMap::default();
        if before > 0
            && (self.entities.is_empty()
                || need.saturating_mul(
                    u64::try_from(crate::room_to_free::MOVE_DIVISOR).unwrap_or(u64::MAX),
                ) <= before)
            && made.try_reserve(self.entities.len()).is_ok()
        {
            made.extend(self.entities.iter().map(|(id, entity)| (*id, *entity)));
            gone.keep(core::mem::replace(&mut self.entities, made));
        }
        before.saturating_sub(self.bytes())
    }

    /// The bytes of the table: its block whole, empty cases and bytes of control included.
    pub(crate) fn bytes(&self) -> u64 {
        crate::held::held_by_table(&self.entities)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A trim of the index takes, for the time of its move, a block no larger than what it gives
    /// back, and moves nothing once no smaller block holds the identities.
    #[test]
    fn a_trim_takes_no_more_than_it_gives_back() -> Result<(), EcsError> {
        let mut index = StableIndex::default();
        let entity = |at: u32| EntityHandle::first_of(at);
        let id = |at: u32| StableId::from_bits(u128::from(at) + 1);
        for at in 0..5000 {
            index.insert(id(at), entity(at))?;
        }
        for at in 700..5000 {
            index.remove(id(at), entity(at));
        }
        let given = index.trim(&mut RoomToFree::default());
        assert!(given > 0);
        assert!(index.bytes() <= given, "{} for {given}", index.bytes());
        let moved = t3dd_base::test_support::allocations_of!(|| assert_eq!(
            index.trim(&mut RoomToFree::default()),
            0
        ));
        assert_eq!(moved, 0);
        assert_eq!(index.len(), 700);
        assert_eq!(index.find(id(699)), Some(entity(699)));
        Ok(())
    }
}
