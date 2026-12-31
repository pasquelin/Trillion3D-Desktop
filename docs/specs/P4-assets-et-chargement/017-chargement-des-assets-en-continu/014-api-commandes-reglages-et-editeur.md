# chargement — 4. API publique ; 9. Surface de commande ; Réglages ; Dans l'éditeur
Index : [chargement](007-chargement-sommaire-et-validation.md)

## 4. API publique

Esquisses. Aucune généricité dans les API entre crates (D14) : des identifiants, des poignées, des traits
objets. Les erreurs portent un `ErrorCode` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), sans allocation sur le chemin chaud.

### 4.1 `t3dd_io`

```rust
// t3dd_io
pub struct ReadService { /* owned by the module `io` */ }
pub struct IoTicket(RawHandle);
pub struct IoSourceId(u32);
pub struct CancelToken { /* shared atomic word */ }
// ContentHash (BLAKE3, 32 bytes) comes from t3dd_collections (001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md §3.4); BoundedQueue<T> too.
pub enum ReadClass { Blocking, Visible, Soon, Prefetch, Background }
pub enum BlockCodec { None, Lz4, Zstd { dict: Option<u16> }, Gdeflate, ReservedNeural }
pub enum Conditioning { None, BcnV1, AstcV1, Gacl }          // DEC-331, DEC-338: the one type; 018 reuses it in t3dd_asset (lower layer here)
pub enum SourceKind { LocalFile, Download, ColdStore }
pub mod paths;                                                // public: ReadPath and ReadPathKind
pub mod net { pub struct HttpsClient { /* hyper client + rustls connector, shared */ } pub fn https_client(settings: &NetSettings) -> HttpsClient; }   // D-2 of 023, option io-https
pub struct SubmitFull { pub capacity: u32 }                  // the bounded queue was full: the caller keeps its request
pub struct IoStatus { /* path, BypassIO, calibration, in-flight reads, wait percentiles per class, rates, promotions, failures */ }
pub enum ReadPathKind { ThreadPool, MetalQueue, Uring, WindowsRing, DirectStorage, ConsoleKit, BrowserFetch }
pub enum DecodePlacement { Cpu, Gpu }
pub struct Requester { pub module: NameKey, pub name: NameKey }   // who asked (Q-9)

pub enum Destination {
    Owned(BufferLease),                 // a lease from the service's pool, returned with the result
    Upload { bytes: u32 },              // written in the upload ring by 010-carte-graphique/001-gpu-sommaire-et-validation.md's `upload_write` callback
                                        // (§3.8, line 110): no slice leaves the ring; the outcome gives the range
    HeapRange(Placement, u64),          // 010-carte-graphique/001-gpu-sommaire-et-validation.md `Placement` (heap, offset) in a streaming heap, and the length
    TextureRegion(TextureRegion),       // 010-carte-graphique/001-gpu-sommaire-et-validation.md `TextureRegion` (texture, mip, layer, corner)
}

pub struct ExtentRead {
    pub source: IoSourceId, pub file: u16, pub offset: u64, pub disk_len: u32, pub decoded_len: u32,   // file: rank in the table's file list (F-3)
    pub codec: BlockCodec, pub conditioning: Conditioning,
    pub digest: Option<ContentHash>, pub seal: Option<SealRef>,
    pub dest: Destination, pub class: ReadClass, pub deadline: Nanos,
    pub requester: Requester, pub cancel: CancelToken,
}

pub enum ExtentOutcome {
    Done { dest: Destination, upload_range: Option<BufferRange> },   // BufferRange: 010-carte-graphique/001-gpu-sommaire-et-validation.md, for Destination::Upload
    Failed { code: ErrorCode, dest: Destination },
    Cancelled { dest: Destination },
}

pub struct BufferLease { /* index of a buffer of the ReadBufferPool, its generation, its length; no pointer */ }
impl BufferLease { pub fn bytes(&self, service: &ReadService) -> &[u8]; }      // read after Done; given back by drop_lease
pub struct SealRef { pub key_id: u16, pub algorithm: SealAlgorithm, pub nonce: [u8; 12], pub tag: [u8; 16] }  // F-8
pub enum SealAlgorithm { Aes256Gcm, ChaCha20Poly1305 }
pub struct MountSpec { pub location: MountLocation, pub kind: SourceKind, pub priority: i16, pub expected_signer: Option<[u8; 32]> } // Ed25519 public key
pub enum MountLocation { Path(PathBuf), PathAt { path: PathBuf, base_offset: u64 }, Url { hosts: Vec<String> } }   // PathAt: D-14 of 023           // built outside a frame
pub struct RawReadId(u32);
pub struct RawRead { pub id: RawReadId, pub file: PathFile, pub offset: u64, pub len: u32, pub into: RawTarget }  // aligned on F_ALIGN
pub enum RawTarget { Pool(BufferLease), Gpu(Destination) }                    // Gpu only when can_write_gpu
pub struct RawReadDone { pub id: RawReadId, pub result: Result<u32, ErrorCode> } // bytes read
pub struct PathFile(u32);                                                     // a file opened by a path
pub struct PlatformFile { /* the system handle, owned by the service */ }

impl ReadService {
    pub fn submit(&self, request: ExtentRead) -> Result<IoTicket, SubmitFull>;           // any thread, O(1), no allocation
    pub fn submit_batch(&self, requests: &mut dyn Iterator<Item = ExtentRead>, out: &mut [IoTicket]) -> usize;
    pub fn set_priority(&self, ticket: IoTicket, class: ReadClass, deadline: Nanos);   // up or down (EX-16)
    pub fn cancel(&self, ticket: IoTicket);
    pub fn poll(&self, ticket: IoTicket) -> Option<ExtentOutcome>;                     // taken once
    pub fn drain_finished(&self, sink: &mut dyn FnMut(IoTicket, ExtentOutcome));         // the service point of a module
    pub fn mount(&self, spec: &MountSpec) -> Result<IoSourceId, EngineError>;               // never in a frame
    pub fn unmount(&self, source: IoSourceId);
    pub fn status(&self) -> IoStatus;
    pub fn calibration(&self) -> &IoCalibration;
}

pub trait ReadPath: Send {                        // implemented by each native path and by the console repositories
    fn kind(&self) -> ReadPathKind;
    fn open(&mut self, file: &PlatformFile) -> Result<PathFile, EngineError>;
    fn capacity(&self) -> u32;
    fn submit(&mut self, batch: &[RawRead]) -> u32;   // how many were taken
    fn reap(&mut self, out: &mut dyn FnMut(RawReadDone));
    fn cancel(&mut self, read: RawReadId) -> bool;
    fn can_write_gpu(&self, dest: &Destination) -> bool;
}
```

