//! The world: an owned value, without global state, movable into a batch of steps; and its
//! storage, held once per world in shared possession (form B, docs/design/ecs.md §3.9).
//!
//! The storage of a world (`WorldCells`) is infrastructure, not data of the game: one per
//! world, made with it, given back with it. It leaves the crate only as a `StorageShare`, an
//! opaque type without `Clone` that exposes the checked borrows and never the shared pointer;
//! a share is taken only through a `StorageBinding`, out of a step, when a graph is bound.
//! `world.status` counts the live shares and says whether a binding is open (DEC-115).
//!
//! The methods of `&mut World` are those of an exclusive node: each takes, in exclusive mode
//! and without waiting, every cell it touches. At a barrier nothing else runs and they always
//! succeed; otherwise they return `Busy`, a defect of ordering, never a race. Each checks
//! what it needs before it changes anything, so that it never stops half done.

use core::any::Any;
use core::mem;
use core::ops::Deref;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use atomic_refcell::{AtomicRef, AtomicRefCell, AtomicRefMut};
use t3dd_alloc::{TrimReport, TrimScope, declare_account};
use t3dd_base::StableId;
use t3dd_collections::BitSet;
use t3dd_reflect::{Reflect, Reflected, value_as};

use crate::entity::EntityHandle;
use crate::entity::bundle::{BundleVisitor, ComponentBundle};
use crate::entity::keyed::KeyedColumn;
use crate::entity::observer::{AppliedFrom, StructureKind, StructureObserver, StructureRecord};
use crate::entity::pairs::{Linked, PairColumn};
use crate::entity::table::{EntityTable, Location};
use crate::identity::StableIdentity;
use crate::identity::stable_index::StableIndex;
use crate::registry::archetype::{ArchetypeGraph, EMPTY_ARCHETYPE};
use crate::registry::decl::{BundleValue, Component, ComponentDecl, OnTargetDestroyed, Storage};
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::registry::rules::EcsRules;
use crate::registry::{ArchetypeId, ComponentKey};
use crate::storage::{BlockIndex, RowAt, StoreGuard, Stores};

/// The memory account of the data of the components: the chunks of the columns and the pages
/// of the keyed stores and of the links. Also the owner of what the world gives back at
/// `trim`, in the report.
pub const STORAGE_ACCOUNT: &str = "ecs.storage";

/// The memory account of the blocks of the table of the entities.
pub const ENTITIES_ACCOUNT: &str = "ecs.entities";

/// The owner of the memory the world gives back at `trim`, in the report.
const TRIM_OWNER: &str = STORAGE_ACCOUNT;

/// The counter of the identities of the worlds of the process: the only counter of the
/// process in this crate, an identifier, not a state of the game. It starts at 1, without code
/// before `main`, and never comes back to a value (2⁶⁴ reservations).
static NEXT_WORLD_ID: AtomicU64 = AtomicU64::new(1);

/// The identity of a world: a graph is compiled for one world, and its nodes compare it with
/// the binding they are bound with.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct WorldId(u64);

impl WorldId {
    /// Reserves an identity, out of any world, without waiting: one relaxed operation on the
    /// counter of the process. Two engines of one process never share an identity.
    pub fn reserve() -> ReservedWorldId {
        ReservedWorldId(Self(NEXT_WORLD_ID.fetch_add(1, Ordering::Relaxed)))
    }

    /// The number of the identity.
    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// An identity reserved for one world: neither `Clone` nor `Copy`, consumed by the creation
/// of its world, so that an identity serves one world only. Unused, it has nothing to give
/// back.
#[derive(Debug)]
pub struct ReservedWorldId(WorldId);

impl ReservedWorldId {
    /// The identity, which the compilation of the graphs of the world gives to each node.
    pub fn id(&self) -> WorldId {
        self.0
    }
}

/// A keyed store, borrowed without waiting.
pub(crate) type KeyedCell = AtomicRefCell<Box<dyn KeyedColumn>>;

/// A store of pairs, borrowed without waiting.
pub(crate) type PairCell = AtomicRefCell<Box<dyn PairColumn>>;

/// The storage of a world, held by the world and by the nodes bound to it.
pub(crate) struct WorldCells {
    pub(crate) id: WorldId,
    pub(crate) types: FrozenTypes,
    pub(crate) rules: EcsRules,
    pub(crate) stores: Stores,
    pub(crate) keyed: Box<[Option<KeyedCell>]>,
    pub(crate) pairs: Box<[Option<PairCell>]>,
    pub(crate) entities: AtomicRefCell<EntityTable>,
    pub(crate) archetypes: AtomicRefCell<ArchetypeGraph>,
    pub(crate) stable_index: AtomicRefCell<StableIndex>,
    /// The key of `StableIdentity` in this build.
    pub(crate) stable_key: Option<ComponentKey>,
    /// The types of links, in the order of their stable names: the order of the cleaning.
    pub(crate) relations_by_name: Box<[ComponentKey]>,
    /// The order of the entities with an identity, kept between two fingerprints.
    pub(crate) identity_order: AtomicRefCell<Vec<(StableId, EntityHandle)>>,
    shares: AtomicU32,
    bindings: AtomicU32,
}

impl WorldCells {
    /// The table of the entities, exclusive.
    pub(crate) fn entities_mut(&self) -> Result<AtomicRefMut<'_, EntityTable>, EcsError> {
        self.entities.try_borrow_mut().map_err(|_| EcsError::Busy)
    }

    /// The table of the entities, shared.
    pub(crate) fn entities(&self) -> Result<AtomicRef<'_, EntityTable>, EcsError> {
        self.entities.try_borrow().map_err(|_| EcsError::Busy)
    }

    /// The graph of the archetypes, exclusive.
    pub(crate) fn archetypes_mut(&self) -> Result<AtomicRefMut<'_, ArchetypeGraph>, EcsError> {
        self.archetypes.try_borrow_mut().map_err(|_| EcsError::Busy)
    }

    /// The graph of the archetypes, shared.
    pub(crate) fn archetypes(&self) -> Result<AtomicRef<'_, ArchetypeGraph>, EcsError> {
        self.archetypes.try_borrow().map_err(|_| EcsError::Busy)
    }

    /// The index of the stable identities, exclusive.
    pub(crate) fn index_mut(&self) -> Result<AtomicRefMut<'_, StableIndex>, EcsError> {
        self.stable_index
            .try_borrow_mut()
            .map_err(|_| EcsError::Busy)
    }

    /// The index of the stable identities, shared.
    pub(crate) fn index(&self) -> Result<AtomicRef<'_, StableIndex>, EcsError> {
        self.stable_index.try_borrow().map_err(|_| EcsError::Busy)
    }

    /// The keyed store of `key`.
    pub(crate) fn keyed(
        &self,
        key: ComponentKey,
    ) -> Result<&AtomicRefCell<Box<dyn KeyedColumn>>, EcsError> {
        self.keyed
            .get(key.index())
            .and_then(Option::as_ref)
            .ok_or(EcsError::NoComponent)
    }

    /// The store of pairs of `key`.
    pub(crate) fn pairs(
        &self,
        key: ComponentKey,
    ) -> Result<&AtomicRefCell<Box<dyn PairColumn>>, EcsError> {
        self.pairs
            .get(key.index())
            .and_then(Option::as_ref)
            .ok_or(EcsError::NotRelation)
    }

    /// Every keyed store.
    pub(crate) fn keyed_stores(
        &self,
    ) -> impl Iterator<Item = (ComponentKey, &AtomicRefCell<Box<dyn KeyedColumn>>)> {
        self.keyed.iter().enumerate().filter_map(|(at, cell)| {
            let key = ComponentKey(u16::try_from(at).ok()?);
            cell.as_ref().map(|cell| (key, cell))
        })
    }
}

