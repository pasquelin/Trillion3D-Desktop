//! Witness T1, "columns per type, in chunks, safe Rust": the reference loop of the demand for
//! the storage of components, written as short as it goes, in safe Rust (the crate forbids
//! `unsafe`). Not the engine's code: a prototype of measure, which no crate reads.
//!
//! - One store per component type; in it, one column per archetype that holds the type.
//! - A column is made of chunks, each a `Vec<T>` allocated once at a fixed capacity (a power of
//!   two of rows, from the chunk rule): a column grows by one chunk, never by moving all its
//!   rows. Without a rule (the "no chunks" form of B1), a column is one `Vec` that grows.
//! - A row moves between two columns of the same store by `<[T]>::get_disjoint_mut`; it leaves
//!   its column by a swap with the last row: every column stays dense.
//! - Typed access goes through `dyn Any`: a store is kept as `Box<dyn ErasedStore>`, converted
//!   to `dyn Any` (trait upcasting, stable since Rust 1.86), then to its concrete type.
//! - With tracking on, a column of row versions (`u32`, an offset from the chunk's epoch), the
//!   chunk's `changed` and `bulk_changed`, the column's and the store's versions: three levels a
//!   reader skips by (store, column, chunk), then the rows.

use crate::components::{Health, Mass, PoseF64, Position, TAGS, Velocity};
use std::any::Any;
use std::collections::HashMap;

/// The key of a component type: its rank in the world's stores.
pub type Key = usize;
pub const POSITION: Key = 0;
pub const VELOCITY: Key = 1;
pub const HEALTH: Key = 2;
pub const MASS: Key = 3;
pub const POSE: Key = 4;
/// The key of `Tag0`; the tags follow. A tag has no store: it is only in the archetype.
pub const TAG_FIRST: Key = 5;
pub const KEY_COUNT: Key = TAG_FIRST + TAGS;

/// No column of a store for an archetype.
pub(crate) const NO_COLUMN: u32 = u32::MAX;
/// The shift of a column without chunks: every row below 2³² is in its single chunk.
pub(crate) const CONTIGUOUS_SHIFT: u32 = 32;
/// Past this many versions after its epoch, a chunk is rebased (the offsets are 32 bits).
const REBASE_SPAN: u64 = 1 << 31;

/// The bit of a key in an archetype's set.
pub const fn bit(key: Key) -> u128 {
    1u128 << key
}

/// The bit of the tag of rank `k`.
pub const fn tag_bit(k: usize) -> u128 {
    bit(TAG_FIRST + k)
}

/// A component type the witness stores.
pub trait Stored: Copy + PartialEq + Send + Sync + 'static {
    const KEY: Key;
}

impl Stored for Position {
    const KEY: Key = POSITION;
}
impl Stored for Velocity {
    const KEY: Key = VELOCITY;
}
impl Stored for Health {
    const KEY: Key = HEALTH;
}
impl Stored for Mass {
    const KEY: Key = MASS;
}
impl Stored for PoseF64 {
    const KEY: Key = POSE;
}

/// How many rows a chunk holds: the largest power of two whose rows fit the target size,
/// bounded in rows; without a target, one contiguous column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChunkRule {
    /// The target size of a chunk in bytes, already a power of two bounded by the page and
    /// the ceiling setting (the command computes it); `None`: no chunks.
    pub target_bytes: Option<usize>,
    pub min_rows: usize,
    pub max_rows: usize,
    /// Empty chunks a column keeps for later, so that a population going back and forth over
    /// a chunk's edge allocates nothing; `usize::MAX`: every emptied chunk is kept, without a
    /// ceiling (the corrected forms of A4 and A5: the design gives memory back at its step
    /// `trim` only; the bench has no `trim`, a group's world is dropped whole when it ends).
    pub spare_per_column: usize,
    /// Chunks side by side in one allocation, a power of two (the arrangement by segments of
    /// `crate::segmented`; 1 gives one allocation per chunk, the arrangement of this module).
    pub segment_blocks: usize,
}

impl ChunkRule {
    /// The shift of the rows per chunk of an archetype whose data takes `row_bytes` per row.
    pub fn shift(&self, row_bytes: usize) -> u32 {
        let Some(target) = self.target_bytes else {
            return CONTIGUOUS_SHIFT;
        };
        let fit = target.checked_div(row_bytes).unwrap_or(self.max_rows);
        let most = self.max_rows.max(1);
        // The least raised to a power of two first, so that the bound holds after the rounding
        // down below (100 rows at least gives chunks of 128, not 64); never above the most.
        let least = self.min_rows.max(1).next_power_of_two().min(most);
        let rows = fit.clamp(least, most);
        // The largest power of two not above `rows`.
        usize::BITS - 1 - rows.leading_zeros()
    }

    /// The rows the rule gives a chunk for a row of `row_bytes`: the settings only bound them
    /// (a power of two, the least rounded up to one, the target and the most rounded down);
    /// `None` without chunks. The tests check against it the rows the result publishes, which
    /// are read from a built world (`worlds::chunk_layout`).
    #[cfg(test)]
    pub fn rows(&self, row_bytes: usize) -> Option<usize> {
        self.target_bytes.map(|_| 1usize << self.shift(row_bytes))
    }
}

/// The handle of an entity: its index and the generation of that index.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Handle {
    pub index: u32,
    pub generation: u32,
}

/// Where an entity lives.
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub generation: u32,
    /// Its archetype, or [`DEAD`].
    pub archetype: u32,
    pub row: u32,
}

/// The archetype and the row of the live entity `h` in the table `entities`: the one reading
/// of the worlds of T1, T1b and the segmented world.
#[inline(always)]
pub fn locate(entities: &[Slot], h: Handle) -> Option<(usize, usize)> {
    let slot = entities.get(h.index as usize)?;
    (slot.generation == h.generation && slot.archetype != DEAD)
        .then_some((slot.archetype as usize, slot.row as usize))
}

/// The archetype of a free slot.
pub const DEAD: u32 = u32::MAX;

/// A chunk of a column.
pub struct Chunk<T> {
    pub rows: Vec<T>,
    /// The version of each row, an offset from `epoch`; empty when the store is not tracked.
    pub marks: Vec<u32>,
    pub epoch: u64,
    /// The last version a row of the chunk changed at.
    pub changed: u64,
    /// The last version every row of the chunk was written at once.
    pub bulk_changed: u64,
}

impl<T> Chunk<T> {
    fn new(capacity: usize, tracked: bool, version: u64) -> Chunk<T> {
        Chunk {
            rows: Vec::with_capacity(capacity),
            marks: if tracked {
                Vec::with_capacity(capacity)
            } else {
                Vec::new()
            },
            epoch: version,
            changed: 0,
            bulk_changed: 0,
        }
    }

    /// The offset of `version` from the epoch, rebasing the chunk first when it is too far.
    pub fn offset(&mut self, version: u64) -> u32 {
        if version >= self.epoch + REBASE_SPAN * 2 {
            self.rebase(version);
        }
        // Below 2³² by the rebase above; a version older than the epoch takes the epoch (seen
        // as changed later than it was: a false positive, never a lost change).
        u32::try_from(version.saturating_sub(self.epoch)).unwrap_or(u32::MAX)
    }

    /// The version of a row, from its offset.
    pub fn version_of(&self, offset: u32) -> u64 {
        self.epoch + u64::from(offset)
    }

    /// Moves the epoch to `version - 2³¹`: the offsets of the last 2³¹ versions are kept
    /// exactly, the older ones brought to zero. One pass over this chunk's rows.
    fn rebase(&mut self, version: u64) {
        let epoch = version - REBASE_SPAN;
        for m in &mut self.marks {
            let at = self.epoch + u64::from(*m);
            *m = u32::try_from(at.saturating_sub(epoch)).unwrap_or(u32::MAX);
        }
        self.epoch = epoch;
    }

