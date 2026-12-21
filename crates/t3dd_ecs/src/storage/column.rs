//! The columns of one type of component, one per archetype that holds it, made of chunks: a
//! `Vec<T>` of a fixed capacity per chunk, allocated once, never reallocated; a column grows
//! by one chunk, never by moving its rows. Each chunk is a cell of its own, borrowed without
//! waiting (form B): two tasks write two chunks of one column at once.
//!
//! Beside its rows, a chunk holds its switches and the marks of its changes (`ChunkMeta`,
//! docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.6): one borrow takes both. The storage keeps the marks in step with
//! the rows it moves; the meaning of the marks is the business of `src/change`, which the
//! filters of the queries read through the gate. Every other type here is private to the
//! storage.

use core::any::Any;
use core::mem;
use core::sync::atomic::AtomicU64;

use atomic_refcell::{AtomicRef, AtomicRefCell};
use t3dd_alloc::{CacheAligned, MemoryAccount};
use t3dd_collections::{WordOnes, bit_place};
use t3dd_reflect::{Reflect, Reflected};

use crate::change::marks::{ChunkMarks, WORD_BITS, WORD_ROWS};
use crate::registry::ArchetypeId;
use crate::registry::decl::{BundleValue, GroupOf};
use crate::registry::detached::{
    DetachedColumn, DetachedVec, assign_in_place, stage_from_source, taken_value,
};
use crate::registry::error::{BorrowNow, EcsError};
use crate::room_to_free::{Counted, RoomToFree};
use crate::storage::{ColumnCells, Row, Switches, as_index};

/// What hears the value a row holds before a write in place replaces it
/// (`ErasedColumns::assign_reflected`): the comparison of the bits of before, for a type that
/// records its replacements.
pub(crate) type HeardBefore<'h> = Option<&'h mut dyn FnMut(&dyn Reflect)>;

/// No column for an archetype, in `DenseStore::column_of_archetype`.
const NO_COLUMN: u32 = u32::MAX;

/// What a chunk holds beside its rows: one bit per row and the count of bits on, for a type
/// with a switch, and the marks of its changes. Read by the filters of a query without the
/// rows.
#[derive(Debug)]
pub(crate) struct ChunkMeta {
    switches: Vec<u64>,
    switched_on: u32,
    marks: ChunkMarks,
}

impl ChunkMeta {
    /// The marks of the chunk.
    pub(crate) fn marks(&self) -> &ChunkMarks {
        &self.marks
    }

    /// The word `word` of the switches: 64 rows, one bit each.
    pub(crate) fn switch_word(&self, word: usize) -> u64 {
        self.switches.get(word).copied().unwrap_or(0)
    }

    /// The rows whose switch is on.
    pub(crate) fn switched_on(&self) -> u32 {
        self.switched_on
    }

    /// Whether the switch of `offset` is on.
    pub(crate) fn switch(&self, offset: u32) -> bool {
        let (word, bit) = bit_place(as_index(offset));
        self.switches.get(word).is_some_and(|bits| bits & bit != 0)
    }

    /// The marks of the chunk, to write.
    pub(crate) fn marks_mut(&mut self) -> &mut ChunkMarks {
        &mut self.marks
    }

    /// Sets the switch of `offset`; returns whether it changed. Nothing for a type without a
    /// switch (no word).
    pub(crate) fn set_switch(&mut self, offset: u32, on: bool) -> bool {
        let (word, bit) = bit_place(as_index(offset));
        let Some(bits) = self.switches.get_mut(word) else {
            return false;
        };
        let was = *bits & bit != 0;
        if was == on {
            return false;
        }
        if on {
            *bits |= bit;
            self.switched_on += 1;
        } else {
            *bits &= !bit;
            self.switched_on -= 1;
        }
        true
    }

    /// The flip of a switch (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/003-architecture-crates-identites-et-stockage.md §3.5), the one rule of every write that sets
    /// one, a query or the world: the switch of `offset` set to `on`, the count of rows on
    /// kept, and the row marked at `version`, once (`marked` says whether it is already), only
    /// when the bit changes; whether it did.
    #[inline]
    pub(crate) fn flip_switch(
        &mut self,
        offset: u32,
        on: bool,
        version: u64,
        marked: &mut bool,
    ) -> bool {
        let changed = self.set_switch(offset, on);
        if changed {
            self.mark_once(as_index(offset), version, marked);
        }
        changed
    }

    /// Marks the row `row` at `version`, once: `marked` says whether it is already.
    #[inline]
    pub(crate) fn mark_once(&mut self, row: usize, version: u64, marked: &mut bool) {
        if !*marked {
            *marked = true;
            self.marks.mark(row, version);
        }
    }
}

/// One chunk of a column: its rows, and what it holds beside them.
pub(super) struct Chunk<T> {
    rows: Vec<T>,
    meta: ChunkMeta,
}

impl<T> Chunk<T> {
    /// The rows of the chunk.
    pub(super) fn rows(&self) -> &[T] {
        &self.rows
    }

    /// What the chunk holds beside its rows.
    pub(super) fn meta(&self) -> &ChunkMeta {
        &self.meta
    }

    /// The rows, and the marks and the switches beside them, to write both.
    pub(super) fn parts_mut(&mut self) -> (&mut [T], &mut ChunkMeta) {
        (&mut self.rows, &mut self.meta)
    }