### 4.2 `t3dd_streaming`

```rust
// t3dd_streaming
pub struct AssetLoader { /* owned by the module `streaming` */ }
pub struct AssetLoadTicket(RawHandle);
pub enum LoadTarget { Asset(AssetId), Package(AssetPackageId) }   // AssetPackageId: the package identity that 018 declares in t3dd_asset;
                                                              // not t3dd_shader's PackageId (packages of shaders)
pub enum LoadState { Queued, Reading, Preparing, Installing, Published, Failed(ErrorCode), Cancelled }

impl AssetLoader {
    pub fn load(&self, target: LoadTarget, class: ReadClass, requester: Requester) -> Result<AssetLoadTicket, SubmitFull>;
    pub fn load_blocking(&self, target: LoadTarget, requester: Requester, max_wait: NanoDuration)
        -> Result<AssetHandle, EngineError>;                 // logged as the error `stream.blocking_load` (DEC-327)
    pub fn state(&self, ticket: AssetLoadTicket) -> LoadState;     // lock-free read of the published copy
    pub fn handle(&self, ticket: AssetLoadTicket) -> Option<AssetHandle>;
    pub fn set_priority(&self, ticket: AssetLoadTicket, class: ReadClass);
    pub fn cancel(&self, ticket: AssetLoadTicket);
    pub fn hold(&self, handle: AssetHandle);                  // detentor count +1
    pub fn release(&self, handle: AssetHandle);               // detentor count -1
    pub fn replace(&self, handle: AssetHandle, requester: Requester) -> Result<AssetLoadTicket, SubmitFull>; // primitive of hot reload; orchestrated by t3dd_cook
}

pub struct ResidentView<'a> { /* published copy, read without lock */ }
impl ResidentView<'_> {
    pub fn version(&self, handle: AssetHandle) -> Option<u32>;
    pub fn level(&self, handle: AssetHandle) -> Option<ResidentLevel>;
}

pub struct PrepareInput<'a> { pub asset: AssetId, pub inline: &'a [BufferLease], pub service: &'a ReadService, pub format_version: u16 }
pub enum PrepareStep { Continue, Done(PreparedAsset), Failed(ErrorCode) }   // one step per call, resumable cursor kept by the kind
pub struct PreparedAsset { /* owned, 'static + Send: CPU objects, GPU descriptions, reserved heap ranges */ }
pub struct InstallContext<'a> { /* gpu device (create placed, copy, bind), resident table entry, deadline of the node, event writer */ _p: PhantomData<&'a ()> }
impl InstallContext<'_> { pub fn time_left(&self) -> NanoDuration; }
pub enum InstallOutcome { Installed { copies_done_at: TimelinePoint }, Again, Failed(ErrorCode) }   // TimelinePoint: t3dd_gpu, queue/timeline.rs  // Again: budget spent, retry next point

pub trait RuntimeKind: Send + Sync {                          // the runtime half of the per-type contract (DEC-328)
    fn kind(&self) -> NameKey;
    fn prepare(&self, input: PrepareInput<'_>, cx: &mut TaskContext) -> PrepareStep;   // in steps; never blocks
    fn install(&self, prepared: PreparedAsset, cx: &mut InstallContext) -> InstallOutcome;   // service batch, budgeted
    fn release(&self, resident: &mut ResidentEntry, cx: &mut InstallContext);
    fn swap(&self, old: &mut ResidentEntry, new: PreparedAsset, cx: &mut InstallContext) -> Option<KindSwapOutcome>; // None: no hot reload
}

pub trait ResidencyClient: Send {
    fn name(&self) -> NameKey;
    fn touched_units(&mut self, epochs: &EpochSet, views: &ViewSet, visible: VisibleSetVersion, out: &mut dyn FnMut(UnitId));
    fn evaluate(&mut self, unit: UnitId, views: &ViewSet, out: &mut dyn FnMut(LevelWish));   // wanted level, priority, cost per level
    fn apply(&mut self, unit: UnitId, arrived: ArrivedLevel, cx: &mut InstallContext);
    fn drop_level(&mut self, unit: UnitId, to: UnitLevel, cx: &mut InstallContext);
    fn gpu_requests(&mut self, _out: &mut dyn FnMut(UnitId, UnitLevel)) {}                // texture virtuelle (P10)
    fn cold_eligible(&self, _unit: UnitId) -> Option<ColdHint> { None }
}

pub struct ClientId(pub u16);                                  // rank of a registered ResidencyClient
pub struct ResidentLevel { pub level: UnitLevel, pub wanted: UnitLevel }   // per streamed payload of an asset
pub struct ResidencyStatus { /* budgets per memory kind (target, used, pressure), time steps, late units, thrash, bias, texture path */ }
pub struct UnitId { pub client: ClientId, pub index: u32, pub generation: u32 }   // generational, per client
pub struct UnitLevel(pub u8);                                                     // 0 = finest
pub struct LevelWish { pub unit: UnitId, pub wanted: UnitLevel, pub level: UnitLevel, pub priority: f32,
                       pub class: ReadClass, pub deadline: Nanos, pub bytes: [u64; 2] /* cpu, gpu */, pub extents: ExtentSpan }
pub struct ViewSet { pub views: RetainedVec<ViewInput> }   // 001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md RetainedVec, reserved at start for stream.views.max views
pub struct ViewInput { pub origin: WorldPosition, pub forward: Vec3, pub fov_y: f32, pub pixels: [u32; 2], pub velocity: Vec3, pub weight: f32 }
pub struct VisibleSetVersion(pub u64);
pub struct ColdHint { pub recompute_ns: u64, pub bytes: u32 }                    // measured at first production
pub struct ResidentEntry {                                                        // one row of the resident table
    pub handle: AssetHandle, pub kind: NameKey, pub version: u32, pub holders: u32,
    pub state: ResidentState, pub bytes: [u64; 2] /* cpu, gpu */, pub last_use: Nanos,
    pub payload: ResidentPayload,                                                 // the kind's own data, a handle into its pool
}
pub enum ResidentState { Published, Unheld, Leaving { after: TimelinePoint } }
pub struct ResidentPayload { pub pool: u16, pub slot: RawHandle }                // owned by the kind's module, no pointer
pub enum KindSwapOutcome { Swapped { old_free_after: TimelinePoint }, Again, Refused(ErrorCode) }
pub struct EpochSet { pub views: u64, pub visible: u64, pub units: u64, pub budget: u64, pub settings: u64 }   // counters; a change = a new value
pub enum EpochKind { Views, Visible, Units, Budget, Settings }
pub struct ArrivedLevel { pub unit: UnitId, pub level: UnitLevel, pub dest: Destination, pub upload_range: Option<BufferRange> }
pub struct ExtentSpan { pub source: IoSourceId, pub first: u32, pub count: u16 }   // extents `first..first+count` of the container table
pub enum ForceUntil { Released, For(NanoDuration) }

impl ResidencyManager {
    pub fn register_client(&mut self, client: Box<dyn ResidencyClient>) -> ClientId;      // module install, not in a frame
    pub fn force_resident(&mut self, units: &[UnitId], until: ForceUntil);
    pub fn mark_epoch(&self, epoch: EpochKind);
    pub fn publish_views(&self, views: &ViewSet, visible: VisibleSetVersion);   // called by the renderer, once per image, no allocation
    pub fn status(&self) -> ResidencyStatus;
}
```

