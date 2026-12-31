//! The rows of one type changed since a version (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/010-grands-mondes-interface-effets-et-son.md §3.22.3): a subscription
//! to a field reads them, never a poll. A type whose version did not move reads nothing; a
//! column whose version did not move is skipped, so is a chunk whose mark did not; the rows of
//! a chunk are found 64 at a time by their marks; a type marked by chunk gives every row of a
//! chunk that changed. No allocation.

use t3dd_reflect::Reflect;

use crate::change::WorldVersion;
use crate::entity::EntityHandle;
use crate::entity::world::{StorageShare, World, WorldCells};
use crate::registry::ComponentKey;
use crate::registry::error::{BorrowNow, EcsError};

/// The rows of one type changed since a version, to walk (`World::changed_rows`).
pub struct ChangedRows<'w> {
    cells: &'w WorldCells,
    key: ComponentKey,
    since: WorldVersion,
}

/// What a walk of `ChangedRows` read.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct ChangedRowsReport {
    /// The chunks whose marks were read: those of the columns that changed.
    pub chunks_read: u64,
    /// The rows given: those that changed.
    pub rows_read: u64,
}

impl ChangedRows<'_> {
    /// Calls `f` with the entity and the value of each row of the type changed after the
    /// version, archetype by archetype in their order of creation, then in the order of the
    /// rows. The store is borrowed in shared mode once, each chunk read once; the walk stops at
    /// the first error. `QueryRefused` for a type without a column of the archetypes (a marker,
    /// a keyed type, a link).
    pub fn for_each(
        &self,
        f: &mut dyn FnMut(EntityHandle, &dyn Reflect),
    ) -> Result<ChangedRowsReport, EcsError> {
        let cells = self.cells;
        let since = self.since.0;
        let mut report = ChangedRowsReport::default();
        if !cells.stores.has_store(self.key) {
            return Err(EcsError::QueryRefused {
                ty: cells.types.name_of(self.key),
                reason: "its rows are not in a column of the archetypes",
            });
        }
        if cells.stores.type_version(self.key)? <= since {
            return Ok(report);
        }
        let store = cells.stores.borrow_store(self.key)?;
        let layouts = cells.stores.read_layouts()?;
        let archetypes = cells.archetypes.shared()?;
        let mut failed = None;
        for (archetype, described) in archetypes.iter() {
            if !described.has(self.key) || store.column_version(archetype)? <= since {
                continue;
            }
            layouts.chunks_from(archetype, 0, &mut |block, _| {
                report.chunks_read += 1;
                let given = layouts
                    .chunk_entities(archetype, block)
                    .and_then(|entities| {
                        store.changed_rows(archetype, block, since, &mut |offset, value| {
                            let at = usize::try_from(offset).unwrap_or(usize::MAX);
                            if let Some(&entity) = entities.get(at) {
                                f(entity, value);
                            }
                        })
                    });
                match given {
                    Ok(given) => {
                        report.rows_read += u64::from(given);
                        true
                    }
                    Err(error) => {
                        failed = Some(error);
                        false
                    }
                }
            })?;
            if let Some(error) = failed {
                return Err(error);
            }
        }
        Ok(report)
    }
}

impl WorldCells {
    /// The rows of the type of `key` changed after `since`, to walk.
    pub(crate) fn changed_rows(&self, key: ComponentKey, since: WorldVersion) -> ChangedRows<'_> {
        ChangedRows {
            cells: self,
            key,
            since,
        }
    }
}

impl World {
    /// The rows of the type of `key` changed after `since`, to walk without allocation: what a
    /// binding of the interface subscribes to. Writes nothing: a reader outside the game keeps
    /// its own version.
    pub fn changed_rows(&self, key: ComponentKey, since: WorldVersion) -> ChangedRows<'_> {
        self.cells.changed_rows(key, since)
    }
}

impl StorageShare {
    /// The rows of the type of `key` changed after `since`, as `World::changed_rows`.
    pub fn changed_rows(&self, key: ComponentKey, since: WorldVersion) -> ChangedRows<'_> {
        self.cells.changed_rows(key, since)
    }
}
