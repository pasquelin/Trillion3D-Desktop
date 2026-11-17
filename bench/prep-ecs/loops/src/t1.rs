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
const CONTIGUOUS_SHIFT: u32 = 32;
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
    /// a chunk's edge allocates nothing.
    pub spare_per_column: usize,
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

    /// Appends a row whose version is `version`.
    fn push(&mut self, value: T, version: u64) {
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

    fn archetype_of(&mut self, bits: u128) -> usize {
        if let Some(&a) = self.by_bits.get(&bits) {
            return a;
        }
        let id = self.archetypes.len();
        let data_keys: Vec<Key> = (0..KEY_COUNT)
            .filter(|&k| bits & bit(k) != 0 && self.stores[k].is_some())
            .collect();
        let row_bytes = data_keys.iter().map(|&k| self.sizes[k]).sum();
        let shift = self.rule.shift(row_bytes);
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

    /// The archetype and the row of a live entity.
    #[inline(always)]
    pub fn locate(&self, h: Handle) -> Option<(usize, usize)> {
        let slot = self.entities.get(h.index as usize)?;
        (slot.generation == h.generation && slot.archetype != DEAD)
            .then_some((slot.archetype as usize, slot.row as usize))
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
        }
    }

    fn world(target: Option<usize>) -> World {
        let mut w = World::new(rule(target));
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
