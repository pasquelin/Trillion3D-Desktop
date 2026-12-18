# gpu — amendement 10, suite 26
Index : [gpu.md](001-gpu-sommaire-et-validation.md) · [amendements](../../P2/010-gpu/README.md)

**Bloc S1 de l'amendement 10** (lignes 2, 4, 35 et 38) : remplace, au §4, le bloc `DeviceBackend` ; ce qui touche aux identités et aux capacités est au bloc S3 :

```rust
// backend contract (§3.23): one trait object; gpu-L2 to gpu-L4 each add a supertrait, gpu-L5 on add methods with a default body here (§14)
pub trait DeviceBackend: Send + Sync + ObjectBackend + SubmitBackend + DeviceSurfaceBackend {
    fn as_any(&self) -> &dyn core::any::Any;                    // cold; read through GpuDevice::realization only (amendment 7)
    fn read_fault(&self, out: &mut FaultInfo) {}                // gpu-L8; default: writes nothing, said in its documentation
}
pub struct Footprint { pub bytes: u64, pub align: u64 }
pub struct MemoryReading { pub budget_bytes: u64, pub used_bytes: Option<u64> }
pub enum RegionOutcome { Opened, NotYet }
pub trait ObjectBackend: Send + Sync {                          // gpu-L2, src/backend/objects.rs; no default body
    fn footprint(&self, resource: ResourceDesc<'_>) -> Result<Footprint, GpuError>;      // amendment 10, line 96
    fn memory(&self) -> MemoryReading;                                                   // line 96
    fn open_upload_region(&self, region: u32, after: Option<NativeWait>) -> Result<RegionOutcome, GpuError>;   // the service point only; line 105
    fn upload_write(&self, region: u32, bytes: u64, write: &mut dyn FnMut(&mut UploadBytes<'_>)) -> Result<u64, GpuError>;   // amendment 10 line 202, accorded in place (2026-12-01; validated by DEC-233): the slice became UploadBytes (the old form: FnMut(&mut [MaybeUninit<u8>])) -> Result<u64, GpuError>;   // the offset in the ring; line 110
    // amendment 10 line 208 (inserted 2026-12-01; validated by DEC-233): fn upload_taken(&self, region: u32) -> Result<u64, GpuError>;
    //   fn switch_upload_ring(&self, ring: NativeSlot) -> Result<RegionOutcome, GpuError>;   // the service point only; NotYet while a slice of the current ring lives
    fn create(&self, request: &CreateRequest<'_>) -> Result<NativeSlot, GpuError>;
    fn retire(&self, slot: NativeSlot) -> Result<(), GpuError>;
    fn release(&self, slot: NativeSlot) -> Result<Released, NotYet>;   // pub enum Released { Gone, Nulled }; amendment 10 line 191; from the second time of gpu-L2; until then `Result<(), NotYet>`
    fn service(&self);
    fn is_ready(&self, slot: NativeSlot) -> bool;
    fn completed(&self, queue: NativeQueue) -> u64;
}
pub trait SubmitBackend: Send + Sync {                          // gpu-L3, src/backend/submit.rs; no default body
    fn encode(&self, block: &[&CommandTape], handles: &HandleTable<'_>, out: &mut NativeBatch) -> EncodeReport;   // HandleTable<'_>: amendment 10 line 206, accorded in place (2026-12-01; validated by DEC-233) // amendment 10 line 218 (draft 2026-12-02; its validation is the conducting agent's, DEC-233): becomes fn encode(&self, block: &[&CommandTape], handles: &HandleTable<'_>, part: u32, out: &mut NativeBatch) -> EncodeReport; part: the rank of the part of the encoding node for an image batch (< W' <= gpu.pools.max_per_queue), 0 and unread for a background batch
    fn submit(&self, queue: NativeQueue, batches: &mut BatchList, waits: &[NativeWait]) -> Result<u64, GpuError>;
    fn resubmit_kept(&self, queue: NativeQueue, kept: &KeptBatch, waits: &[NativeWait]) -> Result<u64, KeptStale>;
    fn wait_any(&self, armed: &[NativeWait], timeout: NanoDuration) -> WaitOutcome;
    // amendment 10 line 221 (2026-12-02): fn cut_wait(&self); WaitOutcome gains Cut (§4)
    // amendment 10 line 228 (validated), carried in place 2026-12-03; the carrying written by the architect in draft, its validation falls to the conducting agent, DEC-233: fn wake_wait(&self); WaitOutcome gains Woken (§4)
    // amendment 10 line 207 (inserted 2026-12-01; validated by DEC-233): create_readback_ring(&self, slots: u32, slot_bytes: u64) -> Result<ReadRingId, GpuError>;
    //   release_readback_ring(&self, ring: ReadRingId) -> Result<(), GpuError>; read_slot(&self, ring: ReadRingId, slot: u32, read: &mut dyn FnMut(&[u8])) -> Result<SlotRead, GpuError>;
    //   abandon_slot(&self, ring: ReadRingId, slot: u32) -> Result<(), GpuError>; SlotRead { Read, NotYet, Lost }
    // amendment 10 line 212 (inserted 2026-12-01; validated by DEC-233): NativeBatch carries the kind the layer sets before encode, BatchKind::{Image, Background};
    //   encode opens a Background batch in a background pool; submit refused by gpu.queue_busy before any native call leaves the list as it was
    // amendment 10 line 215 (inserted 2026-12-02; written by the architect in draft, its validation to the conducting agent, DEC-233):
    //   fn encode_kept(&self, tape: &CommandTape, handles: &HandleTable<'_>, queue: NativeQueue) -> Result<KeptBatch, GpuError>;   // off the frame, in a KeptPool
    //   fn discard(&self, batches: &mut BatchList) -> Result<(), GpuError>;   // drains the list: each batch ended unsubmitted, epoch token closed, no wait, no allocation
    //   twelve methods (wake_wait at gpu-L4, amendment 10 line 228 (validated); carried in place 2026-12-03; the carrying written by the architect in draft, its validation falls to the conducting agent, DEC-233); NativeBatch (20 bytes, neither Copy nor Clone, a handle to a case of the realization), BatchList, EncodeReport, SkipReason, KeptBatch, KeptStale, WaitOutcome: line 215
    //   every commit of gpu-L3 compiles: on the reference, a method whose turn has not come refuses by its name (line 216)
}
pub trait DeviceSurfaceBackend: Send + Sync { /* gpu-L4, src/backend/surface.rs: makes a Box<dyn SurfaceBackend>; no default body */ }
// GpuBackend gains, in gpu-L8: fn watch_adapters(&mut self, wake: WakeHandle) -> Result<(), GpuError>
//   with a default body refusing gpu.path_blocked { capability: "adapter_watch" } (Vulkan keeps it: reread by command)
```

