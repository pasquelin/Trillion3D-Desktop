//! One row of one dense type of one entity, read or written by its handle or by its place,
//! typed: what the keeper of the hierarchy and the reads of the links do in an exclusive node or
//! a tool, never in a task.

use crate::entity::EntityHandle;
use crate::entity::table::Location;
use crate::entity::world::WorldCells;
use crate::query::SameBits;
use crate::registry::decl::Component;
use crate::registry::error::EcsError;
use crate::registry::{ArchetypeId, ComponentKey};
use crate::storage::BlockIndex;

/// Where a row is: its archetype, its chunk, and its offset in the chunk.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ChunkRow {
    pub(crate) archetype: ArchetypeId,
    pub(crate) block: BlockIndex,
    pub(crate) offset: usize,
}

/// The chunk and the offset of the row at `location`, and its archetype.
pub(crate) fn row_at(cells: &WorldCells, location: Location) -> Result<ChunkRow, EcsError> {
    let (block, offset) = cells.stores.block_of(location.archetype, location.row)?;
    Ok(ChunkRow {
        archetype: location.archetype,
        block,
        offset: usize::try_from(offset).map_err(|_| EcsError::NoSuchRow)?,
    })
}

/// The row of the live `entity`; `Stale` for an entity that is not live.
fn chunk_row(cells: &WorldCells, entity: EntityHandle) -> Result<ChunkRow, EcsError> {
    row_at(cells, cells.entities()?.locate(entity)?)
}

/// The value of the type `key` (of `T`) of the row at `at`; `None` when its archetype has none.
pub(crate) fn read_at<T: Component + Copy>(
    cells: &WorldCells,
    key: ComponentKey,
    at: ChunkRow,
) -> Result<Option<T>, EcsError> {
    if !cells.archetypes()?.get(at.archetype)?.has(key) {
        return Ok(None);
    }
    read_held(cells, key, at)
}

/// The value of the type `key` (of `T`) of the row at `at`, whose archetype the caller read to
/// hold it: no second read of the bits of the archetype.
pub(crate) fn read_held<T: Component + Copy>(
    cells: &WorldCells,
    key: ComponentKey,
    at: ChunkRow,
) -> Result<Option<T>, EcsError> {
    let store = cells.stores.borrow_store(key)?;
    let rows = store.block::<T>(at.archetype, at.block)?;
    Ok(rows.get(at.offset).copied())
}

/// Writes `value` into the row at `at` of the type `key` (of `T`), which its archetype holds,
/// when its bits differ, the row marked at `version`, as a tracked write; whether it wrote.
/// Moves nothing.
pub(crate) fn write_at<T: Component + SameBits>(
    cells: &WorldCells,
    key: ComponentKey,
    at: ChunkRow,
    value: T,
    version: u64,
) -> Result<bool, EcsError> {
    edit_at(cells, key, at, version, |slot: &mut T| {
        if slot.same_bits(&value) {
            return false;
        }
        *slot = value;
        true
    })
}

/// Marks the row at `at` of the type `key` (of `T`), which its archetype holds, as written at
/// `version`, its value unchanged: what makes a row an input that changed.
pub(crate) fn mark_at<T: Component>(
    cells: &WorldCells,
    key: ComponentKey,
    at: ChunkRow,
    version: u64,
) -> Result<(), EcsError> {
    edit_at(cells, key, at, version, |_: &mut T| true).map(|_| ())
}

/// Hands the row at `at` of the type `key` (of `T`), which its archetype holds, to `edit`,
/// which says whether it wrote it: then the row is marked at `version`, as a tracked write.
/// Whether it wrote.
fn edit_at<T: Component>(
    cells: &WorldCells,
    key: ComponentKey,
    at: ChunkRow,
    version: u64,
    edit: impl FnOnce(&mut T) -> bool,
) -> Result<bool, EcsError> {
    let store = cells.stores.borrow_store(key)?;
    let mut chunk = store.chunk_mut::<T>(at.archetype, at.block)?;
    let (rows, meta) = chunk.parts_mut();
    let slot = rows.get_mut(at.offset).ok_or(EcsError::NoSuchRow)?;
    if !edit(slot) {
        return Ok(false);
    }
    meta.marks_mut().mark(at.offset, version);
    chunk.raise_column_version(version);
    cells.stores.raise_type_version(key, version);
    Ok(true)
}

/// The value of the type `key` (of `T`) of `entity`; `None` when it has none. `Stale` for an
/// entity that is not live.
pub(crate) fn read_row<T: Component + Copy>(
    cells: &WorldCells,
    key: ComponentKey,
    entity: EntityHandle,
) -> Result<Option<T>, EcsError> {
    read_at(cells, key, chunk_row(cells, entity)?)
}

/// Writes `value` into the row of the type `key` (of `T`) of `entity` when its bits differ, the
/// row marked at `version`, as a tracked write; `None` when the entity has not the type, else
/// whether it wrote. Moves nothing.
pub(crate) fn write_row<T: Component + SameBits>(
    cells: &WorldCells,
    key: ComponentKey,
    entity: EntityHandle,
    value: T,
    version: u64,
) -> Result<Option<bool>, EcsError> {
    let at = chunk_row(cells, entity)?;
    if !cells.archetypes()?.get(at.archetype)?.has(key) {
        return Ok(None);
    }
    write_at(cells, key, at, value, version).map(Some)
}
