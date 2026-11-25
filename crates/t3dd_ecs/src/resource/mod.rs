//! The resources of a world (docs/design/ecs.md §3.10, §3.16, §3.17.1). Lot L5.
//!
//! A resource is one datum per type in a world (the clock of the step, the configuration of a
//! module, a table of shared values), stored like a store of one row: the same borrows
//! without waiting, the same version of type. It belongs to a module, made by its `start`
//! and given back by its `stop`. One declared `changes_every_step` (the clock of the step)
//! makes the systems that read it run at each step, and never counts as a write of the game
//! in the step's write summary.
//!
//! The foundation makes three with each world: `WorldSeed` (the seed of the world, from which
//! the one key of the generator of the world is computed once, `Random`), `PlayersResource`
//! (the players of the world) and `BoundaryReadsResource` (the table of the reads of the
//! boundary); the conductor of the track places the last two, sized by the settings of the
//! commands it reads. The copies of the settings a world reads are resources too, written at
//! step 1c by `SettingsPublisher::apply_delta`.

mod access;
mod settings;

use core::any::{Any, TypeId};
use core::marker::PhantomData;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicU64, Ordering};

use atomic_refcell::{AtomicRef, AtomicRefCell, AtomicRefMut};
use t3dd_alloc::{CacheAligned, TrimReport};
use t3dd_base::TickIndex;
use t3dd_collections::FastMap;
use t3dd_command::{BoundaryReads, PlayerTable};
use t3dd_math::draw;
use t3dd_reflect::{Reflect, Reflected, TypeDesc, ValueKind};
use t3dd_tasks::NodeRank;

use crate::change::{VersionRange, WorldVersion};
use crate::entity::world::{StorageShare, World, WorldCells};
use crate::event::EventDecl;
use crate::identity::WorldSeed;
use crate::registry::error::EcsError;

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
    pub trim: Option<fn(&mut dyn Any, &mut TrimReport)>,
    ops: ResourceOps,
}

/// A resource behind `Any` as a reflected value.
type AsReflect = fn(&dyn Any) -> Option<&dyn Reflect>;

/// The functions made for one type of resource.
#[derive(Clone, Copy)]
struct ResourceOps {
    type_id: fn() -> TypeId,
    /// The value through the reflection, for a reflected type.
    reflect: Option<AsReflect>,
    /// The type a wrapper of the foundation is found by (`BoundaryReads` for
    /// `BoundaryReadsResource`), and the wrapped value.
    wraps: Option<Wrapped>,
}

/// The wrapped type of a wrapper of the foundation, and how to reach it.
#[derive(Clone, Copy)]
struct Wrapped {
    type_id: fn() -> TypeId,
    inner: fn(&dyn Any) -> Option<&dyn Any>,
    inner_mut: fn(&mut dyn Any) -> Option<&mut dyn Any>,
}

