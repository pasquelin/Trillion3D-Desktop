//! The gate of the storage (docs/design/ecs.md §10, « La porte interne du stockage »).
//!
//! Below the gate, and only here: the memory of the columns of each pair (archetype, dense
//! type), in chunks; the chunks kept in reserve and what goes back at `trim`; where each row
//! of an archetype sits (its chunk, its group) and which entity it holds; the counters of the
//! borrows of the stores and of the chunks (form B, `atomic_refcell`). Everything else in the
//! crate — the table of entities, the graph of the archetypes, the keyed stores, the links,
//! the marks and versions, the order of the deferred changes, the systems — is written
//! against the operations of `Stores`, whose signatures name only our types. Changing how the
//! rows are kept touches this folder and its tests only.
//!
//! The chunk is logical: a range of rows of the size the rule `ecs.chunk.*` gives. Here a
//! logical chunk is an allocated chunk; a contiguous column would be cut into logical chunks
//! of the same size. The marks, the cutting of the work and the key of the deferred changes
//! depend on the logical chunk only.

mod column;
mod layout;

use core::any::Any;

use atomic_refcell::{AtomicRef, AtomicRefCell, AtomicRefMut};
use t3dd_alloc::{CacheAligned, MemoryAccount};
use t3dd_reflect::{Reflect, Reflected};

use crate::entity::EntityHandle;
use crate::registry::decl::BundleValue;
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::registry::{ArchetypeId, ComponentKey};
use column::{DenseStore, ErasedColumns};
use layout::{ArchetypeLayout, SlotTaken};

/// A row of an archetype: the slot of its chunk and its offset in the chunk, packed in 32
/// bits by the shift of the archetype.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct Row(u32);

/// A row unpacked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct RowPlace {
    /// The slot of the chunk, shared by every column of the archetype.
    pub(crate) slot: u32,
    /// The offset in the chunk.
    pub(crate) offset: u32,
}

impl Row {
    /// The row of the raw number kept in the table of entities.
    pub(crate) const fn from_raw(raw: u32) -> Self {
        Self(raw)
    }

    /// The raw number, as the table of entities keeps it.
    pub(crate) const fn raw(self) -> u32 {
        self.0
    }

    /// The row of `place`, for chunks of `1 << shift` rows; `None` past 32 bits.
    fn from_place(place: RowPlace, shift: u32) -> Option<Self> {
        let slot = place.slot.checked_shl(shift)?;
        if slot >> shift != place.slot {
            return None;
        }
        Some(Self(slot | place.offset))
    }

    /// The slot and the offset of the row, for chunks of `1 << shift` rows.
    pub(crate) fn place(self, shift: u32) -> RowPlace {
        let mask = (1_u32 << shift).wrapping_sub(1);
        RowPlace {
            slot: self.0.checked_shr(shift).unwrap_or(0),
            offset: self.0 & mask,
        }
    }
}

/// A row that moved: the last row of a group taking the place of a row that left. The table
/// of entities, the marks and the plan of the application read these, so that none of them
/// assumes how the storage moves its rows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct RowMove {
    /// The entity of the row that moved.
    pub(crate) entity: EntityHandle,
    /// Where it was.
    pub(crate) from: Row,
    /// Where it is now.
    pub(crate) to: Row,
}

/// A row of an archetype, with the columns of the archetype: one end of a move.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RowAt<'a> {
    /// The archetype.
    pub(crate) archetype: ArchetypeId,
    /// Its types that have a column.
    pub(crate) columns: &'a [ComponentKey],
    /// The row.
    pub(crate) row: Row,
}

/// A chunk of a column, by its slot: what a task borrows, for writing or for reading.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct BlockIndex(pub u32);

/// The columns of one type, as the registry makes them: opaque outside the storage.
pub(crate) struct ColumnBox(Box<dyn ErasedColumns>);

/// The columns of `T`, empty, with a switch per row when `switched`, their chunks counted in
/// `account`: what the declaration of a dense type makes.
pub(crate) fn column_for<T: Reflected>(switched: bool, account: MemoryAccount) -> ColumnBox {
    ColumnBox(Box::new(DenseStore::<T>::new(switched, account)))
}

/// One store of columns, alone on its cache line with its borrow counter.
type StoreCell = CacheAligned<AtomicRefCell<Box<dyn ErasedColumns>>>;

