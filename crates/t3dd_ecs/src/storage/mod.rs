//! The gate of the storage (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md §10, the internal gate of the storage).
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
//!
//! The marks of a chunk (`src/change/marks.rs`) are kept in the cell of the chunk, beside its
//! rows, so that one borrow takes both; the version of a column beside the column, the version
//! of a type on the cache line of the borrow counter of its store. The storage moves the marks
//! with the rows and marks what it pushes or assigns at the version of the change; what they
//! mean is written above the gate.

mod column;
mod layout;
mod replay;

use core::any::Any;
use core::mem;
use core::ops::Deref;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering, fence};

use atomic_refcell::{AtomicRef, AtomicRefCell, AtomicRefMut};
use t3dd_alloc::{CacheAligned, MemoryAccount};
use t3dd_reflect::{Reflect, Reflected};

use crate::entity::EntityHandle;
use crate::registry::archetype::ArchetypeGraph;
use crate::registry::decl::{BundleValue, GroupOf, Tracking};
use crate::registry::error::{BorrowNow, EcsError};
use crate::registry::frozen::FrozenTypes;
use crate::registry::{ArchetypeId, ComponentKey, KeyMap};
use crate::room_to_free::RoomToFree;
use column::{Chunk, ChunkCell, ColumnMetas, DenseStore, ErasedColumns};
use layout::{ArchetypeLayout, SlotTaken};

pub(crate) use column::{ChunkMeta, HeardBefore};
pub(crate) use layout::Tail;
pub(crate) use replay::{
    RefTally, ReplaySource, SinkParts, SinkSlot, SlotSink, StoreOp, ValueAt, set_entity,
};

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

    /// The row of `place`, for chunks of `1 << shift` rows; `None` past 32 bits or for an
    /// offset out of the chunk.
    fn from_place(place: RowPlace, shift: u32) -> Option<Self> {
        if place.offset.checked_shr(shift).unwrap_or(0) != 0 {
            return None;
        }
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
    /// Its types that have a column, sorted by key.
    pub(crate) columns: &'a [ComponentKey],
    /// The row.
    pub(crate) row: Row,
}

/// A chunk of a column, by its slot: what a task borrows, for writing or for reading.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct BlockIndex(pub u32);

/// The columns of one type, as the registry makes them: opaque outside the storage.
pub(crate) struct ColumnBox(Box<dyn ErasedColumns>);

/// The switches of the rows of a type: none, or one per row, on or off at its birth.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Switches {
    /// No switch.
    Without,
    /// A switch per row, on when the row is born.
    BornOn,
    /// A switch per row, off when the row is born (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 7).
    BornOff,
}

/// The columns of `T`, empty, with the switches `switches`, marked row by row when `by_row`,
/// their chunks counted in `account`: what the declaration of a dense type makes.
pub(crate) fn column_for<T: Reflected>(
    switches: Switches,
    by_row: bool,
    account: MemoryAccount,
) -> ColumnBox {
    ColumnBox(Box::new(DenseStore::<T>::new(switches, by_row, account)))
}

/// The cell of the store of columns of one type, if it has one, and the version of the type
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.6), alone on their cache line: a task that borrows the store reads
/// the version on the line it takes already.
struct StoreSlot {
    cell: Option<AtomicRefCell<Box<dyn ErasedColumns>>>,
    version: AtomicU64,
    /// Whether the type was written again at or before the version said last, since it was
    /// said (`Stores::note_written`): the telling says it once more, and only it.
    again: AtomicBool,
    /// What a node of the step `trim` ended the store for (`Stores::note_ended`): the reserve
    /// kept, and one more than the count of the changes of the layouts then; 0 before any.
    ended_reserve: AtomicU32,
    ended_at: AtomicU64,
}

impl StoreSlot {
    /// The slot of the type of `key`: its store of columns, empty, nothing allocated before the
    /// first row, if it has one; at the version 0.
    fn made(
        types: &FrozenTypes,
        key: ComponentKey,
        account: MemoryAccount,
    ) -> Result<CacheAligned<Self>, EcsError> {
        let decl = types.decl(key)?;
        let cell = if decl.has_column() {
            let by_row = matches!(types.tracking(key)?, Tracking::Rows);
            let ColumnBox(columns) = (decl.ops().column)(decl.switches(), by_row, account);
            Some(AtomicRefCell::new(columns))
        } else {
            None
        };
        Ok(CacheAligned(Self {
            cell,
            ..Self::empty().0
        }))
    }

    /// A slot without a store, which the store of a type kept takes.
    fn empty() -> CacheAligned<Self> {
        CacheAligned(Self {
            cell: None,
            version: AtomicU64::new(0),
            again: AtomicBool::new(false),
            ended_reserve: AtomicU32::new(0),
            ended_at: AtomicU64::new(0),
        })
    }
}

/// Every store of columns of a world, and where the rows of each archetype sit.
pub(crate) struct Stores {
    /// One slot per type, a store of columns or not: every type has its version.
    stores: Box<[CacheAligned<StoreSlot>]>,
    /// Alone on its cache line: the borrow counter a share writes at `blocks` or `rows`
    /// never shares a line with the table of the stores every borrow reads.
    layouts: CacheAligned<AtomicRefCell<Vec<ArchetypeLayout>>>,
    /// "A change of structure is being made", alone on its cache line, by mutual exclusion
    /// in both directions: a change sets it, then (a full barrier) takes in exclusive mode
    /// the layouts and every store it touches, and keeps them until it ends; a share borrows
    /// its own cell, then (a full barrier) reads the flag, and gives its borrow back with
    /// `Busy` when it is set. Whatever the order, one of the two sees the other: a change
    /// never stops half done, and a share writes nothing but its own cell.
    changing: CacheAligned<AtomicBool>,
    /// The room of the list of the guards of a change, kept from one change to the next.
    room: AtomicRefCell<Vec<Held<'static>>>,
    /// The memory account of the lists of entities of the layouts.
    account: MemoryAccount,
    /// The bytes of the chunks that hold rows and of the rows they hold, summed over the
    /// archetypes, alone on their cache line: written once by each change of structure (one
    /// writer) when it ends, read once when a step closes.
    tails: CacheAligned<TailSums>,
    /// The chunks the layouts of every archetype made, ever: one addition per chunk made, where
    /// a slot is born (`ArchetypeLayout::new_slot`), read in one load by the keeper of the
    /// hierarchy, which makes the room of the plan of the propagation again only when it moved
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 29 point 8, `007-placement-hierarchie-replication-et-reflexion.md` precision 31 point 7).
    chunks_made: AtomicU64,
    /// The changes of structure that took a layout to write, counted once each at their end,
    /// while they still hold the layouts in exclusive mode (a change that wrote nothing, such
    /// as a point of application with nothing waiting, does not count): what a plan of a query
    /// read of the layouts still holds while the count has not moved, read in one load by each
    /// walk of the query.
    layout_changes: AtomicU64,
    /// The version the structure events said last, and whether something was written at or
    /// before it since (`World::tell_structure`), alone on its cache line, read by every
    /// change and every raise of a version, written only by the telling and by a write at a
    /// version already said: at a boundary, never in a step.
    told: CacheAligned<ToldMark>,
    /// The writes of the versions of the types, counted for the tests only: one per node and
    /// per type, the version read before it is written (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/011-api-publique.md precision 24
    /// point 1).
    #[cfg(test)]
    pub(crate) type_version_writes: AtomicU64,
    /// The passes of a change over the stores of a list of columns to take them (`hold`),
    /// counted for the tests only (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 22 (e)).
    #[cfg(test)]
    pub(crate) column_holds: AtomicU64,
    /// Whether a store holds chunks released and not taken yet (`take_released`).
    released: AtomicBool,
    /// The stores of columns the trims walked, counted for the tests only: one per store a node
    /// of the step `trim` walks (`trim_store`), one per store the trim of the world takes
    /// (`Change::trim`); what proves that no store is walked twice by one trim.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub(crate) trim_walks: AtomicU64,
}

/// What the trim of the world does with the stores of columns (`Change::trim`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ColumnTrim {
    /// It takes every store of columns and gives back the chunks of each spare slot in each.
    Walk,
    /// The nodes of the step `trim` already gave back the chunks of every store of columns in
    /// the same lot, by the same rule (`ArchetypeLayout::spare_past`): it takes no store, and
    /// gives back only what the layouts hold (the lists of entities of the spare slots, the
    /// lists kept for the groups that emptied).
    LeftToNodes,
}