/// The world: the entities of a game while it runs, their components and their identities.
/// An owned value (`Send`), movable into a batch of steps, without any global state; the
/// worlds of a process share nothing.
pub struct World {
    pub(crate) cells: Arc<WorldCells>,
    observers: Vec<Box<dyn StructureObserver>>,
    /// Whether a step is open: shares are refused inside one.
    pub(crate) step_open: bool,
    identities_refused: u64,
    trim_kept_bytes: u64,
    /// The types met in the bundle being walked, to refuse one given twice.
    seen: BitSet,
    /// The entities a destruction destroys in cascade, and those already destroyed.
    cascade: Vec<EntityHandle>,
    cascade_seen: BitSet,
    /// The sources of a target being destroyed, for the cleaning of its links.
    sources: Vec<EntityHandle>,
}

/// Where an entity is: its archetype, its chunk and its row in the chunk.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EntityPlace {
    /// The archetype.
    pub archetype: ArchetypeId,
    /// The chunk of its row.
    pub block: BlockIndex,
    /// Its row in the chunk.
    pub row_in_block: u32,
    /// The rank of its row in the archetype (groups by key, then rank in the group): the same
    /// for any size of chunk.
    pub rank: u32,
}

/// What `world.status` reads of the world.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WorldStatus {
    /// The identity of the world.
    pub world: WorldId,
    /// The live entities.
    pub entities: u32,
    /// The handles reserved, their entity not created yet.
    pub reserved: u32,
    /// The archetypes.
    pub archetypes: u32,
    /// The chunks, used or kept in reserve.
    pub chunks: u64,
    /// The bytes the world holds (chunks, entities, keyed stores, links, index).
    pub resident_bytes: u64,
    /// The target size of a chunk (`ecs.chunk.target_bytes`).
    pub chunk_target_bytes: u32,
    /// Whether the chunk rule read the first-level cache; false when it took
    /// `L1D_UNKNOWN_BYTES` (said in the journal too).
    pub chunk_rule_read_the_cache: bool,
    /// The stable identities indexed.
    pub identities: u64,
    /// The identities refused since the world was made.
    pub identities_refused: u64,
    /// The shares of the storage held by nodes (`storage_shares`).
    pub storage_shares: u32,
    /// Whether a binding of the storage is open (`storage_binding_open`, 0 or 1).
    pub storage_binding_open: u32,
    /// The bytes the world still held after the last `trim` where the memory of this target
    /// never returns to the system: the reserve kept, at most the budget once passed; 0 where
    /// memory returns.
    pub trim_kept_bytes: u64,
    /// The values of the keyed stores.
    pub keyed_values: u64,
    /// The pairs of the links between entities.
    pub links: u64,
}

/// A value of the world read through the reflection, borrowed while it lives. Its store is
/// held in exclusive mode: a read of an exclusive node or a tool, not of a task.
pub struct BorrowedValue<'w> {
    value: BorrowedForm<'w>,
}

/// Where a borrowed value lives.
enum BorrowedForm<'w> {
    /// In a store of the world.
    Stored(AtomicRefMut<'w, dyn Reflect>),
    /// A marker without a column: its starting value, made for the read.
    Made(Box<dyn Reflect>),
}

impl Deref for BorrowedValue<'_> {
    type Target = dyn Reflect;

    fn deref(&self) -> &Self::Target {
        match &self.value {
            BorrowedForm::Stored(value) => &**value,
            BorrowedForm::Made(value) => &**value,
        }
    }
}

impl core::fmt::Debug for BorrowedValue<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "BorrowedValue({})", self.type_desc().stable_name)
    }
}

impl World {
    /// A world of the types `types`, made with `rules`, of a new identity.
    pub fn new(types: &FrozenTypes, rules: &EcsRules) -> Result<Self, EcsError> {
        Self::with_reserved_id(WorldId::reserve(), types, rules)
    }

    /// A world of the identity reserved `id`, consumed: a world whose graphs were compiled
    /// before it was made. Every value of `rules` is held within the bounds of its setting.
    pub fn with_reserved_id(
        id: ReservedWorldId,
        types: &FrozenTypes,
        rules: &EcsRules,
    ) -> Result<Self, EcsError> {
        let rules = rules.bounded();
        if !rules.chunk_rule_read_the_cache() {
            t3dd_journal::journal!(
                warn,
                "ecs",
                "the first-level data cache of the frame workers is unknown: chunks aim at {} bytes, from the fallback of {} bytes",
                rules.chunk_target_bytes,
                crate::registry::rules::L1D_UNKNOWN_BYTES
            );
        }
        let page_bytes = rules.facts.page_bytes;
        let storage_account = declare_account(STORAGE_ACCOUNT).map_err(|_| EcsError::Full)?;
        let entities_account = declare_account(ENTITIES_ACCOUNT).map_err(|_| EcsError::Full)?;
        let mut keyed = Vec::with_capacity(types.len());
        let mut pairs = Vec::with_capacity(types.len());
        let mut relations = Vec::new();
        for key in types.keys() {
            let decl = types.decl(key)?;
            let is_relation = decl.relation.is_some();
            keyed.push(
                (matches!(decl.storage, Storage::Keyed) && !is_relation)
                    .then(|| AtomicRefCell::new((decl.ops().keyed)(page_bytes, storage_account))),
            );
            pairs.push(
                is_relation
                    .then(|| AtomicRefCell::new((decl.ops().pairs)(page_bytes, storage_account))),
            );
            if is_relation {
                relations.push(key);
            }
        }
        relations.sort_unstable_by_key(|key| types.name_of(*key));
        let stores = Stores::new(types, storage_account)?;
        let archetypes = ArchetypeGraph::new(types, &rules)?;
        let empty = archetypes.get(EMPTY_ARCHETYPE)?;
        stores.create_archetype(EMPTY_ARCHETYPE, empty.columns(), empty.rows_per_chunk())?;
        let cells = WorldCells {
            id: id.0,
            types: types.clone(),
            rules,
            stores,
            keyed: keyed.into_boxed_slice(),
            pairs: pairs.into_boxed_slice(),
            entities: AtomicRefCell::new(EntityTable::new(
                rules.entity_max,
                rules.entity_block_entries,
                entities_account,
            )),
            archetypes: AtomicRefCell::new(archetypes),
            stable_index: AtomicRefCell::new(StableIndex::default()),
            stable_key: types.key_of::<StableIdentity>(),
            relations_by_name: relations.into_boxed_slice(),
            identity_order: AtomicRefCell::new(Vec::new()),
            shares: AtomicU32::new(0),
            bindings: AtomicU32::new(0),
        };
        Ok(Self {
            cells: Arc::new(cells),
            observers: Vec::new(),
            step_open: false,
            identities_refused: 0,
            trim_kept_bytes: 0,
            seen: BitSet::with_capacity(types.len()),
            cascade: Vec::new(),
            cascade_seen: BitSet::default(),
            sources: Vec::new(),
        })
    }

    /// The identity of the world.
    pub fn id(&self) -> WorldId {
        self.cells.id
    }

