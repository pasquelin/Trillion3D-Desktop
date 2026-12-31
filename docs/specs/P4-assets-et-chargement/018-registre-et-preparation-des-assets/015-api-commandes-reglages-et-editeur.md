# registre et cuisson — 4. API publique ; 9. Surface de commande ; Réglages ; Dans l'éditeur
Index : [registre et cuisson](008-registre-et-cuisson-sommaire-et-validation.md)

## 4. API publique

Esquisses. Aucune généricité dans les API entre crates (D14) : des identifiants, des vues sur des
octets, des traits objets. Les erreurs portent un `ErrorCode` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). Les noms ont été cherchés
dans `crates/` le 2026-12-18 : aucun ne double un type existant (`PackageId`, `Registry`, `Revision`,
`NodeId`, `Recipe`, `Determinism`, `FileEntry` (dans `t3dd_settings`) sont déjà pris ; d'où
`AssetPackageId`, `AssetRegistry`, `CookRevision`, `ImportNodeId`, `ImportRecipe`, `CookDeterminism`,
`ContainerFileEntry`).

**Où vit chaque type du contrat** : `CookKind`, `CookInputs`, `CookOutputs`, `StepName`, `StepDecl`,
`NeedInput`, `OutputRef`, `OutputName`, `PlatformProfile`, `DomainSet`, `QualityLevel`, `DepNature`,
`TagValue`, `RecipeValues`, `InputSizes`, `PayloadRules`, `StepOutcome`, `StepError`, `MessageData`,
`SettingBytes` vivent **tous dans `t3dd_asset`** (couche 3) : le contrat n'emploie aucun type de
`t3dd_cook` (couche 5). `DepNature` passe donc de `t3dd_cook` à `t3dd_asset` ; l'index de `t3dd_cook`
l'emploie de là.

### 4.1 `t3dd_asset`

```rust
// t3dd_asset
pub use t3dd_ecs::AssetHandle;                       // DEC-338, DEC-342: re-exported, never redefined (F-12)
pub use t3dd_base::AssetId;
pub fn asset_id_of_document(key: t3dd_scene::DocumentKey) -> AssetId;   // AssetId::from_bits(key.0.to_bits())
pub fn document_key_of_asset(id: AssetId) -> t3dd_scene::DocumentKey;    // DocumentKey(StableId::from_bits(id.to_bits()))

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct AssetPackageId(u128);                     // the package of an asset; not t3dd_shader's PackageId
impl AssetPackageId {
    pub const fn of_asset(id: AssetId) -> Self;
    pub fn generated(parent: AssetPackageId, generator_key: &[u8]) -> Self;   // first 128 bits of a ContentHash
}

pub struct KindId(pub NameKey);
pub struct KindEntry { pub kind: KindId, pub cook: Option<&'static dyn CookKind>, pub runtime: Option<&'static dyn RuntimeKindSlot> }
pub struct KindTable { /* frozen at start, read without lock */ }
impl KindTable {
    pub fn get(&self, kind: KindId) -> Option<&KindEntry>;
    pub fn fingerprint(&self) -> ContentHash;          // a traced input (Kind)
    pub fn register_cook(&mut self, kind: KindId, cook: &'static dyn CookKind) -> Result<(), KindError>;      // before freeze
    pub fn register_runtime(&mut self, kind: KindId, slot: &'static dyn RuntimeKindSlot) -> Result<(), KindError>; // before freeze
}
// The runtime half: the trait RuntimeKind lives in t3dd_streaming (017), which depends on t3dd_asset, so
// t3dd_asset cannot name it. t3dd_streaming declares `pub struct RuntimeKindRef(pub &'static dyn RuntimeKind)`,
// implements RuntimeKindSlot for it (`as_any` returns self), and registers one `&'static RuntimeKindRef`
// per kind with `register_runtime`. To read it back: `entry.runtime?.as_any().downcast_ref::<RuntimeKindRef>()?.0`
// gives the `&'static dyn RuntimeKind`. Demand to 017: part 009, §2.8.
pub trait RuntimeKindSlot: Send + Sync {
    fn as_any(&self) -> &(dyn core::any::Any + Send + Sync);
}

// Reading, in place, without copy (F-1 to F-17).
pub struct ContainerTable<'a> { /* views over the bytes of the table */ }
impl<'a> ContainerTable<'a> {
    pub fn parse(header_and_table: &'a [u8]) -> Result<Self, FormatError>;   // checks magic, version, sizes
    pub fn verify_signature(&self, public_key: &[u8; 32]) -> Result<(), FormatError>;
    pub fn find(&self, id: AssetPackageId) -> Option<AssetPackageView<'a>>;  // at most max_probe comparisons
    pub fn files(&self) -> &'a [ContainerFileEntry];
    pub fn extent(&self, index: u32) -> &'a ExtentEntry;
    pub fn flags(&self) -> ContainerFlags;
}
pub struct AssetPackageView<'a> { /* entry + table */ }
impl<'a> AssetPackageView<'a> {
    pub fn closure(&self) -> &'a [u32];
    pub fn extents(&self) -> &'a [ExtentEntry];
    pub fn assets(&self) -> &'a [CookedAssetEntry];
    pub fn pipelines(&self) -> &'a [PipelineRef];
}
pub use t3dd_io::BlockCodec;                         // one codec type (017, part 014); on disk: 0 none, 1 LZ4, 2 zstd,
                                                     // 3 zstd with dictionary, 4 GDeflate, 255 reserved (§3.32)
pub use t3dd_io::Conditioning;                        // the one tag type (017, part 014): None, BcnV1, AstcV1, Gacl;
                                                     // 018 owns the format and the cook-time transform (DEC-331), §3.37.1
pub enum PayloadClass { Inline = 0, Streamed = 1, Optional = 2 }
pub fn condition(format: t3dd_gpu_words::TextureFormat, kind: Conditioning, blocks: &[u8], out: &mut [u8]);   // reference, tests
pub fn uncondition(format: t3dd_gpu_words::TextureFormat, kind: Conditioning, data: &[u8], out: &mut [u8]); // reference, tests

pub struct EmbeddedRegistryView<'a> { /* in place */ }
impl<'a> EmbeddedRegistryView<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, FormatError>;
    pub fn package_of(&self, id: AssetId) -> Option<AssetPackageId>;     // binary search
    pub fn kind_of(&self, id: AssetId) -> Option<KindId>;
    pub fn tag(&self, id: AssetId, key: u64) -> Option<TagValue<'a>>;
}
pub struct TextTableView<'a> { /* in place */ }
impl<'a> TextTableView<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, FormatError>;          // newer version: refused
    pub fn get(&self, namespace: u64, key: u64) -> Option<&'a str>;
}