/// A `u32` — a slot, an offset of a row, a node number, a position — as an index: the one
/// conversion of the crate (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 29 point 15 (g)).
pub(crate) fn as_index(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

/// The shift of chunks of `rows_per_chunk` rows (a power of two).
fn shift_of(rows_per_chunk: u32) -> u32 {
    rows_per_chunk.max(1).trailing_zeros()
}

impl Stores {
    /// A store of columns for each dense type of `types` that has a column: empty, nothing
    /// allocated before the first row.
    pub(crate) fn new(types: &FrozenTypes, account: MemoryAccount) -> Result<Self, EcsError> {
        let stores = types
            .keys()
            .map(|key| StoreSlot::made(types, key, account))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            stores,
            layouts: CacheAligned(AtomicRefCell::new(Vec::new())),
            changing: CacheAligned(AtomicBool::new(false)),
            room: AtomicRefCell::new(Vec::new()),
            account,
            tails: CacheAligned(TailSums::default()),
            chunks_made: AtomicU64::new(0),
            layout_changes: AtomicU64::new(0),
            told: CacheAligned(ToldMark::default()),
            #[cfg(test)]
            type_version_writes: AtomicU64::new(0),
            #[cfg(test)]
            column_holds: AtomicU64::new(0),
            released: AtomicBool::new(false),
            #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
            trim_walks: AtomicU64::new(0),
        })
    }

    /// The slots of the stores of the types of `types`, made beside the world for its types
    /// given new keys by `map` (`World::rekey`): its first phase, which changes nothing. A type
    /// new has its store, empty, made now; a type kept has an empty slot, which its own takes.
    pub(crate) fn rekeyed(
        &self,
        types: &FrozenTypes,
        map: &KeyMap,
    ) -> Result<RekeyedStores, EcsError> {
        let slots = types
            .keys()
            .zip(map.components_from())
            .map(|(key, from)| match from {
                Some(_) => Ok(StoreSlot::empty()),
                None => StoreSlot::made(types, key, self.account),
            })
            .collect::<Result<_, _>>()?;
        Ok(RekeyedStores(slots))
    }

    /// Takes the slots `rekeyed` made, each store of a type kept moved to its new key with its
    /// chunks, its marks and the version of its type, never copied: the second phase of
    /// `World::rekey`, only exchanges. The layouts do not move: the archetypes keep their
    /// numbers.
    pub(crate) fn take_rekeyed(&mut self, rekeyed: RekeyedStores, map: &KeyMap) {
        map.take_components(&mut self.stores, rekeyed.0);
    }

    /// Notes that the store of `slot` holds no chunk past the reserve `keep` in the layouts as
    /// they are, borrowed by the caller: by the node of the step `trim` of that store, at its
    /// plan that found none (`spare_or_ended`) or at the end of its run (`trim_store`).
    fn note_ended(&self, slot: &StoreSlot, keep: u32) {
        slot.ended_reserve.store(keep, Ordering::Relaxed);
        slot.ended_at
            .store(self.layout_changes().saturating_add(1), Ordering::Relaxed);
    }

    /// Whether the nodes of the step `trim` ended every store of columns for the reserve `keep`
    /// and the layouts as they are now: no store then holds a chunk past the reserve. A store no
    /// node ended, one ended for another reserve, or before a change of the layouts, says no.
    /// Read at a boundary, after the run of the nodes: the end of their lot orders their notes
    /// before it.
    pub(crate) fn all_ended(&self, keep: u32) -> bool {
        let now = self.layout_changes().saturating_add(1);
        self.stores
            .iter()
            .filter(|slot| slot.0.cell.is_some())
            .all(|slot| {
                slot.0.ended_at.load(Ordering::Relaxed) == now
                    && slot.0.ended_reserve.load(Ordering::Relaxed) == keep
            })
    }

    /// The memory account of the chunks of the stores.
    pub(crate) fn account(&self) -> MemoryAccount {
        self.account
    }

    /// Begins a change of structure: the flag set (a full barrier), then the layouts taken in
    /// exclusive mode; the stores the change touches are taken as it names them (`hold`), all
    /// before it changes anything, and every guard is kept until the change ends. A share
    /// that comes in between, even for an instant, gives back `Busy`; the change never stops
    /// half done. `Busy` when a change is being made already, or a share reads the layouts.
    pub(crate) fn begin_change(&self, version: u64) -> Result<Change<'_>, EcsError> {
        if self.changing.0.swap(true, Ordering::SeqCst) {
            return Err(EcsError::Busy);
        }
        let flag = ChangeGuard(&self.changing.0);
        // The flag is seen by any share before the stores are found free.
        fence(Ordering::SeqCst);
        let layouts = HeldLayouts::new(self.layouts.exclusive()?);
        // The room of the guards of the last change, kept: a change allocates nothing.
        let room = self
            .room
            .try_borrow_mut()
            .map(|mut room| mem::take(&mut *room))
            .unwrap_or_default();
        Ok(Change {
            stores: self,
            layouts,
            held: recycle(room),
            version,
            tails: TailMoves::default(),
            _flag: flag,
        })
    }

    /// What a share checks once its cell is borrowed: `Busy` while a change is being made, the
    /// borrow then given back by the caller. One read of a line no one writes during a frame.
    fn share_allowed(&self) -> Result<(), EcsError> {
        fence(Ordering::SeqCst);
        if self.changing.0.load(Ordering::Relaxed) {
            Err(EcsError::Busy)
        } else {
            Ok(())
        }
    }

    /// The layouts, read by a share once per task: `Busy` while a change is being made.
    pub(crate) fn read_layouts(&self) -> Result<LayoutsGuard<'_>, EcsError> {
        let layouts = self.layouts()?;
        self.share_allowed()?;
        Ok(LayoutsGuard(layouts))
    }

    /// The slot of the type of `key`.
    fn slot(&self, key: ComponentKey) -> Result<&StoreSlot, EcsError> {
        self.stores
            .get(key.index())
            .map(|slot| &slot.0)
            .ok_or(EcsError::UnknownType)
    }

    /// The cell of the store of `key`.
    fn cell(&self, key: ComponentKey) -> Result<&AtomicRefCell<Box<dyn ErasedColumns>>, EcsError> {
        self.stores
            .get(key.index())
            .and_then(|slot| slot.0.cell.as_ref())
            .ok_or(EcsError::NoComponent)
    }

    /// The version of the type of `key`: the version of its last change in the world.
    pub(crate) fn type_version(&self, key: ComponentKey) -> Result<u64, EcsError> {
        self.stores
            .get(key.index())
            .map(|slot| slot.0.version.load(Ordering::Acquire))
            .ok_or(EcsError::UnknownType)
    }

    /// Raises the version of the type of `key` to `version`: read first, written only when
    /// lower, so that the tasks of one node, which all write the same version, take the line
    /// once (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.6).
    pub(crate) fn raise_type_version(&self, key: ComponentKey, version: u64) {
        let slot = self.stores.get(key.index());
        if self.note_written(version)
            && let Some(slot) = slot
            && !slot.0.again.load(Ordering::Relaxed)
        {
            slot.0.again.store(true, Ordering::Relaxed);
        }
        if let Some(slot) = slot
            && raise_shared(&slot.0.version, version)
        {
            #[cfg(test)]
            self.type_version_writes.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// The store of `key`, exclusive, without waiting.
    fn store_mut(
        &self,
        key: ComponentKey,
    ) -> Result<AtomicRefMut<'_, Box<dyn ErasedColumns>>, EcsError> {
        self.cell(key)?.exclusive()
    }

    /// The layouts, shared, without waiting.
    fn layouts(&self) -> Result<AtomicRef<'_, Vec<ArchetypeLayout>>, EcsError> {
        self.layouts.shared()
    }

    /// Whether the store of `key` is a store of columns.
    pub(crate) fn has_store(&self, key: ComponentKey) -> bool {
        self.stores
            .get(key.index())
            .is_some_and(|slot| slot.0.cell.is_some())
    }

    /// The bytes of the chunks that hold rows and of the rows they hold, over every
    /// archetype: two reads, no walk (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 25 points 3 and 31 (i)).
    pub(crate) fn tail_bytes(&self) -> Tail {
        self.tails.0.read()
    }

    /// The same, for `archetype` alone, from the counts its layout keeps, at the demand of a
    /// reader of each archetype (`world.archetype.list`).
    pub(crate) fn tail_of(&self, archetype: ArchetypeId) -> Result<Tail, EcsError> {
        self.layouts()?
            .get(archetype.index())
            .map(ArchetypeLayout::tail)
            .ok_or(EcsError::UnknownArchetype)
    }

    /// The chunks the layouts of every archetype made, ever. It grows only inside a change of
    /// structure and is read out of one: the weakest order suffices.
    pub(crate) fn chunks_made(&self) -> u64 {
        self.chunks_made.load(Ordering::Relaxed)
    }

    /// The changes of structure that took a layout to write, ever (even one whose operation
    /// then failed). Read while the layouts are borrowed (`read_layouts`), which orders it
    /// after the last change: the weakest order suffices.
    pub(crate) fn layout_changes(&self) -> u64 {
        self.layout_changes.load(Ordering::Relaxed)
    }

    /// The count of chunks of `archetype`, used or kept in reserve.
    pub(crate) fn chunk_count(&self, archetype: ArchetypeId) -> Result<usize, EcsError> {
        self.layouts()?
            .get(archetype.index())
            .map(ArchetypeLayout::slot_count)
            .ok_or(EcsError::UnknownArchetype)
    }

    /// The chunk of `row` of `archetype`, and the row in the chunk.
    pub(crate) fn block_of(
        &self,
        archetype: ArchetypeId,
        row: Row,
    ) -> Result<(BlockIndex, u32), EcsError> {
        // The layouts borrowed for this read alone: the world's own, without the check of a
        // share.
        LayoutsGuard(self.layouts()?).block_of(archetype, row)
    }

    /// The rank of `row` in `archetype`: (groups by key, then the rank in the group), the
    /// same for any size of chunk.
    pub(crate) fn rank_of(&self, archetype: ArchetypeId, row: Row) -> Result<u32, EcsError> {
        self.layouts()?
            .get(archetype.index())
            .ok_or(EcsError::UnknownArchetype)?
            .rank_of(row)
    }

    /// Calls `f` with the value at `row` of the column of `key`, borrowed in shared mode.
    pub(crate) fn read(
        &self,
        key: ComponentKey,
        archetype: ArchetypeId,
        row: Row,
        f: &mut dyn FnMut(&dyn Reflect),
    ) -> Result<(), EcsError> {
        self.cell(key)?.shared()?.read(archetype, row, f)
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

    /// Whether the switch of `row` of the column of `key` is on.
    pub(crate) fn switch(
        &self,
        key: ComponentKey,
        archetype: ArchetypeId,
        row: Row,
    ) -> Result<bool, EcsError> {
        self.cell(key)?.shared()?.switch(archetype, row)
    }

    /// Sets the switch of `row` of the column of `key`, marked at `version` when it changes;
    /// returns whether it changed. One store borrowed once: never half done.
    pub(crate) fn set_switch(
        &self,
        key: ComponentKey,
        archetype: ArchetypeId,
        row: Row,
        on: bool,
        version: u64,
    ) -> Result<bool, EcsError> {
        let changed = self
            .store_mut(key)?
            .set_switch(archetype, row, on, version)?;
        if changed {
            self.raise_type_version(key, version);
        }
        Ok(changed)
    }

    /// The bytes the storage holds: the chunks of the columns, and every list of the layouts of
    /// the archetypes by its room (`ArchetypeLayout::bytes`): the groups and their lists of
    /// chunks, the two trees of partial sums, the states of the slots and the free ones, the
    /// entities of the rows with their list of lists, the lists kept and those reserved.
    pub(crate) fn resident_bytes(&self) -> u64 {
        let columns = self
            .stores
            .iter()
            .filter_map(|slot| slot.0.cell.as_ref())
            .map(|cell| cell.try_borrow().map_or(0, |store| store.bytes()))
            .fold(0, u64::saturating_add);
        let layouts = self.layouts.try_borrow().map_or(0, |layouts| {
            layouts
                .iter()
                .map(ArchetypeLayout::bytes)
                .fold(0, u64::saturating_add)
        });
        columns.saturating_add(layouts)
    }

    /// Gives back the chunks of the store of `key` in the free slots of each archetype past
    /// the `keep` last ones (those the next rows take): a node of the step `trim`, by its
    /// share, in parallel with the other stores; the lists of entities of the slots stay for
    /// `World::trim`. Returns the bytes given back, the store noted as ended (`note_ended`).
    pub(crate) fn trim_store(&self, key: ComponentKey, keep: u32) -> Result<u64, EcsError> {
        let layouts = self.layouts()?;
        let mut store = self.store_mut(key)?;
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        self.trim_walks.fetch_add(1, Ordering::Relaxed);
        let mut given_back = 0_u64;
        for (at, layout) in layouts.iter().enumerate() {
            let archetype = ArchetypeId(u32::try_from(at).map_err(|_| EcsError::Full)?);
            // An archetype without this column has nothing of this store to give back.
            if store.column_version(archetype).is_err() {
                continue;
            }
            // The reserve, and at least the chunks a reservation promised: a batch applied
            // later makes none in the frame (`003-architecture-crates-identites-et-stockage.md` precision 23 point 9).
            for slot in layout.spare_past(keep) {
                given_back = given_back.saturating_add(store.release_chunk(archetype, slot));
            }
        }
        if given_back > 0 {
            self.released.store(true, Ordering::Relaxed);
        }
        self.note_ended(self.slot(key)?, keep);
        Ok(given_back)
    }

    /// Moves into `gone` the chunks released in the stores of columns (`trim_store`, the trim of
    /// the world) and not taken yet: off the steps, the world held alone. One read when there is
    /// none. A store borrowed elsewhere keeps its own for the next call.
    pub(crate) fn take_released(&self, gone: &mut RoomToFree) {
        if !self.released.load(Ordering::Relaxed) {
            return;
        }
        self.released.store(false, Ordering::Relaxed);
        for cell in self.stores.iter().filter_map(|slot| slot.0.cell.as_ref()) {
            match cell.try_borrow_mut() {
                Ok(mut store) => store.take_released(gone),
                Err(_) => self.released.store(true, Ordering::Relaxed),
            }
        }
    }

    /// Whether `trim_store(key, keep)` would give anything back: a chunk of the store past the
    /// reserve that still holds memory. Stops at the first one found; with none, the store is
    /// noted as ended (`note_ended`).
    pub(crate) fn spare_or_ended(&self, key: ComponentKey, keep: u32) -> Result<bool, EcsError> {
        let layouts = self.layouts()?;
        let store = self.cell(key)?.shared()?;
        for (at, layout) in layouts.iter().enumerate() {
            let archetype = ArchetypeId(u32::try_from(at).map_err(|_| EcsError::Full)?);
            if store.column_version(archetype).is_err() {
                continue;
            }
            if layout
                .spare_past(keep)
                .any(|slot| store.holds_chunk(archetype, slot))
            {
                return Ok(true);
            }
        }
        self.note_ended(self.slot(key)?, keep);
        Ok(false)
    }

    /// The store of `key` borrowed in shared mode, without waiting: what a task takes before
    /// borrowing its chunks.
    pub(crate) fn borrow_store(&self, key: ComponentKey) -> Result<StoreGuard<'_>, EcsError> {
        let guard = self.cell(key)?.shared()?;
        self.share_allowed()?;
        Ok(StoreGuard(guard))
    }
}