    /// The types of the world.
    pub fn types(&self) -> &FrozenTypes {
        &self.cells.types
    }

    /// The values the world was made with, within their bounds.
    pub fn rules(&self) -> &EcsRules {
        &self.cells.rules
    }

    /// The key of the type named `stable_name` (or by a former name); `ModuleAbsent` with the
    /// module its prefix names when that module declared nothing here.
    pub fn type_by_name(&self, stable_name: &str) -> Result<ComponentKey, EcsError> {
        self.cells.types.type_by_name(stable_name)
    }

    /// Registers an observer of the structure, called after the observers already registered.
    pub fn add_structure_observer(&mut self, observer: Box<dyn StructureObserver>) {
        self.observers.push(observer);
    }

    /// Calls the observers with the records of one application.
    fn notify(&mut self, records: &[StructureRecord], from: AppliedFrom) {
        if self.observers.is_empty() {
            return;
        }
        let mut observers = mem::take(&mut self.observers);
        for observer in &mut observers {
            observer.applied(self, records, &from);
        }
        observers.append(&mut self.observers);
        self.observers = observers;
    }

    /// The binding of the storage, taken out of a step, in the service batch, when a graph is
    /// bound: each node that reaches the storage takes its share from it. `ShareInStep` inside
    /// a step.
    pub fn storage_binding(&self) -> Result<StorageBinding, EcsError> {
        if self.step_open {
            return Err(EcsError::ShareInStep);
        }
        self.cells.bindings.fetch_add(1, Ordering::Relaxed);
        Ok(StorageBinding {
            cells: Arc::clone(&self.cells),
        })
    }

    /// Creates an entity of the components of `values`, at once: an exclusive node, a loader,
    /// a tool or a test. Returns its handle, taken from the free list, then at the end of the
    /// table.
    pub fn create_now(
        &mut self,
        values: &mut dyn ComponentBundle,
    ) -> Result<EntityHandle, EcsError> {
        self.create(None, values)
    }

    /// Creates the entity of the handle reserved `reserved` (`reserve_entities`), of the
    /// components of `values`, at once. `Stale` when the handle is not reserved.
    pub fn create_reserved_now(
        &mut self,
        reserved: EntityHandle,
        values: &mut dyn ComponentBundle,
    ) -> Result<EntityHandle, EcsError> {
        self.create(Some(reserved), values)
    }

    /// Creates an entity, of a reserved handle or of a new one.
    fn create(
        &mut self,
        reserved: Option<EntityHandle>,
        values: &mut dyn ComponentBundle,
    ) -> Result<EntityHandle, EcsError> {
        let handle = {
            let Self { cells, seen, .. } = self;
            let cells: &WorldCells = cells;
            let mut archetypes = cells.archetypes_mut()?;
            seen.clear();
            let mut check = CheckValues {
                cells,
                graph: &mut archetypes,
                seen,
                archetype: EMPTY_ARCHETYPE,
                group: 0,
                identity: None,
                error: None,
            };
            values.visit(&mut check);
            if let Some(error) = check.error {
                return Err(error);
            }
            let (archetype, group, identity) = (check.archetype, check.group, check.identity);
            let columns = archetypes.get(archetype)?.columns();
            cells.stores.check_free(columns)?;
            let mut index = cells.index_mut()?;
            if let Some(id) = identity {
                index.check_free(id, EntityHandle::DANGLING)?;
            }
            let mut entities = cells.entities_mut()?;
            let handle = match reserved {
                Some(handle) => match entities.locate(handle) {
                    Err(EcsError::Reserved) => handle,
                    _ => return Err(EcsError::Stale),
                },
                None => entities.reserve()?,
            };
            let row = match cells.stores.allocate_row(archetype, columns, group, handle) {
                Ok(row) => row,
                Err(error) => {
                    if reserved.is_none() {
                        entities.release(handle)?;
                    }
                    return Err(error);
                }
            };
            let mut push = PushValues {
                cells,
                archetype,
                row,
                entity: handle,
                error: None,
            };
            values.visit(&mut push);
            entities.place_reserved(handle, Location { archetype, row })?;
            if let Some(error) = push.error {
                return Err(error);
            }
            if let Some(id) = identity {
                index.insert(id, handle)?;
            }
            handle
        };
        self.notify(
            &[StructureRecord::new(handle, None, StructureKind::Create, 0)],
            AppliedFrom::Immediate,
        );
        Ok(handle)
    }

    /// Reserves `out.len()` handles in one go, in an order that depends only on the state of
    /// the table (the free list, then the end of the table): the same from one run to the
    /// next. The handles are real; a read by one is `Reserved` until its entity is created
    /// (`create_reserved_now`), and no query sees it. No allocation while the table has room.
    pub fn reserve_entities(&mut self, out: &mut [EntityHandle]) -> Result<(), EcsError> {
        let mut entities = self.cells.entities_mut()?;
        for at in 0..out.len() {
            match entities.reserve() {
                Ok(handle) => {
                    if let Some(slot) = out.get_mut(at) {
                        *slot = handle;
                    }
                }
                Err(error) => {
                    for handle in out.iter().take(at) {
                        entities.release(*handle)?;
                    }
                    return Err(error);
                }
            }
        }
        Ok(())
    }

    /// Gives back the reserved handles of `handles` whose entity was not created (a cancelled
    /// load): their generation moves on, so that a handle kept by mistake is stale. The others
    /// are left as they are; returns how many were given back.
    pub fn cancel_reserved(&mut self, handles: &[EntityHandle]) -> Result<u32, EcsError> {
        let mut entities = self.cells.entities_mut()?;
        let mut given_back = 0;
        for &handle in handles {
            if entities.locate(handle) == Err(EcsError::Reserved) {
                entities.release(handle)?;
                given_back += 1;
            }
        }
        Ok(given_back)
    }

    /// Whether `entity` is a live entity of the world.
    pub fn contains(&self, entity: EntityHandle) -> bool {
        self.cells
            .entities()
            .is_ok_and(|entities| entities.locate(entity).is_ok())
    }

    /// Where `entity` is: `Stale` or `Reserved` when it is not live.
    pub fn place(&self, entity: EntityHandle) -> Result<EntityPlace, EcsError> {
        let location = self.cells.entities()?.locate(entity)?;
        let (block, row_in_block) = self
            .cells
            .stores
            .block_of(location.archetype, location.row)?;
        Ok(EntityPlace {
            archetype: location.archetype,
            block,
            row_in_block,
            rank: self
                .cells
                .stores
                .rank_of(location.archetype, location.row)?,
        })
    }

    /// Whether the live entity `entity` has the type `key` (a dense, keyed or marker type; for
    /// a link, whether it is the source of one).
    pub fn has(&self, entity: EntityHandle, key: ComponentKey) -> Result<bool, EcsError> {
        let location = self.cells.entities()?.locate(entity)?;
        let decl = self.cells.types.decl(key)?;
        if let Some(_relation) = decl.relation {
            let mut any = false;
            self.cells
                .pairs(key)?
                .try_borrow()
                .map_err(|_| EcsError::Busy)?
                .targets_of(entity, &mut |_, _| any = true);
            return Ok(any);
        }
        match decl.storage {
            Storage::Dense => Ok(self.cells.archetypes()?.get(location.archetype)?.has(key)),
            Storage::Keyed => Ok(self
                .cells
                .keyed(key)?
                .try_borrow()
                .map_err(|_| EcsError::Busy)?
                .value(entity)
                .is_some()),
        }
    }

