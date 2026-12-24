//! The entities born of a system `predicted` while the window is open in the scope `all`
//! (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.17.2, amendment 82 point 11 (b)): that scope follows
//! them whatever their types, so that a going back undoes their birth, or their death, even
//! when none of their types is `predicted`. Lot L10b.
//!
//! An entity is known by its index and its generation: an index given to another entity never
//! passes for the one born before, and nothing has to be cleaned when an entity goes.

use crate::entity::EntityHandle;
use crate::entity::world::index_of;

/// The generation of the entity born of a system `predicted` at each index; 0 where none was.
#[derive(Default)]
pub(crate) struct BornPredicted {
    /// Whether the births are noted: the window is open in the scope `all`.
    keeps: bool,
    generations: Vec<u32>,
}

impl BornPredicted {
    /// Notes the births from now on (`keeps`), or forgets them all and their room.
    pub(crate) fn keep(&mut self, keeps: bool) {
        self.keeps = keeps;
        if !keeps {
            self.generations = Vec::new();
        }
    }

    /// Whether the births are noted.
    #[inline]
    pub(crate) fn keeps(&self) -> bool {
        self.keeps
    }

    /// Notes the birth of `entity`. The table grows with the highest index, by doubling: no
    /// allocation once it covers the entities of the world.
    pub(crate) fn note(&mut self, entity: EntityHandle) {
        let index = index_of(entity);
        if self.generations.len() <= index {
            self.generations.resize(index.saturating_add(1), 0);
        }
        if let Some(slot) = self.generations.get_mut(index) {
            *slot = entity.raw().generation().get();
        }
    }

    /// Whether `entity` was born of a system `predicted`, in the world or destroyed since.
    #[inline]
    pub(crate) fn has(&self, entity: EntityHandle) -> bool {
        self.generations
            .get(index_of(entity))
            .is_some_and(|&generation| generation == entity.raw().generation().get())
    }

    /// The bytes of the table.
    pub(crate) fn room_bytes(&self) -> u64 {
        crate::held::held_by(&self.generations)
    }
}