    /// Records that row `r` changed at `version`.
    #[inline(always)]
    pub fn mark(&mut self, r: usize, version: u64) {
        let offset = self.offset(version);
        if let Some(m) = self.marks.get_mut(r) {
            *m = offset;
        }
        self.changed = self.changed.max(version);
    }
}

/// The column of one archetype in one store.
pub struct Column<T> {
    pub chunks: Vec<Chunk<T>>,
    /// The last version a row of the column changed at.
    pub version: u64,
    shift: u32,
    len: usize,
    spare: Vec<Chunk<T>>,
    tracked: bool,
}

impl<T: Copy> Column<T> {
    fn new(shift: u32, tracked: bool) -> Column<T> {
        Column {
            chunks: Vec::new(),
            version: 0,
            shift,
            len: 0,
            spare: Vec::new(),
            tracked,
        }
    }

    /// The rows per chunk.
    pub fn rows_per_chunk(&self) -> usize {
        1usize << self.shift
    }

    /// The chunk and the row in it of row `row` of the column.
    #[inline(always)]
    pub fn locate(&self, row: usize) -> (usize, usize) {
        (row >> self.shift, row & (self.rows_per_chunk() - 1))
    }

    /// Row `row`.
    #[inline(always)]
    pub fn get(&self, row: usize) -> Option<&T> {
        let (c, r) = self.locate(row);
        self.chunks.get(c)?.rows.get(r)
    }

    /// Opens a chunk after the last one when it is full (or when there is none): a spare one
    /// when the column keeps some, otherwise a new one at its fixed capacity.
    fn open_chunk(&mut self, version: u64) {
        let full = self
            .chunks
            .last()
            .is_none_or(|c| c.rows.len() == self.rows_per_chunk());
        if full {
            let chunk = match self.spare.pop() {
                Some(mut c) => {
                    c.epoch = version;
                    c.changed = 0;
                    c.bulk_changed = 0;
                    c
                }
                // A column without chunks starts empty and grows as a `Vec` does.
                None if self.shift == CONTIGUOUS_SHIFT => Chunk::new(0, self.tracked, version),
                None => Chunk::new(self.rows_per_chunk(), self.tracked, version),
            };
            self.chunks.push(chunk);
        }
    }

    /// Appends `values` at once, their version `version`: the last chunk filled first, then
    /// spare or new chunks, each by one copy of a slice.
    fn extend(&mut self, mut values: &[T], version: u64) -> Option<()> {
        let tracked = self.tracked;
        while !values.is_empty() {
            self.open_chunk(version);
            let rows_per_chunk = self.rows_per_chunk();
            let chunk = self.chunks.last_mut()?;
            let room = rows_per_chunk - chunk.rows.len();
            let (now, rest) = values.split_at(room.min(values.len()));
            chunk.rows.extend_from_slice(now);
            if tracked {
                let offset = chunk.offset(version);
                chunk.marks.resize(chunk.rows.len(), offset);
            }
            chunk.changed = chunk.changed.max(version);
            self.len += now.len();
            values = rest;
        }
        self.version = self.version.max(version);
        Some(())
    }

    /// The shift of its rows per chunk.
    pub(crate) fn shift(&self) -> u32 {
        self.shift
    }

    /// Appends a row whose version is `version`.
    fn push(&mut self, value: T, version: u64) {
        self.open_chunk(version);
        let tracked = self.tracked;
        if let Some(chunk) = self.chunks.last_mut() {
            chunk.rows.push(value);
            if tracked {
                let offset = chunk.offset(version);
                chunk.marks.push(offset);
            }
            chunk.changed = chunk.changed.max(version);
        }
        self.len += 1;
        self.version = self.version.max(version);
    }

    /// Room for `additional` more rows in the list of chunks, exactly (the chunks themselves
    /// are allocated at their fixed capacity; a column without chunks still grows as a `Vec`).
    fn reserve(&mut self, additional: usize) {
        let wanted = (self.len + additional).div_ceil(self.rows_per_chunk());
        self.chunks
            .reserve_exact(wanted.saturating_sub(self.chunks.len()));
    }

    /// Removes row `row`, the last row taking its place; returns its value and its version.
    fn swap_remove(&mut self, row: usize, spare_per_column: usize) -> Option<(T, u64)> {
        if row >= self.len {
            return None;
        }
        let last = self.len - 1;
        let (lc, _) = self.locate(last);
        let chunk = self.chunks.get_mut(lc)?;
        let tail = chunk.rows.pop()?;
        let tail_version = match chunk.marks.pop() {
            Some(m) => chunk.version_of(m),
            None => chunk.changed,
        };
        if chunk.rows.is_empty() {
            let mut emptied = self.chunks.pop()?;
            if self.spare.len() < spare_per_column {
                emptied.marks.clear();
                self.spare.push(emptied);
            }
        }
        self.len -= 1;
        if row == last {
            return Some((tail, tail_version));
        }
        let (c, r) = self.locate(row);
        let chunk = self.chunks.get_mut(c)?;
        let old = std::mem::replace(chunk.rows.get_mut(r)?, tail);
        let old_version = match chunk.marks.get(r) {
            Some(&m) => chunk.version_of(m),
            None => chunk.changed,
        };
        if self.tracked {
            let offset = chunk.offset(tail_version);
            if let Some(m) = chunk.marks.get_mut(r) {
                *m = offset;
            }
        }
        chunk.changed = chunk.changed.max(tail_version);
        Some((old, old_version))
    }
}

/// The store of one component type.
pub struct Store<T> {
    /// The column of each archetype, by archetype; [`NO_COLUMN`] where it has none.
    column_of: Vec<u32>,
    pub columns: Vec<Column<T>>,
    /// The last version a row of the type changed at, in the whole world.
    pub version: u64,
    pub tracked: bool,
    spare_per_column: usize,
}

impl<T: Copy> Store<T> {
    fn new(tracked: bool, spare_per_column: usize) -> Store<T> {
        Store {
            column_of: Vec::new(),
            columns: Vec::new(),
            version: 0,
            tracked,
            spare_per_column,
        }
    }

    /// The column of archetype `archetype`.
    #[inline(always)]
    pub fn column_index(&self, archetype: usize) -> Option<usize> {
        match self.column_of.get(archetype) {
            Some(&c) if c != NO_COLUMN => Some(c as usize),
            _ => None,
        }
    }

    #[inline(always)]
    pub fn get(&self, archetype: usize, row: usize) -> Option<&T> {
        self.columns.get(self.column_index(archetype)?)?.get(row)
    }

    /// Writes row `row` of `archetype` and marks it at `version`, at every level.
    pub fn write(&mut self, archetype: usize, row: usize, value: T, version: u64) -> Option<()> {
        let c = self.column_index(archetype)?;
        let column = self.columns.get_mut(c)?;
        let (ci, r) = column.locate(row);
        let chunk = column.chunks.get_mut(ci)?;
        *chunk.rows.get_mut(r)? = value;
        chunk.mark(r, version);
        column.version = column.version.max(version);
        self.version = self.version.max(version);
        Some(())
    }

    fn push(&mut self, archetype: usize, value: T, version: u64) -> Option<()> {
        let c = self.column_index(archetype)?;
        self.columns.get_mut(c)?.push(value, version);
        self.version = self.version.max(version);
        Some(())
    }

    fn extend(&mut self, archetype: usize, values: &[T], version: u64) -> Option<()> {
        let c = self.column_index(archetype)?;
        self.columns.get_mut(c)?.extend(values, version)?;
        self.version = self.version.max(version);
        Some(())
    }

