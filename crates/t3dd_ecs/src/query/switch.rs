//! The switch of a type read with the row, during a walk (docs/design/ecs.md §3.7, §3.12):
//! `Switch<T>` reads it, `SwitchMut<T>` reads it and sets it, for a type declared `toggle`.
//!
//! - **Optional**, as `Option<&T>`: an archetype without `T` matches all the same; its rows are
//!   absent, switched off, never marked, and a set writes nothing there. The access never
//!   decides which archetypes match nor how many chunks a walk has.
//! - **One borrow**: per chunk, the chunk of `T` when the archetype has it (shared for
//!   `Switch`, exclusive for `SwitchMut`), and nothing else. A test of the filter on the same
//!   type (`Enabled<T>`, `RowsChanged<T>`, `AnyRowsChanged<(…, T, …)>`) reads that chunk: no
//!   store of its own, no second borrow.
//! - **Cost**: per row, a word of switches read and a shift for `is_on`, the mark of the row
//!   (4 bytes) read for `marked_since`; per run, one read for `any_on` (the count of rows on)
//!   and for `any_marked_since` (the mark of the chunk). No allocation.
//! - **Marks**: a set flips the bit and marks the row of `T` at the version of the run only
//!   when the bit changes; the versions of the column and of the type are raised once, at the
//!   end of the chunk and of the walk, as for `&mut T`.
//! - **Accesses**: `Switch<T>` is a read of `T`, `SwitchMut<T>` a write
//!   (`QueryState::accesses`): a reader runs after every writer of `T`, among them a system
//!   that flips its switch.
//!
//! A type without a switch is refused when the code compiles, and so is `SwitchMut<T>` for a
//! type that changes only through an application (`replace_recorded`): see the examples of
//! `Switch` and `SwitchMut`.

use core::marker::PhantomData;
use core::ops::Range;

use crate::change::WorldVersion;
use crate::change::marks::WORD_ROWS;
use crate::entity::EntityHandle;
use crate::query::access::{RowAccess, rank_bit};
use crate::query::fetch::{ChunkAt, DataKey, ExclusiveChunk, MetaView, SharedChunk, TypedStore};
use crate::query::filter::key_of;
use crate::registry::decl::{Component, ComponentDecl, refuse_write_in_place};
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::storage::{ChunkMeta, MetaShared};

/// Reads the switch of the type `T`, declared `toggle`, with each row of a walk: a run gives a
/// `SwitchRun`, a row a `SwitchRow`. Optional: an archetype without `T` matches, its rows off.
///
/// ```
/// # use t3dd_ecs::change::WorldVersion;
/// # use t3dd_ecs::query::{QueryState, Switch};
/// #[derive(Clone, Copy, Default, t3dd_reflect::Reflect, t3dd_ecs::Component)]
/// #[reflect(name = "demo.lamp")]
/// #[component(toggle, tracking = "rows")]
/// struct Lamp(u32);
///
/// /// The rows whose lamp is on, and those whose lamp was flipped or written after `since`.
/// fn lamps(
///     world: &mut t3dd_ecs::World,
///     state: &mut QueryState<Switch<Lamp>>,
///     since: WorldVersion,
/// ) -> Result<(usize, usize), t3dd_ecs::EcsError> {
///     let (mut lit, mut moved) = (0, 0);
///     world.query(state, WorldVersion(0))?.for_each_run(|view| {
///         let rows = view.len();
///         let lamps = view.split();
///         // A chunk without a row on, or without a mark, costs no test per row.
///         if lamps.any_on() {
///             lit += (0..rows).filter(|&at| lamps.is_on(at)).count();
///         }
///         if lamps.any_marked_since(since) {
///             moved += (0..rows).filter(|&at| lamps.marked_since(at, since)).count();
///         }
///     })?;
///     Ok((lit, moved))
/// }
/// # let _ = lamps;
/// ```
///
/// A type without a switch is refused when the code compiles:
///
/// ```compile_fail,E0080
/// #[derive(Clone, Copy, Default, t3dd_reflect::Reflect, t3dd_ecs::Component)]
/// #[reflect(name = "demo.plain")]
/// struct Plain(u32);
///
/// if let Ok(types) = t3dd_ecs::TypeRegistry::new().freeze() {
///     let _ = t3dd_ecs::query::QueryState::<t3dd_ecs::query::Switch<Plain>>::new(&types);
/// }
/// ```
pub struct Switch<T>(PhantomData<fn() -> T>);