    /// Gives `entity` the component `value` of type `T`, at once; a component it already has
    /// is replaced.
    pub fn insert_now<T: Component>(
        &mut self,
        entity: EntityHandle,
        value: T,
    ) -> Result<(), EcsError> {
        let key = self
            .cells
            .types
            .key_of::<T>()
            .ok_or(EcsError::UnknownType)?;
        let mut value = Some(value);
        self.insert(entity, key, BundleValue::Moved(&mut value))
    }

    /// Gives `entity` the component of type `key` made from `value` (of the type, or of the
    /// carrier of its kind), its bounds checked: the value is built from the starting value of
    /// the type, then filled field by field. A component it already has is replaced.
    pub fn insert_reflected(
        &mut self,
        entity: EntityHandle,
        key: ComponentKey,
        value: &dyn Reflect,
    ) -> Result<(), EcsError> {
        self.insert(entity, key, BundleValue::Reflected(value))
    }

    /// Gives `entity` the component of `key` from `source`.
    fn insert(
        &mut self,
        entity: EntityHandle,
        key: ComponentKey,
        source: BundleValue<'_>,
    ) -> Result<(), EcsError> {
        let added = {
            let cells: &WorldCells = &self.cells;
            let decl = cells.types.decl(key)?;
            if decl.relation.is_some() {
                return Err(EcsError::WrongType);
            }
            let location = cells.entities()?.locate(entity)?;
            let identity = if Some(key) == cells.stable_key {
                Some(identity_of(&source)?)
            } else {
                None
            };
            let mut index = cells.index_mut()?;
            if let Some(id) = identity {
                index.check_free(id, entity)?;
            }
            let previous_identity = match identity {
                Some(_) => self.identity_of_entity(entity)?,
                None => None,
            };
            let cells: &WorldCells = &self.cells;
            let added = match decl.storage {
                Storage::Keyed => {
                    let replaced = cells
                        .keyed(key)?
                        .try_borrow_mut()
                        .map_err(|_| EcsError::Busy)?
                        .insert(entity, source)?;
                    !replaced
                }
                Storage::Dense => insert_dense(cells, entity, location, key, decl, source)?,
            };
            if let Some(id) = identity {
                if let Some(previous) = previous_identity {
                    index.remove(previous, entity);
                }
                index.insert(id, entity)?;
            }
            added
        };
        if added {
            self.notify(
                &[StructureRecord::new(
                    entity,
                    Some(key),
                    StructureKind::Add,
                    0,
                )],
                AppliedFrom::Immediate,
            );
        }
        Ok(())
    }

    /// The stable identity `entity` holds, read in its column.
    fn identity_of_entity(&self, entity: EntityHandle) -> Result<Option<StableId>, EcsError> {
        let Some(key) = self.cells.stable_key else {
            return Ok(None);
        };
        let location = self.cells.entities()?.locate(entity)?;
        if !self.cells.archetypes()?.get(location.archetype)?.has(key) {
            return Ok(None);
        }
        let mut found = None;
        self.cells
            .stores
            .read(key, location.archetype, location.row, &mut |value| {
                found = value_as::<StableIdentity>(value).map(|identity| identity.0);
            })?;
        Ok(found)
    }

    /// Removes the component of type `key` from `entity`, at once. `NoComponent` when it has
    /// none; a link is undone by `unrelate_now`.
    pub fn remove_now(&mut self, entity: EntityHandle, key: ComponentKey) -> Result<(), EcsError> {
        {
            let decl = self.cells.types.decl(key)?;
            if decl.relation.is_some() {
                return Err(EcsError::WrongType);
            }
            let previous_identity = if Some(key) == self.cells.stable_key {
                self.identity_of_entity(entity)?
            } else {
                None
            };
            let cells: &WorldCells = &self.cells;
            let location = cells.entities()?.locate(entity)?;
            match decl.storage {
                Storage::Keyed => {
                    let removed = cells
                        .keyed(key)?
                        .try_borrow_mut()
                        .map_err(|_| EcsError::Busy)?
                        .remove(entity);
                    if !removed {
                        return Err(EcsError::NoComponent);
                    }
                }
                Storage::Dense => remove_dense(cells, entity, location, key)?,
            }
            if let Some(previous) = previous_identity {
                cells.index_mut()?.remove(previous, entity);
            }
        }
        self.notify(
            &[StructureRecord::new(
                entity,
                Some(key),
                StructureKind::Remove,
                0,
            )],
            AppliedFrom::Immediate,
        );
        Ok(())
    }

    /// Destroys `entity` at once: its generation moves on, so that any handle kept reads
    /// `Stale`. Its links are cleaned, type of link by type of link in the order of their
    /// stable names: the pairs it is the source of are removed; the pairs that target it
    /// follow the rule of their type (removed, kept dangling, or their source destroyed in
    /// cascade, each entity once).
    pub fn destroy_now(&mut self, entity: EntityHandle) -> Result<(), EcsError> {
        self.cells.entities()?.locate(entity)?;
        self.cascade.clear();
        self.cascade.push(entity);
        let mut next = 0;
        let mut outcome = Ok(());
        while let Some(&doomed) = self.cascade.get(next) {
            next += 1;
            let index = usize::try_from(doomed.raw().index()).unwrap_or(usize::MAX);
            if self.cascade_seen.contains(index) || !self.contains(doomed) {
                continue;
            }
            self.cascade_seen.insert(index);
            if let Err(error) = self.destroy_one(doomed) {
                outcome = Err(error);
                break;
            }
            self.notify(
                &[StructureRecord::new(
                    doomed,
                    None,
                    StructureKind::Destroy,
                    0,
                )],
                AppliedFrom::Immediate,
            );
        }
        // Only the bits set are cleared: the set keeps its room, and clearing it costs the
        // cascade, never the size of the table.
        for doomed in &self.cascade {
            self.cascade_seen
                .remove(usize::try_from(doomed.raw().index()).unwrap_or(usize::MAX));
        }
        self.cascade.clear();
        outcome
    }

    /// Destroys one entity; the sources its links destroy in cascade are pushed on the list.
    fn destroy_one(&mut self, entity: EntityHandle) -> Result<(), EcsError> {
        let Self {
            cells,
            cascade,
            sources,
            ..
        } = self;
        let cells: &WorldCells = cells;
        let location = cells.entities()?.locate(entity)?;
        let archetypes = cells.archetypes()?;
        let columns = archetypes.get(location.archetype)?.columns();
        // Everything this destruction touches is free before anything changes.
        cells.stores.check_free(columns)?;
        for (_, keyed) in cells.keyed_stores() {
            drop(keyed.try_borrow_mut().map_err(|_| EcsError::Busy)?);
        }
        for pairs in cells.pairs.iter().flatten() {
            drop(pairs.try_borrow_mut().map_err(|_| EcsError::Busy)?);
        }
        drop(cells.index_mut()?);
        drop(cells.entities_mut()?);
        for &relation in cells.relations_by_name.iter() {
            let decl = cells.types.decl(relation)?;
            let mut pairs = cells
                .pairs(relation)?
                .try_borrow_mut()
                .map_err(|_| EcsError::Busy)?;
            pairs.unlink_source(entity);
            sources.clear();
            pairs.sources_of(entity, &mut |source, _| sources.push(source));
            let rule = decl.relation.map_or(OnTargetDestroyed::Remove, |relation| {
                relation.on_target_destroyed
            });
            for &source in sources.iter() {
                match rule {
                    OnTargetDestroyed::Remove => {
                        pairs.unlink(source, entity);
                    }
                    OnTargetDestroyed::KeepDangling => {
                        pairs.dangle(source, entity);
                    }
                    OnTargetDestroyed::DestroySource => {
                        pairs.unlink(source, entity);
                        cascade.push(source);
                    }
                }
            }
        }
        for (_, keyed) in cells.keyed_stores() {
            keyed
                .try_borrow_mut()
                .map_err(|_| EcsError::Busy)?
                .remove(entity);
        }
        if let Some(stable_key) = cells.stable_key {
            let mut identity = None;
            if columns.contains(&stable_key) {
                cells
                    .stores
                    .read(stable_key, location.archetype, location.row, &mut |value| {
                        identity = value_as::<StableIdentity>(value).map(|identity| identity.0);
                    })?;
            }
            if let Some(id) = identity {
                cells.index_mut()?.remove(id, entity);
            }
        }
        let mut entities = cells.entities_mut()?;
        let moved = cells
            .stores
            .swap_remove(location.archetype, columns, location.row)?;
        if let Some(moved) = moved {
            entities.relocate(
                moved.entity,
                Location {
                    archetype: location.archetype,
                    row: moved.to,
                },
            )?;
        }
        entities.release(entity)
    }

