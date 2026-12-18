# scene — 4. API publique
Index : [scene.md](001-scene-sommaire-et-validation.md)

## 4. API publique

Esquisses. Aucune API publique générique : les valeurs passent par `&dyn Reflect` et par les
colonnes effacées de `ecs.md` ; les éditions sont une énumération de données.

```rust
// ---- t3dd_scene: the "scene" module ----
pub static MODULE: ModuleDefinition;               // core.md §3.6 (amendment 4): name "scene", hosts editor, tool, game, server

t3dd_base::define_handle! { pub struct DocumentId; }   // session handle of an open document
pub struct DocumentKey(pub StableId);                    // persistent identity, written in the header
t3dd_base::define_handle! { pub struct ObjectSlot; }    // document-local row of an object
pub struct Revision(pub u64);
pub struct StepNumber(pub u64);

pub enum OpenMode { Edit, Play }
pub enum DocumentSource { Path(ProjectPath), Key(DocumentKey) }
pub enum ProjectionTarget { NewTrack { name: NameId }, Track(TrackId), None }
pub struct OpenRequest { pub source: DocumentSource, pub mode: OpenMode, pub target: ProjectionTarget,
                         pub read_only: bool, pub types: Option<TypeFilter> }   // types: selective decode (§3.10)

/// Global state of the module, outside any world: catalog of open documents (document -> edit
/// track), document index, running jobs. Lent like a module to node S2 of the main track's
/// service batch only (frame.md §3.8): one writer, no other reader.
pub struct SceneCatalog { /* catalog, index, jobs; capacity reserved when the module is enabled */ }
impl SceneCatalog {
    pub fn open(&mut self, request: OpenRequest, jobs: &dyn BackgroundRunner) -> Result<LoadTicket, SceneError>; // global
}

/// Private resource of a world (type not exported: no system can declare access to it).
/// In the edit track's world: the documents edited there, their histories, outboxes.
/// In any target world: its projection maps, loaded-scene records, and the receiving end of the
/// track's scene inbox (bounded queue: ready loads and projection packets, many producers).
pub(crate) struct EditedDocuments { /* documents, histories (t3dd_command generic store), maps, outboxes, inbox, projection buffer */ }

/// Node S4 "scene projection" of a track's service batch (frame.md §3.8): exclusive, world in &mut.
/// No lent session: everything per track lives in the world, so two tracks' batches never share state.
/// Reserves entity handles for a ready load, installs documents, applies whole groups under budget.
pub fn apply_pending(track: TrackId, world: &mut World, budget: StepBudget) -> ApplyProgress;
/// Read by the conductor before scheduling S4: one atomic load, set by the inbox's producers.
pub fn has_pending(track: TrackId, flags: &PendingFlags) -> bool;

/// Command handlers reach EditedDocuments through WorldAccess::with_resource_mut (ecs.md §3.16):
/// closure 1 edits the document and fills the projection buffer, taken out with its capacity;
/// the buffer is applied to the world outside the closure; closure 2 puts the buffer back.
pub(crate) fn plan(documents: &EditedDocuments, document: DocumentId, edit: &Edit) -> Result<ChangeSet, SceneError>; // pure
pub fn apply(world: &mut dyn WorldAccess, document: DocumentId, edit: &Edit, ctx: &mut EditCtx<'_>)
    -> Result<EditOutcome, SceneError>;                       // one step; projects into this world; queues packets
pub struct ProjectionPacket { pub document: DocumentKey, pub revision: Revision, pub changes: EncodedChangeSet }
pub fn save(world: &mut dyn WorldAccess, document: DocumentId, options: SaveOptions, ctx: &mut PersistCtx<'_>)
    -> Result<SaveTicket, SceneError>;                        // snapshot under budget, then background work
/// Public reads go through the world, never through the private type (no `private_interfaces`).
pub fn resolve_ref(world: &dyn WorldAccess, reference: &ObjectRef) -> Result<ResolvedObject, SceneError>;
pub fn resolved_form(world: &dyn WorldAccess, document: DocumentId, out: &mut dyn ResolvedSink)
    -> Result<ResolveReport, SceneError>;                     // §3.17
pub fn scan_types(file: &[u8]) -> Result<TypesUsed, SceneError>;   // block headers only, for project.module.suggest

pub enum Edit {
    CreateObjects { parent: Option<ObjectRef>, after: Option<ObjectRef>, objects: EditValues, copy_of: Option<ObjectRefs> },
    DestroyObjects { objects: ObjectRefs },
    SetObject { object: ObjectRef, name: Option<Text>, parent: Option<Option<ObjectRef>>, after: Option<ObjectRef> },
    AddComponent { object: ObjectRef, type_name: TypeName, value: Option<EditValue> },
    RemoveComponent { object: ObjectRef, type_name: TypeName },
    SetField { object: ObjectRef, type_name: TypeName, field: FieldPath, value: EditValue },
    CreateInstance { parent: Option<ObjectRef>, source: DocumentSource, variant: Option<NameId> },
    SetInstance { object: ObjectRef, variant: Option<Option<NameId>>, detach: bool },
    SetOverride { instance: ObjectRef, target: OverrideTarget, change: OverrideChange },
    RemoveOverride { instance: ObjectRef, selector: OverrideSelector },
    SetInclude { document: DocumentSource, present: bool },
    SetSetting { name: SettingName, value: Option<EditValue> },
    SetIdentity { scope: IdentityScope },
    ImportFromWorld { world: TrackId, objects: ObjectRefs, types: TypeFilter },
}
pub struct ChangeSet { /* ordered changes with their keys (object, type, field); counts per kind */ }

/// Where decoded records go: the document (edit mode) or the ECS spawn batches (play mode).
/// Component values are built by t3dd_reflect's ReflectReader, fed with value events that the
/// scene's syntax layer translates from toml_parser events (one component table at a time, §3.4).
/// Unknown fields come back through UnknownSink with the span of their whole value.
pub trait RecordSink {
    fn object(&mut self, head: &ObjectHead<'_>) -> Result<(), SceneError>;
    fn component(&mut self, key: ComponentKey, value: &dyn Reflect) -> Result<(), SceneError>;
    fn kept_block(&mut self, block: &KeptBlock<'_>);         // unknown, too new, invalid: verbatim text and reason
    fn end_object(&mut self);
}

/// Migration steps, declared by the module that owns the type (static data).
pub struct MigrationStep { pub type_name: &'static str, pub from: u32, pub to: u32, pub summary: &'static str,
                           pub action: StepAction, pub fixture: (&'static str, &'static str) }
pub enum StepAction { Ops(&'static [ValueOp]), Run(fn(&mut BlockValue) -> Result<(), MigrationError>),
                      Object(fn(&mut ObjectValue) -> Result<(), MigrationError>) }
pub enum ValueOp { RenameField { from: &'static str, to: &'static str }, RemoveField { name: &'static str, keep: bool },
                   AddField { name: &'static str, value: &'static str }, ScaleNumber { field: &'static str, factor: f64 },
                   RenameVariant { field: &'static str, from: &'static str, to: &'static str } }

// ---- taken from commandes.md §3.8.2 (b561a7d): the generic history lives in t3dd_command ----
/// One undo step of one document kind. Object-safe: the history store is generic.
/// The scene implements it; `Continue` lets a long step go on at the next boundary.
pub enum UndoProgress { Done, Continue }   // defined in t3dd_command
pub trait UndoEntry: Send {
    fn label(&self) -> CommandName;
    fn bytes(&self) -> usize;
    fn keys(&self) -> &[ChangeKey];                                  // for selective undo conflicts
    fn revert(&self, target: &mut dyn DocumentAccess, ctx: &mut UndoCtx<'_>) -> Result<UndoProgress, CommandError>;
    fn reapply(&self, target: &mut dyn DocumentAccess, ctx: &mut UndoCtx<'_>) -> Result<UndoProgress, CommandError>;
    fn absorb(&mut self, next: &dyn UndoEntry) -> bool;              // gesture coalescing, in place
}
pub struct ChangeKey { pub object: StableId, pub component: u32, pub field: u32 }   // stable-name and path hashes
pub enum ObjectRef { Stable(StableId), Path { document: Option<DocumentKey>, path: Text }, Handle(EntityHandle) }
impl ObjectRef { pub fn parse(text: &str) -> Result<Self, SceneError>; pub fn write_text(&self, out: &mut String); }

pub enum SceneError { FormatTooNew, ParseFailed(SourceSpot), TypeVersionTooNew(SourceSpot), MigrationMissing(SourceSpot),
                      CompositionCycle, DocumentNotFound, ObjectIdDuplicate, DocumentIdDuplicate, AmbiguousPath,
                      ReadOnly, UnsavedChanges, FileChangedOnDisk, Conflict(ConflictReport), DepthExceeded, WrongTrack(TrackId),
                      Reflect(ReflectError), Ecs(EcsError) }
pub struct SourceSpot { pub file: ProjectPath, pub line: u32, pub column: u32, pub object: Option<StableId> }
```