/// Reads and sets the switch of the type `T`, declared `toggle` and written in place (not
/// `replace_recorded`), with each row of a walk: a run gives a `SwitchRunMut`, a row a
/// `SwitchRowMut`. Optional: an archetype without `T` matches, its rows off, nothing set.
///
/// A type without a switch is refused when the code compiles:
///
/// ```compile_fail,E0080
/// #[derive(Clone, Copy, Default, t3dd_reflect::Reflect, t3dd_ecs::Component)]
/// #[reflect(name = "demo.plain")]
/// struct Plain(u32);
///
/// if let Ok(types) = t3dd_ecs::TypeRegistry::new().freeze() {
///     let _ = t3dd_ecs::query::QueryState::<t3dd_ecs::query::SwitchMut<Plain>>::new(&types);
/// }
/// ```
///
/// And so is a type that changes only through an application: a flip is a write in place.
///
/// ```compile_fail,E0080
/// #[derive(Clone, Copy, Default, t3dd_reflect::Reflect, t3dd_ecs::Component)]
/// #[reflect(name = "demo.anchor")]
/// #[component(toggle, replace_recorded)]
/// struct Anchor(u32);
///
/// if let Ok(types) = t3dd_ecs::TypeRegistry::new().freeze() {
///     let _ = t3dd_ecs::query::QueryState::<t3dd_ecs::query::SwitchMut<Anchor>>::new(&types);
/// }
/// ```
pub struct SwitchMut<T>(PhantomData<fn() -> T>);

/// The switches of a run of rows of one chunk, to read; `at` counts from the first row of the
/// run. A rank past the run reads as off and unmarked.
#[derive(Clone, Copy)]
pub struct SwitchRun<'r> {
    meta: Option<&'r ChunkMeta>,
    start: usize,
    len: usize,
}

/// The switches of a run of rows of one chunk, to read and to set; `at` counts from the first
/// row of the run. A rank past the run reads as off and unmarked, and a set there writes
/// nothing.
pub struct SwitchRunMut<'r> {
    meta: Option<&'r mut ChunkMeta>,
    start: usize,
    len: usize,
    version: u64,
}

/// The switch of one row, to read: in a walk row by row, or read by its handle.
pub struct SwitchRow<'r> {
    meta: RowMeta<'r>,
    row: usize,
}

/// The switch of one row, to read and to set, in a walk row by row or written by its handle.
pub struct SwitchRowMut<'r> {
    meta: Option<&'r mut ChunkMeta>,
    row: usize,
    version: u64,
}

/// Where a row read alone finds what its chunk holds beside its rows.
enum RowMeta<'r> {
    /// The archetype has no column of the type.
    Absent,
    /// In the chunk the walk borrowed.
    Lent(&'r ChunkMeta),
    /// In the chunk borrowed for a read by handle, held with the row.
    Held(MetaShared<'r>),
}

/// Whether the switch of the row `row` of the chunk is on: a word read, a shift.
fn row_on(meta: &ChunkMeta, row: usize) -> bool {
    (meta.switch_word(row / WORD_ROWS) >> (row % WORD_ROWS)) & 1 != 0
}

/// Whether the row `row` of the chunk is marked after `since`: one mark read.
fn row_marked(meta: &ChunkMeta, row: usize, since: WorldVersion) -> bool {
    meta.marks().row_version(row) > since.0
}

/// Sets the switch of the row `row` of the chunk, and marks the row at `version` only when
/// the bit changes; whether it did.
fn set_row(meta: &mut ChunkMeta, row: usize, on: bool, version: u64) -> bool {
    // A row of a chunk is an offset the storage holds in fewer than 32 bits: the fallback
    // never happens, and would write nothing.
    let Ok(offset) = u32::try_from(row) else {
        return false;
    };
    let changed = meta.set_switch(offset, on);
    if changed {
        meta.marks_mut().mark(row, version);
    }
    changed
}

impl SwitchRun<'_> {
    /// Whether the archetype of the run has the type.
    pub fn present(&self) -> bool {
        self.meta.is_some()
    }

    /// Whether a row of the chunk of the run is on, from the count of the chunk (one read):
    /// false, no row of the run is on.
    pub fn any_on(&self) -> bool {
        self.meta.is_some_and(|meta| meta.switched_on() != 0)
    }

    /// Whether a row of the chunk of the run is marked after `since`, from the mark of the
    /// chunk (one read): false, no row of the run is.
    pub fn any_marked_since(&self, since: WorldVersion) -> bool {
        self.meta
            .is_some_and(|meta| meta.marks().changed_since(since.0))
    }

    /// Whether the switch of the row `at` of the run is on.
    pub fn is_on(&self, at: usize) -> bool {
        at < self.len && self.meta.is_some_and(|meta| row_on(meta, self.start + at))
    }

    /// Whether the row `at` of the run is marked after `since`: its switch flipped, its value
    /// written, or the row arrived (for a marker, a flip or an arrival only). For a type
    /// marked by chunk, every row of a chunk that changed.
    pub fn marked_since(&self, at: usize, since: WorldVersion) -> bool {
        at < self.len
            && self
                .meta
                .is_some_and(|meta| row_marked(meta, self.start + at, since))
    }
}

