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
//! - **Cost**: per row of a run, the bound of the run and the presence of the type tested
//!   (two branches that do not change within a run), then, for `is_on`, a word of switches
//!   read (its own bound checked) and a shift, as the filter `Enabled` reads it; for
//!   `marked_since`, the mark of the row read (`row_version`: the mark of 4 bytes of a type
//!   marked by row, and the mark of the whole chunk). Per run, one read for `any_on` (the count
//!   of rows on) and for `any_marked_since` (the mark of the chunk). No allocation.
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
use crate::query::access::{ONE_TYPE, RowAccess, absent_as_none, declare_one, first, rank_bit};
use crate::query::fetch::{
    ChunkAt, DataKey, ExclusiveChunk, MetaView, SharedChunk, TypedColumn, TypedStore,
};
use crate::query::write::set_row_switch;
use crate::registry::ArchetypeId;
use crate::registry::decl::{Component, ComponentDecl, refuse_write_in_place};
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::storage::{BlockIndex, ChunkMeta, MetaShared};

/// Reads the switch of the type `T`, declared `toggle`, with each row of a walk: a run gives a
/// `SwitchRun`, a row a `SwitchRow`. Optional: an archetype without `T` matches, its rows off.
/// So an optional access does not require its type: alone in a query, it walks every entity the
/// rest of the query keeps, with or without `T`; name the type too (`With<T>`, or a type the
/// query requires) to walk only the entities that have it.
///
/// ```
/// # use t3dd_ecs::change::WorldVersion;
/// # use t3dd_ecs::query::{QueryState, Switch, With};
/// #[derive(Clone, Copy, Default, t3dd_reflect::Reflect, t3dd_ecs::Component)]
/// #[reflect(name = "demo.lamp")]
/// #[component(toggle, tracking = "rows")]
/// struct Lamp(u32);
///
/// /// The rows whose lamp is on, and those whose lamp was flipped or written after `since`.
/// fn lamps(
///     world: &mut t3dd_ecs::World,
///     state: &mut QueryState<Switch<Lamp>, With<Lamp>>,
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
/// `SwitchRowMut`. Optional: an archetype without `T` matches, its rows off, nothing set. So,
/// alone in a query, it walks every entity the rest of the query keeps, with or without `T`:
/// name the type too (`With<T>`, or a type the query requires) to walk only the entities that
/// have it.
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
    /// The same run, to read: each reading below is the one of `SwitchRun`.
    fn shared(&self) -> SwitchRun<'_> {
        SwitchRun {
            meta: self.meta.as_deref(),
            start: self.start,
            len: self.len,
        }
    }

    /// Whether the archetype of the run has the type.
    pub fn present(&self) -> bool {
        self.meta.is_some()
    }

    /// Whether a row of the chunk of the run is on, as `SwitchRun::any_on`.
    pub fn any_on(&self) -> bool {
        self.shared().any_on()
    }

    /// Whether a row of the chunk of the run is marked after `since`, as
    /// `SwitchRun::any_marked_since`.
    pub fn any_marked_since(&self, since: WorldVersion) -> bool {
        self.shared().any_marked_since(since)
    }

    /// Whether the switch of the row `at` of the run is on.
    pub fn is_on(&self, at: usize) -> bool {
        self.shared().is_on(at)
    }

    /// Whether the row `at` of the run is marked after `since`, as `SwitchRun::marked_since`.
    pub fn marked_since(&self, at: usize, since: WorldVersion) -> bool {
        self.shared().marked_since(at, since)
    }

    /// Sets the switch of the row `at` of the run; returns whether it changed. The row is
    /// marked at the version of the run only then; a row of an archetype without the type, or
    /// past the run, is left as it is.
    pub fn set(&mut self, at: usize, on: bool) -> bool {
        if at >= self.len {
            return false;
        }
        let (row, version) = (self.start + at, self.version);
        // Each set is a write of its own: a flip marks its row, at the version of the walk.
        self.meta
            .as_deref_mut()
            .is_some_and(|meta| set_row_switch(meta, row, on, version, &mut false))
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
        // Each set is a write of its own: a flip marks its row, at the version of the walk.
        self.meta
            .as_deref_mut()
            .is_some_and(|meta| set_row_switch(meta, row, on, version, &mut false))
    }
}

/// Refuses, in a constant, an access of the switch of a type declared without one.
const fn refuse_without_switch(decl: &ComponentDecl) {
    assert!(
        decl.toggle,
        "`Switch` and `SwitchMut` read the switch of a row: the type is not `toggle`; declare it `toggle`, or read it as `&T`"
    );
}

/// The switch of the row `row` of the chunk `at`, read by its handle: what the chunk holds
/// beside its rows, borrowed in shared mode with the row.
fn read_switch<'q>(
    stores: &'q [TypedStore<'_>],
    at: ChunkAt,
    row: usize,
) -> Result<SwitchRow<'q>, EcsError> {
    let meta = match absent_as_none(first(stores)?.meta(at))? {
        Some(meta) => RowMeta::Held(meta),
        None => RowMeta::Absent,
    };
    Ok(SwitchRow { meta, row })
}

impl<T: Component> RowAccess for Switch<T> {
    type Run<'r> = SwitchRun<'r>;
    type Item<'r> = SwitchRow<'r>;
    type ReadItem<'q> = SwitchRow<'q>;
    type Columns<'s> = Option<TypedColumn<'s, T>>;
    type Chunks<'s> = Option<SharedChunk<'s, T>>;
    type RowChunks<'s> = Option<SharedChunk<'s, T>>;
    const TYPES: usize = ONE_TYPE;

    fn declare(types: &FrozenTypes, out: &mut Vec<DataKey>) -> Result<(), EcsError> {
        const { refuse_without_switch(T::DECL) }
        declare_one::<T>(types, out, false, true)
    }

    fn columns<'s>(
        stores: &'s [TypedStore<'_>],
        archetype: ArchetypeId,
    ) -> Result<Self::Columns<'s>, EcsError> {
        absent_as_none(first(stores)?.column(archetype))
    }

    fn chunks<'s>(
        columns: &Self::Columns<'s>,
        block: BlockIndex,
    ) -> Result<Self::Chunks<'s>, EcsError> {
        columns
            .as_ref()
            .map(|column| SharedChunk::borrow(column, block))
            .transpose()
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
    type Columns<'s> = Option<TypedColumn<'s, T>>;
    type Chunks<'s> = Option<ExclusiveChunk<'s, T>>;
    type RowChunks<'s> = Option<ExclusiveChunk<'s, T>>;
    const TYPES: usize = ONE_TYPE;

    fn declare(types: &FrozenTypes, out: &mut Vec<DataKey>) -> Result<(), EcsError> {
        const { refuse_without_switch(T::DECL) }
        // A flip marks the row of the type: a write in place, refused for a type that changes
        // only through an application, as for `&mut T`.
        const { refuse_write_in_place(T::DECL) }
        declare_one::<T>(types, out, true, true)
    }

    fn columns<'s>(
        stores: &'s [TypedStore<'_>],
        archetype: ArchetypeId,
    ) -> Result<Self::Columns<'s>, EcsError> {
        absent_as_none(first(stores)?.column(archetype))
    }

    fn chunks<'s>(
        columns: &Self::Columns<'s>,
        block: BlockIndex,
    ) -> Result<Self::Chunks<'s>, EcsError> {
        columns
            .as_ref()
            .map(|column| ExclusiveChunk::borrow(column, block))
            .transpose()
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
