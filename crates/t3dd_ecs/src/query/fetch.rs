//! What the traits of the queries carry between the world and a walk: public so that the
//! traits can name them, in a module nobody outside the crate can name, every field private.
//! A game never sees them; the code a derivation makes neither.

use core::ops::Range;

use atomic_refcell::AtomicRef;
use t3dd_reflect::Reflected;

use crate::entity::keyed::KeyedColumn;
use crate::entity::world::WorldCells;
use crate::registry::error::{BorrowNow, EcsError};
use crate::registry::{ArchetypeId, ComponentKey};
use crate::storage::{
    BlockIndex, ChunkExclusive, ChunkMeta, ChunkShared, ColumnCells, MetaColumn, MetaShared,
    StoreGuard,
};

/// One type a query reads or writes, as its declaration gave it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DataKey {
    pub(crate) key: ComponentKey,
    /// Whether the query writes it.
    pub(crate) write: bool,
    /// Whether an archetype without it still matches (`Option<&T>`).
    pub(crate) optional: bool,
    /// Whether the type is keyed: outside the archetypes, found by entity.
    pub(crate) keyed: bool,
}

/// One chunk of the walk: its archetype and its slot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ChunkAt {
    pub(crate) archetype: ArchetypeId,
    pub(crate) block: BlockIndex,
}

/// Where a type of a query lives.
enum TypeHold<'w> {
    /// A store of columns.
    Columns(StoreGuard<'w>),
    /// A keyed store, read only.
    Keyed(AtomicRef<'w, Box<dyn KeyedColumn>>),
}

/// The store of one type of a query, borrowed in shared mode for the life of the query.
pub struct TypedStore<'w> {
    held: TypeHold<'w>,
}

impl<'w> TypedStore<'w> {
    /// The store of `wanted`, borrowed in shared mode: `Busy` while a change of structure is
    /// being made or the store is held in exclusive mode.
    pub(crate) fn borrow_data(cells: &'w WorldCells, wanted: &DataKey) -> Result<Self, EcsError> {
        if wanted.keyed {
            return Ok(Self {
                held: TypeHold::Keyed(cells.keyed(wanted.key)?.shared()?),
            });
        }
        Self::borrow(cells, wanted.key)
    }

    /// The store of columns of `key`, borrowed in shared mode: `Busy` while a change of
    /// structure is being made or the store is held in exclusive mode.
    pub(crate) fn borrow(cells: &'w WorldCells, key: ComponentKey) -> Result<Self, EcsError> {
        Ok(Self {
            held: TypeHold::Columns(cells.stores.borrow_store(key)?),
        })
    }

    /// The store of columns: `NoComponent` for a keyed store.
    pub(crate) fn columns(&self) -> Result<&StoreGuard<'w>, EcsError> {
        match &self.held {
            TypeHold::Columns(guard) => Ok(guard),
            TypeHold::Keyed(_) => Err(EcsError::NoComponent),
        }
    }

    /// The column of `T` of `archetype`, found once for its chunks: `NoComponent` for a keyed
    /// store or an archetype without the type.
    pub(crate) fn column<T: Reflected>(
        &self,
        archetype: ArchetypeId,
    ) -> Result<TypedColumn<'_, T>, EcsError> {
        Ok(TypedColumn {
            cells: self.columns()?.column(archetype)?,
        })
    }

    /// The keyed store, for a keyed type.
    pub(crate) fn keyed(&self) -> Option<&dyn KeyedColumn> {
        match &self.held {
            TypeHold::Columns(_) => None,
            TypeHold::Keyed(keyed) => Some(&***keyed),
        }
    }

    /// The version of the column of `archetype`; `NoComponent` for a keyed store.
    pub(crate) fn column_version(&self, archetype: ArchetypeId) -> Result<u64, EcsError> {
        self.columns()?.column_version(archetype)
    }

    /// What the chunk `at` holds beside its rows, borrowed in shared mode.
    pub(crate) fn meta(&self, at: ChunkAt) -> Result<MetaShared<'_>, EcsError> {
        self.columns()?.chunk_meta(at.archetype, at.block)
    }

    /// What the chunks of the column of `archetype` hold beside their rows, the column found
    /// once for all of them: `NoComponent` for a keyed store or an archetype without the type.
    pub(crate) fn meta_column(&self, archetype: ArchetypeId) -> Result<MetaColumn<'_>, EcsError> {
        self.columns()?.meta_column(archetype)
    }
}