/// Every store of columns of a world, and where the rows of each archetype sit.
pub(crate) struct Stores {
    stores: Box<[Option<StoreCell>]>,
    layouts: AtomicRefCell<Vec<ArchetypeLayout>>,
}

/// The shift of chunks of `rows_per_chunk` rows (a power of two).
fn shift_of(rows_per_chunk: u32) -> u32 {
    rows_per_chunk.max(1).trailing_zeros()
}

impl Stores {
    /// A store of columns for each dense type of `types` that has a column: empty, nothing
    /// allocated before the first row.
    pub(crate) fn new(types: &FrozenTypes, account: MemoryAccount) -> Result<Self, EcsError> {
        let mut stores = Vec::with_capacity(types.len());
        for key in types.keys() {
            let decl = types.decl(key)?;
            let store = if decl.has_column() {
                let ColumnBox(columns) = (decl.ops().column)(decl.toggle, account);
                Some(CacheAligned(AtomicRefCell::new(columns)))
            } else {
                None
            };
            stores.push(store);
        }
        Ok(Self {
            stores: stores.into_boxed_slice(),
            layouts: AtomicRefCell::new(Vec::new()),
        })
    }

    /// The cell of the store of `key`.
    fn cell(&self, key: ComponentKey) -> Result<&AtomicRefCell<Box<dyn ErasedColumns>>, EcsError> {
        self.stores
            .get(key.index())
            .and_then(Option::as_ref)
            .map(|cell| &cell.0)
            .ok_or(EcsError::NoComponent)
    }

