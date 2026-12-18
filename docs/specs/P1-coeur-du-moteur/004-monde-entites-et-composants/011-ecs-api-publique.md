# ecs — 4. API publique
Index : [ecs.md](001-ecs-sommaire-et-validation.md)

## 4. API publique

Esquisses. Les génériques des API publiques se limitent à trois familles, chacune justifiée
pour D14 : les **conteneurs typés** (`ComponentStore<T>`, `Column<T>`), petits et mis en
ligne, comme ceux de `core.md` ; les **accès typés** à un magasin ou à une ressource
(`TrackedMut<T>`, tranches), qui ne sont qu'une conversion vérifiée et une tranche ; les **paramètres
de système** (`Query<'w, D, F>`, `ResourceRead<T>`…), de vrais types dont les accès passent par deux
traits, avec des implémentations sur des n-uplets limitées à `RowAccess` et à 8 éléments
(§6.6). Tout le reste (registre, archétypes, plan d'application, journal, table de hiérarchie)
est non générique et passe par `dyn ErasedStore`.

```rust
// ---- t3dd_reflect (no third-party dependency; `serde` without derive under feature "serde") ----
pub struct TypeDesc {
    pub stable_name: &'static str,            // "physics.rigid_body"
    pub version: u32,
    pub aliases: &'static [&'static str],
    pub kind: TypeKind,                       // Struct, Enum, Tuple, Opaque
    pub fields: &'static [FieldDesc],
    pub variants: &'static [VariantDesc],
    pub shape_hash: u64,                      // from field names and kinds, at compile time
    pub default_value: Option<fn() -> Box<dyn Reflect>>,   // tools and loading only, never in a frame
    #[cfg(feature = "descriptions")] pub texts: &'static TypeTexts,
}
pub struct FieldDesc {
    pub name: &'static str, pub kind: fn() -> &'static TypeDesc, pub value_kind: ValueKind,
    pub range: Option<NumericRange>, pub length: Option<LengthRange>,
    pub pattern: Option<&'static TextPattern>,  // accordé par l'amendement 31 point 36 : un &'static str avant
    pub unit: Option<Unit>, pub flags: FieldFlags,           // saved, replicated, read_only, entity_ref, world_position
    pub quantize: Option<&'static str>,                      // name of a setting (reglages.md)
    #[cfg(feature = "descriptions")] pub texts: &'static FieldTexts,
}
pub enum ValueKind { Bool, Int { bits: u8, signed: bool }, Float { bits: u8 }, Text, Name, StableId,
                     EntityHandle, WorldPosition, Composite, List, Optional }
pub trait Reflect: std::any::Any + Send + Sync {
    fn type_desc(&self) -> &'static TypeDesc;
    fn field(&self, index: usize) -> Option<&dyn Reflect>;
    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect>;
    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError>;
    fn visit(&self, visitor: &mut dyn ValueVisitor);
}
pub trait ValueVisitor { /* begin/end composite, one method per scalar ValueKind, list items */ }
pub use t3dd_base::FieldPath;              // amendment 1: defined in t3dd_base (core.md §3.3), meaning of each rank here (§3.14)
pub fn write_path_names(root: &'static TypeDesc, path: &FieldPath, out: &mut dyn core::fmt::Write) -> core::fmt::Result;  // `/spawn/count`
pub fn resolve_mut<'a>(root: &'a mut dyn Reflect, path: &FieldPath) -> Result<&'a mut dyn Reflect, ReflectError>;
pub fn check_bounds(field: &FieldDesc, value: &dyn Reflect) -> Result<(), ReflectError>;
pub fn check_fields_bounds(value: &dyn Reflect) -> Result<(), ReadError>;   // amendment 63: every field, as the reader of JSON reads it
pub fn holds_bounds(desc: &'static TypeDesc) -> bool;                     // amendment 63: whether a value of the type can be refused
pub enum ReflectError { TypeMismatch, NoSuchField, OutOfRange, TooLong, PatternMismatch, ReadOnly, PathTooLong }   // PathTooLong: amendment 1
pub struct VariantDesc { pub name: &'static str, pub aliases: &'static [&'static str], pub fields: &'static [FieldDesc] }
/// One reader of meaning for every format: fed value events, no serde needed (toml_parser, toml_edit).
pub struct ReflectReader<'a> { /* target: &'a mut dyn Reflect, path stack, unknown-field policy */ }
impl<'a> ReflectReader<'a> {
    pub fn new(target: &'a mut dyn Reflect, unknown: UnknownFields<'a>) -> Self;  // Refuse | Keep(&mut dyn UnknownSink)
    pub fn push(&mut self, event: ValueEvent<'_>, span: TextSpan) -> Result<(), ReadError>;  // path, range, span
    pub fn finish(self) -> Result<(), ReadError>;
}
pub trait UnknownSink { fn keep(&mut self, path: &FieldPath, name: &str, value_span: TextSpan); }  // caller slices its text
pub enum ValueEvent<'t> { TableStart, TableEnd, Key(&'t str), ListStart, ListEnd,
                          Int(i64), Float(f64), Bool(bool), Text(&'t str) }
#[cfg(feature = "serde")] pub struct ValueToSerde<'a>(pub &'a dyn Reflect);              // impl serde::Serialize, over visit
#[cfg(feature = "serde")] pub struct ReflectSeed<'a> { pub target: &'a mut dyn Reflect,   // impl serde::de::DeserializeSeed,
                                                       pub unknown: UnknownFields }       // translates to ReflectReader events
// t3dd_reflect_macros
// #[derive(Reflect)] with #[reflect(name, version, alias, rename, skip, default, range, length,
//                                   pattern, unit, replicate, quantize, read_only, editor(..))]
// alias(..) is accepted on types, fields and enum variants

// ---- t3dd_ecs ----
t3dd_base::define_handle! { pub struct EntityHandle; }
impl EntityHandle { pub const DANGLING: EntityHandle; }   // index u32::MAX, never handed out: always Stale
pub struct PendingEntity(/* rank in the writer's lane: no EntityHandle until applied */);
pub struct ObjectLink { pub document: StableId, pub object: StableId }   // reflected, kind object_link
pub struct ComponentKey(u16);  pub struct ArchetypeId(u32);  pub struct WorldVersion(pub u64);
pub enum Storage { Dense, Keyed }  pub enum Tracking { Rows, Chunks }  pub enum Role { Authored, Runtime, Derived }
#[diagnostic::on_unimplemented(message = "`{Self}` is not a component", note = "derive `Component` on it")]
pub trait Component: Reflect + Sized { const DECL: &'static ComponentDecl; }
pub struct ComponentDecl { pub desc: &'static TypeDesc, pub storage: Storage, pub tracking: Tracking,
                           pub toggle: bool, pub role: Role, pub replicated: bool, pub erased: fn() -> Box<dyn ErasedStore>,
                           pub detached: fn() -> Box<dyn DetachedColumn> }
/// A typed column outside any archetype (scene documents, creation batches).
pub trait DetachedColumn: std::any::Any + Send + Sync {
    fn push_reflected(&mut self, value: &dyn Reflect) -> Result<u32, EcsError>;
    fn row(&self, row: u32) -> &dyn Reflect;
    fn row_mut(&mut self, row: u32) -> &mut dyn Reflect;
    fn swap_remove(&mut self, row: u32);
    fn copy_rows_to(&self, rows: &[u32], dest: &mut dyn DetachedColumn) -> Result<(), EcsError>;  // NotCopyable unless Clone
    fn len(&self) -> u32;
}
pub struct CreationBatch { /* sections (archetype, one DetachedColumn per type), handles, group table */ }
pub enum BatchOrigin { World, Service { owner: ModuleName }, Cell { cell: CellKey, version: ContentHash } }
// one log entry per batch application; Service raises the rollback floor; Cell is cut by counts and replayed, never raises it
impl CreationBatch {
    pub fn section(&mut self, types: &[ComponentKey]) -> SectionId;
    pub fn column(&mut self, section: SectionId, key: ComponentKey) -> &mut dyn DetachedColumn;
    pub fn use_reserved(&mut self, section: SectionId, handles: &[EntityHandle]);
    pub fn group(&mut self, spans: &[(SectionId, u32, u32)]);   // never cut; applied in this order
}
pub struct ResourceDecl { pub desc: &'static TypeDesc, pub changes_every_step: bool,
                          pub trim: Option<fn(&mut dyn std::any::Any, &mut TrimReport)>, /* … */ }
pub struct ComponentSet { pub module: &'static str, pub components: &'static [&'static ComponentDecl],
                          pub resources: &'static [&'static ResourceDecl], pub events: &'static [&'static EventDecl] }

/// The world: an owned value (Send, movable into a batch, frame.md), no global state.
pub struct World { /* the one Arc<WorldCells> (never public) + what only the owner touches */ }
impl World {
    pub fn new(types: &FrozenTypes, rules: &EcsRules) -> Result<Self, EcsError>;   // = with_reserved_id(WorldId::reserve(), ..)
    pub fn with_reserved_id(id: ReservedWorldId, types: &FrozenTypes, rules: &EcsRules) -> Result<Self, EcsError>; // consumes it
    pub fn id(&self) -> WorldId;
    pub fn storage_binding(&self) -> Result<StorageBinding, EcsError>;   // time 2 (bound), out of a step only: ShareInStep otherwise
    // exclusive access: an exclusive node of a step or of the service batch, or a test
    pub fn create_now(&mut self, values: &mut dyn ComponentBundle) -> Result<EntityHandle, EcsError>;
    pub fn destroy_now(&mut self, entity: EntityHandle) -> Result<(), EcsError>;
    pub fn insert_reflected(&mut self, entity: EntityHandle, key: ComponentKey, value: &dyn Reflect) -> Result<(), EcsError>;
    pub fn read_reflected(&self, entity: EntityHandle, key: ComponentKey) -> Result<BorrowedValue<'_>, EcsError>;
    pub fn reserve_entities(&mut self, out: &mut [EntityHandle]) -> Result<(), EcsError>;  // exclusive, deterministic; caller's slice, no allocation
    pub fn apply_creation_batch(&mut self, batch: &mut CreationBatch, origin: BatchOrigin) -> BatchProgress;  // whole groups; World and Cell: rows bound, Service: clock budget
    pub fn find_stable(&self, id: StableId) -> Option<EntityHandle>;
    pub fn type_by_name(&self, stable_name: &str) -> Result<ComponentKey, EcsError>;   // aliases, then ModuleAbsent
    pub fn fingerprint(&self, form: FingerprintForm) -> ContentHash;   // Layout | Content; by stable names
    pub fn written_in(&self, step: VersionRange, executed: &NodeSet) -> bool;   // bilan: O(types written), no shared counter
    pub fn abandon_step(&mut self);   // leaves an open step without a bilan (Failed run): deferred records and sent commands of the step dropped, lanes keep their capacity; no-op out of a step
    pub fn drain_sent_commands(&mut self, sink: &mut dyn SentCommandSink);       // boundary of step k+1, key order
    pub fn status(&self) -> WorldStatus;
    pub fn trim(&mut self, scope: TrimScope, report: &mut TrimReport); // service batch, exclusive node of S5: what is not a store (lanes, queues, plan lists, journal, resources by ResourceDecl::trim)
    // without a scheduler (tests, tools): the same nodes, one after the other, on this thread
    pub fn run_system_alone(&mut self, system: &SystemDecl) -> Result<RunReport, EcsError>;
    pub fn write_queued_now(&mut self) -> Result<ApplyReport, EcsError>;
}
/// The nodes this design gives to the step graph (ordonnanceur.md: FrameTask; exclusive nodes per R1).
pub fn apply_nodes(world: WorldId, point: ApplyPoint) -> ApplyNodes;   // compiled without the world   // AfterSimulate | AfterReact: plan ▪, stores, entities ▪
/// S5 of the service batch: one parallel node per store (spare blocks, key-store pages), by its StorageShare; bound like any node.
pub fn trim_nodes(world: WorldId) -> TrimNodes;   // compiled without the world (amendment of 2026-11-19)
impl t3dd_settings::SettingsPublisher for World { /* step 1c: field_mut writes, type version, old texts moved out */ }
impl t3dd_command::WorldRead for World { /* with_resource, as_any (&World) */ }
impl t3dd_command::WorldAccess for World { /* with_resource_mut, as_any_mut (&mut World) */ }
/// What the boundary read node reads through, inside its tasks: shared, checked borrows, never waits
/// (amendment 26 point 1: the share itself, no view type between).
impl t3dd_command::WorldRead for StorageShare { /* with_resource, as_any (the share) */ }
/// The table of boundary reads of a track (commandes.md), kept as a resource of its world.
pub struct BoundaryReadsResource(pub t3dd_command::BoundaryReads);
pub enum EcsError { Stale, Reserved, ShareInStep, BindingOpen, NoComponent, UnknownType, ModuleAbsent { module: &'static str }, Reflect(ReflectError),
                    IdentityTaken { existing: EntityHandle }, NotCopyable, Full, Busy,
                    AccessConflict { system: &'static str, other: &'static str } }

/// Form B (§3.9): one per world, crate-private; nodes reach it through a StorageShare.
pub(crate) struct WorldCells { /* stores: [AtomicRefCell<Box<dyn ErasedStore>>], type versions, chunk cells,
                           deferred lanes, plan lists, entities, archetypes, hierarchy table */ }
/// What other crates' nodes hold (frame.md publication, commandes.md boundary reads): no Clone, no Arc exposed.
pub struct StorageShare { /* Arc<WorldCells>, private */ }
/// Lives only while a graph is bound (service batch, node S6 or S2): 'static, no Clone; a step will not open while one lives.
#[derive(Clone, Copy, PartialEq, Eq)] pub struct WorldId(/* u64, private */);
impl WorldId { pub fn reserve() -> ReservedWorldId; }   // no world needed, never waits: one relaxed fetch_add on a process counter
pub struct ReservedWorldId(/* WorldId; neither Clone nor Copy: one world per reservation */);
impl ReservedWorldId { pub fn id(&self) -> WorldId; }   // what graph compilation gives each node; nothing to return if unused
pub struct StorageBinding { /* Arc<WorldCells> and its WorldId, private */ }
impl StorageBinding { pub fn share(&mut self) -> StorageShare; }   // one per node that reaches the storage
// a node of this design: `share: Option<StorageShare>`, empty from compile to bind; its FrameTask::bind does
// `binding.downcast_mut::<StorageBinding>()`, compares its WorldId to the one given at compile time, else BindError { code: ecs.bind_wrong_value }
impl StorageShare {
    pub fn read_store(&self, key: ComponentKey) -> Result<StoreRead<'_>, EcsError>;   // checked, never waits
    // a resource is read through `WorldRead` (above): no second method of the same signature
}
pub trait ErasedStore: std::any::Any + Send + Sync {
    fn replay(&mut self, moves: &StoreMoves, lanes: &DeferredLanes);   // a store node, exclusive on this store
    fn column_len(&self, column: ColumnIndex) -> usize;
    fn read_reflected(&self, column: ColumnIndex, row: u32) -> &dyn Reflect;
    fn release_spare_chunks(&mut self, keep: usize) -> usize;
}
pub struct ComponentStore<T> { /* column_of_archetype, columns: Vec<Column<T>> */ }
pub struct TrackedMut<'a, T> { /* &'a mut T, &'a mut u32 row mark, version offset, &'a mut bool "store changed" for the task */ }
impl<T> std::ops::DerefMut for TrackedMut<'_, T> { /* marks the row only here */ }
impl<T: PartialEq> TrackedMut<'_, T> { pub fn set_if_changed(&mut self, value: T) -> bool; }
impl TrackedMut<'_, Placement> { pub fn mark_jump(&mut self); }                // teleport bit (frame.md §3.9)
pub struct ChunkWrite<'a, T> { /* rows, marks, offset */ }
impl<T: PartialEq + Copy> ChunkWrite<'_, T> {
    pub fn write_tracked(&mut self, f: impl Fn(&T) -> T);               // compare-and-select, branch-free
    pub fn write_all(&mut self) -> &mut [T];                            // bulk: marks the whole chunk, declared
}

// system parameters: real types, accesses through traits (essai C)
#[diagnostic::on_unimplemented(message = "`{Self}` cannot be read by a query")]
pub trait RowAccess { fn accesses(out: &mut AccessList); /* fetch for a chunk */ }   // &T, &mut T, Option<&T>, tuples up to 8
#[diagnostic::on_unimplemented(message = "`{Self}` is not a system parameter")]
pub trait SystemNeed { fn accesses(out: &mut AccessList); /* fetch for a task */ }
pub struct Query<'w, D: RowAccess, F: RowFilter = ()> { /* matched archetypes, this task's chunk range */ }
impl<'w, D: RowAccess, F: RowFilter> Query<'w, D, F> {
    pub fn for_each_chunk(&mut self, f: impl FnMut(ChunkView<'_, D>));   // tracked writes
    pub fn for_each_run(&mut self, f: impl FnMut(ChunkView<'_, D>));     // under Enabled<T>: one view per run
    pub fn for_each(&mut self, f: impl FnMut(D::Item<'_>));
    pub fn for_each_changed(&mut self, since: WorldVersion, f: impl FnMut(D::Item<'_>));
    pub fn get(&self, entity: EntityHandle) -> Result<D::ReadItem<'_>, EcsError>;
}
pub struct ResourceRead<'w, T>;  pub struct ResourceWrite<'w, T>;  pub struct EventInbox<'w, E>;  pub struct EventOutbox<'w, E>;
pub struct WakeAt<'w>;                                         // pose the step at which to be called back
pub struct ReduceInOrder<'w, V>;                               // float sums, pairwise tree aligned on row rank (§3.8)
pub struct DeferredWriter<'w> { /* this participant's lane and this chunk's cell; obtained through a chunk or row view */ }
impl DeferredWriter<'_> {
    pub fn create(&mut self, values: &mut dyn ComponentBundle) -> PendingEntity;
    pub fn destroy(&mut self, entity: EntityHandle);
    pub fn insert<T: Component>(&mut self, target: EntityTarget, value: T);   // EntityHandle or PendingEntity
    pub fn remove(&mut self, entity: EntityHandle, key: ComponentKey);
    pub fn set_ref(&mut self, entity: EntityHandle, field: FieldPath, pending: PendingEntity);
    pub fn send<C: TypedCommand>(&mut self, args: C::Args);   // same lane, same key; const-checked: C sendable by systems
}
pub enum AccessKey { Component(ComponentKey), Resource(ResourceKey), Event(EventKey), Structural }
pub enum AccessMode { Read, Write }
pub enum Activation { OnChange, EveryStep, AtDeadline, Always }
pub struct SystemDecl {
    pub name: &'static str, pub module: &'static str,
    pub build: fn(&SystemSetup) -> Result<BuiltSystem, EcsError>,   // gathers accesses, makes the node
    pub exclusive: bool, pub order: &'static [OrderConstraint], pub phase: PhaseName,   // names owned by frame.md
}
pub struct SystemSetup<'a> { pub world: WorldId, pub types: &'a FrozenTypes, /* phase, rules */ }   // compile time, no world
pub struct BuiltSystem { pub accesses: AccessList, pub activation: Activation, pub node: Box<dyn t3dd_tasks::FrameTask> }
pub fn conflicts(a: &AccessList, b: &AccessList) -> bool;

// spatial (socle)
pub struct Placement { pub position: WorldPosition, pub rotation: Quat, pub scale: Vec3 }
pub struct GlobalPlacement { pub position: WorldPosition, pub linear: Mat3 }   // affine: carries shear
pub struct ParentLink { pub parent: EntityHandle }
pub struct HierarchyLinks { /* first_child, next_sibling, previous_sibling, depth */ }
// identities and replication data (socle)
pub struct StableIdentity(pub StableId);  pub struct Name(pub NameId);
pub struct Authority { pub owner: MachineId }  pub struct ReplicationGroup(pub u32);

// t3dd_ecs_macros
// #[derive(Component)] #[component(storage = "keyed", tracking = "chunks", toggle, role = "runtime")]
// #[derive(Component)] #[component(role = "authored", replicated)]  // tracked by row; tracking = "chunks" here is refused
// #[derive(Resource)] #[resource(changes_every_step)], #[derive(Event)], #[derive(SystemNeeds)],
// component_set!(module: A, B, C), #[system(module = "physics", after = "physics.collide")]
```

Esquisse d'un système, pour fixer l'usage (signatures seulement) :

```rust
type Movers<'w> = Query<'w, (&'w mut Placement, &'w Velocity), Enabled<Moving>>;   // an alias works

#[system(module = "physics")]
fn integrate(mut movers: Movers<'_>, step: ResourceRead<'_, SimStep>, _clock: ResourceRead<'_, SimClock>) {   // reads SimClock: every step
    let dt = step.seconds;
    movers.for_each_run(|mut run| {                        // one contiguous run of enabled rows at a time
        let (placements, velocities) = run.split();
        placements.write_tracked_with(velocities, |p, v| p.advanced(v, dt));   // marks only changed rows
    });
}

#[test]
fn integrate_moves_only_moving_bodies() {
    let mut world = TestWorld::with(&[Placement::DECL, Velocity::DECL, Moving::DECL]);
    /* create_now a few entities */
    world.run_system_alone(&INTEGRATE).unwrap();             // plan + run on this thread, no scheduler
    /* assert placements; assert world.change list */
}
```

Ajouts de DEC-136 (§3.17), esquisses :

```rust
// shape, always present (socle)
// ComponentDecl and ResourceDecl gain: pub predicted: bool
pub const ROLLBACK_BUILT: bool = cfg!(feature = "rollback");        // read once, when types are registered
pub const REPLICATION_BUILT: bool = cfg!(feature = "replication");  // forced row marks only when true
pub struct Predicted;                                   // toggle component: this entity is predicted here
pub struct WorldSeed(pub [u64; 2]);                     // resource, predicted, Copy; set at world creation
pub struct Random<'w> { /* &WorldSeed only: no state written */ }
// third pass (§3.22.4): the identity of a generated object, the same values as the generation draw
pub struct RuleId(pub u32);   // fingerprint of the rule's stable name
pub fn generated_id(seed: &WorldSeed, cell: CellKey, rule: RuleId, index: u32) -> StableId;   // t3dd_math::draw with key_from_seed(seed), four words
impl Random<'_> { pub fn draw(&self, key: u64, tick: TickIndex, index: u32) -> [u32; 4]; }   // t3dd_math::draw, key = key_from_seed(WorldSeed), once per world, never stored
/// A predicted resource that is not Copy: fixed capacity, copied into a reserve taken at creation.
pub trait RollbackCopy { fn copy_into(&self, dst: &mut Self); }   // must not allocate
pub struct PlayersResource(pub t3dd_command::PlayerTable);  // created with each world; RollbackCopy
pub enum AuthorityCheck { Off, Remote }                  // ecs.authority.check, per world
pub enum IdentityKeys { Layout, Identity }              // index, or NetIdentity then StableIdentity
impl World {
    pub fn local_machine(&self) -> MachineId;
    /// Refused while a graph is bound to the world (amendment 25 points 31 (c), 32 (b)).
    pub fn set_authority_check(&mut self, mode: AuthorityCheck) -> Result<(), EcsError>; // L5; the setting (L8) only calls it
    /// Ordered by stable type name, never by ComponentKey (local to a build).
    pub fn fingerprint_components(&self, filter: &ComponentFilter, keys: IdentityKeys,
                                  out: &mut [(&'static str, ContentHash)]) -> usize;  // NaN canonical
    pub fn require_log_window(&mut self, reader: LogReaderId, ticks: u32) -> Result<(), EcsError>; // generic: replication, rollback; past the bound of ecs.log.retained_ticks: refused (amendment 25 point 33 (c))
    pub fn set_removed_row_sink(&mut self, store: ComponentKey, sink: Box<dyn RemovedRowSink>);  // service batch
    pub fn release_index(&mut self, index: u32);                             // an index the sink held
    pub fn set_record_check(&mut self, check: Option<Box<dyn RecordCheck>>);  // read once per application
}
pub trait RecordCheck: Send {                            // plan node; one lane = one system, one participant
    fn check(&mut self, system: SystemId, record: &DeferredRecord) -> RecordVerdict;   // Keep | Refuse
}
pub trait RemovedRowSink: Send {                         // called by a store node before a row is dropped
    fn take_row(&mut self, entity: EntityHandle, row: &mut dyn DetachedColumn, at: u32);
    fn on_destroy(&mut self, entity: EntityHandle) -> IndexFate;              // Free | Hold
}
// #[component(predicted)] (Copy, dense, rows), #[resource(predicted)], #[system(predicted)]
// SystemSetup gains: pub resim: bool, pub authority: AuthorityCheck — Remote leaves authority-only systems out

// mechanism, feature "rollback" (lot L10 only)
#[cfg(feature = "rollback")]
impl World {
    pub fn rollback_window(&self) -> u32;                                   // 0: this world captures nothing
    pub fn set_rollback_scope(&mut self, scope: RollbackScope);             // All | Marked; called by frame.resim.enable
    pub fn rollback_to(&mut self, tick: TickIndex) -> Result<RollbackReport, EcsError>;  // exclusive
    pub fn rollback_status(&self) -> RollbackStatus;                        // floor, newest, bytes, restores
}
#[cfg(feature = "rollback")]
pub fn capture_nodes(world: WorldId) -> CaptureNodes;   // one parallel node per predicted store, next to publish
// EcsError gains: RollbackTooOld { floor: TickIndex }, RollbackBeforeLoad { at: TickIndex, owner: ModuleName }, RollbackOff
```

Ajouts de la seconde passe (§3.3, §3.8, §3.14, §3.17.2, §3.18 à §3.20), esquisses :

```rust
// t3dd_reflect: ValueKind gains Relation, AssetRef, Rate, Timecode, TimecodeFormat (Rate, Timecode, TimecodeFormat, ColorSpace,
// PhotometricUnit are core.md types, t3dd_base); FieldDesc gains `color_space: Option<ColorSpace>`;
// Unit's closed list takes the PhotometricUnit values; TypeTexts gains `display: Option<Display>`.

// identity (socle)
pub use t3dd_base::AssetId;                               // AssetId(u128), defined in core.md (core-L1); 32 lowercase hex digits
pub struct AssetRef(pub AssetId);                         // reflected, kind asset_ref; what a document stores
t3dd_base::define_handle! { pub struct AssetHandle; }     // runtime only, given by P4's registry

// structure observer (L3 point, crate-private), now told where an application comes from
pub(crate) enum AppliedFrom { StepPoint, Batch { origin: BatchOrigin, births: (u32, u32) } }

// relations (§3.18)
pub enum RelationTargets { One, Many }
pub enum OnTargetDestroyed { Remove, DestroySource, KeepDangling }   // default of ecs.relation.on_target_destroyed
pub struct Related<'w, R> { /* the pair store of R, borrowed like a component store */ }
impl<R: Relation> Related<'_, R> {
    pub fn targets_of(&self, source: EntityHandle) -> PairIter<'_, R>;   // no allocation
    pub fn sources_of(&self, target: EntityHandle) -> PairIter<'_, R>;   // the inverse index
}
impl DeferredWriter<'_> {
    pub fn relate<R: Relation>(&mut self, source: EntityTarget, target: EntityTarget, payload: R::Payload);
    pub fn unrelate<R: Relation>(&mut self, source: EntityHandle, target: EntityHandle);
    // bulk (§3.19): one record each, unfolded at the plan node in query order
    pub fn destroy_matching(&mut self, filter: &'static QueryFilter);
    pub fn insert_matching<T: Component + Copy>(&mut self, filter: &'static QueryFilter, value: T);
    pub fn remove_matching(&mut self, filter: &'static QueryFilter, key: ComponentKey);
    pub fn create_n(&mut self, template: &mut dyn ComponentBundle, n: u32) -> PendingRange;
    pub fn regroup<K: GroupKey>(&mut self, entity: EntityHandle, key: K);   // moves the row to another group
}
impl<'w, D: RowAccess, F: RowFilter> Query<'w, D, F> {
    pub fn groups(&self) -> GroupIter<'_>;                                   // ascending keys
    pub fn group(&mut self, key: u32) -> Option<GroupView<'_, D>>;           // only this group's chunks
}
// passage between worlds (§3.19)
pub enum ExtractMode { Move, Copy }
pub struct ExtractSelection<'a> { /* entities or a filter; closed by hierarchy; follow: &'a [ComponentKey] */ }
impl World {
    pub fn relate_now(&mut self, relation: ComponentKey, source: EntityHandle, target: EntityHandle,
                      payload: &dyn Reflect) -> Result<(), EcsError>;
    pub fn unrelate_now(&mut self, relation: ComponentKey, source: EntityHandle, target: EntityHandle) -> Result<(), EcsError>;
    pub fn extract(&mut self, selection: &ExtractSelection<'_>, mode: ExtractMode,
                   out: &mut CreationBatch) -> Result<ExtractReport, EcsError>;   // exclusive; dangling_refs, types_absent
}
// #[component(relation(targets = "many", on_target_destroyed = "remove"))], #[component(group_key)],
// #[component(cosmetic)], #[system(cosmetic)]; #[system(predicted)] refuses the closed list of
// platform math calls in its body (sin, cos, tan, exp, ln, powf, mul_add…)

// families with a cadence and a budget (§3.9; the family, gate state and recorded quota are frame.md's)
// SystemDecl gains `pub family: Option<&'static str>`, filled by #[system(family = "npc_decide")]; the text follows the
// NameKey grammar [a-z][a-z0-9_]*, 1..=31 bytes (checked by the derivation; frame.md's SystemFamily.name is a NameKey);
// refused on an exclusive system (ecs.family_on_exclusive).
pub trait SystemNeed {
    fn accesses(out: &mut AccessList);
    fn gate(&self) -> bool { true }   // read once by the plan, before version checks; frame's StepQuota overrides it
    /* fetch for a task */
}

// mechanism, feature "full-photo" (lot L10 only; "rollback" turns it on; third pass: also the reload photo of P7)
#[cfg(feature = "full-photo")]
impl World {
    pub fn capture_full(&self, out: &mut FullPhoto) -> Result<(), EcsError>;    // block copies, reserve kept
    pub fn restore_full(&mut self, photo: &FullPhoto) -> Result<RollbackReport, EcsError>;  // same handles
}
// EcsError gains: CosmeticReadByPredicted { system: &'static str, ty: &'static str }, PairRunning
```

Ajouts de la troisième passe (§3.22), esquisses :

```rust
// identity (L3): hierarchical cell key, one word; width chosen when the game is built
#[cfg(not(feature = "cell-key-128"))] pub struct CellKey(u64);   // level 6, x 20, y 18, z 20 bits, signed
#[cfg(feature = "cell-key-128")]      pub struct CellKey(u128);  // level 8, x 40, y 40, z 40 bits, signed
impl CellKey {
    pub fn new(level: u8, x: i64, y: i64, z: i64) -> Result<CellKey, EcsError>;   // ecs.cell_key_out_of_range
    pub fn level(self) -> u8;  pub fn x(self) -> i64;  pub fn y(self) -> i64;  pub fn z(self) -> i64;
    pub fn write_text(self, out: &mut CellKeyText);  pub fn parse(text: &str) -> Result<CellKey, EcsError>;  // "L3:12,-4,0"
}   // no From, no Into, no arithmetic; Ord is the packed word (level, then x, y, z)
// t3dd_reflect (L1): ValueKind gains CellKey and TextKey (a localisation key, never shown as is)

// changes, for subscriptions (L4): rows of one type marked since a version, unmarked chunks skipped
impl World { pub fn changed_rows(&self, key: ComponentKey, since: WorldVersion) -> ChangedRows<'_>; }  // no allocation

// #[component(relation(targets = "one", on_target_destroyed = "destroy_source", ordered))]: payload carries an
// order key (u32); sources_of() yields children in that order, then in pose order
// #[event(presentation)]: the event carries PresentationKey { source: StableIdentity, kind: EventKey, tick: TickIndex, rank: u32 },
// emitted again with the same key by a resimulation; consumers (effects, audio) skip keys already played
// EcsError gains: CellKeyOutOfRange, RollbackCellUnavailable { cell: CellKey }, UiTypePredicted { ty: &'static str }
```