    /// Its column of each archetype, by archetype ([`NO_COLUMN`] where it has none).
    pub(crate) fn column_of(&self) -> &[u32] {
        &self.column_of
    }

    /// The prepared query of this type, once per pass, outside its loop: for each of the
    /// `archetypes` first archetypes, the chunks of its column and their shift, or nothing,
    /// written into `table` (emptied first).
    pub fn prepare<'a>(&'a self, archetypes: usize, table: &mut Vec<Option<Prepared<'a, T>>>) {
        table.clear();
        table.extend((0..archetypes).map(|a| {
            let column = self.columns.get(self.column_index(a)?)?;
            Some(Prepared {
                chunks: &column.chunks,
                shift: column.shift,
            })
        }));
    }
}

/// What a prepared query keeps of one archetype: the chunks of its column and their shift.
pub struct Prepared<'a, T> {
    chunks: &'a [Chunk<T>],
    shift: u32,
}

impl<'a, T> Prepared<'a, T> {
    /// Row `row` of the column.
    #[inline(always)]
    pub fn get(&self, row: usize) -> Option<&'a T> {
        self.chunks
            .get(row >> self.shift)?
            .rows
            .get(row & ((1usize << self.shift) - 1))
    }
}

/// An emptied table of a pass given back for the next one, its allocation kept: the standard
/// library collects a `Vec` into one of the same layout in place (the table of the next pass
/// holds references of another lifetime: the same layout). A test holds the room kept.
pub fn recycled<A, B>(mut table: Vec<Option<A>>) -> Vec<Option<B>> {
    table.clear();
    table.into_iter().map(|_| None).collect()
}

/// A store with its type erased: what moves rows does not need to know it.
pub trait ErasedStore: Any + Send + Sync {
    fn add_column(&mut self, archetype: usize, shift: u32);
    /// Room for `additional` more rows in the column of `archetype`.
    fn reserve_rows(&mut self, archetype: usize, additional: usize) -> Option<()>;
    /// Moves row `row` of `from` to the end of `to`, the last row of `from` taking its place.
    fn move_row(&mut self, from: usize, row: usize, to: usize) -> Option<()>;
    /// Drops row `row` of `archetype`, the last row taking its place.
    fn drop_row(&mut self, archetype: usize, row: usize) -> Option<()>;
    /// Drops the rows of `archetype` named in `rows` (pairs of an archetype, `archetype` in
    /// each, and a row, the rows in decreasing order), each by a swap with the last row: none
    /// of them is ever moved.
    fn drop_rows(&mut self, archetype: usize, rows: &[(u32, u32)]) -> Option<()>;
    /// The rows of the column of `archetype` counted in its chunks, and the count the column
    /// keeps; `None` where it has no column (a check, outside the timing).
    fn column_rows(&self, archetype: usize) -> Option<(usize, usize)>;
    /// The same store with each chunk behind a cell checked at run time (witness T1-B).
    fn into_cells(self: Box<Self>) -> Box<dyn Any + Send + Sync>;
}

impl<T: Stored> ErasedStore for Store<T> {
    fn add_column(&mut self, archetype: usize, shift: u32) {
        if self.column_of.len() <= archetype {
            self.column_of.resize(archetype + 1, NO_COLUMN);
        }
        // Fewer than 2³² columns: one per archetype.
        self.column_of[archetype] = u32::try_from(self.columns.len()).unwrap_or(NO_COLUMN);
        self.columns.push(Column::new(shift, self.tracked));
    }

    fn reserve_rows(&mut self, archetype: usize, additional: usize) -> Option<()> {
        let c = self.column_index(archetype)?;
        self.columns.get_mut(c)?.reserve(additional);
        Some(())
    }

    fn move_row(&mut self, from: usize, row: usize, to: usize) -> Option<()> {
        let (a, b) = (self.column_index(from)?, self.column_index(to)?);
        let [source, target] = self.columns.get_disjoint_mut([a, b]).ok()?;
        let (value, version) = source.swap_remove(row, self.spare_per_column)?;
        target.push(value, version);
        Some(())
    }

    fn drop_row(&mut self, archetype: usize, row: usize) -> Option<()> {
        let c = self.column_index(archetype)?;
        let spare = self.spare_per_column;
        self.columns.get_mut(c)?.swap_remove(row, spare).map(|_| ())
    }

    fn drop_rows(&mut self, archetype: usize, rows: &[(u32, u32)]) -> Option<()> {
        let c = self.column_index(archetype)?;
        let spare = self.spare_per_column;
        let column = self.columns.get_mut(c)?;
        for &(a, row) in rows {
            debug_assert!(
                a as usize == archetype,
                "a row of archetype {a} given for {archetype}"
            );
            column.swap_remove(row as usize, spare)?;
        }
        Some(())
    }

    fn column_rows(&self, archetype: usize) -> Option<(usize, usize)> {
        let column = self.columns.get(self.column_index(archetype)?)?;
        let counted = column.chunks.iter().map(|c| c.rows.len()).sum();
        Some((counted, column.len))
    }

    fn into_cells(self: Box<Self>) -> Box<dyn Any + Send + Sync> {
        Box::new(crate::t1b::CellStore::from_store(*self))
    }
}

impl<T> Store<T> {
    /// Its column indices by archetype, its columns and its version, for T1-B.
    pub(crate) fn into_parts(self) -> (Vec<u32>, Vec<Column<T>>, u64) {
        (self.column_of, self.columns, self.version)
    }
}

impl<T> Column<T> {
    pub(crate) fn into_parts(self) -> (Vec<Chunk<T>>, u64, u32) {
        (self.chunks, self.version, self.shift)
    }
}

/// An archetype: the exact set of an entity's types.
pub struct Archetype {
    pub bits: u128,
    /// Its types that have a store, in key order.
    pub data_keys: Vec<Key>,
    pub entities: Vec<Handle>,
    /// Known moves to another archetype: (key, added or removed, target).
    edges: Vec<(Key, bool, usize)>,
}

impl Archetype {
    pub fn len(&self) -> usize {
        self.entities.len()
    }
}

/// A set of components that make an entity.
pub trait Bundle {
    const BITS: u128;
    fn push_into(
        self,
        stores: &mut [Option<Box<dyn ErasedStore>>],
        archetype: usize,
        version: u64,
    ) -> Option<()>;
}

macro_rules! bundle {
    ($($t:ident $v:ident),*) => {
        impl<$($t: Stored),*> Bundle for ($($t,)*) {
            const BITS: u128 = 0 $(| bit($t::KEY))*;
            fn push_into(self, stores: &mut [Option<Box<dyn ErasedStore>>], archetype: usize, version: u64) -> Option<()> {
                let ($($v,)*) = self;
                $(store_mut::<$t>(stores)?.push(archetype, $v, version)?;)*
                Some(())
            }
        }
    };
}

bundle!(A a);
bundle!(A a, B b);
bundle!(A a, B b, C c);

/// The columns of a batch of entities to create: one slice per component type, all of one
/// length.
pub trait Columns {
    const BITS: u128;
    /// The rows of the batch; `None` when its slices are not all of one length.
    fn rows(&self) -> Option<usize>;
    /// Each store pushes its rows at once.
    fn push_into(
        &self,
        stores: &mut [Option<Box<dyn ErasedStore>>],
        archetype: usize,
        version: u64,
    ) -> Option<()>;
}

impl<A: Stored, B: Stored, C: Stored> Columns for (&[A], &[B], &[C]) {
    const BITS: u128 = bit(A::KEY) | bit(B::KEY) | bit(C::KEY);

    fn rows(&self) -> Option<usize> {
        let n = self.0.len();
        (self.1.len() == n && self.2.len() == n).then_some(n)
    }