impl ResourceDecl {
    /// The declaration of the reflected `T`.
    pub const fn of<T: Reflected>() -> Self {
        Self {
            desc: T::TYPE_DESC,
            changes_every_step: false,
            predicted: false,
            trim: None,
            ops: ResourceOps {
                type_id: TypeId::of::<T>,
                reflect: Some(reflect_of::<T>),
                wraps: None,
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
            ops: ResourceOps {
                type_id: TypeId::of::<T>,
                reflect: None,
                wraps: None,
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

    /// Predicted by a client.
    pub const fn predicted(self) -> Self {
        Self {
            predicted: true,
            ..self
        }
    }

    /// With what it gives back at `trim`.
    pub const fn with_trim(self, trim: fn(&mut dyn Any, &mut TrimReport)) -> Self {
        Self {
            trim: Some(trim),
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
            .finish()
    }
}

/// `T` behind `Any` as a reflected value.
fn reflect_of<T: Reflected>(value: &dyn Any) -> Option<&dyn Reflect> {
    value.downcast_ref::<T>().map(|value| value as &dyn Reflect)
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
    entries: Vec<(&'static ResourceDecl, &'static str)>,
    /// The key of each type, and of the type a wrapper of the foundation wraps (`true`).
    by_type: FastMap<TypeId, (ResourceKey, bool)>,
}

impl FrozenResources {
    /// The resources of `entries` (declaration, module), in this order.
    pub(crate) fn new(
        entries: Vec<(&'static ResourceDecl, &'static str)>,
    ) -> Result<Self, EcsError> {
        let mut by_type: FastMap<TypeId, (ResourceKey, bool)> = FastMap::default();
        for (rank, &(decl, module)) in entries.iter().enumerate() {
            let key = ResourceKey(u16::try_from(rank).map_err(|_| EcsError::Full)?);
            // The same type twice, the same name twice, or a type a wrapper of the foundation
            // finds already: refused, naming the module of the first and of the second.
            let types = [
                Some(decl.value_type()),
                decl.ops.wraps.map(|wrapped| (wrapped.type_id)()),
            ];
            let first = types
                .iter()
                .flatten()
                .find_map(|id| by_type.get(id))
                .map(|(first, _)| first.index())
                .or_else(|| {
                    entries
                        .iter()
                        .take(rank)
                        .position(|(other, _)| other.desc.stable_name == decl.desc.stable_name)
                });
            if let Some(first) = first {
                return Err(EcsError::DuplicateType {
                    name: decl.desc.stable_name,
                    first: entries.get(first).map_or("", |(_, module)| module),
                    second: module,
                });
            }
            by_type.insert(decl.value_type(), (key, false));
            if let Some(wrapped) = decl.ops.wraps {
                by_type.insert((wrapped.type_id)(), (key, true));
            }
        }
        Ok(Self { entries, by_type })
    }

    /// The count of types of resources.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether no resource is declared.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The key of `T` in this build.
    pub fn key_of<T: Resource>(&self) -> Option<ResourceKey> {
        self.by_type
            .get(&TypeId::of::<T>())
            .filter(|(_, wrapped)| !wrapped)
            .map(|(key, _)| *key)
    }

    /// The declaration of the resource of `key`.
    pub fn decl(&self, key: ResourceKey) -> Option<&'static ResourceDecl> {
        self.entries.get(key.index()).map(|(decl, _)| *decl)
    }

    /// The module that declared the resource of `key`.
    pub fn module(&self, key: ResourceKey) -> Option<&'static str> {
        self.entries.get(key.index()).map(|(_, module)| *module)
    }

    /// Every key, in order.
    pub fn keys(&self) -> impl Iterator<Item = ResourceKey> + '_ {
        (0..self.entries.len()).filter_map(|at| u16::try_from(at).ok().map(ResourceKey))
    }

    /// The key found by `id`, and whether it is the type a wrapper wraps.
    fn find(&self, id: TypeId) -> Option<(ResourceKey, bool)> {
        self.by_type.get(&id).copied()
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
    /// apart: what `written_in` reads besides the nodes (amendment 23 point 8).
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
        let every_step = resources
            .decl(key)
            .is_some_and(|decl| decl.changes_every_step);
        if !every_step {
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
}

impl WorldCells {
    /// The slot of the resource found by `id` (its type, or the type a wrapper of the
    /// foundation wraps), and the wrapper to go through in the second case.
    fn found(&self, id: TypeId) -> Option<(&ResourceSlot, Option<Wrapped>)> {
        let resources = self.types.resources();
        let (key, wrapped) = resources.find(id)?;
        let slot = self.resources.slot(key).ok()?;
        let wraps = if wrapped {
            Some(resources.decl(key)?.ops.wraps?)
        } else {
            None
        };
        Some((slot, wraps))
    }

    /// Calls `f` with the resource found by `id` (its type, or the type a wrapper of the
    /// foundation wraps), borrowed in shared mode; `false` when the world has none.
    pub(crate) fn with_resource_any(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        let Some((slot, wraps)) = self.found(id) else {
            return false;
        };
        let Ok(value) = slot.value.try_borrow() else {
            return false;
        };
        let Some(value) = value.as_deref() else {
            return false;
        };
        let value: &dyn Any = value;
        let value = match wraps {
            Some(wrapped) => match (wrapped.inner)(value) {
                Some(inner) => inner,
                None => return false,
            },
            None => value,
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
        let Some((slot, wraps)) = self.found(id) else {
            return false;
        };
        let Ok(mut guard) = slot.value.try_borrow_mut() else {
            return false;
        };
        let Some(value) = guard.as_deref_mut() else {
            return false;
        };
        let value: &mut dyn Any = value;
        let value = match wraps {
            Some(wrapped) => match (wrapped.inner_mut)(value) {
                Some(inner) => inner,
                None => return false,
            },
            None => value,
        };
        f(value);
        // Released before the seed is read again.
        drop(guard);
        slot.version.fetch_max(version, Ordering::AcqRel);
        if let Some((key, _)) = self.types.resources().find(id) {
            self.resources
                .written_out(self.types.resources(), key, version);
            self.follow_seed(key);
        }
        true
    }

    /// The key of the generator follows the resource `WorldSeed` after each write of `key`
    /// (amendment 23 point 8): the seed of the world zero when it has none.
    pub(crate) fn follow_seed(&self, key: ResourceKey) {
        if self.types.resources().key_of::<WorldSeed>() != Some(key) {
            return;
        }
        let seed = self.read_resource::<WorldSeed>().ok().map(|seed| *seed);
        let draw_key = seed.map_or_else(first_draw_key, |seed| draw::key_from_seed(seed.bits()));
        self.draw_key.store(draw_key, Ordering::Release);
    }

    /// The resource `T`, borrowed in shared mode, without waiting.
    fn read_resource<T: Resource>(&self) -> Result<AtomicRef<'_, T>, EcsError> {
        let key = self
            .types
            .resources()
            .key_of::<T>()
            .ok_or(EcsError::UnknownType)?;
        let value = self
            .resources
            .slot(key)?
            .value
            .try_borrow()
            .map_err(|_| EcsError::Busy)?;
        AtomicRef::filter_map(value, |value| value.as_deref()?.downcast_ref::<T>())
            .ok_or(EcsError::NoComponent)
    }

    /// The resource `T`, borrowed in exclusive mode, without waiting, and its version.
    fn write_resource<T: Resource>(&self) -> Result<(AtomicRefMut<'_, T>, &AtomicU64), EcsError> {
        let key = self
            .types
            .resources()
            .key_of::<T>()
            .ok_or(EcsError::UnknownType)?;
        let slot = self.resources.slot(key)?;
        let value = slot.value.try_borrow_mut().map_err(|_| EcsError::Busy)?;
        let value =
            AtomicRefMut::filter_map(value, |value| value.as_deref_mut()?.downcast_mut::<T>())
                .ok_or(EcsError::NoComponent)?;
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
        Ok(ResourceRead {
            value: self.cells.read_resource::<T>()?,
        })
    }

    /// The resource `T`, to write at `version` (the version of the node of the task):
    /// `Busy` while it is borrowed elsewhere.
    pub fn resource_write<T: Resource>(
        &self,
        version: WorldVersion,
    ) -> Result<ResourceWrite<'_, T>, EcsError> {
        self.cells.run_versions.check(version, version)?;
        let (value, version_cell) = self.cells.write_resource::<T>()?;
        Ok(ResourceWrite {
            value,
            version_cell,
            out: None,
            version: version.0,
            marked: false,
        })
    }

    /// Calls `f` with the resource found by `id`, borrowed in shared mode; `false` when the
    /// world has none.
    pub fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        self.cells.with_resource_any(id, f)
    }

    /// The generator of the world: no state, the key of the world.
    pub fn random(&self) -> Random<'_> {
        Random::of(&self.cells)
    }
}

/// The resources each node of the graph writes, by rank, for the step's write summary.
#[derive(Default, Debug)]
pub(crate) struct NodeResources {
    by_rank: Vec<Vec<ResourceKey>>,
}

impl World {
    /// Places the resource `value`, replacing the one the world had, at the current version:
    /// the `start` of its module, out of a frame or in an exclusive node. `UnknownType` for a
    /// resource no module declared.
    pub fn insert_resource<T: Resource>(&mut self, value: T) -> Result<(), EcsError> {
        let key = self
            .cells
            .types
            .resources()
            .key_of::<T>()
            .ok_or(EcsError::UnknownType)?;
        let slot = self.cells.resources.slot(key)?;
        *slot.value.try_borrow_mut().map_err(|_| EcsError::Busy)? = Some(Box::new(value));
        slot.version.fetch_max(self.version, Ordering::AcqRel);
        self.cells
            .resources
            .written_out(self.cells.types.resources(), key, self.version);
        self.cells.follow_seed(key);
        Ok(())
    }

