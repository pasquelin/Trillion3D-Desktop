# Shaders et pipelines — 4. API publique
Index : [Sommaire et validation](001-shaders-et-pipelines-sommaire-et-validation.md)

## 4. API publique

Esquisses, en anglais comme le code. Aucun générique public entre crates. Les types de la forme d'un
pipeline sont ceux de `gpu` (§3.4).

```rust
// t3dd_shader_package — no kind: an ordinary library; the one format of a package
pub struct PackageBytes { /* bytes read whole from a file, aligned for rkyv; owned */ }
pub struct PackageView<'p> { /* checked archived view: header, signed table, artifacts, interfaces, recipes, inventory, archives */ }
pub fn read_package(bytes: &PackageBytes) -> Result<PackageView<'_>, PackageError>;   // rkyv byte check, once
pub const PACKAGE_FORMAT_VERSION: u32;
pub enum PackageError { /* each with its code, shader.* */ }
// option `write` only (t3dd_shader_build, the tooling; never the game nor the module): write_package (R3.3)

// t3dd_gpu_words::seal (layer 2) — the form of the signed table, read by the boundaries and the reference engine
pub struct SealTable; pub struct SealEntry;                                                  // the reader, no option
// option `write` only (the tooling, and the dev-dependencies of the two readers): the one writer (§3.10, R2.1)
pub struct SealWritten { /* the hash and the capability names */ }
pub fn write_seal_table(/* entries */) -> Result<(Vec<u8>, SealWritten), /* the count that does not fit a 32-bit word */>;

// t3dd_shader — kind = "module", module `shader` (game, editor hosts)
pub struct ShaderSystem { /* packages, recipes, per device: variant tables, load gates, known-miss set, owner counts, stats */ }
define_handle! { pub struct RecipeId; }
define_handle! { pub struct PackageId; }
pub struct OwnerKey(/* u64 */);                   // who holds pipelines: a compiled shape, an asset, an output
impl OwnerKey { pub const fn new(head: t3dd_gpu::OwnerHead, number: u64) -> OwnerKey; }   // the head of the module: one line per module in OwnerHead, a duplicate does not compile
pub struct AxisValues(pub u64);                   // a recipe's axis values packed by declared bit ranges
pub enum AxisKind { Program, Constant, Branch }
pub enum Need { ForLoad, Ahead, Reconfigure, OnDemand }
pub enum PipelineQuality { Specialized, Branching, Neutral }
pub struct Resolved { pub pipeline: PipelineId, pub quality: PipelineQuality }
pub struct RecipeDecl { /* generated from the manifest: name, entries per stage, axes, FixedState, TargetShape, shared structure hashes */ }

impl ShaderSystem {
    // posts a background work (`001-socle-du-moteur-et-reglages/amendements/084-un-module-pose-un-travail-de-fond-en-boite-sa-fin-redemande.md`, ModuleOpener::spawn_background; blocking: it reads a file)
    // that reads and byte-checks the package; background_done hands PackageBytes back at a service point,
    // where gpu.verify_package runs and the recipes are declared
    pub fn begin_package_load(&mut self, opener: &ModuleOpener, path: PathBuf) -> Result<BackgroundTicket, ShaderError>;
    pub fn load_package(&mut self, bytes: PackageBytes) -> Result<PackageId, ShaderError>;   // at the service point, from background_done
    pub fn unload_package(&mut self, package: PackageId) -> Result<(), ShaderError>;         // refused while one of its pipelines has an owner
    pub fn declare(&mut self, recipe: &RecipeDecl) -> Result<RecipeId, ShaderError>;         // shader.layout_mismatch, shader.unknown_entry
    pub fn request(&mut self, device: &GpuDevice, recipe: RecipeId, values: AxisValues, need: Need, owner: OwnerKey) -> Result<Resolved, ShaderError>;
    pub fn admit_shape(&mut self, device: DeviceId, pipelines: &[PipelineId], owner: OwnerKey) -> Result<(), ShaderError>;   // S1: the list a compiled shape holds; shader.unknown_pipeline
    pub fn release(&mut self, device: DeviceId, owner: OwnerKey);
    pub fn load_gate(&self, device: DeviceId) -> LoadGate;
    pub fn variant_table(&self, device: DeviceId) -> VariantTable;
}
pub struct LoadGate { /* Send + Sync: atomic counts */ }
impl LoadGate { pub fn pending(&self) -> u32; pub fn failed(&self) -> u32; }
pub struct VariantTable { /* Send + Sync view, swapped at service points */ }
impl VariantTable {
    pub fn get(&self, recipe: RecipeId, values: AxisValues) -> Resolved;                    // no allocation, no lock; a miss gives Branching or Neutral, deposited in a bounded queue
    pub fn fill_list(&self, slots: &[(RecipeId, AxisValues)], out: &mut [PipelineId]) -> ListFill;   // a GPU-chosen list: same index per slot, best ready variant
}
pub enum ListFill { Ready, NotReady { slot: u32 } }
pub enum ShaderError { /* each with its code, shader.* */ }

// t3dd_shader_build — kind = "tool" (the t3dd tool, the editor; never a game)
pub struct BuildRequest { /* manifests, apis, profile (development | release); the key follows the profile (§3.11), never a path given here */ }
pub struct BuildReport { /* per source: programs, pipelines, cache hits, durations; per axis: factor; failures with file:line; timed-out jobs */ }
pub struct BuildJob { /* the runs in flight (t3dd_process_transport::ToolRuns), their output files, pending keys */ }
impl BuildJob {
    pub fn start(request: &BuildRequest, wake: Box<dyn ServiceWaker>) -> Result<BuildJob, BuildError>;   // launches the first compilers, returns at once
    pub fn advance(&mut self) -> BuildProgress;   // at a service point after a wake: reads the ended runs (no polling), launches the next ones
    pub fn cancel(&mut self);                     // every tree in flight stopped
}
pub enum BuildProgress { Running { done: u32, total: u32 }, Finished(BuildReport), Failed(BuildError) }

// t3dd_shader_build, option `signing` (the t3dd tool, the reload service, the tooling alone; never the editor):
// moved from xtask/src/test_shaders.rs, same behaviour, own error type; launches no process
pub mod signing {
    pub const SLANGC_VARIABLE: &str;                                                        // "T3DD_SLANGC"
    pub fn machine_key(data: Option<&Path>) -> Result<KeyPair, SigningError>;               // read, or draw once: t3dd/dev-shader-key/seed
    pub fn development_public_key(data: Option<&Path>) -> Option<String>;                   // never draws
    pub fn sign(key: &KeyPair, table: &[u8]) -> Signature;                                  // Ed25519, no noise
    pub fn needs_of(shown: &str, text: &str) -> Result<Vec<String>, SigningError>;          // the `// t3dd-needs:` head line
    // the caller's setting (value, name), then T3DD_SLANGC, then the system path (t3dd_process_transport::programs_on_path)
    pub fn find_slangc(root: &Path, setting: (&str, &str), variable: Option<&OsStr>, path: Option<&OsStr>) -> Result<Option<PathBuf>, SigningError>;
    pub fn slangc_version_of(output: &str) -> Option<&str>;                                 // pure: the first line that is not empty; each process launches `slangc -v` itself
    pub const VERSION_NUMBERS: usize;                                                       // 3
    pub fn version_numbers(version: &str) -> [u64; VERSION_NUMBERS];
}

