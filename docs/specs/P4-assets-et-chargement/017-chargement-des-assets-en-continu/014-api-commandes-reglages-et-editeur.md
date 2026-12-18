# chargement — 4. API publique ; 9. Surface de commande ; Réglages ; Dans l'éditeur
Index : [chargement](007-chargement-sommaire-et-validation.md)

## 4. API publique

Esquisses. Aucune généricité dans les API entre crates (D14) : des identifiants, des poignées, des traits
objets. Les erreurs portent un `ErrorCode` (`core.md`), sans allocation sur le chemin chaud.

### 4.1 `t3dd_io`

```rust
// t3dd_io
pub struct ReadService { /* owned by the module `io` */ }
pub struct ReadTicket(RawHandle);
pub struct SourceId(u32);
pub struct CancelToken { /* shared atomic word */ }
pub struct Digest32(pub [u8; 32]);
pub enum ReadClass { Blocking, Visible, Soon, Prefetch, Background }
pub enum BlockCodec { None, Lz4, Zstd { dict: Option<u16> }, Gdeflate, ReservedNeural }
pub enum Conditioning { None, Bcn { version: u8 } }          // DEC-331: our format, defined by 018
pub enum SourceKind { LocalFile, Download, ColdStore }
pub enum ReadPathKind { ThreadPool, MetalQueue, Uring, WindowsRing, DirectStorage, ConsoleKit, BrowserFetch }
pub enum DecodePlacement { Cpu, Gpu }
pub struct Requester { pub module: NameKey, pub name: NameKey }   // who asked (Q-9)

pub enum Destination {
    Owned(BufferLease),                 // a lease from the service's pool, returned with the result
    Upload(UploadSlice<'static>),       // gpu.md upload ring slice, lent for the read
    HeapRange(HeapRangeId),             // a range in a streaming heap of the GPU
    TextureRegion(TextureRegionId),     // a tile or mip region
}

pub struct ReadRequest {
    pub source: SourceId, pub offset: u64, pub disk_len: u32, pub decoded_len: u32,
    pub codec: BlockCodec, pub conditioning: Conditioning,
    pub digest: Option<Digest32>, pub seal: Option<SealRef>,
    pub dest: Destination, pub class: ReadClass, pub deadline: Nanos,
    pub requester: Requester, pub cancel: CancelToken,
}

pub enum ReadOutcome { Done { dest: Destination }, Failed { code: ErrorCode, dest: Destination }, Cancelled { dest: Destination } }

impl ReadService {
    pub fn submit(&self, request: ReadRequest) -> Result<ReadTicket, SubmitFull>;           // any thread, O(1), no allocation
    pub fn submit_batch(&self, requests: &mut dyn Iterator<Item = ReadRequest>, out: &mut [ReadTicket]) -> usize;
    pub fn set_priority(&self, ticket: ReadTicket, class: ReadClass, deadline: Nanos);   // up or down (EX-16)
    pub fn cancel(&self, ticket: ReadTicket);
    pub fn poll(&self, ticket: ReadTicket) -> Option<ReadOutcome>;                     // taken once
    pub fn drain_finished(&self, sink: &mut dyn FnMut(ReadTicket, ReadOutcome));         // the service point of a module
    pub fn mount(&self, spec: &MountSpec) -> Result<SourceId, EngineError>;               // never in a frame
    pub fn unmount(&self, source: SourceId);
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
pub struct LoadTicket(RawHandle);
pub enum LoadTarget { Asset(AssetId), Package(PackageId) }   // ids from t3dd_base / t3dd_asset (018)
pub enum LoadState { Queued, Reading, Preparing, Installing, Published, Failed(ErrorCode), Cancelled }

impl AssetLoader {
    pub fn load(&self, target: LoadTarget, class: ReadClass, requester: Requester) -> Result<LoadTicket, SubmitFull>;
    pub fn load_blocking(&self, target: LoadTarget, requester: Requester, max_wait: NanoDuration)
        -> Result<AssetHandle, EngineError>;                 // logged as the error `stream.blocking_load` (DEC-327)
    pub fn state(&self, ticket: LoadTicket) -> LoadState;     // lock-free read of the published copy
    pub fn handle(&self, ticket: LoadTicket) -> Option<AssetHandle>;
    pub fn set_priority(&self, ticket: LoadTicket, class: ReadClass);
    pub fn cancel(&self, ticket: LoadTicket);
    pub fn hold(&self, handle: AssetHandle);                  // detentor count +1
    pub fn release(&self, handle: AssetHandle);               // detentor count -1
    pub fn reload(&self, target: LoadTarget, requester: Requester) -> Result<LoadTicket, SubmitFull>;
}

pub struct ResidentView<'a> { /* published copy, read without lock */ }
impl ResidentView<'_> {
    pub fn version(&self, handle: AssetHandle) -> Option<u32>;
    pub fn level(&self, handle: AssetHandle) -> Option<ResidentLevel>;
}

pub trait RuntimeKind: Send + Sync {                          // the runtime half of the per-type contract (DEC-328)
    fn kind(&self) -> NameKey;
    fn prepare(&self, input: PrepareInput<'_>, cx: &mut TaskContext) -> PrepareStep;   // in steps; never blocks
    fn install(&self, prepared: PreparedAsset, cx: &mut InstallContext) -> InstallOutcome;   // service batch, budgeted
    fn release(&self, resident: &mut ResidentEntry, cx: &mut InstallContext);
    fn swap(&self, old: &mut ResidentEntry, new: PreparedAsset, cx: &mut InstallContext) -> Option<SwapOutcome>; // None: no hot reload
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

impl ResidencyManager {
    pub fn register_client(&mut self, client: Box<dyn ResidencyClient>) -> ClientId;      // module install, not in a frame
    pub fn force_resident(&mut self, units: &[UnitId], until: ForceUntil);
    pub fn mark_epoch(&self, epoch: EpochKind);
    pub fn status(&self) -> ResidencyStatus;
}
```