    /// The component of type `key` of `entity`, read through the reflection. Its store is held
    /// in exclusive mode while the value lives.
    pub fn read_reflected(
        &self,
        entity: EntityHandle,
        key: ComponentKey,
    ) -> Result<BorrowedValue<'_>, EcsError> {
        let cells: &WorldCells = &self.cells;
        let location = cells.entities()?.locate(entity)?;
        let decl = cells.types.decl(key)?;
        if decl.relation.is_some() {
            return Err(EcsError::WrongType);
        }
        let value = match decl.storage {
            Storage::Keyed => {
                let store = cells
                    .keyed(key)?
                    .try_borrow_mut()
                    .map_err(|_| EcsError::Busy)?;
                BorrowedForm::Stored(
                    AtomicRefMut::filter_map(store, |store| store.value_mut(entity))
                        .ok_or(EcsError::NoComponent)?,
                )
            }
            Storage::Dense => {
                if !cells.archetypes()?.get(location.archetype)?.has(key) {
                    return Err(EcsError::NoComponent);
                }
                if cells.stores.has_store(key) {
                    BorrowedForm::Stored(cells.stores.value(
                        key,
                        location.archetype,
                        location.row,
                    )?)
                } else {
                    let made = decl.desc.default_value.ok_or(EcsError::NoComponent)?;
                    BorrowedForm::Made(made())
                }
            }
        };
        Ok(BorrowedValue { value })
    }

    /// Whether the switch of the component `key` of `entity` is on.
    pub fn is_enabled(&self, entity: EntityHandle, key: ComponentKey) -> Result<bool, EcsError> {
        let location = self.cells.entities()?.locate(entity)?;
        if !self.cells.types.decl(key)?.toggle {
            return Err(EcsError::NotToggle);
        }
        self.cells
            .stores
            .switch(key, location.archetype, location.row)
    }

    /// Sets the switch of the component `key` of `entity`, at once, without moving anything;
    /// returns whether it changed.
    pub fn set_enabled_now(
        &mut self,
        entity: EntityHandle,
        key: ComponentKey,
        on: bool,
    ) -> Result<bool, EcsError> {
        let location = self.cells.entities()?.locate(entity)?;
        if !self.cells.types.decl(key)?.toggle {
            return Err(EcsError::NotToggle);
        }
        self.cells
            .stores
            .set_switch(key, location.archetype, location.row, on)
    }

    /// The entity that holds the stable identity `id`.
    pub fn find_stable(&self, id: StableId) -> Option<EntityHandle> {
        self.cells.index().ok().and_then(|index| index.find(id))
    }

    /// Links `source` to `target` by the type of link `relation`, with `payload` (of the type
    /// of the link, or of the carrier of its kind), at once. For a type of one target, the
    /// pair of `source` to another target is replaced.
    pub fn relate_now(
        &mut self,
        relation: ComponentKey,
        source: EntityHandle,
        target: EntityHandle,
        payload: &dyn Reflect,
    ) -> Result<(), EcsError> {
        let replaced = {
            let cells: &WorldCells = &self.cells;
            let decl = cells.types.decl(relation)?;
            let link = decl.relation.ok_or(EcsError::NotRelation)?;
            {
                let entities = cells.entities()?;
                entities.locate(source)?;
                entities.locate(target)?;
            }
            let mut pairs = cells
                .pairs(relation)?
                .try_borrow_mut()
                .map_err(|_| EcsError::Busy)?;
            pairs.link(
                source,
                target,
                BundleValue::Reflected(payload),
                link.targets,
                decl.ops().order_of,
            )?
        };
        if let Linked::ReplacedTarget(old) = replaced {
            self.notify(
                &link_records(source, old, relation, StructureKind::Unrelate),
                AppliedFrom::Immediate,
            );
        }
        if replaced != Linked::Replaced {
            self.notify(
                &link_records(source, target, relation, StructureKind::Relate),
                AppliedFrom::Immediate,
            );
        }
        Ok(())
    }

    /// Undoes the link of `source` to `target` by the type `relation`, at once; returns whether
    /// they were linked.
    pub fn unrelate_now(
        &mut self,
        relation: ComponentKey,
        source: EntityHandle,
        target: EntityHandle,
    ) -> Result<bool, EcsError> {
        let unlinked = self
            .cells
            .pairs(relation)?
            .try_borrow_mut()
            .map_err(|_| EcsError::Busy)?
            .unlink(source, target);
        if unlinked {
            self.notify(
                &link_records(source, target, relation, StructureKind::Unrelate),
                AppliedFrom::Immediate,
            );
        }
        Ok(unlinked)
    }

    /// Calls `f` with each target of `source` by the type `relation`, and its payload, in the
    /// order of the links. No allocation.
    pub fn for_each_target(
        &self,
        relation: ComponentKey,
        source: EntityHandle,
        f: &mut dyn FnMut(EntityHandle, &dyn Reflect),
    ) -> Result<(), EcsError> {
        self.cells
            .pairs(relation)?
            .try_borrow()
            .map_err(|_| EcsError::Busy)?
            .targets_of(source, f);
        Ok(())
    }

    /// Calls `f` with each source that targets `target` by the type `relation` (the inverse
    /// index), and its payload, in the order of the ring: the order of the links, or of the key
    /// of the payload for an ordered link. No allocation.
    pub fn for_each_source(
        &self,
        relation: ComponentKey,
        target: EntityHandle,
        f: &mut dyn FnMut(EntityHandle, &dyn Reflect),
    ) -> Result<(), EcsError> {
        self.cells
            .pairs(relation)?
            .try_borrow()
            .map_err(|_| EcsError::Busy)?
            .sources_of(target, f);
        Ok(())
    }

    /// Makes room for `rows` more entities of the dense types `keys` (their archetype found or
    /// made), in whole chunks kept in reserve: a loader before its batch, so that the batch
    /// makes no chunk. Out of a frame.
    pub fn reserve_rows(&mut self, keys: &[ComponentKey], rows: u32) -> Result<(), EcsError> {
        let cells: &WorldCells = &self.cells;
        let mut archetypes = cells.archetypes_mut()?;
        let mut archetype = EMPTY_ARCHETYPE;
        for &key in keys {
            let decl = cells.types.decl(key)?;
            if !decl.in_archetype() {
                return Err(EcsError::WrongType);
            }
            archetype = step_archetype(cells, &mut archetypes, archetype, key, true)?;
        }
        let columns = archetypes.get(archetype)?.columns();
        cells.stores.reserve(archetype, columns, rows)
    }

    /// What the world gives back at the step `trim` (S5): the emptied chunks of each column
    /// past `ecs.chunk.spare_per_column`, the empty pages of the keyed stores and of the links,
    /// and the spare room of what the world keeps between two calls. Where memory never
    /// returns to the system (`memory.returns_to_system` false), the reserve is kept and only
    /// what passes the memory budget is given back: giving more would return nothing.
    pub fn trim(&mut self, scope: TrimScope, report: &mut TrimReport) -> Result<(), EcsError> {
        let facts = self.cells.rules.facts;
        let resident = self.resident_bytes();
        // What may be given back: everything where memory returns, only the bytes past the
        // budget where it never does.
        let mut limit = if facts.returns_to_system {
            u64::MAX
        } else {
            resident.saturating_sub(facts.memory_budget_bytes)
        };
        let mut given_back = 0_u64;
        if scope.covers_pools() && limit > 0 {
            given_back = given_back.saturating_add(self.trim_stores(&mut limit)?);
        }
        if scope.covers_buffers() && limit > 0 {
            given_back = given_back.saturating_add(self.trim_buffers()?);
        }
        self.trim_kept_bytes = if facts.returns_to_system {
            0
        } else {
            self.resident_bytes()
        };
        report.record(TRIM_OWNER, given_back);
        Ok(())
    }

    /// Gives back the spare chunks past the reserve of each column, and the empty pages and
    /// spare room of the keyed stores and of the links, until `limit` bytes are given back
    /// (lowered by what is given); returns the bytes given back.
    fn trim_stores(&mut self, limit: &mut u64) -> Result<u64, EcsError> {
        let cells: &WorldCells = &self.cells;
        let archetypes = cells.archetypes()?;
        let mut walk = archetypes
            .iter()
            .map(|(id, archetype)| (id, archetype.columns()));
        let mut given_back =
            cells
                .stores
                .trim(&mut walk, cells.rules.chunk_spare_per_column, limit)?;
        for (_, keyed) in cells.keyed_stores() {
            if *limit == 0 {
                return Ok(given_back);
            }
            let released = keyed.try_borrow_mut().map_err(|_| EcsError::Busy)?.trim();
            *limit = limit.saturating_sub(released);
            given_back = given_back.saturating_add(released);
        }
        for pairs in cells.pairs.iter().flatten() {
            if *limit == 0 {
                return Ok(given_back);
            }
            let released = pairs.try_borrow_mut().map_err(|_| EcsError::Busy)?.trim();
            *limit = limit.saturating_sub(released);
            given_back = given_back.saturating_add(released);
        }
        Ok(given_back)
    }

    /// Gives back the room of what the world keeps between two calls (the lists of a
    /// destruction, the order of the identities); returns the bytes given back.
    fn trim_buffers(&mut self) -> Result<u64, EcsError> {
        let bytes = |capacity: usize, size: usize| {
            u64::try_from(capacity.saturating_mul(size)).unwrap_or(u64::MAX)
        };
        let handle = size_of::<EntityHandle>();
        let mut given_back = bytes(self.cascade.capacity(), handle)
            .saturating_add(bytes(self.sources.capacity(), handle));
        self.cascade = Vec::new();
        self.sources = Vec::new();
        let mut order = self
            .cells
            .identity_order
            .try_borrow_mut()
            .map_err(|_| EcsError::Busy)?;
        given_back = given_back.saturating_add(bytes(
            order.capacity(),
            size_of::<(StableId, EntityHandle)>(),
        ));
        *order = Vec::new();
        Ok(given_back)
    }

    /// The bytes the world holds.
    fn resident_bytes(&self) -> u64 {
        let cells: &WorldCells = &self.cells;
        let mut bytes = cells.stores.resident_bytes();
        bytes = bytes.saturating_add(cells.entities().map_or(0, |entities| entities.bytes()));
        bytes = bytes.saturating_add(cells.index().map_or(0, |index| index.bytes()));
        for (_, keyed) in cells.keyed_stores() {
            bytes = bytes.saturating_add(keyed.try_borrow().map_or(0, |keyed| keyed.bytes()));
        }
        for pairs in cells.pairs.iter().flatten() {
            bytes = bytes.saturating_add(pairs.try_borrow().map_or(0, |pairs| pairs.bytes()));
        }
        bytes
    }

    /// What `world.status` shows of the world.
    pub fn status(&self) -> Result<WorldStatus, EcsError> {
        let cells: &WorldCells = &self.cells;
        let entities = cells.entities()?;
        let archetypes = cells.archetypes()?;
        let mut chunks = 0_u64;
        for (id, _) in archetypes.iter() {
            let count = u64::try_from(cells.stores.chunk_count(id)?).unwrap_or(u64::MAX);
            chunks = chunks.saturating_add(count);
        }
        let mut keyed_values = 0_u64;
        for (_, keyed) in cells.keyed_stores() {
            let count = keyed.try_borrow().map_err(|_| EcsError::Busy)?.len();
            keyed_values = keyed_values.saturating_add(u64::try_from(count).unwrap_or(u64::MAX));
        }
        let mut links = 0_u64;
        for pairs in cells.pairs.iter().flatten() {
            let count = pairs.try_borrow().map_err(|_| EcsError::Busy)?.len();
            links = links.saturating_add(u64::try_from(count).unwrap_or(u64::MAX));
        }
        Ok(WorldStatus {
            world: cells.id,
            entities: entities.live(),
            reserved: entities.reserved(),
            archetypes: u32::try_from(archetypes.len()).unwrap_or(u32::MAX),
            chunks,
            resident_bytes: self.resident_bytes(),
            chunk_target_bytes: cells.rules.chunk_target_bytes,
            chunk_rule_read_the_cache: cells.rules.chunk_rule_read_the_cache(),
            identities: u64::try_from(cells.index()?.len()).unwrap_or(u64::MAX),
            identities_refused: self.identities_refused,
            storage_shares: cells.shares.load(Ordering::Relaxed),
            storage_binding_open: cells.bindings.load(Ordering::Relaxed).min(1),
            trim_kept_bytes: self.trim_kept_bytes,
            keyed_values,
            links,
        })
    }
}