/// The slots of the stores at the new keys of a world, before they take the place of its own
/// (`Stores::rekeyed`).
pub(crate) struct RekeyedStores(Box<[CacheAligned<StoreSlot>]>);

/// The bytes of the chunks that hold rows and of the rows they hold, summed over the
/// archetypes of a world, never counted again by a walk: each change of structure adds what
/// it took and takes off what it gave, once, when it ends.
#[derive(Default)]
struct TailSums {
    used: AtomicU64,
    live: AtomicU64,
}

impl TailSums {
    /// The sums.
    fn read(&self) -> Tail {
        Tail {
            used: self.used.load(Ordering::Relaxed),
            live: self.live.load(Ordering::Relaxed),
        }
    }

    /// What a change of structure moved. One writer, the change of structure being made: a
    /// load and a store each, no read-modify-write.
    fn add(&self, moved: &TailMoves) {
        for (sum, taken, given) in [
            (&self.used, moved.used_taken, moved.used_given),
            (&self.live, moved.live_taken, moved.live_given),
        ] {
            if taken != given {
                let value = sum.load(Ordering::Relaxed).saturating_add(taken);
                sum.store(value.saturating_sub(given), Ordering::Relaxed);
            }
        }
    }
}

/// What a change of structure took and gave of the two sums, in plain counts it keeps until it
/// ends: an addition of the bytes of a row per row taken or given, and of those of a chunk
/// when the count of chunks changes; one write of the sums for a batch of rows.
#[derive(Clone, Copy, Default)]
struct TailMoves {
    used_taken: u64,
    used_given: u64,
    live_taken: u64,
    live_given: u64,
}

impl TailMoves {
    /// A row taken in `layout`, with its chunk when it took one.
    fn took(&mut self, layout: &ArchetypeLayout, chunk: bool) {
        self.live_taken = self.live_taken.saturating_add(layout.row_bytes());
        if chunk {
            self.used_taken = self.used_taken.saturating_add(layout.chunk_bytes());
        }
    }

    /// A row given back by `layout`, with its chunk when it went to the reserve.
    fn gave(&mut self, layout: &ArchetypeLayout, chunk: bool) {
        self.live_given = self.live_given.saturating_add(layout.row_bytes());
        if chunk {
            self.used_given = self.used_given.saturating_add(layout.chunk_bytes());
        }
    }

    /// Every row and chunk of `layout` given back at once, or taken (`tail`).
    fn moved_whole(&mut self, given: Tail, taken: Tail) {
        self.used_given = self.used_given.saturating_add(given.used);
        self.live_given = self.live_given.saturating_add(given.live);
        self.used_taken = self.used_taken.saturating_add(taken.used);
        self.live_taken = self.live_taken.saturating_add(taken.live);
    }
}

/// A store held in exclusive mode by a change, with its type.
type Held<'s> = (ComponentKey, AtomicRefMut<'s, Box<dyn ErasedColumns>>);

/// The guards of a change given back, their room kept for the next change: the list is
/// emptied in place (the first guard ends the walk, the rest are dropped with the walk), and
/// the standard library collects it into the same allocation, whose size and alignment do not
/// change from one lifetime of guards to the next (`steady_state_allocates_nothing` checks it).
fn recycle<'a, 'b>(held: Vec<Held<'a>>) -> Vec<Held<'b>> {
    held.into_iter().map_while(|_| None).collect()
}

/// A change of structure being made: the flag set, the layouts and every store it named held
/// in exclusive mode until it ends. Every operation of the change works on what it holds.
pub(crate) struct Change<'s> {
    stores: &'s Stores,
    layouts: HeldLayouts<'s>,
    /// The stores held, sorted by key: a store is found by a search, and a row that moves
    /// finds its columns in one walk.
    held: Vec<Held<'s>>,
    /// The version the change is made at: the rows it pushes or assigns are marked at it.
    version: u64,
    /// What it took and gave of the sums of the chunks used and of the rows living.
    tails: TailMoves,
    /// Last: the flag falls once every guard is given back.
    _flag: ChangeGuard<'s>,
}

/// The store of `key` among those `held`, taken now when it is not.
fn held_store<'h, 's>(
    held: &'h mut Vec<Held<'s>>,
    stores: &'s Stores,
    key: ComponentKey,
) -> Result<&'h mut dyn ErasedColumns, EcsError> {
    let at = held_place(held, stores, key, 0)?;
    held_at(held, at)
}

/// The place of `key` among those `held`, sorted by key, searched from `start` on: a walk of
/// sorted keys starts each search where the previous one ended. The store is taken now, and
/// put at its place, when it is not held.
fn held_place<'s>(
    held: &mut Vec<Held<'s>>,
    stores: &'s Stores,
    key: ComponentKey,
    start: usize,
) -> Result<usize, EcsError> {
    let rest = held.get(start..).unwrap_or_default();
    let at = start + rest.partition_point(|(other, _)| *other < key);
    if held.get(at).is_none_or(|(other, _)| *other != key) {
        held.insert(at, (key, stores.store_mut(key)?));
    }
    Ok(at)
}

