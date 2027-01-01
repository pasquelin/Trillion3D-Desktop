//! The resources of a world (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md §3.10, §3.16, §3.17.1). Lot L5.
//!
//! A resource is one datum per type in a world (the clock of the step, the configuration of a
//! module, a table of shared values), stored like a store of one row: the same borrows
//! without waiting, the same version of type. It belongs to a module, made by its `start`
//! and given back by its `stop`. One declared `changes_every_step` (the clock of the step)
//! makes the systems that read it run at each step, and never counts as a write of the game
//! in the step's write summary.
//!
//! The foundation makes three with each world:
//! - `WorldSeed`, the seed of the world: the one key of the generator of the world (`Random`)
//!   is computed from it at each write of the seed by the world (`set_world_seed`,
//!   `insert_resource`, `remove_resource`, the write of a command, the restoration of a
//!   rollback); never by a task (`resource_write`) nor by `resource_mut`;
//! - `PlayerTable`, the players of the world, and `BoundaryReads`, the table of the reads of
//!   the boundary: resources by themselves (`003-architecture-crates-identites-et-stockage.md` precision 23 point 10), placed by the conductor of
//!   the track, sized by the settings of the commands it reads.
//!
//! The copies of the settings a world reads are resources too, written at step 1c by
//! `SettingsPublisher::apply_delta`.

mod access;
mod scope;
mod settings;
pub(crate) mod table;

pub use scope::{ResourceFacts, ResourceMake, ResourceScope};
pub use settings::SettingsRead;

use core::any::{Any, TypeId};
use core::marker::PhantomData;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicU64, Ordering};

use atomic_refcell::{AtomicRef, AtomicRefCell, AtomicRefMut};
use t3dd_alloc::{CacheAligned, TrimReport, TrimScope};
use t3dd_base::TickIndex;
use t3dd_command::{BoundaryReads, PlayerTable};
use t3dd_math::draw;
use t3dd_reflect::{Reflect, Reflected, TypeDesc, ValueKind, copy_value};
use t3dd_tasks::NodeRank;

use crate::change::step::{PerGraph, graph_rank};
use crate::change::{VersionRange, WorldVersion};
use crate::entity::world::{StorageShare, World, WorldCells};
use crate::event::EventDecl;
use crate::identity::WorldSeed;
use crate::registry::error::EcsError;
use crate::registry::{KeyMap, KeyTable};
use crate::resource::table::{Declared, FrozenTable};
use crate::room_to_free::RoomToFree;
use crate::stage::GraphSlot;

pub(crate) use settings::SettingsCopies;

/// A type of resource: one per world, with its declaration.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a resource",
    note = "derive `Resource` on it, or write its `ResourceDecl`"
)]
pub trait Resource: Any + Send + Sync {
    /// The declaration of the type.
    const DECL: &'static ResourceDecl;
}

/// A resource that a client predicts and that is not `Copy`: of a capacity fixed when it is
/// made, copied into a reserve taken then, of the same capacity, without allocation.
pub trait RollbackCopy {
    /// Copies `self` into `dst`.
    fn copy_into(&self, dst: &mut Self);
}

/// The copy of a resource `predicted` (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.17.2, `020-decoupage-en-lots.md` precision 75 point 13):
/// with a place `Some(dst)`, copies `src` into it without allocation and says whether both were
/// of the type; with `None`, makes a reserve of the same capacity as `src`, taken once, when the
/// photo starts. A function made for one type, called without naming it.
pub type ResourceCopy =
    fn(src: &dyn Any, dst: Option<&mut dyn Any>) -> Option<Box<dyn Any + Send + Sync>>;

/// The copy of a resource `Copy`, for a declaration written by hand
/// (`ResourceDecl::predicted_with(copy_of_copy::<T>)`): what the derivation writes for such a
/// type.
pub fn copy_of_copy<T: Copy + Send + Sync + 'static>(
    src: &dyn Any,
    dst: Option<&mut dyn Any>,
) -> Option<Box<dyn Any + Send + Sync>> {
    let src = src.downcast_ref::<T>()?;
    match dst {
        Some(dst) => {
            *dst.downcast_mut::<T>()? = *src;
            None
        }
        None => Some(Box::new(*src)),
    }
}

/// The copy of a resource `RollbackCopy`, for a declaration written by hand: the reserve is a
/// clone, of the same capacity, taken once; each copy after it is `copy_into`, without
/// allocation.
pub fn copy_of_rollback_copy<T: RollbackCopy + Clone + Send + Sync + 'static>(
    src: &dyn Any,
    dst: Option<&mut dyn Any>,
) -> Option<Box<dyn Any + Send + Sync>> {
    let src = src.downcast_ref::<T>()?;
    match dst {
        Some(dst) => {
            src.copy_into(dst.downcast_mut::<T>()?);
            None
        }
        None => Some(Box::new(src.clone())),
    }
}

/// What a resource gives back at a trim, in the scope given: its value, the report, and where
/// to leave the room it gives up (`RoomToFree`), freed apart.
pub type ResourceTrim = fn(&mut dyn Any, TrimScope, &mut TrimReport, &mut RoomToFree);