    /// The bytes the chunk holds: what its memory account counts while it holds them.
    fn held(&self) -> usize {
        crate::held::room_of(&self.rows)
            .saturating_add(crate::held::room_of(&self.meta.switches))
            .saturating_add(self.meta.marks.held())
    }

    /// The same, in the width of the reports.
    fn bytes(&self) -> u64 {
        u64::try_from(self.held()).unwrap_or(u64::MAX)
    }
}

/// The room of a chunk a trim gave up, its rows gone before: counted in its account until freed.
type ChunkRoom<T> = Counted<(Vec<T>, Vec<u64>, Vec<u32>)>;

/// The cell of one chunk, alone on its cache line: two tasks that borrow two neighbouring
/// chunks never write the same line.
pub(super) type ChunkCell<T> = CacheAligned<AtomicRefCell<Chunk<T>>>;

/// The column of one archetype.
struct Column<T> {
    shift: u32,
    chunks: Vec<ChunkCell<T>>,
    /// The bytes of the table of the cells of the chunks the account holds now: one block.
    counted: usize,
    /// The version of the last change of a row of the column (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.6): read
    /// by a query to skip the column, raised by the task that changed a row of it.
    version: AtomicU64,
}

impl<T> Column<T> {
    /// The room of the table of the cells of the chunks.
    fn table_room(&self) -> usize {
        crate::held::room_of(&self.chunks)
    }
}

/// What the chunks of one column hold beside their rows, whatever the type of the column.
pub(super) trait ColumnMetas {
    /// What the chunk `slot` holds beside its rows, borrowed in shared mode.
    fn chunk_meta(&self, slot: u32) -> Result<AtomicRef<'_, ChunkMeta>, EcsError>;
}

impl<T> ColumnMetas for Column<T> {
    fn chunk_meta(&self, slot: u32) -> Result<AtomicRef<'_, ChunkMeta>, EcsError> {
        let chunk = cell_of(&self.chunks, slot)?.shared()?;
        Ok(AtomicRef::map(chunk, Chunk::meta))
    }
}

/// The cell of the chunk `slot` among the chunks of a column: `NoSuchRow` past them.
pub(super) fn cell_of<T>(
    chunks: &[ChunkCell<T>],
    slot: u32,
) -> Result<&AtomicRefCell<Chunk<T>>, EcsError> {
    chunks
        .get(usize::try_from(slot).map_err(|_| EcsError::NoSuchRow)?)
        .map(|cell| &cell.0)
        .ok_or(EcsError::NoSuchRow)
}

/// Raises `version`, held in exclusive mode, to `to`.
fn raise(version: &mut AtomicU64, to: u64) {
    let held = version.get_mut();
    *held = (*held).max(to);
}

/// Every column of one type: what the world holds per dense type, behind `ErasedColumns`.
pub(super) struct DenseStore<T> {
    /// The rank of the column of each archetype, `NO_COLUMN` when the archetype does not hold
    /// the type.
    column_of_archetype: Vec<u32>,
    columns: Vec<Column<T>>,
    switched: bool,
    /// Whether a row is born with its switch on: what the declaration of the type says, read
    /// once, when the store is made (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md amendment 27 point 22 (a)). Never for
    /// a type without a switch.
    born_on: bool,
    /// Whether the type is marked by row.
    by_row: bool,
    /// The memory account the chunks are counted in, one block each.
    account: MemoryAccount,
    /// The value of a change being made, converted and its bounds checked once, before any
    /// row moves: pushed or assigned when every value of the change is accepted, dropped
    /// otherwise.
    staged: Option<T>,
    /// Whether a value of `T` is assigned whole (`TypeDesc::assigns_whole`), read once, when
    /// the store is made: a value of the type is then written in place over the one a row
    /// holds (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/011-api-publique.md amendment 80).
    assigns_whole: bool,
    /// The rooms of the chunks released since `take_released`: never freed by the trim itself.
    released: Vec<ChunkRoom<T>>,
}

impl<T: Reflected> DenseStore<T> {
    /// An empty store: no column, no allocation; its switches as `switches` says; its chunks
    /// counted in `account`; its rows marked one by one when `by_row`.
    pub(super) fn new(switches: Switches, by_row: bool, account: MemoryAccount) -> Self {
        Self {
            column_of_archetype: Vec::new(),
            columns: Vec::new(),
            switched: !matches!(switches, Switches::Without),
            born_on: matches!(switches, Switches::BornOn),
            by_row,
            account,
            staged: None,
            assigns_whole: T::TYPE_DESC.assigns_whole(),
            released: Vec::new(),
        }
    }

    /// Pushes `value` at `row`, the next row of its chunk, changed at `version`; its switch
    /// on when the type is born so, off otherwise (the bit of a row that left is cleared): one
    /// test per birth.
    fn push_at(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        version: u64,
        value: T,
    ) -> Result<(), EcsError> {
        let born_on = self.born_on;
        let (chunk, offset, column_version) = self.chunk_mut(archetype, row)?;
        if as_index(offset) != chunk.rows.len() {
            return Err(EcsError::NoSuchRow);
        }
        if chunk.rows.is_empty() {
            chunk.meta.marks.restart(version);
        }
        chunk.rows.push(value);
        chunk.meta.marks.push(version);
        if born_on {
            chunk.meta.set_switch(offset, true);
        }
        raise(column_version, version);
        Ok(())
    }