/// The two records of a link made or undone: the source and the type, then the target.
fn link_records(
    source: EntityHandle,
    target: EntityHandle,
    relation: ComponentKey,
    kind: StructureKind,
) -> [StructureRecord; 2] {
    [
        StructureRecord::new(source, Some(relation), kind, 0),
        StructureRecord::new(target, Some(relation), StructureKind::LinkTarget, 0),
    ]
}

/// The stable identity a value of `StableIdentity` holds.
fn identity_of(source: &BundleValue<'_>) -> Result<StableId, EcsError> {
    let identity = match source {
        BundleValue::Moved(any) => any
            .downcast_ref::<Option<StableIdentity>>()
            .and_then(|identity| identity.map(|identity| identity.0)),
        BundleValue::Reflected(value) => {
            <StableIdentity as Reflected>::from_reflected(*value).map(|identity| identity.0)
        }
    };
    identity.ok_or(EcsError::WrongType)
}

/// The archetype reached from `from` by adding or removing `key`, its columns made by the
/// storage when it is new.
fn step_archetype(
    cells: &WorldCells,
    graph: &mut ArchetypeGraph,
    from: ArchetypeId,
    key: ComponentKey,
    add: bool,
) -> Result<ArchetypeId, EcsError> {
    let (to, created) = graph.step(from, key, add, &cells.types, &cells.rules)?;
    if created {
        let archetype = graph.get(to)?;
        cells
            .stores
            .create_archetype(to, archetype.columns(), archetype.rows_per_chunk())?;
    }
    Ok(to)
}