/// The declaration of a type of resource.
#[derive(Clone, Copy)]
pub struct ResourceDecl {
    /// The reflection of the type: stable name `module.resource`.
    pub desc: &'static TypeDesc,
    /// Whether it changes at each step (the clock): the systems that read it run at each
    /// step, and its writes are not writes of the game.
    pub changes_every_step: bool,
    /// Whether a client keeps a copy it advances alone, then corrects.
    pub predicted: bool,
    /// What it gives back at the step `trim` of the service batch.
    pub trim: Option<ResourceTrim>,
    /// Whose it is: the session's, each world's, or the simulation's, and how a world makes it.
    pub scope: ResourceScope,
    ops: ResourceOps,
}

/// A resource behind `Any` as a reflected value.
type AsReflect = fn(&dyn Any) -> Option<&dyn Reflect>;

/// The same, to write.
type AsReflectMut = fn(&mut dyn Any) -> Option<&mut dyn Reflect>;

/// The functions made for one type of resource.
#[derive(Clone, Copy)]
struct ResourceOps {
    type_id: fn() -> TypeId,
    /// The value through the reflection, for a reflected type.
    reflect: Option<AsReflect>,
    /// The value to write through the reflection, for a reflected type.
    reflect_mut: Option<AsReflectMut>,
    /// The copy into the reserve of the photo and back, for a resource `predicted`
    /// (`020-decoupage-en-lots.md` precision 75 point 13).
    #[cfg(feature = "rollback")]
    copy: Option<ResourceCopy>,
}

impl ResourceDecl {
    /// The declaration of the reflected `T`.
    pub const fn of<T: Reflected>() -> Self {
        Self {
            desc: T::TYPE_DESC,
            changes_every_step: false,
            predicted: false,
            trim: None,
            scope: ResourceScope::Session,
            ops: ResourceOps {
                type_id: TypeId::of::<T>,
                reflect: Some(reflect_of::<T>),
                reflect_mut: Some(reflect_mut_of::<T>),
                #[cfg(feature = "rollback")]
                copy: None,
            },
        }
    }

    /// The declaration of `T`, not reflected, described by `desc` (an opaque description).
    pub const fn opaque<T: Any + Send + Sync>(desc: &'static TypeDesc) -> Self {
        Self {
            desc,
            changes_every_step: false,
            predicted: false,
            trim: None,
            scope: ResourceScope::Session,
            ops: ResourceOps {
                type_id: TypeId::of::<T>,
                reflect: None,
                reflect_mut: None,
                #[cfg(feature = "rollback")]
                copy: None,
            },
        }
    }

    /// Changing at each step.
    pub const fn every_step(self) -> Self {
        Self {
            changes_every_step: true,
            ..self
        }
    }

    /// Predicted by a client, copied into the reserve of the photo by `copy` (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md
    /// precision 75 point 13): `copy_of_copy::<T>` for a type `Copy`,
    /// `copy_of_rollback_copy::<T>` for a type `RollbackCopy`; the derivation passes a function
    /// that asks the probe of the type. Kept only with the option `rollback`.
    pub const fn predicted_with(self, copy: ResourceCopy) -> Self {
        #[cfg(feature = "rollback")]
        let ops = ResourceOps {
            copy: Some(copy),
            ..self.ops
        };
        #[cfg(not(feature = "rollback"))]
        let ops = {
            let _ = copy;
            self.ops
        };
        Self {
            predicted: true,
            ops,
            ..self
        }
    }

    /// The copy of a resource `predicted` into the reserve of the photo.
    #[cfg(feature = "rollback")]
    pub(crate) fn photo_copy(&self) -> Option<ResourceCopy> {
        self.ops.copy
    }

    /// With what it gives back at `trim`, in the scope given: the scope of the blocks
    /// (`pools`), of the buffers, or both (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 29 point 15 (f)).
    pub const fn with_trim(self, trim: ResourceTrim) -> Self {
        Self {
            trim: Some(trim),
            ..self
        }
    }

    /// Of each world: every world has its own, which the engine places (`ResourceScope::World`).
    /// Never compared between two worlds.
    pub const fn of_each_world(self) -> Self {
        Self {
            scope: ResourceScope::World(None),
            ..self
        }
    }

    /// Of each world, made by `make` at the birth of each: what a system of simulation keeps for
    /// its world alone (a version already seen), never compared between two worlds.
    pub const fn made_by_each_world(self, make: ResourceMake) -> Self {
        Self {
            scope: ResourceScope::World(Some(make)),
            ..self
        }
    }

    /// Of the simulation: made by `make` at the birth of each world, the same in two worlds of
    /// the same seed and settings, and compared between the two worlds of a pair. Read through
    /// the reflection to be compared: an opaque declaration does not compile.
    pub const fn simulation(self, make: ResourceMake) -> Self {
        assert!(
            self.ops.reflect.is_some(),
            "a resource of the simulation is compared through the reflection: derive `Reflect` on it"
        );
        Self {
            scope: ResourceScope::Simulation(make),
            ..self
        }
    }

    /// The identity of the type in this binary.
    pub(crate) fn value_type(&self) -> TypeId {
        (self.ops.type_id)()
    }
}

impl core::fmt::Debug for ResourceDecl {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ResourceDecl")
            .field("type", &self.desc.stable_name)
            .field("changes_every_step", &self.changes_every_step)
            .field("predicted", &self.predicted)
            .field("scope", &self.scope)
            .finish()
    }
}

