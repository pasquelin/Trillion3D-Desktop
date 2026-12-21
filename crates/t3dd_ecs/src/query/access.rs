//! What a query reads and writes (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.7, §3.9): `&T`, `&mut T`,
//! `Option<&T>`, the switch of a type (`Switch<T>`, `SwitchMut<T>`), and their tuples up to
//! eight. The accesses are read through a trait, when the query is built, never guessed from a
//! text.
//!
//! The stores a query borrows are held by the query as a row of erased guards, one per type in
//! order, never as a type the access projects: so a query is covariant in what it reads, and a
//! query of `(&'static mut A, &'static B)` is given where `(&'w mut A, &'w B)` is asked (an
//! alias of a parameter, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.9).

use core::any::Any;
use core::ops::Range;

use t3dd_reflect::Reflected;

use crate::entity::EntityHandle;
use crate::entity::keyed::KeyedColumn;
use crate::query::fetch::{
    ChunkAt, DataKey, ExclusiveChunk, KeyedRead, MetaView, OptionalChunk, OptionalColumn,
    ReadChunk, SharedChunk, TypedColumn, TypedStore,
};
use crate::query::filter::key_of;
use crate::query::write::{ChunkWrite, RowRef, TrackedMut};
use crate::registry::ArchetypeId;
use crate::registry::decl::{Component, Storage, refuse_write_in_place};
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::storage::BlockIndex;

/// How a query touches a type.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AccessMode {
    /// It reads it: many at once.
    Read,
    /// It writes it: alone.
    Write,
}

/// What a query reads or writes of each row: `&T`, `&mut T`, `Option<&T>`, the switch of a type
/// declared `toggle` (`Switch<T>` to read it, `SwitchMut<T>` to read and set it), or a tuple of
/// them up to eight (past that, a grouping of parameters). Its methods are the query's own.
///
/// A keyed type (`Storage::Keyed`) is read, never written by a query: `&T` by handle
/// (`Query::get`), `Option<&T>` by handle and row by row, its value found by the entity of the
/// row (one read of a page).
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be read by a query",
    note = "a query reads `&T`, writes `&mut T`, reads `Option<&T>` of a component, reads `Switch<T>` or sets `SwitchMut<T>` of a component declared `toggle`, or a tuple of them up to eight"
)]
pub trait RowAccess {
    /// What a run of rows gives: a slice to read, a tracked slice to write.
    type Run<'r>;
    /// What a row gives: a reference to read, a tracked reference to write.
    type Item<'r>;
    /// What a row read by its handle gives.
    type ReadItem<'q>;
    /// The columns of one archetype, found once for all its chunks.
    #[doc(hidden)]
    type Columns<'s>;
    /// The chunks of one step of the walk.
    #[doc(hidden)]
    type Chunks<'s>;
    /// The count of types.
    #[doc(hidden)]
    const TYPES: usize;