    fn push_into(
        &self,
        stores: &mut [Option<Box<dyn ErasedStore>>],
        archetype: usize,
        version: u64,
    ) -> Option<()> {
        store_mut::<A>(stores)?.extend(archetype, self.0, version)?;
        store_mut::<B>(stores)?.extend(archetype, self.1, version)?;
        store_mut::<C>(stores)?.extend(archetype, self.2, version)
    }
}

/// The store of `T`, typed.
pub fn store_ref<T: Stored>(stores: &[Option<Box<dyn ErasedStore>>]) -> Option<&Store<T>> {
    let erased: &dyn ErasedStore = stores.get(T::KEY)?.as_deref()?;
    let any: &dyn Any = erased;
    any.downcast_ref()
}

/// The store of `T`, typed, writable.
pub fn store_mut<T: Stored>(stores: &mut [Option<Box<dyn ErasedStore>>]) -> Option<&mut Store<T>> {
    let erased: &mut dyn ErasedStore = stores.get_mut(T::KEY)?.as_deref_mut()?;
    let any: &mut dyn Any = erased;
    any.downcast_mut()
}

/// The world of the witness.
pub struct World {
    pub entities: Vec<Slot>,
    free: Vec<u32>,
    pub archetypes: Vec<Archetype>,
    by_bits: HashMap<u128, usize>,
    pub stores: Vec<Option<Box<dyn ErasedStore>>>,
    sizes: [usize; KEY_COUNT],
    pub rule: ChunkRule,
    /// The version of the last node that ran; the next node takes the next one.
    pub version: u64,
    /// The plan of a grouped destruction, kept from one to the next (no allocation once it
    /// has grown): an archetype and a row per entity.
    plan: Vec<(u32, u32)>,
}

impl World {
    pub fn new(rule: ChunkRule) -> World {
        World {
            entities: Vec::new(),
            free: Vec::new(),
            archetypes: Vec::new(),
            by_bits: HashMap::new(),
            stores: (0..KEY_COUNT).map(|_| None).collect(),
            sizes: [0; KEY_COUNT],
            rule,
            version: 1,
            plan: Vec::new(),
        }
    }

    /// Declares the type `T`, tracked by row or not. Before any archetype holds it.
    pub fn register<T: Stored>(&mut self, tracked: bool) {
        self.sizes[T::KEY] = size_of::<T>();
        self.stores[T::KEY] = Some(Box::new(Store::<T>::new(
            tracked,
            self.rule.spare_per_column,
        )));
    }

    /// Starts a node: the version its writes carry.
    pub fn next_version(&mut self) -> u64 {
        self.version += 1;
        self.version
    }

    pub fn store<T: Stored>(&self) -> Option<&Store<T>> {
        store_ref::<T>(&self.stores)
    }

    pub fn store_mut<T: Stored>(&mut self) -> Option<&mut Store<T>> {
        store_mut::<T>(&mut self.stores)
    }

    /// The store of `A`, writable, and the store of `B`, read: two different types.
    pub fn pair_mut<A: Stored, B: Stored>(&mut self) -> Option<(&mut Store<A>, &Store<B>)> {
        let [a, b] = self.stores.get_disjoint_mut([A::KEY, B::KEY]).ok()?;
        let a: &mut dyn Any = a.as_deref_mut()?;
        let b: &dyn Any = b.as_deref()?;
        Some((a.downcast_mut()?, b.downcast_ref()?))
    }

    /// The archetypes that hold every type of `bits`, in their order of creation.
    pub fn matching(&self, bits: u128) -> Vec<usize> {
        (0..self.archetypes.len())
            .filter(|&a| self.archetypes[a].bits & bits == bits)
            .collect()
    }

    /// The one archetype that holds every type of `bits`; refused when there are none or
    /// several (a load written for one archetype would leave the others out).
    pub fn single_archetype(&self, bits: u128) -> Result<usize, String> {
        match self.matching(bits)[..] {
            [a] => Ok(a),
            ref other => Err(format!(
                "{} archetypes hold the types of the load, one expected",
                other.len()
            )),
        }
    }

    /// The bytes of a row of the types `keys`: one column each.
    fn bytes_of_row(&self, keys: &[Key]) -> usize {
        keys.iter().map(|&k| self.sizes[k]).sum()
    }

    /// The bytes of a row of `archetype`, on which its chunks were sized.
    pub fn row_bytes(&self, archetype: usize) -> Option<usize> {
        Some(self.bytes_of_row(&self.archetypes.get(archetype)?.data_keys))
    }

    fn archetype_of(&mut self, bits: u128) -> usize {
        if let Some(&a) = self.by_bits.get(&bits) {
            return a;
        }
        let id = self.archetypes.len();
        let data_keys: Vec<Key> = (0..KEY_COUNT)
            .filter(|&k| bits & bit(k) != 0 && self.stores[k].is_some())
            .collect();
        let shift = self.rule.shift(self.bytes_of_row(&data_keys));
        for &k in &data_keys {
            if let Some(store) = self.stores[k].as_mut() {
                store.add_column(id, shift);
            }
        }
        self.archetypes.push(Archetype {
            bits,
            data_keys,
            entities: Vec::new(),
            edges: Vec::new(),
        });
        self.by_bits.insert(bits, id);
        id
    }

    /// Room for `additional` more entities of the components of `B` and the tags of `tags`,
    /// reserved once, exactly: the entity table, the archetype's list of entities and each of
    /// its columns' lists of chunks (what a fill of known size would otherwise grow by
    /// doubling).
    pub fn reserve<B: Bundle>(&mut self, tags: u128, additional: usize) -> Option<()> {
        let archetype = self.archetype_of(B::BITS | tags);
        self.entities.reserve_exact(additional);
        let a = self.archetypes.get_mut(archetype)?;
        a.entities.reserve_exact(additional);
        for &k in &a.data_keys {
            self.stores
                .get_mut(k)?
                .as_mut()?
                .reserve_rows(archetype, additional)?;
        }
        Some(())
    }

    /// Creates an entity of the components of `bundle` and the tags of `tags`.
    pub fn spawn<B: Bundle>(&mut self, bundle: B, tags: u128) -> Option<Handle> {
        let archetype = self.archetype_of(B::BITS | tags);
        let version = self.version;
        bundle.push_into(&mut self.stores, archetype, version)?;
        let row = u32::try_from(self.archetypes[archetype].len()).ok()?;
        let at = u32::try_from(archetype).ok()?;
        let handle = match self.free.pop() {
            Some(index) => {
                let slot = self.entities.get_mut(index as usize)?;
                slot.archetype = at;
                slot.row = row;
                Handle {
                    index,
                    generation: slot.generation,
                }
            }
            None => {
                let index = u32::try_from(self.entities.len()).ok()?;
                self.entities.push(Slot {
                    generation: 0,
                    archetype: at,
                    row,
                });
                Handle {
                    index,
                    generation: 0,
                }
            }
        };
        self.archetypes[archetype].entities.push(handle);
        Some(handle)
    }