/// `T` behind `Any` as a reflected value.
fn reflect_of<T: Reflected>(value: &dyn Any) -> Option<&dyn Reflect> {
    value.downcast_ref::<T>().map(|value| value as &dyn Reflect)
}

/// `T` behind `Any` as a reflected value, to write.
fn reflect_mut_of<T: Reflected>(value: &mut dyn Any) -> Option<&mut dyn Reflect> {
    value
        .downcast_mut::<T>()
        .map(|value| value as &mut dyn Reflect)
}

/// The resources and the events a module declares at its step `declare`, beside its types of
/// components. Their stable names start with the name of the module.
#[derive(Clone, Copy, Debug)]
pub struct ResourceSet {
    /// The name of the module.
    pub module: &'static str,
    /// The resources.
    pub resources: &'static [&'static ResourceDecl],
    /// The events.
    pub events: &'static [&'static EventDecl],
}

/// The key of a type of resource in a build: local to it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct ResourceKey(pub(crate) u16);

impl ResourceKey {
    /// The rank of the key.
    pub(crate) fn index(self) -> usize {
        usize::from(self.0)
    }

    /// The raw number of the key.
    pub const fn raw(self) -> u16 {
        self.0
    }
}

/// The types of resources of a build, frozen with the types of components.
#[derive(Clone, Default, Debug)]
pub struct FrozenResources {
    table: FrozenTable<ResourceDecl>,
    /// The key of `WorldSeed`, found once: each write of a resource compares its key to it.
    seed: Option<ResourceKey>,
}

impl Declared for ResourceDecl {
    fn desc(&self) -> &'static TypeDesc {
        self.desc
    }

    fn value_type(&self) -> TypeId {
        ResourceDecl::value_type(self)
    }

    fn same_declaration(&self, other: &Self) -> bool {
        self.changes_every_step == other.changes_every_step
            && self.predicted == other.predicted
            && self.scope.same_kind(other.scope)
    }
}

impl FrozenResources {
    /// The resources of `entries` (declaration, module), in this order: the same type or the
    /// same name twice is refused, naming the module of the first and of the second.
    pub(crate) fn new(
        entries: Vec<(&'static ResourceDecl, &'static str)>,
    ) -> Result<Self, EcsError> {
        let table = FrozenTable::new(entries)?;
        let seed = table.rank_of(TypeId::of::<WorldSeed>()).map(ResourceKey);
        Ok(Self { table, seed })
    }

    /// Whether `key` is the key of `WorldSeed`.
    fn is_seed(&self, key: ResourceKey) -> bool {
        self.seed == Some(key)
    }

    /// The key of `T`, or `UnknownType` when no module declared it.
    pub(crate) fn key_or_unknown<T: Resource>(&self) -> Result<ResourceKey, EcsError> {
        self.key_of::<T>().ok_or(EcsError::UnknownType)
    }

    /// Why the resource of `key` is not a `T` the world holds, read on a refusal only:
    /// `WrongType` when `key` is the key of another type, `NoComponent` when the world has
    /// no `T` now.
    fn missing<T: Resource>(&self, key: ResourceKey) -> EcsError {
        let holds_t = self
            .decl(key)
            .is_some_and(|decl| decl.value_type() == TypeId::of::<T>());
        if holds_t {
            EcsError::NoComponent
        } else {
            EcsError::WrongType
        }
    }

    /// The count of types of resources.
    pub fn len(&self) -> usize {
        self.table.len()
    }

    /// Whether no resource is declared.
    pub fn is_empty(&self) -> bool {
        self.table.len() == 0
    }

    /// The key of `T` in this build.
    pub fn key_of<T: Resource>(&self) -> Option<ResourceKey> {
        self.table.rank_of(TypeId::of::<T>()).map(ResourceKey)
    }

    /// The declarations, in order.
    pub(crate) fn decls(&self) -> impl Iterator<Item = &'static ResourceDecl> + '_ {
        self.table.decls()
    }

    /// The descriptions of the declarations, in order.
    pub(crate) fn descs(&self) -> impl Iterator<Item = &'static TypeDesc> + '_ {
        self.decls().map(Declared::desc)
    }

    /// The key of the resource named `name`, by its stable name or a former name.
    pub(crate) fn key_by_name(&self, name: &str) -> Option<ResourceKey> {
        self.table.rank_by_name(name).map(ResourceKey)
    }

    /// The declaration of the resource of `key`.
    pub fn decl(&self, key: ResourceKey) -> Option<&'static ResourceDecl> {
        self.table.decl(key.index())
    }

    /// The module that declared the resource of `key`.
    pub fn module(&self, key: ResourceKey) -> Option<&'static str> {
        self.table.module(key.index())
    }

    /// Every key, in order.
    pub fn keys(&self) -> impl Iterator<Item = ResourceKey> + '_ {
        self.table.ranks().map(ResourceKey)
    }

    /// The key of the type `id`.
    fn find(&self, id: TypeId) -> Option<ResourceKey> {
        self.table.rank_of(id).map(ResourceKey)
    }

    /// The stable name of the resource of `key` when `new` forgets it
    /// (`FrozenTable::forgotten_in`).
    pub(crate) fn forgotten_in(&self, key: ResourceKey, new: &Self) -> Option<&'static str> {
        self.table.forgotten_in(key.index(), &new.table)
    }

    /// The key in `new` of each resource of `self`, by key, and the key in `self` of each of
    /// `new` (`FrozenTypes::key_map_to`).
    pub(crate) fn key_table_to(&self, new: &Self) -> Result<KeyTable<ResourceKey>, EcsError> {
        self.table.ranks_in(&new.table)?.keyed(ResourceKey)
    }

    /// Whether the resource of `key` changes at each step: kept out of the step's write
    /// summary.
    fn changes_every_step(&self, key: ResourceKey) -> bool {
        self.decl(key).is_some_and(|decl| decl.changes_every_step)
    }
}