    /// Replaces the value at `row` by `value`, changed at `version`.
    fn assign_at(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        version: u64,
        value: T,
    ) -> Result<(), EcsError> {
        let (chunk, offset, column_version) = self.chunk_mut(archetype, row)?;
        let slot = chunk
            .rows
            .get_mut(as_index(offset))
            .ok_or(EcsError::NoSuchRow)?;
        *slot = value;
        chunk.meta.marks.mark(as_index(offset), version);
        raise(column_version, version);
        Ok(())
    }

    /// The rank of the column of `archetype`.
    fn column_index(&self, archetype: ArchetypeId) -> Result<usize, EcsError> {
        #[cfg(test)]
        crate::thread_counts::add(&super::RESOLUTIONS);
        match self.column_of_archetype.get(archetype.index()) {
            Some(&at) if at != NO_COLUMN => usize::try_from(at).map_err(|_| EcsError::NoComponent),
            _ => Err(EcsError::NoComponent),
        }
    }

    /// The column of `archetype`.
    fn column(&self, archetype: ArchetypeId) -> Result<&Column<T>, EcsError> {
        self.columns
            .get(self.column_index(archetype)?)
            .ok_or(EcsError::NoComponent)
    }

    /// The cells of the chunks of the column of `archetype`, and the version of the column:
    /// found once, for a walk of its chunks.
    pub(super) fn column_cells(
        &self,
        archetype: ArchetypeId,
    ) -> Result<ColumnCells<'_, T>, EcsError> {
        let column = self.column(archetype)?;
        Ok(ColumnCells {
            chunks: &column.chunks,
            version: &column.version,
        })
    }

    /// The cell of the chunk `slot` of the column of `archetype`.
    fn chunk_cell(
        &self,
        archetype: ArchetypeId,
        slot: u32,
    ) -> Result<&AtomicRefCell<Chunk<T>>, EcsError> {
        cell_of(&self.column(archetype)?.chunks, slot)
    }

    /// The chunk of `row` of the column of `archetype`, to write, and the version of the
    /// column: exclusive on the store, so no atomic operation.
    fn chunk_mut(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
    ) -> Result<(&mut Chunk<T>, u32, &mut AtomicU64), EcsError> {
        let at = self.column_index(archetype)?;
        let column = self.columns.get_mut(at).ok_or(EcsError::NoComponent)?;
        let place = row.place(column.shift);
        let chunk = column
            .chunks
            .get_mut(as_index(place.slot))
            .ok_or(EcsError::NoSuchRow)?
            .0
            .get_mut();
        Ok((chunk, place.offset, &mut column.version))
    }
}