    /// The types, in order, with how each is touched.
    #[doc(hidden)]
    fn declare(types: &FrozenTypes, out: &mut Vec<DataKey>) -> Result<(), EcsError>;
    /// Finds the columns of `archetype` in `stores` (this access's own, in order): each store
    /// resolved to its type and its column looked up, once for all the chunks of the archetype.
    #[doc(hidden)]
    fn columns<'s>(
        stores: &'s [TypedStore<'_>],
        archetype: ArchetypeId,
    ) -> Result<Self::Columns<'s>, EcsError>;
    /// Borrows the chunks `block` of `columns`: nothing looked up, the borrows alone.
    #[doc(hidden)]
    fn chunks<'s>(
        columns: &Self::Columns<'s>,
        block: BlockIndex,
    ) -> Result<Self::Chunks<'s>, EcsError>;
    /// Borrows the chunks of `at` in `stores`, for a single chunk (a row taken by its handle).
    #[doc(hidden)]
    fn chunks_at<'s>(
        stores: &'s [TypedStore<'_>],
        at: ChunkAt,
    ) -> Result<Self::Chunks<'s>, EcsError> {
        Self::chunks(&Self::columns(stores, at.archetype)?, at.block)
    }
    /// What the chunk of the type of rank `index` holds beside its rows.
    #[doc(hidden)]
    fn meta<'g>(chunks: &'g Self::Chunks<'_>, index: usize) -> Option<MetaView<'g>>;
    /// The run `rows` of the chunks, written at `version`.
    #[doc(hidden)]
    fn run<'r>(
        chunks: &'r mut Self::Chunks<'_>,
        rows: Range<usize>,
        whole: bool,
        version: u64,
    ) -> Self::Run<'r>;
    /// The row `row` of the chunks, of the entity `entity`, written at `version`.
    #[doc(hidden)]
    fn item<'r>(
        chunks: &'r mut Self::Chunks<'_>,
        row: usize,
        entity: EntityHandle,
        version: u64,
    ) -> Self::Item<'r>;
    /// The end of the walk of the chunks: the bit `first + rank` of `changed` set for each
    /// type written that changed a row. Nothing to do for a type only read, but written by
    /// every access all the same (the form `unwritten` of `row_as_walk_chunk!` for those that
    /// only read): a write that forgot it would lose its marks without a word.
    #[doc(hidden)]
    fn finish(chunks: &Self::Chunks<'_>, version: u64, first: usize, changed: &mut u64);
    /// What a row taken by its handle to write (`Query::get_mut`) borrows: the chunks of a
    /// walk, but for a keyed type read as `&T`, whose value is found by the entity. A path of
    /// its own, so that a walk reads `&T` from the chunk alone, without a choice per row.
    #[doc(hidden)]
    type RowChunks<'s>;
    /// Borrows what the row of `entity`, in the chunk `at`, is taken from.
    #[doc(hidden)]
    fn row_chunks<'s>(
        stores: &'s [TypedStore<'_>],
        at: ChunkAt,
        entity: EntityHandle,
    ) -> Result<Self::RowChunks<'s>, EcsError>;
    /// The row `row` of what `row_chunks` borrowed, written at `version`.
    #[doc(hidden)]
    fn row_item<'r>(
        chunks: &'r mut Self::RowChunks<'_>,
        row: usize,
        entity: EntityHandle,
        version: u64,
    ) -> Self::Item<'r>;
    /// The end of the write of the row, as `finish`, and written by every access as it.
    #[doc(hidden)]
    fn row_finish(chunks: &Self::RowChunks<'_>, version: u64, first: usize, changed: &mut u64);
    /// The row `row` of the chunk `at`, of the entity `entity`, read by its handle.
    #[doc(hidden)]
    fn read<'q>(
        stores: &'q [TypedStore<'_>],
        at: ChunkAt,
        row: usize,
        entity: EntityHandle,
    ) -> Result<Self::ReadItem<'q>, EcsError>;
}

/// The bit of the type of rank `rank` in the mask of the types a walk changed (none past 64,
/// which `QueryState::new` refuses).
pub(crate) fn rank_bit(rank: usize) -> u64 {
    1_u64
        .checked_shl(t3dd_base::saturated_u32(rank))
        .unwrap_or(0)
}

/// The key of `T`, declared with how it is touched.
pub(crate) fn declare_one<T: Component>(
    types: &FrozenTypes,
    out: &mut Vec<DataKey>,
    write: bool,
    optional: bool,
) -> Result<(), EcsError> {
    let key = key_of::<T>(types)?;
    let decl = types.decl(key)?;
    out.push(DataKey {
        key,
        write,
        optional,
        // A link declared keyed has no keyed store: refused by the query, never read here.
        keyed: matches!(decl.storage, Storage::Keyed) && decl.relation.is_none(),
    });
    Ok(())
}