    /// The store of `key`, exclusive, without waiting.
    fn store_mut(
        &self,
        key: ComponentKey,
    ) -> Result<AtomicRefMut<'_, Box<dyn ErasedColumns>>, EcsError> {
        self.cell(key)?.try_borrow_mut().map_err(|_| EcsError::Busy)
    }

    /// The layouts, exclusive, without waiting.
    fn layouts_mut(&self) -> Result<AtomicRefMut<'_, Vec<ArchetypeLayout>>, EcsError> {
        self.layouts.try_borrow_mut().map_err(|_| EcsError::Busy)
    }

    /// The layouts, shared, without waiting.
    fn layouts(&self) -> Result<AtomicRef<'_, Vec<ArchetypeLayout>>, EcsError> {
        self.layouts.try_borrow().map_err(|_| EcsError::Busy)
    }

    /// Whether the store of `key` is a store of columns.
    pub(crate) fn has_store(&self, key: ComponentKey) -> bool {
        self.stores.get(key.index()).is_some_and(Option::is_some)
    }

    /// Fails with `Busy` unless every store of `keys` and the layouts are free: checked
    /// before an exclusive change, so that it never stops half done.
    pub(crate) fn check_free(&self, keys: &[ComponentKey]) -> Result<(), EcsError> {
        drop(self.layouts_mut()?);
        for &key in keys {
            if self.has_store(key) {
                drop(self.store_mut(key)?);
            }
        }
        Ok(())
    }

    /// Makes the layout of the new archetype `archetype` and the column of each type of
    /// `columns` in it. Out of a step.
    pub(crate) fn create_archetype(
        &self,
        archetype: ArchetypeId,
        columns: &[ComponentKey],
        rows_per_chunk: u32,
    ) -> Result<(), EcsError> {
        let shift = shift_of(rows_per_chunk);
        let mut layouts = self.layouts_mut()?;
        if layouts.len() != archetype.index() {
            return Err(EcsError::UnknownType);
        }
        for &key in columns {
            self.store_mut(key)?.add_column(archetype, shift);
        }
        layouts.push(ArchetypeLayout::new(shift));
        Ok(())
    }

    /// The count of rows of `archetype`.
    pub(crate) fn rows(&self, archetype: ArchetypeId) -> Result<u32, EcsError> {
        self.layouts()?
            .get(archetype.index())
            .map(ArchetypeLayout::len)
            .ok_or(EcsError::UnknownType)
    }

    /// The count of chunks of `archetype`, used or kept in reserve.
    pub(crate) fn chunk_count(&self, archetype: ArchetypeId) -> Result<usize, EcsError> {
        self.layouts()?
            .get(archetype.index())
            .map(ArchetypeLayout::slot_count)
            .ok_or(EcsError::UnknownType)
    }

    /// The chunk of `row` of `archetype`, and the row in the chunk.
    pub(crate) fn block_of(
        &self,
        archetype: ArchetypeId,
        row: Row,
    ) -> Result<(BlockIndex, u32), EcsError> {
        let layouts = self.layouts()?;
        let layout = layouts
            .get(archetype.index())
            .ok_or(EcsError::UnknownType)?;
        let place = row.place(layout.shift());
        Ok((BlockIndex(place.slot), place.offset))
    }

    /// Whether `source` holds a value the store of `key` accepts.
    pub(crate) fn accepts(
        &self,
        key: ComponentKey,
        source: &BundleValue<'_>,
    ) -> Result<(), EcsError> {
        self.cell(key)?
            .try_borrow()
            .map_err(|_| EcsError::Busy)?
            .accepts(source)
    }

    /// The group value of the value in `source`, of the group key `key`.
    pub(crate) fn group_of_source(
        &self,
        key: ComponentKey,
        source: &BundleValue<'_>,
        group_of: fn(&dyn Any) -> Option<u128>,
    ) -> Result<u128, EcsError> {
        self.cell(key)?
            .try_borrow()
            .map_err(|_| EcsError::Busy)?
            .group_of_source(source, group_of)
    }

    /// The group value of the row `row` of `archetype`, of the group key `key`.
    pub(crate) fn group_of_row(
        &self,
        key: ComponentKey,
        archetype: ArchetypeId,
        row: Row,
        group_of: fn(&dyn Any) -> Option<u128>,
    ) -> Result<u128, EcsError> {
        self.store_mut(key)?.group_of_row(archetype, row, group_of)
    }

    /// Takes a row of the group `group` of `archetype` for `entity`, making or refilling its
    /// chunk in each of `columns` when a chunk is taken. The values are then pushed, one per
    /// column (`push`).
    pub(crate) fn allocate_row(
        &self,
        archetype: ArchetypeId,
        columns: &[ComponentKey],
        group: u128,
        entity: EntityHandle,
    ) -> Result<Row, EcsError> {
        let mut layouts = self.layouts_mut()?;
        let layout = layouts
            .get_mut(archetype.index())
            .ok_or(EcsError::UnknownType)?;
        let (row, taken) = layout.allocate(group, entity)?;
        if let SlotTaken::Chunk(slot) = taken {
            for &key in columns {
                self.store_mut(key)?.ensure_chunk(archetype, slot);
            }
        }
        Ok(row)
    }

    /// Pushes the value of `source` at `row` (just taken) of the column of `key`.
    pub(crate) fn push(
        &self,
        key: ComponentKey,
        archetype: ArchetypeId,
        row: Row,
        source: BundleValue<'_>,
    ) -> Result<(), EcsError> {
        self.store_mut(key)?.push(archetype, row, source)
    }

    /// Moves the row `row` of `from` to the row `to_row` (just taken) of `to`: each column of
    /// `from` that `to` also has moves its value, but `replaced`, whose new value is pushed
    /// after; the others drop theirs. The last row of the group of `row` takes its place in
    /// `from`, returned when a row moved. `from` and `to` may be the same archetype (a row
    /// that changes group).
    pub(crate) fn move_row(
        &self,
        from: RowAt<'_>,
        to: RowAt<'_>,
        replaced: Option<ComponentKey>,
    ) -> Result<Option<RowMove>, EcsError> {
        let mut layouts = self.layouts_mut()?;
        let layout = layouts
            .get_mut(from.archetype.index())
            .ok_or(EcsError::UnknownType)?;
        let last = layout.last_of_group(from.row)?;
        for &key in from.columns {
            let kept = to.columns.contains(&key) && replaced != Some(key);
            let target = kept.then_some((to.archetype, to.row));
            self.store_mut(key)?
                .take_into(from.archetype, from.row, last, target)?;
        }
        layout.free(from.row)
    }

    /// Removes the row `row` of `archetype`, dropping its values; the last row of its group
    /// takes its place, returned when a row moved.
    pub(crate) fn swap_remove(
        &self,
        archetype: ArchetypeId,
        columns: &[ComponentKey],
        row: Row,
    ) -> Result<Option<RowMove>, EcsError> {
        let mut layouts = self.layouts_mut()?;
        let layout = layouts
            .get_mut(archetype.index())
            .ok_or(EcsError::UnknownType)?;
        let last = layout.last_of_group(row)?;
        for &key in columns {
            self.store_mut(key)?.take_into(archetype, row, last, None)?;
        }
        layout.free(row)
    }

    /// The entity at the row `offset` of the chunk `block` of `archetype`.
    pub(crate) fn entity_at(
        &self,
        archetype: ArchetypeId,
        block: BlockIndex,
        offset: u32,
    ) -> Result<EntityHandle, EcsError> {
        let layouts = self.layouts()?;
        let layout = layouts
            .get(archetype.index())
            .ok_or(EcsError::UnknownType)?;
        let row = Row::from_place(
            RowPlace {
                slot: block.0,
                offset,
            },
            layout.shift(),
        )
        .ok_or(EcsError::NoSuchRow)?;
        layout.entity_at(row)
    }

    /// The rank of `row` in `archetype`: (groups by key, then the rank in the group), the
    /// same for any size of chunk.
    pub(crate) fn rank_of(&self, archetype: ArchetypeId, row: Row) -> Result<u32, EcsError> {
        self.layouts()?
            .get(archetype.index())
            .ok_or(EcsError::UnknownType)?
            .rank_of(row)
    }

    /// The chunks of `archetype` in the order of its rows, with their count of rows.
    pub(crate) fn chunks_in_order(
        &self,
        archetype: ArchetypeId,
        f: &mut dyn FnMut(BlockIndex, u32),
    ) -> Result<(), EcsError> {
        self.layouts()?
            .get(archetype.index())
            .ok_or(EcsError::UnknownType)?
            .chunks_in_order(&mut |slot, rows| f(BlockIndex(slot), rows));
        Ok(())
    }

    /// The groups of `archetype`, by key, with their count of rows.
    pub(crate) fn groups(
        &self,
        archetype: ArchetypeId,
        f: &mut dyn FnMut(u128, u32),
    ) -> Result<(), EcsError> {
        self.layouts()?
            .get(archetype.index())
            .ok_or(EcsError::UnknownType)?
            .groups(f);
        Ok(())
    }

    /// Calls `f` with the value at `row` of the column of `key`, borrowed in shared mode.
    pub(crate) fn read(
        &self,
        key: ComponentKey,
        archetype: ArchetypeId,
        row: Row,
        f: &mut dyn FnMut(&dyn Reflect),
    ) -> Result<(), EcsError> {
        self.cell(key)?
            .try_borrow()
            .map_err(|_| EcsError::Busy)?
            .read(archetype, row, f)
    }

    /// The value at `row` of the column of `key`, the store held in exclusive mode while it
    /// lives: what an exclusive node reads through the reflection.
    pub(crate) fn value(
        &self,
        key: ComponentKey,
        archetype: ArchetypeId,
        row: Row,
    ) -> Result<AtomicRefMut<'_, dyn Reflect>, EcsError> {
        AtomicRefMut::filter_map(self.store_mut(key)?, |store| {
            store.value_mut(archetype, row)
        })
        .ok_or(EcsError::NoSuchRow)
    }

    /// Replaces the value of the row `row` of the column of `key` by the value of `source`
    /// (moved, or read through the reflection, converted and its bounds checked).
    pub(crate) fn assign(
        &self,
        key: ComponentKey,
        archetype: ArchetypeId,
        row: Row,
        source: BundleValue<'_>,
    ) -> Result<(), EcsError> {
        self.store_mut(key)?.assign(archetype, row, source)
    }

    /// Whether the switch of `row` of the column of `key` is on.
    pub(crate) fn switch(
        &self,
        key: ComponentKey,
        archetype: ArchetypeId,
        row: Row,
    ) -> Result<bool, EcsError> {
        self.cell(key)?
            .try_borrow()
            .map_err(|_| EcsError::Busy)?
            .switch(archetype, row)
    }

    /// Sets the switch of `row` of the column of `key`; returns whether it changed.
    pub(crate) fn set_switch(
        &self,
        key: ComponentKey,
        archetype: ArchetypeId,
        row: Row,
        on: bool,
    ) -> Result<bool, EcsError> {
        self.store_mut(key)?.set_switch(archetype, row, on)
    }

    /// Makes room for `rows` rows more in `archetype` without making a chunk later: whole
    /// chunks taken now, kept in reserve. Out of a frame (a loader before its batch).
    pub(crate) fn reserve(
        &self,
        archetype: ArchetypeId,
        columns: &[ComponentKey],
        rows: u32,
    ) -> Result<(), EcsError> {
        let mut layouts = self.layouts_mut()?;
        let layout = layouts
            .get_mut(archetype.index())
            .ok_or(EcsError::UnknownType)?;
        let chunk_rows = 1_u32 << layout.shift();
        let in_reserve = u32::try_from(layout.free_slots().len()).unwrap_or(u32::MAX);
        let wanted = rows.div_ceil(chunk_rows);
        layout.reserve_slots(wanted.saturating_sub(in_reserve), wanted)?;
        for &key in columns {
            self.store_mut(key)?
                .reserve_free(archetype, layout.free_slots());
        }
        Ok(())
    }

    /// Gives back the emptied chunks of every column past the first `keep_per_column` kept in
    /// reserve, until `limit` bytes are given back (`u64::MAX`: all of them); returns the
    /// bytes given back.
    pub(crate) fn trim(
        &self,
        archetypes: &mut dyn Iterator<Item = (ArchetypeId, &[ComponentKey])>,
        keep_per_column: u32,
        limit: &mut u64,
    ) -> Result<u64, EcsError> {
        let layouts = self.layouts()?;
        let mut given_back = 0_u64;
        for (archetype, columns) in archetypes {
            let Some(layout) = layouts.get(archetype.index()) else {
                continue;
            };
            for &key in columns {
                if *limit == 0 {
                    return Ok(given_back);
                }
                let released = self.store_mut(key)?.release_free(
                    archetype,
                    layout.free_slots(),
                    keep_per_column,
                    limit,
                );
                given_back = given_back.saturating_add(released);
            }
        }
        Ok(given_back)
    }

    /// The bytes the storage holds: the chunks of the columns and the entities of the rows.
    pub(crate) fn resident_bytes(&self) -> u64 {
        let columns = self
            .stores
            .iter()
            .flatten()
            .map(|cell| cell.0.try_borrow().map_or(0, |store| store.bytes()))
            .fold(0, u64::saturating_add);
        let layouts = self.layouts.try_borrow().map_or(0, |layouts| {
            layouts
                .iter()
                .map(ArchetypeLayout::bytes)
                .fold(0, u64::saturating_add)
        });
        columns.saturating_add(layouts)
    }

    /// The store of `key` borrowed in shared mode, without waiting: what a task takes before
    /// borrowing its chunks.
    pub(crate) fn borrow_store(&self, key: ComponentKey) -> Result<StoreGuard<'_>, EcsError> {
        let guard = self.cell(key)?.try_borrow().map_err(|_| EcsError::Busy)?;
        Ok(StoreGuard(guard))
    }
}