/// What the gate calls on the columns of one type, without knowing it.
pub(super) trait ErasedColumns: Any + Send + Sync {
    /// Adds the (empty) column of a new archetype.
    fn add_column(&mut self, archetype: ArchetypeId, shift: u32);
    /// Makes sure the chunk `slot` of the column of `archetype` exists and has room for a
    /// whole chunk.
    fn ensure_chunk(&mut self, archetype: ArchetypeId, slot: u32);
    /// Takes the value of `source` (moved, or made through the reflection, its bounds
    /// checked) and keeps it for the change being made; a value staged before is dropped.
    fn stage(&mut self, source: BundleValue<'_>) -> Result<(), EcsError>;
    /// Drops the value staged, if any.
    fn unstage(&mut self);
    /// The group value of the value staged, through `group_of`.
    fn staged_group(&self, group_of: GroupOf) -> Result<u128, EcsError>;
    /// The group value of the value at `row`.
    fn group_of_row(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        group_of: GroupOf,
    ) -> Result<u128, EcsError>;
    /// Pushes the value staged at `row`, the next row of its chunk, changed at `version`; its
    /// switch on.
    fn push_staged(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        version: u64,
    ) -> Result<(), EcsError>;
    /// Takes the value at `hole` out of the column of `from`, the value at `last` taking its
    /// place with its mark; pushes it at `to` when given (the next row of its chunk), with its
    /// mark, drops it otherwise.
    fn take_into(
        &mut self,
        from: ArchetypeId,
        hole: Row,
        last: Row,
        to: Option<(ArchetypeId, Row)>,
    ) -> Result<(), EcsError>;
    /// Replaces the value at `row` by the value staged, changed at `version`.
    fn assign_staged(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        version: u64,
    ) -> Result<(), EcsError>;
    /// Writes `value` into the value at `row`, in place, changed at `version`
    /// (`assign_in_place`), `before` hearing the value held first: one reach of the row.
    /// `Ok(false)`, nothing written nor heard, for a value of another type or a type not
    /// assigned whole, which the caller stages as a new value.
    fn assign_reflected(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        value: &dyn Reflect,
        version: u64,
        before: HeardBefore<'_>,
    ) -> Result<bool, EcsError>;
    /// The value at `row`, to write.
    fn value_mut(&mut self, archetype: ArchetypeId, row: Row) -> Option<&mut dyn Reflect>;
    /// Calls `f` with the value at `row`, its chunk borrowed in shared mode.
    fn read(
        &self,
        archetype: ArchetypeId,
        row: Row,
        f: &mut dyn FnMut(&dyn Reflect),
    ) -> Result<(), EcsError>;
    /// Whether the switch of `row` is on.
    fn switch(&self, archetype: ArchetypeId, row: Row) -> Result<bool, EcsError>;
    /// Sets the switch of `row`, marked at `version` when it changes; returns whether it
    /// changed.
    fn set_switch(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        on: bool,
        version: u64,
    ) -> Result<bool, EcsError>;
    /// What the chunk `slot` of the column of `archetype` holds beside its rows, borrowed in
    /// shared mode: one call for a chunk read alone.
    fn chunk_meta(
        &self,
        archetype: ArchetypeId,
        slot: u32,
    ) -> Result<AtomicRef<'_, ChunkMeta>, EcsError>;
    /// What the chunks of the column of `archetype` hold beside their rows: the column found
    /// once, each chunk then read without looking for it again.
    fn column_metas(&self, archetype: ArchetypeId) -> Result<&dyn ColumnMetas, EcsError>;
    /// The version of the column of `archetype`.
    fn column_version(&self, archetype: ArchetypeId) -> Result<&AtomicU64, EcsError>;
    /// Calls `f` with the rank in the chunk and the value of each row of the chunk `slot` of
    /// the column of `archetype` changed after `since`, in order, the chunk borrowed once in
    /// shared mode; returns the rows given.
    fn changed_rows(
        &self,
        archetype: ArchetypeId,
        slot: u32,
        since: u64,
        f: &mut dyn FnMut(u32, &dyn Reflect),
    ) -> Result<u32, EcsError>;
    /// Pushes the value `value` holds (an `Option<T>`, taken) at `row`, the next row of its
    /// chunk, changed at `version`: a value recorded by a deferred writer.
    fn push_value(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        version: u64,
        value: &mut dyn Any,
    ) -> Result<(), EcsError>;
    /// Replaces the value at `row` by the value `value` holds (an `Option<T>`, taken).
    fn assign_value(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        version: u64,
        value: &mut dyn Any,
    ) -> Result<(), EcsError>;
    /// Pushes the row `source` of the detached column `from` (of `T`) at `row`, the last row
    /// of `from` taking its place there: a row moved out of a creation batch.
    fn push_detached(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        version: u64,
        from: &mut dyn DetachedColumn,
        source: u32,
    ) -> Result<(), EcsError>;
    /// Takes the value at `hole` out of the column of `from`, the value at `last` taking its
    /// place, and pushes it at the end of the detached column `out` (of `T`): a row given to a
    /// sink of removed rows, or moved out of the world.
    fn take_detached(
        &mut self,
        from: ArchetypeId,
        hole: Row,
        last: Row,
        out: &mut dyn DetachedColumn,
    ) -> Result<(), EcsError>;
    /// Marks the row `row` changed at `version`: a field of its value written in place.
    fn mark_row(&mut self, archetype: ArchetypeId, row: Row, version: u64) -> Result<(), EcsError>;
    /// Empties the column of `archetype` at once, without a move, its chunks kept with their
    /// room: the whole archetype destroyed.
    fn clear_column(&mut self, archetype: ArchetypeId);
    /// Swaps the columns of `a` and `b`: the rows of one archetype become those of the other,
    /// without a copy (a marker added to or removed from a whole archetype).
    fn swap_columns(&mut self, a: ArchetypeId, b: ArchetypeId) -> Result<(), EcsError>;
    /// Gives up the memory of the chunk `slot` of the column of `archetype` (a free slot), kept
    /// aside until `take_released`; returns the bytes given up.
    fn release_chunk(&mut self, archetype: ArchetypeId, slot: u32) -> u64;
    /// Moves into `gone` the memory of the chunks released since the last call.
    fn take_released(&mut self, gone: &mut RoomToFree);
    /// Whether the chunk `slot` of the column of `archetype` holds memory (a chunk borrowed
    /// elsewhere is taken to hold some).
    fn holds_chunk(&self, archetype: ArchetypeId, slot: u32) -> bool;
    /// Makes sure the chunks of the free `slots` hold room for a whole chunk.
    fn reserve_free(&mut self, archetype: ArchetypeId, slots: &[u32]);
    /// The bytes the store holds.
    fn bytes(&self) -> u64;
}

impl<T: Reflected> ErasedColumns for DenseStore<T> {
    fn add_column(&mut self, archetype: ArchetypeId, shift: u32) {
        let at = archetype.index();
        if self.column_of_archetype.len() <= at {
            self.column_of_archetype
                .resize(at.saturating_add(1), NO_COLUMN);
        }
        let rank = u32::try_from(self.columns.len()).unwrap_or(NO_COLUMN);
        if let Some(slot) = self.column_of_archetype.get_mut(at) {
            *slot = rank;
        }
        self.columns.push(Column {
            shift,
            chunks: Vec::new(),
            counted: 0,
            version: AtomicU64::new(0),
        });
    }