impl SwitchRunMut<'_> {
    /// Whether the archetype of the run has the type.
    pub fn present(&self) -> bool {
        self.meta.is_some()
    }

    /// Whether a row of the chunk of the run is on, as `SwitchRun::any_on`.
    pub fn any_on(&self) -> bool {
        self.meta
            .as_deref()
            .is_some_and(|meta| meta.switched_on() != 0)
    }

    /// Whether a row of the chunk of the run is marked after `since`, as
    /// `SwitchRun::any_marked_since`.
    pub fn any_marked_since(&self, since: WorldVersion) -> bool {
        self.meta
            .as_deref()
            .is_some_and(|meta| meta.marks().changed_since(since.0))
    }

    /// Whether the switch of the row `at` of the run is on.
    pub fn is_on(&self, at: usize) -> bool {
        at < self.len
            && self
                .meta
                .as_deref()
                .is_some_and(|meta| row_on(meta, self.start + at))
    }

    /// Whether the row `at` of the run is marked after `since`, as `SwitchRun::marked_since`.
    pub fn marked_since(&self, at: usize, since: WorldVersion) -> bool {
        at < self.len
            && self
                .meta
                .as_deref()
                .is_some_and(|meta| row_marked(meta, self.start + at, since))
    }

    /// Sets the switch of the row `at` of the run; returns whether it changed. The row is
    /// marked at the version of the run only then; a row of an archetype without the type, or
    /// past the run, is left as it is.
    pub fn set(&mut self, at: usize, on: bool) -> bool {
        if at >= self.len {
            return false;
        }
        let (row, version) = (self.start + at, self.version);
        self.meta
            .as_deref_mut()
            .is_some_and(|meta| set_row(meta, row, on, version))
    }
}

impl SwitchRow<'_> {
    /// What the chunk of the row holds beside its rows, when its archetype has the type.
    fn meta(&self) -> Option<&ChunkMeta> {
        match &self.meta {
            RowMeta::Absent => None,
            RowMeta::Lent(meta) => Some(*meta),
            RowMeta::Held(meta) => Some(&**meta),
        }
    }

    /// Whether the archetype of the row has the type.
    pub fn present(&self) -> bool {
        !matches!(self.meta, RowMeta::Absent)
    }

    /// Whether the switch of the row is on.
    pub fn is_on(&self) -> bool {
        self.meta().is_some_and(|meta| row_on(meta, self.row))
    }

    /// Whether the row is marked after `since`, as `SwitchRun::marked_since`.
    pub fn marked_since(&self, since: WorldVersion) -> bool {
        self.meta()
            .is_some_and(|meta| row_marked(meta, self.row, since))
    }
}

