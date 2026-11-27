//! One row of one dense type of one entity, read or written by its handle, typed: what the
//! keeper of the hierarchy and the reads of the links do in an exclusive node or a tool, never
//! in a task.

use crate::entity::EntityHandle;
use crate::entity::world::WorldCells;
use crate::query::SameBits;
use crate::registry::ComponentKey;
use crate::registry::decl::Component;
use crate::registry::error::EcsError;

/// The value of the type `key` (of `T`) of `entity`; `None` when it has none. `Stale` for an
/// entity that is not live.
pub(crate) fn read_row<T: Component + Copy>(
    cells: &WorldCells,
    key: ComponentKey,
    entity: EntityHandle,
) -> Result<Option<T>, EcsError> {
    let location = cells.entities()?.locate(entity)?;
    if !cells.archetypes()?.get(location.archetype)?.has(key) {
        return Ok(None);
    }
    let (block, offset) = cells.stores.block_of(location.archetype, location.row)?;
    let store = cells.stores.borrow_store(key)?;
    let rows = store.block::<T>(location.archetype, block)?;
    Ok(usize::try_from(offset)
        .ok()
        .and_then(|offset| rows.get(offset))
        .copied())
}

/// Writes `value` into the row of the type `key` (of `T`) of `entity` when its bits differ, the
/// row marked at `version`, as a tracked write; returns whether the entity has the type. Moves
/// nothing.
pub(crate) fn write_row<T: Component + SameBits>(
    cells: &WorldCells,
    key: ComponentKey,
    entity: EntityHandle,
    value: T,
    version: u64,
) -> Result<bool, EcsError> {
    let location = cells.entities()?.locate(entity)?;
    if !cells.archetypes()?.get(location.archetype)?.has(key) {
        return Ok(false);
    }
    let (block, offset) = cells.stores.block_of(location.archetype, location.row)?;
    let offset = usize::try_from(offset).map_err(|_| EcsError::NoSuchRow)?;
    let store = cells.stores.borrow_store(key)?;
    let mut chunk = store.chunk_mut::<T>(location.archetype, block)?;
    let (rows, marks) = chunk.parts_mut();
    let slot = rows.get_mut(offset).ok_or(EcsError::NoSuchRow)?;
    if !slot.same_bits(&value) {
        *slot = value;
        marks.mark(offset, version);
        chunk.raise_column_version(version);
        cells.stores.raise_type_version(key, version);
    }
    Ok(true)
}