    fn ensure_chunk(&mut self, archetype: ArchetypeId, slot: u32) {
        let switched = self.switched;
        let by_row = self.by_row;
        let account = self.account;
        let Ok(at) = self.column_index(archetype) else {
            return;
        };
        let Some(column) = self.columns.get_mut(at) else {
            return;
        };
        let rows = 1_usize << column.shift;
        let words = rows.div_ceil(WORD_BITS);
        let slot = usize::try_from(slot).unwrap_or(usize::MAX);
        while column.chunks.len() <= slot {
            column.chunks.push(CacheAligned(AtomicRefCell::new(Chunk {
                rows: Vec::new(),
                meta: ChunkMeta {
                    switches: Vec::new(),
                    switched_on: 0,
                    marks: ChunkMarks::new(by_row),
                },
            })));
        }
        // The table of the cells is one block of the account, counted again when it grows.
        let room = column.table_room();
        crate::held::recount_block(account, column.counted, room);
        column.counted = room;
        if let Some(chunk) = column.chunks.get_mut(slot) {
            let chunk = chunk.0.get_mut();
            let before = chunk.held();
            if chunk.rows.capacity() < rows {
                chunk.rows.reserve_exact(rows - chunk.rows.len());
            }
            chunk.meta.marks.reserve(rows);
            if switched && chunk.meta.switches.len() < words {
                // Exactly the words of the chunk: a growing `Vec` would round them up.
                chunk
                    .meta
                    .switches
                    .reserve_exact(words - chunk.meta.switches.len());
                chunk.meta.switches.resize(words, 0);
            }
            // A chunk is counted once, when it takes its memory, and given back once: its
            // room never changes in between.
            if before == 0 && chunk.held() > 0 {
                account.block_taken(chunk.held());
            }
        }
    }

    fn stage(&mut self, source: BundleValue<'_>) -> Result<(), EcsError> {
        stage_from_source(&mut self.staged, source)
    }

    fn unstage(&mut self) {
        self.staged = None;
    }

    fn staged_group(&self, group_of: GroupOf) -> Result<u128, EcsError> {
        self.staged
            .as_ref()
            .and_then(|value| group_of(value))
            .ok_or(EcsError::WrongType)
    }

    fn group_of_row(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        group_of: GroupOf,
    ) -> Result<u128, EcsError> {
        let (chunk, offset, _) = self.chunk_mut(archetype, row)?;
        chunk
            .rows
            .get(as_index(offset))
            .and_then(|value| group_of(value))
            .ok_or(EcsError::NoSuchRow)
    }

    fn push_staged(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        version: u64,
    ) -> Result<(), EcsError> {
        let value = self.staged.take().ok_or(EcsError::NoComponent)?;
        self.push_at(archetype, row, version, value)
    }

    fn take_into(
        &mut self,
        from: ArchetypeId,
        hole: Row,
        last: Row,
        to: Option<(ArchetypeId, Row)>,
    ) -> Result<(), EcsError> {
        let from_at = self.column_index(from)?;
        let to_at = match to {
            Some((archetype, _)) => Some(self.column_index(archetype)?),
            None => None,
        };
        let switched = self.switched;
        let taken = {
            let column = self.columns.get_mut(from_at).ok_or(EcsError::NoComponent)?;
            take_row(column, hole, last, switched)?
        };
        if let (Some(to_at), Some((_, row))) = (to_at, to) {
            let column = self.columns.get_mut(to_at).ok_or(EcsError::NoComponent)?;
            let place = row.place(column.shift);
            let chunk = column
                .chunks
                .get_mut(as_index(place.slot))
                .ok_or(EcsError::NoSuchRow)?
                .0
                .get_mut();
            if as_index(place.offset) != chunk.rows.len() {
                return Err(EcsError::NoSuchRow);
            }
            if chunk.rows.is_empty() {
                chunk.meta.marks.restart(taken.version);
            }
            chunk.rows.push(taken.value);
            // The row keeps the version of its last change: moving it changes nothing of it.
            chunk.meta.marks.push(taken.version);
            if switched {
                chunk.meta.set_switch(place.offset, taken.switch);
            }
            raise(&mut column.version, taken.version);
        }
        Ok(())
    }

    fn assign_staged(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        version: u64,
    ) -> Result<(), EcsError> {
        let value = self.staged.take().ok_or(EcsError::NoComponent)?;
        self.assign_at(archetype, row, version, value)
    }

    fn assign_reflected(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        value: &dyn Reflect,
        version: u64,
        before: HeardBefore<'_>,
    ) -> Result<bool, EcsError> {
        if !self.assigns_whole || !value.type_desc().same_type(T::TYPE_DESC) {
            return Ok(false);
        }
        let (chunk, offset, column_version) = self.chunk_mut(archetype, row)?;
        let slot = chunk
            .rows
            .get_mut(as_index(offset))
            .ok_or(EcsError::NoSuchRow)?;
        if let Some(before) = before {
            before(slot);
        }
        if !assign_in_place(slot, value)? {
            return Ok(false);
        }
        chunk.meta.marks.mark(as_index(offset), version);
        raise(column_version, version);
        Ok(true)
    }

    fn value_mut(&mut self, archetype: ArchetypeId, row: Row) -> Option<&mut dyn Reflect> {
        let (chunk, offset, _) = self.chunk_mut(archetype, row).ok()?;
        chunk
            .rows
            .get_mut(as_index(offset))
            .map(|value| value as &mut dyn Reflect)
    }