Les commentaires de chaque méthode (preuve du rendu, attentes vérifiées, `DeviceId`, etc.) restent ceux
du bloc actuel du §4 ; seul leur trait change. Les types `CreateRequest`, `NativeSlot`, `NotYet`,
`NativeQueue`, `NativeWait` (que prend `open_upload_region`), `Footprint`, `MemoryReading`, `RegionOutcome` sont à `gpu-L2` ; `CommandTape`, `HandleTable`, `NativeBatch`, `EncodeReport`,
`BatchList`, `KeptBatch`, `KeptStale`, `WaitOutcome` à `gpu-L3` (leur forme, avec `BatchKind` et `SkipReason` : amendement 10 ligne 215, insérée le 2026-12-02 ; écrite par l'architecte, validée par DEC-233 après sa conformité) ; `FaultInfo` à `gpu-L8`.
`DisplayKey` vient de `t3dd_base` (`core.md` amendement 25 point 25 ; amendement 1, ligne 18, d'ici).

Ce que chaque méthode d'`ObjectBackend` tient (amendement 10, ligne 153), à écrire dans la documentation du trait :

```rust
// create: refused, nothing is made: no case written, no dependant taken, nothing to give back; a resource placed in a heap keeps that heap alive until the resource is released, as a view keeps its resource
// retire: notes now, on every native queue of the device, the last value submitted there; refused, nothing is marked and nothing noted; the layer calls it before the request enters its queue
// release: releases only once every queue reached the value retire noted on it and no other object names the slot; a view or a sampler in two calls: the first writes the neutral value into its case and gives Ok(Released::Nulled), a later one destroys it and gives Ok(Released::Gone) (amendment 10 line 191; from the second time of gpu-L2; until then `Result<(), NotYet>`); a slot whose retire has not returned Ok gives NotYet, nothing released; a slot of another generation, released already, gives Ok(Released::Gone) and nothing is done
// service: moves the proof forward without ever waiting for the GPU: it reads only what the GPU has already reached
// open_upload_region: after = None means a region never submitted; for a region already open it gives Opened, its position and its slices kept
// upload_write: the offset returned is a multiple of GpuLimits::upload_align_bytes of its own profile; write never calls the ring again, a slice being lent for the time of the call
// drop of the realization: gives back every native object it still holds, released or not, once the single wait of the closing is done; only what that wait counts kept (kept_at_close) survives the device
```

**Bloc S3 de l'amendement 10** (lignes 4 à 6, 8, 11, 22, 28, 29, 38 et 49) : remplace, au §4, les identités, les capacités, le choix de l'adaptateur et `GpuBackend` :

```rust
// t3dd_gpu — paths, identities and capabilities
pub struct PathId(u8);                                         // rank in the one table of names; compared as an integer
impl PathId { pub const OFF: PathId; /* one constant per path, written with the table */ pub fn name(self) -> &'static str; }  // names: commands and messages only
pub enum BlockReason { NotCarried, ForcedNotCarried, ModuleNotChosen }       // one byte
impl BlockReason { pub fn text(self) -> &'static str; }
pub enum PathState { Taken(PathId), Forced(PathId), Blocked(BlockReason) }   // two bytes; the capability is the row
pub enum ApiFamily { Metal, Vulkan, D3d12, Console, WebGpu }
pub struct LinkSet(u8);                                        // bit i: link i of the cell of its column
pub struct CapabilityProfile { pub column: ApiFamily, pub family: &'static str, pub links: [LinkSet; Technique::COUNT],
                               pub tile_based: bool, pub render_pass_tier: Option<u8>, pub memory: AdapterMemory, pub limits: GpuLimits }
                                                               // read off-frame at listing; memory.budget_bytes: as listed, the live budget is gpu-L2's
pub enum FloorVerdict { Meets, Below { missing: &'static str, reason: &'static str } }
pub struct GpuAdapterInfo { pub id: AdapterId, pub kind: AdapterKind, pub name: NameId, pub driver: DriverIdentity,
                            pub unified_memory: bool, pub floor: FloorVerdict, pub displays: Box<[DisplayKey]>, pub profile: CapabilityProfile }
                                                               // driver.api: the highest generation the adapter carries
pub struct GpuCapabilities { /* the profile, the generation spoken, one PathState per technique; fixed at open */ }
impl GpuCapabilities {
    pub fn select(adapter: &GpuAdapterInfo, options: &DeviceOptions) -> Result<GpuCapabilities, GpuError>;  // off-frame, once per open; gpu.path_blocked when binding is blocked
    pub fn api(&self) -> GpuApiLevel;                           // the generation spoken: the value of the fact gpu.api; Reference under the reference backend
    pub fn path(&self, technique: Technique) -> PathState;      // one indexed load
    pub fn takes(&self, technique: Technique, path: PathId) -> bool;   // one byte compared
    pub fn profile(&self) -> &CapabilityProfile;
}
pub enum AdapterChoice { Auto, Rank(u32), Id(AdapterId) }
impl AdapterChoice { pub fn parse(text: &str) -> Option<AdapterChoice>; }  // total on the texts of the pattern
impl core::fmt::Display for AdapterChoice { /* the one written form: auto, rank:<n>, id:<x> */ }
pub enum AdapterAsked { Rank(u32), Id(AdapterId) }             // what gpu.adapter_not_found names
impl GpuSystem {
    pub fn choose(&self, choice: AdapterChoice, allow_software: bool, window_display: Option<DisplayKey>) -> Result<AdapterId, GpuError>;
}
impl GpuDevice { pub fn identity(&self) -> &DriverIdentity; }   // the adapter's, api = the generation spoken: the key of the pipeline cache

pub trait GpuBackend: Send {
    fn adapters(&mut self) -> Result<Vec<GpuAdapterInfo>, GpuError>;   // off-frame; driver.os_version left 0
    fn open(&mut self, adapter: AdapterId, capabilities: &GpuCapabilities, options: &DeviceOptions)
        -> Result<Box<dyn DeviceBackend>, GpuError>;                    // opens exactly what select chose
    fn as_any(&self) -> &dyn core::any::Any;
}
pub struct Realization { pub backend: BackendChoice, pub make: fn(&BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> }
pub struct BackendOptions { /* values read before any listing; one field per lot (§14) */ }
pub struct GpuModule;                                          // the ModuleDefinition of `gpu`; all its code here
impl GpuModule { pub const fn new(platform: &'static [Realization], reference: Option<Realization>) -> GpuModule; }
// t3dd_gpu (option reference-backend): pub const REFERENCE_REALIZATION: Realization;
// t3dd_gpu_metal, t3dd_gpu_vulkan, t3dd_gpu_d3d12: pub const REALIZATION: Realization;   // their L1 lot
// t3dd_gpu_module: pub static MODULE: GpuModule;              // the module `gpu`, its list chosen by cfg(target_os)

// t3dd_metal_bridge, F15 (amendement 10 ligne 33)
pub fn take_background_pool(&self, queue: NativeQueue) -> Result<BackgroundPool, BackgroundRefusal>;
pub enum BackgroundRefusal { Exhausted(PoolExhausted), Refused(BridgeError) }   // gpu.pool_exhausted, counted; gpu.unknown_queue, not counted
impl BackgroundRefusal { pub fn code(&self) -> &'static str; }
```

**Bloc de la ligne 63** (les noms publics de `gpu-L1` hors du « Bloc S3 ») :

```rust
// read by the backends (metal-L1, vulkan-L1, d3d12-L1) to build their profile
pub struct Link { pub path: PathId, pub metal4_only: bool }
pub struct PathRow { /* fields private to the crate */ }
impl PathRow { pub fn cell(&self, family: ApiFamily) -> &'static [Link]; }
impl Technique {
    pub const ALL: [Technique; 28];
    pub const COUNT: usize;
    pub const fn rank(self) -> usize;
    pub fn row(self) -> &'static PathRow;
    pub fn name(self) -> &'static str;                         // the commands, the messages
    pub fn named(name: &str) -> Option<Technique>;             // gpu.capability.get (second step)
}
impl LinkSet { pub const NONE: LinkSet; pub const ALL: LinkSet; pub const fn with(self, rank: usize) -> LinkSet; pub const fn carries(self, rank: usize) -> bool; }
impl PathState { pub fn path(self) -> Option<PathId>; }       // the path in use, None when blocked or off
impl core::fmt::Display for PathId { /* its name */ }
pub struct AdapterMemory { pub device_bytes: u64, pub budget_bytes: u64 }
pub struct GpuLimits { pub resource_slots: u32, pub sampler_slots: u32, pub max_buffer_bytes: u64,
                       pub max_texture_2d_side: u32, pub max_group_threads: u32, pub descriptor_bytes: u32, pub upload_align_bytes: u32 }
// read by the module (facts, commands) and by the tests of the lots that follow
impl GpuSystem { pub fn new(backend: Box<dyn GpuBackend>, os_version: Option<OsVersion>) -> Result<GpuSystem, GpuError>; }
pub struct OsVersion { pub major: u16, pub minor: u16, pub patch: u16 }
impl OsVersion { pub fn parse(text: &str) -> Option<OsVersion>; pub const fn packed(self) -> u64; }
impl GpuDevice { pub fn adapter(&self) -> AdapterId; }
impl GpuCapabilities { pub fn indirect_level(&self) -> u8; }  // the fact gpu.indirect_level, one field read
impl AdapterKind { pub const fn as_str(self) -> &'static str; }
impl GpuApiLevel { pub const fn as_str(self) -> &'static str; }  // the value of the fact gpu.api
pub struct AdapterChange { pub added: Vec<AdapterId>, pub removed: Vec<AdapterId> }
impl AdapterChange { pub fn is_empty(&self) -> bool; }
impl core::fmt::Display for AdapterId { /* id:<x>, lowercase hexadecimal */ }
impl core::fmt::Display for AdapterAsked { /* rank:<n> or id:<x> */ }
pub struct PathForces(/* private */);                          // the type of DeviceOptions::paths; no public method
pub struct PathSettingValues<'a> { pub queue: &'a GpuQueueSettings, pub tile: OnOffChoice, pub mesh: AutoOffChoice,
                                   pub rays: AutoOffChoice, pub indirect_max_level: Option<u8>, pub force: &'a KeyedSetting<PathForceChoice> }
impl PathSettingValues<'_> { pub fn forces(&self) -> Result<PathForces, &'static str>; }
pub const PATH_FORCE_KEYS: &str;                              // "gpu_path_capabilities", for setting_keys (second step)
// constants of settings: public by the rule of the hard-coded values (the `hardcoded` check)
pub const ADAPTER_CHOICE_AUTO: &str;                          // default of gpu.adapter.choice
pub const INDIRECT_MAX_LEVEL_LOWEST: u8;                      // bound of gpu.indirect.max_level
pub const INDIRECT_MAX_LEVEL_HIGHEST: u8;                     // bound of gpu.indirect.max_level
pub const INDIRECT_MAX_LEVEL_RULE_CAP: u8;                    // the rule's cap when the setting is empty
pub mod codes { pub static ALL: &[&ErrorCode]; /* and one constant per code */ }
// t3dd_gpu: the resources of the module, public until the module declares them (core.md amendement 25 point 194), then pub(crate) (amendement 10, gpu-L1)
pub static GPU_RESOURCES: ResourceSet;                        // { module: "gpu", resources: [the state of the module], events: [] }
// t3dd_settings::fact_names: the names of the facts gpu.*, written once, read by KNOWN_FACTS and by the facts of the module
pub const GPU_ADAPTER_COUNT: &str;                            // "gpu.adapter_count"
pub const GPU_UNIFIED_MEMORY: &str;                           // "gpu.unified_memory"
pub const GPU_MEMORY_DEVICE_BYTES: &str;                      // "gpu.memory.device_bytes"
pub const GPU_MEMORY_BUDGET_BYTES: &str;                      // "gpu.memory.budget_bytes"
pub const GPU_TILE_BASED: &str;                               // "gpu.tile_based"
pub const GPU_RENDER_PASS_TIER: &str;                         // "gpu.render_pass_tier"
pub const GPU_API: &str;                                      // "gpu.api"
pub const GPU_FAMILY: &str;                                   // "gpu.family"
pub const GPU_QUEUE_ASYNC_NATIVE: &str;                       // "gpu.queue.async_native"
pub const GPU_INDIRECT_LEVEL: &str;                           // "gpu.indirect_level"
pub const GPU_MESH: &str;                                     // "gpu.mesh"
pub const GPU_RAYS: &str;                                     // "gpu.rays"
// the reference backend (feature reference-backend), for the tests of this crate and of the next ones
pub struct ReferenceBackend; impl ReferenceBackend { pub fn new(adapters: Vec<GpuAdapterInfo>) -> ReferenceBackend; }
pub struct ReferenceDevice;
impl ReferenceDevice { pub fn adapter(&self) -> AdapterId; pub fn capabilities(&self) -> &GpuCapabilities; pub fn runtime(&self) -> Option<&RuntimeConstraints>; }
pub const ALL_LINKS: [LinkSet; Technique::COUNT];
pub fn simulated_profile(column: ApiFamily, links: [LinkSet; Technique::COUNT]) -> CapabilityProfile;
pub fn simulated_adapter(id: AdapterId, kind: AdapterKind, floor: FloorVerdict, profile: CapabilityProfile) -> Result<GpuAdapterInfo, NameError>;
// gpu-L2: read by the service point, by PassRecorder::upload (gpu-L3), by the integration tests and by the realizations
impl GpuDevice { pub fn begin_upload_region(&self, region: u32) -> Result<RegionOutcome, GpuError>; }   // calls the realization only for a region never submitted or sealed; an open region: Opened, nothing changed
impl GpuDevice { pub fn take_upload_chunk(&self, region: u32, bytes: u64, write: &mut dyn FnMut(&mut UploadBytes<'_>)) -> Result<UploadChunk, GpuError>; }   // amendment 10 line 202, accorded in place (2026-12-01; validated by DEC-233): the slice became UploadBytes (the old form: FnMut(&mut [MaybeUninit<u8>])) -> Result<UploadChunk, GpuError>; }   // exactly bytes, the offset aligned by the realization
pub struct UploadChunk { pub offset: u64, pub bytes: u64 }   // bytes: exactly those asked
impl GpuDevice { pub fn trim(&self, dry_run: bool) -> TrimReport; }   // destroys first, counts only what it could give back (amendment 10)
pub struct TrimReport { pub given_back_bytes: u64, pub refused_blocks: u32 }
pub struct MemoryStatus { pub budget_bytes: u64, pub used_bytes: Option<u64>, pub taken_bytes: u64, pub pressure: MemoryPressure }   // taken_bytes: the footprint the API gives for what the engine took (amendment 10)
pub struct MemoryReport { /* the fields of MemoryStatus, then the blocks, the resources and the rings with their high marks, and card_limited: a CardLimited per size the limit of the card took, with the size asked (amendment 10 line 163 (d)); the result of gpu.memory.status */ }
pub struct ObjectSizes { /* the sizes resolved at the opening, one field per setting of the memory; read by the realizations through ObjectOptions::sizes */ }
```

**Table des chemins de l'amendement 10** (lignes 5, 6 et 8 ; elle remplace, au §3.5, les noms des cases) :


Forme : un nom en `snake_case`, rang d'un octet dans la table unique ; une case donne ses maillons
dans l'ordre de préférence (« puis ») ; « M4 » marque un maillon « Metal 4 seulement » ; « — » : aucun
chemin natif (le repli, ou le blocage si la ligne n'en a pas). `off` est le rang 0.

| Capacité | Metal | Vulkan | Direct3D 12 | Console | WebGPU | Repli |
|----------|-------|--------|-------------|---------|--------|-------|
| `binding` | `argument_table` (M4), puis `argument_buffer` | `descriptor_heap`, puis `descriptor_buffer`, puis `descriptor_indexing` | `descriptor_heap` | `kit` | `bounded` | — (le dernier maillon est au plancher) |
| `queue_sync` | `shared_event` | `timeline_semaphore` | `fence` | `kit` | — | `folded_queue` |
| `cuts` | `queue_barrier` (M4), puis `fence_and_memory_barrier` | `synchronization2` | `enhanced_barrier` | `kit` | `implicit` | — |
| `async_compute` | `second_queue` | `compute_family` | `compute_queue` | `kit` | — | `main_queue` (pris sous `auto`, amendement 10 ligne 7) |
| `copy_queue` | `copy_queue` | `transfer_family` | `copy_queue` | `kit` | — | `main_queue` |
| `background_queue` | — | `global_priority` | `idle_priority` | `kit` | — | `slices` |
| `indirect_level1` | `icb_range_address` (M4), puis `icb_range_offset` | `draw_indirect_count`, puis `multi_draw_zeroed` | `execute_indirect` | `kit` | `draw_indirect` | `indirect_loop` |
| `indirect_level2` | `indirect_pipeline_commands` | `generated_commands` | `execute_indirect_state` | `kit` | — | — (le niveau 1 sert) |
| `indirect_level3` | — | `shader_enqueue` | `work_graphs` | — | — | — (`ModuleNotChosen` sans son module) |
| `mesh` | `mesh_shader` | `mesh_shader` | `mesh_shader` | `kit` | — | `compute_and_indirect` |
| `tile_memory` | `memoryless` | `lazily_allocated` | `render_pass` | `kit` | — | `separate_passes` |
| `alias` | `placement_heap` | `bound_at_offset` | `placed` | `kit` | — | `dedicated` |
| `sparse` | `placement_sparse` (M4), puis `sparse_texture` | `sparse_binding` | `reserved` | `kit` | — | `software_table` |
| `sampler_feedback` | — | — | `sampler_feedback` | `kit` | — | `software_feedback` |
| `file_to_gpu` | `io_queue` | — | `direct_storage` | `kit` | — | `engine_read_and_upload` |
| `rays` | `intersector` | `ray_query` | `dxr` | `kit` | — | `software_rays` |
| `cooperative_matrix` | `tensor` (M4), puis `simdgroup_matrix` | `cooperative_matrix` | `shader_model_matrix` | `kit` | — | `plain_compute` |
| `variable_rate` | `rasterization_rate_map` | `fragment_shading_rate` | `variable_rate_shading` | `kit` | — | `full_rate` |
| `timing` | `counter_heap` (M4), puis `stage_boundary_samples` | `timestamp_query` | `timestamp_query` | `kit` | `timestamp_query` | `command_buffer` |
| `fault_diagnosis` | `markers_and_encoder_status` | `device_fault` | `dred` | `kit` | `device_lost_report` | `markers_only` |
| `native_pipeline_cache` | `pipeline_archive` (M4), puis `binary_archive` | `pipeline_binary`, puis `pipeline_cache` | `pipeline_library` | `kit` | — | `compile_at_load` |
| `multi_gpu` | `shared_event` | `external_memory` | `shared_heap` | `kit` | — | `single_gpu` |
| `shared_surface` | `shared_surface` | `external_memory` | `shared_handle` | `kit` | — | `cpu_copy` |
| `multiview` | `vertex_amplification` | `multiview` | `view_instancing` | `kit` | — | `pass_per_view` |
| `atomic64` | `atomic64` | `shader_int64` | `atomic64` | `kit` | — | `two_writes` |
| `forward_progress` | `forward_progress` | — | — | `kit` | — | `lock_free` |
| `hdr_output` | `extended_range` | `swapchain_colorspace` | `dxgi_colorspace` | `kit` | `browser` | `sdr` |
| `xr_session` | `compositor_services` | `openxr_vulkan` | `openxr_d3d12` | `kit` | — | — |

Les noms neufs par rapport au code (`argument_buffer`, `fence_and_memory_barrier`, `icb_range_address`,
`icb_range_offset`, `multi_draw_zeroed`, `placement_sparse`, `tensor`, `shader_model_matrix`,
`stage_boundary_samples`, `pipeline_archive`, `pipeline_binary`, `kit`) suivent les cases du §3.5 ;
`indirect_command_buffer` et `wave_matrix` sortent.

**Faits `gpu.*` de l'amendement 10** (ligne 26), pour la table des faits connus du registre des réglages :


Fournisseur : `gpu` (le module) ; déclarés par `ModuleDeclarations::fact("gpu.*")`. `names_machine` :
non pour tous (ils décrivent la carte, ne nomment pas une machine). Absents quand le module est éteint,
quand sa préparation a échoué ou a été jetée, et sous `gpu.headless = none`. « Change en marche » : oui
pour tous, parce qu'une réouverture sur un autre adaptateur les change dans le même processus.

| Fait | Type | Valeur | Quand il change | `Means` |
|------|------|--------|-----------------|---------|
| `gpu.adapter_count` | entier | les adaptateurs que `choose` peut prendre : au plancher, et logiciels seulement si `gpu.adapter.allow_software` | à l'ouverture ; à chaque relecture des adaptateurs qui change le compte (`gpu.adapter.reread`, puis l'avis de `gpu-L8`) | `Neutral` |
| `gpu.unified_memory` | booléen | la mémoire de l'adaptateur ouvert est celle du processeur | à chaque ouverture | `Neutral` |
| `gpu.memory.device_bytes` | entier (octets) | la mémoire de l'adaptateur ouvert | à chaque ouverture | `Neutral` |
| `gpu.memory.budget_bytes` | entier (octets) | le budget résident que le système accorde | à l'ouverture (valeur de la liste) ; à chaque changement de budget lu, par le point de service du module (second temps de `gpu-L2`, amendement 10 ligne 191) | `MoreIsMore` |
| `gpu.tile_based` | booléen | l'adaptateur rend par tuiles | à chaque ouverture | `Neutral` |
| `gpu.render_pass_tier` | entier | le palier des passes de rendu ; **absent** hors de Direct3D 12 | à chaque ouverture | `Neutral` |
| `gpu.api` | texte : `metal4`, `metal3`, `vulkan13`, `vulkan14`, `d3d12`, `reference` | la génération **parlée** (amendement 10 ligne 6) | à chaque ouverture | `Neutral` |
| `gpu.family` | texte | la famille Apple (`apple7`…), le niveau Vulkan, le modèle de shader : la forme que prend `missing` (`gpu.family.apple7`) | à chaque ouverture | `Neutral` |
| `gpu.queue.async_native` | booléen | la ligne « calcul asynchrone » prend son chemin natif (après `gpu.queue.compute`) | à chaque ouverture | `Neutral` |
| `gpu.indirect_level` | entier, 0 à 3 | le plus haut niveau de pilotage par le GPU **en usage** (après `gpu.indirect.max_level`) | à chaque ouverture | `Neutral` |
| `gpu.mesh` | booléen | la ligne « mesh » prend son chemin natif (après `gpu.mesh.mode`) | à chaque ouverture | `Neutral` |
| `gpu.rays` | booléen | la ligne « rayons » prend son chemin natif (après `gpu.rays.mode`) | à chaque ouverture | `Neutral` |

Rappel du §13.6 : l'exemple de `reglages.md` §3.3 lit `gpu.memory_bytes` ; le nom publié est
`gpu.memory.budget_bytes`.

**Lignes de lot du §14 : ce que l'amendement 10 y change** (l'agent qui conduit accorde le tableau du §14 à la fusion de chaque lot ; d'ici là ceci fait foi) :


**`gpu-L1`**
- *Contenu* : remplacer « commandes `gpu.status`, `gpu.adapter.*`, `gpu.device.*`, `gpu.capability.*` » par
  « commandes `gpu.status`, `gpu.adapter.*`, `gpu.capability.*` (`gpu.device.*` à `gpu-L8`, amendement 10,
  amendement 10 ligne 25) » ; ajouter « ; amendement 10 : le profil de capacités dans `GpuAdapterInfo`, sans `api`, avec
  `links` (amendement 10 lignes 4, 6) ; `GpuCapabilities::select(&GpuAdapterInfo, &DeviceOptions)`, la chaîne de la
  ligne `binding`, la génération parlée et `GpuDevice::identity` (amendement 10 ligne 6) ; `DeviceBackend` réduit à `as_any`
  et à sa liste de supertraits (amendement 10 ligne 2) ; la forme texte de `gpu.adapter.choice` et son repli (amendement 10 lignes 9 et 10) ; le code
  `gpu.no_usable_adapter` (amendement 10 ligne 24) ; les faits `gpu.*` (amendement 10 ligne 26) ; le backend de référence par réglage (amendement 10 ligne 31) ;
  `DisplayKey` créé dans `t3dd_base` et employé pour les écrans (`core.md` amendement 25 point 25) ».
- *Fichiers possédés* : ajouter « la ligne `DisplayKey` de `t3dd_base` (son fichier nommé par l'auteur) ».
- *Critère de fin* : ajouter `adapter_choice_text_round_trips`, `a_choice_that_names_nothing_falls_back_to_auto_and_says_it`,
  `binding_link_follows_settings_and_profile`, `device_identity_carries_the_generation_spoken`,
  `no_usable_adapter_blocks_the_module_by_name`.

**`gpu-L2`**
- *Contenu* : ajouter « ; amendement 10 : le trait `ObjectBackend` (`create`, `retire`, `release`,
  `service`, `is_ready`, `completed`) et sa place dans les supertraits de `DeviceBackend` (amendement 10 ligne 2) ; le champ
  `DeviceOptions::objects` et la part `GpuDevice::objects`, au-dessus de `backend` (amendement 10 ligne 1) ; ses codes dans
  `model/error.rs` ; `ObjectBackend` réalisé pour `ReferenceDevice` (amendement 10 ligne 3) ; le travail du point de service
  en méthodes de `GpuDevice` (amendement 10 ligne 27) ; le budget vivant et la republication de `gpu.memory.budget_bytes`
  (amendement 10 ligne 4 ; la republication et l'appel par le point de service du module : second temps, amendement 10
  ligne 191) ». Retirer de ce *Contenu* « la méthode `DeviceBackend::is_ready` » au profit de « la méthode
  `is_ready` d'`ObjectBackend` ».
- *Fichiers possédés* : ajouter `src/backend/objects.rs`.
- *Critère de fin* : rien de plus ; `device_parts_are_dropped_before_the_backend` est le critère du premier lot dont une part de l'appareil parle à la réalisation en se détruisant (`gpu-L3` s'il en a une).

**`gpu-L3`**
- *Contenu* : ajouter « ; amendement 10 : le trait `SubmitBackend` (`encode`, `submit`, `resubmit_kept`,
  `wait_any`) et sa place dans les supertraits de `DeviceBackend` (amendement 10 ligne 2) ; le champ `DeviceOptions::submission`
  (les réglages de ses fichiers que la réalisation lit à l'ouverture : `gpu.readback.max_rings`,
  `gpu.pools.max_per_queue`, `gpu.device.metal_close_step_us`, et ceux du veilleur) et la part
  `GpuDevice::submission` (amendement 10 ligne 1) ; `SubmitBackend` réalisé pour `ReferenceDevice` dans
  `src/reference/execute.rs` (amendement 10 ligne 3) ; l'avance de l'époque au point de service en méthode de `GpuDevice` (amendement 10 ligne 27) ».
- *Fichiers possédés* : ajouter `src/backend/submit.rs`.

**`gpu-L4`** (suit de amendement 10 ligne 2) — *Contenu* : ajouter « ; amendement 10 : `DeviceSurfaceBackend` et
`SurfaceBackend` dans `src/backend/surface.rs`, sa place dans les supertraits ». *Fichiers* : ajouter
`src/backend/surface.rs`.

**`gpu-L8`** (suit de amendement 10 lignes 2, 24 et 25) — *Contenu* : ajouter « ; amendement 10 : `gpu.device.open`,
`gpu.device.close` (amendement 10 ligne 25) ; `DeviceBackend::read_fault` (corps par défaut) ; `GpuBackend::watch_adapters`
(corps par défaut qui refuse) et l'allumage de lui-même quand un adaptateur apparaît (amendement 10 ligne 24) ».
*Fichiers* : ajouter `src/backend/fault.rs` (`FaultInfo`), `src/commands/device.rs`. *Dépend de* : rien de plus (la préparation bloquée et sa relance sont données par `core.md` amendement 25 point 110).

En plus, après la conformité courte du premier temps de `gpu-L1` et les arrêts de l'auteur de `metal-pont-L1` :

- `gpu-L1` *Contenu* : ajouter amendement 10 lignes 5 à 8, 11, 15, 17 à 23, 32, et « la crate `t3dd_gpu_module` (amendement 10 lignes 28 à 30) ». *Fichiers* :
  ajouter `crates/t3dd_gpu_module/**`, sa ligne de `tools/crates.tsv`, la crate au `Cargo.toml` racine,
  la carte régénérée, et les lignes `gpu.*` de `crates/t3dd_settings/src/fact.rs` (`core.md` point 96).
  *Critère* : ajouter `async_compute_is_never_presumed`,
  `console_column_takes_its_kit`.
- `gpu-L3` *Contenu* : ajouter « la fermeture de l'appareil sur le fil de veille et la ligne
  `stop_wait("gpu.device.close_wait_ms")` (amendement 10 ligne 32) ; les limites WebGPU du profil simulé (amendement 10 ligne 21) ».
- `gpu-L8` *Contenu* : ajouter « le forçage de `fault_diagnosis` par `gpu.diag.*` (amendement 10 ligne 20) ; le fil qui
  guette les adaptateurs et rappelle la préparation bloquée (amendement 10 ligne 24) » ; `gpu.device.*` selon amendement 10 ligne 25 corrigée.
- `metal-L1`, `vulkan-L1`, `d3d12-L1` *Contenu* : ajouter « `pub const REALIZATION` et ses deux lignes
  dans `t3dd_gpu_module` (amendement 10 ligne 30) » ; *Fichiers* : ajouter « dans `crates/t3dd_gpu_module`, la dépendance
  sous `cfg(target_os)` et l'entrée de la liste (règle de partage) ».
- `metal-pont-L1` *Critère* : ajouter `unknown_queue_is_refused_by_name_and_not_counted` ; l'essai de
  la fermeture par pas selon amendement 10 ligne 34.

