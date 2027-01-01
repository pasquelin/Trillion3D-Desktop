# scene — 4. API publique
Index : [scene.md](001-scene-sommaire-et-validation.md)

## 4. API publique

Esquisses. Aucune API publique générique : les valeurs passent par `&dyn Reflect` et par les
colonnes effacées de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; les éditions sont une énumération de données.

```rust
// ---- t3dd_scene: the "scene" module ----
pub static MODULE: ModuleDefinition;               // 001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md §3.6: name "scene", hosts editor, tool, game, server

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
/// service batch only (002-boucle-d-image/001-frame-sommaire-et-validation.md §3.8): one writer, no other reader.
pub struct SceneCatalog { /* catalog, index, jobs; capacity reserved when the module is enabled */ }
impl SceneCatalog {
    pub fn open(&mut self, request: OpenRequest, jobs: &dyn BackgroundRunner) -> Result<LoadTicket, SceneError>; // global
}

/// Private resource of a world (type not exported: no system can declare access to it).
/// In the edit track's world: the documents edited there, their histories, outboxes.
/// In any target world: its projection maps, loaded-scene records, and the receiving end of the
/// track's scene inbox (bounded queue: ready loads and projection packets, many producers).
pub(crate) struct EditedDocuments { /* documents, histories (t3dd_command generic store), maps, outboxes, inbox, projection buffer */ }

/// Node S4 "scene projection" of a track's service batch (002-boucle-d-image/001-frame-sommaire-et-validation.md §3.8): exclusive, world in &mut.
/// No lent session: everything per track lives in the world, so two tracks' batches never share state.
/// Reserves entity handles for a ready load, installs documents, applies whole groups under budget.
pub fn apply_pending(track: TrackId, world: &mut World, budget: StepBudget) -> ApplyProgress;
/// Read by the conductor before scheduling S4: one atomic load, set by the inbox's producers.
pub fn has_pending(track: TrackId, flags: &PendingFlags) -> bool;

/// Command handlers reach EditedDocuments through WorldAccess::with_resource_mut (004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md §3.16):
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

// ---- taken from 007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §3.8.2 (b561a7d): the generic history lives in t3dd_command ----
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
pub struct MergeConflict { pub kind: ConflictKind, pub object: Option<StableId>, pub component: Option<String>,
                           pub field: Option<String>, pub target: Option<String>,
                           pub base: Option<String>, pub ours: Option<String>, pub theirs: Option<String> }
pub struct MergeReport { pub conflicts: Vec<MergeConflict>, pub merged: u64 /* tool side, out of any frame */ }
pub enum MergeScope { File, Document }   // one file of a document, as git gives them, or the whole of it
pub struct MergeOptions { pub scope: MergeScope, pub max_conflicts: u32 }
pub enum MergeError { Unreadable { side, error: SceneError }, FormatsDiffer, TooManyConflicts(u32) }
/// Three-way merge by identity, component and field; the output is canonical, never with markers.
pub fn merge3(base: &SourceTree, ours: &SourceTree, theirs: &SourceTree, options: &MergeOptions,
              (out, report): (&mut String, &mut MergeReport)) -> Result<(), MergeError>;
/// The whole work of `t3dd merge-driver`: the result in `ours`, git's text merge for what cannot be read.
pub fn merge_files(base: &Path, ours: &Path, theirs: &Path, options: &MergeOptions) -> io::Result<DriverOutcome>;
/// Puts a side, or a value, where a conflict lies, and takes the conflict out.
pub enum Settled { Done, Gone, NotFound, NotApplicable(&'static str) }   // Gone: its place left the document, nothing put
pub fn settle_conflict(tree: &SourceTree, conflict: &MergeConflict, value: Option<&str>, out: &mut SourceTree) -> Settled;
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

**Précision A2.1.** `DocumentId`, `Revision` et `StepNumber` sont définis dans `t3dd_command` (`010-commandes-api-publique.md` §4 ; `t3dd_scene` les reprend de là (DEC-233).

**Précision A4.1.** le descripteur du module est `t3dd_scene::MODULE: ModuleDefinition` à la racine de la crate (le nom que la liste générée de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6 attend), hôtes `editor`, `tool`, `game`, `server` ; il remplace `SCENE_MODULE: PresentModule`

**Précision A5.1.** `SceneError` vit dans `format::error` ; chaque lot y ajoute ses variantes, une ligne chacune, raccordée à la fusion (DEC-234) ; `FormatTooNew { read, engine }`, `SaveNewerThanGame { file, game, spot }`

**Précision A5.2.** `SourceSpot` n'a pas de champ `file` : le format lit des octets, jamais un chemin ; l'appelant ajoute le fichier

**Précision A6.1.** entrent au §4, publics parce que les lots suivants (chargement, enregistrement, fusion, comparaison) et les tests s'en servent : `RecordReader`, `SyntaxReader`, `TreeWriter`, `ComponentWriter`, `write_source_tree`, `cut_blocks` et `Blocks`, `shard_of`, `ReadReport`, `ReadContext`, `DocumentFormat`, `DocumentClass`, `check_cell_base`, `WriteReport`, les constantes `RESERVED_*` et `KNOWN_*`

**Précision A8.1.** entrent au §4 (la plupart servent aux lots suivants) : `SceneError::ParseFailed(SourceSpot, ParseProblem)`, `ParseProblem`, `Remark`, `Remarks`, `CellBase`, `CommentPlace`, `FilledField`, `Entry`, `LoadMode`, `ObjectNode`, `Table`, `TableKind`, `ValueShape`, `MigrationRegistry`, `FixtureFailure`, `FixtureProblem`, `next_version`, `StepAction::form`

**Précision A10.3.** `ObjectRef::parse` rend `base.text_invalid` (une erreur de texte du socle), pas un `SceneError`

**Précision A12.1.** `find_path`, `resolve` et `write_path` restent en lecture seule (`&self`) et n'allouent rien : la hiérarchie se parcourt par ses liens, le chemin s'écrit par fenêtres d'ancêtres sur la pile ; plusieurs lecteurs consultent un document en même temps

**Précision A12.3.** `set_component` rend `Replaced { blocks, fields }` (ce qu'il retire, que l'annulation de L5 remet) ; `set_order` rend si la clé a changé ; `order_key_for` prend `&mut self` et peut rendre `Renewed` (les clés des frères à égalité, lues par `renewed_order_keys()`) ; `order_key_between` rend un `OrderPlacement` ; `set_order` refuse une clé hors de l'alphabet

**Précision A12.6.** précise A12.3 : `Renewed` porte toutes les clés renouvelées, celles des frères à égalité et celles des groupes englobés (`004-identites-compositions-et-documents.md` A12.5) ; une clé que le moteur fabrique est toujours dans l'alphabet : une borne basse gardée hors de l'alphabet (`a_1`) se coupe à son premier caractère interdit, remplacé par le plus petit chiffre supérieur (`aa`), sinon `Tied` ; `order_key_for` ne renouvelle rien sous un parent en lecture seule (il refuse d'abord)

**Précision A13.3.** la condition A10.5 est remplie : sous `engine`, la révision d'un objet est `t3dd_command::Revision` ; sans `engine`, elle n'est pas publique

**Précision A13.4.** entrent au §4 tels que L2 les livre : `DocumentError`, `LookupError` et `DocumentNotFound` (au lieu de variantes de `SceneError`), chaque variante portant son code du §9 ; `DocumentWriter`, `DocumentRead`, `DocumentLimits`, `Replaced`, `Removed`, `Children`, `IndexReport`, les fonctions de chemin et les méthodes de `Document`

**Précision A13.8.** précise A13.4, surface livrée. `document` : `Document`, `DocumentKey`, `ObjectSlot`, `Children`, `DocumentRead`, `DocumentLimits`, `DocumentWriter` (`new`, `write_text`, `write_tree`), `DocumentWritten`, `Replaced`, `DroppedBlock`, `DroppedField`, `Removed` (`len`, `is_empty`, `ids`, `dangling`), `DanglingReference`, `DocumentError` et ses `codes` ; méthodes de `Document` : créer et lire (`new`, `create`, `read`, `clear`), en-tête (`key`, `head_text`, `head`), révision (`revision`, `advance_revision`), objets (`len`, `is_empty`, `slots`, `find`, `id`, `name`, `order`, `parent`, `written_parent`, `children`, `descendants`, `object_revision`, `is_read_only`, `source_key`), composants (`component_keys`, `component`, `kept_blocks`, `unknown_fields`, `loose_blocks`), références (`reference_to`, `referenced`), changements (`insert_object`, `set_name`, `set_order`, `move_object`, `set_parent`, `set_component`, `remove_component`, `remove_subtree`, `restore_subtree`, `restore_component`, `remove_kept_blocks`, `copy_subtrees`), ordre (`order_key_for`, `renewed_order_keys`), chemins (`write_path`, `write_stable_path`, `find_path`, `resolve`, `free_name`, `find_source_key`), `compact`. `identity` : `derived_id`, `is_order_key`, `order_key_between`, `path_segments`, `segment_is`, `write_segment`, `OrderPlacement`, `PathSegments`, `ObjectRef`, `LookupError` et ses `codes`. `index` : `DocumentFiles`, `DocumentResolver`, `is_document_path`, `header_key`, `IndexReport`, `DocumentNotFound`, `DocumentIndex` et ses `codes`. Codes : `Stale` → `scene.object_stale`, `IdTaken` → `command.id_conflict` (un refus de changement ; `scene.object_id_duplicate` reste l'avertissement d'ouverture), `ReadOnly` → `scene.read_only`, `Cycle` → `scene.hierarchy_cycle`, `NotFound` → `scene.object_not_found`, `Ambiguous` → `scene.ambiguous_path`, `DocumentNotFound` → `scene.document_not_found`

**Précision A13.12.** `restore_subtree` et `restore_component` sont tout ou rien : tout ce qui peut échouer (place, types, poignées) se vérifie avant la première écriture

**Précision A13.13.** précise `006-editions-annulation-et-reglages-de-scene.md` A13.1 (DEC-080) : toute opération qui place un objet reçoit sa place explicitement — `insert_object`, `set_parent`, `copy_subtrees` et `restore_subtree` prennent le frère d'après (`after`, ou rien pour la tête), comme `order_key_for` ; aucune place n'est gardée en mémoire cachée d'un appel à l'autre ; aucune opération d'édition ne cherche sa place en parcourant les frères (seule la lecture d'un fichier trie, une fois)

**Précision A13.14.** un retrait n'alloue rien en régime établi : `remove_subtree` remplit un `Removed` donné par l'appelant, dont les tampons gardent leur capacité (l'historique de L5 les recycle) ; le budget d'allocation d'un pas ne change pas

**Précision A13.15.** code ajouté au §9 : `scene.order_anchor_invalid`, pour un `after` vivant qui n'est pas enfant du `parent` donné (au lieu de `scene.object_stale`, réservé à un objet retiré)

**Précision A13.17.** précise les A13.13 et 15 : `set_order` refuse une clé qui ne se range pas entre les voisins de l'objet, et une copie refuse s'il n'y a pas de place pour ses clés à l'endroit donné, toutes deux avec `scene.order_anchor_invalid` (rien n'est changé, aucune identité n'est tirée) ; déplacer un objet juste après lui-même ne fait rien

**Précision A13.20.** précise `003-architecture-format-et-migration.md` A13.2 : L2 livre aussi `restore_order_keys`, qui remet en un seul appel, sans contrôle, les anciennes clés que `renewed_order_keys()` a rendues (ou celles qu'une insertion a écrites) : l'annulation de L5 redonne les mêmes octets, même parmi des clés écrites à la main hors de l'alphabet ou des groupes englobés

**Précision A13.21.** précise A13.8 : `Removed` a aussi `parent()`, `after()` et `clear()` ; `Replaced` prend la forme de `Removed` (rempli dans un tampon donné par l'appelant, sans allocation en régime établi) et porte aussi les champs inconnus et commentaires d'un composant retiré par `remove_component`

**Précision A13.22.** précise A13.12 : une remise vérifie les types en posant les valeurs puis en les reprenant au premier refus (rien d'écrit ne reste) ; les identités numérotées pendant l'essai partent au compactage suivant

**Précision A13.24.** précise A13.8, surface livrée par la conformité finale : `Document::restore_order_keys(&[(ObjectSlot, &str)])` (tout ou rien, sans contrôle des clés ; les liens ne bougent pas, un renouvellement n'ayant pas changé leur ordre) ; `set_component(slot, types, value, &mut Replaced)`, `remove_component(slot, key, &mut Replaced) -> bool`, `remove_kept_blocks(slot, type_name, &mut Replaced)` ; `Replaced` a des champs privés et `clear`, `is_empty`, `blocks()`, `fields()`, `comment_count()` ; `DroppedBlock<'r>` et `DroppedField<'r>` sont des vues sur ses textes

**Précision A14.3.** `ComposeError` est `Copy` (`HasErrorCode` l'exige) : la chaîne d'un cycle est rendue par `CompositionGraph::chain()` et `Resolver::chain()`, l'erreur porte le document et la longueur

**Précision A16.10.** `set_written_parent` rend ses propres erreurs (`Stale` pour un objet qui n'est plus une racine ; `scene.parent_held_by_document` pour un parent tenu par le document), jamais `scene.order_anchor_invalid`

**Précision A16.11.** ce que les corrections du tour 2 ont précisé : réglage `scene.composition.decoded_keep_ratio` (entier, défaut 1, de 1 à 16 ; déclaré par L7, lu par `ResolveLimits::decoded_keep_ratio`) ; `Resolution::added()` rend des identités ; lectures neuves `Resolution::decoded_reads`, `decoded_kept` (compteurs lus par les tests) et `override_at` ; `DetachPlan::dropped_orphans` ; la clé de la réserve écrit chaque texte précédé de sa longueur, et une lecture qui échoue n'y garde rien

**Précision A17.2.** `diff_trees` rend un compte (`DiffReport`) ; une page se demande par `DiffWindow`, tout est compté et le curseur de la page suivante est rendu

**Précision A24.1.** `t3dd_scene` a l'option `test-support`, sur le modèle de `t3dd_settings` ; ses aides, dans `src/test_support.rs` sous les deux barrières de `docs/regles/07-conventions-rust.md` : `tree_of`, `Shelf`, `MemoryFiles` ; la crate la demande seulement en dépendance d'essai d'elle-même, sans rallumer ses options par défaut (`engine`) ; `tests/common/files.rs` est retiré. Aucun réglage, aucun `unsafe`, rien qui entre dans un build livré (DEC-233, DEC-264).

**Précision A27.16.** **La surface, accordée** : au §4, la signature du code est `apply_pending(track: TrackId, world: &mut World, budget: NanoDuration, service: &dyn SceneService) -> Result<ApplyProgress, ProjectionError>` (le budget en durée, l'hôte en paramètre, un refus de l'état de la scène en erreur) ; au tableau des signaux du §9, cinq codes neufs : `scene.already_projected`, `scene.nothing_asked`, `scene.component_not_projected`, `scene.order_key_unusual`, `scene.source_key_too_long`. `HandleReservation`, `ReservedSlices` et `SCENE_NODE_RANK` ne sont pas publics

**Précision A29.4.** **La forme de `Edit`.** Les objets sont nommés par leur **identité** (`StableId`) : la commande résout la référence reçue (`ObjectRef` : identité, chemin, poignée, §4) avant de faire l'édition, une seule recherche, avec ses codes (`scene-L7`). Les valeurs sont **empruntées** (`&dyn Reflect`, `Edit<'a>`, `Copy`) : faire une édition n'alloue rien. Variantes de cette première partie : `SetField` (un champ ; chemin vide : le composant entier), `SetComponent` (ajouté ou remplacé), `RemoveComponent`, `Rename`, `Move`, `CreateObject` (un objet, ses composants, son identité tirée par l'appelant, la même au rejeu), `DestroyObject` (l'objet et son sous-arbre). Les autres variantes du §4 sont `006-editions-annulation-et-reglages-de-scene.md` A29.10

**Précision A29.18.** **`EditedDocument::apply` reçoit la source d'identités** (`ids: &mut IdSource`) : seule une copie y tire ; l'appel par la piste en donne une part de la bonne taille (`006-editions-annulation-et-reglages-de-scene.md` A29.16)

Le canal du journal de la scène, `CHANNEL` (`pub(crate)`, sous l'option `engine`), est décrit par l'ancien texte `100-le-canal-du-journal-de-la-facade-et-celui-de-l-hote` (archive), point 5.