/// The column of one type of a query in one archetype, found once for all its chunks: each
/// chunk is then borrowed without looking for the column again. A type of the storage is never
/// named by a public signature: this one stands for it.
pub struct TypedColumn<'s, T> {
    cells: ColumnCells<'s, T>,
}

/// What a chunk holds beside its rows, read by the filters of a walk.
#[derive(Clone, Copy)]
pub struct MetaView<'g> {
    pub(crate) meta: &'g ChunkMeta,
}

/// A chunk a query reads.
pub struct SharedChunk<'s, T> {
    pub(crate) chunk: ChunkShared<'s, T>,
}

impl<'s, T: Reflected> SharedChunk<'s, T> {
    /// The chunk `block` of the column, to read.
    pub(crate) fn borrow(column: &TypedColumn<'s, T>, block: BlockIndex) -> Result<Self, EcsError> {
        Ok(Self {
            chunk: column.cells.chunk(block)?,
        })
    }

    /// The rows `rows` of the chunk.
    pub(crate) fn rows(&self, rows: Range<usize>) -> &[T] {
        self.chunk.rows().get(rows).unwrap_or_default()
    }

    /// What the chunk holds beside its rows.
    pub(crate) fn meta(&self) -> MetaView<'_> {
        MetaView {
            meta: self.chunk.meta(),
        }
    }
}

/// What a row taken by its handle to write (`Query::get_mut`) reads of a type read as `&T`:
/// the chunk of its column, or, for a keyed type, the value of that entity.
pub enum ReadChunk<'s, T> {
    /// The chunk of the column of the type.
    Present(SharedChunk<'s, T>),
    /// A keyed type: the value of the entity of the row taken by its handle.
    Keyed(&'s T),
}

/// What a query that reads a type if present (`Option<&T>`) finds of it in an archetype, once
/// for its chunks.
pub enum OptionalColumn<'s, T> {
    /// The column of the type.
    Present(TypedColumn<'s, T>),
    /// The archetype has no column of the type.
    Absent,
    /// A keyed type: its value found by the entity of each row.
    Keyed(KeyedRead<'s>),
}

/// What a query that reads a type if present (`Option<&T>`) reads in a chunk.
pub enum OptionalChunk<'s, T> {
    /// The chunk of the column of the type.
    Present(SharedChunk<'s, T>),
    /// The archetype has no column of the type.
    Absent,
    /// A keyed type: its value found by the entity of each row.
    Keyed(KeyedRead<'s>),
}

/// A keyed store a query reads, borrowed with the query.
#[derive(Clone, Copy)]
pub struct KeyedRead<'s>(pub(crate) &'s dyn KeyedColumn);

/// A chunk a query writes: its rows and its marks, and the version of its last change when it
/// was borrowed, to know at its end whether a row changed.
pub struct ExclusiveChunk<'s, T> {
    pub(crate) chunk: ChunkExclusive<'s, T>,
    pub(crate) before: u64,
}

impl<'s, T: Reflected> ExclusiveChunk<'s, T> {
    /// The chunk `block` of the column, to write.
    pub(crate) fn borrow(column: &TypedColumn<'s, T>, block: BlockIndex) -> Result<Self, EcsError> {
        let chunk = column.cells.chunk_mut(block)?;
        let before = chunk.meta().marks().changed();
        Ok(Self { chunk, before })
    }

    /// What the chunk holds beside its rows.
    pub(crate) fn meta(&self) -> MetaView<'_> {
        MetaView {
            meta: self.chunk.meta(),
        }
    }

    /// The rows, and the marks and the switches beside them, to write both.
    pub(crate) fn parts_mut(&mut self) -> (&mut [T], &mut ChunkMeta) {
        self.chunk.parts_mut()
    }

    /// At the end of the walk of the chunk: when a row changed, the version of the column is
    /// raised, and whether one did.
    pub(crate) fn finish(&self, version: u64) -> bool {
        let changed = self.chunk.meta().marks().changed() > self.before;
        if changed {
            self.chunk.raise_column_version(version);
        }
        changed
    }
}