Ajouts de la seconde passe (§3.19, §3.20), esquisses :

```rust
// format::syntax and merge compile without the `engine` option (no world, no reflection)
pub struct SourceTree { /* header, settings by key, includes, variants, objects by StableId:
                           keys, blocks by stable type name (+ read version), fields by key,
                           overrides and tracks by (target, component, field), meta by key, comments */ }
pub fn read_source_tree(text: &str, out: &mut SourceTree) -> Result<(), SceneError>;   // syntax only
pub enum ConflictKind { Field, Key, Override, Track, Meta, Comment, RemovedAndChanged, DuplicateId,
                        VersionSplit, LayoutChanged }
pub struct MergeConflict { pub kind: ConflictKind, pub object: Option<StableId>, pub component: Option<Text>,
                           pub field: Option<Text>, pub base: Option<Text>, pub ours: Option<Text>, pub theirs: Option<Text> }
pub struct MergeReport { pub conflicts: Vec<MergeConflict> /* tool side, out of any frame */ }
/// Three-way merge by identity, component and field; the output is canonical, never with markers.
pub fn merge3(base: &SourceTree, ours: &SourceTree, theirs: &SourceTree,
              out: &mut String, report: &mut MergeReport) -> Result<(), SceneError>;
pub enum DiffEntryKind { ObjectAdded, ObjectRemoved, ObjectMoved, ObjectRenamed, ComponentAdded, ComponentRemoved,
                         ComponentMigrated, FieldChanged, OverrideChanged, TrackChanged, MetaChanged, SettingsChanged }
pub fn diff_trees(a: &SourceTree, b: &SourceTree, sink: &mut dyn FnMut(&DiffEntry));   // readable paths in each entry
// SceneError gains: AssetPathRefused(SourceSpot), PathTooLong, ReservedKeyKept (a warning), ConflictsPresent
```