/// The group of a row of the archetype `to`: the value of its group key, from `new_value`
/// when that is the group key, else from the row `row` of `from`; zero without a group key.
fn group_for(
    cells: &WorldCells,
    graph: &ArchetypeGraph,
    to: ArchetypeId,
    from: Option<Location>,
    new_value: Option<(ComponentKey, &BundleValue<'_>)>,
) -> Result<u128, EcsError> {
    let Some(group_key) = graph.get(to)?.group_key() else {
        return Ok(0);
    };
    let group_of = cells
        .types
        .decl(group_key)?
        .ops()
        .group_of
        .ok_or(EcsError::WrongType)?;
    match (new_value, from) {
        (Some((key, value)), _) if key == group_key => {
            cells.stores.group_of_source(key, value, group_of)
        }
        (_, Some(location)) => {
            cells
                .stores
                .group_of_row(group_key, location.archetype, location.row, group_of)
        }
        _ => Err(EcsError::NoComponent),
    }
}

/// Gives the dense type `key` to `entity`: replaced in place when it has it, else the entity
/// moves to the archetype with it. Returns whether the type was added.
fn insert_dense(
    cells: &WorldCells,
    entity: EntityHandle,
    location: Location,
    key: ComponentKey,
    decl: &ComponentDecl,
    source: BundleValue<'_>,
) -> Result<bool, EcsError> {
    let mut graph = cells.archetypes_mut()?;
    if graph.get(location.archetype)?.has(key) {
        if !cells.stores.has_store(key) {
            return Ok(false);
        }
        cells.stores.accepts(key, &source)?;
        if decl.group_key {
            // A new value of the group key moves the row to the group of that value: a change
            // of structure, never a write in place.
            let group_of = group_of_key(cells, key)?;
            let group = cells.stores.group_of_source(key, &source, group_of)?;
            let current =
                cells
                    .stores
                    .group_of_row(key, location.archetype, location.row, group_of)?;
            if group != current {
                let to = location.archetype;
                move_entity(
                    cells,
                    &graph,
                    entity,
                    location,
                    to,
                    group,
                    Some((key, source)),
                )?;
                return Ok(false);
            }
        }
        cells
            .stores
            .assign(key, location.archetype, location.row, source)?;
        return Ok(false);
    }
    if cells.stores.has_store(key) {
        cells.stores.accepts(key, &source)?;
    }
    let to = step_archetype(cells, &mut graph, location.archetype, key, true)?;
    let group = group_for(cells, &graph, to, Some(location), Some((key, &source)))?;
    move_entity(
        cells,
        &graph,
        entity,
        location,
        to,
        group,
        Some((key, source)),
    )?;
    Ok(true)
}

/// What reads the group value of a value of a group key behind `Any`.
type GroupOf = fn(&dyn Any) -> Option<u128>;

/// The function that reads the group value of the group key `key`.
fn group_of_key(cells: &WorldCells, key: ComponentKey) -> Result<GroupOf, EcsError> {
    cells
        .types
        .decl(key)?
        .ops()
        .group_of
        .ok_or(EcsError::WrongType)
}

/// Removes the dense type `key` from `entity`: the entity moves to the archetype without it.
fn remove_dense(
    cells: &WorldCells,
    entity: EntityHandle,
    location: Location,
    key: ComponentKey,
) -> Result<(), EcsError> {
    let mut graph = cells.archetypes_mut()?;
    if !graph.get(location.archetype)?.has(key) {
        return Err(EcsError::NoComponent);
    }
    let to = step_archetype(cells, &mut graph, location.archetype, key, false)?;
    let group = group_for(cells, &graph, to, Some(location), None)?;
    move_entity(cells, &graph, entity, location, to, group, None)
}

/// Moves `entity` from `location` to a row of the group `group` of `to` (the same archetype
/// when only its group changes); pushes `new_value` when given, in place of the value the row
/// had of that type. The entity that takes its old row is placed again.
fn move_entity(
    cells: &WorldCells,
    graph: &ArchetypeGraph,
    entity: EntityHandle,
    location: Location,
    to: ArchetypeId,
    group: u128,
    new_value: Option<(ComponentKey, BundleValue<'_>)>,
) -> Result<(), EcsError> {
    let from_columns = graph.get(location.archetype)?.columns();
    let to_columns = graph.get(to)?.columns();
    cells.stores.check_free(from_columns)?;
    cells.stores.check_free(to_columns)?;
    let mut entities = cells.entities_mut()?;
    let to_row = cells.stores.allocate_row(to, to_columns, group, entity)?;
    let replaced = new_value.as_ref().map(|(key, _)| *key);
    let moved = cells.stores.move_row(
        RowAt {
            archetype: location.archetype,
            columns: from_columns,
            row: location.row,
        },
        RowAt {
            archetype: to,
            columns: to_columns,
            row: to_row,
        },
        replaced,
    )?;
    if let Some((key, value)) = new_value
        && cells.stores.has_store(key)
    {
        cells.stores.push(key, to, to_row, value)?;
    }
    entities.relocate(
        entity,
        Location {
            archetype: to,
            row: to_row,
        },
    )?;
    if let Some(moved) = moved {
        entities.relocate(
            moved.entity,
            Location {
                archetype: location.archetype,
                row: moved.to,
            },
        )?;
    }
    Ok(())
}

/// The first walk of a bundle: each value checked, the archetype found, the group value and
/// the stable identity read.
struct CheckValues<'a> {
    cells: &'a WorldCells,
    graph: &'a mut ArchetypeGraph,
    seen: &'a mut BitSet,
    archetype: ArchetypeId,
    group: u128,
    identity: Option<StableId>,
    error: Option<EcsError>,
}

impl CheckValues<'_> {
    /// Checks one value.
    fn check(
        &mut self,
        decl: &'static ComponentDecl,
        value: &BundleValue<'_>,
    ) -> Result<(), EcsError> {
        let cells = self.cells;
        let key = cells.types.key_of_decl(decl).ok_or(EcsError::UnknownType)?;
        if self.seen.contains(key.index()) {
            return Err(EcsError::DuplicateComponent);
        }
        if self.seen.capacity() <= key.index() {
            return Err(EcsError::UnknownType);
        }
        self.seen.insert(key.index());
        if decl.relation.is_some() {
            return Err(EcsError::WrongType);
        }
        match decl.storage {
            Storage::Dense => {
                if cells.stores.has_store(key) {
                    cells.stores.accepts(key, value)?;
                }
                if decl.group_key {
                    self.group =
                        cells
                            .stores
                            .group_of_source(key, value, group_of_key(cells, key)?)?;
                }
                self.archetype = step_archetype(cells, self.graph, self.archetype, key, true)?;
            }
            Storage::Keyed => {
                cells
                    .keyed(key)?
                    .try_borrow_mut()
                    .map_err(|_| EcsError::Busy)?
                    .accepts(value)?;
            }
        }
        if Some(key) == cells.stable_key {
            self.identity = Some(identity_of(value)?);
        }
        Ok(())
    }
}