impl SwitchRowMut<'_> {
    /// Whether the archetype of the row has the type.
    pub fn present(&self) -> bool {
        self.meta.is_some()
    }

    /// Whether the switch of the row is on.
    pub fn is_on(&self) -> bool {
        self.meta
            .as_deref()
            .is_some_and(|meta| row_on(meta, self.row))
    }

    /// Whether the row is marked after `since`, as `SwitchRun::marked_since`.
    pub fn marked_since(&self, since: WorldVersion) -> bool {
        self.meta
            .as_deref()
            .is_some_and(|meta| row_marked(meta, self.row, since))
    }

    /// Sets the switch of the row; returns whether it changed. The row is marked at the
    /// version of the walk only then; a row of an archetype without the type is left as it is.
    pub fn set(&mut self, on: bool) -> bool {
        let (row, version) = (self.row, self.version);
        self.meta
            .as_deref_mut()
            .is_some_and(|meta| set_row(meta, row, on, version))
    }
}

/// Refuses, in a constant, an access of the switch of a type declared without one.
const fn refuse_without_switch(decl: &ComponentDecl) {
    assert!(
        decl.toggle,
        "`Switch` and `SwitchMut` read the switch of a row: the type is not `toggle`; declare it `toggle`, or read it as `&T`"
    );
}

/// The key of `T`, declared optional, read or written. A switch lives in a column of the
/// archetype: the freeze refuses it on a keyed type or a link, so the type is never keyed.
fn declare_switch<T: Component>(
    types: &FrozenTypes,
    out: &mut Vec<DataKey>,
    write: bool,
) -> Result<(), EcsError> {
    out.push(DataKey {
        key: key_of::<T>(types)?,
        write,
        optional: true,
        keyed: false,
    });
    Ok(())
}

/// The store of the type of an access of a switch: its own, the first of `stores`.
fn own_store<'s, 'w>(stores: &'s [TypedStore<'w>]) -> Result<&'s TypedStore<'w>, EcsError> {
    stores.first().ok_or(EcsError::UnknownType)
}

/// What a chunk without a column of the type gives: `None`, any other error kept.
fn absent_as_none<C>(borrowed: Result<C, EcsError>) -> Result<Option<C>, EcsError> {
    match borrowed {
        Ok(chunk) => Ok(Some(chunk)),
        Err(EcsError::NoComponent) => Ok(None),
        Err(error) => Err(error),
    }
}

/// The switch of the row `row` of the chunk `at`, read by its handle: what the chunk holds
/// beside its rows, borrowed in shared mode with the row.
fn read_switch<'q>(
    stores: &'q [TypedStore<'_>],
    at: ChunkAt,
    row: usize,
) -> Result<SwitchRow<'q>, EcsError> {
    let meta = match absent_as_none(own_store(stores)?.meta(at))? {
        Some(meta) => RowMeta::Held(meta),
        None => RowMeta::Absent,
    };
    Ok(SwitchRow { meta, row })
}

impl<T: Component> RowAccess for Switch<T> {
    type Run<'r> = SwitchRun<'r>;
    type Item<'r> = SwitchRow<'r>;
    type ReadItem<'q> = SwitchRow<'q>;
    type Chunks<'s> = Option<SharedChunk<'s, T>>;
    type RowChunks<'s> = Option<SharedChunk<'s, T>>;
    // One type, its own, as a read of it names.
    const TYPES: usize = <&'static T as RowAccess>::TYPES;

    fn declare(types: &FrozenTypes, out: &mut Vec<DataKey>) -> Result<(), EcsError> {
        const { refuse_without_switch(T::DECL) }
        declare_switch::<T>(types, out, false)
    }

    fn chunks<'s>(stores: &'s [TypedStore<'_>], at: ChunkAt) -> Result<Self::Chunks<'s>, EcsError> {
        absent_as_none(SharedChunk::borrow(own_store(stores)?, at))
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
        SwitchRun {
            meta: chunks.as_ref().map(|chunk| chunk.chunk.meta()),
            start: rows.start,
            len: rows.len(),
        }
    }

    fn item<'r>(
        chunks: &'r mut Self::Chunks<'_>,
        row: usize,
        _entity: EntityHandle,
        _version: u64,
    ) -> Self::Item<'r> {
        let meta = match chunks {
            Some(chunk) => RowMeta::Lent(chunk.chunk.meta()),
            None => RowMeta::Absent,
        };
        SwitchRow { meta, row }
    }

    fn finish(_chunks: &Self::Chunks<'_>, _version: u64, _first: usize, _changed: &mut u64) {}

    // The row of a handle is the chunk of a walk. Written out, for an associated type has no
    // default in stable Rust.
    fn row_chunks<'s>(
        stores: &'s [TypedStore<'_>],
        at: ChunkAt,
        _entity: EntityHandle,
    ) -> Result<Self::RowChunks<'s>, EcsError> {
        Self::chunks(stores, at)
    }

    fn row_item<'r>(
        chunks: &'r mut Self::RowChunks<'_>,
        row: usize,
        entity: EntityHandle,
        version: u64,
    ) -> Self::Item<'r> {
        Self::item(chunks, row, entity, version)
    }

    fn row_finish(_: &Self::RowChunks<'_>, _version: u64, _first: usize, _changed: &mut u64) {}

    fn read<'q>(
        stores: &'q [TypedStore<'_>],
        at: ChunkAt,
        row: usize,
        _entity: EntityHandle,
    ) -> Result<Self::ReadItem<'q>, EcsError> {
        read_switch(stores, at, row)
    }
}