/// The cell of one resource and its version, alone on their cache line.
pub(crate) struct ResourceSlot {
    value: AtomicRefCell<Option<Box<dyn Any + Send + Sync>>>,
    version: AtomicU64,
}

/// The resources of a world, by key.
pub(crate) struct ResourceCells {
    slots: Box<[CacheAligned<ResourceSlot>]>,
    /// The latest version a resource was written at outside the nodes that declare it (an
    /// insertion, a removal, a command at node 1), the resources that change at each step
    /// apart: what `written_in` reads besides the nodes (`003-architecture-crates-identites-et-stockage.md` precision 23 point 8).
    written_out: CacheAligned<AtomicU64>,
}

impl ResourceCells {
    /// The empty cells of the resources of `resources`.
    pub(crate) fn new(resources: &FrozenResources) -> Self {
        Self {
            slots: (0..resources.len())
                .map(|_| {
                    CacheAligned(ResourceSlot {
                        value: AtomicRefCell::new(None),
                        version: AtomicU64::new(0),
                    })
                })
                .collect(),
            written_out: CacheAligned(AtomicU64::new(0)),
        }
    }

    /// Notes a write of the resource of `key` at `version` outside its nodes, unless it
    /// changes at each step.
    fn written_out(&self, resources: &FrozenResources, key: ResourceKey, version: u64) {
        if !resources.changes_every_step(key) {
            self.written_out.0.fetch_max(version, Ordering::AcqRel);
        }
    }

    /// The slot of `key`.
    fn slot(&self, key: ResourceKey) -> Result<&ResourceSlot, EcsError> {
        self.slots
            .get(key.index())
            .map(|slot| &slot.0)
            .ok_or(EcsError::UnknownType)
    }

    /// The version of the resource of `key`.
    pub(crate) fn version(&self, key: ResourceKey) -> u64 {
        self.slot(key)
            .map_or(0, |slot| slot.version.load(Ordering::Acquire))
    }

    /// Whether the world holds the resource of `key`: a cell borrowed elsewhere, which an
    /// exclusive call never meets, counts as held.
    pub(crate) fn holds(&self, key: ResourceKey) -> bool {
        self.slot(key).is_ok_and(|slot| {
            slot.value
                .try_borrow()
                .map_or(true, |value| value.is_some())
        })
    }

    /// The cells of the resources of `new`, empty, made beside the world for its types given
    /// new keys (`World::rekey`): its first phase, which changes nothing, once the world judged
    /// what it holds of a resource forgotten (`WorldCells::refuse_held_gone`).
    pub(crate) fn rekeyed(new: &FrozenResources) -> RekeyedResources {
        RekeyedResources(Self::new(new).slots)
    }

    /// Takes the cells `rekeyed` made, each resource and its version moved to its new key: the
    /// second phase of `World::rekey`, only exchanges.
    pub(crate) fn take_rekeyed(&mut self, rekeyed: RekeyedResources, map: &KeyMap) {
        map.take_resources(&mut self.slots, rekeyed.0);
    }
}

/// The cells of the resources at the new keys of a world, before they take the place of its
/// own (`ResourceCells::rekeyed`).
pub(crate) struct RekeyedResources(Box<[CacheAligned<ResourceSlot>]>);

impl WorldCells {
    /// The key and the slot of the resource of the type `id`.
    fn found(&self, id: TypeId) -> Option<(ResourceKey, &ResourceSlot)> {
        let key = self.types.resources().find(id)?;
        Some((key, self.resources.slot(key).ok()?))
    }

    /// Calls `f` with the resource of the type `id`, borrowed in shared mode; `false` when the
    /// world has none.
    pub(crate) fn with_resource_any(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        let Some((_, slot)) = self.found(id) else {
            return false;
        };
        let Ok(value) = slot.value.try_borrow() else {
            return false;
        };
        let Some(value) = value.as_deref() else {
            return false;
        };
        f(value);
        true
    }

    /// Calls `f` with the resource found by `id`, borrowed in exclusive mode, its version
    /// raised to `version`; `false` when the world has none.
    pub(crate) fn with_resource_any_mut(
        &self,
        id: TypeId,
        version: u64,
        f: &mut dyn FnMut(&mut dyn Any),
    ) -> bool {
        let Some((key, slot)) = self.found(id) else {
            return false;
        };
        let Ok(mut guard) = slot.value.try_borrow_mut() else {
            return false;
        };
        let Some(value) = guard.as_deref_mut() else {
            return false;
        };
        f(value);
        // Released before the seed is read again.
        drop(guard);
        self.note_write(key, slot, version);
        true
    }