## 9. Surface de commande

Domaines `io` et `stream`, grammaire et classes de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (§9.3, §3.4), enveloppe
`t3dd.result.v1`. Toute commande `control` est appliquée au point de service (PIL-10). Les noms sont à nous.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `io.status` | — | chemin, état BypassIO, calibration, lectures en vol, attente par classe (50e, 99e, 99,9e centiles), débits, promotions, échecs, octets avec cache, bourrage | `observe`, `immediate` | non | — |
| `io.paths.get` | — | chemins disponibles, bloqués (avec la raison), choisi, forcé | `observe` | non | — |
| `io.path.force` | `path` ou `auto`, `dry_run?` | chemin pris | `control` ; au point de service | non | `io.path_changed` |
| `io.calibrate` | `parts?` (`disk`, `decode`, `gpu_decode`) | mesures neuves | `control` ; tâche de fond, réponse gardée | non | `io.calibrated` |
| `io.calibration.get` | — | mesures, empreinte de la machine, date | `observe` | non | — |
| `io.source.list` | — | sources montées : sorte, chemin ou adresse, signature, chiffrement, octets lus | `observe` | non | — |
| `io.mount` | `path` ou `url`, `priority?` (rang de recherche parmi les sources montées : la plus haute répond d'abord à un même paquet ; défaut 0), `dry_run?` | `IoSourceId`, table vérifiée | `control` ; hors image | non | `io.source_mounted` |
| `io.unmount` | `source`, `dry_run?` | demandes annulées | `control` | oui (demandes en cours annulées ; réversible par `io.mount`) | `io.source_unmounted` |
| `io.queue.list` | `class?`, `source?`, `limit?` | demandes en attente : classe, échéance, attente, demandeur, étendue | `observe` | non | — |
| `io.request.get` | `ticket` | état, chemin, durées | `observe` | non | — |
| `io.request.set_priority` | `ticket`, `class`, `deadline_ms?` | ancienne et nouvelle clé | `control` | non | — |
| `io.request.cancel` | `ticket` | annulée ou déjà finie | `control` | non | — |
| `io.key.add` | `key_id`, `key` (jamais journalisée ni relevée) | conteneurs repris | `control` (demande D-4 de 023) | non | `io.source_mounted` |
| `io.download.status` | — | hôtes et scores, débit, délai, trou admis, cache (taille, quota), plans | `observe` | non | — |
| `io.download.plan.set` | `packages[]`, `class?` | plan | `control` | non | `io.download.progress` |
| `io.download.plan.pause` / `.resume` | `plan` | état | `control` | non | — |
| `io.download.cache.clear` | `containers?`, `dry_run?` | octets rendus | `destroy` ; confirmation | oui (relu au réseau ensuite) | `io.download.cache_cleared` |
| `stream.status` | — | état du module, chargement en cours ou non, tickets par état, budgets par genre (cible, occupé, pression), unités en retard, emballement, biais de dégradation, chemin de texture, étage froid | `observe` | non | — |
| `stream.load` | `asset` ou `package`, `class?` (`visible`), `dry_run?` (dit la clôture et les octets à lire) | `AssetLoadTicket` | `control` | non | `stream.loaded`, `stream.load_failed` |
| `stream.load_blocking` | `asset` ou `package`, `max_wait_ms` | poignée ou délai | `control` ; journalisé comme erreur (DEC-327) | non | `stream.blocking_load`, `stream.loaded` |
| `stream.unload` | `handle` ou `asset` | compte de détenteurs restant | `control` ; rend le détenteur de la commande | non | `stream.unloaded` (au départ) |
| `stream.request.list` | `state?`, `requester?`, `limit?` | tickets : état, classe, demandeur, durée par étape, lectures | `observe` | non | — |
| `stream.request.get` | `ticket` | idem pour un ticket, avec la clôture | `observe` | non | — |
| `stream.request.set_priority` | `ticket`, `class` | ancienne et nouvelle | `control` | non | — |
| `stream.request.cancel` | `ticket` | annulé ou déjà publié | `control` | non | `stream.load_cancelled` |
| `stream.replace` | `asset`, `dry_run?` (dit si l'empreinte a changé) | ticket | `control` ; la primitive de permutation ; l'orchestration du rechargement (déclencheurs, choix des paquets) est une commande de `t3dd_cook` (018) | non | `stream.reloaded` |
| `stream.resident.list` | `kind?`, `client?`, `limit?` | assets résidents : version, niveau, mémoire par genre, détenteurs | `observe` | non | — |
| `stream.unit.explain` | `asset` | pour chaque unité : niveau voulu, résident, priorité, raison (vue, visibilité, prédiction, trace, biais), budget | `observe` | non | — |
| `stream.budget.get` | — | budgets par genre : système, non diffusé, marge, cible, occupé, pression, paliers de temps | `observe` | non | — |
| `stream.force_resident` | `assets[]`, `level?` (`max`), `until?` (`release` ou `ms`) | unités forcées | `control` | non | — |
| `stream.pause` / `stream.resume` | — | état | `control` ; plus aucune demande de niveau (le chargement de paquets continue) | non | `stream.paused`, `stream.resumed` |
| `stream.loading.begin` / `.end` | — | état « chargement » | `control` ; budgets de chargement, carte permise | non | `stream.loading_changed` |
| `stream.view.settled` | `view` | vrai si toutes les unités voulues par la vue sont résidentes à leur niveau voulu, sinon le nombre manquant (demande de 367, hors temps réel) | `observe` | non | — |
| `stream.paths.get` | — | chemins de texture disponibles (éparse, recréation placée), bloqués avec leur raison, choisi, forcé | `observe` | non | — |
| `stream.path.force` | `texture_path` (`auto`, `sparse`, `placed`) | chemin pris | `control` | non | — |
| `stream.trace.record.start` / `.stop` | `name` | trace écrite (source d'asset) | `control` ; sortie de développement | non | `stream.trace_written` |
| `stream.trace.mark` | `label` | instant | `control` | non | — |
| `stream.trace.play` | `trace`, `mark`, `lead_ms?` | demandes déposées | `control` | non | — |
| `stream.cold.status` | — | quota, occupé, écritures du jour, taux de réussite | `observe` | non | — |
| `stream.cold.clear` | `dry_run?` | octets rendus | `destroy` | oui (les données se refont) | `stream.cold_cleared` |
| `stream.stress` (lot `stream-residence`, `ST/src/commands/residency.rs`) | `latency_ms?`, `drop_ratio?`, `random_levels?` | réglage d'essai posé | `control` ; refusé dans une sortie « production » | non | — |

**Événements** (sans abonné, aucun coût) : `io.calibrated`, `io.path_changed`, `io.source_mounted`,
`io.source_unmounted`, `io.integrity_failed`, `io.download.progress`, `io.download.installed`,
`stream.loaded`, `stream.load_failed`, `stream.load_cancelled`, `stream.unloaded`, `stream.reloaded`,
`stream.blocking_load`, `stream.request_stalled`, `stream.thrashing`, `stream.budget_changed`,
`stream.budget_throttled`, `stream.paused`, `stream.resumed`, `stream.cold_cleared`,
`io.download.cache_cleared`, `stream.trace_written`, `stream.late_units` (au plus `stream.late_units.report_hz` par seconde),
`stream.install_overran`, `stream.loading_changed`.

Rien n'est accessible par l'interface graphique seule (PIL-3).

### Réglages

Forme de `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.3. Origine du défaut : `reasoning:`, `to_measure:` (à trancher par la mesure,
banc nommé), `derived(...)`, `fact:`. Portée : moteur, projet, plateforme, utilisateur. Prise d'effet :
`next_boundary` (point de service suivant) sauf mention.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `io.read.threads` | entier ou `auto` | `auto` : profondeur utile mesurée (`io.calibration.depth_target_fraction` du meilleur débit), départ `io.calibration.start_depth` ; `to_measure: bench/io-lecture` | 1 à `io.read.threads_max` | fils | plateforme, utilisateur | `reload(threads)` | — |
| `io.read.threads_max` | entier | 32 ; `reasoning:` au-delà, aucun SSD publié ne gagne (saturation à 4-8) | 1 à 256 | fils | plateforme | `reload(threads)` | — |
| `io.read.max_in_flight` | entier ou `auto` | `auto` = le plus grand de 4 × `io.read.threads` et de la capacité du chemin natif, au plus `io.read.max_in_flight_cap` | 1 à 1 024 | lectures | plateforme | `next_boundary` | — |
| `io.read.max_in_flight_cap` | entier | 64 ; `reasoning:` : un SSD rapide sature à 4-8 lectures en vol ; 64 laisse la marge des chemins natifs | 1 à 1 024 | lectures | plateforme | `next_boundary` | — |
| `io.read.buffers` | entier ou `auto` | `auto` = `io.read.pool_bytes` ÷ `io.read.buffer_bytes` | 2 à 65 536 | tampons | plateforme | `reload(pool)` | — |
| `io.read.max_raw_bytes` | octets | 1 Mio ; `to_measure: bench/io-lecture` | 16 Kio à 16 Mio | octets | plateforme | `reload(pool)` | — |
| `io.read.buffer_bytes` | octets | = `io.read.max_raw_bytes` | idem | octets | plateforme | `reload(pool)` | — |
| `io.read.pool_bytes` | octets ou `auto` | `auto` = 2 × `max_in_flight` × `buffer_bytes`, au plus `io.read.pool_memory_fraction` de la mémoire permise | 1 Mio à 1 Gio | octets | plateforme | `reload(pool)` | — |
| `io.read.merge_gap_bytes` | octets ou `auto` | `auto` = débit × latence mesurés, au moins 16 Kio | 0 à 16 Mio | octets | plateforme | `next_boundary` | — |
| `io.read.retry_count` | entier | 3 ; `reasoning:` une erreur passagère se lève en un ou deux essais | 0 à 20 | essais | moteur | `next_boundary` | — |
| `io.read.no_system_cache` | booléen | vrai ; `reasoning:` débit de lecture meilleur sans ce cache (partie 007) | — | — | plateforme | à l'ouverture suivante | — |
| `io.queue.order` | choix | `auto` (latence mesurée) ; DEC-327 : valeur fixée par `bench/io-file-attente` | `auto`, `priority_only`, `by_offset` | — | plateforme | `next_boundary` | — |
| `io.queue.seek_threshold_us` | entier | 1 000 ; `reasoning:` §3.9 | 50 à 100 000 | µs | moteur | `next_boundary` | — |
| `io.queue.offset_window_ms` | entier | 20 | 0 à 1 000 | ms | moteur | `next_boundary` | — |
| `io.queue.max_wait_ms.blocking` … `.background` | entiers | —, 50, 250, 2 000, 10 000 ; `to_measure: bench/io-file-attente` ; 0 coupe | 0 à 600 000 | ms | moteur, projet | `next_boundary` | — |
| `io.queue.capacity` | entier ou `auto` | `auto` = 64 × `max_in_flight`, au moins 1 024 | 64 à 10⁶ | demandes | projet | `reload(queue)` | — |
| `io.submit.ring_capacity` | entier | 4 096 | 64 à 10⁵ | demandes | projet | `reload(queue)` | — |
| `io.thread.dispatch_class`, `.read_class`, `.net_class` | classe | `Prompt`, `Standard`, `Economy` ; §3.12 | classes de `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` | — | plateforme | `reload(threads)` | — |
| `io.decode.gpu_when` | choix | `loading_only` (DEC-329) | `loading_only`, `always`, `never` | — | projet, utilisateur | `next_boundary` | — |
| `io.decode.max_inflight_bytes` | octets ou `auto` | `auto` = 2 × `io.read.pool_bytes` | 1 Mio à 4 Gio | octets | plateforme | `next_boundary` | — |
| `io.decode.gpu_staging_bytes` | octets | 64 Mio ; `reasoning:` §3.13 | 8 Mio à 1 Gio | octets | plateforme | `reload(gpu_staging)` | — |
| `io.decode.zstd_decoder` | choix | `auto` (banc, DEC-329, DEC-331 ; la version C livrée si elle gagne, aucune préversion, DEC-336) ; avant banc : `ruzstd` | décodeurs admis | — | moteur | `build` | — |
| `io.decode.conditioning_on` | choix | `auto` : inversion sur le processeur en jeu, sur la carte en chargement si la calibration le permet | `auto`, `cpu`, `gpu` | — | plateforme | `next_boundary` | — |
| `io.calibration.depth_target_fraction` | réel | 0,95 ; `reasoning:` au-delà, un fil de plus gagne moins qu'il ne coûte en mémoire de tampons ; `to_measure: bench/io-lecture` | 0,5 à 1 | — | plateforme | à la calibration suivante | — |
| `io.mount.max_parallel` | entier | 4 | 1 à 64 | montages | moteur | `next_boundary` | — |
| `io.dev_table.max_open_files` | entier | 256 ; `reasoning:` bien sous la limite de descripteurs des systèmes de bureau | 8 à 65 536 | fichiers | moteur | `next_boundary` | — |
| `io.calibration.start_depth` | entier | 4 ; `reasoning:` : un SSD rapide sature dès 4 lectures en vol | 1 à 64 | lectures | plateforme | au démarrage suivant | — |
| `io.calibration.start_order` | choix | `priority_only` ; `reasoning:` sur SSD la place compte peu dès 4 lectures en vol | `priority_only`, `by_offset` | — | plateforme | au démarrage suivant | — |
| `io.calibration.min_samples` | entier | 256 | 16 à 100 000 | lectures | moteur | à la calibration suivante | — |
| `io.calibration.latency_probes`, `.latency_probe_bytes` | entier ; octets | 64 ; 16 Kio (`F_ALIGN`) | 8 à 4 096 ; 4 Kio à 1 Mio | lectures ; octets | moteur | à la calibration suivante | — |
| `io.read.pool_memory_fraction` | réel | 0,01 ; `reasoning:` la réserve ne doit pas peser sur une petite machine | 0,001 à 0,25 | mémoire permise | plateforme | `reload(pool)` | — |
| `io.calibration.budget_ms` | entier | 200 | 0 à 10 000 | ms | moteur | au démarrage suivant | — |
| `io.verify.policy` | choix | `untrusted` ; §3.14 | `untrusted`, `all`, `none` | — | projet | `next_boundary` | — |
| `io.trust.project_key` | clé publique | celle du projet (018) | — | — | projet | `reload(sources)` | — |
| `io.dstorage.staging_bytes` | octets | 32 Mio | 8 Mio à 512 Mio | octets | plateforme | `reload(path)` | — |
| `io.net.transport` | choix | `https` (DEC-336) | `http_signed`, `https` | — | projet | `reload(net)` | — |
| `io.net.hosts` | liste d'adresses | vide (le jeu les donne) | — | — | projet | `reload(net)` | — |
| `io.net.merge_gap_bytes`, `.max_range_bytes` | octets ou `auto` | `auto` : produit débit × délai ; × 4 | 64 Kio à 64 Mio | octets | projet | `next_boundary` | — |
| `io.net.max_range_cap_bytes` | octets | 16 Mio | 64 Kio à 256 Mio | octets | projet | `next_boundary` | — |
| `io.net.connections_per_host` | entier | 2 | 1 à 16 | connexions | projet | `reload(net)` | — |
| `io.net.max_streams` | entier ou `auto` | `auto` (sonde entre `io.net.max_streams_floor` et `io.net.max_streams_ceiling`) | 1 à 256 | flux | projet | `next_boundary` | — |
| `io.net.request_timeout_ms` | entier ou `auto` | `auto`, au moins 2 000 | 500 à 120 000 | ms | projet | `next_boundary` | — |
| `io.net.max_retries`, `.retry_base_ms`, `.retry_max_ms` | entiers | 5, 100, 5 000 | 0 à 50 ; 10 à 10 000 ; 100 à 600 000 | — ; ms | projet | `next_boundary` | — |
| `io.net.max_streams_floor`, `.max_streams_ceiling` | entiers | 4 ; 64 ; `reasoning:` 4 flux couvrent un lien lent, 64 un lien proche à grand débit, à mesurer par `bench/telechargement` | 1 à 256 ; 1 à 256 | flux | projet | `next_boundary` | — |
| `stream.views.max` | entier | 8 | 1 à 64 | vues | projet | `reload(views)` | — |
| `io.net.max_in_flight` | entier ou `auto` | `auto` = somme des flux de toutes les connexions | 1 à 4 096 | requêtes | projet | `next_boundary` | — |
| `io.net.estimate_window` | entier | 32 ; `reasoning:` assez de requêtes pour lisser une rafale, assez peu pour suivre un lien qui change | 4 à 1 024 | requêtes | projet | `next_boundary` | — |
| `io.net.cancel_close_bytes` | octets | 1 Mio | 0 à 64 Mio | octets | projet | `next_boundary` | — |
| `io.net.stream_probe_gain` | réel | 0,05 | 0 à 1 | gain relatif | projet | `next_boundary` | — |
| `io.net.integrity_retries` | entier | 2 | 0 à 10 | essais | projet | `next_boundary` | — |
| `io.net.host_min_health`, `.host_cooldown_ms` | réel ; entier | 0,5 ; 10 000 | 0 à 1 ; 0 à 600 000 | — ; ms | projet | `next_boundary` | — |
| `io.download.cache_quota_bytes` | octets ou `auto` | `auto` : §3.40 | 0 à la place libre | octets | projet, utilisateur | `next_boundary` | — |
| `io.download.cache_free_fraction` | réel | 0,5 | 0 à 0,95 | place libre | utilisateur | `next_boundary` | — |
| `io.download.journal_compact_bytes` | octets | 16 Mio | 1 Mio à 1 Gio | octets | moteur | `next_boundary` | — |
| `io.download.install_mb_per_s`, `.install_share_in_play` | `auto` ; réel | `auto` ; 0,5 | 0 à 10 000 ; 0 à 1 | Mo/s ; — | projet, utilisateur | `next_boundary` | — |
| `io.download.progress_hz` | réel | 2 | 0 à 60 | Hz | projet | `next_boundary` | — |
| `stream.enabled` | booléen | vrai | — | — | projet, utilisateur | `next_boundary` | — |
| `stream.install.budget_fraction`, `.loading_fraction` | fraction | 1/32 ; 1/2 ; `to_measure: bench/stream-coupure` | 1/1 024 à 1 | période | projet | `next_boundary` | — |
| `stream.residency.budget_fraction` | fraction | 1/64 | 1/4 096 à 1/2 | période | projet | `next_boundary` | — |
| `stream.gpu.budget_fraction`, `.loading_fraction` | fraction | 1/32 ; 1/2 | 1/1 024 à 1 | période | projet | `next_boundary` | par niveau de rendu possible |
| `stream.budget.overrun_frames`, `.recover_frames`, `.min_fraction` | entiers ; fraction | 3 ; 120 ; 1/256 | 1 à 1 000 ; 1 à 10⁵ ; 1/65 536 à 1 | images ; période | moteur | `next_boundary` | — |
| `stream.budget.throttle_divisor` | réel | 2 | 1,1 à 16 | — | moteur | `next_boundary` | — |
| `stream.requests.capacity` | entier ou `auto` | `auto` = 4 × `io.queue.capacity` ÷ 64, au moins 4 096 | 256 à 10⁶ | tickets | projet | `reload(loader)` | — |
| `stream.budget.gpu_reserve_fraction`, `.cpu_reserve_fraction` | fraction | 0,08 ; 0,15 ; `to_measure: bench/stream-pression` | 0 à 0,9 | budget | plateforme | `next_boundary` | — |
| `stream.budget.grow_hold_ms`, `.grow_margin_fraction` | entier ; fraction | 2 000 ; 0,05 | 0 à 60 000 ; 0 à 0,5 | ms ; budget | moteur | `next_boundary` | — |
| `stream.pressure.warning_scale`, `.critical_scale` | réels | 0,85 ; 0,6 | 0,1 à 1 | — | plateforme | `next_boundary` | — |
| `stream.deadline.visible_ms` | entier ou `auto` | `auto` = 2 périodes d'image | 1 à 10 000 | ms | moteur | `next_boundary` | — |
| `stream.predict.horizon_ms` | entier | 250 | 0 à 10 000 | ms | projet | `next_boundary` | — |
| `stream.view.move_epsilon_m`, `.turn_epsilon_deg` | réels | 0,05 ; 0,5 | 0 à 100 ; 0 à 90 | m ; degrés | projet | `next_boundary` | — |
| `stream.hidden.level_offset`, `.weight` | entier ; réel | 1 ; 0,25 | 0 à 16 ; 0 à 1 | niveaux ; — | projet | `next_boundary` | — |
| `stream.texture.mip_bias` | entier | 0 | −4 à 16 | mips | projet, utilisateur | `next_boundary` | par niveau de rendu |
| `stream.texture.min_step_mips`, `.drop_hold_ms` | entier ; entier | 2 ; 1 000 | 1 à 16 ; 0 à 60 000 | mips ; ms | plateforme | `next_boundary` | — |
| `stream.mesh.max_error_px` | réel | 1,0 | 0,1 à 64 | px | projet | `next_boundary` | par niveau de rendu |
| `stream.sound.ahead_ms`, `.behind_ms`, `.starve_ms`, `.min_voices` | entiers | 2 000 ; 250 ; 100 ; 32 (018 EX-35) | 0 à 60 000 ; 0 à 10 000 ; 0 à 5 000 ; 1 à 4 096 | ms ; ms ; ms ; voix | projet | `next_boundary` | — |
| `stream.gpu.heap_block_bytes` | octets | 64 Mio ; `to_measure: bench/stream-montee-mips` | 4 Mio à 1 Gio | octets | plateforme | `reload(heaps)` | — |
| `stream.unref_keep_ms` | entier | 10 000 | 0 à 3 600 000 | ms | projet | `next_boundary` | — |
| `stream.thrash.max_cycles`, `.window_ms` | entiers | 3 ; 2 000 | 1 à 100 ; 100 à 60 000 | cycles ; ms | moteur | `next_boundary` | — |
| `stream.degrade.step`, `.max_bias`, `.recover_ms` | entiers | 1 ; 2 ; 5 000 | 0 à 8 ; 0 à 16 ; 0 à 600 000 | niveaux ; ms | projet | `next_boundary` | — |
| `stream.blocking.policy` | choix | `log_error` (DEC-327) ; les deux valeurs journalisent l'erreur | `log_error`, `refuse` | — | projet | `next_boundary` | — |
| `stream.soft_reference.class` | classe | `Soon` | classes | — | projet | `next_boundary` | — |
| `stream.stall_warn_ms` | entier | 5 000 | 100 à 600 000 | ms | moteur | `next_boundary` | — |
| `stream.trace.lead_ms` | entier | 1 000 | 0 à 60 000 | ms | projet | `next_boundary` | — |
| `stream.late_units.report_hz` | réel | 1 | 0 à 60 | Hz | moteur | `next_boundary` | — |
| `stream.cold.enabled` | booléen | vrai là où le volume le permet, bloqué jusqu'aux brevets | — | — | plateforme, utilisateur | `next_boundary` | — |
| `stream.cold.quota_bytes` | octets ou `auto` | `auto` : min(`stream.cold.quota_max_bytes`, `stream.cold.quota_free_fraction` × place libre) | 0 à la place libre | octets | utilisateur | `next_boundary` | — |
| `stream.cold.quota_max_bytes`, `.quota_free_fraction` | octets ; réel | 8 Gio ; 0,05 | 0 à 1 Tio ; 0 à 0,5 | octets ; place libre | utilisateur | `next_boundary` | — |
| `stream.cold.index_flush_ms` | entier | 30 000 | 1 000 à 3 600 000 | ms | moteur | `next_boundary` | — |
| `stream.cold.file_bytes` | octets | 1 Gio | 64 Mio à 64 Gio | octets | moteur | `reload(cold)` | — |
| `stream.cold.write_mb_per_s` | `auto` ou réel | `auto` = 1/4 du débit d'écriture mesuré | 0 à 10 000 | Mo/s | plateforme | `next_boundary` | — |
| `stream.cold.max_write_gb_per_day` | réel | 20 ; `reasoning:` usure bornée | 0 à 10 000 | Go/jour | utilisateur | `next_boundary` | — |

Constantes gardées en dur, et pourquoi :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| `LOGICAL_BLOCK_BYTES` | 65 536 | unité d'adresse du format (T-IO-6, DEC-329) : une identité du format, pas un comportement |
| `F_ALIGN` | 16 384 | alignement du format (F-10), écrit par 018 ; changer = nouvelle version du format |
| `MAX_ZSTD_FRAME_BLOCKS` | 4 | borne du format (DEC-329 Q2) |
| nombre de classes | 5 | invariant de structure des files |
| taille d'une empreinte | 32 octets | BLAKE3 |

### Dans l'éditeur

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| l'état du chargement : tickets par état, demandeurs, durées par étape, chargements bloquants (en rouge, avec la chaîne) | panneau « Chargement » | `t3dd_editor` (composants de DEC-265) | `stream-editeur` | `stream.request.list`, `stream.request.get`, `stream.request.cancel`, `stream.request.set_priority` |
| les budgets par genre de mémoire, la pression, les paliers de temps, les unités en retard, l'emballement | panneau « Résidence » (courbes et barres) | `t3dd_editor` | `stream-editeur` | `stream.status`, `stream.budget.get` |
| pourquoi un asset est à tel niveau | lignes d'inspecteur sur l'asset sélectionné | `t3dd_editor` | `stream-editeur` | `stream.unit.explain`, `stream.force_resident` |
| les niveaux résidents dans la vue (couleur par mip manquant) | vue de diagnostic de la vue 3D | `t3dd_editor` (le rendu fournit la passe de diagnostic) | `stream-editeur` | `stream.resident.list`, `render.view.set` |
| la file de lecture, le chemin, la calibration, l'état BypassIO | panneau « Lecture » | `t3dd_editor` | `stream-editeur` | `io.status`, `io.paths.get`, `io.queue.list`, `io.calibrate` |
| le téléchargement et ses plans, l'étage froid | lignes du panneau « Lecture » | `t3dd_editor` | `stream-editeur` | `io.download.status`, `io.download.plan.*`, `stream.cold.status`, `stream.cold.clear` |
| l'enregistrement d'une trace | outil de la vue 3D (repères posés à la caméra) | `t3dd_editor` | `stream-editeur` | `stream.trace.record.start`, `.stop`, `stream.trace.mark` |

Le panneau n'appelle que des commandes de la table ci-dessus ; aucun champ n'est dessiné à la main
(DEC-265). Au repos, le panneau ne lit rien de plus que `stream.status` à la cadence de l'éditeur (D16).

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Éditeur, vue 3D

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Textures présentes ou en retard** | colorer les textures et formes chargées, absentes ou trop grandes | à la demande | personne | oui | tout | spec 017 (issue 331) |

### Éditeur, filtres d'affichage de la vue

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Zone de chargement** | montrer la distance de chargement des textures et formes | cachée | personne | oui | tout | spec 017 (issue 332) |

### Projet, départ et fenêtre du jeu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Lecture en fond** | charger et finir les contenus hors de la boucle d'image | oui | projet | oui | tout | spec 017, 370 (issue 338) |
| **Caches écrits pendant le jeu** | choisir leurs dossiers et leur taille | auto | projet, plateforme | oui | tout | spec 017 (issue 338) |
| **Lecture des fichiers et des contenus, valeurs avancées** | choisir priorité, réserve et contrôle | auto | projet, plateforme | oui | tout | spec 017 (issue 338) |

### Code du jeu, modules, scripts et IA

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Formes animées lues sur disque** | choisir l'avance de lecture et la mémoire | 4 s | projet | oui | tout | spec 017 (issue 339) |

### Options de lancement

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Textures au lancement** | couper le chargement continu des textures | allumé | personne | non : lu au lancement | tout | spec 017 (issue 340) |
| **Contenus chargés en fond au lancement** | éteindre la lecture en fond | allumée | personne | non : lu au lancement | tout | spec 017 (issue 340) |

### Rendu, lumière et image

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Formes chargées à la demande** | charger les niveaux de détail selon la distance | oui | projet | oui | tout | spec 017 (issue 341) |
| **Textures chargées selon la distance** | allumer le chargement des textures | oui | projet | oui | tout | spec 017 (issue 341) |
| **Mémoire vidéo des textures** | choisir la part de mémoire vidéo | 70 % | projet, plateforme | oui | tout | spec 017 (issue 341) |

### Paliers de qualité et appareils

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Textures par palier** | choisir mémoire, finesse et lecture par image | par palier | projet, personne, plateforme | oui | tout | spec 017 (issue 342) |

### Textures et matières

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Mémoire des textures** | choisir la mémoire et sa marge | auto | projet, plateforme | oui | tout | spec 017 (issue 343) |
| **Textures chargées à la demande** | allumer le chargement et choisir ses exceptions | allumé | projet | oui | tout | spec 017 (issue 343) |
| **Textures près du joueur** | donner plus de mémoire aux textures du joueur | 3 | projet | oui | tout | spec 017 (issue 343) |
| **Textures chargées à la demande, valeurs avancées** | choisir réserve, niveaux gardés, priorité et vitesse | auto | projet, plateforme | oui | tout | spec 017 (issue 343) |

### Monde ouvert et chargement des scènes

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Lecture des scènes en fond** | lire hors de la boucle d'image | oui | projet | oui | tout | spec 017 (issue 351) |
| **Chargement en fond, valeurs avancées** | choisir temps par image, priorité et fils | 5 ms | projet, plateforme | oui | tout | spec 017 (issue 351) |

### Import et export

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Import paresseux du code** | charger un contenu à son premier usage | oui | projet | oui | tout | spec 017 (issue 360) |