/// The store of the first of `stores`, borrowed by the query.
pub(crate) fn first<'s, 'w>(stores: &'s [TypedStore<'w>]) -> Result<&'s TypedStore<'w>, EcsError> {
    stores.first().ok_or(EcsError::UnknownType)
}

/// What a borrow in an archetype without a column of the type gives: `None`, any other error
/// kept. The one reading of an absent type, for an access that is optional.
pub(crate) fn absent_as_none<C>(borrowed: Result<C, EcsError>) -> Result<Option<C>, EcsError> {
    match borrowed {
        Ok(found) => Ok(Some(found)),
        Err(EcsError::NoComponent) => Ok(None),
        Err(error) => Err(error),
    }
}

/// A row read by its handle in the store: in its chunk, or by its entity in a keyed store.
fn read_row<'q, T: Reflected>(
    store: &'q TypedStore<'_>,
    at: ChunkAt,
    row: usize,
    entity: EntityHandle,
) -> Result<RowRef<'q, T>, EcsError> {
    match store.keyed() {
        Some(keyed) => keyed_row(keyed, entity).map(RowRef::keyed),
        None => {
            let chunk = store.columns()?.chunk::<T>(at.archetype, at.block)?;
            Ok(RowRef::column(chunk.into_row(row)?))
        }
    }
}

/// The value of `entity` in a keyed store, as a `T`: `NoComponent` when it has none.
fn keyed_row<T: Reflected>(keyed: &dyn KeyedColumn, entity: EntityHandle) -> Result<&T, EcsError> {
    keyed
        .value(entity)
        .and_then(|value| (value as &dyn Any).downcast_ref::<T>())
        .ok_or(EcsError::NoComponent)
}

/// The row of a handle taken from the chunk of a walk, for an access whose `RowChunks` are its
/// `Chunks`: `row_chunks` and `row_item` are those of the walk; for the form `write`,
/// `row_finish` too; for the form `read`, the ends `finish` and `row_finish` of an access that
/// only reads, which mark nothing. The form `unwritten` writes those two ends alone, for an
/// access that only reads but takes its row its own way. Written by a macro, for an associated
/// type has no default in stable Rust, and the two ends have none, so that no write forgets
/// its marks.
macro_rules! row_as_walk_chunk {
    (unwritten) => {
        fn finish(_chunks: &Self::Chunks<'_>, _version: u64, _first: usize, _changed: &mut u64) {}

        fn row_finish(
            _chunks: &Self::RowChunks<'_>,
            _version: u64,
            _first: usize,
            _changed: &mut u64,
        ) {
        }
    };
    (read) => {
        row_as_walk_chunk!(rows);
        row_as_walk_chunk!(unwritten);
    };
    (write) => {
        row_as_walk_chunk!(rows);

        fn row_finish(chunks: &Self::RowChunks<'_>, version: u64, first: usize, changed: &mut u64) {
            Self::finish(chunks, version, first, changed);
        }
    };
    (rows) => {
        fn row_chunks<'s>(
            stores: &'s [TypedStore<'_>],
            at: ChunkAt,
            _entity: EntityHandle,
        ) -> Result<Self::RowChunks<'s>, EcsError> {
            Self::chunks_at(stores, at)
        }

        fn row_item<'r>(
            chunks: &'r mut Self::RowChunks<'_>,
            row: usize,
            entity: EntityHandle,
            version: u64,
        ) -> Self::Item<'r> {
            Self::item(chunks, row, entity, version)
        }
    };
}
pub(crate) use row_as_walk_chunk;

/// Fixed (structure): the types one component of a query names, its own, whatever the access
/// (read, write, optional read, or its switch).
pub(crate) const ONE_TYPE: usize = 1;

impl<T: Component> RowAccess for &T {
    type Run<'r> = &'r [T];
    type Item<'r> = &'r T;
    type ReadItem<'q> = RowRef<'q, T>;
    type Columns<'s> = TypedColumn<'s, T>;
    type Chunks<'s> = SharedChunk<'s, T>;
    type RowChunks<'s> = ReadChunk<'s, T>;
    const TYPES: usize = ONE_TYPE;