#[cfg(feature = "write")]
pub struct PackageWriter { /* deterministic: sorted, zero padding, F_ALIGN */ }
#[cfg(feature = "write")]
pub struct ContainerWriter { /* files, slots, packages, extents, closure, pipelines, dicts, strings */ }
#[cfg(feature = "write")]
impl ContainerWriter {
    pub fn new(spec: &ContainerSpec) -> Self;
    pub fn add_package(&mut self, package: &PackageBlob) -> Result<(), FormatError>;
    pub fn finish(self, out: &mut dyn std::io::Write, seal: Option<&SealKey>, sign: Option<&SigningKey>) -> Result<ContentHash, FormatError>;
    pub fn new_patch(spec: &ContainerSpec, bases: &[PatchBaseSpec]) -> Self;       // DEC-360: the only multi-file delivered container
    pub fn add_reused_extent(&mut self, base: u16, digest: &ContentHash) -> Result<(), FormatError>;
}
#[cfg(feature = "write")]
pub struct ManifestWriter { /* public: the cook writes containers, t3dd_bundle (023) writes app_files */ }
```

### 4.2 Le contrat « cuisson » d'une sorte

```rust
// t3dd_asset (trait); implementations in t3dd_cook::kinds and in each domain's tool crate
pub trait CookKind: Send + Sync {
    fn kind(&self) -> KindId;
    fn steps(&self) -> &'static [StepDecl];                 // name, outputs, determinism, parallel_ordered
    fn fingerprint(&self, step: StepName) -> ContentHash;   // generated by the build script (§3.19)
    fn domains(&self) -> DomainSet;                         // render, audio, animation, physics
    fn keep_on_platform_without(&self) -> DomainSet;        // EX-24 exceptions
    fn determinism(&self, step: StepName) -> CookDeterminism;
    fn levels(&self) -> &'static [QualityLevel];
    fn payload_rules(&self) -> PayloadRules;
    fn memory(&self, step: StepName, inputs: &InputSizes) -> u64;
    fn run(&self, step: StepName, inputs: &mut dyn CookInputs, outputs: &mut dyn CookOutputs) -> StepOutcome;
}
pub enum CookDeterminism { Identical, Tolerant { reason: &'static str } }
pub enum QualityLevel { Preview, Fast, Final }
// Opening an input records it in the trace and gives a handle (`&mut self`); reading takes `&self`:
// several inputs, the recipe and the platform can be held at the same time for the whole step.
pub struct InputHandle(u32);                                // index in the step's input table
pub enum InputRef { Primary, Source(AssetId), SourceFile(RelativePathKey), Output(OutputRef), Setting(NameKey) }
pub trait CookInputs {                                      // the only door of a cooker: every read is traced
    fn open(&mut self, input: InputRef) -> Result<InputHandle, NeedInput>;   // may suspend the action
    fn bytes(&self, handle: InputHandle) -> &[u8];          // valid for the whole step
    fn recipe(&self) -> &RecipeValues;
    fn platform(&self) -> &PlatformProfile;
    fn level(&self) -> QualityLevel;
}
pub trait CookOutputs {
    fn write(&mut self, name: OutputName, bytes: &[u8]) -> Result<(), StepError>;
    fn tag(&mut self, key: NameKey, value: TagValue<'_>);
    fn link(&mut self, to: AssetId, nature: DepNature);
    fn message(&mut self, code: ErrorCode, data: &MessageData);               // typed, deterministic
}
pub enum StepOutcome { Done, Need(NeedInput), Failed(ErrorCode) }

// project validation rules (part 012, §3.28.1); implementations in a tool crate of the project
pub enum RuleSeverity { Error, Warning, Info }
pub trait AssetRule: Send + Sync {
    fn code(&self) -> ErrorCode;                            // stable, e.g. `project.ui_texture_too_large`
    fn kinds(&self) -> &'static [KindId];                   // the kinds it reads; a change revalidates these only
    fn severity(&self) -> RuleSeverity;                     // default, overridden by asset.validate.severity
    fn fingerprint(&self) -> ContentHash;                   // generated by the build script (§3.19)
    fn check(&self, inputs: &mut dyn CookInputs, out: &mut dyn RuleReport) -> StepOutcome;
}
pub trait RuleReport {                                      // typed messages only, deterministic order
    fn problem(&mut self, field: Option<FieldPath>, data: &MessageData);
}
```

### 4.3 `t3dd_cook`

```rust
// t3dd_cook — the service (in the program t3dd-cook), served as a command provider
pub struct CookService { /* registry, watcher, planner, store, team cache, packager */ }
pub trait IndexStore: Send { fn load(&mut self) -> Result<RegistrySnapshot, CookError>; fn append(&mut self, batch: &JournalBatch) -> Result<u64, CookError>; fn compact(&mut self, snap: &RegistrySnapshot) -> Result<(), CookError>; }
pub trait ContentStore: Send + Sync {
    fn has(&self, hash: &ContentHash) -> bool;
    fn path_of(&self, hash: &ContentHash) -> Option<StorePath>;             // read in place (deferred materialization)
    fn commit(&self, staged: &StagedOutput) -> Result<ContentHash, CookError>; // verify hash, rename into objects/
    fn actions(&self) -> &dyn ActionMap;
}
pub struct ActionKey(pub ContentHash);
pub struct CookRevision(pub u64);
pub enum Durability { Volatile, Settings, Stable }
pub struct CachePolicy { pub local: LocalPolicy, pub team: TeamPolicy }

// t3dd_cook, option `view` — linked by the editor
pub struct IndexView { /* published snapshot, applied journal */ }
impl IndexView {
    pub fn snapshot(&self) -> &RegistrySnapshot;            // lock-free read
    pub fn find(&self, query: &AssetQuery, after: Option<AssetId>, out: &mut Vec<AssetId>, limit: usize);
}
pub struct AssetQuery { /* compiled once from the text form (part 011, §3.11.4) */ }
impl AssetQuery { pub fn compile(text: &str) -> Result<Self, QueryError>; }
pub struct RegistryDocumentResolver { /* implements t3dd_scene::DocumentResolver over the view */ }
pub struct AssetBrowserSource { /* implements the editor's BrowserSource over the view */ }

// t3dd_cook, option `link` — module `cook_link`, development hosts only
pub struct CookLink { /* bounded event queue, per-asset coalescing */ }
```

### 4.4 `t3dd_import`

```rust
// t3dd_import — the program t3dd-import
pub trait Translator: Send {
    fn format(&self) -> FormatName;
    fn accepts(&self, head: &[u8], extension: &str) -> bool;                 // import.can_accept
    fn scan_dependencies(&self, source: &[u8], out: &mut Vec<String>) -> Result<(), ImportError>;
    fn translate(&self, source: &[u8], linked: &dyn LinkedFiles, settings: &RecipeValues) -> Result<NeutralGraph, ImportError>;
    fn extract_payload(&self, source: &[u8], linked: &dyn LinkedFiles, graph: &NeutralGraph, node: ImportNodeId, out: &mut dyn CookOutputs) -> Result<(), ImportError>;
}
pub trait ImportRecipeStep: Send + Sync {                 // pure; runs in the service
    fn name(&self) -> NameKey;
    fn fingerprint(&self) -> ContentHash;
    fn plan(&self, graph: &NeutralGraph, recipe: &ImportRecipe, out: &mut Vec<ProductPlan>);
}
```

## 9. Surface de commande

Règle : `docs/regles/09-tout-pilotable.md`. Les commandes sont servies par le programme de cuisson
(fournisseur de commandes par le transport commun) ; le terminal (`t3dd`), MCP et UTCP les voient comme
toutes les autres. Les travaux longs sont des `Entry::Background` : `job.progress` (ratio, étape),
`job.cancel` (« arrêté » ou « trop tard »), `job.pause`, `job.resume` (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.7).

### 9.1 Index et assets

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `asset.get` | `asset` ou `path` | entrée (identité, nom, sorte, chemin, état, étiquettes, niveau de texture, dernière sortie) | `observe` | non | — |
| `asset.list` | `folder?`, `kind?`, `recursive?`, `after?`, `limit` | identités | `observe` | non | — |
| `asset.find` | `query`, `after?`, `limit` | identités, par lots | `observe` | non | — |
| `asset.deps`, `asset.referrers` | `asset`, `nature?`, `depth?` | liens | `observe` | non | — |
| `asset.orphans.list` | — | orphelins, doublons, non importés, réunis | `observe` | non | — |
| `asset.snapshot.get` | — | chemin et numéro de l'instantané | `observe` | non | — |
| `asset.create` | `kind`, `folder`, `name` | identité | `persist` : document du moteur neuf | non | `asset.changed` |
| `asset.rename` | `asset`, `name` | — | `persist` : champ `name` | non (retour : `asset.rename` avec l'ancien nom) | `asset.changed` |
| `asset.move` | `asset`, `to` | nouveau chemin | `persist` : source et fichier d'identité déplacés | non (retour : `asset.move` inverse) | `asset.changed` |
| `asset.delete` | `asset` | copie gardée | `persist` destructrice : fichiers dans la corbeille du projet (`keep_copies`) | oui, `undone_by = asset.restore` | `asset.changed` |
| `asset.restore` | `copy` | — | `persist` | non | `asset.changed` |
| `asset.identity.renew` | `asset` | nouvelle identité | `persist` : doublon réparé | oui, `no_way_back` (« les références à l'ancienne identité ne suivent pas ») | `asset.changed` |
| `asset.ids.check` | — | doublons avec chemins | `observe` (CI) | non | — |
| `asset.scan` | `folder?` | travail | `control` : balayage borné | non | `asset.scan` |
| `asset.collection.create` | `name`, `scope`, `query?` | collection | `persist` : le fichier de la collection (seul écrivain du nom et du fichier, partie 011, §3.17) | non (retour : `asset.collection.delete`) | `asset.changed` |
| `asset.collection.rename` | `collection`, `name` | — | `persist` | non (retour : l'inverse) | `asset.changed` |
| `asset.collection.delete` | `collection` | copie gardée | `persist` destructrice | oui, `undone_by = asset.restore` | `asset.changed` |
| `asset.collection.add`, `.remove` | `collection`, `assets` | — | `persist` | non (retour : l'inverse) | `asset.changed` |
| `asset.collection.set_query` | `collection`, `query` | — | `persist` | non | `asset.changed` |
| `asset.collection.get`, `.list` | `collection?` | contenu | `observe` | non | — |

### 9.2 Surveillance

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `watch.status` | — | par racine : chemin, état (`events`, `polling`, `protected`, `network`, `root_lost`, `limit_reached`), chemins en attente, dernière perte | `observe` | non | — |
| `watch.subscribe` | `paths`, `topic` | abonnement | `observe` `connection_state` | non | sujet donné |
| `watch.rescan` | `root?` | travail | `control` | non | `asset.scan` |
| `watch.pending.list` | — | chemins en attente d'accalmie | `observe` | non | — |

### 9.3 Import

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `import.importers.list` | — | formats, extensions, versions | `observe` | non | — |
| `import.can_accept` | `files`, `folder` | par fichier : accepté ou code (`import.unsupported_format`, `import.folder_read_only`) | `observe` (avant un dépôt) | non | — |
| `import.files` | `files`, `folder`, `recipe?` | travail ; identités créées | `persist` (fichiers d'identité, graphes gardés) | non (retour : `asset.delete`) | `import.progress`, `import.done`, `import.failed` |
| `import.reimport` | `asset`, `strategy?` | travail | `persist` | oui (`apply_all` remplace des valeurs à la main), `undone_by = asset.restore` | idem |
| `import.recipe.get`, `import.recipe.set` | `asset`, `values?` | recette | `observe` ; `persist` | non | `asset.changed` |
| `import.graph.get` | `asset` | graphe neutre (nœuds, attributs) | `observe` | non | — |

### 9.4 Cuisson

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `cook.status` | `platform?` | `up_to_date` ou compte d'actions marquées, en cours, en attente ; travailleurs | `observe`, O(1) | non | — |
| `cook.plan` | `targets` (`asset`, `folder`, `project`), `platform`, `level?` | actions qui partiraient, avec leur raison (essai à blanc) | `observe` | non | — |
| `cook.run` | `targets`, `platform`, `level?`, `policy?` | travail | `control` | non | `cook.progress`, `cook.package_written`, `cook.done`, `cook.failed` |
| `cook.request` | `asset` ou `package`, `platform`, `priority` | — | `control` : en tête | non | `cook.package_written` |
| `cook.why` | `asset`, `platform`, `step?` | entrée changée (ancienne, nouvelle empreinte) | `observe` | non | — |
| `cook.report` | `asset`, `platform` | étendues par classe, codecs, tailles, pipelines, liens, niveau, classe | `observe` | non | — |
| `cook.output.get` | `asset`, `platform`, `step`, `level?` | chemin en place dans le magasin et empreinte | `observe` | non | — |
| `cook.verify` | `platform`, `sample?` | travail ; taux d'identité par sorte | `control` | non | `cook.nondeterministic` |
| `cook.compare` | `manifest_a`, `manifest_b` | paquets qui diffèrent, pas qui diverge | `observe` | non | — |
| `cook.session.export` | `path` | fichier de commandes | `persist` | non | — |
| `cook.paths.get`, `cook.path.force` | `capability?`, `path?` | chemins de la table §3.6 | `observe` ; `control` | non | — |
| `cook.service.status`, `cook.service.stop` | — | état, clients reliés ; arrêt propre | `observe` ; `control` | non | `cook.service_stopping` |
| `cook.store.status` | — | taille, épingles, éviction | `observe` | non | — |
| `cook.store.lookup` | `key` | sorties d'une clé statique (chemins en place) | `observe` (service des shaders, partie 012 §3.23.1) | non | — |
| `cook.store.stage` | — | un dossier de dépôt sur le volume du magasin | `control` | non | — |
| `cook.store.commit` | `staged`, `key`, `trace` | empreintes rangées | `control` (vérifie, range, écrit la carte d'actions) | non | — |
| `cook.store.evict` | `to_bytes?` | travail | `control` | non (tout se recuit) | — |
| `cook.store.clear` | `keep_pins?` | — | `destroy` | oui, `no_way_back` (« recalculable depuis les sources ») | — |
| `cook.team_cache.status` | — | adresse, succès, 90e centile, coupé ou non | `observe` | non | `cook.team_cache_disabled` |
| `cook.team_cache.push` | `platform` | travail (CI seulement, jeton) | `external` | non | — |

### 9.5 Livraison

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `cook.release` | `platform`, `profile`, `out` | manifeste, empreinte racine | `persist` : conteneurs écrits dans `out` | non | `cook.progress` |
| `cook.release.control` | `platform`, `profile`, `out` | manifeste de contrôle | `persist` | non | `cook.progress` |
| `cook.release.seal` | `manifest`, `control` | scellé ou `cook.release_control_differs` | `persist` : signature | non | `cook.release_sealed` |
| `cook.release.report` | `manifest` | conteneurs, paquets, octets par classe, bourrage, compression | `observe` | non | — |

### 9.5 bis Validation (partie 012, §3.28.1)

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `asset.validate` | `assets?` ou `folder?` ou `query?` ou `scope: project`, `platform?`, `fail_on?` (`error`, `warning`) | travail ; par asset : problèmes (code, gravité, champ, données), exceptions appliquées ; code de sortie au terminal | `control` | non | `asset.validated`, `job.progress` |
| `asset.validate.rules` | — | règles connues : code, sortes lues, gravité par défaut et effective, crate d'origine, empreinte | `observe` | non | — |
| `asset.validate.report` | `scope?`, `severity?`, `after?`, `limit` | problèmes en cours, par lots, sans relancer de règle (lus de l'index) | `observe` | non | — |
| `asset.validate.waive` | `asset`, `code`, `reason` | — | `persist` : exception écrite dans le fichier d'identité | non (retour : `asset.validate.unwaive`) | `asset.changed` |
| `asset.validate.unwaive` | `asset`, `code` | — | `persist` | non (retour : `asset.validate.waive`) | `asset.changed` |

### 9.6 Vignettes et rechargement

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `thumb.get` | `asset`, `size?` | chemin en place ou « à venir » | `observe` | non | — |
| `thumb.put` | `asset`, `output`, `size`, `bytes` | empreinte | `control` (cache recalculable) | non | `thumb.ready` |
| `thumb.request` | `assets` | — | `control` | non | `thumb.ready` |
| `cook_link.status` | — | événements reçus, permutations demandées, cuissons à la volée | `observe` (hôte) | non | — |

Aucune action n'est seulement dans le panneau. Le pilotage des réglages passe par `setting.*`
(`t3dd_settings`) : valeur effective, origine, portée (EX-45).

### Réglages

Règle : `docs/regles/10-tout-reglable.md`. Défauts « à mesurer » : le banc nommé tranche (DEC-130).

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `cook.service.idle_exit_s` | entier | 1 800 (DEC-344 : actif 30 minutes après la fermeture de l'éditeur, réglable) | 0 à 86 400 | s | utilisateur | immédiat | — |
| `cook.thread_class` | énuméré | `Economy` (règle : la cuisson cède à l'éditeur) | classes de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` | — | utilisateur | rechargement | — |
| `cook.workers.count` | entier ou `auto` | `auto` = max(1, cœurs − `cook.editor_reserved_cores` − 1), le dernier cœur pour le fil `cook-plan` (règle lue ; la même que la partie 010, §3.5) | 1 à `cook.workers.max` | travailleurs | utilisateur | immédiat | — |
| `cook.workers.max` | entier | 64 | 1 à 1 024 | — | utilisateur | immédiat | — |
| `cook.workers.memory_max_bytes` | entier ou `auto` | `auto` = mémoire permise ÷ travailleurs, au moins `cook.workers.memory_min_bytes` | — | octets | utilisateur | immédiat | — |
| `cook.workers.memory_min_bytes` | entier | 2 Gio (`reasoning:` la plus grosse entrée de la première version, une source de 16 384² texels RGBA en demi-flottants, pèse 2 Gio ; borne de départ affinée par `bench/scene-cuisson`) | 256 Mio à 64 Gio | octets | utilisateur | immédiat | — |
| `cook.editor_reserved_cores` | entier ou `auto` | `auto` : 1 si cœurs ≤ 4, sinon 2 | 0 à cœurs − 1 | cœurs | utilisateur | immédiat | — |
| `import.workers.count` | entier ou `auto` | `auto` = max(1, cœurs ÷ 4) (à mesurer, `bench/import-isole`) | 1 à `import.workers.max` | — | utilisateur | immédiat | — |
| `import.workers.max` | entier | 16 | 1 à 256 | — | utilisateur | immédiat | — |
| `registry.roots`, `registry.exclude` | listes de chemins | projet entier ; `.git`, `target`, sorties | — | — | projet | immédiat | — |
| `registry.reattach.auto` | booléen | vrai | — | — | projet | immédiat | — |
| `registry.allow_protected_folders` | booléen | faux (DEC-332) | — | — | utilisateur | rechargement | — |
| `registry.memory_max_bytes` | entier ou `auto` | `auto` = ⅛ de `memory.allowed_bytes` | — | octets | utilisateur | immédiat | — |
| `registry.journal.compact_bytes` | entier | 64 Mio (à mesurer, `bench/index-assets`) | 1 Mio à 4 Gio | octets | moteur | immédiat | — |
| `registry.store` | énuméré | `snapshot_journal` (à mesurer contre `redb`, `bench/index-assets`) | `snapshot_journal`, `redb` | — | moteur | rechargement | — |
| `asset.find.batch` | entier | 1 024 (`reasoning:` un lot remplit au moins une fois la plus grande grille de tuiles du navigateur, 32 × 32 à la plus petite taille de vignette ; borne de départ affinée par `bench/index-assets`) | 64 à 65 536 | résultats | utilisateur | immédiat | — |
| `scan.threads` | entier ou `auto` | `auto` = min(8, cœurs) sous macOS ; min(32, cœurs ÷ 2) ailleurs (à mesurer) | 1 à 32 | fils | utilisateur | immédiat | — |
| `scan.poll_s` | entier | 30 (`PollWatcher` de `notify`) | 1 à 3 600 | s | utilisateur | immédiat | — |
| `scan.batch` | entier | 4 096 | 64 à 10⁶ | entrées | moteur | immédiat | — |
| `scan.hash_inflight_bytes` | entier | 256 Mio | 1 Mio à 16 Gio | octets | utilisateur | immédiat | — |
| `scan.same_second_margin_ms` | entier ou `auto` | `auto` (résolution lue du volume : 0, 2 000, ou « toujours » sur réseau) | 0 à 10 000 | ms | projet | immédiat | — |
| `watch.settle_ms` | entier | 500 (borne de départ à nous : le contrôle après lecture rattrape une écriture plus lente, partie 011 §3.16.1 ; affinée par `bench/surveillance-pertes`) | 0 à 60 000 | ms | utilisateur | immédiat | — |
| `watch.stable_probe_ms` | entier | 100 | 10 à 10 000 | ms | utilisateur | immédiat | — |
| `watch.latency_ms` | entier | 50 (à mesurer) | 0 à 2 000 | ms | utilisateur | rechargement | — |
| `watch.queue_slots` | entier | 65 536 | 1 024 à 2²⁰ | événements | moteur | rechargement | — |
| `watch.max_roots` | entier | 16 | 1 à 256 | racines | moteur | rechargement | — |
| `watch.windows_buffer_bytes` | entier | 65 536 (limite des partages) | 4 096 à 1 Mio | octets | moteur | rechargement | — |
| `watch.windows_safety_scan_s` | entier | 600 | 0 à 86 400 | s | utilisateur | immédiat | — |
| `watch.macos_safety_scan_s` | entier | 600 (DEC-295 (2) : passage régulier et borné sur les racines FSEvents ; partie 011, §3.15.1) | 60 à 86 400 | s | utilisateur | immédiat | — |
| `watch.linux_safety_scan_s` | entier | 3 600 | 0 à 86 400 | s | utilisateur | immédiat | — |
| `watch.safety_scan_files_per_s` | entier | 20 000 (`reasoning:` 10⁵ fichiers en 5 s de fond ; à mesurer, `bench/balayage-demarrage`) | 100 à 10⁷ | fichiers par s | utilisateur | immédiat | — |
| `cook.store.dir` | chemin | `<cache>/t3dd/cook/<projet>/store` | — | — | utilisateur | rechargement | — |
| `cook.store.max_bytes` | entier ou `auto` | `auto` = min(64 Gio, 10 % du volume) (à mesurer) | 1 Gio à 16 Tio | octets | utilisateur | immédiat | — |
| `cook.store.low_water` | réel | 0,9 | 0,5 à 0,99 | fraction | utilisateur | immédiat | — |
| `cook.store.evict_batch` | entier | 1 024 | 1 à 10⁶ | sorties | moteur | immédiat | — |
| `cook.store.traces_per_key` | entier | 4 | 1 à 64 | résultats | moteur | immédiat | — |
| `cook.store.clone` | énuméré | `auto` (`off` sous Windows : clonage « non testé » selon `reflink-copy`) | `auto`, `on`, `off` | — | utilisateur | immédiat | — |
| `cook.store.shared_read_dir` | chemin | vide ; un dossier partagé **en lecture**, à la disposition du magasin, consulté après le magasin local et avant le cache d'équipe ; il tient la promesse du « dossier partagé en lecture en option » du cache des travaux de `013-shaders-et-pipelines` (§3.11), pour les shaders comme pour toute action `identical` | — | — | projet | immédiat | — |
| `cook.texture.tiles_per_extent` | entier | 4 (≤ 256 Kio décodés, F-6 ; fixé par `bench/codecs-blocs` de 017) | 1 à 4 | tuiles | plateforme | build | — |
| `cook.team_cache.url` | texte | vide (aucun cache d'équipe) | — | — | projet | immédiat | — |
| `cook.team_cache.write_token` | secret (texte) | vide ; lu seulement dans l'environnement de la CI (`T3DD_COOK_CACHE_TOKEN`), jamais écrit dans le projet ni dans un fichier de réglages ; `setting.get` rend « posé » ou « absent », jamais la valeur | — | — | machine (CI) | immédiat | — |
| `cook_cache.max_bytes` | entier | 500 Gio (`reasoning:` un serveur d'équipe tient plusieurs branches d'un gros projet ; borne de départ à nous, affinée par `bench/cuisson-cache`) | 1 Gio à 1 Pio | octets | serveur `t3dd-cook-cache` | immédiat | — |
| `cook.team_cache.trusted_signers` | liste de clés | vide | — | — | projet | immédiat | — |
| `cook.team_cache.slow_ms` | entier ou `auto` | `auto` : le cache d'équipe est coupé quand le 90e centile de son temps de réponse dépasse la médiane des durées des actions locales de la session (prendre au cache doit coûter moins que refaire) ; avant toute action locale mesurée : 250 ms, le délai médian « enregistré → prêt » que vise le banc du rechargement des shaders (`013-shaders-et-pipelines/004-…` §3.12) ; affiné par `bench/cuisson-cache` | 1 à 10 000 | ms | utilisateur | immédiat | — |
| `cook.team_cache.share_fast` | booléen | faux | — | — | projet | immédiat | — |
| `cook.verify.sample` | réel ou `auto` | `auto` : 1,0 sous 10⁴ actions, 0,05 au-delà (raison : au-delà de 10⁴ actions, 5 % en donne au moins 500, assez pour voir un écart de 1 % avec une confiance de 99 % ; loi binomiale) | 0 à 1 | fraction | projet | immédiat | — |
| `cook.release.require_control` | booléen | vrai (DEC-332) | — | — | projet | immédiat | — |
| `cook.release.key_seed`, `cook.release.key_file` | chemins | vides (livraison refusée sans eux, comme les shaders) | — | — | utilisateur (hors dépôt) | immédiat | — |
| `cook.release.encrypt` | booléen | faux | — | — | projet | build | — |
| `cook.release.cultures` | liste | la langue source (la seule qui existe tant qu'aucune traduction n'est écrite) | — | — | projet | build | — |
| `cook.release.registry_tags` | table sorte → étiquettes | vide | — | — | projet | build | — |
| `cook.release.probe_min`, `.probe_max` | entiers | 8 ; 32 (F-17) | 1 à 256 | étendues | projet | build | — |
| `cook.release.texture_level` | énuméré | `final` | `fast`, `final` | — | projet | build | — |
| `cook.release.team_cache` | énuméré | `read` | `read`, `off` | — | projet | build | — |
| `cook.release.keep` | entier | 2 | 0 à 100 | livraisons | utilisateur | immédiat | — |
| `cook.pack.zstd_level` | entier par niveau | 19 en `final`, 3 sinon (à mesurer, `bench/codecs-blocs`) | 1 à 22 | — | projet | build | — |
| `cook.pack.zstd_frame_blocks` | entier par sorte | 4 (DEC-329 ; le banc de 017 fixe) | 1 à 4 | blocs | projet | build | — |
| `cook.pack.min_gain_bytes`, `.min_gain_ratio` | entier ; réel | 16 384 (= `F_ALIGN`, 16 Kio : chaque étendue commence sur une frontière de 16 Kio, un gain plus petit qu'un bloc d'alignement ne raccourcit souvent ni le fichier ni la lecture) ; 0 (désactivé : un bloc gagné vaut déjà 6,25 % de la plus grande étendue, 16 384 ÷ 262 144 ; partie 013 §3.34) | 0 à 10⁶ ; 0 à 1 | octets ; fraction | projet | build | — |
| `cook.pack.dictionaries` | énuméré | `off` | `off`, `per_kind` | — | projet | build | — |
| `cook.pack.boot_codec` | énuméré | `lz4` (D-7 de 023 ; partie 013 §3.34) | `lz4`, `none` | — | projet | build | — |
| `cook.pack.boot_class_max_bytes` | entier | 64 Mio (à mesurer, `bench/chargement-niveau` de 017) | 0 à 4 Gio | octets | projet | build | — |
| `cook.release.priorities` | table conteneur → `i16` | 0 pour tous ; le conteneur de démarrage le plus haut | −32 768 à 32 767 | — | projet | build | — |
| `cook.pack.max_probe` | entier | 16 | 1 à 256 | comparaisons | moteur | build | — |
| `cook.texture.preview_gpu` | booléen | vrai | — | — | utilisateur | immédiat | — |
| `cook.texture.preview_adapter` | entier ou `auto` | `auto` (la carte qui ne présente pas l'éditeur, sinon celle-ci) | — | — | utilisateur | rechargement | — |
| `cook.texture.background_final` | booléen | vrai | — | — | utilisateur | immédiat | — |
| `cook.texture.bc_rdo_lambda` | réel par usage | 1,0 en couleur, 0,5 en normales, sur l'échelle de `bc7enc_rdo` (la même valeur dans la partie 014, §3.42 ; à mesurer, `bench/encodeurs-textures`) | 0 à 100 | — | projet | build | — |
| `cook.texture.astc_rdo_lambda` | réel par usage | 20 en couleur, 10 en normales (conseil des auteurs d'astc-encoder) | 0 à 100 | — | projet | build | — |
| `cook.texture.astc_block_color` | énuméré | 6×6 (à mesurer) | 4×4 à 12×12 | — | plateforme | build | — |
| `cook.texture.max_size` | entier | 8 192 | 1 à 16 384 | texels | plateforme | build | — |
| `cook.texture.inline_max_texels` | entier | 64 (à mesurer) | 1 à 4 096 | texels | plateforme | build | — |
| `cook.texture.optional_min_texels` | entier | 8 192 | 256 à 16 384 | texels | plateforme | build | — |
| `cook.texture.mip_filter` | énuméré | `kaiser` | `box`, `kaiser` | — | projet | build | — |
| `cook.texture.preserve_coverage` | booléen | vrai pour l'usage « détouré » | — | — | projet | build | — |
| `cook.texture.uncompressed_max_texels` | entier | 32 | 0 à 1 024 | texels | projet | build | — |
| `cook.texture.conditioning` | énuméré | `auto` (la plus petite après zstd) | `off`, `auto`, `always` | — | projet | build | — |
| `cook.scene.chunk_objects` | entier | 4 096 (à mesurer, `bench/cuisson-formats`) | 64 à 10⁶ | objets | projet | build | — |
| `cook.sound.chunk_max_bytes` | entier | 262 144 (= la borne de F-6 : une étendue zstd ≤ 256 Kio décodés, un morceau par étendue ; affinée par banc) | 4 096 à 262 144 | octets | plateforme | build | — |
| `cook.sound.chunk_warn` | entier | 32 (`reasoning:` 32 morceaux de 256 Kio = 8 Mio, au-delà un son devrait être de la musique en flux) | 1 à 10⁴ | morceaux | projet | build | — |
| `import.recipe.<format>` | liste ordonnée d'étapes de recette (une par format : `image`, `gltf`, `fbx`, `obj`, `usd`, `alembic`, `audio`, `font`, `fluent`) | l'étape par défaut de chaque format, enregistrée par son module (partie 014, §3.40) | étapes enregistrées | — | projet | immédiat (prochain import ou réimport) | — |
| `import.image.usage_rules` | table suffixe de nom → usage | `_n` et `_normal` → normales ; `_r`, `_rough` → rugosité ; `_m`, `_mask` → masque ; `_ao` → occlusion ; sinon `albedo` | — | — | projet | immédiat (prochain import) | — |
| `cook.texture.virtual` | booléen par recette | faux (réserve pour les textures virtuelles, P10) | — | — | projet | build | — |
| `cook.sound.first_chunk_inline_ms` | entier | 500 (DEC-329 ; à mesurer) | 0 à 10 000 | ms | plateforme | build | — |
| `cook.font.inline_max_bytes` | entier | 262 144 | 0 à 64 Mio | octets | projet | build | — |
| `cook.text.pseudo` | booléen | faux | — | — | projet | build | — |
| `asset.validate.on_save` | énuméré | `report` (l'enregistrement n'attend jamais ; partie 012, §3.28.1) | `report`, `block_release`, `off` | — | projet, utilisateur | immédiat | — |
| `asset.validate.on_release` | énuméré | `errors_fail` | `errors_fail`, `warnings_fail`, `off` (refusé si `cook.release.require_control`) | — | projet | build | — |
| `asset.validate.ci_fail_on` | énuméré | `error` | `error`, `warning` | — | projet | immédiat | — |
| `asset.validate.severity` | table code → gravité ou `off` | vide : chaque règle garde sa gravité par défaut | — | — | projet | immédiat (règles concernées revalidées) | — |
| `asset.validate.rules_enabled` | liste de codes | les règles du projet ; des règles du moteur, `cook.parent_missing` seule | — | — | projet | immédiat | — |
| `import.alembic.max_frames` | entier | 100 000 (`reasoning:` une heure à 24 images par seconde, au-delà un cache est presque toujours une erreur d'export ; un avertissement, jamais un refus) | 1 à 10⁷ | images | projet | immédiat (prochain import) | — |
| `cook_link.enabled` | booléen | vrai | — | — | hôte | immédiat | — |
| `cook_link.on_the_fly` | booléen | vrai | — | — | hôte | immédiat | — |
| `cook_link.queue_slots` | entier | 1 024 | 16 à 65 536 | événements | hôte | rechargement | — |
| `thumb.size_px` | entier | 256 | 32 à 1 024 | pixels | utilisateur | immédiat | — |
| `editor.thumbnails.budget_ms` | réel | 1,0 (borne de départ à nous : 12 % d'une image à 120 Hz, pris seulement au repos de la vue ; affinée par banc) | 0 à 16 | ms par image | utilisateur | immédiat | — |
| `editor.thumbnails.atlas_slots` | entier | 1 024 | 64 à 16 384 | places | utilisateur | rechargement | — |

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| `F_ALIGN` | 16 384 | format (F-10) ; changer = nouvelle version du format |
| taille d'un bloc logique | 65 536 | format (T-IO-6) |
| tailles des structures (`ExtentEntry` 96, `PackageEntry` 64, `Slot` 24, en-tête du conteneur 512, en-tête de l'index 128, `AssetEntry` de l'index 160) | — | format |
| magiques et versions des formats (`T3DDCTNR`, `T3IX`, `T3TX`, fichier d'identité `format = 1`) | — | format |
| noms des dossiers protégés de macOS | Desktop, Documents, Downloads, `Library/Mobile Documents` | fixés par le système, pas par nous |
| préfixe de la clé d'action (`t3dd.action.v1`) | — | format de la clé |

### Dans l'éditeur

Décision : DEC-063. Le navigateur de contenu existe (`009-editeur`) ; ce design lui donne sa source
de données, ses vignettes, l'import et l'état de la cuisson. Tous les dessins passent par les
composants de `t3dd_controls` (DEC-265).

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| les assets d'un dossier, avec vignette, niveau de texture, état (à jour, en cuisson, échec, orphelin) | source `asset` du navigateur (`AssetBrowserSource`, trait `BrowserSource`) | `t3dd_cook` (option `view`) ; branchement dans `t3dd_editor` | `registre-cuisson-editeur` | `asset.list`, `asset.get`, `thumb.get` |
| recherche qualifiée, filtres, collections | barre de recherche du navigateur ; colonne des collections existante | `t3dd_editor` | `registre-cuisson-editeur` | `asset.find`, `asset.collection.*` |
| dépôt de fichiers du système | refus visible avant le dépôt ; import en travail long avec progression et annulation | `t3dd_editor` | `registre-cuisson-editeur` | `import.can_accept`, `import.files`, `job.cancel` |
| état de la cuisson | panneau « Cuisson » : actions en cours, en attente, échecs, travailleurs, cache d'équipe, magasin | `t3dd_editor/src/panels/cooking/**` | `registre-cuisson-editeur` | `cook.status`, `cook.service.status`, `cook.team_cache.status`, `cook.store.status` |
| pourquoi recuit, rapport d'un asset | lignes d'inspecteur de l'asset choisi | `t3dd_editor/src/panels/cooking/**` | `registre-cuisson-editeur` | `cook.why`, `cook.report` |
| dépendances et référents | lignes d'inspecteur, liens cliquables | `t3dd_editor/src/panels/cooking/**` | `registre-cuisson-editeur` | `asset.deps`, `asset.referrers` |
| état de la surveillance (dossier protégé, réseau, limite) | barre d'état du navigateur | `t3dd_editor` | `registre-cuisson-editeur` | `watch.status` |
| recette et réimport | lignes d'inspecteur de l'asset importé | `t3dd_editor/src/panels/cooking/**` | `registre-cuisson-editeur` | `import.recipe.get`, `import.recipe.set`, `import.reimport` |
| problèmes de validation : par asset, gravité, règle, champ ; filtre par dossier et par gravité ; exception avec sa raison ; badge sur la vignette du navigateur | panneau Problèmes existant (`009-editeur`), lignes d'inspecteur de l'asset | `t3dd_editor/src/panels/validation/**` | `registre-cuisson-validation` | `asset.validate`, `asset.validate.report`, `asset.validate.rules`, `asset.validate.waive`, `asset.validate.unwaive` |
| vignettes 3D | vue hors écran au repos | `t3dd_editor/src/thumbnails/**` | `registre-cuisson-vignettes` | `thumb.request`, `thumb.put` |

Rien n'est accessible uniquement par ce panneau : il n'appelle que des commandes de la table ci-dessus.

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Éditeur, préférences

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Contenus chargés dès le départ** | choisir des contenus toujours chargés | aucun | personne | oui | tout | spec 018 (issue 333) |
| **Formes préparées en fond** | préparer objets et corps sans bloquer l'éditeur | oui | personne | oui | tout | spec 018 (issue 333) |
| **Dossier du cache** `cook.store.shared_read_dir` | choisir le dossier local et le dossier partagé des contenus préparés | auto | personne | oui | tout | spec 018 (issue 333) |
| **Contenus préparés pour l'éditeur** | garder une version rapide à ouvrir et choisir ses exceptions | oui | projet | oui | tout | spec 018 (issue 333) |
| **Constructions à distance** | choisir la taille et le nombre de travaux envoyés à d'autres machines | éteintes | personne | oui | tout | spec 018 (issue 333) |
| **Vert du relief inversé** | lire les images de relief selon l'autre convention | non | projet | oui | tout | spec 018 (issue 333) |
| **Regroupement d'objets** | garder ou non l'arbre des objets à l'import | gardé | personne | oui | tout | spec 018 (issue 333) |

### Éditeur, contenus du projet

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Liens entre contenus** | choisir la profondeur et l'affichage de la carte des liens | 1 | personne | oui | tout | spec 018 (issue 334) |
| **Règles de nom** | choisir un début de nom par sorte de contenu | aucune | projet | oui | tout | (issue 334) |
| **Qui peut employer quoi** | interdire à un dossier d'employer un autre dossier | tout permis | projet | oui | tout | (issue 334) |
| **Copie avec les contenus liés** | choisir ce qu'une copie emporte | liens directs | projet | oui | tout | (issue 334) |
| **Renvois après un déplacement** | proposer de retirer un renvoi que rien n'emploie | oui | projet | oui | tout | spec 018 (issue 334) |
| **Versions traduites renommées ensemble** | renommer aussi les versions traduites | oui | projet | oui | tout | (issue 334) |
| **Dossiers et formats permis** | choisir les sortes et formats permis à l'import et à la création | tous | projet | oui | tout | spec 018 (issue 334) |
| **Dossiers gardés par un fichier témoin** | garder un dossier vide dans le suivi des versions | non | projet | oui | tout | (issue 334) |
| **Contrôle à l'enregistrement** | contrôler un contenu dès son enregistrement | oui | projet | oui | tout | spec 018 (issue 334) |
| **Contrôles choisis** | éteindre un contrôle ou en exclure un dossier | tous | projet | oui | tout | spec 018 (issue 334) |
| **Contrôle des personnages variables** | contrôler les liens directs et indirects | oui | projet | oui | tout | (issue 334) |
| **Surveillance des fichiers sources** | relire tout seul un fichier source modifié | oui | personne | oui | tout | spec 018 (issue 334) |
| **Dossiers surveillés** | choisir les dossiers surveillés et leur place dans le projet | dossier du projet | personne, projet | oui | tout | spec 018 (issue 334) |
| **Attente avant de relire** | attendre la fin de l'écriture du fichier | 3 s | personne | oui | tout | spec 018 (issue 334) |
| **Création automatique** | créer un contenu pour un fichier neuf | oui | personne | oui | tout | spec 018 (issue 334) |
| **Suppression automatique** | retirer le contenu dont le fichier source a disparu | non | personne | oui | tout | spec 018 (issue 334) |
| **Changements vus au départ** | relire ce qui a changé pendant l'arrêt de l'éditeur | oui | personne | oui | tout | spec 018 (issue 334) |
| **Demande avant l'import** | demander avant de créer un contenu | oui | personne | oui | tout | spec 018 (issue 334) |
| **Fichier source supprimé avec le contenu** | supprimer aussi le fichier source | non | personne | oui | tout | spec 018 (issue 334) |
| **Dossier des sources** | choisir le dossier commun des fichiers sources | dossier du projet | projet, personne | oui | tout | spec 018 (issue 334) |
| **Options montrées au réimport** | montrer les options à chaque réimport | non | personne | oui | tout | spec 018 (issue 334) |
| **Panneau des contenus, valeurs avancées** | choisir recherche, vignettes et contrôle | livrées | personne | oui | tout | spec 018 (issue 334) |

### Essai du jeu dans l'éditeur

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Données chargées à l'essai seulement** | attendre l'essai pour charger les tables du jeu | non | projet | oui | tout | (issue 335) |

### Options de lancement

**But (issue 340), à prouver par un essai** : Une personne, un script ou une IA lance l'éditeur, le jeu ou un outil avec des options écrites. Chaque réglage accepte une valeur au lancement, sans changer le projet.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Compte du serveur de cache au lancement** | donner accès par jeton ou par l'environnement, jamais en clair | aucun | personne | non : lu au lancement | tout | spec 018 (issue 340) |
| **Serveur de cache au lancement** | choisir adresse, espace de noms et recherche du plus proche | celui de la machine | personne | non : lu au lancement | tout | spec 018 (issue 340) |
| **Dossier de cache au lancement** | choisir le dossier et qui peut le changer | celui de la machine | personne | non : lu au lancement | tout | spec 018 (issue 340) |
| **Ménage du cache** | choisir taille, âge et dossiers à vider | 60 jours | personne | non : lu au lancement | tout | spec 018 (issue 340) |
| **Contrôle du cache** | comparer un contenu gardé et un contenu refait | non | personne | non : lu au lancement | tout | spec 018 (issue 340) |
| **Cache lent mis de côté** | choisir le délai qui coupe un cache lent | 100 ms | personne | non : lu au lancement | tout | spec 018 (issue 340) |
| **Cache emporté dans un fichier** | écrire, joindre et relire un cache | non | personne | non : lu au lancement | tout | spec 018 (issue 340) |
| **Registre des contenus au lancement** | refaire la lecture du projet et choisir ses fils | auto | personne | non : lu au lancement | tout | spec 018 (issue 340) |
| **Construction partagée au lancement** | permettre ou refuser d'autres machines | auto | personne | non : lu au lancement | tout | spec 018 (issue 340) |
| **Préparer les contenus** | choisir scènes, langues, dossiers et plateformes | tout le projet | personne | non : lu au lancement | tout | spec 018 (issue 340) |
| **Reprise d'une préparation** | reprendre ce qui n'a pas changé, et le vérifier | reprise | personne | non : lu au lancement | tout | spec 018 (issue 340) |
| **Contrôle d'une préparation** | comparer deux résultats et montrer leur différence | non | personne | non : lu au lancement | tout | spec 018 (issue 340) |
| **Préparation sur plusieurs programmes** | choisir leur nombre, leur partage et leur port | auto | personne | non : lu au lancement | tout | spec 018 (issue 340) |
| **Construire les scènes** | calculer lumière et données d'une scène, puis enregistrer | rien | personne | non : lu au lancement | tout | (issue 340) |
| **Rechercher des contenus en ligne de commande** | lister liens, tailles et mémoire par contenu | à la demande | personne | non : lu au lancement | tout | spec 018 (issue 340) |

### Rendu, lumière et image

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Réduction des formes** | choisir l'outil qui réduit les formes | celui livré | projet | oui | tout | spec 018 (issue 341) |
| **Budget de points par sorte d'objet** | prévenir au-delà d'un nombre de points | éteint | projet | oui | tout | spec 018 (issue 341) |

### Paliers de qualité et appareils

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Contenus préparés lus dans l'éditeur** | lire dans l'éditeur des contenus déjà préparés | non | plateforme | oui | tout | spec 018 (issue 342) |

### Textures et matières

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Correspondances d'import des matières** | choisir la matière qui reçoit chaque sorte importée | livrées | projet | oui | tout | spec 018 (issue 343) |
| **Textures préparées en fond** | préparer sans bloquer l'éditeur | oui | personne | oui | tout | spec 018 (issue 343) |
| **Découpe par transparence** | garder la même surface quand la texture rapetisse | oui | projet | oui | tout | spec 018 (issue 343) |
| **Cuisson des matières** | choisir taille, marge et précision | livrée | personne | oui | tout | spec 018 (issue 343) |

### Physique, collisions et tissu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Collision à l'import** | créer une forme simple à l'import | oui | personne | oui | tout | spec 018 (issue 344) |

### Audio

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Sons préparés en fond** | préparer sans bloquer l'éditeur | oui | personne | oui | tout | spec 018 (issue 347) |

### Particules, effets et images plates

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Réglages d'import d'une image plate** | choisir points par mètre, compression, matière et noms reconnus | auto | projet | oui | tout | (issue 349) |
| **Images rangées ensemble** | ranger les images dans une grande texture, à la bonne taille | oui | projet | oui | tout | (issue 349) |
| **Bord ajouté aux cases** | copier le bord pour éviter un trait entre deux cases | 2 points | projet | oui | tout | (issue 349) |

### Terrain, eau et végétation

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Import de plantes** | choisir forme, échelle, matières, vent et niveaux de détail | tous | personne | oui | tout | spec 018 (issue 350) |

### Services en ligne et vie privée

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Bibliothèque de contenus en ligne** | choisir compte, qualité, format et cache | éteinte | personne | oui | tout | (issue 354) |

### Animation, personnages et capture

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Corps préparés en fond** | préparer sans bloquer l'éditeur | oui | personne | oui | tout | spec 018 (issue 355) |

### Contenus préparés et jeu livré

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Règles des contenus principaux** | déclarer les sortes, leur dossier et leur paquet | scènes | projet | oui | tout | spec 018 (issue 358) |
| **Liste des contenus livrée** | choisir les informations gardées sur chaque contenu | utiles seules | projet | oui | tout | spec 018 (issue 358) |
| **Textures et rayons par système** | choisir les formats et données ajoutés | auto | plateforme | oui | tout | spec 018 (issue 358) |
| **Contenus et classes renommés** | relier un ancien nom à son nouveau nom | auto | projet | oui | tout | spec 018 (issue 358) |
| **Reprise du travail** | refaire seulement ce qui a changé | oui | projet | oui | tout | spec 018 (issue 358) |
| **Préparation à la demande** | envoyer un contenu quand l'appareil le demande | non | personne | oui | tout | spec 018 (issue 358) |
| **Préparation en fond** | préparer pendant le travail dans l'éditeur | non | personne | oui | tout | spec 018 (issue 358) |
| **Nombre de programmes de préparation** | choisir nombre, partage et mémoire | auto | personne | oui | tout | spec 018 (issue 358) |
| **Avertissements de la préparation** | choisir gravité, affichage et arrêt sur erreur | montrés | projet | oui | tout | spec 018 (issue 358) |
| **Contenus préparés lus par l'éditeur** | permettre leur lecture | non | projet | oui | tout | spec 018 (issue 358) |
| **Réseaux de lumière faux acceptés** | continuer quand la lumière n'est pas cuite | non | projet | oui | tout | (issue 358) |
| **Effort de compression des textures** | choisir effort et perte, pour essai et pour vente | rapide puis fort | projet, personne | oui | tout | spec 018 (issue 358) |
| **Qualité des textures pour téléphone** | choisir taille des blocs et vitesse | moyenne | projet, plateforme | oui | tout | spec 018 (issue 358) |
| **Ordre des formats de texture** | choisir le format préféré, par appareil | auto | plateforme | oui | tout | spec 018 (issue 358) |
| **Familles de textures** | choisir taille, filtre et niveaux de chaque famille | livrées | projet, plateforme | oui | tout | spec 018 (issue 358) |
| **Import des textures** | choisir taille maximale, format, transparence et tailles libres | auto | projet | oui | tout | spec 018 (issue 358) |
| **Cache partagé des contenus** | choisir dossier, serveur et ménage | dossier local | personne, projet | oui | tout | spec 018 (issue 358) |
| **Service local de contenus** | choisir dossier, départ automatique et réseau | auto | personne | oui | tout | spec 018 (issue 358) |
| **Contenus à préparer dans un nuage de points** | libérer la mémoire après la préparation | oui | projet | oui | tout | (issue 358) |
| **Mémoire des tables de l'éditeur** | choisir la taille des blocs | auto | personne | oui | tout | (issue 358) |
| **Comparer deux livraisons** | montrer les contenus ajoutés, changés et leur poids | à la demande | personne | oui | tout | spec 018 (issue 358) |
| **Travail sur les contenus en ligne de commande** | choisir dossiers, filtres, nombre et enregistrement | aucun | personne | oui | tout | spec 018 (issue 358) |
| **Carte du poids des contenus** | choisir taille sur disque ou en mémoire | mémoire | personne | oui | tout | spec 018 (issue 358) |
| **Carte des liens** | choisir profondeur, filtres et sortes de liens | 1 | personne | oui | tout | spec 018 (issue 358) |
| **Préparation des contenus, valeurs avancées** | choisir contrôle, mémoire et reprise | auto | projet, personne | oui | tout | spec 018 (issue 358) |
| **Registre des contenus, valeurs avancées** | choisir recherche en fond, cache et contrôle | auto | projet, personne | oui | tout | spec 018 (issue 358) |

### Import et export

**But (issue 360), à prouver par un essai** : Un fichier importé arrive à la bonne taille, au bon endroit et avec ses matières. Les choix se gardent et se partagent.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Choix d'import par sorte** | choisir les étapes d'import pour objets et scènes | livrées | projet | oui | tout | spec 018 (issue 360) |
| **Fenêtre d'import** | montrer l'essentiel, tout, ou ce qui a changé | essentiel | personne | oui | tout | spec 018 (issue 360) |
| **Axes et unité** | tourner les axes et convertir l'unité | oui | personne | oui | tout | spec 018 (issue 360) |
| **Place, angle et échelle à l'import** | choisir les trois | neutres | personne | oui | tout | spec 018 (issue 360) |
| **Contenu qui existe déjà** | remplacer, garder ou ignorer | remplacer | personne | oui | tout | spec 018 (issue 360) |
| **Noms des objets importés** | choisir nom et espace de noms | ceux du fichier | personne | oui | tout | spec 018 (issue 360) |
| **Normales** | lire celles du fichier ou les calculer, et choisir la méthode | lire | personne | oui | tout | spec 018 (issue 360) |
| **Objets joints** | réunir tous les objets en un seul | non | personne | oui | tout | spec 018 (issue 360) |
| **Pivot à l'import** | choisir l'origine du fichier ou le pivot de l'objet | origine | personne | oui | tout | spec 018 (issue 360) |
| **Niveaux de détail importés** | lire ou calculer les niveaux et leurs distances | lire | personne | oui | tout | spec 018 (issue 360) |
| **Triangles vides** | retirer les triangles sans surface | oui | personne | oui | tout | spec 018 (issue 360) |
| **Couleurs de sommet** | lire, ignorer ou remplacer | lire | personne | oui | tout | spec 018 (issue 360) |
| **Cheveux et volumes importés** | choisir cheveux, volumes et sons | tous | personne | oui | tout | spec 018 (issue 360) |
| **Matières importées** | créer, réemployer ou ignorer | créer | personne | oui | tout | spec 018 (issue 360) |
| **Noms des images d'une matière** | choisir le nom lu pour couleur, relief et clarté | livrés | personne | oui | tout | spec 018 (issue 360) |
| **Matières de secours d'une scène échangée** | choisir la matière de chaque sorte lue | livrées | projet | oui | tout | spec 018 (issue 360) |
| **Bibliothèques de matières** | choisir dossiers et finesse des matières calculées | livrées | personne | oui | tout | (issue 360) |
| **Matières et images d'un objet échangé** | écrire matières, images et informations avec l'objet | oui | personne | oui | tout | spec 018 (issue 360) |
| **Matières cuites en images** | choisir taille, filtre et valeurs cuites | 1024 | personne | oui | tout | spec 018 (issue 360) |
| **Images à couches** | garder calques cachés et taille du document | non | personne | oui | tout | (issue 360) |
| **Contenu d'une scène importée** | choisir objets, caméras, lumières et vides | tous | personne | oui | tout | spec 018 (issue 360) |
| **Scène liée à un fichier ouvert** | suivre le choix et garder les avis | oui | personne | oui | tout | (issue 360) |
| **Règles des scènes échangées** | choisir cache, dossiers et schémas ajoutés | livrés | projet | oui | tout | (issue 360) |
| **Export d'une scène** | choisir objets, plages, couches et caméras | tout | personne | oui | tout | (issue 360) |
| **Lien direct avec un autre programme** | suivre les changements et se reconnecter | oui | personne | oui | tout | (issue 360) |
| **Recette de préparation** | enchaîner des étapes et valider | à la main | personne | oui | tout | (issue 360) |
| **Finesse des surfaces lisses** | choisir écart, angle et longueur d'arête | moyenne | personne, projet | oui | tout | (issue 360) |
| **Programmes de dessin industriel** | choisir ce qui est lu : variantes, éclairage, calques | tout | personne | oui | tout | (issue 360) |
| **Format d'export d'un objet** | choisir version, texte, formes et source | version courante | personne | oui | tout | spec 018 (issue 360) |
| **Import, valeurs avancées** | choisir formats permis, conversion et contrôle | livrées | personne, projet | oui | tout | spec 018 (issue 360) |
| **Scènes échangées, valeurs avancées** | choisir chargement, partage et cache | auto | personne, projet | oui | tout | (issue 360) |
| **Dessin industriel, valeurs avancées** | choisir couture, finesse, cache et programmes séparés | auto | personne | oui | tout | (issue 360) |

### Modélisation, peinture et outils de forme

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Nuages de points importés** | choisir échelle, doublons, centre et normales | auto | projet | oui | tout | (issue 361) |
| **Choix dans un nuage de points** | choisir cadre, lasso, forme ou pinceau, et les aides | cadre | personne | oui | tout | (issue 361) |
| **Dessins vectoriels** | choisir la finesse des courbes | moyenne | projet | oui | tout | (issue 361) |

### Débogage et mesure

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Construction en avance des contenus** | préparer des contenus avant le travail | non | projet | oui | tout | spec 018 (issue 364) |