    fn read(
        &self,
        archetype: ArchetypeId,
        row: Row,
        f: &mut dyn FnMut(&dyn Reflect),
    ) -> Result<(), EcsError> {
        let column = self.column(archetype)?;
        let place = row.place(column.shift);
        let chunk = column
            .chunks
            .get(as_index(place.slot))
            .ok_or(EcsError::NoSuchRow)?
            .0
            .shared()?;
        let value = chunk
            .rows
            .get(as_index(place.offset))
            .ok_or(EcsError::NoSuchRow)?;
        f(value);
        Ok(())
    }

    fn switch(&self, archetype: ArchetypeId, row: Row) -> Result<bool, EcsError> {
        if !self.switched {
            return Err(EcsError::NotToggle);
        }
        let column = self.column(archetype)?;
        let place = row.place(column.shift);
        let chunk = column
            .chunks
            .get(as_index(place.slot))
            .ok_or(EcsError::NoSuchRow)?
            .0
            .shared()?;
        Ok(chunk.meta.switch(place.offset))
    }

    fn set_switch(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        on: bool,
        version: u64,
    ) -> Result<bool, EcsError> {
        if !self.switched {
            return Err(EcsError::NotToggle);
        }
        let (chunk, offset, column_version) = self.chunk_mut(archetype, row)?;
        // A switch flipped marks its row, as any write; one that changes nothing marks
        // nothing. The world sets one switch per call: its row is not marked yet.
        let changed = chunk.meta.flip_switch(offset, on, version, &mut false);
        if changed {
            raise(column_version, version);
        }
        Ok(changed)
    }

    fn chunk_meta(
        &self,
        archetype: ArchetypeId,
        slot: u32,
    ) -> Result<AtomicRef<'_, ChunkMeta>, EcsError> {
        self.column(archetype)?.chunk_meta(slot)
    }

    fn column_metas(&self, archetype: ArchetypeId) -> Result<&dyn ColumnMetas, EcsError> {
        Ok(self.column(archetype)?)
    }

    fn column_version(&self, archetype: ArchetypeId) -> Result<&AtomicU64, EcsError> {
        Ok(&self.column(archetype)?.version)
    }

    fn changed_rows(
        &self,
        archetype: ArchetypeId,
        slot: u32,
        since: u64,
        f: &mut dyn FnMut(u32, &dyn Reflect),
    ) -> Result<u32, EcsError> {
        let chunk = self.chunk_cell(archetype, slot)?.shared()?;
        let marks = chunk.meta.marks();
        if !marks.changed_since(since) {
            return Ok(0);
        }
        // The rows changed, 64 at a time by the words of the marks, as the filters find them.
        let len = chunk.rows.len();
        let mut given = 0_u32;
        for word in 0..len.div_ceil(WORD_ROWS) {
            let bits = marks.word_changed_since(word, since, len);
            for offset in WordOnes::new(bits, word * WORD_ROWS) {
                if let Some(value) = chunk.rows.get(offset) {
                    f(t3dd_base::saturated_u32(offset), value);
                    given += 1;
                }
            }
        }
        Ok(given)
    }

    fn push_value(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        version: u64,
        value: &mut dyn Any,
    ) -> Result<(), EcsError> {
        self.push_at(archetype, row, version, taken_value(value)?)
    }

    fn assign_value(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        version: u64,
        value: &mut dyn Any,
    ) -> Result<(), EcsError> {
        self.assign_at(archetype, row, version, taken_value(value)?)
    }

    fn push_detached(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        version: u64,
        from: &mut dyn DetachedColumn,
        source: u32,
    ) -> Result<(), EcsError> {
        let value = DetachedVec::<T>::of(from)?.take_row(source)?;
        self.push_at(archetype, row, version, value)
    }

    fn take_detached(
        &mut self,
        from: ArchetypeId,
        hole: Row,
        last: Row,
        out: &mut dyn DetachedColumn,
    ) -> Result<(), EcsError> {
        let out = DetachedVec::<T>::of(out)?;
        let at = self.column_index(from)?;
        let switched = self.switched;
        let column = self.columns.get_mut(at).ok_or(EcsError::NoComponent)?;
        let taken = take_row(column, hole, last, switched)?;
        out.push_row(taken.value)
    }

    fn mark_row(&mut self, archetype: ArchetypeId, row: Row, version: u64) -> Result<(), EcsError> {
        let (chunk, offset, column_version) = self.chunk_mut(archetype, row)?;
        if as_index(offset) >= chunk.rows.len() {
            return Err(EcsError::NoSuchRow);
        }
        chunk.meta.marks.mark(as_index(offset), version);
        raise(column_version, version);
        Ok(())
    }

    fn clear_column(&mut self, archetype: ArchetypeId) {
        let Ok(at) = self.column_index(archetype) else {
            return;
        };
        let Some(column) = self.columns.get_mut(at) else {
            return;
        };
        for chunk in &mut column.chunks {
            let chunk = chunk.0.get_mut();
            // The marks of the rows start again with the first row pushed (`restart`).
            chunk.rows.clear();
            chunk.meta.switches.fill(0);
            chunk.meta.switched_on = 0;
        }
    }