    /// Creates a batch of entities of `columns` and the tags of `tags`: their handles taken in
    /// order in one pass over the entity table (freed slots first) and appended to `out`, then
    /// each store pushes its rows at once (the last chunk filled, then spare or new chunks).
    pub fn create_batch<C: Columns>(
        &mut self,
        columns: C,
        tags: u128,
        out: &mut Vec<Handle>,
    ) -> Option<()> {
        let rows = columns.rows()?;
        let archetype = self.archetype_of(C::BITS | tags);
        let version = self.version;
        let first_row = self.archetypes.get(archetype)?.len();
        let at = u32::try_from(archetype).ok()?;
        let start = out.len();
        for k in 0..rows {
            let row = u32::try_from(first_row + k).ok()?;
            let handle = match self.free.pop() {
                Some(index) => {
                    let slot = self.entities.get_mut(index as usize)?;
                    slot.archetype = at;
                    slot.row = row;
                    Handle {
                        index,
                        generation: slot.generation,
                    }
                }
                None => {
                    let index = u32::try_from(self.entities.len()).ok()?;
                    self.entities.push(Slot {
                        generation: 0,
                        archetype: at,
                        row,
                    });
                    Handle {
                        index,
                        generation: 0,
                    }
                }
            };
            out.push(handle);
        }
        self.archetypes
            .get_mut(archetype)?
            .entities
            .extend_from_slice(out.get(start..)?);
        columns.push_into(&mut self.stores, archetype, version)
    }

    /// Destroys the entities of `handles`, grouped by store: the plan (in sequence) places
    /// each one and sorts their rows, by archetype, from the last row to the first; then each
    /// store drops its rows in that order, then the entity column does: the row a swap moves is
    /// always the last one, never one still to drop. A handle that is not live, or given twice,
    /// is refused before anything changes.
    pub fn destroy_batch(&mut self, handles: &[Handle]) -> Option<()> {
        let mut plan = std::mem::take(&mut self.plan);
        let done = self.destroy_planned(handles, &mut plan);
        self.plan = plan;
        done
    }

    fn destroy_planned(&mut self, handles: &[Handle], plan: &mut Vec<(u32, u32)>) -> Option<()> {
        plan.clear();
        for &h in handles {
            let (a, row) = self.locate(h)?;
            plan.push((u32::try_from(a).ok()?, u32::try_from(row).ok()?));
        }
        plan.sort_unstable_by(|x, y| x.0.cmp(&y.0).then(y.1.cmp(&x.1)));
        if plan.windows(2).any(|w| w[0] == w[1]) {
            return None;
        }
        for &h in handles {
            let slot = self.entities.get_mut(h.index as usize)?;
            slot.archetype = DEAD;
            slot.generation = slot.generation.wrapping_add(1);
            self.free.push(h.index);
        }
        for run in plan.chunk_by(|x, y| x.0 == y.0) {
            let a = run.first()?.0 as usize;
            for &k in &self.archetypes.get(a)?.data_keys {
                self.stores.get_mut(k)?.as_mut()?.drop_rows(a, run)?;
            }
            for &(_, row) in run {
                self.leave(a, row as usize)?;
            }
        }
        Some(())
    }

    /// The archetype and the row of a live entity.
    #[inline(always)]
    pub fn locate(&self, h: Handle) -> Option<(usize, usize)> {
        locate(&self.entities, h)
    }

    /// Removes row `row` of `archetype` from the entity column, fixing the slot of the entity
    /// that takes its place; returns the removed handle.
    fn leave(&mut self, archetype: usize, row: usize) -> Option<Handle> {
        let entities = &mut self.archetypes.get_mut(archetype)?.entities;
        if row >= entities.len() {
            return None;
        }
        let gone = entities.swap_remove(row);
        if let Some(&moved) = entities.get(row) {
            self.entities.get_mut(moved.index as usize)?.row = u32::try_from(row).ok()?;
        }
        Some(gone)
    }

    /// Moves an entity's rows from `from` to `to`; the types `to` lacks are dropped. The
    /// types `to` has and `from` lacks must be pushed by the caller, before or after.
    fn move_entity(&mut self, h: Handle, from: usize, row: usize, to: usize) -> Option<()> {
        let to_bits = self.archetypes.get(to)?.bits;
        let archetypes = &self.archetypes;
        let stores = &mut self.stores;
        for &k in &archetypes.get(from)?.data_keys {
            let store = stores.get_mut(k)?.as_mut()?;
            if to_bits & bit(k) != 0 {
                store.move_row(from, row, to)?;
            } else {
                store.drop_row(from, row)?;
            }
        }
        self.leave(from, row)?;
        let new_row = u32::try_from(self.archetypes.get(to)?.len()).ok()?;
        self.archetypes.get_mut(to)?.entities.push(h);
        let slot = self.entities.get_mut(h.index as usize)?;
        slot.archetype = u32::try_from(to).ok()?;
        slot.row = new_row;
        Some(())
    }

    /// The archetype reached from `from` by adding (or removing) `key`, by its edge.
    fn edge(&mut self, from: usize, key: Key, add: bool) -> usize {
        if let Some(&(_, _, to)) = self.archetypes[from]
            .edges
            .iter()
            .find(|(k, a, _)| *k == key && *a == add)
        {
            return to;
        }
        let bits = self.archetypes[from].bits;
        let to = self.archetype_of(if add {
            bits | bit(key)
        } else {
            bits & !bit(key)
        });
        self.archetypes[from].edges.push((key, add, to));
        to
    }

    /// Adds `value` to an entity that lacks its type.
    pub fn insert<T: Stored>(&mut self, h: Handle, value: T) -> Option<()> {
        let (from, row) = self.locate(h)?;
        if self.archetypes[from].bits & bit(T::KEY) != 0 {
            return None;
        }
        let to = self.edge(from, T::KEY, true);
        let version = self.version;
        self.move_entity(h, from, row, to)?;
        self.store_mut::<T>()?.push(to, value, version)
    }

    /// Removes the component `T` of an entity.
    pub fn remove<T: Stored>(&mut self, h: Handle) -> Option<()> {
        let (from, row) = self.locate(h)?;
        if self.archetypes[from].bits & bit(T::KEY) == 0 {
            return None;
        }
        let to = self.edge(from, T::KEY, false);
        self.move_entity(h, from, row, to)
    }

    /// Destroys an entity.
    pub fn despawn(&mut self, h: Handle) -> Option<()> {
        let (archetype, row) = self.locate(h)?;
        let stores = &mut self.stores;
        for &k in &self.archetypes.get(archetype)?.data_keys {
            stores.get_mut(k)?.as_mut()?.drop_row(archetype, row)?;
        }
        self.leave(archetype, row)?;
        let slot = self.entities.get_mut(h.index as usize)?;
        slot.archetype = DEAD;
        slot.generation = slot.generation.wrapping_add(1);
        self.free.push(h.index);
        Some(())
    }

    /// The number of live entities.
    pub fn len(&self) -> usize {
        self.archetypes.iter().map(Archetype::len).sum()
    }

    /// What is wrong with the layout of the world, if anything (a check, outside the timing):
    /// each entity of an archetype sits at its row in the entity table, and each column of each
    /// store holds as many rows as its archetype has entities, counted in its chunks and kept.
    pub fn layout_error(&self) -> Option<String> {
        for (a, archetype) in self.archetypes.iter().enumerate() {
            if let Some((row, h)) = archetype
                .entities
                .iter()
                .enumerate()
                .find(|&(row, &h)| self.locate(h) != Some((a, row)))
            {
                return Some(format!(
                    "archetype {a}, row {row}: {h:?} is located at {:?}",
                    self.locate(*h)
                ));
            }
            for &k in &archetype.data_keys {
                let rows = self
                    .stores
                    .get(k)
                    .and_then(Option::as_ref)
                    .and_then(|store| store.column_rows(a));
                if rows != Some((archetype.len(), archetype.len())) {
                    return Some(format!(
                        "archetype {a}, {} entities: the column of key {k} holds {rows:?} rows (counted, kept)",
                        archetype.len()
                    ));
                }
            }
        }
        None
    }
}

/// The structural changes the witness defers: recorded during a pass, applied at once.
pub enum Deferred {
    AddMass(Handle, Mass),
    RemoveMass(Handle),
}

/// The deferred queue of the witness: a `Vec` kept from one pass to the next (no allocation
/// once it has grown), applied in order.
#[derive(Default)]
pub struct DeferredQueue(pub Vec<Deferred>);

