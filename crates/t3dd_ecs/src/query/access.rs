//! What a query reads and writes (docs/design/ecs.md §3.7, §3.9): `&T`, `&mut T`,
//! `Option<&T>`, and their tuples up to eight. The accesses are read through a trait, when the
//! query is built, never guessed from a text.

use core::ops::Range;

use t3dd_reflect::Reflected;

use crate::query::fetch::{
    ChunkAt, DataKey, ExclusiveChunk, MetaView, SharedChunk, Source, TypedStore,
};
use crate::query::filter::key_of;
use crate::query::write::{ChunkWrite, RowRef, TrackedMut};
use crate::registry::decl::Component;
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;

/// How a query touches a type.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AccessMode {
    /// It reads it: many at once.
    Read,
    /// It writes it: alone.
    Write,
}

/// What a query reads or writes of each row: `&T`, `&mut T`, `Option<&T>`, or a tuple of them
/// up to eight (past that, a grouping of parameters). Its methods are the query's own.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be read by a query",
    note = "a query reads `&T`, writes `&mut T`, reads `Option<&T>` of a component, or a tuple of them up to eight"
)]
pub trait RowAccess {
    /// What a run of rows gives: a slice to read, a tracked slice to write.
    type Run<'r>;
    /// What a row gives: a reference to read, a tracked reference to write.
    type Item<'r>;
    /// What a row read by its handle gives.
    type ReadItem<'q>;
    /// The stores of the query, borrowed for its life.
    #[doc(hidden)]
    type Lent<'w>;
    /// The chunks of one step of the walk.
    #[doc(hidden)]
    type Chunks<'s>;
    /// The count of types.
    #[doc(hidden)]
    const TYPES: usize;

    /// The types, in order, with how each is touched.
    #[doc(hidden)]
    fn declare(types: &FrozenTypes, out: &mut Vec<DataKey>) -> Result<(), EcsError>;
    /// Borrows the stores of `keys` (this access's own, in order).
    #[doc(hidden)]
    fn stores<'w>(source: Source<'w>, keys: &[DataKey]) -> Result<Self::Lent<'w>, EcsError>;
    /// The store of the type of rank `index`.
    #[doc(hidden)]
    fn store<'s, 'w>(stores: &'s Self::Lent<'w>, index: usize) -> Option<&'s TypedStore<'w>>;
    /// Borrows the chunks of `at`.
    #[doc(hidden)]
    fn chunks<'s>(stores: &'s Self::Lent<'_>, at: ChunkAt) -> Result<Self::Chunks<'s>, EcsError>;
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
    /// The row `row` of the chunks, written at `version`.
    #[doc(hidden)]
    fn item<'r>(chunks: &'r mut Self::Chunks<'_>, row: usize, version: u64) -> Self::Item<'r>;
    /// The end of the walk of the chunks: the bit `first + rank` of `changed` set for each
    /// type written that changed a row.
    #[doc(hidden)]
    fn finish(chunks: &Self::Chunks<'_>, version: u64, first: usize, changed: &mut u64);
    /// The row `row` of the chunk `at`, read by its handle.
    #[doc(hidden)]
    fn read<'q>(
        stores: &'q Self::Lent<'_>,
        at: ChunkAt,
        row: usize,
    ) -> Result<Self::ReadItem<'q>, EcsError>;
}

/// The bit of the type of rank `rank` in the mask of the types a walk changed (none past 64,
/// which `QueryState::new` refuses).
pub(crate) fn rank_bit(rank: usize) -> u64 {
    1_u64
        .checked_shl(u32::try_from(rank).unwrap_or(u32::MAX))
        .unwrap_or(0)
}

/// The key of `T`, declared with how it is touched.
fn declare_one<T: Component>(
    types: &FrozenTypes,
    out: &mut Vec<DataKey>,
    write: bool,
    optional: bool,
) -> Result<(), EcsError> {
    out.push(DataKey {
        key: key_of::<T>(types)?,
        write,
        optional,
    });
    Ok(())
}

/// The store of the first of `keys`.
fn first_store<'w>(source: Source<'w>, keys: &[DataKey]) -> Result<TypedStore<'w>, EcsError> {
    let key = keys.first().ok_or(EcsError::UnknownType)?.key;
    TypedStore::borrow(source, key)
}

/// A row read by its handle in the store.
fn read_row<'q, T: Reflected>(
    store: &'q TypedStore<'_>,
    at: ChunkAt,
    row: usize,
) -> Result<RowRef<'q, T>, EcsError> {
    let chunk = store.guard.chunk::<T>(at.archetype, at.block)?;
    Ok(RowRef(chunk.into_row(row)?))
}

impl<T: Component> RowAccess for &T {
    type Run<'r> = &'r [T];
    type Item<'r> = &'r T;
    type ReadItem<'q> = RowRef<'q, T>;
    type Lent<'w> = TypedStore<'w>;
    type Chunks<'s> = SharedChunk<'s, T>;
    const TYPES: usize = 1;