    fn swap_columns(&mut self, a: ArchetypeId, b: ArchetypeId) -> Result<(), EcsError> {
        let at_a = u32::try_from(self.column_index(a)?).map_err(|_| EcsError::NoComponent)?;
        let at_b = u32::try_from(self.column_index(b)?).map_err(|_| EcsError::NoComponent)?;
        if let Some(slot) = self.column_of_archetype.get_mut(a.index()) {
            *slot = at_b;
        }
        if let Some(slot) = self.column_of_archetype.get_mut(b.index()) {
            *slot = at_a;
        }
        Ok(())
    }

    fn release_chunk(&mut self, archetype: ArchetypeId, slot: u32) -> u64 {
        let account = self.account;
        let Ok(at) = self.column_index(archetype) else {
            return 0;
        };
        let Some(chunk) = self
            .columns
            .get_mut(at)
            .and_then(|column| column.chunks.get_mut(as_index(slot)))
        else {
            return 0;
        };
        let chunk = chunk.0.get_mut();
        if chunk.held() == 0 {
            return 0;
        }
        let (held, given_back) = (chunk.held(), chunk.bytes());
        // A free slot holds no row: whatever it held is dropped here, never with its room.
        chunk.rows.clear();
        chunk.meta.switched_on = 0;
        let room = (
            mem::take(&mut chunk.rows),
            mem::take(&mut chunk.meta.switches),
            chunk.meta.marks.release(),
        );
        self.released.push(Counted::new(room, account, held));
        given_back
    }

    fn take_released(&mut self, gone: &mut RoomToFree) {
        if !self.released.is_empty() {
            gone.keep(mem::take(&mut self.released));
        }
    }

    fn holds_chunk(&self, archetype: ArchetypeId, slot: u32) -> bool {
        self.chunk_cell(archetype, slot)
            .is_ok_and(|cell| cell.try_borrow().map_or(true, |chunk| chunk.held() > 0))
    }

    fn reserve_free(&mut self, archetype: ArchetypeId, slots: &[u32]) {
        for &slot in slots {
            self.ensure_chunk(archetype, slot);
        }
    }

    fn bytes(&self) -> u64 {
        let chunks = self
            .columns
            .iter()
            .flat_map(|column| column.chunks.iter())
            .map(|chunk| chunk.0.try_borrow().map_or(0, |chunk| chunk.bytes()))
            .fold(0, u64::saturating_add);
        let tables: usize = self.columns.iter().map(Column::table_room).sum();
        chunks.saturating_add(u64::try_from(tables).unwrap_or(u64::MAX))
    }
}

impl<T> Drop for DenseStore<T> {
    /// The chunks still held, and the tables of their cells, go back to the account with the
    /// store.
    fn drop(&mut self) {
        for column in &self.columns {
            if column.counted > 0 {
                self.account.block_given_back(column.counted);
            }
        }
        for chunk in self
            .columns
            .iter_mut()
            .flat_map(|column| column.chunks.iter_mut())
        {
            let held = chunk.0.get_mut().held();
            if held > 0 {
                self.account.block_given_back(held);
            }
        }
    }
}

/// A row taken out of a column: its value, its switch, and the version of its last change.
struct Taken<T> {
    value: T,
    switch: bool,
    version: u64,
}