    fn declare(types: &FrozenTypes, out: &mut Vec<DataKey>) -> Result<(), EcsError> {
        declare_one::<T>(types, out, false, false)
    }

    fn columns<'s>(
        stores: &'s [TypedStore<'_>],
        archetype: ArchetypeId,
    ) -> Result<Self::Columns<'s>, EcsError> {
        // A keyed type is never walked as `&T`: the walk is refused before any chunk.
        first(stores)?.column(archetype)
    }

    fn chunks<'s>(
        columns: &Self::Columns<'s>,
        block: BlockIndex,
    ) -> Result<Self::Chunks<'s>, EcsError> {
        SharedChunk::borrow(columns, block)
    }

    fn meta<'g>(chunks: &'g Self::Chunks<'_>, index: usize) -> Option<MetaView<'g>> {
        (index == 0).then(|| chunks.meta())
    }

    fn run<'r>(
        chunks: &'r mut Self::Chunks<'_>,
        rows: Range<usize>,
        _whole: bool,
        _version: u64,
    ) -> Self::Run<'r> {
        chunks.rows(rows)
    }

    fn item<'r>(
        chunks: &'r mut Self::Chunks<'_>,
        row: usize,
        _entity: EntityHandle,
        _version: u64,
    ) -> Self::Item<'r> {
        // Invariant: `row < len`, the rows the walk gives (`Walker::chunk` bounds them by the
        // rows the layout counts in the chunk and by its entities), and the storage keeps the
        // rows of each column of a chunk equal to that count at every change of structure:
        // the index is in the chunk.
        &chunks.chunk.rows()[row]
    }

    row_as_walk_chunk!(unwritten);

    fn row_chunks<'s>(
        stores: &'s [TypedStore<'_>],
        at: ChunkAt,
        entity: EntityHandle,
    ) -> Result<Self::RowChunks<'s>, EcsError> {
        let store = first(stores)?;
        match store.keyed() {
            // The value of the entity, `NoComponent` when it has none.
            Some(keyed) => keyed_row(keyed, entity).map(ReadChunk::Keyed),
            None => Self::chunks_at(stores, at).map(ReadChunk::Present),
        }
    }

    fn row_item<'r>(
        chunks: &'r mut Self::RowChunks<'_>,
        row: usize,
        _entity: EntityHandle,
        _version: u64,
    ) -> Self::Item<'r> {
        match chunks {
            // Invariant: `row < len`, the row of the entity in its chunk, which the layouts the
            // query holds give.
            ReadChunk::Present(chunk) => &chunk.chunk.rows()[row],
            ReadChunk::Keyed(value) => value,
        }
    }

    fn read<'q>(
        stores: &'q [TypedStore<'_>],
        at: ChunkAt,
        row: usize,
        entity: EntityHandle,
    ) -> Result<Self::ReadItem<'q>, EcsError> {
        read_row(first(stores)?, at, row, entity)
    }
}

impl<T: Component> RowAccess for &mut T {
    type Run<'r> = ChunkWrite<'r, T>;
    type Item<'r> = TrackedMut<'r, T>;
    type ReadItem<'q> = RowRef<'q, T>;
    type Columns<'s> = TypedColumn<'s, T>;
    type Chunks<'s> = ExclusiveChunk<'s, T>;
    type RowChunks<'s> = ExclusiveChunk<'s, T>;
    const TYPES: usize = ONE_TYPE;

    fn declare(types: &FrozenTypes, out: &mut Vec<DataKey>) -> Result<(), EcsError> {
        // A type that changes only through an application is never written in place: refused
        // when the code compiles, for a query, `get_mut` and `TrackedMut` alike, at no cost
        // when it runs (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md amendment 27 point 22 (c)).
        const { refuse_write_in_place(T::DECL) }
        declare_one::<T>(types, out, true, false)
    }