    /// Takes the resource `T` out of the world: the `stop` of its module.
    pub fn remove_resource<T: Resource>(&mut self) -> Result<Option<T>, EcsError> {
        let key = self
            .cells
            .types
            .resources()
            .key_of::<T>()
            .ok_or(EcsError::UnknownType)?;
        let slot = self.cells.resources.slot(key)?;
        let taken = slot
            .value
            .try_borrow_mut()
            .map_err(|_| EcsError::Busy)?
            .take();
        slot.version.fetch_max(self.version, Ordering::AcqRel);
        self.cells
            .resources
            .written_out(self.cells.types.resources(), key, self.version);
        self.cells.follow_seed(key);
        Ok(taken
            .and_then(|value| (value as Box<dyn Any>).downcast::<T>().ok())
            .map(|value| *value))
    }

    /// The resource `T`, to read.
    pub fn resource<T: Resource>(&self) -> Result<ResourceRead<'_, T>, EcsError> {
        Ok(ResourceRead {
            value: self.cells.read_resource::<T>()?,
        })
    }

    /// The resource `T`, to write at the current version (an exclusive node, a command): its
    /// write is seen by `written_in` whatever node makes it. `WrongType` for `WorldSeed`,
    /// which `set_world_seed` and `insert_resource` write, so that the key of the generator
    /// follows it.
    pub fn resource_mut<T: Resource>(&mut self) -> Result<ResourceWrite<'_, T>, EcsError> {
        let resources = self.cells.types.resources();
        let key = resources.key_of::<T>().ok_or(EcsError::UnknownType)?;
        if resources.key_of::<WorldSeed>() == Some(key) {
            return Err(EcsError::WrongType);
        }
        let every_step = resources
            .decl(key)
            .is_some_and(|decl| decl.changes_every_step);
        let version = self.version;
        let (value, version_cell) = self.cells.write_resource::<T>()?;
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
        let decl = self
            .cells
            .types
            .resources()
            .decl(key)
            .ok_or(EcsError::UnknownType)?;
        let Some(reflect) = decl.ops.reflect else {
            return Ok(false);
        };
        let value = self
            .cells
            .resources
            .slot(key)?
            .value
            .try_borrow()
            .map_err(|_| EcsError::Busy)?;
        let value: Option<&dyn Any> = value.as_deref().map(|value| value as &dyn Any);
        match value.and_then(reflect) {
            Some(value) => {
                f(value);
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// Declares the resources the node of rank `node` writes, for the step's write summary:
    /// when a graph is bound, out of a step. A second declaration of a rank replaces the
    /// first.
    pub fn declare_node_resource_writes(
        &mut self,
        node: NodeRank,
        keys: &[ResourceKey],
    ) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        let rank = usize::try_from(node.0).map_err(|_| EcsError::Full)?;
        let by_rank = &mut self.node_resources.by_rank;
        if by_rank.len() <= rank {
            by_rank.resize_with(rank.saturating_add(1), Vec::new);
        }
        // Only the resources that do not change at each step: the summary reads no more.
        let resources = self.cells.types.resources();
        if let Some(entry) = by_rank.get_mut(rank) {
            entry.clear();
            entry.extend(keys.iter().copied().filter(|&key| {
                !resources
                    .decl(key)
                    .is_some_and(|decl| decl.changes_every_step)
            }));
        }
        Ok(())
    }

    /// Whether a resource a node of `executed` writes, other than one that changes at each
    /// step, was written in `step`, or a version of the settings applied in it.
    pub(crate) fn resources_written_in(
        &self,
        step: VersionRange,
        executed: &crate::change::NodeSet,
    ) -> bool {
        // The nodes that ran, not every node of the graph.
        for rank in executed.ranks.iter() {
            let Some(keys) = self.node_resources.by_rank.get(rank) else {
                continue;
            };
            for &key in keys {
                if step.contains(WorldVersion(self.cells.resources.version(key))) {
                    return true;
                }
            }
        }
        step.contains(WorldVersion(
            self.cells.resources.written_out.0.load(Ordering::Acquire),
        )) || step.contains(WorldVersion(
            self.cells.settings_version.load(Ordering::Acquire),
        ))
    }

    /// Gives back what each resource whose declaration says so gives back at `trim`.
    pub(crate) fn trim_resources(&mut self, report: &mut TrimReport) {
        let resources = self.cells.types.resources();
        for key in resources.keys() {
            let Some(trim) = resources.decl(key).and_then(|decl| decl.trim) else {
                continue;
            };
            if let Ok(slot) = self.cells.resources.slot(key)
                && let Ok(mut value) = slot.value.try_borrow_mut()
                && let Some(value) = value.as_deref_mut()
            {
                trim(value, report);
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
    pub fn draw(&self, key: u64, tick: TickIndex, index: u32) -> [u32; 4] {
        let tick = u128::from(u32::try_from(tick.0 & u64::from(u32::MAX)).unwrap_or(0));
        let counter = (u128::from(key) << 64) | (tick << 32) | u128::from(index);
        draw::block(self.key, counter)
    }
}

/// The players of a world (`commandes.md` §3.16): a resource of the foundation, read and
/// written at node 1 only; of a capacity fixed when it is made (`command.play.max_players`).
pub struct PlayersResource(pub PlayerTable);

/// The table of the reads of the boundary of a track (`commandes.md`), kept as a resource of
/// its world: found by the type `BoundaryReads` (`WorldRead::with_resource`).
pub struct BoundaryReadsResource(pub BoundaryReads);

impl RollbackCopy for PlayersResource {
    fn copy_into(&self, dst: &mut Self) {
        self.0.copy_into(&mut dst.0);
    }
}

/// The description of `PlayersResource`: an opaque value.
static PLAYERS_DESC: TypeDesc = TypeDesc::opaque("ecs.players", ValueKind::Composite, None);

/// The description of `BoundaryReadsResource`: an opaque value.
static BOUNDARY_READS_DESC: TypeDesc =
    TypeDesc::opaque("ecs.boundary_reads", ValueKind::Composite, None);

/// The description of the seed of a world, as a resource.
static WORLD_SEED_DESC: TypeDesc = TypeDesc::opaque("ecs.world_seed", ValueKind::Composite, None);

impl Resource for PlayersResource {
    const DECL: &'static ResourceDecl = &ResourceDecl {
        ops: ResourceOps {
            wraps: Some(Wrapped {
                type_id: TypeId::of::<PlayerTable>,
                inner: player_table,
                inner_mut: player_table_mut,
            }),
            ..ResourceDecl::opaque::<Self>(&PLAYERS_DESC).predicted().ops
        },
        ..ResourceDecl::opaque::<Self>(&PLAYERS_DESC).predicted()
    };
}

/// The table a `PlayersResource` wraps: what the boundary and the commands of the players
/// find by its own type.
fn player_table(value: &dyn Any) -> Option<&dyn Any> {
    value
        .downcast_ref::<PlayersResource>()
        .map(|resource| &resource.0 as &dyn Any)
}

/// The same, to write.
fn player_table_mut(value: &mut dyn Any) -> Option<&mut dyn Any> {
    value
        .downcast_mut::<PlayersResource>()
        .map(|resource| &mut resource.0 as &mut dyn Any)
}

impl Resource for BoundaryReadsResource {
    const DECL: &'static ResourceDecl = &ResourceDecl {
        ops: ResourceOps {
            wraps: Some(Wrapped {
                type_id: TypeId::of::<BoundaryReads>,
                inner: boundary_reads,
                inner_mut: boundary_reads_mut,
            }),
            ..ResourceDecl::opaque::<Self>(&BOUNDARY_READS_DESC).ops
        },
        ..ResourceDecl::opaque::<Self>(&BOUNDARY_READS_DESC)
    };
}

impl Resource for WorldSeed {
    const DECL: &'static ResourceDecl = &ResourceDecl::opaque::<Self>(&WORLD_SEED_DESC).predicted();
}

/// The table a `BoundaryReadsResource` wraps.
fn boundary_reads(value: &dyn Any) -> Option<&dyn Any> {
    value
        .downcast_ref::<BoundaryReadsResource>()
        .map(|resource| &resource.0 as &dyn Any)
}

/// The same, to write.
fn boundary_reads_mut(value: &mut dyn Any) -> Option<&mut dyn Any> {
    value
        .downcast_mut::<BoundaryReadsResource>()
        .map(|resource| &mut resource.0 as &mut dyn Any)
}

/// The resources of the foundation, declared before any module (`TypeRegistry::new`).
pub static FOUNDATION_RESOURCES: ResourceSet = ResourceSet {
    module: "ecs",
    resources: &[
        <WorldSeed as Resource>::DECL,
        <PlayersResource as Resource>::DECL,
        <BoundaryReadsResource as Resource>::DECL,
    ],
    events: &[],
};