/// The store held at the place `at`.
fn held_at<'h>(held: &'h mut [Held<'_>], at: usize) -> Result<&'h mut dyn ErasedColumns, EcsError> {
    held.get_mut(at)
        .map(|(_, guard)| &mut ***guard)
        .ok_or(EcsError::NoComponent)
}

/// Where the values of a row taken out of the world go, type by type: the detached columns
/// of a creation batch (`World::extract` in `Move`).
pub(crate) trait RowTarget {
    /// The column the value of the type `key` goes to; `None` drops the value.
    fn column(
        &mut self,
        key: ComponentKey,
    ) -> Option<&mut dyn crate::registry::detached::DetachedColumn>;
}

/// Entities taken out of the world one after the other under one change
/// (`World::take_out_all`): each entity, where its values go, and what follows its leaving.
pub(crate) trait TakeOutAll {
    /// The count of entities.
    fn count(&self) -> usize;
    /// The entity of rank `at`.
    fn entity(&self, at: usize) -> Option<crate::entity::EntityHandle>;
    /// Where the values of the entity of rank `at` go, made ready before it leaves.
    fn target(&mut self, at: usize) -> Result<&mut dyn RowTarget, EcsError>;
    /// The entity whose values `target` last took has left, its values moved.
    fn left(&mut self) -> Result<(), EcsError>;
}

impl Change<'_> {
    /// Whether the store of `key` is a store of columns.
    pub(crate) fn has_store(&self, key: ComponentKey) -> bool {
        self.stores.has_store(key)
    }

    /// Raises the version of each type of `keys` to the version of the change: the types whose
    /// rows the change creates, moves or drops (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.6).
    pub(crate) fn touch(&self, keys: &[ComponentKey]) {
        for &key in keys {
            self.stores.raise_type_version(key, self.version);
        }
    }

    /// Takes and keeps, in exclusive mode, the store of each of `keys` that has one: what the
    /// change touches, named before it changes anything. `Busy` when one is borrowed.
    pub(crate) fn hold(&mut self, keys: &[ComponentKey]) -> Result<(), EcsError> {
        #[cfg(test)]
        self.stores.column_holds.fetch_add(1, Ordering::Relaxed);
        for &key in keys {
            if self.stores.has_store(key) {
                held_store(&mut self.held, self.stores, key)?;
            }
        }
        Ok(())
    }

    /// The store of `key`, held.
    fn store(&mut self, key: ComponentKey) -> Result<&mut dyn ErasedColumns, EcsError> {
        held_store(&mut self.held, self.stores, key)
    }

    /// Makes the layout of the new archetype `archetype`, of rows of `row_bytes` bytes in its
    /// columns, and the column of each type of `columns` in it.
    pub(crate) fn create_archetype(
        &mut self,
        archetype: ArchetypeId,
        columns: &[ComponentKey],
        rows_per_chunk: u32,
        row_bytes: u64,
    ) -> Result<(), EcsError> {
        let shift = shift_of(rows_per_chunk);
        if self.layouts.len() != archetype.index() {
            return Err(EcsError::UnknownArchetype);
        }
        self.hold(columns)?;
        for &key in columns {
            self.store(key)?.add_column(archetype, shift);
        }
        let account = self.stores.account;
        self.layouts
            .push(ArchetypeLayout::new(shift, row_bytes, account));
        Ok(())
    }

    /// Takes the value of `source` into the store of `key`, converted and its bounds checked
    /// once, kept for the change being made.
    pub(crate) fn stage(
        &mut self,
        key: ComponentKey,
        source: BundleValue<'_>,
    ) -> Result<(), EcsError> {
        self.store(key)?.stage(source)
    }

    /// Drops the value staged in the store of `key`, if any.
    pub(crate) fn unstage(&mut self, key: ComponentKey) -> Result<(), EcsError> {
        self.store(key)?.unstage();
        Ok(())
    }

    /// The group value of the value staged in the store of the group key `key`.
    pub(crate) fn staged_group(
        &mut self,
        key: ComponentKey,
        group_of: GroupOf,
    ) -> Result<u128, EcsError> {
        self.store(key)?.staged_group(group_of)
    }

    /// The group value of the row `row` of `archetype`, of the group key `key`.
    pub(crate) fn group_of_row(
        &mut self,
        key: ComponentKey,
        archetype: ArchetypeId,
        row: Row,
        group_of: GroupOf,
    ) -> Result<u128, EcsError> {
        self.store(key)?.group_of_row(archetype, row, group_of)
    }

    /// Calls `f` with the value at `row` of the column of `key`, held by the change.
    pub(crate) fn read(
        &mut self,
        key: ComponentKey,
        archetype: ArchetypeId,
        row: Row,
        f: &mut dyn FnMut(&dyn Reflect),
    ) -> Result<(), EcsError> {
        self.store(key)?.read(archetype, row, f)
    }

    /// Takes a row of the group `group` of `archetype` for `entity`, making or refilling its
    /// chunk in each of `columns` when a chunk is taken. The values are then pushed, one per
    /// column (`push_staged`).
    pub(crate) fn allocate_row(
        &mut self,
        archetype: ArchetypeId,
        columns: &[ComponentKey],
        group: u128,
        entity: EntityHandle,
    ) -> Result<Row, EcsError> {
        self.hold(columns)?;
        self.allocate_held_row(archetype, columns, group, entity)
    }

    /// `allocate_row`, every column of `columns` held already by the change (an entity that
    /// changes group in its archetype): they are not taken again (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md
    /// precision 27 point 22 (e)).
    pub(crate) fn allocate_held_row(
        &mut self,
        archetype: ArchetypeId,
        columns: &[ComponentKey],
        group: u128,
        entity: EntityHandle,
    ) -> Result<Row, EcsError> {
        let Self {
            stores,
            layouts,
            held,
            tails,
            ..
        } = self;
        let layout = layouts
            .get_mut(archetype.index())
            .ok_or(EcsError::UnknownArchetype)?;
        let (row, taken) = layout.allocate(group, entity, &stores.chunks_made)?;
        tails.took(layout, matches!(taken, SlotTaken::Chunk(_)));
        if let SlotTaken::Chunk(slot) = taken {
            for &key in columns {
                held_store(held, stores, key)?.ensure_chunk(archetype, slot);
            }
        }
        Ok(row)
    }

    /// Pushes the value staged in the store of `key` at `row` (just taken) of its column. The
    /// version of the type is raised by the `touch` of the archetype the row came into.
    pub(crate) fn push_staged(
        &mut self,
        key: ComponentKey,
        archetype: ArchetypeId,
        row: Row,
    ) -> Result<(), EcsError> {
        let version = self.version;
        self.store(key)?.push_staged(archetype, row, version)
    }

    /// Replaces the value of the row `row` of the column of `key` by the value staged.
    pub(crate) fn assign_staged(
        &mut self,
        key: ComponentKey,
        archetype: ArchetypeId,
        row: Row,
    ) -> Result<(), EcsError> {
        let version = self.version;
        self.store(key)?.assign_staged(archetype, row, version)?;
        self.stores.raise_type_version(key, version);
        Ok(())
    }

    /// Writes `value` into the row `row` of the column of `key`, in place, `before` hearing
    /// the value held first (`ErasedColumns::assign_reflected`): `Ok(false)`, nothing written,
    /// for a value the store does not write in place, which the caller stages.
    pub(crate) fn assign_reflected(
        &mut self,
        key: ComponentKey,
        archetype: ArchetypeId,
        row: Row,
        value: &dyn Reflect,
        before: HeardBefore<'_>,
    ) -> Result<bool, EcsError> {
        let version = self.version;
        let written = self
            .store(key)?
            .assign_reflected(archetype, row, value, version, before)?;
        if written {
            self.stores.raise_type_version(key, version);
        }
        Ok(written)
    }

    /// Moves the row `row` of `from` to the row `to_row` (just taken) of `to`: each column of
    /// `from` that `to` also has moves its value, but `replaced`, whose new value is pushed
    /// after; the others drop theirs. The last row of the group of `row` takes its place in
    /// `from`, returned when a row moved. `from` and `to` may be the same archetype (a row
    /// that changes group).
    ///
    /// Every column of `from` is held already by the change (its caller took them to decide
    /// the move): they are not taken again (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 22 (e)).
    ///
    /// With `dropped`, the value of each column `to` does not have moves into the column
    /// `dropped` gives for its type, instead of being dropped: the sinks of the removed rows of a
    /// removal made at once (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md precision 75 point 4 (2)).
    pub(crate) fn move_held_row(
        &mut self,
        from: RowAt<'_>,
        to: RowAt<'_>,
        replaced: Option<ComponentKey>,
        mut dropped: Option<&mut dyn RowTarget>,
    ) -> Result<Option<RowMove>, EcsError> {
        let Self {
            stores,
            layouts,
            held,
            tails,
            ..
        } = self;
        let layout = layouts
            .get_mut(from.archetype.index())
            .ok_or(EcsError::UnknownArchetype)?;
        debug_assert!(from.columns.is_sorted() && to.columns.is_sorted());
        let last = layout.last_of_group(from.row)?;
        // Both lists of columns are sorted by key, as the stores held: one walk of those of
        // `to` and of the stores for the row.
        let mut arrival = to.columns.iter().copied().peekable();
        let mut place = 0_usize;
        for &key in from.columns {
            while arrival.next_if(|&other| other < key).is_some() {}
            let arrives = arrival.peek() == Some(&key);
            let kept = arrives && replaced != Some(key);
            let target = kept.then_some((to.archetype, to.row));
            place = held_place(held, stores, key, place)?;
            let store = held_at(held, place)?;
            match dropped
                .as_mut()
                .filter(|_| !arrives)
                .and_then(|dropped| dropped.column(key))
            {
                Some(out) => store.take_detached(from.archetype, from.row, last, out)?,
                None => store.take_into(from.archetype, from.row, last, target)?,
            }
        }
        let (moved, chunk) = layout.free(from.row, last)?;
        tails.gave(layout, chunk);
        Ok(moved)
    }

    /// Removes the row `row` of `archetype`, dropping its values; the last row of its group
    /// takes its place, returned when a row moved.
    /// With `target`, the value of each type it has a column for moves there instead of being
    /// dropped (an entity moved out of the world, `World::extract`). The caller holds `columns`
    /// already, taken once for its whole change (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 22 (g)):
    /// they are not taken again here.
    pub(crate) fn swap_remove(
        &mut self,
        archetype: ArchetypeId,
        columns: &[ComponentKey],
        row: Row,
        mut target: Option<&mut dyn RowTarget>,
    ) -> Result<Option<RowMove>, EcsError> {
        let Self {
            stores,
            layouts,
            held,
            tails,
            ..
        } = self;
        let layout = layouts
            .get_mut(archetype.index())
            .ok_or(EcsError::UnknownArchetype)?;
        let last = layout.last_of_group(row)?;
        for &key in columns {
            let store = held_store(held, stores, key)?;
            match target.as_mut().and_then(|target| target.column(key)) {
                Some(out) => store.take_detached(archetype, row, last, out)?,
                None => store.take_into(archetype, row, last, None)?,
            }
        }
        let (moved, chunk) = layout.free(row, last)?;
        tails.gave(layout, chunk);
        Ok(moved)
    }

    /// The version the change is made at.
    pub(crate) fn version(&self) -> u64 {
        self.version
    }

    /// The layout of `archetype`, to write, with what the change took and gave of the sums.
    fn layout_mut(
        &mut self,
        archetype: ArchetypeId,
    ) -> Result<(&mut ArchetypeLayout, &mut TailMoves), EcsError> {
        let layout = self
            .layouts
            .get_mut(archetype.index())
            .ok_or(EcsError::UnknownArchetype)?;
        Ok((layout, &mut self.tails))
    }

    /// The layout of `archetype`.
    fn layout(&self, archetype: ArchetypeId) -> Result<&ArchetypeLayout, EcsError> {
        self.layouts
            .get(archetype.index())
            .ok_or(EcsError::UnknownArchetype)
    }

    /// Takes a row of the group `group` of `archetype` for `entity` in the layout alone: the
    /// node of plan decides the row; the columns make the new chunk later, when it returns a
    /// new slot (`StoreOp::Ensure`).
    pub(crate) fn place_row(
        &mut self,
        archetype: ArchetypeId,
        group: u128,
        entity: EntityHandle,
    ) -> Result<(Row, Option<u32>), EcsError> {
        let stores = self.stores;
        let (layout, tails) = self.layout_mut(archetype)?;
        let (row, taken) = layout.allocate(group, entity, &stores.chunks_made)?;
        tails.took(layout, matches!(taken, SlotTaken::Chunk(_)));
        Ok(match taken {
            SlotTaken::Chunk(slot) => (row, Some(slot)),
            SlotTaken::None => (row, None),
        })
    }

    /// The last row of the group of `row` of `archetype`, which takes its place when it leaves.
    pub(crate) fn last_of(&self, archetype: ArchetypeId, row: Row) -> Result<Row, EcsError> {
        self.layout(archetype)?.last_of_group(row)
    }

    /// Frees `row` of `archetype` in the layout alone, `last` (its `last_of`) taking its
    /// place: the columns replay the same move later (`StoreOp::Take`). Returns that move.
    pub(crate) fn free_row(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        last: Row,
    ) -> Result<Option<RowMove>, EcsError> {
        let (layout, tails) = self.layout_mut(archetype)?;
        let (moved, chunk) = layout.free(row, last)?;
        tails.gave(layout, chunk);
        Ok(moved)
    }

    /// The value of the group key of the group of `row` of `archetype`; zero without a group
    /// key.
    pub(crate) fn group_at(&self, archetype: ArchetypeId, row: Row) -> Result<u128, EcsError> {
        self.layout(archetype)?.group_key_of(row)
    }

    /// The count of rows of `archetype`.
    pub(crate) fn rows_of(&self, archetype: ArchetypeId) -> Result<u32, EcsError> {
        self.layout(archetype).map(ArchetypeLayout::len)
    }

    /// Calls `f` with the entity and the row of each row of `archetype`, in the order of its
    /// rows.
    pub(crate) fn rows_in_order(
        &self,
        archetype: ArchetypeId,
        f: &mut dyn FnMut(EntityHandle, Row),
    ) -> Result<(), EcsError> {
        let layout = self.layout(archetype)?;
        let shift = layout.shift();
        let mut result = Ok(());
        layout.chunks_in_order(&mut |slot, _| {
            for (offset, &entity) in layout.chunk_entities(slot).iter().enumerate() {
                let place = RowPlace {
                    slot,
                    offset: t3dd_base::saturated_u32(offset),
                };
                match Row::from_place(place, shift) {
                    Some(row) => f(entity, row),
                    None => result = Err(EcsError::NoSuchRow),
                }
            }
        });
        result
    }

    /// Whether the switch of `row` of the column of `key` is on, its store held by the change.
    pub(crate) fn switch(
        &mut self,
        key: ComponentKey,
        archetype: ArchetypeId,
        row: Row,
    ) -> Result<bool, EcsError> {
        self.store(key)?.switch(archetype, row)
    }

    /// Empties the layout of `archetype` at once (the whole archetype destroyed); the columns
    /// replay it later (`StoreOp::Clear`).
    pub(crate) fn clear_layout(&mut self, archetype: ArchetypeId) -> Result<(), EcsError> {
        let (layout, tails) = self.layout_mut(archetype)?;
        tails.moved_whole(layout.tail(), Tail::default());
        layout.clear();
        Ok(())
    }

    /// Swaps the layouts of `a` and `b` (of the same rows per chunk): the rows of one become
    /// those of the other, without a move; the columns replay it later (`StoreOp::Swap`).
    pub(crate) fn swap_layouts(&mut self, a: ArchetypeId, b: ArchetypeId) -> Result<(), EcsError> {
        let (low, high) = if a.index() < b.index() {
            (a.index(), b.index())
        } else {
            (b.index(), a.index())
        };
        if low == high {
            return Ok(());
        }
        let tails = &mut self.tails;
        let (first, rest) = self.layouts.split_at_mut(high);
        match (first.get_mut(low), rest.first_mut()) {
            (Some(one), Some(other)) if one.shift() == other.shift() => {
                // Each keeps the bytes of its own rows: the sums move only when they differ.
                let before = (one.tail(), other.tail());
                one.exchange_rows(other);
                tails.moved_whole(before.0, one.tail());
                tails.moved_whole(before.1, other.tail());
                Ok(())
            }
            (Some(_), Some(_)) => Err(EcsError::WrongType),
            _ => Err(EcsError::UnknownArchetype),
        }
    }

    /// Pushes the row `source` of the detached column `from` at `row` (just taken) of the
    /// column of `key`: a row of a creation batch moved into the world.
    pub(crate) fn push_detached(
        &mut self,
        key: ComponentKey,
        archetype: ArchetypeId,
        row: Row,
        from: &mut dyn crate::registry::detached::DetachedColumn,
        source: u32,
    ) -> Result<(), EcsError> {
        let version = self.version;
        self.store(key)?
            .push_detached(archetype, row, version, from, source)
    }

    /// Makes room for `rows` rows more in `archetype`, in the group of key value `group`,
    /// without making a chunk later: whole chunks taken now, kept in reserve; only the chunks
    /// the next rows will take hold memory. Out of a frame (a loader before its batch).
    pub(crate) fn reserve(
        &mut self,
        archetype: ArchetypeId,
        columns: &[ComponentKey],
        rows: u32,
        group: u128,
    ) -> Result<(), EcsError> {
        self.hold(columns)?;
        let Self {
            stores,
            layouts,
            held,
            ..
        } = self;
        let layout = layouts
            .get_mut(archetype.index())
            .ok_or(EcsError::UnknownArchetype)?;
        let chunk_rows = 1_u32 << layout.shift();
        let slots = layout.reserve_chunks(rows.div_ceil(chunk_rows), group, &stores.chunks_made)?;
        for &key in columns {
            held_store(held, stores, key)?.reserve_free(archetype, slots);
        }
        Ok(())
    }

    /// Gives back the emptied chunks of every archetype past the `keep_per_column` kept in
    /// reserve (those the next rows take), each in every column with the list of its entities,
    /// and the lists kept for the groups that emptied, until `limit` bytes are given back
    /// (`u64::MAX`: all of them; lowered by what is given); returns the bytes given back. The
    /// columns of every archetype are held before anything goes back. With
    /// `ColumnTrim::LeftToNodes`, no store of columns is taken nor walked: only the lists of the
    /// layouts go back, by the same rule.
    pub(crate) fn trim(
        &mut self,
        archetypes: &ArchetypeGraph,
        keep_per_column: u32,
        columns: ColumnTrim,
        (limit, gone): (&mut u64, &mut RoomToFree),
    ) -> Result<u64, EcsError> {
        let walk_columns = columns == ColumnTrim::Walk;
        if walk_columns {
            for (_, archetype) in archetypes.iter() {
                self.hold(archetype.columns())?;
            }
            #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
            self.stores.trim_walks.fetch_add(
                u64::try_from(self.held.len()).unwrap_or(u64::MAX),
                Ordering::Relaxed,
            );
        }
        let Self {
            stores,
            layouts,
            held,
            ..
        } = self;
        let mut given_back = 0_u64;
        let mut lists = Vec::new();
        for (archetype, described) in archetypes.iter() {
            if *limit == 0 {
                break;
            }
            // Read first: a layout is taken to write only when it has something to give back,
            // so that a trim that gives nothing does not count as a change of the layouts.
            if !layouts
                .get(archetype.index())
                .is_some_and(|layout| layout.has_spare(keep_per_column))
            {
                continue;
            }
            // Left to the nodes: no column is named, none is taken.
            let columns = if walk_columns {
                described.columns()
            } else {
                &[]
            };
            let Some(layout) = layouts.get_mut(archetype.index()) else {
                continue;
            };
            let kept_here = layout.kept_in_reserve(keep_per_column);
            let mut kept = 0_usize;
            // From the end of the reserve: the slots the next rows take are kept.
            let mut at = layout.free_slots().len();
            while at > 0 && *limit > 0 {
                at -= 1;
                let Some(&slot) = layout.free_slots().get(at) else {
                    continue;
                };
                if !layout.holds_memory(slot) {
                    continue;
                }
                if kept < kept_here {
                    kept += 1;
                    continue;
                }
                // The columns first, the list of the entities last: the slot holds memory until
                // every part of it is given back.
                let mut released = 0_u64;
                for &key in columns {
                    released = released.saturating_add(
                        held_store(held, stores, key)?.release_chunk(archetype, slot),
                    );
                }
                released = released.saturating_add(layout.release_slot(slot, &mut lists));
                *limit = limit.saturating_sub(released);
                given_back = given_back.saturating_add(released);
            }
            if *limit > 0 {
                let released = layout.release_spare_lists(gone);
                *limit = limit.saturating_sub(released);
                given_back = given_back.saturating_add(released);
            }
        }
        if !lists.is_empty() {
            gone.keep(lists);
        }
        if walk_columns && given_back > 0 {
            stores.released.store(true, Ordering::Relaxed);
        }
        Ok(given_back)
    }
}