    fn columns<'s>(
        stores: &'s [TypedStore<'_>],
        archetype: ArchetypeId,
    ) -> Result<Self::Columns<'s>, EcsError> {
        first(stores)?.column(archetype)
    }

    fn chunks<'s>(
        columns: &Self::Columns<'s>,
        block: BlockIndex,
    ) -> Result<Self::Chunks<'s>, EcsError> {
        ExclusiveChunk::borrow(columns, block)
    }

    fn meta<'g>(chunks: &'g Self::Chunks<'_>, index: usize) -> Option<MetaView<'g>> {
        (index == 0).then(|| chunks.meta())
    }

    fn run<'r>(
        chunks: &'r mut Self::Chunks<'_>,
        rows: Range<usize>,
        whole: bool,
        version: u64,
    ) -> Self::Run<'r> {
        let start = rows.start;
        let (all, marks) = chunks.parts_mut();
        ChunkWrite {
            rows: all.get_mut(rows).unwrap_or_default(),
            marks,
            start,
            whole,
            version,
        }
    }

    fn item<'r>(
        chunks: &'r mut Self::Chunks<'_>,
        row: usize,
        _entity: EntityHandle,
        version: u64,
    ) -> Self::Item<'r> {
        let (all, marks) = chunks.parts_mut();
        TrackedMut {
            // Invariant: `row < len`, as for `&T` above: the index is in the chunk.
            value: &mut all[row],
            marks,
            row,
            version,
            marked: false,
        }
    }

    fn finish(chunks: &Self::Chunks<'_>, version: u64, first: usize, changed: &mut u64) {
        if chunks.finish(version) {
            *changed |= rank_bit(first);
        }
    }

    // The row of a handle is the chunk of a walk: a type written is never keyed.
    row_as_walk_chunk!(write);

    fn read<'q>(
        stores: &'q [TypedStore<'_>],
        at: ChunkAt,
        row: usize,
        entity: EntityHandle,
    ) -> Result<Self::ReadItem<'q>, EcsError> {
        read_row(first(stores)?, at, row, entity)
    }
}

impl<T: Component> RowAccess for Option<&T> {
    type Run<'r> = Option<&'r [T]>;
    type Item<'r> = Option<&'r T>;
    type ReadItem<'q> = Option<RowRef<'q, T>>;
    type Columns<'s> = OptionalColumn<'s, T>;
    type Chunks<'s> = OptionalChunk<'s, T>;
    type RowChunks<'s> = OptionalChunk<'s, T>;
    const TYPES: usize = ONE_TYPE;

    fn declare(types: &FrozenTypes, out: &mut Vec<DataKey>) -> Result<(), EcsError> {
        declare_one::<T>(types, out, false, true)
    }