impl BundleVisitor for CheckValues<'_> {
    fn component(&mut self, decl: &'static ComponentDecl, value: BundleValue<'_>) {
        if self.error.is_some() {
            return;
        }
        if let Err(error) = self.check(decl, &value) {
            self.error = Some(error);
        }
    }
}

/// The second walk of a bundle: each value pushed into its store.
struct PushValues<'a> {
    cells: &'a WorldCells,
    archetype: ArchetypeId,
    row: crate::storage::Row,
    entity: EntityHandle,
    error: Option<EcsError>,
}

impl PushValues<'_> {
    /// Pushes one value.
    fn push(
        &mut self,
        decl: &'static ComponentDecl,
        value: BundleValue<'_>,
    ) -> Result<(), EcsError> {
        let cells = self.cells;
        let key = cells.types.key_of_decl(decl).ok_or(EcsError::UnknownType)?;
        match decl.storage {
            Storage::Dense => {
                if cells.stores.has_store(key) {
                    cells.stores.push(key, self.archetype, self.row, value)?;
                }
            }
            Storage::Keyed => {
                cells
                    .keyed(key)?
                    .try_borrow_mut()
                    .map_err(|_| EcsError::Busy)?
                    .insert(self.entity, value)?;
            }
        }
        Ok(())
    }
}

impl BundleVisitor for PushValues<'_> {
    fn component(&mut self, decl: &'static ComponentDecl, value: BundleValue<'_>) {
        if self.error.is_some() {
            return;
        }
        if let Err(error) = self.push(decl, value) {
            self.error = Some(error);
        }
    }
}

/// The binding of the storage of a world, while a graph is bound (the service batch, node S6
/// or S2): `'static`, without `Clone`; each node that reaches the storage takes its share from
/// it. A step does not open while one lives.
///
/// ```compile_fail
/// fn twice(binding: &t3dd_ecs::StorageBinding) -> t3dd_ecs::StorageBinding {
///     binding.clone()
/// }
/// ```
pub struct StorageBinding {
    cells: Arc<WorldCells>,
}

impl StorageBinding {
    /// The identity of the world of the binding: a node compares it with the identity its
    /// graph was compiled for.
    pub fn world(&self) -> WorldId {
        self.cells.id
    }

    /// A share of the storage, for one node that reaches it.
    pub fn share(&mut self) -> StorageShare {
        self.cells.shares.fetch_add(1, Ordering::Relaxed);
        StorageShare {
            cells: Arc::clone(&self.cells),
        }
    }
}

impl Drop for StorageBinding {
    fn drop(&mut self) {
        self.cells.bindings.fetch_sub(1, Ordering::Relaxed);
    }
}

impl core::fmt::Debug for StorageBinding {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "StorageBinding({:?})", self.cells.id)
    }
}

/// The share of the storage of a world that one node holds, taken at the binding of its
/// graph: opaque, without `Clone`; it exposes the checked borrows of the stores and of their
/// chunks, never the shared possession.
///
/// ```compile_fail
/// fn twice(share: &t3dd_ecs::StorageShare) -> t3dd_ecs::StorageShare {
///     share.clone()
/// }
/// ```
pub struct StorageShare {
    cells: Arc<WorldCells>,
}

impl StorageShare {
    /// The identity of the world of the share.
    pub fn world(&self) -> WorldId {
        self.cells.id
    }

    /// The store of the dense type `key`, borrowed in shared mode, without waiting: `Busy`
    /// when it is held in exclusive mode. Its chunks are then borrowed one by one.
    pub fn read_store(&self, key: ComponentKey) -> Result<StoreRead<'_>, EcsError> {
        Ok(StoreRead {
            key,
            types: &self.cells.types,
            guard: self.cells.stores.borrow_store(key)?,
        })
    }

    /// The chunks of `archetype` in the order of its rows, with their count of rows.
    pub fn blocks(
        &self,
        archetype: ArchetypeId,
        f: &mut dyn FnMut(BlockIndex, u32),
    ) -> Result<(), EcsError> {
        self.cells.stores.chunks_in_order(archetype, f)
    }

    /// The groups of `archetype`, by the value of their key, with their count of rows.
    pub fn groups(
        &self,
        archetype: ArchetypeId,
        f: &mut dyn FnMut(u128, u32),
    ) -> Result<(), EcsError> {
        self.cells.stores.groups(archetype, f)
    }

    /// The count of rows of `archetype`.
    pub fn rows(&self, archetype: ArchetypeId) -> Result<u32, EcsError> {
        self.cells.stores.rows(archetype)
    }

    /// The entity at the row `row_in_block` of the chunk `block` of `archetype`.
    pub fn entity_at(
        &self,
        archetype: ArchetypeId,
        block: BlockIndex,
        row_in_block: u32,
    ) -> Result<EntityHandle, EcsError> {
        self.cells.stores.entity_at(archetype, block, row_in_block)
    }
}

impl Drop for StorageShare {
    fn drop(&mut self) {
        self.cells.shares.fetch_sub(1, Ordering::Relaxed);
    }
}

impl core::fmt::Debug for StorageShare {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "StorageShare({:?})", self.cells.id)
    }
}

/// A store borrowed in shared mode by a task: its chunks are borrowed one by one, in
/// exclusive mode to write, in shared mode to read, without waiting.
pub struct StoreRead<'s> {
    key: ComponentKey,
    types: &'s FrozenTypes,
    guard: StoreGuard<'s>,
}

impl StoreRead<'_> {
    /// Checks that `T` is the type of the store.
    fn check<T: Component>(&self) -> Result<(), EcsError> {
        if self.types.key_of::<T>() == Some(self.key) {
            Ok(())
        } else {
            Err(EcsError::WrongType)
        }
    }

    /// The rows of the chunk `block` of the column of `archetype`, to read: `Busy` when the
    /// chunk is borrowed to write.
    pub fn block<T: Component>(
        &self,
        archetype: ArchetypeId,
        block: BlockIndex,
    ) -> Result<BlockRead<'_, T>, EcsError> {
        self.check::<T>()?;
        Ok(BlockRead {
            rows: self.guard.block::<T>(archetype, block)?,
        })
    }

    /// The rows of the chunk `block` of the column of `archetype`, to write: `Busy` when the
    /// chunk is borrowed elsewhere.
    pub fn block_mut<T: Component>(
        &self,
        archetype: ArchetypeId,
        block: BlockIndex,
    ) -> Result<BlockWrite<'_, T>, EcsError> {
        self.check::<T>()?;
        Ok(BlockWrite {
            rows: self.guard.block_mut::<T>(archetype, block)?,
        })
    }
}

/// The rows of a chunk, borrowed to read.
pub struct BlockRead<'b, T> {
    rows: AtomicRef<'b, [T]>,
}

impl<T> Deref for BlockRead<'_, T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        &self.rows
    }
}

/// The rows of a chunk, borrowed to write.
pub struct BlockWrite<'b, T> {
    rows: AtomicRefMut<'b, [T]>,
}

impl<T> Deref for BlockWrite<'_, T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        &self.rows
    }
}

impl<T> core::ops::DerefMut for BlockWrite<'_, T> {
    fn deref_mut(&mut self) -> &mut [T] {
        &mut self.rows
    }
}