impl Drop for Change<'_> {
    /// What it took and gave goes into the sums, once; the guards go back, their room kept for
    /// the next change; the flag falls last.
    fn drop(&mut self) {
        // Counted while the layouts are still held (they go back with the fields, after this
        // body): a share that borrows them after sees the count with the writes.
        if self.layouts.wrote() {
            self.stores.layout_changes.fetch_add(1, Ordering::Relaxed);
        }
        self.stores.tails.0.add(&self.tails);
        let room = recycle(mem::take(&mut self.held));
        if let Ok(mut kept) = self.stores.room.try_borrow_mut() {
            *kept = room;
        }
    }
}

/// The layouts a change holds in exclusive mode, in a module of their own: a change reaches a
/// layout to write only through `get_mut`, `push` or `split_at_mut`, and each of them notes
/// that the change wrote, so that no write passes without being counted (`layout_changes`).
/// The write is noted as soon as a layout is taken to write, even when the operation then
/// fails (an archetype unknown, layouts of other rows per chunk, an allocation refused): the
/// count may move without a change, never a change without the count.
mod held_layouts {
    use atomic_refcell::AtomicRefMut;

    use super::layout::ArchetypeLayout;

    /// The layouts held, and whether the change took one of them to write.
    pub(super) struct HeldLayouts<'s> {
        layouts: AtomicRefMut<'s, Vec<ArchetypeLayout>>,
        wrote: bool,
    }

    impl<'s> HeldLayouts<'s> {
        /// The layouts held, nothing written yet.
        pub(super) fn new(layouts: AtomicRefMut<'s, Vec<ArchetypeLayout>>) -> Self {
            Self {
                layouts,
                wrote: false,
            }
        }

        /// Whether the change took a layout to write.
        pub(super) fn wrote(&self) -> bool {
            self.wrote
        }

        /// The count of layouts.
        pub(super) fn len(&self) -> usize {
            self.layouts.len()
        }

        /// The layout of rank `at`, to read.
        pub(super) fn get(&self, at: usize) -> Option<&ArchetypeLayout> {
            self.layouts.get(at)
        }

        /// The layout of rank `at`, to write: the write is noted.
        pub(super) fn get_mut(&mut self, at: usize) -> Option<&mut ArchetypeLayout> {
            self.wrote = true;
            self.layouts.get_mut(at)
        }

        /// Adds the layout of a new archetype: the write is noted.
        pub(super) fn push(&mut self, layout: ArchetypeLayout) {
            self.wrote = true;
            self.layouts.push(layout);
        }

        /// The layouts before `mid` and from it, to write: the write is noted.
        pub(super) fn split_at_mut(
            &mut self,
            mid: usize,
        ) -> (&mut [ArchetypeLayout], &mut [ArchetypeLayout]) {
            self.wrote = true;
            self.layouts.split_at_mut(mid)
        }
    }
}