    fn declare(types: &FrozenTypes, out: &mut Vec<DataKey>) -> Result<(), EcsError> {
        declare_one::<T>(types, out, false, false)
    }

    fn stores<'w>(source: Source<'w>, keys: &[DataKey]) -> Result<Self::Lent<'w>, EcsError> {
        first_store(source, keys)
    }

    fn store<'s, 'w>(stores: &'s Self::Lent<'w>, index: usize) -> Option<&'s TypedStore<'w>> {
        (index == 0).then_some(stores)
    }

    fn chunks<'s>(stores: &'s Self::Lent<'_>, at: ChunkAt) -> Result<Self::Chunks<'s>, EcsError> {
        SharedChunk::borrow(stores, at)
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

    fn item<'r>(chunks: &'r mut Self::Chunks<'_>, row: usize, _version: u64) -> Self::Item<'r> {
        // Invariant: `row < len`, the rows the walk gives (`Walker::chunk` bounds them by the
        // rows the layout counts in the chunk and by its entities), and the storage keeps the
        // rows of each column of a chunk equal to that count at every change of structure:
        // the index is in the chunk.
        &chunks.chunk.rows()[row]
    }

    fn finish(_chunks: &Self::Chunks<'_>, _version: u64, _first: usize, _changed: &mut u64) {}

    fn read<'q>(
        stores: &'q Self::Lent<'_>,
        at: ChunkAt,
        row: usize,
    ) -> Result<Self::ReadItem<'q>, EcsError> {
        read_row(stores, at, row)
    }
}

impl<T: Component> RowAccess for &mut T {
    type Run<'r> = ChunkWrite<'r, T>;
    type Item<'r> = TrackedMut<'r, T>;
    type ReadItem<'q> = RowRef<'q, T>;
    type Lent<'w> = TypedStore<'w>;
    type Chunks<'s> = ExclusiveChunk<'s, T>;
    const TYPES: usize = 1;

    fn declare(types: &FrozenTypes, out: &mut Vec<DataKey>) -> Result<(), EcsError> {
        declare_one::<T>(types, out, true, false)
    }

    fn stores<'w>(source: Source<'w>, keys: &[DataKey]) -> Result<Self::Lent<'w>, EcsError> {
        first_store(source, keys)
    }

    fn store<'s, 'w>(stores: &'s Self::Lent<'w>, index: usize) -> Option<&'s TypedStore<'w>> {
        (index == 0).then_some(stores)
    }

    fn chunks<'s>(stores: &'s Self::Lent<'_>, at: ChunkAt) -> Result<Self::Chunks<'s>, EcsError> {
        ExclusiveChunk::borrow(stores, at)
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

    fn item<'r>(chunks: &'r mut Self::Chunks<'_>, row: usize, version: u64) -> Self::Item<'r> {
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

    fn read<'q>(
        stores: &'q Self::Lent<'_>,
        at: ChunkAt,
        row: usize,
    ) -> Result<Self::ReadItem<'q>, EcsError> {
        read_row(stores, at, row)
    }
}

impl<T: Component> RowAccess for Option<&T> {
    type Run<'r> = Option<&'r [T]>;
    type Item<'r> = Option<&'r T>;
    type ReadItem<'q> = Option<RowRef<'q, T>>;
    type Lent<'w> = TypedStore<'w>;
    type Chunks<'s> = Option<SharedChunk<'s, T>>;
    const TYPES: usize = 1;

    fn declare(types: &FrozenTypes, out: &mut Vec<DataKey>) -> Result<(), EcsError> {
        declare_one::<T>(types, out, false, true)
    }

    fn stores<'w>(source: Source<'w>, keys: &[DataKey]) -> Result<Self::Lent<'w>, EcsError> {
        first_store(source, keys)
    }

    fn store<'s, 'w>(stores: &'s Self::Lent<'w>, index: usize) -> Option<&'s TypedStore<'w>> {
        (index == 0).then_some(stores)
    }

    fn chunks<'s>(stores: &'s Self::Lent<'_>, at: ChunkAt) -> Result<Self::Chunks<'s>, EcsError> {
        // An archetype without the type has no column of it: `None` for the whole chunk.
        match SharedChunk::borrow(stores, at) {
            Ok(chunk) => Ok(Some(chunk)),
            Err(EcsError::NoComponent) => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn meta<'g>(chunks: &'g Self::Chunks<'_>, index: usize) -> Option<MetaView<'g>> {
        chunks
            .as_ref()
            .filter(|_| index == 0)
            .map(SharedChunk::meta)
    }

    fn run<'r>(
        chunks: &'r mut Self::Chunks<'_>,
        rows: Range<usize>,
        _whole: bool,
        _version: u64,
    ) -> Self::Run<'r> {
        chunks.as_ref().map(|chunk| chunk.rows(rows))
    }

    fn item<'r>(chunks: &'r mut Self::Chunks<'_>, row: usize, _version: u64) -> Self::Item<'r> {
        chunks
            .as_ref()
            .and_then(|chunk| chunk.chunk.rows().get(row))
    }

    fn finish(_chunks: &Self::Chunks<'_>, _version: u64, _first: usize, _changed: &mut u64) {}

    fn read<'q>(
        stores: &'q Self::Lent<'_>,
        at: ChunkAt,
        row: usize,
    ) -> Result<Self::ReadItem<'q>, EcsError> {
        match read_row(stores, at, row) {
            Ok(row) => Ok(Some(row)),
            Err(EcsError::NoComponent) => Ok(None),
            Err(error) => Err(error),
        }
    }
}