    /// Marks a write of the resource of `key`, in `slot`, at `version`, made by the world
    /// outside the nodes (a command, `insert_resource`, `remove_resource`): its version raised,
    /// the write noted for `written_in`, the key of the generator following the seed. The
    /// borrow of the value is released before: the seed is read again.
    fn note_write(&self, key: ResourceKey, slot: &ResourceSlot, version: u64) {
        slot.version.fetch_max(version, Ordering::AcqRel);
        self.resources
            .written_out(self.types.resources(), key, version);
        self.follow_seed(key);
    }

    /// The key of the generator follows the resource `WorldSeed` after each write of `key`
    /// (`003-architecture-crates-identites-et-stockage.md` precision 23 point 8): the seed of the world zero when it has none.
    fn follow_seed(&self, key: ResourceKey) {
        if !self.types.resources().is_seed(key) {
            return;
        }
        let seed = self.read_resource::<WorldSeed>(key).ok().map(|seed| *seed);
        let draw_key = seed.map_or_else(first_draw_key, |seed| draw::key_from_seed(seed.bits()));
        self.draw_key.store(draw_key, Ordering::Release);
    }

    /// The resource `T` of the key `key`, borrowed in shared mode, without waiting: `Busy`
    /// while it is written, `WrongType` for the key of another type, `NoComponent` when the
    /// world has none now. The type is checked by the cast of the value; the declaration of
    /// the key is read on a refusal only.
    pub(crate) fn read_resource<T: Resource>(
        &self,
        key: ResourceKey,
    ) -> Result<ResourceRead<'_, T>, EcsError> {
        let value = self
            .resources
            .slot(key)?
            .value
            .try_borrow()
            .map_err(|_| EcsError::Busy)?;
        AtomicRef::filter_map(value, |value| value.as_deref()?.downcast_ref::<T>())
            .map(|value| ResourceRead { value })
            .ok_or_else(|| self.types.resources().missing::<T>(key))
    }

    /// Calls `f` with the resource of `key` through the reflection, borrowed in shared mode, on
    /// the world and on a share alike: `NoComponent` when the world has none now, `NotCopyable`
    /// for a type without reflection.
    pub(crate) fn with_resource_reflected(
        &self,
        key: ResourceKey,
        f: &mut dyn FnMut(&dyn Reflect),
    ) -> Result<(), EcsError> {
        let decl = self
            .types
            .resources()
            .decl(key)
            .ok_or(EcsError::UnknownType)?;
        let reflect = decl.ops.reflect.ok_or(EcsError::NotCopyable)?;
        let slot = self.resources.slot(key)?;
        let held = slot.value.try_borrow().map_err(|_| EcsError::Busy)?;
        let held = held.as_deref().ok_or(EcsError::NoComponent)?;
        f(reflect(held).ok_or(EcsError::WrongType)?);
        Ok(())
    }

    /// The resource `T` of the key `key`, borrowed in exclusive mode, without waiting, and its
    /// version: the refusals of `read_resource`, `Busy` while it is borrowed elsewhere. Its
    /// version is not raised here: the caller raises it, or keeps a write that changes nothing
    /// a reader of the resource sees (the places of the rows the keeper of the hierarchy
    /// follows, docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 12).
    pub(crate) fn write_resource<T: Resource>(
        &self,
        key: ResourceKey,
    ) -> Result<(AtomicRefMut<'_, T>, &AtomicU64), EcsError> {
        let slot = self.resources.slot(key)?;
        let value = slot.value.try_borrow_mut().map_err(|_| EcsError::Busy)?;
        let value =
            AtomicRefMut::filter_map(value, |value| value.as_deref_mut()?.downcast_mut::<T>())
                .ok_or_else(|| self.types.resources().missing::<T>(key))?;
        Ok((value, &slot.version))
    }
}

/// A resource read by a task: borrowed in shared mode while it lives.
pub struct ResourceRead<'w, T> {
    value: AtomicRef<'w, T>,
}

impl<T> Deref for ResourceRead<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.value
    }
}

/// A resource written by a task: borrowed in exclusive mode while it lives; its version is
/// raised at its first write, once.
pub struct ResourceWrite<'w, T> {
    value: AtomicRefMut<'w, T>,
    version_cell: &'w AtomicU64,
    /// Where a write outside the nodes that declare the resource is noted, for `written_in`.
    out: Option<&'w AtomicU64>,
    version: u64,
    marked: bool,
}

impl<T> Deref for ResourceWrite<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T> DerefMut for ResourceWrite<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        if !self.marked {
            self.marked = true;
            self.version_cell.fetch_max(self.version, Ordering::AcqRel);
            if let Some(out) = self.out {
                out.fetch_max(self.version, Ordering::AcqRel);
            }
        }
        &mut self.value
    }
}