/// Takes the value at `hole` out of `column`, the value at `last` (the last row of its
/// group) taking its place with its switch and its mark; returns it.
fn take_row<T>(
    column: &mut Column<T>,
    hole: Row,
    last: Row,
    switched: bool,
) -> Result<Taken<T>, EcsError> {
    let hole_place = hole.place(column.shift);
    let last_place = last.place(column.shift);
    let last_chunk = column
        .chunks
        .get_mut(as_index(last_place.slot))
        .ok_or(EcsError::NoSuchRow)?
        .0
        .get_mut();
    if as_index(last_place.offset).saturating_add(1) != last_chunk.rows.len() {
        return Err(EcsError::NoSuchRow);
    }
    let last_switch = switched && last_chunk.meta.switch(last_place.offset);
    if switched {
        last_chunk.meta.set_switch(last_place.offset, false);
    }
    let moved = last_chunk.rows.pop().ok_or(EcsError::NoSuchRow)?;
    let moved_version = last_chunk.meta.marks.pop();
    if hole == last {
        return Ok(Taken {
            value: moved,
            switch: last_switch,
            version: moved_version,
        });
    }
    let hole_chunk = column
        .chunks
        .get_mut(as_index(hole_place.slot))
        .ok_or(EcsError::NoSuchRow)?
        .0
        .get_mut();
    let hole_switch = switched && hole_chunk.meta.switch(hole_place.offset);
    if switched {
        hole_chunk.meta.set_switch(hole_place.offset, last_switch);
    }
    let offset = as_index(hole_place.offset);
    let hole_version = hole_chunk.meta.marks.row_version(offset);
    hole_chunk.meta.marks.set(offset, moved_version);
    let slot = hole_chunk.rows.get_mut(offset).ok_or(EcsError::NoSuchRow)?;
    Ok(Taken {
        value: mem::replace(slot, moved),
        switch: hole_switch,
        version: hole_version,
    })
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::Ordering;

    use super::*;
    use crate::identity::MachineId;

    /// The bytes of a chunk of 64 rows of `MachineId` with a word of switches.
    const CHUNK_BYTES: u64 = 64 * 4 + 8;

    #[test]
    fn chunks_counted_in_their_account() -> Result<(), EcsError> {
        let account = t3dd_alloc::declare_account("test.ecs.chunks")
            .map_err(|_| EcsError::NoMemoryAccount)?;
        let archetype = ArchetypeId(0);
        let mut store = DenseStore::<MachineId>::new(Switches::BornOn, false, account);
        store.add_column(archetype, 6);
        store.ensure_chunk(archetype, 0);
        store.ensure_chunk(archetype, 2);
        store.ensure_chunk(archetype, 0);
        // One block per chunk that holds memory, counted once, and one for the table of the
        // cells of the chunks (three cells, each on its own cache line).
        let table = |store: &DenseStore<MachineId>| {
            store
                .columns
                .first()
                .map_or(0, |column| u64::try_from(column.table_room()).unwrap_or(0))
        };
        assert_eq!(account.stats().blocks, 3);
        assert_eq!(
            account.stats().reserved_bytes,
            2 * CHUNK_BYTES + table(&store)
        );
        // A chunk given back once; a slot without memory gives nothing.
        assert_eq!(store.release_chunk(archetype, 2), CHUNK_BYTES);
        assert_eq!(store.release_chunk(archetype, 2), 0);
        assert_eq!(store.release_chunk(archetype, 1), 0);
        // Counted until it is freed, apart from the store.
        assert_eq!(account.stats().blocks, 3);
        let mut gone = RoomToFree::default();
        store.take_released(&mut gone);
        assert_eq!(account.stats().blocks, 3);
        drop(gone);
        assert_eq!(account.stats().blocks, 2);
        assert_eq!(account.stats().reserved_bytes, CHUNK_BYTES + table(&store));
        assert_eq!(store.bytes(), CHUNK_BYTES + table(&store));
        // A value staged and dropped leaves the column as it was.
        store.stage(BundleValue::Reflected(&MachineId(7)))?;
        store.unstage();
        assert!(store.push_staged(archetype, Row::from_raw(0), 1).is_err());
        // A refused conversion leaves nothing waiting, not even the value staged before.
        store.stage(BundleValue::Reflected(&MachineId(5)))?;
        assert!(store.stage(BundleValue::Reflected(&1.5_f32)).is_err());
        assert!(store.push_staged(archetype, Row::from_raw(0), 1).is_err());
        store.stage(BundleValue::Reflected(&MachineId(7)))?;
        store.push_staged(archetype, Row::from_raw(0), 1)?;
        // What is left goes back with the store.
        drop(store);
        assert_eq!(account.stats().blocks, 0);
        assert_eq!(account.stats().reserved_bytes, 0);
        Ok(())
    }

    #[test]
    fn the_marks_by_row_are_counted_with_their_chunk() -> Result<(), EcsError> {
        let account = t3dd_alloc::declare_account("test.ecs.chunks.by_row")
            .map_err(|_| EcsError::NoMemoryAccount)?;
        let archetype = ArchetypeId(0);
        let mut store = DenseStore::<MachineId>::new(Switches::Without, true, account);
        store.add_column(archetype, 6);
        store.ensure_chunk(archetype, 0);
        let table = store
            .columns
            .first()
            .map_or(0, |column| u64::try_from(column.table_room()).unwrap_or(0));
        // The rows and their offsets of 32 bits, one block, counted once.
        assert_eq!(account.stats().blocks, 2);
        assert_eq!(account.stats().reserved_bytes, 64 * 4 + 64 * 4 + table);
        assert_eq!(store.release_chunk(archetype, 0), 64 * 4 + 64 * 4);
        store.take_released(&mut RoomToFree::default());
        assert_eq!(account.stats().blocks, 1);
        assert_eq!(account.stats().reserved_bytes, table);
        drop(store);
        assert_eq!(account.stats().blocks, 0);
        assert_eq!(account.stats().reserved_bytes, 0);
        Ok(())
    }

    #[test]
    fn a_row_keeps_its_mark_where_it_moves() -> Result<(), EcsError> {
        let account =
            t3dd_alloc::declare_account("test.ecs.marks").map_err(|_| EcsError::NoMemoryAccount)?;
        let (from, to) = (ArchetypeId(0), ArchetypeId(1));
        let mut store = DenseStore::<MachineId>::new(Switches::Without, true, account);
        store.add_column(from, 6);
        store.add_column(to, 6);
        store.ensure_chunk(from, 0);
        store.ensure_chunk(to, 0);
        for (row, version) in [(0, 3), (1, 5), (2, 9)] {
            store.stage(BundleValue::Reflected(&MachineId(row)))?;
            store.push_staged(from, Row::from_raw(row), version)?;
        }
        // The row 0 leaves for `to`; the last row (marked 9) takes its place.
        store.take_into(
            from,
            Row::from_raw(0),
            Row::from_raw(2),
            Some((to, Row::from_raw(0))),
        )?;
        let mark = |archetype, row| {
            store
                .column_metas(archetype)
                .and_then(|column| column.chunk_meta(0))
                .map(|meta| meta.marks().row_version(row))
        };
        assert_eq!(mark(from, 0)?, 9);
        assert_eq!(mark(from, 1)?, 5);
        assert_eq!(mark(to, 0)?, 3);
        assert_eq!(store.column_version(to)?.load(Ordering::Relaxed), 3);
        Ok(())
    }
}
