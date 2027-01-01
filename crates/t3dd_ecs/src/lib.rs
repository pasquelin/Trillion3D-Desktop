//! The world: entities, components, systems, written in safe Rust.
//!
//! Work package P1. Design: `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (§15).
//!
//! - **The entities** (`EntityHandle`): a generational handle of eight bytes, created without
//!   a lock, never valid again once destroyed; reserved in advance in one go by a loader
//!   (`World::reserve_entities`); `EntityHandle::DANGLING` for a reference to nothing.
//! - **The types** are declared by each module (`ComponentSet`) and frozen before the first
//!   frame (`TypeRegistry::freeze`): each gets a key local to the build, and its stable name
//!   starts with the name of its module.
//! - **The storage**: the entities ranged by archetype, each type of component in its own
//!   store, in columns made of chunks whose size follows the first-level cache of the machine
//!   (`ecs.chunk.*`). Everything outside `src/storage` is written against the operations of
//!   its gate: changing how rows are kept touches that folder only. A type may live outside
//!   the archetypes, keyed by entity (`Storage::Keyed`), carry a switch per row (`toggle`),
//!   group the rows of its archetypes by its value (`group_key`), or be a link between
//!   entities with an inverse index (`relation`).
//! - **The share of the storage** (`StorageShare`): the one shared possession of a world,
//!   taken by the nodes of a graph when it is bound, out of a step (`StorageBinding`), and
//!   borrowed without waiting.
//! - **The identities**: the stable identity of a document's object and its index, which
//!   never replaces; the readable name; the authority and the group of the replication; the
//!   switch of the predicted entities; the identity and the handle of an asset; the key of a
//!   cell; the identity of a generated object.
//! - **The fingerprints**: `layout` and `content` for the whole world, and per component;
//!   none reads a key of type, a size of chunk or an address.
//!
//! - **The deferred changes** (`deferred`): what the systems record in their lanes
//!   (`DeferredWriter`), in an order fixed without the machine, applied by the node of plan,
//!   one node per store and the node "entities and log" (`apply_nodes`); the commands systems
//!   send, run at the next boundary; the creation batches and their origin; the passage of
//!   entities from one world to another (`World::extract`); the sum of floats in order.
//! - **The systems** (`stage`): a function annotated by `#[system]`, whose
//!   parameters write their accesses through `SystemNeed`; built for one place of one graph,
//!   the world prepared for it (`World::prepare_systems`), bound, planned on the versions of
//!   what it reads, run by tasks on ranges of blocks; alone, without a scheduler
//!   (`World::run_system_alone`, `TestWorld`). The derivations of the components, the
//!   resources, the events and the groupings of parameters are re-exported here.
//! - **The resources and the events** (`resource`, `event`): one datum per type, with
//!   its version; the seed of the world and its generator without state (`Random`); the
//!   players and the reads of the boundary; the copies of the settings; the rings of queues of
//!   events by step, read by cursor.
//!
//! Without the options `rollback` and `replication`, a solo game pays nothing for them: a
//! type `predicted` or `replicated` is static data and gets no row mark. No mutable static in
//! this crate: the only counter of the process is the one that numbers the worlds.

// The derivations write `::t3dd_ecs`: the tests of this crate derive too, and so does the
// propagation of the placement (`spatial`), a system of the socle.
extern crate self as t3dd_ecs;

pub mod change;
pub mod commands;
pub mod deferred;
mod entity;
pub mod event;
mod fingerprint;
mod foundation;
mod held;
mod identity;
pub mod query;
mod registry;
pub mod resource;
#[cfg(feature = "rollback")]
pub mod rollback;
mod room_to_free;
pub mod settings;
pub mod spatial;
pub mod stage;
mod storage;
// The aids the tests of other crates share, behind two barriers: the option `test-support`,
// which only a `[dev-dependencies]` asks, and the debug assertions, which no shipped build has.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub mod test_support;
#[cfg(test)]
mod thread_counts;