    fn columns<'s>(
        stores: &'s [TypedStore<'_>],
        archetype: ArchetypeId,
    ) -> Result<Self::Columns<'s>, EcsError> {
        let store = first(stores)?;
        if let Some(keyed) = store.keyed() {
            return Ok(OptionalColumn::Keyed(KeyedRead(keyed)));
        }
        // An archetype without the type has no column of it: absent for all its chunks.
        Ok(match absent_as_none(store.column(archetype))? {
            Some(column) => OptionalColumn::Present(column),
            None => OptionalColumn::Absent,
        })
    }

    fn chunks<'s>(
        columns: &Self::Columns<'s>,
        block: BlockIndex,
    ) -> Result<Self::Chunks<'s>, EcsError> {
        Ok(match columns {
            OptionalColumn::Present(column) => {
                OptionalChunk::Present(SharedChunk::borrow(column, block)?)
            }
            OptionalColumn::Absent => OptionalChunk::Absent,
            OptionalColumn::Keyed(keyed) => OptionalChunk::Keyed(*keyed),
        })
    }

    fn meta<'g>(chunks: &'g Self::Chunks<'_>, index: usize) -> Option<MetaView<'g>> {
        match chunks {
            OptionalChunk::Present(chunk) if index == 0 => Some(chunk.meta()),
            _ => None,
        }
    }

    fn run<'r>(
        chunks: &'r mut Self::Chunks<'_>,
        rows: Range<usize>,
        _whole: bool,
        _version: u64,
    ) -> Self::Run<'r> {
        // A keyed type is never walked by runs: the walk is refused before any chunk.
        match chunks {
            OptionalChunk::Present(chunk) => Some(chunk.rows(rows)),
            OptionalChunk::Absent | OptionalChunk::Keyed(_) => None,
        }
    }

    fn item<'r>(
        chunks: &'r mut Self::Chunks<'_>,
        row: usize,
        entity: EntityHandle,
        _version: u64,
    ) -> Self::Item<'r> {
        match chunks {
            OptionalChunk::Present(chunk) => chunk.chunk.rows().get(row),
            OptionalChunk::Absent => None,
            OptionalChunk::Keyed(keyed) => keyed_row(keyed.0, entity).ok(),
        }
    }

    // The row of a handle is the chunk of a walk: a keyed type is found by the entity there
    // too.
    row_as_walk_chunk!(read);

    fn read<'q>(
        stores: &'q [TypedStore<'_>],
        at: ChunkAt,
        row: usize,
        entity: EntityHandle,
    ) -> Result<Self::ReadItem<'q>, EcsError> {
        absent_as_none(read_row(first(stores)?, at, row, entity))
    }
}

/// The stores of a tuple of accesses, split: each element in turn takes its own, after those
/// of the elements before it, and makes its part by `$make`, which names them `$own`.
macro_rules! split_stores {
    ($stores:ident, $own:ident, $(($element:ident, $make:expr)),+) => {{
        let mut rest = $stores;
        let parts = ($({
            let ($own, after) = rest
                .split_at_checked($element::TYPES)
                .ok_or(EcsError::UnknownType)?;
            rest = after;
            $make
        },)+);
        // Every store taken, each by its own element.
        debug_assert!(rest.is_empty());
        parts
    }};
}

/// The end of a walk of a tuple of accesses: `$end` of each element in turn, its bits of
/// change after those of the elements before it. The tuple is taken apart into one name per
/// element (`$part`), never read by the place of an element.
macro_rules! finish_each {
    ($end:ident, $chunks:ident, $version:ident, $first:ident, $changed:ident,
        $(($element:ident, $part:ident)),+) => {{
        let ($($part,)+) = $chunks;
        let mut at = $first;
        $(
            $element::$end($part, $version, at, $changed);
            at += $element::TYPES;
        )+
        debug_assert_eq!(at - $first, Self::TYPES);
    }};
}