Ajouts de la troisième passe (§3.22), esquisses :

```rust
// cells (§3.22.1): fingerprint of the cooked authority content and its generation version
pub struct CellFingerprint(pub ContentHash);
/// Pure: the same canonical source and the same delta give the same batch, byte for byte; runs off the step.
pub fn project_cell(source: &SourceTree, delta: Option<&SourceTree>, out: &mut CreationBatch) -> Result<CellProjection, SceneError>;
pub struct CellProjection { pub version: ContentHash /* fingerprint and delta, for BatchOrigin::Cell */, pub objects: u32 }
// in-memory serialisation, the second input of the migration step (§3.22.5)
impl SourceTree { pub fn from_world_saved(world: &World, types: &TypeFilter, out: &mut SourceTree) -> Result<(), SceneError>; }
// game save (§3.22.6): photo at the boundary of the authority track, written in the background through persist
pub struct SavePhoto { /* block copies of the columns that carry saved fields; capacity kept */ }
pub fn take_save_photo(world: &World, out: &mut SavePhoto) -> Result<SavePhotoReport, SceneError>;  // one step, never cut
pub fn write_save(photo: &SavePhoto, ctx: &mut PersistCtx<'_>, target: &SaveTarget) -> Result<(), SceneError>;  // background task
// SceneError gains: CellDeltaBaseChanged, LiteralTextRefused(SourceSpot), SaveNewerThanGame { file: u32, game: u32 }
```