impl StorageShare {
    /// The resource `T`, to read: `Busy` while it is written, `NoComponent` when the world
    /// has none now.
    pub fn resource_read<T: Resource>(&self) -> Result<ResourceRead<'_, T>, EcsError> {
        self.resource_read_at::<T>(self.cells.types.resources().key_or_unknown::<T>()?)
    }

    /// `resource_read` by the key of `T` found once (`FrozenResources::key_of`), without a
    /// search by type: the same refusals.
    ///
    /// The refusals of `World::resource_at`, in its order.
    pub fn resource_read_at<T: Resource>(
        &self,
        key: ResourceKey,
    ) -> Result<ResourceRead<'_, T>, EcsError> {
        self.cells.read_resource::<T>(key)
    }

    /// The resource `T`, to write at `version` (the version of the node of the task):
    /// `Busy` while it is borrowed elsewhere. The key is found first: an unknown type is
    /// refused before a version out of the step.
    pub fn resource_write<T: Resource>(
        &self,
        version: WorldVersion,
    ) -> Result<ResourceWrite<'_, T>, EcsError> {
        self.resource_write_at::<T>(self.cells.types.resources().key_or_unknown::<T>()?, version)
    }

    /// `resource_write` by the key of `T` found once (`FrozenResources::key_of`), without a
    /// search by type: the same refusals, the same versions marked.
    ///
    /// The refusals: `VersionOutOfStep` for a version out of the step open, first; then those
    /// of `World::resource_mut_at`, in its order.
    pub fn resource_write_at<T: Resource>(
        &self,
        key: ResourceKey,
        version: WorldVersion,
    ) -> Result<ResourceWrite<'_, T>, EcsError> {
        self.cells.run_versions.check(version, version)?;
        let resources = self.cells.types.resources();
        // The seed is written by the world only (`set_world_seed`, `insert_resource`,
        // `remove_resource`, the write of a command, the restoration of a rollback), so that
        // the key of the generator follows it (`003-architecture-crates-identites-et-stockage.md` precision 23 point 8).
        if resources.is_seed(key) {
            return Err(EcsError::WrongType);
        }
        let (value, version_cell) = self.cells.write_resource::<T>(key)?;
        Ok(ResourceWrite {
            value,
            version_cell,
            out: None,
            version: version.0,
            marked: false,
        })
    }

    /// The generator of the world: no state, the key of the world.
    pub fn random(&self) -> Random<'_> {
        Random::of(&self.cells)
    }
}

/// The resources each node of each graph writes, by graph then by rank, for the step's write
/// summary: one table per graph prepared.
pub(crate) type NodeResources = PerGraph<Vec<Vec<ResourceKey>>>;

impl World {
    /// Places the resource `value`, replacing the one the world had, at the current version:
    /// the `start` of its module, out of a frame or in an exclusive node. `UnknownType` for a
    /// resource no module declared.
    pub fn insert_resource<T: Resource>(&mut self, value: T) -> Result<(), EcsError> {
        let key = self.cells.types.resources().key_or_unknown::<T>()?;
        let slot = self.cells.resources.slot(key)?;
        *slot.value.try_borrow_mut().map_err(|_| EcsError::Busy)? = Some(Box::new(value));
        self.cells.note_write(key, slot, self.version);
        Ok(())
    }

    /// Takes the resource `T` out of the world: the `stop` of its module. A world without it
    /// writes nothing: no version raised, no step marked.
    pub fn remove_resource<T: Resource>(&mut self) -> Result<Option<T>, EcsError> {
        let key = self.cells.types.resources().key_or_unknown::<T>()?;
        let slot = self.cells.resources.slot(key)?;
        let taken = slot
            .value
            .try_borrow_mut()
            .map_err(|_| EcsError::Busy)?
            .take();
        if taken.is_some() {
            self.cells.note_write(key, slot, self.version);
        }
        Ok(taken
            .and_then(|value| (value as Box<dyn Any>).downcast::<T>().ok())
            .map(|value| *value))
    }

