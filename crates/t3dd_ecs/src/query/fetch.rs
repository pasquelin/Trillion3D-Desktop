//! What the traits of the queries carry between the world and a walk: public so that the
//! traits can name them, in a module nobody outside the crate can name, every field private.
//! A game never sees them; the code a derivation makes neither.

use core::ops::Range;

use atomic_refcell::AtomicRef;
use t3dd_reflect::Reflected;

use crate::change::marks::ChunkMarks;
use crate::entity::keyed::KeyedColumn;
use crate::entity::world::WorldCells;
use crate::registry::error::{BorrowNow, EcsError};
use crate::registry::{ArchetypeId, ComponentKey};
use crate::storage::{BlockIndex, ChunkExclusive, ChunkMeta, ChunkShared, MetaShared, StoreGuard};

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

/// The world a query borrows from.
#[derive(Clone, Copy)]
pub struct Source<'w> {
    pub(crate) cells: &'w WorldCells,
}

/// One chunk of the walk: its archetype and its slot, and the entity of the row for a row
/// taken by its handle (`Query::get_mut`): a keyed type read as `&T` is found by it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ChunkAt {
    pub(crate) archetype: ArchetypeId,
    pub(crate) block: BlockIndex,
    pub(crate) entity: Option<crate::entity::EntityHandle>,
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
    pub(crate) fn borrow_data(source: Source<'w>, wanted: &DataKey) -> Result<Self, EcsError> {
        if wanted.keyed {
            return Ok(Self {
                held: TypeHold::Keyed(source.cells.keyed(wanted.key)?.shared()?),
            });
        }
        Self::borrow(source, wanted.key)
    }

    /// The store of columns of `key`, borrowed in shared mode: `Busy` while a change of
    /// structure is being made or the store is held in exclusive mode.
    pub(crate) fn borrow(source: Source<'w>, key: ComponentKey) -> Result<Self, EcsError> {
        Ok(Self {
            held: TypeHold::Columns(source.cells.stores.borrow_store(key)?),
        })
    }

    /// The store of columns: `NoComponent` for a keyed store.
    pub(crate) fn columns(&self) -> Result<&StoreGuard<'w>, EcsError> {
        match &self.held {
            TypeHold::Columns(guard) => Ok(guard),
            TypeHold::Keyed(_) => Err(EcsError::NoComponent),
        }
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
    /// The chunk `at` of the store, to read.
    pub(crate) fn borrow(store: &'s TypedStore<'_>, at: ChunkAt) -> Result<Self, EcsError> {
        Ok(Self {
            chunk: store.columns()?.chunk::<T>(at.archetype, at.block)?,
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

/// What a query that reads a type (`&T`) reads in a chunk: the chunk of its column, or, for a
/// keyed type taken by a handle, the value of that entity.
pub enum ReadChunk<'s, T> {
    /// The chunk of the column of the type.
    Present(SharedChunk<'s, T>),
    /// A keyed type: the value of the entity of the row taken by its handle.
    Keyed(&'s T),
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
    /// The chunk `at` of the store, to write.
    pub(crate) fn borrow(store: &'s TypedStore<'_>, at: ChunkAt) -> Result<Self, EcsError> {
        let chunk = store.columns()?.chunk_mut::<T>(at.archetype, at.block)?;
        let before = chunk.meta().marks().changed();
        Ok(Self { chunk, before })
    }

    /// What the chunk holds beside its rows.
    pub(crate) fn meta(&self) -> MetaView<'_> {
        MetaView {
            meta: self.chunk.meta(),
        }
    }

    /// The rows and the marks, to write both.
    pub(crate) fn parts_mut(&mut self) -> (&mut [T], &mut ChunkMarks) {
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