## 9. Surface de commande

Domaines `io` et `stream`, grammaire et classes de `commandes.md` (§9.3, §3.4), enveloppe
`t3dd.result.v1`. Toute commande `control` est appliquée au point de service (PIL-10). Les noms ne
viennent pas de l'app de référence.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `io.status` | — | chemin, état BypassIO, calibration, lectures en vol, attente par classe (50e, 99e, 99,9e centiles), débits, promotions, échecs, octets avec cache, bourrage | `observe`, `immediate` | non | — |
| `io.paths.get` | — | chemins disponibles, bloqués (avec la raison), choisi, forcé | `observe` | non | — |
| `io.path.force` | `path` ou `auto`, `dry_run?` | chemin pris | `control` ; au point de service | non | `io.path_changed` |
| `io.calibrate` | `parts?` (`disk`, `decode`, `gpu_decode`) | mesures neuves | `control` ; tâche de fond, réponse gardée | non | `io.calibrated` |
| `io.calibration.get` | — | mesures, empreinte de la machine, date | `observe` | non | — |
| `io.source.list` | — | sources montées : sorte, chemin ou adresse, signature, chiffrement, octets lus | `observe` | non | — |
| `io.mount` | `path` ou `url`, `dry_run?` | `SourceId`, table vérifiée | `control` ; hors image | non | `io.source_mounted` |
| `io.unmount` | `source`, `dry_run?` | demandes annulées | `control` | oui (demandes en cours annulées ; réversible par `io.mount`) | `io.source_unmounted` |
| `io.queue.list` | `class?`, `source?`, `limit?` | demandes en attente : classe, échéance, attente, demandeur, étendue | `observe` | non | — |
| `io.request.get` | `ticket` | état, chemin, durées | `observe` | non | — |
| `io.request.set_priority` | `ticket`, `class`, `deadline_ms?` | ancienne et nouvelle clé | `control` | non | — |
| `io.request.cancel` | `ticket` | annulée ou déjà finie | `control` | non | — |
| `io.download.status` | — | hôtes et scores, débit, délai, trou admis, cache (taille, quota), plans | `observe` | non | — |
| `io.download.plan.set` | `packages[]`, `class?` | plan | `control` | non | `io.download.progress` |
| `io.download.plan.pause` / `.resume` | `plan` | état | `control` | non | — |
| `io.download.cache.clear` | `containers?`, `dry_run?` | octets rendus | `destroy` ; confirmation | oui (relu au réseau ensuite) | `io.download.cache_cleared` |
| `stream.status` | — | état du module, chargement en cours ou non, tickets par état, budgets par genre (cible, occupé, pression), unités en retard, emballement, biais de dégradation, chemin de texture, étage froid | `observe` | non | — |
| `stream.load` | `asset` ou `package`, `class?` (`visible`), `dry_run?` (dit la clôture et les octets à lire) | `LoadTicket` | `control` | non | `stream.loaded`, `stream.load_failed` |
| `stream.load_blocking` | `asset` ou `package`, `max_wait_ms` | poignée ou délai | `control` ; journalisé comme erreur (DEC-327) | non | `stream.blocking_load`, `stream.loaded` |
| `stream.unload` | `handle` ou `asset` | compte de détenteurs restant | `control` ; rend le détenteur de la commande | non | `stream.unloaded` (au départ) |
| `stream.request.list` | `state?`, `requester?`, `limit?` | tickets : état, classe, demandeur, durée par étape, lectures | `observe` | non | — |
| `stream.request.get` | `ticket` | idem pour un ticket, avec la clôture | `observe` | non | — |
| `stream.request.set_priority` | `ticket`, `class` | ancienne et nouvelle | `control` | non | — |
| `stream.request.cancel` | `ticket` | annulé ou déjà publié | `control` | non | `stream.load_cancelled` |
| `stream.reload` | `asset` ou `package`, `dry_run?` (dit si l'empreinte a changé) | ticket | `control` | non | `stream.reloaded` |
| `stream.resident.list` | `kind?`, `client?`, `limit?` | assets résidents : version, niveau, mémoire par genre, détenteurs | `observe` | non | — |
| `stream.unit.explain` | `asset` | pour chaque unité : niveau voulu, résident, priorité, raison (vue, visibilité, prédiction, trace, biais), budget | `observe` | non | — |
| `stream.budget.get` | — | budgets par genre : système, non diffusé, marge, cible, occupé, pression, paliers de temps | `observe` | non | — |
| `stream.force_resident` | `assets[]`, `level?` (`max`), `until?` (`release` ou `ms`) | unités forcées | `control` | non | — |
| `stream.pause` / `stream.resume` | — | état | `control` ; plus aucune demande de niveau (le chargement de paquets continue) | non | `stream.paused`, `stream.resumed` |
| `stream.loading.begin` / `.end` | — | état « chargement » | `control` ; budgets de chargement, carte permise | non | `stream.loading_changed` |
| `stream.path.force` | `texture_path` (`auto`, `sparse`, `placed`) | chemin pris | `control` | non | — |
| `stream.trace.record.start` / `.stop` | `name` | trace écrite (source d'asset) | `control` ; sortie de développement | non | `stream.trace_written` |
| `stream.trace.mark` | `label` | instant | `control` | non | — |
| `stream.trace.play` | `trace`, `mark`, `lead_ms?` | demandes déposées | `control` | non | — |
| `stream.cold.status` | — | quota, occupé, écritures du jour, taux de réussite | `observe` | non | — |
| `stream.cold.clear` | `dry_run?` | octets rendus | `destroy` | oui (les données se refont) | `stream.cold_cleared` |
| `stream.stress` | `latency_ms?`, `drop_ratio?`, `random_levels?` | réglage d'essai posé | `control` ; refusé dans une sortie « production » | non | — |

**Événements** (sans abonné, aucun coût) : `io.calibrated`, `io.path_changed`, `io.source_mounted`,
`io.source_unmounted`, `io.integrity_failed`, `io.download.progress`, `io.download.installed`,
`stream.loaded`, `stream.load_failed`, `stream.load_cancelled`, `stream.unloaded`, `stream.reloaded`,
`stream.blocking_load`, `stream.request_stalled`, `stream.thrashing`, `stream.budget_changed`,
`stream.budget_throttled`, `stream.late_units` (au plus `stream.late_units.report_hz` par seconde),
`stream.install_overran`, `stream.loading_changed`.

Rien n'est accessible par l'interface graphique seule (PIL-3).

### Réglages

Forme de `reglages.md` §3.3. Origine du défaut : `reasoning:`, `to_measure:` (à trancher par la mesure,
banc nommé), `derived(...)`, `fact:`. Portée : moteur, projet, plateforme, utilisateur. Prise d'effet :
`next_boundary` (point de service suivant) sauf mention.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `io.read.threads` | entier ou `auto` | `auto` : profondeur utile mesurée (95 % du meilleur débit), départ 4 ; `to_measure: bench/io-lecture` | 1 à `io.read.threads_max` | fils | plateforme, utilisateur | `reload(threads)` | — |
| `io.read.threads_max` | entier | 32 ; `reasoning:` au-delà, aucun SSD publié ne gagne ([S76] : saturation à 4-8) | 1 à 256 | fils | plateforme | `reload(threads)` | — |
| `io.read.max_in_flight` | entier ou `auto` | `auto` = 4 × fils ou capacité du chemin natif ; plafond 64 | 1 à 1 024 | lectures | plateforme | `next_boundary` | — |
| `io.read.max_raw_bytes` | octets | 1 Mio ; `to_measure: bench/io-lecture` | 16 Kio à 16 Mio | octets | plateforme | `reload(pool)` | — |
| `io.read.buffer_bytes` | octets | = `io.read.max_raw_bytes` | idem | octets | plateforme | `reload(pool)` | — |
| `io.read.pool_bytes` | octets ou `auto` | `auto` = 2 × `max_in_flight` × `buffer_bytes`, au plus 1 % de la mémoire permise | 1 Mio à 1 Gio | octets | plateforme | `reload(pool)` | — |
| `io.read.merge_gap_bytes` | octets ou `auto` | `auto` = débit × latence mesurés, au moins 16 Kio | 0 à 16 Mio | octets | plateforme | `next_boundary` | — |
| `io.read.retry_count` | entier | 3 ; `reasoning:` une erreur passagère se lève en un ou deux essais | 0 à 20 | essais | moteur | `next_boundary` | — |
| `io.read.no_system_cache` | booléen | vrai ; `reasoning:` `005-…` §13.1 | — | — | plateforme | à l'ouverture suivante | — |
| `io.queue.order` | choix | `auto` (latence mesurée) ; DEC-327 : valeur fixée par `bench/io-file-attente` | `auto`, `priority_only`, `by_offset` | — | plateforme | `next_boundary` | — |
| `io.queue.seek_threshold_us` | entier | 1 000 ; `reasoning:` §3.9 | 50 à 100 000 | µs | moteur | `next_boundary` | — |
| `io.queue.offset_window_ms` | entier | 20 | 0 à 1 000 | ms | moteur | `next_boundary` | — |
| `io.queue.max_wait_ms.blocking` … `.background` | entiers | —, 50, 250, 2 000, 10 000 ; `to_measure: bench/io-file-attente` ; 0 coupe | 0 à 600 000 | ms | moteur, projet | `next_boundary` | — |
| `io.queue.capacity` | entier ou `auto` | `auto` = 64 × `max_in_flight`, au moins 1 024 | 64 à 10⁶ | demandes | projet | `reload(queue)` | — |
| `io.submit.ring_capacity` | entier | 4 096 | 64 à 10⁵ | demandes | projet | `reload(queue)` | — |
| `io.thread.dispatch_class`, `.read_class`, `.net_class` | classe | `Prompt`, `Standard`, `Economy` ; §3.12 | classes de `ordonnanceur.md` | — | plateforme | `reload(threads)` | — |
| `io.decode.gpu_when` | choix | `loading_only` (DEC-329) | `loading_only`, `always`, `never` | — | projet, utilisateur | `next_boundary` | — |
| `io.decode.max_inflight_bytes` | octets ou `auto` | `auto` = 2 × `io.read.pool_bytes` | 1 Mio à 4 Gio | octets | plateforme | `next_boundary` | — |
| `io.decode.gpu_staging_bytes` | octets | 64 Mio ; `reasoning:` §3.13 | 8 Mio à 1 Gio | octets | plateforme | `reload(gpu_staging)` | — |
| `io.decode.zstd_decoder` | choix | `auto` (banc, DEC-329, DEC-331) ; avant banc : `ruzstd` | décodeurs admis | — | moteur | `build` | — |
| `io.decode.conditioning_on` | choix | `auto` : inversion sur le processeur en jeu, sur la carte en chargement si la calibration le permet | `auto`, `cpu`, `gpu` | — | plateforme | `next_boundary` | — |
| `io.calibration.budget_ms` | entier | 200 | 0 à 10 000 | ms | moteur | au démarrage suivant | — |
| `io.calibration.probe_bytes` | octets | 64 Mio | 1 Mio à 1 Gio | octets | moteur | au démarrage suivant | — |
| `io.verify.policy` | choix | `untrusted` ; §3.14 | `untrusted`, `all`, `none` | — | projet | `next_boundary` | — |
| `io.trust.project_key` | clé publique | celle du projet (018) | — | — | projet | `reload(sources)` | — |
| `io.dstorage.staging_bytes` | octets | 32 Mio ; [S16] | 8 Mio à 512 Mio | octets | plateforme | `reload(path)` | — |
| `io.net.transport` | choix | `http_signed` tant que la question 3 n'est pas tranchée | `http_signed`, `https` | — | projet | `reload(net)` | — |
| `io.net.hosts` | liste d'adresses | vide (le jeu les donne) | — | — | projet | `reload(net)` | — |
| `io.net.merge_gap_bytes`, `.max_range_bytes` | octets ou `auto` | `auto` : produit débit × délai ; × 4 | 64 Kio à 64 Mio | octets | projet | `next_boundary` | — |
| `io.net.max_range_cap_bytes` | octets | 16 Mio | 64 Kio à 256 Mio | octets | projet | `next_boundary` | — |
| `io.net.connections_per_host` | entier | 2 | 1 à 16 | connexions | projet | `reload(net)` | — |
| `io.net.max_streams` | entier ou `auto` | `auto` (4 à 64, sonde) | 1 à 256 | flux | projet | `next_boundary` | — |
| `io.net.request_timeout_ms` | entier ou `auto` | `auto`, au moins 2 000 | 500 à 120 000 | ms | projet | `next_boundary` | — |
| `io.net.max_retries`, `.retry_base_ms`, `.retry_max_ms` | entiers | 5, 100, 5 000 | 0 à 50 ; 10 à 10 000 ; 100 à 600 000 | — ; ms | projet | `next_boundary` | — |
| `io.net.integrity_retries` | entier | 2 | 0 à 10 | essais | projet | `next_boundary` | — |
| `io.net.host_min_health`, `.host_cooldown_ms` | réel ; entier | 0,5 ; 10 000 | 0 à 1 ; 0 à 600 000 | — ; ms | projet | `next_boundary` | — |
| `io.download.cache_quota_bytes` | octets ou `auto` | `auto` : §3.40 | 0 à la place libre | octets | projet, utilisateur | `next_boundary` | — |
| `io.download.install_mb_per_s`, `.install_share_in_play` | `auto` ; réel | `auto` ; 0,5 | 0 à 10 000 ; 0 à 1 | Mo/s ; — | projet, utilisateur | `next_boundary` | — |
| `io.download.progress_hz` | réel | 2 | 0 à 60 | Hz | projet | `next_boundary` | — |
| `stream.enabled` | booléen | vrai | — | — | projet, utilisateur | `next_boundary` | — |
| `stream.install.budget_fraction`, `.loading_fraction` | fraction | 1/32 ; 1/2 ; `to_measure: bench/stream-coupure` | 1/1 024 à 1 | période | projet | `next_boundary` | — |
| `stream.residency.budget_fraction` | fraction | 1/64 | 1/4 096 à 1/2 | période | projet | `next_boundary` | — |
| `stream.gpu.budget_fraction`, `.loading_fraction` | fraction | 1/32 ; 1/2 | 1/1 024 à 1 | période | projet | `next_boundary` | par niveau de rendu possible |
| `stream.budget.overrun_frames`, `.recover_frames`, `.min_fraction` | entiers ; fraction | 3 ; 120 ; 1/256 | 1 à 1 000 ; 1 à 10⁵ ; 1/65 536 à 1 | images ; période | moteur | `next_boundary` | — |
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
| `stream.sound.ahead_ms`, `.behind_ms`, `.starve_ms`, `.min_voices` | entiers | 2 000 ; 250 ; 100 ; 32 | — | ms ; voix | projet | `next_boundary` | — |
| `stream.gpu.heap_block_bytes` | octets | 64 Mio ; `to_measure: bench/stream-montee-mips` | 4 Mio à 1 Gio | octets | plateforme | `reload(heaps)` | — |
| `stream.unref_keep_ms` | entier | 10 000 | 0 à 3 600 000 | ms | projet | `next_boundary` | — |
| `stream.thrash.max_cycles`, `.window_ms` | entiers | 3 ; 2 000 | 1 à 100 ; 100 à 60 000 | cycles ; ms | moteur | `next_boundary` | — |
| `stream.degrade.step`, `.max_bias`, `.recover_ms` | entiers | 1 ; 2 ; 5 000 | 0 à 8 ; 0 à 16 ; 0 à 600 000 | niveaux ; ms | projet | `next_boundary` | — |
| `stream.blocking.policy` | choix | `log_error` (DEC-327) | `log_error`, `refuse`, `allow_quiet` (refusé en « production ») | — | projet | `next_boundary` | — |
| `stream.soft_reference.class` | classe | `Soon` | classes | — | projet | `next_boundary` | — |
| `stream.stall_warn_ms` | entier | 5 000 | 100 à 600 000 | ms | moteur | `next_boundary` | — |
| `stream.trace.lead_ms` | entier | 1 000 | 0 à 60 000 | ms | projet | `next_boundary` | — |
| `stream.late_units.report_hz` | réel | 1 | 0 à 60 | Hz | moteur | `next_boundary` | — |
| `stream.cold.enabled` | booléen | vrai là où le volume le permet, bloqué jusqu'aux brevets | — | — | plateforme, utilisateur | `next_boundary` | — |
| `stream.cold.quota_bytes` | octets ou `auto` | `auto` : min(8 Gio, 5 % de la place libre) | 0 à la place libre | octets | utilisateur | `next_boundary` | — |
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