use held_layouts::HeldLayouts;

/// The flag of a change of structure: it falls when the change ends.
struct ChangeGuard<'s>(&'s AtomicBool);

impl Drop for ChangeGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// The layouts read by a share, once per task: where the rows of each archetype are.
pub(crate) struct LayoutsGuard<'s>(AtomicRef<'s, Vec<ArchetypeLayout>>);

impl LayoutsGuard<'_> {
    /// The layout of `archetype`.
    fn layout(&self, archetype: ArchetypeId) -> Result<&ArchetypeLayout, EcsError> {
        self.0
            .get(archetype.index())
            .ok_or(EcsError::UnknownArchetype)
    }

    /// The count of rows of `archetype`.
    pub(crate) fn rows(&self, archetype: ArchetypeId) -> Result<u32, EcsError> {
        self.layout(archetype).map(ArchetypeLayout::len)
    }

    /// The chunk of `row` of `archetype`, and the row in the chunk: no borrow, the layouts
    /// held already.
    pub(crate) fn block_of(
        &self,
        archetype: ArchetypeId,
        row: Row,
    ) -> Result<(BlockIndex, u32), EcsError> {
        let place = row.place(self.layout(archetype)?.shift());
        Ok((BlockIndex(place.slot), place.offset))
    }

    /// The chunks of `archetype` in the order of its rows, with their count of rows.
    pub(crate) fn chunks_in_order(
        &self,
        archetype: ArchetypeId,
        f: &mut dyn FnMut(BlockIndex, u32),
    ) -> Result<(), EcsError> {
        self.layout(archetype)?
            .chunks_in_order(&mut |slot, rows| f(BlockIndex(slot), rows));
        Ok(())
    }

    /// The groups of `archetype`, by key, with their count of rows.
    pub(crate) fn groups(
        &self,
        archetype: ArchetypeId,
        f: &mut dyn FnMut(u128, u32),
    ) -> Result<(), EcsError> {
        self.layout(archetype)?.groups(f);
        Ok(())
    }

    /// The chunks of `archetype` that hold rows.
    pub(crate) fn used_chunks(&self, archetype: ArchetypeId) -> Result<u32, EcsError> {
        self.layout(archetype).map(ArchetypeLayout::used_chunks)
    }

    /// The chunk that holds the row of rank `rank` in the order of the rows of `archetype`
    /// (groups by key, then their rows), by its rank in that order, and the row in the chunk:
    /// two searches in the partial sums of the groups, a logarithmic count of reads.
    /// `NoSuchRow` at or past the rows of the archetype.
    pub(crate) fn chunk_at_rank(
        &self,
        archetype: ArchetypeId,
        rank: u32,
    ) -> Result<(u32, u32), EcsError> {
        self.layout(archetype)?
            .chunk_at_rank(rank)
            .ok_or(EcsError::NoSuchRow)
    }

    /// The chunks of `archetype` in the order of its rows from the chunk of rank `first` in
    /// that order, with their count of rows, until `f` says to stop.
    pub(crate) fn chunks_from(
        &self,
        archetype: ArchetypeId,
        first: u32,
        f: &mut dyn FnMut(BlockIndex, u32) -> bool,
    ) -> Result<(), EcsError> {
        self.layout(archetype)?
            .chunks_from(first, &mut |slot, rows| f(BlockIndex(slot), rows));
        Ok(())
    }

    /// The chunks of the group of key `key` of `archetype` from the chunk of rank `first` in
    /// the order of the rows of the archetype, each with its rank in that order and its count
    /// of rows, until `f` says to stop.
    pub(crate) fn group_chunks(
        &self,
        archetype: ArchetypeId,
        key: u128,
        first: u32,
        f: &mut dyn FnMut(u32, BlockIndex, u32) -> bool,
    ) -> Result<(), EcsError> {
        self.layout(archetype)?
            .group_chunks(key, first, &mut |rank, slot, rows| {
                f(rank, BlockIndex(slot), rows)
            });
        Ok(())
    }

    /// The first group of `archetype` of a key greater than `after` (any when `None`), with
    /// its count of rows.
    pub(crate) fn next_group(
        &self,
        archetype: ArchetypeId,
        after: Option<u128>,
    ) -> Result<Option<(u128, u32)>, EcsError> {
        Ok(self.layout(archetype)?.next_group(after))
    }

    /// The count of rows of the group of key `key` of `archetype`, if it has it.
    pub(crate) fn group_len(
        &self,
        archetype: ArchetypeId,
        key: u128,
    ) -> Result<Option<u32>, EcsError> {
        Ok(self.layout(archetype)?.group_len(key))
    }

    /// The entities of the rows of the chunk `block` of `archetype`, in order.
    pub(crate) fn chunk_entities(
        &self,
        archetype: ArchetypeId,
        block: BlockIndex,
    ) -> Result<&[EntityHandle], EcsError> {
        Ok(self.layout(archetype)?.chunk_entities(block.0))
    }

    /// The entity at the row `offset` of the chunk `block` of `archetype`.
    pub(crate) fn entity_at(
        &self,
        archetype: ArchetypeId,
        block: BlockIndex,
        offset: u32,
    ) -> Result<EntityHandle, EcsError> {
        let layout = self.layout(archetype)?;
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
}