impl<T: Component> RowAccess for SwitchMut<T> {
    type Run<'r> = SwitchRunMut<'r>;
    type Item<'r> = SwitchRowMut<'r>;
    type ReadItem<'q> = SwitchRow<'q>;
    type Chunks<'s> = Option<ExclusiveChunk<'s, T>>;
    type RowChunks<'s> = Option<ExclusiveChunk<'s, T>>;
    // One type, its own, as a write of it names.
    const TYPES: usize = <&'static mut T as RowAccess>::TYPES;

    fn declare(types: &FrozenTypes, out: &mut Vec<DataKey>) -> Result<(), EcsError> {
        const { refuse_without_switch(T::DECL) }
        // A flip marks the row of the type: a write in place, refused for a type that changes
        // only through an application, as for `&mut T`.
        const { refuse_write_in_place(T::DECL) }
        declare_switch::<T>(types, out, true)
    }

    fn chunks<'s>(stores: &'s [TypedStore<'_>], at: ChunkAt) -> Result<Self::Chunks<'s>, EcsError> {
        absent_as_none(ExclusiveChunk::borrow(own_store(stores)?, at))
    }

    fn meta<'g>(chunks: &'g Self::Chunks<'_>, index: usize) -> Option<MetaView<'g>> {
        chunks
            .as_ref()
            .filter(|_| index == 0)
            .map(ExclusiveChunk::meta)
    }

    fn run<'r>(
        chunks: &'r mut Self::Chunks<'_>,
        rows: Range<usize>,
        _whole: bool,
        version: u64,
    ) -> Self::Run<'r> {
        SwitchRunMut {
            meta: chunks.as_mut().map(|chunk| chunk.parts_mut().1),
            start: rows.start,
            len: rows.len(),
            version,
        }
    }

    fn item<'r>(
        chunks: &'r mut Self::Chunks<'_>,
        row: usize,
        _entity: EntityHandle,
        version: u64,
    ) -> Self::Item<'r> {
        SwitchRowMut {
            meta: chunks.as_mut().map(|chunk| chunk.parts_mut().1),
            row,
            version,
        }
    }

    fn finish(chunks: &Self::Chunks<'_>, version: u64, first: usize, changed: &mut u64) {
        if let Some(chunk) = chunks
            && chunk.finish(version)
        {
            *changed |= rank_bit(first);
        }
    }

    // The row of a handle is the chunk of a walk. Written out, for an associated type has no
    // default in stable Rust.
    fn row_chunks<'s>(
        stores: &'s [TypedStore<'_>],
        at: ChunkAt,
        _entity: EntityHandle,
    ) -> Result<Self::RowChunks<'s>, EcsError> {
        Self::chunks(stores, at)
    }

    fn row_item<'r>(
        chunks: &'r mut Self::RowChunks<'_>,
        row: usize,
        entity: EntityHandle,
        version: u64,
    ) -> Self::Item<'r> {
        Self::item(chunks, row, entity, version)
    }

    fn row_finish(chunks: &Self::RowChunks<'_>, version: u64, first: usize, changed: &mut u64) {
        Self::finish(chunks, version, first, changed);
    }

    fn read<'q>(
        stores: &'q [TypedStore<'_>],
        at: ChunkAt,
        row: usize,
        _entity: EntityHandle,
    ) -> Result<Self::ReadItem<'q>, EcsError> {
        read_switch(stores, at, row)
    }
}