// requested from core.md (t3dd_process_transport, option `runs`): one-shot launches, over the
// same private tree and wait modules as ChildTransport (one writing, DEC-072)
pub struct ToolRuns { /* its waiting threads (one per run in flight, born on demand), its lane of ends */ }
define_handle! { pub struct ToolRunId; }
pub struct ToolLaunch { pub program: PathBuf, pub folder: PathBuf, pub args: Vec<OsString>, pub stdout: PathBuf, pub stderr: PathBuf, pub deadline: Duration, pub deadline_setting: &'static str }
pub enum ToolRunEnd { Exited { status: ExitStatus }, TimedOut { waited_ms: u64, setting: &'static str }, Cancelled, NotLaunched { reason: String } }
impl ToolRuns {
    pub fn new(max_in_flight: NonZeroU32, wake: Box<dyn ServiceWaker>) -> ToolRuns;
    pub fn start(&self, launch: ToolLaunch) -> Result<ToolRunId, ToolRunRefused>;   // returns at once; Busy past max_in_flight
    pub fn cancel(&self, run: ToolRunId);                                            // the whole tree stopped
    pub fn take_ended(&self, into: &mut Vec<(ToolRunId, ToolRunEnd)>);               // at a service point, after a wake
}
```

`KeyPair` et `Signature` sont ceux de `ed25519-compact` (dans l'outil seulement) ; `ContentHash` de
`t3dd_collections` ; `ModuleOpener`, `BackgroundTicket` et `BackgroundWork` de `core.md` amendement [`084-un-module-pose-un-travail-de-fond-en-boite-sa-fin-redemande`](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md) ;
`NameKey`, `NameId`, `define_handle!`, `BoundedQueue` viennent de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; `ServiceWaker` de
`t3dd_command` (`007-commandes-les-trois-surfaces.md` §3.14.1, celui que prend déjà `t3dd_process_transport`) ;
`PipelineId`, `DeviceId`, `SealedArtifact`, `VerifiedPackage` et les types de la forme d'un pipeline de
`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` ; tâches de service d'`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`.


#### Règles de réalisation

Chaque règle porte un identifiant stable `Rk.n`, cité par les autres parties.

**R4.1** **`request` nomme son périphérique par `&GpuDevice`**, non par `DeviceId` comme l'écrit le §4 : il crée sur ce périphérique, et le lui prêter évite de tenir une référence faible et de la monter à chaque demande ; son numéro est lu par `GpuDevice::id`. `admit_shape`, `release` et `load_gate` prennent `DeviceId` ; `variant_table(device)` est `ShaderState::variant_table` (R3.30 (b)).

**R4.2** **Un périphérique que le module ne sert pas** : `request` et `admit_shape` sont refusés (`shader.no_device`), `release` ne rend rien, `load_gate` donne une porte qui n'attend rien et `variant_table` une table où rien n'est préparé (chaque recherche sautée) — rien de ce périphérique n'est préparé. Le périphérique servi est celui du dernier point de service (`serve_device`, lu par `t3dd_gpu::module_devices`), ou le premier qu'une demande nomme avant tout point de service ; jusqu'à `gpu-L9`, un seul. Son état n'a pas à être remis à zéro quand il change : le périphérique du module `gpu` ne change pas pendant la vie du module `shader`, qui le requiert (éteindre `gpu` éteint `shader`, et le rallumer prépare un état neuf). Les commandes résolvent `device?` par le numéro que l'état du module tient depuis son installation, lu par `module_devices` sans monter la référence faible, ou par le périphérique servi. L'argument `device?` est accepté aussi par `shader.pipeline.get` (le §9 l'écrit obligatoire) : vide, le périphérique servi.