/// A store of columns borrowed in shared mode: its chunks are borrowed one by one, for
/// writing or for reading, without waiting.
pub(crate) struct StoreGuard<'s>(AtomicRef<'s, Box<dyn ErasedColumns>>);

impl<'s> StoreGuard<'s> {
    /// The column of `archetype`, found once: the store resolved to its type and the column
    /// looked up, then its chunks borrowed one by one without looking for either again.
    /// `NoComponent` when the archetype has no column of the type.
    pub(crate) fn column<T: Reflected>(
        &self,
        archetype: ArchetypeId,
    ) -> Result<ColumnCells<'_, T>, EcsError> {
        typed::<T>(&**self.0)?.column_cells(archetype)
    }

    /// The rows of the chunk `block` of the column of `archetype`, borrowed in shared mode.
    pub(crate) fn block<T: Reflected>(
        &self,
        archetype: ArchetypeId,
        block: BlockIndex,
    ) -> Result<AtomicRef<'_, [T]>, EcsError> {
        let chunk = self.column::<T>(archetype)?.chunk(block)?;
        Ok(AtomicRef::map(chunk.0, |chunk| chunk.rows()))
    }

    /// The chunk `block` of the column of `archetype`, its rows and what it holds beside
    /// them, borrowed in shared mode.
    pub(crate) fn chunk<T: Reflected>(
        &self,
        archetype: ArchetypeId,
        block: BlockIndex,
    ) -> Result<ChunkShared<'_, T>, EcsError> {
        self.column::<T>(archetype)?.chunk(block)
    }

    /// The chunk `block` of the column of `archetype`, its rows and its marks, borrowed in
    /// exclusive mode, with the version of the column, which a task raises once it changed a
    /// row of it.
    pub(crate) fn chunk_mut<T: Reflected>(
        &self,
        archetype: ArchetypeId,
        block: BlockIndex,
    ) -> Result<ChunkExclusive<'_, T>, EcsError> {
        self.column::<T>(archetype)?.chunk_mut(block)
    }

    /// What the chunk `block` of the column of `archetype` holds beside its rows, borrowed in
    /// shared mode, whatever the type.
    pub(crate) fn chunk_meta(
        &self,
        archetype: ArchetypeId,
        block: BlockIndex,
    ) -> Result<MetaShared<'_>, EcsError> {
        Ok(MetaShared(self.0.chunk_meta(archetype, block.0)?))
    }

    /// What the chunks of the column of `archetype` hold beside their rows, whatever the type:
    /// the column found once, each chunk then read without looking for it again.
    /// `NoComponent` when the archetype has no column of the type.
    pub(crate) fn meta_column(&self, archetype: ArchetypeId) -> Result<MetaColumn<'_>, EcsError> {
        Ok(MetaColumn(self.0.column_metas(archetype)?))
    }

    /// The version of the column of `archetype`: the version of the last change of one of its
    /// rows.
    pub(crate) fn column_version(&self, archetype: ArchetypeId) -> Result<u64, EcsError> {
        Ok(self.0.column_version(archetype)?.load(Ordering::Acquire))
    }

    /// Calls `f` with the rank in the chunk and the value of each row of the chunk `block` of
    /// the column of `archetype` changed after `since`, the chunk borrowed once; returns the
    /// rows given.
    pub(crate) fn changed_rows(
        &self,
        archetype: ArchetypeId,
        block: BlockIndex,
        since: u64,
        f: &mut dyn FnMut(u32, &dyn Reflect),
    ) -> Result<u32, EcsError> {
        self.0.changed_rows(archetype, block.0, since, f)
    }
}

/// How far the structure events of a world were said, for the writes that come after at the
/// same version (`World::tell_structure`, docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 79 point 2): the
/// versions of a step all come after the version said, so a write in a step only reads the
/// mark; a write at the boundary, at a version already said, sets `again`, once.
struct ToldMark {
    /// The version said last, plus one; 1 before the first telling, so that what is written
    /// at the version 0 of a world just made (a loader before its first step) is noted for the
    /// first telling, type by type.
    past: AtomicU64,
    /// Whether something was written at or before the version said, since it was said.
    again: AtomicBool,
}

impl Default for ToldMark {
    fn default() -> Self {
        Self {
            past: AtomicU64::new(1),
            again: AtomicBool::new(false),
        }
    }
}

impl Stores {
    /// A write at `version`: notes it when that version was said already (one read; one write
    /// the first time only); whether it was.
    pub(crate) fn note_written(&self, version: u64) -> bool {
        let told = &self.told.0;
        let again = version < told.past.load(Ordering::Relaxed);
        if again && !told.again.load(Ordering::Relaxed) {
            told.again.store(true, Ordering::Relaxed);
        }
        again
    }

    /// Whether the type of `key` was written again at or before the version said last, since
    /// it was said.
    pub(crate) fn type_written_again(&self, key: ComponentKey) -> bool {
        self.stores
            .get(key.index())
            .is_some_and(|slot| slot.0.again.load(Ordering::Relaxed))
    }

    /// Whether something was written at or before the version said last, since it was said.
    pub(crate) fn written_again(&self) -> bool {
        self.told.0.again.load(Ordering::Relaxed)
    }

    /// The structure of the world is said up to `version`: a later write at that version or
    /// before is noted.
    pub(crate) fn mark_told(&self, version: u64) {
        let told = &self.told.0;
        told.past
            .store(version.saturating_add(1), Ordering::Relaxed);
        // The marks of the types, cleared only after a telling that said a write again: a
        // walk of the types in that rare case alone.
        if told.again.load(Ordering::Relaxed) {
            for slot in &self.stores {
                if slot.0.again.load(Ordering::Relaxed) {
                    slot.0.again.store(false, Ordering::Relaxed);
                }
            }
            told.again.store(false, Ordering::Relaxed);
        }
    }
}

/// Raises a version shared by the tasks of a node: read first, written only when lower;
/// whether it was written.
fn raise_shared(version: &AtomicU64, to: u64) -> bool {
    // Read first; written only when lower, and said written only by the task whose write
    // raised it (two tasks at once: one of them).
    version.load(Ordering::Relaxed) < to && version.fetch_max(to, Ordering::AcqRel) < to
}

/// The column of one type in one archetype, found once (`StoreGuard::column`): the cells of
/// its chunks and its version, each chunk then borrowed without looking for the column again.
pub(crate) struct ColumnCells<'s, T> {
    chunks: &'s [ChunkCell<T>],
    version: &'s AtomicU64,
}

impl<'s, T> ColumnCells<'s, T> {
    /// The cell of the chunk `block`.
    fn cell(&self, block: BlockIndex) -> Result<&'s AtomicRefCell<Chunk<T>>, EcsError> {
        column::cell_of(self.chunks, block.0)
    }

    /// The chunk `block`, its rows and what it holds beside them, borrowed in shared mode.
    pub(crate) fn chunk(&self, block: BlockIndex) -> Result<ChunkShared<'s, T>, EcsError> {
        Ok(ChunkShared(self.cell(block)?.shared()?))
    }

    /// The chunk `block`, its rows and its marks, borrowed in exclusive mode, with the version
    /// of the column, which a task raises once it changed a row of it.
    pub(crate) fn chunk_mut(&self, block: BlockIndex) -> Result<ChunkExclusive<'s, T>, EcsError> {
        Ok(ChunkExclusive {
            chunk: self.cell(block)?.exclusive()?,
            column_version: self.version,
        })
    }
}

/// What the chunks of one column hold beside their rows, whatever its type, the column found
/// once (`StoreGuard::meta_column`).
pub(crate) struct MetaColumn<'s>(&'s dyn ColumnMetas);

impl<'s> MetaColumn<'s> {
    /// What the chunk `block` holds beside its rows, borrowed in shared mode.
    pub(crate) fn meta(&self, block: BlockIndex) -> Result<MetaShared<'s>, EcsError> {
        Ok(MetaShared(self.0.chunk_meta(block.0)?))
    }
}

/// A chunk borrowed in shared mode: its rows and what it holds beside them.
pub(crate) struct ChunkShared<'s, T>(AtomicRef<'s, Chunk<T>>);

impl<'s, T> ChunkShared<'s, T> {
    /// The rows of the chunk.
    pub(crate) fn rows(&self) -> &[T] {
        self.0.rows()
    }

    /// What the chunk holds beside its rows.
    pub(crate) fn meta(&self) -> &ChunkMeta {
        self.0.meta()
    }

    /// The row `offset`, kept borrowed with the chunk.
    pub(crate) fn into_row(self, offset: usize) -> Result<AtomicRef<'s, T>, EcsError> {
        AtomicRef::filter_map(self.0, |chunk| chunk.rows().get(offset)).ok_or(EcsError::NoSuchRow)
    }
}

/// A chunk borrowed in exclusive mode: its rows and its marks, and the version of its column.
pub(crate) struct ChunkExclusive<'s, T> {
    chunk: AtomicRefMut<'s, Chunk<T>>,
    column_version: &'s AtomicU64,
}