impl DeferredQueue {
    /// Applies every record in order; the number that failed.
    pub fn apply(&mut self, world: &mut World) -> usize {
        let mut failed = 0;
        for record in self.0.drain(..) {
            let done = match record {
                Deferred::AddMass(h, m) => world.insert(h, m),
                Deferred::RemoveMass(h) => world.remove::<Mass>(h),
            };
            failed += usize::from(done.is_none());
        }
        failed
    }
}

// ---------------------------------------------------------------------------------------------
// The loops over chunks. Each is a function of its own, never inlined into its caller, so that
// its machine code can be read by name (README.md, « Code généré »); one call per chunk.

/// `p += v * dt` over a chunk, nothing marked.
#[inline(never)]
pub fn integrate_chunk(p: &mut [Position], v: &[Velocity], dt: f32) {
    for (p, v) in p.iter_mut().zip(v) {
        *p = p.integrated(v, dt);
    }
}

/// Whether two positions differ, every field compared without a branch (`|`, not `||`): the
/// comparison of a derived `PartialEq` stops at the first field that differs, a branch per row
/// that keeps the loop from being vectorised.
#[inline(always)]
pub fn position_differs(a: &Position, b: &Position) -> bool {
    (a.x != b.x) | (a.y != b.y) | (a.z != b.z)
}

/// The same for a pose, on the bits of each field: a field copied unchanged has the same bits,
/// which the compiler sees (a comparison of floats would not let it drop the comparison of a
/// rotation with itself: `x != x` holds for a NaN).
#[inline(always)]
pub fn pose_differs(a: &PoseF64, b: &PoseF64) -> bool {
    (a.position[0].to_bits() != b.position[0].to_bits())
        | (a.position[1].to_bits() != b.position[1].to_bits())
        | (a.position[2].to_bits() != b.position[2].to_bits())
        | (a.rotation[0].to_bits() != b.rotation[0].to_bits())
        | (a.rotation[1].to_bits() != b.rotation[1].to_bits())
        | (a.rotation[2].to_bits() != b.rotation[2].to_bits())
        | (a.rotation[3].to_bits() != b.rotation[3].to_bits())
}

/// `p += v * dt` over a chunk, each row marked at `offset` when its value changed, by a
/// selection without a branch; whether any changed.
#[inline(never)]
pub fn integrate_chunk_tracked(
    p: &mut [Position],
    marks: &mut [u32],
    v: &[Velocity],
    dt: f32,
    offset: u32,
) -> bool {
    let mut any = false;
    for ((p, m), v) in p.iter_mut().zip(marks.iter_mut()).zip(v) {
        let new = p.integrated(v, dt);
        let changed = position_differs(&new, p);
        *p = new;
        *m = if changed { offset } else { *m };
        any |= changed;
    }
    any
}

/// The same loop, row by row: a row is written and marked only when its value changes (the
/// access of a row that marks it when it is really written).
#[inline(never)]
pub fn integrate_chunk_rows(
    p: &mut [Position],
    marks: &mut [u32],
    v: &[Velocity],
    dt: f32,
    offset: u32,
) -> bool {
    let mut any = false;
    for ((p, m), v) in p.iter_mut().zip(marks.iter_mut()).zip(v) {
        let new = p.integrated(v, dt);
        if new != *p {
            *p = new;
            *m = offset;
            any = true;
        }
    }
    any
}

/// The tracked loop over a pose in double precision with a rotation (B2, second form): the
/// position moves by the velocity, widened; the rotation is written back as read.
#[inline(never)]
pub fn integrate_pose_chunk_tracked(
    p: &mut [PoseF64],
    marks: &mut [u32],
    v: &[Velocity],
    dt: f64,
    offset: u32,
) -> bool {
    let mut any = false;
    for ((p, m), v) in p.iter_mut().zip(marks.iter_mut()).zip(v) {
        let new = pose_integrated(p, v, dt);
        let changed = pose_differs(&new, p);
        *p = new;
        *m = if changed { offset } else { *m };
        any |= changed;
    }
    any
}

/// The pose loop with nothing marked (the witness of the second form).
#[inline(never)]
pub fn integrate_pose_chunk(p: &mut [PoseF64], v: &[Velocity], dt: f64) {
    for (p, v) in p.iter_mut().zip(v) {
        *p = pose_integrated(p, v, dt);
    }
}

#[inline(always)]
pub fn pose_integrated(p: &PoseF64, v: &Velocity, dt: f64) -> PoseF64 {
    PoseF64 {
        position: [
            p.position[0] + f64::from(v.x) * dt,
            p.position[1] + f64::from(v.y) * dt,
            p.position[2] + f64::from(v.z) * dt,
        ],
        rotation: p.rotation,
    }
}

/// Integrates the rows of the archetypes `archetypes`, chunk by chunk, each chunk marked at
/// once (the raw slice); the version of the node is taken here.
pub fn integrate_raw(world: &mut World, archetypes: &[usize], dt: f32) -> Option<()> {
    let version = world.next_version();
    let (ps, vs) = world.pair_mut::<Position, Velocity>()?;
    for &a in archetypes {
        let (cp, cv) = (ps.column_index(a)?, vs.column_index(a)?);
        let (colp, colv) = (ps.columns.get_mut(cp)?, vs.columns.get(cv)?);
        for (chp, chv) in colp.chunks.iter_mut().zip(&colv.chunks) {
            integrate_chunk(&mut chp.rows, &chv.rows, dt);
            chp.bulk_changed = version;
            chp.changed = version;
        }
        colp.version = version;
    }
    ps.version = version;
    Some(())
}

/// Which loop a tracked integration runs over each chunk.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tracking {
    /// The whole slice, a selection without a branch per row.
    Slice,
    /// Row by row, a row marked only when written.
    Rows,
}

/// Integrates with each row marked when its value changes; the versions of the chunk, the
/// column and the store move only when a row changed.
pub fn integrate_tracked(
    world: &mut World,
    archetypes: &[usize],
    dt: f32,
    how: Tracking,
) -> Option<()> {
    let version = world.next_version();
    let (ps, vs) = world.pair_mut::<Position, Velocity>()?;
    let mut any_store = false;
    for &a in archetypes {
        let (cp, cv) = (ps.column_index(a)?, vs.column_index(a)?);
        let (colp, colv) = (ps.columns.get_mut(cp)?, vs.columns.get(cv)?);
        let mut any_column = false;
        for (chp, chv) in colp.chunks.iter_mut().zip(&colv.chunks) {
            let offset = chp.offset(version);
            let any = match how {
                Tracking::Slice => {
                    integrate_chunk_tracked(&mut chp.rows, &mut chp.marks, &chv.rows, dt, offset)
                }
                Tracking::Rows => {
                    integrate_chunk_rows(&mut chp.rows, &mut chp.marks, &chv.rows, dt, offset)
                }
            };
            if any {
                chp.changed = version;
            }
            any_column |= any;
        }
        if any_column {
            colp.version = version;
        }
        any_store |= any_column;
    }
    if any_store {
        ps.version = version;
    }
    Some(())
}

/// Integrates with nothing marked and no version moved: the witness without marks.
pub fn integrate_unmarked(world: &mut World, archetypes: &[usize], dt: f32) -> Option<()> {
    let (ps, vs) = world.pair_mut::<Position, Velocity>()?;
    for &a in archetypes {
        let (cp, cv) = (ps.column_index(a)?, vs.column_index(a)?);
        let (colp, colv) = (ps.columns.get_mut(cp)?, vs.columns.get(cv)?);
        for (chp, chv) in colp.chunks.iter_mut().zip(&colv.chunks) {
            integrate_chunk(&mut chp.rows, &chv.rows, dt);
        }
    }
    Some(())
}