    /// The resource `T`, to read.
    pub fn resource<T: Resource>(&self) -> Result<ResourceRead<'_, T>, EcsError> {
        self.resource_at::<T>(self.cells.types.resources().key_or_unknown::<T>()?)
    }

    /// `resource` by the key of `T` found once (`FrozenResources::key_of`), without a search
    /// by type: the same refusals.
    ///
    /// The refusals of every read and write by key, in this order: `UnknownType` for a key
    /// out of the table, never a panic; `Busy` while the resource is borrowed in a way the
    /// access cannot share (written, for a read; borrowed elsewhere, for a write); `WrongType`
    /// for the key of another type, checked on the value after the borrow, so that a key of
    /// another type answers `Busy` while that resource is borrowed, then `WrongType`;
    /// `NoComponent` when the world has none now.
    pub fn resource_at<T: Resource>(
        &self,
        key: ResourceKey,
    ) -> Result<ResourceRead<'_, T>, EcsError> {
        self.cells.read_resource::<T>(key)
    }

    /// The resource `T`, to write at the current version (an exclusive node, a command): its
    /// write is seen by `written_in` whatever node makes it. `WrongType` for `WorldSeed`,
    /// which the world writes by `set_world_seed`, `insert_resource`, `remove_resource`, the
    /// write of a command and the restoration of a rollback, so that the key of the generator
    /// follows it.
    pub fn resource_mut<T: Resource>(&mut self) -> Result<ResourceWrite<'_, T>, EcsError> {
        let key = self.cells.types.resources().key_or_unknown::<T>()?;
        self.resource_mut_at::<T>(key)
    }

    /// `resource_mut` by the key of `T` found once (`FrozenResources::key_of`), without a
    /// search by type: the same refusals, the same versions marked.
    ///
    /// The refusals: `WrongType` for the key of `WorldSeed`, first; then those of
    /// `resource_at`, in its order.
    pub fn resource_mut_at<T: Resource>(
        &mut self,
        key: ResourceKey,
    ) -> Result<ResourceWrite<'_, T>, EcsError> {
        let resources = self.cells.types.resources();
        if resources.is_seed(key) {
            return Err(EcsError::WrongType);
        }
        let every_step = resources.changes_every_step(key);
        let version = self.version;
        let (value, version_cell) = self.cells.write_resource::<T>(key)?;
        Ok(ResourceWrite {
            value,
            version_cell,
            out: (!every_step).then_some(&self.cells.resources.written_out.0),
            version,
            marked: false,
        })
    }

    /// The version of the last write of the resource of `key`.
    pub fn resource_version(&self, key: ResourceKey) -> WorldVersion {
        WorldVersion(self.cells.resources.version(key))
    }

    /// Calls `f` with the resource of `key` through the reflection, if it is reflected and
    /// present (`world.resource.get`); `false` otherwise.
    pub fn read_resource_reflected(
        &self,
        key: ResourceKey,
        f: &mut dyn FnMut(&dyn Reflect),
    ) -> Result<bool, EcsError> {
        match self.cells.with_resource_reflected(key, f) {
            Ok(()) => Ok(true),
            Err(EcsError::NoComponent | EcsError::NotCopyable) => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Writes `value`, of the type of the resource of `key`, over the resource the world holds,
    /// field by field through the reflection, at the current version, as `insert_resource`
    /// writes: the seed of the world followed (`world.resource.set`). `NoComponent` when the
    /// world has none now, `NotCopyable` for a type without reflection; its bounds are checked
    /// by the caller.
    pub(crate) fn set_resource_reflected(
        &mut self,
        key: ResourceKey,
        value: &dyn Reflect,
    ) -> Result<(), EcsError> {
        let resources = self.cells.types.resources();
        let decl = resources.decl(key).ok_or(EcsError::UnknownType)?;
        let reflect = decl.ops.reflect_mut.ok_or(EcsError::NotCopyable)?;
        let slot = self.cells.resources.slot(key)?;
        {
            let mut held = slot.value.try_borrow_mut().map_err(|_| EcsError::Busy)?;
            let held = held.as_deref_mut().ok_or(EcsError::NoComponent)?;
            let held = reflect(held).ok_or(EcsError::WrongType)?;
            copy_value(held, value).map_err(EcsError::Reflect)?;
        }
        self.cells.note_write(key, slot, self.version);
        Ok(())
    }

    /// Declares the resources the node of rank `node` of the graph 0 writes, for the step's
    /// write summary: when a graph is bound, out of a step. A second declaration of a rank
    /// replaces the first. `Full` for a rank no graph compiles (`MOST_NODES`). The API of low
    /// level of the graph 0; `prepare_systems` is the ordinary way, for any graph.
    pub fn declare_node_resource_writes(
        &mut self,
        node: NodeRank,
        keys: &[ResourceKey],
    ) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        self.declare_graph_resource_writes(GraphSlot::default(), node, keys)
    }

    /// Declares the resources the node of rank `node` of the graph `graph` writes; out of a
    /// step (checked by the caller).
    pub(crate) fn declare_graph_resource_writes(
        &mut self,
        graph: GraphSlot,
        node: NodeRank,
        keys: &[ResourceKey],
    ) -> Result<(), EcsError> {
        let rank = graph_rank(node)?;
        let by_rank = self.node_resources.get_mut(graph);
        if by_rank.len() <= rank {
            by_rank.resize_with(rank.saturating_add(1), Vec::new);
        }
        // Only the resources that do not change at each step: the summary reads no more.
        let resources = self.cells.types.resources();
        if let Some(entry) = by_rank.get_mut(rank) {
            entry.clear();
            entry.extend(
                keys.iter()
                    .copied()
                    .filter(|&key| !resources.changes_every_step(key)),
            );
        }
        Ok(())
    }

    /// Forgets the resources every node of the graph `graph` writes: it is prepared again.
    pub(crate) fn clear_graph_resource_writes(&mut self, graph: GraphSlot) {
        for entry in self.node_resources.get_mut(graph) {
            entry.clear();
        }
    }

    /// Whether a resource a node of `executed` writes, other than one that changes at each
    /// step, was written in `step`, or a version of the settings applied in it.
    pub(crate) fn resources_written_in(
        &self,
        step: VersionRange,
        executed: &crate::change::NodeSet,
    ) -> bool {
        // The nodes that ran, not every node of the graph.
        if let Some(by_rank) = self.node_resources.get(executed.graph)
            && executed
                .ranks
                .iter()
                .any(|rank| self.rank_wrote_resource(step, by_rank, rank))
        {
            return true;
        }
        self.resource_written_out_in(step) || step.contains(self.settings_changed_at())
    }

    /// Whether a resource was written in `step` outside the nodes that declare it (an exclusive
    /// node, a command at node 1, an insertion, a removal), the resources that change at each
    /// step apart: one read.
    pub(crate) fn resource_written_out_in(&self, step: VersionRange) -> bool {
        step.contains(WorldVersion(
            self.cells.resources.written_out.0.load(Ordering::Acquire),
        ))
    }

    /// Whether a resource the node of rank `rank` writes (in `by_rank`, the table of its graph),
    /// other than one that changes at each step, was written in `step`: one read per resource.
    pub(crate) fn rank_wrote_resource(
        &self,
        step: VersionRange,
        by_rank: &[Vec<ResourceKey>],
        rank: usize,
    ) -> bool {
        by_rank.get(rank).is_some_and(|keys| {
            keys.iter()
                .any(|&key| step.contains(WorldVersion(self.cells.resources.version(key))))
        })
    }

    /// Gives back what each resource whose declaration says so gives back at `trim`, in the
    /// scope `scope`.
    pub(crate) fn trim_resources(
        &mut self,
        scope: TrimScope,
        report: &mut TrimReport,
        gone: &mut RoomToFree,
    ) {
        let resources = self.cells.types.resources();
        for key in resources.keys() {
            let Some(trim) = resources.decl(key).and_then(|decl| decl.trim) else {
                continue;
            };
            if let Ok(slot) = self.cells.resources.slot(key)
                && let Ok(mut value) = slot.value.try_borrow_mut()
                && let Some(value) = value.as_deref_mut()
            {
                trim(value, scope, report, gone);
            }
        }
    }

    /// Sets the seed of the world (from the seed of the session and the rank of creation of
    /// the world, the same on replay): the resource `WorldSeed`; the key of the generator
    /// follows it, as after any write of it.
    pub fn set_world_seed(&mut self, seed: WorldSeed) -> Result<(), EcsError> {
        self.insert_resource(seed)
    }

    /// The generator of the world.
    pub fn random(&self) -> Random<'_> {
        Random::of(&self.cells)
    }
}