impl<T> ChunkExclusive<'_, T> {
    /// The rows of the chunk.
    pub(crate) fn rows(&self) -> &[T] {
        self.chunk.rows()
    }

    /// What the chunk holds beside its rows.
    pub(crate) fn meta(&self) -> &ChunkMeta {
        self.chunk.meta()
    }

    /// The rows, and the marks and the switches beside them, to write both.
    pub(crate) fn parts_mut(&mut self) -> (&mut [T], &mut ChunkMeta) {
        self.chunk.parts_mut()
    }

    /// Raises the version of the column to `version`, read first.
    pub(crate) fn raise_column_version(&self, version: u64) {
        raise_shared(self.column_version, version);
    }
}

/// What a chunk holds beside its rows, borrowed in shared mode.
pub(crate) struct MetaShared<'s>(AtomicRef<'s, ChunkMeta>);

impl Deref for MetaShared<'_> {
    type Target = ChunkMeta;

    fn deref(&self) -> &ChunkMeta {
        &self.0
    }
}

#[cfg(test)]
thread_local! {
    /// The columns looked up on this thread (`DenseStore::column_index`, the one point every
    /// search of a column passes: its rows, its marks, its version), counted for the tests
    /// only.
    pub(crate) static RESOLUTIONS: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

/// The store of `T` behind its erased form.
fn typed<T: Reflected>(store: &dyn ErasedColumns) -> Result<&DenseStore<T>, EcsError> {
    (store as &dyn Any)
        .downcast_ref::<DenseStore<T>>()
        .ok_or(EcsError::WrongType)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicU32;
    use std::thread;

    use super::*;
    use crate::identity::ReplicationGroup;
    use crate::registry::frozen::TypeRegistry;

    /// The attempts of each side, at least.
    const ROUNDS: u32 = 200_000;
    /// The attempts of each side at most, while one side has not seen both outcomes.
    const ROUNDS_AT_MOST: u32 = 50_000_000;

    #[test]
    fn change_and_share_never_pass_together() -> Result<(), EcsError> {
        let types = TypeRegistry::new().freeze()?;
        let key = types
            .key_of::<ReplicationGroup>()
            .ok_or(EcsError::UnknownType)?;
        let account =
            t3dd_alloc::declare_account("test.ecs.gate").map_err(|_| EcsError::NoMemoryAccount)?;
        let stores = Stores::new(&types, account)?;
        let in_change = AtomicBool::new(false);
        let in_share = AtomicBool::new(false);
        let together = AtomicU32::new(0);
        // Passes and refusals of each side: the run goes on until each side has seen both.
        let counts = [const { AtomicU32::new(0) }; 4];
        let (change_passed, change_busy, share_passed, share_busy) = (0, 1, 2, 3);
        let seen_all = || counts.iter().all(|count| count.load(Ordering::Relaxed) > 0);
        let count = |at: usize| {
            if let Some(count) = counts.get(at) {
                count.fetch_add(1, Ordering::Relaxed);
            }
        };
        thread::scope(|scope| {
            scope.spawn(|| {
                let mut rounds = 0;
                while rounds < ROUNDS || !seen_all() {
                    rounds += 1;
                    if rounds > ROUNDS_AT_MOST {
                        break;
                    }
                    let Ok(mut change) = stores.begin_change(0) else {
                        count(change_busy);
                        continue;
                    };
                    if change.hold(&[key]).is_ok() {
                        count(change_passed);
                        in_change.store(true, Ordering::SeqCst);
                        if in_share.load(Ordering::SeqCst) {
                            together.fetch_add(1, Ordering::SeqCst);
                        }
                        in_change.store(false, Ordering::SeqCst);
                    } else {
                        count(change_busy);
                    }
                    drop(change);
                }
            });
            scope.spawn(|| {
                let mut rounds = 0;
                while rounds < ROUNDS || !seen_all() {
                    rounds += 1;
                    if rounds > ROUNDS_AT_MOST {
                        break;
                    }
                    let Ok(guard) = stores.borrow_store(key) else {
                        count(share_busy);
                        continue;
                    };
                    count(share_passed);
                    in_share.store(true, Ordering::SeqCst);
                    if in_change.load(Ordering::SeqCst) {
                        together.fetch_add(1, Ordering::SeqCst);
                    }
                    in_share.store(false, Ordering::SeqCst);
                    drop(guard);
                }
            });
        });
        // A change that holds its store and a share that holds it: never at once; and each
        // side both passed and was refused.
        assert_eq!(together.load(Ordering::SeqCst), 0);
        for (at, what) in [
            "changes passed",
            "changes refused",
            "shares passed",
            "shares refused",
        ]
        .into_iter()
        .enumerate()
        {
            let seen = counts
                .get(at)
                .map_or(0, |count| count.load(Ordering::Relaxed));
            assert!(seen > 0, "no {what}");
        }
        // Alone, each passes.
        drop(stores.borrow_store(key)?);
        let change = stores.begin_change(0)?;
        assert!(matches!(stores.borrow_store(key), Err(EcsError::Busy)));
        assert_eq!(stores.begin_change(0).err(), Some(EcsError::Busy));
        drop(change);
        drop(stores.borrow_store(key)?);
        Ok(())
    }

    /// The count of changes that wrote the layouts that `f`, run in one change, adds.
    fn counted(
        stores: &Stores,
        f: impl FnOnce(&mut Change<'_>) -> Result<(), EcsError>,
    ) -> Result<u64, EcsError> {
        let before = stores.layout_changes();
        let mut change = stores.begin_change(0)?;
        f(&mut change)?;
        drop(change);
        Ok(stores.layout_changes() - before)
    }

    #[test]
    fn each_change_that_writes_the_layouts_is_counted_once() -> Result<(), EcsError> {
        let types = TypeRegistry::new().freeze()?;
        let account = t3dd_alloc::declare_account("test.ecs.layout_changes")
            .map_err(|_| EcsError::NoMemoryAccount)?;
        let stores = Stores::new(&types, account)?;
        let rules = crate::test_support::test_rules();
        // A graph of two archetypes, those of the two layouts: a trim visits both.
        let mut graph = ArchetypeGraph::new(&types, &rules)?;
        let key = types
            .key_of::<ReplicationGroup>()
            .ok_or(EcsError::UnknownType)?;
        let (made, _) = graph.step(
            crate::registry::archetype::EMPTY_ARCHETYPE,
            key,
            true,
            &types,
            &rules,
            &mut |_| Ok(()),
        )?;
        let (one, two) = (ArchetypeId(0), ArchetypeId(1));
        assert_eq!((made, graph.len()), (two, 2));
        let entity = EntityHandle::DANGLING;
        // A change that writes nothing: not counted.
        assert_eq!(counted(&stores, |_| Ok(()))?, 0);
        // Each operation of a change that writes the layouts, in a change of its own.
        assert_eq!(
            counted(&stores, |change| change.create_archetype(one, &[], 4, 0))?,
            1,
            "create_archetype"
        );
        assert_eq!(
            counted(&stores, |change| change.create_archetype(two, &[], 4, 0))?,
            1
        );
        let mut rows = Vec::new();
        // The row of `two` a move lands in, taken here: the change of the move writes by the
        // move alone.
        let mut into_two = None;
        assert_eq!(
            counted(&stores, |change| {
                rows.push(change.allocate_row(one, &[], 0, entity)?);
                rows.push(change.allocate_held_row(one, &[], 0, entity)?);
                into_two = Some(change.allocate_row(two, &[], 0, entity)?);
                Ok(())
            })?,
            1,
            "allocate_row, allocate_held_row"
        );
        assert_eq!(
            counted(&stores, |change| {
                rows.push(change.place_row(one, 0, entity)?.0);
                Ok(())
            })?,
            1,
            "place_row"
        );
        assert_eq!(
            counted(&stores, |change| {
                let row = *rows.last().ok_or(EcsError::NoSuchRow)?;
                let last = change.last_of(one, row)?;
                change.free_row(one, row, last).map(drop)
            })?,
            1,
            "free_row"
        );
        assert_eq!(
            counted(&stores, |change| {
                let row = *rows.first().ok_or(EcsError::NoSuchRow)?;
                change.swap_remove(one, &[], row, None).map(drop)
            })?,
            1,
            "swap_remove"
        );
        assert_eq!(
            counted(&stores, |change| {
                let to = into_two.ok_or(EcsError::NoSuchRow)?;
                let row = *rows.first().ok_or(EcsError::NoSuchRow)?;
                let from = RowAt {
                    archetype: one,
                    columns: &[],
                    row,
                };
                let to = RowAt {
                    archetype: two,
                    columns: &[],
                    row: to,
                };
                change.move_held_row(from, to, None, None).map(drop)
            })?,
            1,
            "move_held_row"
        );
        assert_eq!(
            counted(&stores, |change| change.swap_layouts(one, two))?,
            1,
            "swap_layouts"
        );
        assert_eq!(
            counted(&stores, |change| change.clear_layout(one))?,
            1,
            "clear_layout"
        );
        // The chunks the cleared layout kept, given back; a second trim has nothing to give.
        let trim = |change: &mut Change<'_>| {
            let mut limit = u64::MAX;
            change
                .trim(
                    &graph,
                    0,
                    ColumnTrim::Walk,
                    (&mut limit, &mut RoomToFree::default()),
                )
                .map(drop)
        };
        assert_eq!(counted(&stores, trim)?, 1, "trim");
        assert_eq!(counted(&stores, trim)?, 0, "trim with nothing to give");
        assert_eq!(
            counted(&stores, |change| change.reserve(one, &[], 8, 0))?,
            1,
            "reserve"
        );
        // The operations that only read: not counted.
        assert_eq!(
            counted(&stores, |change| {
                change.rows_of(two)?;
                change.rows_in_order(two, &mut |_, _| {})
            })?,
            0
        );
        Ok(())
    }
}
