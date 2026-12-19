//! The index of the stable identities of a world: `StableId → EntityHandle`, a table with open
//! addressing kept by the world, for the entities that carry `StableIdentity` only. It never
//! replaces: an identity already present is refused (docs/design/ecs.md §3.3). An identity is
//! unique within one world only: the worlds of a process share nothing.

use t3dd_base::StableId;
use t3dd_collections::FastMap;

use crate::entity::EntityHandle;
use crate::registry::error::EcsError;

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
    pub(crate) fn trim(&mut self) -> u64 {
        let before = self.bytes();
        self.entities.shrink_to_fit();
        before.saturating_sub(self.bytes())
    }

    /// The bytes of the table: its block whole, empty cases and bytes of control included.
    pub(crate) fn bytes(&self) -> u64 {
        crate::held::held_by_table(&self.entities)
    }
}