/// The draw key of a world made from the seed zero, before its seed is set.
pub(crate) fn first_draw_key() -> u64 {
    draw::key_from_seed(WorldSeed([0, 0]).bits())
}

/// The generator of a world: no state, no generator of its own. A draw is `t3dd_math::draw`
/// with the key of the world and the counter (key of the entity, step, rank): no write, so no
/// conflict between systems, no dependence on the workers, the cutting or the order of the
/// tasks, and the same value in a resimulation.
#[derive(Clone, Copy, Debug)]
pub struct Random<'w> {
    key: u64,
    _world: PhantomData<&'w ()>,
}

impl Random<'_> {
    /// The generator of the world of `cells`.
    fn of(cells: &WorldCells) -> Self {
        Self {
            key: cells.draw_key.load(Ordering::Acquire),
            _world: PhantomData,
        }
    }

    /// Four words drawn for the entity key `key` (its network or stable identity, or a key of
    /// the game), the step `tick` and the rank `index`. The step counts by its low 32 bits.
    pub fn draw(&self, key: u64, tick: TickIndex, index: u32) -> [u32; draw::BLOCK_WORDS] {
        let tick = u128::from(t3dd_base::low_half(tick.0));
        let counter = (u128::from(key) << 64) | (tick << 32) | u128::from(index);
        draw::block(self.key, counter)
    }
}

/// The players of a world (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.16) are a resource by themselves: read and
/// written at node 1 only; of a capacity fixed when it is made (`command.play.max_players`);
/// predicted, its copy made without allocation.
impl RollbackCopy for PlayerTable {
    fn copy_into(&self, dst: &mut Self) {
        PlayerTable::copy_into(self, dst);
    }
}

/// The description of `PlayerTable`: an opaque value.
static PLAYERS_DESC: TypeDesc = TypeDesc::opaque(
    core::any::TypeId::of::<PlayerTable>(),
    "ecs.players",
    ValueKind::Composite,
    None,
);

/// The description of `BoundaryReads`: an opaque value.
static BOUNDARY_READS_DESC: TypeDesc = TypeDesc::opaque(
    core::any::TypeId::of::<BoundaryReads>(),
    "ecs.boundary_reads",
    ValueKind::Composite,
    None,
);

/// The description of the seed of a world, as a resource.
static WORLD_SEED_DESC: TypeDesc = TypeDesc::opaque(
    core::any::TypeId::of::<WorldSeed>(),
    "ecs.world_seed",
    ValueKind::Composite,
    None,
);

impl Resource for PlayerTable {
    const DECL: &'static ResourceDecl = &ResourceDecl::opaque::<Self>(&PLAYERS_DESC)
        .predicted_with(copy_of_rollback_copy::<PlayerTable>)
        .of_each_world();
}

/// The table of the reads of the boundary of a track (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`), a resource of its world
/// by itself.
impl Resource for BoundaryReads {
    const DECL: &'static ResourceDecl =
        &ResourceDecl::opaque::<Self>(&BOUNDARY_READS_DESC).of_each_world();
}

impl Resource for WorldSeed {
    const DECL: &'static ResourceDecl = &ResourceDecl::opaque::<Self>(&WORLD_SEED_DESC)
        .predicted_with(copy_of_copy::<WorldSeed>)
        .of_each_world();
}

/// The resources of the foundation, declared before any module (`TypeRegistry::new`).
pub static FOUNDATION_RESOURCES: ResourceSet = ResourceSet {
    module: crate::MODULE_NAME.0,
    resources: &[
        <WorldSeed as Resource>::DECL,
        <PlayerTable as Resource>::DECL,
        <BoundaryReads as Resource>::DECL,
    ],
    events: &[],
};