/// A store of columns borrowed in shared mode: its chunks are borrowed one by one, for
/// writing or for reading, without waiting.
pub(crate) struct StoreGuard<'s>(AtomicRef<'s, Box<dyn ErasedColumns>>);

impl<'s> StoreGuard<'s> {
    /// The rows of the chunk `block` of the column of `archetype`, borrowed in shared mode.
    pub(crate) fn block<T: Reflected>(
        &self,
        archetype: ArchetypeId,
        block: BlockIndex,
    ) -> Result<AtomicRef<'_, [T]>, EcsError> {
        let store = typed::<T>(&**self.0)?;
        let chunk = store
            .chunk_cell(archetype, block.0)?
            .try_borrow()
            .map_err(|_| EcsError::Busy)?;
        Ok(AtomicRef::map(chunk, |chunk| chunk.rows()))
    }

    /// The rows of the chunk `block` of the column of `archetype`, borrowed in exclusive mode.
    pub(crate) fn block_mut<T: Reflected>(
        &self,
        archetype: ArchetypeId,
        block: BlockIndex,
    ) -> Result<AtomicRefMut<'_, [T]>, EcsError> {
        let store = typed::<T>(&**self.0)?;
        let chunk = store
            .chunk_cell(archetype, block.0)?
            .try_borrow_mut()
            .map_err(|_| EcsError::Busy)?;
        Ok(AtomicRefMut::map(chunk, |chunk| chunk.rows_mut()))
    }
}

/// The store of `T` behind its erased form.
fn typed<T: Reflected>(store: &dyn ErasedColumns) -> Result<&DenseStore<T>, EcsError> {
    (store as &dyn Any)
        .downcast_ref::<DenseStore<T>>()
        .ok_or(EcsError::WrongType)
}