/// The tuples of accesses, up to eight: each element in turn, its types after those of the
/// elements before it. Each element has a name (`$part`) its part of a tuple is taken apart
/// into.
macro_rules! row_access_tuple {
    ($(($element:ident, $part:ident)),+) => {
        impl<$($element: RowAccess),+> RowAccess for ($($element,)+) {
            type Run<'r> = ($($element::Run<'r>,)+);
            type Item<'r> = ($($element::Item<'r>,)+);
            type ReadItem<'q> = ($($element::ReadItem<'q>,)+);
            type Columns<'s> = ($($element::Columns<'s>,)+);
            type Chunks<'s> = ($($element::Chunks<'s>,)+);
            type RowChunks<'s> = ($($element::RowChunks<'s>,)+);
            const TYPES: usize = 0 $(+ $element::TYPES)+;

            fn declare(types: &FrozenTypes, out: &mut Vec<DataKey>) -> Result<(), EcsError> {
                $($element::declare(types, out)?;)+
                Ok(())
            }

            fn columns<'s>(
                stores: &'s [TypedStore<'_>],
                archetype: ArchetypeId,
            ) -> Result<Self::Columns<'s>, EcsError> {
                Ok(split_stores!(stores, own, $(($element, $element::columns(own, archetype)?)),+))
            }

            fn chunks<'s>(
                columns: &Self::Columns<'s>,
                block: BlockIndex,
            ) -> Result<Self::Chunks<'s>, EcsError> {
                let ($($part,)+) = columns;
                Ok(($($element::chunks($part, block)?,)+))
            }

            fn meta<'g>(chunks: &'g Self::Chunks<'_>, index: usize) -> Option<MetaView<'g>> {
                let ($($part,)+) = chunks;
                let mut first = 0_usize;
                $(
                    if index < first + $element::TYPES {
                        return $element::meta($part, index - first);
                    }
                    first += $element::TYPES;
                )+
                debug_assert_eq!(first, Self::TYPES);
                None
            }

            fn run<'r>(
                chunks: &'r mut Self::Chunks<'_>,
                rows: Range<usize>,
                whole: bool,
                version: u64,
            ) -> Self::Run<'r> {
                let ($($part,)+) = chunks;
                ($($element::run($part, rows.clone(), whole, version),)+)
            }

            fn item<'r>(
                chunks: &'r mut Self::Chunks<'_>,
                row: usize,
                entity: EntityHandle,
                version: u64,
            ) -> Self::Item<'r> {
                let ($($part,)+) = chunks;
                ($($element::item($part, row, entity, version),)+)
            }

            fn finish(chunks: &Self::Chunks<'_>, version: u64, first: usize, changed: &mut u64) {
                finish_each!(finish, chunks, version, first, changed, $(($element, $part)),+);
            }

            fn row_chunks<'s>(
                stores: &'s [TypedStore<'_>],
                at: ChunkAt,
                entity: EntityHandle,
            ) -> Result<Self::RowChunks<'s>, EcsError> {
                Ok(split_stores!(
                    stores,
                    own,
                    $(($element, $element::row_chunks(own, at, entity)?)),+
                ))
            }

            fn row_item<'r>(
                chunks: &'r mut Self::RowChunks<'_>,
                row: usize,
                entity: EntityHandle,
                version: u64,
            ) -> Self::Item<'r> {
                let ($($part,)+) = chunks;
                ($($element::row_item($part, row, entity, version),)+)
            }

            fn row_finish(
                chunks: &Self::RowChunks<'_>,
                version: u64,
                first: usize,
                changed: &mut u64,
            ) {
                finish_each!(row_finish, chunks, version, first, changed, $(($element, $part)),+);
            }

            fn read<'q>(
                stores: &'q [TypedStore<'_>],
                at: ChunkAt,
                row: usize,
                entity: EntityHandle,
            ) -> Result<Self::ReadItem<'q>, EcsError> {
                Ok(split_stores!(
                    stores,
                    own,
                    $(($element, $element::read(own, at, row, entity)?)),+
                ))
            }
        }
    };
}

row_access_tuple!((A, part_a));
row_access_tuple!((A, part_a), (B, part_b));
row_access_tuple!((A, part_a), (B, part_b), (C, part_c));
row_access_tuple!((A, part_a), (B, part_b), (C, part_c), (D, part_d));
row_access_tuple!(
    (A, part_a),
    (B, part_b),
    (C, part_c),
    (D, part_d),
    (E, part_e)
);
row_access_tuple!(
    (A, part_a),
    (B, part_b),
    (C, part_c),
    (D, part_d),
    (E, part_e),
    (F, part_f)
);
row_access_tuple!(
    (A, part_a),
    (B, part_b),
    (C, part_c),
    (D, part_d),
    (E, part_e),
    (F, part_f),
    (G, part_g)
);
row_access_tuple!(
    (A, part_a),
    (B, part_b),
    (C, part_c),
    (D, part_d),
    (E, part_e),
    (F, part_f),
    (G, part_g),
    (H, part_h)
);