pub use change::step::StepTime;
pub use deferred::values::{
    ReferenceJudgments, each_entity_reference, each_entity_reference_under, map_entity_references,
};
pub use deferred::{
    ApplyNodes, ApplyPoint, ApplyReport, AuthorityCheck, BatchProgress, CreationBatch,
    DeferredWriter, EntityTarget, ExtractMode, ExtractReport, ExtractSelection, PendingRange,
    QueryFilter, RecordCheck, ReduceInOrder, RemovedRowSink, SystemId, TrimNodes, WriterId,
    apply_nodes, trim_nodes,
};
pub use entity::observer::{
    AppliedFrom, BatchOrigin, StructureKind, StructureObserver, StructureRecord,
};
pub use entity::world::{
    BlockRead, BlockWrite, BorrowedValue, ENTITIES_ACCOUNT, EntityPlace, LayoutsRead,
    PreparedRekey, ReservedWorldId, STORAGE_ACCOUNT, StorageBinding, StorageShare, StoreRead,
    TypesReloadOutcome, World, WorldId, WorldStatus,
};
pub use entity::{BundleVisitor, ComponentBundle, EntityHandle, PendingEntity, ReflectedValues};
#[cfg(feature = "rollback")]
pub use event::presentation::PresentationKey;
pub use event::{Event, EventDecl, EventInbox, EventKey, EventOutbox, EventReaderId};
pub use fingerprint::{ComponentFilter, FingerprintForm, FingerprintsWritten, IdentityKeys};
pub use foundation::foundation_systems;
pub use identity::{
    AssetHandle, AssetId, AssetRef, Authority, CellKey, CellKey64, CellKey128, CellKeyText,
    IDENTITY_MODULE, IDENTITY_TYPES, MachineId, Name, ObjectLink, Predicted, ReplicationGroup,
    RuleId, StableIdentity, WorldSeed, generated_id,
};
pub use registry::decl::{
    BundleValue, Component, ComponentDecl, ComponentSet, GroupKey, OnTargetDestroyed, RelationDecl,
    RelationOrder, RelationTargets, Role, Storage, Tracking,
};
pub use registry::detached::DetachedColumn;
pub use registry::error::{
    BoundValue, CellKeyPart, EcsError, RekeyRefusal, RollbackScopeRefusal, codes,
};
pub use registry::frozen::{FrozenTypes, TypeRegistry};
pub use registry::rules::{EcsFacts, EcsRules};
pub use registry::rules::{RuleField, RuleFields, RulesApplied};
pub use registry::{
    ArchetypeId, ComponentKey, KeyMap, REPLICATION_BUILT, ROLLBACK_BUILT, RekeyReport,
};
pub use resource::{
    Random, Resource, ResourceDecl, ResourceFacts, ResourceKey, ResourceMake, ResourceRead,
    ResourceScope, ResourceSet, ResourceWrite, RollbackCopy, SettingsRead,
};
pub use room_to_free::RoomToFree;
pub use storage::BlockIndex;

pub use query::{Query, SameBits};
/// The module of the interface, none of whose types is predicted.
pub use registry::frozen::UI_MODULE;
pub use stage::{
    Access, AccessKey, AccessList, Activation, AloneReport, BlockRun, BuiltSystem, GraphSlot,
    GraphSystems, NeedBuild, NeedPlan, PhaseName, ReachRule, RowsAdded, RunCtx, STEP_GRAPH_RELOAD,
    SystemClasses, SystemDecl, SystemNeed, SystemOrder, SystemSetup, SystemView, TestWorld, WakeAt,
    conflicts,
};
/// The derivations and the attribute of the world, beside the traits of the same names:
/// `#[derive(Component)]`, `#[derive(Resource)]`, `#[derive(Event)]`, `#[derive(SameBits)]`,
/// `#[derive(SystemNeeds)]`, `component_set!`, `#[system]`.
pub use t3dd_ecs_macros::{
    Component, Event, Resource, SameBits, SystemNeeds, component_set, system,
};

#[doc(hidden)]
pub use stage::support as __support;

/// Fixed (format): the module of the world, which its nodes belong to and whose sets the facade
/// inscribes.
pub const MODULE_NAME: t3dd_base::ModuleName = t3dd_base::ModuleName("ecs");

/// Fixed (format): the channel of the journal of the world, which its crate writes and the facade
/// lists with its owner: another name than `MODULE_NAME`, a channel of the journal, that happens
/// to be the same word; one may change without the other.
pub const CHANNEL: &str = "ecs";