/// The downstream reader: the rows of `T` changed since `since`, copied into `out`. It skips
/// the store, then each column, then each chunk that did not change, then reads the marks of
/// the rows. An untracked store tells nothing: every row is copied. Returns the rows copied.
pub fn read_changed<T: Copy>(store: &Store<T>, since: u64, out: &mut Vec<T>) -> usize {
    let before = out.len();
    if !store.tracked {
        for column in &store.columns {
            for chunk in &column.chunks {
                out.extend_from_slice(&chunk.rows);
            }
        }
        return out.len() - before;
    }
    if store.version <= since {
        return 0;
    }
    for column in &store.columns {
        if column.version <= since {
            continue;
        }
        for chunk in &column.chunks {
            if chunk.changed <= since && chunk.bulk_changed <= since {
                continue;
            }
            if chunk.bulk_changed > since || since < chunk.epoch {
                out.extend_from_slice(&chunk.rows);
                continue;
            }
            copy_marked(&chunk.rows, &chunk.marks, since - chunk.epoch, out);
        }
    }
    out.len() - before
}

/// Copies the rows whose mark is past `after` (an offset from the chunk's epoch).
#[inline(never)]
fn copy_marked<T: Copy>(rows: &[T], marks: &[u32], after: u64, out: &mut Vec<T>) {
    // An offset past `u32::MAX` is never reached by a mark: nothing is copied.
    let Ok(after) = u32::try_from(after) else {
        return;
    };
    for (row, &m) in rows.iter().zip(marks) {
        if m > after {
            out.push(*row);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(target: Option<usize>) -> ChunkRule {
        ChunkRule {
            target_bytes: target,
            min_rows: 4,
            max_rows: 1 << 14,
            spare_per_column: 1,
            segment_blocks: 4,
        }
    }

    fn world(target: Option<usize>) -> World {
        world_of(rule(target))
    }

    fn world_of(rule: ChunkRule) -> World {
        let mut w = World::new(rule);
        w.register::<Position>(true);
        w.register::<Velocity>(false);
        w.register::<Health>(true);
        w.register::<Mass>(true);
        w
    }

    fn p(x: f32) -> Position {
        Position { x, y: x, z: x }
    }

    #[test]
    fn the_rule_gives_a_power_of_two_within_bounds() {
        assert_eq!(1 << rule(Some(64)).shift(24), 4); // 2 rows fit, raised to the minimum
        assert_eq!(1 << rule(Some(1024)).shift(24), 32); // 42 fit
        assert_eq!(1 << rule(Some(1 << 30)).shift(4), 1 << 14);
        assert_eq!(rule(None).shift(24), CONTIGUOUS_SHIFT);
        let at_least_100 = ChunkRule {
            min_rows: 100,
            ..rule(Some(64))
        };
        assert_eq!(1 << at_least_100.shift(24), 128);
        assert_eq!(at_least_100.rows(24), Some(128));
        // At most 100 rows: brought down to 64.
        let at_most_100 = ChunkRule {
            max_rows: 100,
            ..rule(Some(1 << 30))
        };
        assert_eq!(at_most_100.rows(4), Some(64));
        assert_eq!(rule(None).rows(24), None);
    }

    #[test]
    fn rows_move_and_stay_dense_across_chunks() {
        let mut w = world(Some(64));
        let hs: Vec<Handle> = (0..11)
            .filter_map(|i| w.spawn((p(i as f32), Velocity::default(), Health(i as f32)), 0))
            .collect();
        assert_eq!(hs.len(), 11);
        for &h in &hs[..5] {
            assert!(w.insert(h, Mass(1.0)).is_some());
        }
        assert!(w.insert(hs[0], Mass(2.0)).is_none());
        for &h in &hs[..5] {
            assert!(w.remove::<Mass>(h).is_some());
        }
        assert!(w.despawn(hs[3]).is_some());
        assert!(w.despawn(hs[3]).is_none());
        assert_eq!(w.len(), 10);
        for (i, &h) in hs.iter().enumerate() {
            if i == 3 {
                assert!(w.locate(h).is_none());
                continue;
            }
            let (a, row) = w.locate(h).unwrap_or((usize::MAX, 0));
            let health = w.store::<Health>().and_then(|s| s.get(a, row)).copied();
            assert_eq!(health, Some(Health(i as f32)), "entity {i}");
            let pos = w.store::<Position>().and_then(|s| s.get(a, row)).copied();
            assert_eq!(pos, Some(p(i as f32)));
        }
        let again = w.spawn((p(99.0), Velocity::default(), Health(99.0)), 0);
        assert_eq!(again.map(|h| h.index), Some(hs[3].index));
        assert_ne!(again, Some(hs[3]));
    }

    #[test]
    fn a_reader_sees_only_what_changed() {
        let mut w = world(Some(64));
        let hs: Vec<Handle> = (0..40)
            .filter_map(|i| w.spawn((p(i as f32), Velocity::default(), Health(1.0)), 0))
            .collect();
        let since = w.version;
        let mut out = Vec::new();
        let store = w.store::<Health>();
        assert_eq!(store.map(|s| read_changed(s, since, &mut out)), Some(0));
        let v = w.next_version();
        for &h in &[hs[2], hs[17], hs[39]] {
            let (a, row) = w.locate(h).unwrap_or_default();
            assert!(
                w.store_mut::<Health>()
                    .and_then(|s| s.write(a, row, Health(5.0), v))
                    .is_some()
            );
        }
        let store = w.store::<Health>();
        assert_eq!(store.map(|s| read_changed(s, since, &mut out)), Some(3));
        assert!(out.iter().all(|h| *h == Health(5.0)));
        out.clear();
        assert_eq!(store.map(|s| read_changed(s, v, &mut out)), Some(0));
    }

    #[test]
    fn a_tracked_slice_marks_the_rows_that_change_only() {
        let mut w = world(Some(256));
        for i in 0..100 {
            let v = if i % 10 == 0 {
                Velocity {
                    x: 1.0,
                    y: 0.0,
                    z: 0.0,
                }
            } else {
                Velocity::default()
            };
            let _ = w.spawn((p(i as f32 + 1.0), v), 0);
        }
        let all = w.matching(bit(POSITION) | bit(VELOCITY));
        let since = w.version;
        assert!(integrate_tracked(&mut w, &all, 0.5, Tracking::Slice).is_some());
        let mut out = Vec::new();
        assert_eq!(
            w.store::<Position>()
                .map(|s| read_changed(s, since, &mut out)),
            Some(10)
        );
        let since = w.version;
        assert!(integrate_tracked(&mut w, &all, 0.5, Tracking::Rows).is_some());
        out.clear();
        assert_eq!(
            w.store::<Position>()
                .map(|s| read_changed(s, since, &mut out)),
            Some(10)
        );
        let since = w.version;
        assert!(integrate_raw(&mut w, &all, 0.5).is_some());
        out.clear();
        assert_eq!(
            w.store::<Position>()
                .map(|s| read_changed(s, since, &mut out)),
            Some(100)
        );
    }

    #[test]
    fn a_chunk_rebases_without_losing_a_change() {
        let mut c: Chunk<u8> = Chunk::new(4, true, 10);
        c.rows.extend([0, 1, 2, 3]);
        c.marks.extend([0, 5, 0, 0]);
        let far = 10 + 5 * REBASE_SPAN;
        c.mark(2, far);
        assert_eq!(c.version_of(c.marks[2]), far);
        // The row changed at 15 is older than the new epoch: it reads as changed at the epoch,
        // later than it was — a false positive, never a loss.
        assert!(c.version_of(c.marks[1]) >= 15);
    }

    #[test]
    fn a_column_without_chunks_is_one_vector() {
        let mut w = world(None);
        for i in 0..1000 {
            let _ = w.spawn((p(i as f32), Velocity::default()), 0);
        }
        let chunks = w.store::<Position>().map(|s| s.columns[0].chunks.len());
        assert_eq!(chunks, Some(1));
    }

    /// The health of each live handle, read through the world.
    fn healths(w: &World, hs: &[Handle]) -> Vec<Option<Health>> {
        hs.iter()
            .map(|&h| {
                let (a, row) = w.locate(h)?;
                w.store::<Health>()?.get(a, row).copied()
            })
            .collect()
    }

    #[test]
    fn a_batch_is_created_and_destroyed_as_one_by_one() {
        let ps: Vec<Position> = (0..23).map(|i| p(i as f32)).collect();
        let vs = vec![Velocity::default(); 23];
        let hs_values: Vec<Health> = (0..23).map(|i| Health(i as f32)).collect();
        let mut one = world(Some(64));
        let mut batch = world(Some(64));
        let mut by_one = Vec::new();
        for i in 0..23 {
            by_one.extend(one.spawn((ps[i], vs[i], hs_values[i]), 0));
        }
        let mut by_batch = vec![Handle {
            index: 99,
            generation: 0,
        }];
        let columns = (ps.as_slice(), vs.as_slice(), hs_values.as_slice());
        assert!(batch.create_batch(columns, 0, &mut by_batch).is_some());
        // What `out` held stays; the batch follows.
        assert_eq!(by_batch.remove(0).index, 99);
        assert_eq!(by_one, by_batch);
        assert_eq!(healths(&one, &by_one), healths(&batch, &by_batch));
        // Destroyed one by one, or in one group: the same live entities, the same values.
        let gone = [by_one[3], by_one[22], by_one[0], by_one[10], by_one[11]];
        for &h in &gone {
            assert!(one.despawn(h).is_some());
        }
        assert!(batch.destroy_batch(&gone).is_some());
        assert_eq!(batch.len(), 18);
        assert!(gone.iter().all(|&h| batch.locate(h).is_none()));
        assert_eq!(healths(&one, &by_one), healths(&batch, &by_batch));
        assert_eq!(batch.layout_error(), None);
        assert_eq!(one.layout_error(), None);
        // A handle no longer live, or given twice, is refused, nothing changed.
        assert!(batch.destroy_batch(&[by_batch[1], by_batch[3]]).is_none());
        assert!(batch.destroy_batch(&[by_batch[1], by_batch[1]]).is_none());
        assert_eq!(batch.len(), 18);
        // The freed slots are taken again, their generation moved on.
        let mut again = Vec::new();
        let columns = (&ps[..2], &vs[..2], &hs_values[..2]);
        assert!(batch.create_batch(columns, 0, &mut again).is_some());
        assert!(
            again
                .iter()
                .all(|h| gone.iter().any(|g| g.index == h.index))
        );
        assert!(again.iter().all(|h| h.generation == 1));
        assert_eq!(batch.layout_error(), None);
        // Slices of different lengths are refused.
        let columns = (&ps[..2], &vs[..1], &hs_values[..2]);
        assert!(batch.create_batch(columns, 0, &mut again).is_none());
        // A layout broken behind the world's back is seen: an entity out of its row, then a
        // column one row short.
        let mut broken = world(Some(64));
        let columns = (ps.as_slice(), vs.as_slice(), hs_values.as_slice());
        let mut made = Vec::new();
        assert!(broken.create_batch(columns, 0, &mut made).is_some());
        broken.archetypes[0].entities.swap(0, 1);
        assert!(broken.layout_error().is_some());
        broken.archetypes[0].entities.swap(0, 1);
        assert_eq!(broken.layout_error(), None);
        let column = broken
            .store_mut::<Health>()
            .and_then(|s| s.columns.first_mut());
        assert!(column.is_some_and(|c| c.swap_remove(0, 0).is_some()));
        assert!(broken.layout_error().is_some());
    }

    #[test]
    fn emptied_chunks_are_kept_without_a_ceiling_and_taken_again() {
        let spare = |w: &World| w.store::<Health>().map(|s| s.columns[0].spare.len());
        let mut w = world_of(ChunkRule {
            spare_per_column: usize::MAX,
            ..rule(Some(64))
        });
        let hs: Vec<Handle> = (0..40)
            .filter_map(|i| w.spawn((p(i as f32), Velocity::default(), Health(1.0)), 0))
            .collect();
        // 4 rows per chunk: 10 chunks, all emptied.
        assert!(w.destroy_batch(&hs).is_some());
        assert_eq!(spare(&w), Some(10));
        let ps = vec![p(1.0); 9];
        let (vs, hv) = (vec![Velocity::default(); 9], vec![Health(2.0); 9]);
        let mut again = Vec::new();
        let columns = (ps.as_slice(), vs.as_slice(), hv.as_slice());
        assert!(w.create_batch(columns, 0, &mut again).is_some());
        assert_eq!(spare(&w), Some(7));
        assert_eq!(healths(&w, &again), vec![Some(Health(2.0)); 9]);
        let mut plain = world(Some(64));
        let hs: Vec<Handle> = (0..40)
            .filter_map(|i| plain.spawn((p(i as f32), Velocity::default(), Health(1.0)), 0))
            .collect();
        assert!(plain.destroy_batch(&hs).is_some());
        assert_eq!(spare(&plain), Some(1));
    }

    #[test]
    fn a_prepared_query_reads_what_the_store_reads_and_keeps_its_room() {
        let mut w = world(Some(64));
        let hs: Vec<Handle> = (0..30)
            .filter_map(|i| {
                w.spawn(
                    (p(i as f32), Velocity::default(), Health(i as f32)),
                    tag_bit(i % 3),
                )
            })
            .collect();
        let _ = w.spawn((p(0.0), Velocity::default()), 0);
        let mut kept: Vec<Option<Prepared<'static, Health>>> = Vec::new();
        for _ in 0..2 {
            let store = w.store::<Health>();
            assert!(store.is_some());
            let Some(store) = store else { return };
            let mut table: Vec<Option<Prepared<'_, Health>>> = std::mem::take(&mut kept);
            store.prepare(w.archetypes.len(), &mut table);
            assert_eq!(table.len(), 4);
            // The archetype without `Health` has no column.
            assert!(table[3].is_none());
            for &h in &hs {
                let (a, row) = w.locate(h).unwrap_or_default();
                let prepared = table[a].as_ref().and_then(|t| t.get(row));
                assert_eq!(prepared, store.get(a, row));
            }
            kept = recycled(table);
            assert!(kept.is_empty() && kept.capacity() >= 4);
        }
    }

    #[test]
    fn the_deferred_queue_applies_in_order() {
        let mut w = world(Some(64));
        let hs: Vec<Handle> = (0..8)
            .filter_map(|i| w.spawn((p(i as f32), Velocity::default(), Health(0.0)), 0))
            .collect();
        let mut q = DeferredQueue::default();
        q.0.extend(hs.iter().map(|&h| Deferred::AddMass(h, Mass(3.0))));
        assert_eq!(q.apply(&mut w), 0);
        assert_eq!(
            w.matching(bit(MASS))
                .iter()
                .map(|&a| w.archetypes[a].len())
                .sum::<usize>(),
            8
        );
        q.0.extend(hs.iter().map(|&h| Deferred::RemoveMass(h)));
        assert_eq!(q.apply(&mut w), 0);
        assert_eq!(
            w.matching(bit(MASS))
                .iter()
                .map(|&a| w.archetypes[a].len())
                .sum::<usize>(),
            0
        );
    }
}