/// The tuples of accesses, up to eight: each element in turn, its types after those of the
/// elements before it.
macro_rules! row_access_tuple {
    ($(($element:ident, $at:tt)),+) => {
        impl<$($element: RowAccess),+> RowAccess for ($($element,)+) {
            type Run<'r> = ($($element::Run<'r>,)+);
            type Item<'r> = ($($element::Item<'r>,)+);
            type ReadItem<'q> = ($($element::ReadItem<'q>,)+);
            type Lent<'w> = ($($element::Lent<'w>,)+);
            type Chunks<'s> = ($($element::Chunks<'s>,)+);
            const TYPES: usize = 0 $(+ $element::TYPES)+;

            fn declare(types: &FrozenTypes, out: &mut Vec<DataKey>) -> Result<(), EcsError> {
                $($element::declare(types, out)?;)+
                Ok(())
            }

            fn stores<'w>(
                source: Source<'w>,
                keys: &[DataKey],
            ) -> Result<Self::Lent<'w>, EcsError> {
                let mut rest = keys;
                let stores = ($({
                    let (own, after) = rest
                        .split_at_checked($element::TYPES)
                        .ok_or(EcsError::UnknownType)?;
                    rest = after;
                    $element::stores(source, own)?
                },)+);
                // Every key taken, each by its own element.
                debug_assert!(rest.is_empty());
                Ok(stores)
            }

            fn store<'s, 'w>(
                stores: &'s Self::Lent<'w>,
                index: usize,
            ) -> Option<&'s TypedStore<'w>> {
                let mut first = 0_usize;
                $(
                    if index < first + $element::TYPES {
                        return $element::store(&stores.$at, index - first);
                    }
                    first += $element::TYPES;
                )+
                debug_assert_eq!(first, Self::TYPES);
                None
            }

            fn chunks<'s>(
                stores: &'s Self::Lent<'_>,
                at: ChunkAt,
            ) -> Result<Self::Chunks<'s>, EcsError> {
                Ok(($($element::chunks(&stores.$at, at)?,)+))
            }

            fn meta<'g>(chunks: &'g Self::Chunks<'_>, index: usize) -> Option<MetaView<'g>> {
                let mut first = 0_usize;
                $(
                    if index < first + $element::TYPES {
                        return $element::meta(&chunks.$at, index - first);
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
                ($($element::run(&mut chunks.$at, rows.clone(), whole, version),)+)
            }

            fn item<'r>(
                chunks: &'r mut Self::Chunks<'_>,
                row: usize,
                version: u64,
            ) -> Self::Item<'r> {
                ($($element::item(&mut chunks.$at, row, version),)+)
            }

            fn finish(chunks: &Self::Chunks<'_>, version: u64, first: usize, changed: &mut u64) {
                let mut at = first;
                $(
                    $element::finish(&chunks.$at, version, at, changed);
                    at += $element::TYPES;
                )+
                debug_assert_eq!(at - first, Self::TYPES);
            }

            fn read<'q>(
                stores: &'q Self::Lent<'_>,
                at: ChunkAt,
                row: usize,
            ) -> Result<Self::ReadItem<'q>, EcsError> {
                Ok(($($element::read(&stores.$at, at, row)?,)+))
            }
        }
    };
}

row_access_tuple!((A, 0));
row_access_tuple!((A, 0), (B, 1));
row_access_tuple!((A, 0), (B, 1), (C, 2));
row_access_tuple!((A, 0), (B, 1), (C, 2), (D, 3));
row_access_tuple!((A, 0), (B, 1), (C, 2), (D, 3), (E, 4));
row_access_tuple!((A, 0), (B, 1), (C, 2), (D, 3), (E, 4), (F, 5));
row_access_tuple!((A, 0), (B, 1), (C, 2), (D, 3), (E, 4), (F, 5), (G, 6));
row_access_tuple!(
    (A, 0),
    (B, 1),
    (C, 2),
    (D, 3),
    (E, 4),
    (F, 5),
    (G, 6),
    (H, 7)
);
