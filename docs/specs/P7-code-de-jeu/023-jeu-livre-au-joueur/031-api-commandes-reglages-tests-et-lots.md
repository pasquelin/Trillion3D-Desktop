# jeu livré — 4. API ; 9. Surface de commande ; Réglages ; Dans l'éditeur ; 10. Stack ; 12. Tests et bancs ; 13. Écarts, risques, questions ; 14. Lots
Index : [jeu livré](025-jeu-livre-sommaire-et-validation.md)

## 4. API publique

Esquisses de signatures ; aucun générique dans une API publique entre crates (D14) ; les erreurs sont des
`EngineError` du socle avec leur code nommé.

### 4.1 `t3dd_bundle` (outil)

```rust
pub struct BundleRequest {
    pub target: TargetName,                 // "macos", "windows", "linux", "android", "ios", "web", or a console name
    pub output: ShippedOutput,              // t3dd_base: Test or Production; no default (DEC-113)
    pub level: ProofLevel,                  // Test (default), Check, Production (DEC-343)
    pub steps: Option<Vec<StepName>>,       // replay these steps only
    pub dry_run: bool,
}
pub enum ProofLevel { Test, Check, Production }
pub enum StepName { Compile, Cook, Stage, Symbols, Assemble, Sign, Verify, Notarize, Staple, Archive }

pub struct BundlePlan {                     // what dry_run returns, and what run executes
    pub steps: Vec<PlannedStep>,            // in graph order, with their dependencies
    pub tools: Vec<ToolCheck>,              // every external program, its version, or its absence
    pub files: Vec<StagedFile>,             // the list of shipped files once known
    pub refusals: Vec<EngineError>,         // empty when the plan can run
}
pub struct PlannedStep { pub name: StepName, pub needs: Vec<StepName>, pub will_run: bool, pub fingerprint: ContentHash }
pub struct StagedFile { pub path: PathBuf, pub bytes: u64, pub digest: ContentHash, pub class: FileClass, pub origin: FileOrigin }
pub enum FileClass { Executable, Content, Settings, Languages, License, Icon, Data, Unclassified }

/// One platform's realization; the consoles implement it in their private repositories (DEC-148).
pub trait BundlePlatform: Send + Sync {
    fn name(&self) -> TargetName;
    fn tools(&self, plan: &BundleRequest) -> Vec<ToolNeed>;
    fn assemble(&self, ctx: &StepContext, files: &[StagedFile]) -> Result<AssembledBundle, EngineError>;
    fn sign(&self, ctx: &StepContext, bundle: &AssembledBundle, level: ProofLevel) -> Result<(), EngineError>;
    fn verify(&self, ctx: &StepContext, bundle: &AssembledBundle, level: ProofLevel) -> Result<VerifyReport, EngineError>;
    fn archive(&self, ctx: &StepContext, bundle: &AssembledBundle, channel: ChannelName) -> Result<Vec<PathBuf>, EngineError>;
}

pub fn plan(project: &Project, request: &BundleRequest) -> Result<BundlePlan, EngineError>;
pub fn run(project: &Project, request: &BundleRequest, job: &JobHandle) -> Result<BundleReport, EngineError>; // in a job of t3dd_command

pub mod apple {
    pub struct AppleFacts<'a> { pub name: &'a str, pub executable: &'a str, pub identifier: &'a str,
        pub version: &'a str, pub build: &'a str, pub minimum_system: &'a str, pub development_region: &'a str,
        pub localizations: &'a [&'a str], pub icon_file: Option<&'a str>, pub extra: &'a [(&'a str, PlistValue<'a>)] }
    pub fn facts(spec: &AppleFacts<'_>) -> String;                              // the one writer (moved from t3dd_editor)
    pub fn entitlements(rights: &[&str]) -> String;                             // same writer, boolean keys
    pub fn rights_for(modules: &[ModuleName], profile: MacProfile, options: &MacRightsOptions) -> Vec<&'static str>;
    pub enum MacProfile { Direct, DirectSteam, Store }
}

pub mod symbols {
    pub fn store_dir(project: &Project, version: &str, build_id: &BuildId) -> PathBuf;
    pub fn check_binary(binary: &Path, sym: &Path, forbidden_prefixes: &[&Path]) -> Result<TraceReport, EngineError>;
}

pub mod patch {
    pub struct PatchRequest { pub from_release: String, pub to_release: String, pub mode: PatchMode, pub channel: ChannelName }
    pub enum PatchMode { Overlay, Rebase }
    pub fn generate(project: &Project, request: &PatchRequest, job: &JobHandle) -> Result<PatchReport, EngineError>;
    pub struct PatchReport { pub written_bytes: u64, pub referenced_bytes: u64, pub dead_bytes_added: u64,
        pub layers: u16, pub exe_patches: Vec<ExePatchInfo> }
}

pub mod crash_read {
    pub fn read(report: &Path, symbols: Option<&Path>, project: &Project) -> Result<ReadableCrash, EngineError>;
}
```

### 4.2 `t3dd_crash` (jeu)

```rust
/// Called first by the generated main (D-1 c): enters the monitor or the sender and never returns
/// when asked; returns at once otherwise.
pub fn enter_monitor_if_asked(arguments: &[OsString]) -> MonitorEntry;
pub enum MonitorEntry { NotAsked, Finished(ExitCode) }

pub struct CrashModule;                     // implements the module contract of 001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md (declare, prepare, install, stop)

pub struct CrashReportSummary { pub id: ReportId, pub kind: CrashKind, pub version: SettingText,
    pub created_unix_s: u64, pub bytes: u64, pub state: ReportState }
pub enum CrashKind { Signal, MachException, Exception, PanicAbort, PanicCaught, Vanished, Hang }

/// Asked by 029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md (its D-3): the monitor dumps every thread of the running game, which is
/// paused only while the dump is written; returns when the file is written.
pub struct HangContext { pub system: NameKey, pub node_rank: u32, pub step: u64, pub stalled_ms: u64,
    pub recent_commands: [CommandName; 32], pub recent_count: u8 }
pub fn report_hang(context: &HangContext) -> Result<ReportId, EngineError>;
pub enum ReportState { Pending, Approved, Rejected, Sent, Unsendable }
```

### 4.3 `t3dd_update` (jeu)

```rust
pub struct UpdateModule;
pub enum UpdateState { Idle, Fetching, Verifying, Planning, Installing { done: u64, total: u64 }, Ready, Failed(EngineError) }
pub struct UpdatePlan { pub release_version: u64, pub download_bytes: u64, pub path: UpdatePath, pub app_files: u32 }
pub enum UpdatePath { Patches { layers: u16 }, Rebase }
```

### 4.4 `t3dd_crash_bridge` (frontière, toutes plateformes)

```rust
pub fn install(slot: &'static ContextSlot, wake: &MonitorWake) -> Result<(), BridgeError>;   // crash-handler, or the filter of Windows ARM64
pub fn copy_stack(context: &CrashContextView, dst: &mut [u8]) -> usize;                          // signal context, no allocation
#[cfg(windows)]
pub fn write_dump(process: ProcessId, thread: ThreadId, context_address: u64, file: &std::fs::File,
                  detail: DumpDetail) -> Result<(), BridgeError>;      // called by the monitor, one call at a time
pub fn debugger_attached() -> bool;
pub fn write_fallback(path: &FallbackPath, bytes: &[u8]) -> bool;    // path prepared at start; no allocation; signal or exception context
```

## 9. Surface de commande

Grammaire de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3 : verbes de la liste fermée seulement ; domaine `project` de l'outil `t3dd`
(sous-domaines `bundle`, `patch`, `symbol`, `crash`, `notary`) ; domaines des modules `crash` et `update`.
Toute commande longue est un travail (`job.status`, `job.cancel` de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`).

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `project.bundle.run` | `target`, `output` (sans défaut), `level?` (`test`), `steps?`, `dry_run?` | travail ; à la fin : chemin de la livraison, rapport | `persist` : fichiers sous `project.bundle.out_dir` | non | `project.bundle.progress`, `project.bundle.step_finished`, `project.bundle.finished`, `project.bundle.file_unclassified` |
| `project.bundle.list` | `target?` | livraisons produites : version, sortie, niveau, taille, date | `observe` | non | — |
| `project.bundle.describe` | `bundle` | liste des fichiers livrés, taille par module (publiée), réglages `writer = player`, commandes ouvertes au joueur, droits, résultat de `verify` | `observe` | non | — |
| `project.bundle.check` | `bundle`, `level?` | rejoue l'étape `verify` sur une livraison existante | `observe` | non | — |
| `project.bundle.clear` | `bundle` ou `older_than?`, `dry_run?` | place rendue | `persist` | **oui** (essai à blanc d'abord) | `project.bundle.cleared` |
| `project.bundle.classify` | `path`, `class` | entrée ajoutée au projet | `persist` (projet) | non | — |
| `project.bundle.target.list` | — | cibles, outils présents ou absents sur cette machine, état (mesuré, conçu) | `observe` | non | — |
| `project.notary.status` | `submission` | état chez Apple (attente, accepté, refusé) | `observe` (réseau) | non | — |
| `project.notary.read` | `submission` | journal du service | `observe` (réseau) | non | — |
| `project.symbol.list` | — | versions gardées, taille, identifiants | `observe` | non | — |
| `project.symbol.remove` | `version`, `dry_run?` | place rendue | `persist` | **oui** | `project.symbol.removed` |
| `project.crash.read` | `report`, `symbols?` | texte lisible, trames, modules sans symboles | `observe` | non | — |
| `project.patch.generate` | `from`, `to`, `mode?` (`overlay`), `channel?`, `dry_run?` | travail ; rapport (§4.1) | `persist` : partie, manifeste, correctifs d'exécutable sous le dossier du canal | non | `project.patch.progress`, `project.patch.finished` |
| `project.patch.check` | `channel` | cohérence du dossier du canal : signatures, versions, fichiers nommés présents, espace mort, couches | `observe` | non | — |
| `project.patch.describe` | `channel` | conteneurs, priorités, couches, espace mort, taille d'une mise à jour depuis chaque version gardée | `observe` | non | — |
| `crash.info` | — | état du module, veilleur vivant, dossier des rapports, adresse réglée ou non | `observe` | non | — |
| `crash.report.list` | — | rapports locaux (`CrashReportSummary`) | `observe` | non | — |
| `crash.report.read` | `report` | contenu de `report.txt` et liste des fichiers | `observe` | non | — |
| `crash.report.approve` | `report`, `always?` | envoi lancé (processus à part) | `control` ; `always` écrit `crash.send.always` | non | `crash.report.approved`, `crash.report.sent` |
| `crash.report.reject` | `report` | rapport marqué refusé | `control` | non | `crash.report.rejected` |
| `crash.report.clear` | `report?`, `dry_run?` | rapports effacés | `persist` | **oui** | `crash.report.cleared` |
| `crash.simulate` | `kind` | plantage provoqué (essais) ; présent **seulement en sortie `test`** (marque `test` du code de la commande) | `control` | oui (le jeu s'arrête) | — |
| `update.status` | — | `UpdateState`, version active et disponible, plan, dossier des données | `observe` | non | `update.progress` |
| `update.run` | `channel?` | travail : lit le manifeste, planifie, installe | `control` | non | `update.progress`, `update.ready`, `update.failed` |
| `update.pause`, `update.resume`, `update.cancel` | — | état | `control` | non (l'installation reprend plus tard) | `update.progress` |
| `update.restore` | — | reprend `game.t3dm.previous` au lancement suivant | `persist` | non | `update.rolled_back` |
| `project.addon.list` | — | contenus additionnels du projet : identifiant, paquets, identifiant de boutique par canal | `observe` | non | — |
| `project.addon.set` | `addon`, `packages?`, `store_ids?` | entrée du projet | `persist` (projet) | non | — |
| `project.addon.build` | `addon`, `channel?`, `dry_run?` | travail ; conteneur `addon` signé, ajouté au manifeste du canal (partie 028, §3.22.1) | `persist` | non | `project.addon.progress`, `project.addon.finished` |
| `addon.list` | — | contenus additionnels connus : droit (oui, non, inconnu), état (`absent`, `pending_install`, `installed`, `mounted`), octets | `observe` | non | — |
| `addon.status` | `addon` | état détaillé, octets restants, date du dernier droit lu | `observe` | non | — |
| `addon.refresh` | — | relit les droits par la source du canal | `control` | non | `addon.rights_changed` |
| `addon.install` | `addon` | demande le téléchargement par le chemin de la plateforme | `control` | non | `addon.progress`, `addon.mounted` |
| `addon.remove` | `addon`, `dry_run?` | démonte et efface les fichiers locaux ; le droit reste | `persist` | **oui** (essai à blanc d'abord) | `addon.removed` |
| `update.pack.request` | `pack` | demande à la plateforme un paquet d'assets (`on-demand`, `on_demand`) ou un morceau de console | `control` | non | `update.progress`, `io.download.installed` |

**Sujets d'événements** (sans abonné, aucun coût) : ceux de la table, plus `engine.boot.finished` (D-1),
`update.applied`, `update.rolled_back`.

**Codes d'erreur** (domaine, nom, quand) : `project.bundle.tool_missing`, `.target_unavailable`,
`.identity_missing`, `.version_not_increased`, `.profiling_not_shippable`, `.pipelines_missing`,
`.notary_credentials_missing`, `.notary_rejected`, `.windows_signing_way_unset`, `.linux_sdk_missing`,
`.culture_not_in_table`, `.player_command_unknown`, `.build_path_in_binary`, `.symbol_in_binary`,
`.output_mismatch`, `.content_key_in_binary`, `.symbols_in_bundle`, `.server_graph_invalid` ; `project.patch.release_missing`,
`.base_missing`, `.signature_failed` ; `project.crash.symbols_missing`, `.report_unreadable` ;
`crash.monitor_unavailable`, `.monitor_token_refused`, `.send_failed`, `.hang_report_timed_out` ; `update.manifest_not_newer`,
`.manifest_expired`, `.manifest_signature_invalid`, `.app_file_digest_mismatch`, `.no_space` ; `project.bundle.asset_pack_too_large`, `.first_chunk_too_large`, `.pgo_tool_missing`, `.bolt_unsupported_target` ; `project.addon.unknown` ; `addon.no_right`, `.rights_unreadable`, `.signature_invalid`, `.not_installed`. Avertissement : `project.bundle.pgo_profile_stale`.

Rien n'est accessible uniquement par l'interface graphique : la fenêtre d'accord et le panneau de
l'éditeur n'appellent que ces commandes.

### Réglages

Règle n°4. Les réglages de l'outil sont déclarés dans `t3dd_bundle/src/settings.rs` (domaine `project`,
écrivain `author`, sans machine sauf mention) ; ceux des modules dans leur crate.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `project.bundle.out_dir` | chemin relatif | `build/bundles` (règle : sous le projet) | sous le projet | — | projet | prochain appel | — |
| `project.bundle.parallel_steps` | entier ou `auto` | `auto` = cœurs lus ÷ 2, au moins 1 (règle lue sur le matériel) | 1 à 256 | étapes | utilisateur | prochain appel | — |
| `project.bundle.progress_hz` | entier | 4 (lisible sans noyer un agent) | 1 à 60 | Hz | utilisateur | immédiat | — |
| `project.bundle.channel` | choix | `direct` | `direct`, `steam`, `xbox_pc`, `store`, nom d'une console ou d'une autre boutique | — | projet | build | — |
| `project.bundle.identity.*` (`name`, `file_name`, `id`, `publisher`, `data_folder`, `copyright`) | textes | §3.25 de la partie 029 | §3.25 | — | projet | build | — |
| `project.bundle.version`, `project.bundle.build_number` | texte, entier ou `auto` | `0.1.0` ; `auto` | — | — | projet | build | — |
| `project.bundle.icon` | chemin | icône du gabarit | PNG carré ≥ 1 024 px | — | projet | build | — |
| `project.bundle.content_locations` | liste de choix | `[beside, resources, user_data]` (partie 027, §3.10) | ces trois | — | projet | build | — |
| `project.bundle.player_commands` | liste de noms | vide (DEC-300 point 3 : rien d'ouvert par défaut) | noms existants | — | projet | build | — |
| `project.bundle.symbols.detail` | choix | `line-tables-only` (assez pour une pile lisible, plus petit que `full`) | `line-tables-only`, `full` | — | projet | build | — |
| `project.bundle.symbols.keep_versions` | entier | 0 = toutes (l'auteur garde, DEC-300 point 7) | 0 à 10 000 | versions | utilisateur | immédiat | — |
| `project.bundle.cpu.x86_64_base` | texte | `x86-64` (défaut de la cible de Rust) | niveaux de LLVM | — | projet | build | — |
| `project.bundle.cpu.x86_64_levels` | liste | `[base, v3]` (DEC-154) | `base`, `v2`, `v3`, `v4` | — | projet | build | — |
| `project.bundle.cpu.select` | choix | `relaunch` | `relaunch`, `off` | — | projet | build | — |
| `project.bundle.pgo` | choix | `auto` : actif pour la sortie `production` d'une plateforme où `prep-pgo-bolt` publie un gain médian ≥ `pgo.min_gain_percent` sans perte au 99e centile (partie 027, §3.8.1) | `auto`, `on`, `off` | — | projet | build | — |
| `project.bundle.pgo.min_gain_percent` | flottant | règle : deux fois le bruit du temps d'image médian publié par `prep-pgo-bolt` sur la même machine (un gain sous le bruit n'est pas un gain) ; 2 en attendant le banc | 0 à 50 | % | projet | build | — |
| `project.bundle.pgo.training` | liste de scènes | les scènes de `examples/jeu-livre-essai` et les bancs de rendu de P3 (règle : couvrir la boucle d'image réelle) | scènes du projet | — | projet | build | — |
| `project.bundle.bolt` | choix | `auto` : même règle que `pgo`, mesurée au-dessus de PGO, Linux seulement (BOLT ne lit que l'ELF x86-64 et ARM64) | `auto`, `on`, `off` | — | projet | build | — |
| `project.bundle.android.asset_packs` | table conteneur → mode | règle : paquet de démarrage et premier niveau `install_time`, reste du plan d'installation `fast_follow`, contenus additionnels `on_demand` (partie 028, §3.22.2) | `install_time`, `fast_follow`, `on_demand` | — | projet | build | — |
| `project.bundle.ios.asset_packs` | table conteneur → mode | même règle : `essential`, `prefetch`, `on_demand` | ces trois | — | projet | build | — |
| `project.bundle.console.chunk_order` | liste de conteneurs ou `auto` | `auto` : ordre du plan d'installation d'avance du manifeste (017 §3.41) | conteneurs du manifeste | — | projet | build | — |
| `project.bundle.console.first_chunk_max_bytes` | entier ou `auto` | `auto` : la limite publiée par la plateforme, lue dans son SDK (dépôt privé) ; sans elle, aucun refus | 2²⁰ à 2⁴⁰ | octets | projet | build | — |
| `project.addon.entries` | table | vide | — | — | projet | prochain appel | — |
| `addon.check_policy` | choix | `on_launch` (comme `update.check_policy`) | `on_launch`, `manual` | — | utilisateur | immédiat | — |
| `addon.offline_grace_days` | entier | 30 — pari : un mois sans réseau ne retire pas un achat ; fixé à la première livraison sur un canal réel | 0 à 3 650 | jours | projet | immédiat | — |
| `project.bundle.macos.profile` | choix | `direct` (DEC-343) | `direct`, `direct_steam`, `store` | — | projet | build | — |
| `project.bundle.macos.architectures` | liste | `[aarch64]` (DEC-350 : Apple Silicon seul ; Intel sur demande de l'auteur) | `aarch64`, `x86_64` | — | projet | build | — |
| `project.bundle.macos.signing_identity` | texte | vide (refus aux niveaux `check`, `production`) | — | — | utilisateur | prochain appel | — |
| `project.bundle.macos.team_id` | texte | vide (même refus, contre `LVR-R17`) | 10 caractères | — | projet | build | — |
| `project.bundle.macos.notary.credentials` | table | vide (refus au niveau `production`) | `keychain_profile` ou `api_key_*` | — | utilisateur | prochain appel | — |
| `project.bundle.macos.notary.timeout_s` | entier | 3 600 | 60 à 86 400 | s | projet | prochain appel | — |
| `project.bundle.macos.dmg_format` | choix | `ULFO` | `ULFO`, `UDZO`, `UDRO` | — | projet | build | — |
| `project.bundle.macos.minimum_version` | texte ou `auto` | `auto` (minimum de la cible de Rust) | — | — | projet | build | — |
| `project.bundle.macos.category`, `.game_mode` | texte, booléen | `public.app-category.games` ; vrai | — | — | projet | build | — |
| `project.bundle.macos.extra_entitlements` | liste | vide | clés d'Apple | — | projet | build | — |
| `project.bundle.macos.usage_texts.*` | textes | vides (présents seulement si le module qui les demande est pris) | — | — | projet | build | — |
| `project.bundle.windows.signing.way` | choix | `unset` (DEC-343 : aucun défaut imposé ; refus nommé) | `artifact_signing`, `certificate`, `unset` | — | projet | build | — |
| `project.bundle.windows.signing.dlib_path`, `.metadata_path`, `.cert_sha1` | chemins, texte | vides | — | — | utilisateur | prochain appel | — |
| `project.bundle.windows.signing.timestamp_url` | texte | `http://timestamp.acs.microsoft.com` pour `artifact_signing` (Microsoft Learn) ; vide pour `certificate` | URL | — | projet | prochain appel | — |
| `project.bundle.windows.static_crt` | booléen | vrai (aucun installateur de prérequis) | — | — | projet | build | — |
| `project.bundle.linux.sdk_image`, `.container_tool` | texte, choix | vide ; `podman` | `podman`, `docker` | — | projet | build | — |
| `project.bundle.server.cpu_levels` | liste | `[base]` (l'exploitant connaît sa machine) | `base`, `v2`, `v3`, `v4` | — | projet | build | — |
| `project.bundle.linux.icon_sizes` | liste d'entiers | `[64, 128, 256, 512]` (pari, partie 029, §3.29) | 16 à 1 024 | pixels | projet | build | — |
| `project.bundle.android.keystore`, `.key_alias` | chemin, texte | vides (clé de débogage au niveau `test`) | — | — | utilisateur | prochain appel | — |
| `project.bundle.ios.provisioning_profile` | chemin | vide | — | — | utilisateur | prochain appel | — |
| `project.patch.channels` | liste | `[stable]` | 1 à 16 noms | — | projet | prochain appel | — |
| `project.patch.out_dir` | chemin | `build/channel` | sous le projet | — | projet | prochain appel | — |
| `project.patch.rebase_dead_fraction` | flottant | 0,25 (pari, `bench/delta-livraison`) | 0,01 à 0,95 | part | projet | prochain appel | — |
| `project.patch.max_layers` | entier | 8 (pari, `prep-retardataire`) | 1 à 64 | couches | projet | prochain appel | — |
| `project.patch.extent_reuse` | choix | `by_identity` (DEC-344, analyse partie 028 §3.16.2 ; le conseil confirme) | `by_identity`, `off` (voie V2 : partie neuve complète) | — | projet | prochain appel | — |
| `project.patch.manifest_lifetime_days` | entier | 365 — pari : une livraison au moins par an sur un canal vivant ; à revoir quand un canal réel aura sa cadence publiée ; l'expiration est l'idée du cadre TUF 1.0.37, qui ne donne pas de durée | 1 à 3 650 | jours | projet | prochain appel | — |
| `project.patch.exe_from_versions` | entier | 3 — pari, fixé par `prep-retardataire` (part des joueurs à 1, 2, 3 versions de retard contre la place des correctifs sur le canal) | 0 à 32 | versions | projet | prochain appel | — |
| `project.patch.exe_level` | entier | 19 | 1 à 22 | niveau zstd | projet | prochain appel | — |
| `crash.enabled` | booléen | vrai | — | — | projet | redémarrage | — |
| `crash.skip_under_debugger` | booléen | vrai | — | — | projet | redémarrage | — |
| `crash.context.reserve_bytes` | entier ou `auto` | `auto` = 64 Kio × (fils de l'ordonnanceur + 1) (règle lue sur la machine) | 64 Kio à 64 Mio | octets | plateforme | redémarrage | — |
| `crash.monitor.orphan_timeout_ms` | entier | 10 000 — pari, fixé par `bench/plantage-minidump` (temps de fin d'un jeu tué par le système, plus marge) | 1 000 à 600 000 | ms | projet | redémarrage | — |
| `crash.dump.ip_context_bytes` | entier | 256 — pari, fixé par `bench/plantage-minidump` (taille du dump contre trames lisibles) | 0 à 4 096 | octets | projet | redémarrage | — |
| `crash.fallback.stack_bytes` | entier | 16 384 — pari, fixé par `bench/plantage-minidump` (trames retrouvées par balayage contre taille du tampon) | 1 024 à 262 144 | octets | projet | redémarrage | — |
| `crash.report.log_lines` | entier | 200 — pari, fixé par `bench/plantage-minidump` (taille du rapport) | 0 à 10 000 | lignes | projet | immédiat | — |
| `crash.report.keep` | entier | 10 — pari : place bornée (DEC-131), assez pour un plantage qui se répète ; revu au premier jeu livré | 1 à 1 000 | rapports | projet | immédiat | — |
| `crash.report.delete_after_send` | booléen | vrai | — | — | projet | immédiat | — |
| `crash.send.url` | texte | **vide** (DEC-343 : aucune adresse par défaut) | URL HTTPS ou HTTP | — | projet | build (option `send`) | — |
| `crash.send.headers` | table | vide | — | — | projet | immédiat | — |
| `crash.send.dump_field` | texte | `upload_file_minidump` (forme de Breakpad) | — | — | projet | immédiat | — |
| `crash.send.retries` | entier | 3 — même valeur que la reprise de 017 avant échec nommé est 5 (`io.net.max_retries`) ; 3 suffit pour un envoi hors du jeu (pari, `bench/plantage-minidump`, scénario serveur coupé) | 0 à 10 | essais | projet | immédiat | — |
| `crash.send.server_auto` | booléen | **faux** (l'envoi automatique ne vaut que sur l'hôte `server`, où l'exploitant est l'auteur) | — | — | projet | immédiat | — |
| `crash.hang.recent_commands` | entier | 32 — pari, fixé par `bench/plantage-minidump` | 0 à 32 | commandes | projet | redémarrage | — |
| `crash.hang.write_timeout_ms` | entier | 5 000 — pari, fixé par `bench/plantage-minidump` (scénario `hang`) | 500 à 60 000 | ms | projet | immédiat | — |
| `crash.send.always` | booléen | **faux** ; `writer = player` | — | — | utilisateur | immédiat | — |
| `update.enabled` | booléen | vrai quand le module est pris | — | — | projet | redémarrage | — |
| `update.channel` | texte | `stable` ; `writer = player` | un canal publié | — | utilisateur | prochain `update.run` | — |
| `update.base_url` | texte | vide (le module refuse de lire sans elle) | URL | — | projet | redémarrage | — |
| `update.check_policy` | choix | `on_launch` | `on_launch`, `manual` | — | utilisateur | immédiat | — |
| `update.rollback_after_failed_boots` | entier | 2 — pari : un échec peut venir d'une cause passagère (machine coupée), deux de suite désignent la version ; fixé par `prep-reprise-coupure` | 1 à 10 | lancements | projet | immédiat | — |
| `update.dead_space_max_fraction` | flottant | 0,5 — pari, fixé par `prep-retardataire` (au-delà, le client préfère la base fusionnée si elle existe) | 0,05 à 1 | part | projet | immédiat | — |
| `update.exe_patch.window_log_max` | entier ou `auto` | `auto` = log2 de la taille de l'exécutable arrondie au-dessus, au plus 31 | 10 à 31 | log2 d'octets | projet | immédiat | — |

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| argument du veilleur | `--t3dd-crash-monitor` | format : le binaire et son veilleur doivent s'entendre sans fichier |
| argument de l'envoi | `--t3dd-crash-send` | idem |
| variable de la relance | `T3DD_CPU_LEVEL` | idem ; empêche la boucle de relance |
| format des rapports | `t3dd.crash_report.v1` | format versionné |
| noms des fichiers du dossier des données (`settings.json`, `saves/`, `mods/`, `crash/`…) | §3.40 de la partie 030 | format : les outils et l'auteur les cherchent |

### Dans l'éditeur

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| panneau « Livraison » : cible, sortie (choix obligatoire), niveau, bouton « Produire », progression par étape, annulation, rapport (fichiers, taille par module, avertissements, réglages du joueur, commandes ouvertes) | panneau | `t3dd_editor` | `jeu-livre-editeur` | `project.bundle.run`, `job.status`, `job.cancel`, `project.bundle.describe`, `project.bundle.list` |
| outils présents ou absents sur la machine, par cible | lignes du panneau | `t3dd_editor` | `jeu-livre-editeur` | `project.bundle.target.list` |
| fichiers non classés, avec le bouton qui les classe | lignes du panneau | `t3dd_editor` | `jeu-livre-editeur` | `project.bundle.classify` |
| canal de correctifs : couches, espace mort, taille d'une mise à jour, bouton « Fabriquer le correctif » | panneau (onglet « Correctifs ») | `t3dd_editor` | `jeu-livre-editeur` | `project.patch.describe`, `project.patch.generate`, `project.patch.check` |
| rapports de plantage d'un jeu lancé par « Jouer », lus avec les symboles | panneau (onglet « Plantages ») | `t3dd_editor` | `jeu-livre-editeur` | `crash.report.list`, `project.crash.read` |
| réglages `project.bundle.*`, `project.patch.*` | page « Livraison » de la fenêtre Réglages (DEC-315) | `t3dd_editor` (fenêtre existante) | aucun (la fenêtre lit le registre) | `setting.*` |

Le panneau n'appelle que des commandes de la table du §9 (règle n°3) ; il est écrit avec les composants de
`t3dd_controls` (DEC-265), aucun champ dessiné à la main.

## 10. Stack et dépendances

**Choix entre candidates (DEC-102).**

| Besoin du moteur (et le chantier où il arrive) | Candidate A | Candidate B | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------|-------------|-----------------------------------------------|
| capter un plantage (P7) | `crash-handler` 0.8.1 : macOS, Linux, Android, Windows x86-64 | Crashpad (C++) : interdit | Windows ARM64 : notre crate-frontière (§3.55 de la partie 030) |
| écrire un minidump d'un processus externe (P7) | `minidump-writer` 0.15.0 | DbgHelp du système (Windows seulement) | les deux : A partout où l'auteur l'a écrit, B sous Windows ARM64 |
| canal jeu ↔ veilleur (P7) | `minidumper` 0.11.0 | canal à nous sur `t3dd_process_transport` | A fait déjà le travail avec `minidump-writer` |
| lire un minidump et dérouler une pile (outil) | `minidump`, `minidump-processor`, `breakpad-symbols` 0.28.1 | `symbolic-debuginfo` 13.9.0 (MIT) | A suffit avec des fichiers de Breakpad |
| écrire des fichiers de symboles portables (outil) | `dump_syms` 2.3.9 (MIT/Apache-2.0) | lecture native par plateforme | A : un format commun |
| écrire un zip (APK, AAB, IPA) (outil) | `zip` 9.10.0 (MIT), options sans compression ni chiffrement tiers | notre écrivain | A, avec l'alignement fait par nous dans le champ supplémentaire |
| écrire un tar (outil) | `tar` 0.4.47 (MIT OU Apache-2.0) | notre écrivain | A |
| liste de propriétés d'Apple | notre écrivain (existe dans l'éditeur) | `plist` 1.10.5 (MIT) | A : déjà écrit, aucune dépendance |
| HTTPS (envoi, mise à jour) | le connecteur de 017 (D-2) | — | aucun doublon |
| zstd (correctifs, tar.zst) | `t3dd_zstd_c_bridge` (017) | — | D-11 |

**Licences, sur toute la chaîne, avec les options retenues** (DEC-061 ; lu sur crates.io le 2026-12-18 ; la
chaîne complète se vérifie par `cargo deny` au lot qui ajoute la clé).

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `crash-handler` | 0.8.1 | défaut | MIT OU Apache-2.0 | `crash-context` 0.8.1 (MIT), `libc`, `mach2`, `windows-sys` : à lire au lot | admise sous réserve du lot |
| `minidumper` | 0.11.0 | défaut | MIT OU Apache-2.0 | `minidump-writer`, `parking_lot`, `polling` : à lire au lot | admise sous réserve du lot |
| `minidump-writer` | 0.15.0 | défaut | MIT | `goblin`, `procfs-core`, `nix` (MIT) : à lire au lot | admise sous réserve du lot |
| `minidump`, `minidump-processor`, `breakpad-symbols` | 0.28.1 | sans réseau (`breakpad-symbols` sans option `http`) | MIT | à lire au lot | admise, outil seulement |
| `dump_syms` | 2.3.9 | bibliothèque, sans réseau | MIT/Apache-2.0 | `symbolic`, `object`, `gimli` (MIT OU Apache-2.0) : à lire au lot | admise, outil seulement |
| `zip` | 9.10.0 | `deflate` (pour les fichiers que le format veut compressés), aucune autre | MIT | `flate2` (MIT OU Apache-2.0) | admise sous réserve du lot |
| `tar` | 0.4.47 | défaut | MIT OU Apache-2.0 | `filetime`, `xattr` : à lire au lot | admise sous réserve du lot |
| `windows` | 0.62 (clé de l'espace de travail) | `Win32_System_Diagnostics_Debug`, `Win32_System_Kernel`, `Win32_System_Threading`, `Win32_Storage_FileSystem` | MIT OU Apache-2.0 | dans la liste blanche | admise, dans la crate-frontière |
| `objc2-background-assets` | 0.3.2 | `BADownloadManager`, `BAURLDownload`, `BADownloaderExtension` | Zlib OU Apache-2.0 OU MIT (crates.io, lu le 2026-12-19) | `objc2`, `objc2-foundation` : déjà dans l'espace de travail | admise, dans la crate-frontière |
| Play Core native, Steamworks | versions des plateformes | — | conditions de Google, de Steam (fermées) | — | liées seulement dans la sortie du canal qui les prend, comme les SDK de console ; jamais dans `deny.toml` |
| `apple-codesign` | 0.29.0 | — | **MPL-2.0** | — | **refusée** (DEC-061 ; DEC-343 : outils d'Apple) |
| `pthash` | 0.4.0 | — | **GPL-3.0-or-later** | — | refusée, et inutile (aucune structure d'index neuve) |

Outils externes enveloppés (programmes, non liés, aucune licence à admettre dans `deny.toml`) : outils
d'Apple (`codesign`, `notarytool`, `stapler`, `syspolicy_check`, `hdiutil`, `lipo`, `dsymutil`, `ditto`,
`security`), `signtool` (kit de Windows), `apksigner` et `bundletool` (kit d'Android), `podman` ou `docker`.

### Frontières non Rust

| Crate-frontière demandée | Bibliothèque enveloppée | Recherche sur le web d'une solution sans `unsafe` (sources, date) | Pourquoi aucune piste trouvée ne convient | Appels enveloppés |
|--------------------------|-------------------------|---------------------------------------------------------------------|--------------------------------------------|-------------------|
| `t3dd_crash_bridge` (neuve, toutes plateformes ; lot `jeu-livre-plantage-frontiere` ; sa ligne de `tools/frontieres-autorisees.txt` est **demandée** à l'agent qui conduit, DEC-086) | `crash-handler` 0.8.1 (`make_crash_event`, `CrashHandler::attach`) ; `libc` (`open`, `write`, `sysctl`) ; API de Windows par `windows` 0.62 (filtre d'exception, gestionnaire vectoriel, `MiniDumpWriteDump`, `IsDebuggerPresent`, `CreateFileW`, `WriteFile`, événement nommé) | 2026-12-18 : docs.rs, `crash_handler::make_crash_event` est `pub unsafe fn` (section « Safety » : le rappel tourne dans le contexte du signal) ; `signal-hook` 0.4.6 refuse `SIGSEGV` (docs.rs, `consts::FORBIDDEN`) ; `crash-handler` sans Windows aarch64 (dépôt `EmbarkStudios/crash-handling`) ; `minidump-writer` : `aarch64-pc-windows-msvc` non écrit (README) ; Microsoft Learn, `MiniDumpWriteDump` (autre processus, un seul fil) ; aucune crate sûre qui écrive un fichier ou copie une pile dans le contexte d'un signal | un gestionnaire de signal ou d'exception reçoit un contexte brut et ne peut appeler que des fonctions sûres pour les signaux : la bibliothèque standard n'en offre aucune (elle alloue et verrouille) ; les appels du système qui restent sont marqués `unsafe` par `libc` et `windows` ; la seule crate qui pose le gestionnaire exige elle-même `unsafe` | `install`, `copy_stack`, `write_fallback`, `debugger_attached`, `write_dump` (§4.4) ; rien d'autre |

| `t3dd_steam_bridge` (neuve ; lot `jeu-livre-contenu-additionnel`) | Steamworks, son interface C plate : démarrage, interface des applications (`BIsDlcInstalled`, `InstallDLC`), rappels d'achat | 2026-12-19 : documentation de Steamworks (https://partner.steamgames.com/doc/api/ISteamApps) ; aucune interface de Steam sans appel C | Steam n'offre qu'une bibliothèque native ; tout appel C est `unsafe` | `rights`, `install`, `poll_events` ; rien d'autre |
| `t3dd_android_assets_bridge` (neuve ; lot `jeu-livre-paquets-plateforme`) | Play Core native : fonctions C `AssetPackManager_*` | 2026-12-19 : https://developer.android.com/guide/playcore/asset-delivery ; aucune crate sûre publiée lue | interface C seulement | `request`, `status`, `location` ; rien d'autre |
| `t3dd_apple_assets_bridge` (neuve ; lot `jeu-livre-paquets-plateforme`) | Background Assets par `objc2-background-assets` 0.3.2 (`BADownloadManager`, extension de téléchargement) | 2026-12-19 : crates.io ; documentation d'Apple ; `objc2` marque `unsafe` les messages dont il ne prouve pas les types | appel Objective-C sans garantie de types à la compilation | `schedule`, `status`, `extension_entry` ; rien d'autre |

Crates tierces à `unsafe` interne, admises comme dépendances publiées et testées par leurs auteurs :
`minidump-writer` (lecture de la mémoire d'un autre processus),
`minidumper` (prises). `t3dd_crash` lui-même n'a **aucun** `unsafe`.


## 12. Plan de tests et de mesures

### 12.1 Critères

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-1 build incrémental | une ligne du jeu d'essai changée, puis `project.bundle.run {level: test}` ; et le build de développement | `bench/build-application` | C-1 (< 5 s) pour le build de développement ; rebuild livré sans changement < 5 % du build complet |
| C-2 zéro allocation | le gestionnaire de plantage sous l'allocateur qui compte ; `update` au repos | essais `crash_handler_allocates_nothing`, `idle_shipped_modules_do_no_work` | 0 |
| C-3 zéro compilation de pipeline | compte des pipelines compilés entre le lancement et la première image du jeu d'essai livré | `bench/demarrage-premier-lancement` | 0 |
| C-5 scène immobile | coût au repos des modules `crash` et `update` | essai `idle_shipped_modules_do_no_work` | aucun réveil |
| C-8 couverture de commande | chaque action de ce design a sa commande ; le panneau n'appelle que des commandes | essai de parité de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` sur `t3dd_bundle`, `t3dd_crash`, `t3dd_update` | 100 % |
| C-9 couverture des réglages | chaque réglage du §9 a un essai d'effet | `dev.settings_coverage` | 100 % |

### 12.2 Bancs (fiches au gabarit `docs/regles/gabarits/banc.md`, écrites par le lot `jeu-livre-bancs`)

La machine de mesure est le M2 Max (macOS, Metal) ; ce qu'elle n'exécute pas est conçu sans être mesuré
(DEC-148). Chaque banc publie machine, commande et commit.

| Banc | Ce qu'il mesure | Ce qu'il décide | Seuil ou cible | État |
|------|-----------------|-----------------|----------------|------|
| `bench/build-application` | durée d'un build complet, d'un rebuild sans changement, d'un rebuild après une ligne ; taille du jeu livré avec et sans chaque module (brief) ; taille des deux sorties | défaut de `parallel_steps` ; publication des poids par module | rebuild sans changement < 5 % du complet | macOS mesuré ; autres conçus |
| `bench/demarrage-premier-lancement` | **différent de `bench/demarrage`** que `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` annonce (partie 017 de son dossier : durées de `declare`, `prepare`, `install` dans `p1-simulation`, dans le processus) : ici l'application **livrée** entière, du double-clic à `first_present`, vérification du système comprise ; il lit les repères de D-1 a, mêmes noms que `bench/demarrage` ; mesures : temps du lancement à `first_present` d'une application **téléchargée** (mise en quarantaine), machine neuve ou instantané de machine virtuelle ; paquets 0,1 / 1 / 20 Go ; contenu dans le paquet et hors du paquet ; agrafé ou non ; montage paresseux contre tout monter ; classe « démarrage » brute, LZ4 ou zstd ; relance v3 (Linux, Windows) | profil `direct`, `cook.pack.boot_codec`, plafond de la classe, budget publié | temps : budget à fixer par la mesure ; 0 compilation | macOS mesuré ; Windows, Linux conçus |
| `bench/delta-livraison` | deux versions réelles du jeu d'essai ; octets à télécharger pour 1 asset changé, 1 % des assets, un réordonnancement ; voies : recouvrement par étendue, paquets entiers, grille fixe de 1 Mio sur nos fichiers (boutique simulée), découpage par contenu **à titre d'étalon seulement, jamais livré** ; espace mort ; coût d'une fusion ; taille des correctifs d'exécutable | `rebase_dead_fraction`, `exe_level` | 1 asset de 100 Kio : ≤ 1/4 d'une grille de 1 Mio ; correctif d'exécutable ≤ 15 % (paris) | macOS mesuré |
| `prep-retardataire` (partie du même banc) | joueur en retard de 1, 5, 20 correctifs : octets et temps, parties contre base fusionnée | `max_layers` | — | macOS mesuré |
| `prep-reprise-coupure` (partie du même banc) | coupure forcée à chaque état de `update` ; état final ; temps de reprise | atomicité de l'échange | état ancien ou neuf, jamais mêlé | macOS mesuré |
| `bench/signature-mac` | durée de chaque étape (signature, contrôle local, envoi, attente, agrafage, image disque par format) ; effet de la taille du paquet | `dmg_format` ; durée publiée du niveau `check` | `check` < 60 s pour le jeu d'essai (pari) | macOS mesuré (envoi réel à Apple, compte du mainteneur) |
| `bench/plantage-minidump` | taille et durée d'écriture d'un minidump nettoyé ; mémoire du veilleur ; sortes de §3.50 ; Linux ARM64 (conteneur aarch64 sur la machine de mesure) ; Windows ARM64 | preuve de Linux ARM64 avant livraison ; `ip_context_bytes` | 100 % des sortes ont un rapport ; minidump ≤ 2 Mio (pari) | macOS et Linux ARM64 mesurés ; Windows conçu |
| `prep-pgo-bolt` (**avant P7**, sur le binaire de l'éditeur et les bancs existants de P1 à P3 tant que le jeu d'essai n'existe pas) | trois binaires au profil `game-release` : de base, PGO, PGO + BOLT (Linux) ; temps d'image médian et 99e centile sur `bench/frame-pipeline` et les bancs de rendu, temps jusqu'à la première image, taille du binaire, durée du build ; bruit mesuré par dix passes du binaire de base | défaut de `project.bundle.pgo`, `project.bundle.bolt`, `pgo.min_gain_percent` par plateforme | gain ≥ deux fois le bruit, aucune perte au 99e centile | macOS mesuré (PGO) ; Linux x86-64 par la CI (PGO, BOLT) ; Windows conçu |
| `bench/binaire-sans-trace` | chemins de la machine de build, noms de fonctions du moteur, clés de contenu dans chaque exécutable livré | réglages de `symbols` et des préfixes | 0 | macOS mesuré ; autres sur la CI de leur système |
| `prep-reglages-formats`, `prep-reglages-lecture` | **bancs existants de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`** (`bench/prep-reglages-formats`, `bench/prep-reglages-lecture`), réemployés : poids ajouté au jeu livré, positions des erreurs, clés doublées, lecture ; le scénario « fichier du joueur » que `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.11 annonce reste à ce design-là, aucun banc neuf ici | — | celui de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | existent |

### 12.3 Essais (par lot ; chaque essai vu rouge sur sa faute posée)

| Essai | Lot | Ce qu'il prouve |
|-------|-----|-----------------|
| `plan_refuses_missing_tool_before_any_step` | `jeu-livre-socle-commande` | un outil absent arrête le plan, rien n'est fait |
| `output_has_no_default` | idem | `project.bundle.run` sans `output` est refusé (DEC-113) |
| `unchanged_bundle_reruns_nothing` | idem | toutes les étapes `reused` au second appel |
| `level_change_never_recompiles` | idem | `test` → `check` → `production` : `compile` `reused` |
| `independent_steps_run_in_parallel` | idem | deux étapes indépendantes se chevauchent |
| `bundle_cancel_stops_child_tree` | idem | après `job.cancel`, aucun processus enfant vivant |
| `unclassified_file_is_published_with_named_warning` | idem | DEC-300 point 8 |
| `bundle_writes_no_unread_launch_file` | idem | EX-17 |
| `test_level_runs_the_shipped_binary` | idem | le binaire du niveau `test` porte la marque de la sortie demandée |
| `info_plist_declares_high_resolution`, `editor_takes_facts_from_bundle` | `jeu-livre-fiche-apple` | une seule écriture de la fiche ; EX-14 |
| `rights_follow_taken_modules`, `store_profile_adds_network_client_when_net_is_taken`, `shipped_game_has_no_jit_entitlement_by_default` | idem | droits par module |
| `production_mac_passes_syspolicy_check`, `check_level_refuses_missing_team`, `notary_log_is_always_read` | `jeu-livre-signature-apple` | EX-8 |
| `windows_signing_command_line_per_way`, `windows_signing_way_unset_is_refused`, `windows_manifest_declares_per_monitor_dpi` | `jeu-livre-windows` | Q-15 |
| `linux_archive_signature_verifies`, `desktop_file_is_valid`, `server_target_has_no_window_module`, `server_bundle_has_no_desktop_file` | `jeu-livre-linux` | — |
| `apk_containers_are_stored_and_aligned` | `jeu-livre-mobiles` | alignement sur 16 384 |
| `shipped_binary_has_no_build_paths`, `shipped_binary_has_no_engine_symbol`, `shipped_binary_holds_no_content_key`, `symbols_never_shipped` | `jeu-livre-symboles` | EX-3, EX-4 |
| `crash_report_reads_with_kept_symbols` | idem | EX-12 |
| `relaunch_picks_v3_when_supported` | `jeu-livre-niveaux-cpu` | — |
| `relaunch_never_loops`, `monitor_entered_before_facade` | `jeu-livre-precision-main` | T-BUILD-2 |
| `crash_report_written_for_every_kind`, `crash_handler_allocates_nothing`, `monitor_refuses_wrong_token`, `report_paths_hide_home` | `jeu-livre-plantage` | DEC-300 point 7 |
| `nothing_sent_without_consent`, `no_window_without_url`, `always_is_revocable`, `server_sends_only_with_server_auto` | `jeu-livre-plantage-envoi` | Q-10 |
| `windows_arm64_monitor_writes_dump` | `jeu-livre-plantage-frontiere` | Q-17 |
| `patch_is_byte_identical_twice`, `patch_refers_by_identity_without_offsets`, `patch_off_writes_whole_packages`, `patch_never_rewrites_a_file` | `jeu-livre-correctifs-outil` | DEC-344 |
| `older_manifest_is_refused`, `expired_manifest_is_refused`, `interrupted_update_keeps_old_state`, `failed_boots_roll_back` | `jeu-livre-mise-a-jour` | §3.19 à §3.21 |
| `exe_patch_rebuilds_signed_bytes`, `exe_patch_falls_back_to_full_file` | `jeu-livre-binaire-correctif` | §3.24 |
| `pgo_binary_same_fingerprint`, `pgo_profile_reused_when_sources_unchanged`, `pgo_auto_off_without_published_gain`, `bolt_refused_off_linux`, `symbols_stripped_after_bolt` | `jeu-livre-pgo-bolt` | partie 027, §3.8.1 |
| `addon_without_right_is_not_mounted`, `addon_mounts_without_relaunch`, `addon_reuses_base_extents`, `addon_right_survives_offline_grace`, `addon_signature_checked` | `jeu-livre-contenu-additionnel` | partie 028, §3.22.1 |
| `asset_pack_split_respects_limits`, `pending_container_never_blocks_frame`, `first_chunk_holds_boot_and_first_level` | `jeu-livre-paquets-plateforme` | partie 028, §3.22.2, §3.22.3 |
| `boot_mounts_only_used_containers` | demandé à 017 (D-3), dans son lot | EX-15 |
| `boot_phases_are_published_in_production`, `production_refuses_fact_and_grant` | `jeu-livre-precision-demarrage` | EX-9, EX-5 |
| `boot_record_keeps_last_launches` | `jeu-livre-demarrage` | EX-9 |
| `shipped_game_never_writes_beside_itself`, `data_folder_follows_project_name`, `save_folder_is_under_data_folder` | `jeu-livre-demarrage` (sur `examples/jeu-livre-essai`) | EX-7 |
| `production_game_refuses_unlisted_command`, `player_file_cannot_raise_author_setting` | idem | EX-5 |

**Module au choix** : `disabled_crash_costs_nothing`, `disabled_update_costs_nothing` (aucun fil, aucune
mémoire réservée) ; la taille du jeu livré avec et sans chaque module se publie par
`bench/build-application`.

**Exemple exécutable** : `examples/jeu-livre-essai` (le jeu d'essai des bancs : une scène, trois paquets,
un écran de démarrage) produit par `project.bundle.run` dans la CI macOS, niveau `test`.

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts

| Écart | Coût | Ce qui le lève |
|-------|------|----------------|
| `EX-2` et `EX-6` sont remplacées par DEC-300 (points 1 et 8) | aucun : décision du mainteneur | — |
| Les emplacements des paniques restent sous forme relative (`./crates/…`) dans l'exécutable (EX-3) : les retirer demande `-Z location-detail`, instable | quelques Kio ; aucun chemin de la machine | stabilisation de l'option (suivi Cargo n° 14511, ouvert au 2026-12-18) |
| La mise à jour de notre canal attend le lot `io-telechargement` de 017, donc la lecture du conseil en brevets (DEC-214, DEC-336) | le canal direct livre des archives entières jusque-là | lecture du conseil |
| Windows, Linux, Android, iOS, consoles : conçus sans être mesurés | chiffres absents hors macOS | machines de ces systèmes (DEC-148) |
| Une valeur hors borne ne se ramène pas à la borne : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (validé) la refuse | aucun | — |
| Les paquets hébergés par Apple (`AssetPackManager`) et les achats intégrés récents (StoreKit 2, Google Play Billing) n'ont d'interface qu'en Swift ou en Kotlin ; « tout en Rust » ne permet pas ce code | sur iOS, paquets hébergés par l'auteur seulement (`BADownloadManager`) ; droits d'achat mobiles par le serveur de l'auteur (fichier de droit signé, canal `direct`) | **tranché (DEC-366)** : une couche minuscule en Swift et en Kotlin appelle ces trois services, par une crate-frontière ; le repli reste pour l'auteur qui n'en veut pas |
| BOLT ne lit que l'ELF : aucun réordonnancement sous macOS, Windows, consoles | PGO seule sur ces plateformes | aucun outil public équivalent lu le 2026-12-19 |

### 13.2 Risques

| N° | Risque | Moyen de le lever |
|----|--------|-------------------|
| R-1 | Linux ARM64 : `minidump-writer` « non testé » chez son auteur | `bench/plantage-minidump` avant la première livraison ; sinon rapport texte et repli seuls sur cette cible (écart déclaré), défaut remonté à l'auteur de la crate |
| R-2 | Steam injecte son affichage dans le processus relancé au niveau v3 sous Windows d'une façon non vérifiée | banc sur une machine Windows avec Steam ; `cpu.select = off` en repli |
| R-3 | Translocation de macOS : une application lancée depuis l'image disque ou le dossier de téléchargement ne voit plus `content/` à côté | `bench/demarrage-premier-lancement` couvre ce cas ; la fenêtre « déplacez le dossier entier » ; repli `user_data` par la mise à jour |
| R-4 | L'espace mort des parties de correctif grossit plus vite que prévu | `prep-retardataire` fixe `rebase_dead_fraction` et `max_layers` |
| R-5 | Le magasin d'Apple refuse un jeu dont le contenu est dans `Resources/` au-delà d'une taille | profil `store` non mesuré ; à vérifier à la première soumission au magasin |
| R-6 | Flatpak et MSIX hors boutique non étudiés | étude à part si un canal le demande |
| R-7 | Une boutique traite mal un fichier neuf par livraison (parties additives) | `bench/delta-livraison` simule la grille d'une boutique ; essai réel sur Steam au premier jeu |
| R-8 | Les demandes D-3, D-5, D-6, D-8 à 017 et 018 ne sont pas reprises | les lots qui en dépendent attendent ; l'agent qui conduit tranche (DEC-090) |

### 13.3 Questions pour le mainteneur

Aucune question ouverte. Les trois questions de la première version sont tranchées par DEC-350 :

| Question | Réponse (DEC-350) | Où elle s'applique |
|----------|-------------------|--------------------|
| version de Rust | passer à 1.101 et `trim-paths` au premier lot qui compile un jeu livré | lot `jeu-livre-socle-commande` (`rust-toolchain.toml`, profil `game-release`) ; partie 029, §3.33 |
| Mac Intel | non par défaut : Apple Silicon seul ; Intel sur demande de l'auteur | `project.bundle.macos.architectures = [aarch64]` ; partie 027, §3.9 |
| mods compilés à la volée sur Mac | réglage de l'auteur, éteint par défaut | `mods.execution` (D-9) ; partie 030, §3.43 |

### 13.4 Ce qui n'a pas pu être vérifié

- Aucun chiffre de notre moteur : tous les seuils sont des paris à fixer par les bancs.
- Les dépendances de `crash-handler`, `minidumper`, `minidump-writer`, `dump_syms`, `zip`, `tar` : chaîne à
  lire par `cargo deny` au lot.
- La forme exacte des fonctions de préfixe de la crate `zstd` (D-11) : à lire au lot `io-zstd-c` de 017.
- La portée d'un déplacement du dossier parent sur la translocation de macOS (R-3).
- Les règles du magasin d'Apple sur la taille du contenu dans l'application (R-5).
- PlayStation, Switch : aucune règle publique lue.
- Les brevets : familles, priorités, couverture hors des États-Unis, demande US 2024/0082706 A1 (partie 026,
  §2.7).

## 14. Découpage en lots

Chaque lot vit dans son arbre de travail, sur sa branche (DEC-062). Deux lots ne possèdent jamais le même
fichier. `B/` abrège `crates/t3dd_bundle/`, `C/` abrège `crates/t3dd_crash/`, `U/` abrège
`crates/t3dd_update/`, `W/` abrège `crates/t3dd_crash_bridge/`. **Les coutures** : un lot qui suit
`jeu-livre-socle-commande` n'écrit dans ses fichiers que les lignes nommées dans la colonne « lignes
partagées » de sa ligne, dites à son départ, et rien d'autre.

| Couture | Fichier (possédé par) | Ce qu'un lot y ajoute |
|---------|-----------------------|-----------------------|
| modules de la crate | `B/src/lib.rs` (`jeu-livre-socle-commande`) | la ligne `mod` de son module |
| plateformes | `B/src/platforms.rs` (idem) | une ligne d'enregistrement de sa `BundlePlatform` |
| réglages, commandes, codes | `B/src/settings.rs`, `B/src/commands.rs`, `B/src/codes.rs` (idem) | la ligne `mod` de ses fichiers neufs `B/src/<module>/{settings,commands}.rs` ; une ligne par code |
| manuel | `docs/help/en/tools/shipping.md` (idem) | sa section, sous son titre |

| Lot | Contenu | Fichiers possédés | Lignes partagées | Dépend de | Critère de fin |
|-----|---------|-------------------|------------------|-----------|----------------|
| `jeu-livre-socle-commande` | `t3dd_bundle` : plan, graphe d'étapes, empreintes, travail, événements, étapes `compile` (Cargo, profils, préfixes), `cook` (appel de 018), `stage`, `verify` (règles du livré, marque) ; commandes `project.bundle.run`, `.list`, `.describe`, `.check`, `.clear`, `.classify`, `.target.list` ; réglages communs ; liste des commandes du joueur et code `command.not_open_to_player` ; profil `game-profiling` ; passage de la toolchain à 1.101 et `trim-paths = "object"` au profil `game-release` (DEC-350) | `B/**` sauf les modules des autres lots ; `docs/help/en/tools/shipping.md` | `Cargo.toml` racine (le profil `game-profiling`, trois lignes ; la ligne `trim-paths = "object"` du profil `game-release`) ; `rust-toolchain.toml` (la ligne `channel`, 1.100.0 → 1.101.0, et son commentaire) ; `crates/t3dd_command/src/codes.rs` (une ligne, précision D-15) et le refus à la porte des commandes (précision D-15) ; `crates/t3dd_project/src/shipped_rules.rs` (neuf) et `xtask/src/shipped_build.rs` (l'appel, précision D-10) ; textes des précisions D-10 et D-15 dans `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` ; `tools/crates.tsv` (ligne de `t3dd_bundle` mise à jour) | `registre-cuisson-livraison` (018) | essais du lot, §12.3 ; `tools/check.sh` |
| `jeu-livre-fiche-apple` | `B/src/apple/{facts,entitlements,rights,app}.rs` : fiche d'identité (reprise de l'éditeur), droits par module, `.app`, `lipo` | `B/src/apple/{facts,entitlements,rights,app}.rs` | `crates/t3dd_editor/src/bundle.rs` et `crates/t3dd_editor/build.rs` (la fonction retirée, l'appel à `t3dd_bundle`, le `#[path]`) ; `crates/t3dd_editor/Cargo.toml` (une ligne) | `jeu-livre-socle-commande` | `editor_takes_facts_from_bundle` ; essais du lot |
| `jeu-livre-signature-apple` | enveloppes `codesign`, `notarytool`, `stapler`, `syspolicy_check`, `hdiutil`, `ditto` ; étapes `sign`, `notarize`, `staple`, `archive` sous macOS ; commandes `project.notary.*` | `B/src/apple/{sign,notary,staple,dmg,check}.rs` | coutures | `jeu-livre-fiche-apple` | `production_mac_passes_syspolicy_check` sur la machine de mesure |
| `jeu-livre-windows` | dossier, écrivain de `.res`, `signtool` (deux voies), contrôle | `B/src/windows/**` | coutures | `jeu-livre-socle-commande` | essais du lot (sur la CI Windows) |
| `jeu-livre-linux` | dossier, `.desktop`, conteneur du SDK, `tar.zst`, signature détachée ; cible `server` (demande de `028-reseau`) | `B/src/linux/**` | coutures | `jeu-livre-socle-commande` | essais du lot (CI Linux) |
| `jeu-livre-mobiles` | APK, AAB, IPA, `apksigner`, profils d'iOS | `B/src/{android,ios}/**` | coutures | `jeu-livre-fiche-apple` | essais du lot ; conçu sans être mesuré |
| `jeu-livre-consoles` | trait `BundlePlatform` documenté pour les dépôts privés ; aucune plateforme réelle ici | `B/src/console.rs` | coutures | `jeu-livre-socle-commande` | doc et essai d'une plateforme factice |
| `jeu-livre-symboles` | étape `symbols`, magasin, contrôle des traces, `project.symbol.*`, `project.crash.read` | `B/src/symbols/**`, `B/src/crash_read.rs` | coutures | `jeu-livre-socle-commande` | `bench/binaire-sans-trace` à 0 sur macOS |
| `jeu-livre-niveaux-cpu` | double compilation x86-64 (étape `compile`), copie des deux exécutables, contrôle de la marque de niveau ; la relance au lancement est portée par `jeu-livre-precision-main` | `B/src/cpu_levels.rs` | coutures | `jeu-livre-socle-commande`, `jeu-livre-precision-main` | `relaunch_picks_v3_when_supported` (sur le jeu d'essai, CI Linux) |
| `jeu-livre-plantage` | `t3dd_crash` : module, veilleur, canal, minidump, rapport, repli ; commandes `crash.info`, `crash.report.list`, `.read`, `.clear`, `crash.simulate` | `C/**` sauf `C/src/send/**`, `C/src/consent/**`, `C/src/platform/windows_arm64.rs`, `C/src/boot_record.rs` ; ligne neuve de `tools/crates.tsv` | — | `jeu-livre-precision-main` pour l'essai de bout en bout | essais du lot ; `hang_report_keeps_game_running` ; `bench/plantage-minidump` sur macOS |
| `jeu-livre-plantage-envoi` | accord, fenêtre, envoi en processus à part ; `crash.report.approve`, `.reject` | `C/src/send/**`, `C/src/consent/**` | `C/src/lib.rs` (la ligne `mod`) | `jeu-livre-plantage` ; D-2 tenue | `nothing_sent_without_consent` |
| `jeu-livre-plantage-frontiere` | crate-frontière ; branche aarch64 de `t3dd_crash` | `W/**` ; `C/src/platform/windows_arm64.rs` | `C/src/platform/mod.rs` (une ligne) ; `tools/frontieres-autorisees.txt` (écrit par l'agent qui conduit, DEC-086) | `jeu-livre-plantage` | `windows_arm64_monitor_writes_dump` (CI Windows ARM, sinon conçu) |
| `jeu-livre-correctifs-outil` | `project.patch.generate`, `.check`, `.describe` ; fusion ; dossier du canal | `B/src/patch/**` sauf `exe.rs` | coutures | `jeu-livre-socle-commande` ; D-6, D-8 tenues | `bench/delta-livraison` publié |
| `jeu-livre-binaire-correctif` | correctifs d'exécutable (fabrication et application) | `B/src/patch/exe.rs`, `U/src/exe_patch.rs` | `U/src/lib.rs` (une ligne) | `jeu-livre-correctifs-outil`, `jeu-livre-mise-a-jour` ; D-11 tenue | `exe_patch_rebuilds_signed_bytes` |
| `jeu-livre-mise-a-jour` | `t3dd_update` : états, manifeste, plan, installation par 017, échange, retour ; commandes `update.*` | `U/**` sauf `U/src/exe_patch.rs` ; ligne neuve de `tools/crates.tsv` | — | `jeu-livre-correctifs-outil` ; `io-telechargement` (017, donc le conseil en brevets) ; D-2 tenues | essais du lot ; `prep-reprise-coupure` |
| `jeu-livre-precision-demarrage` | précisions D-1 a et D-1 b au texte de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.7 ; repères de démarrage et `engine.boot.finished` ; refus de `--fact` et `--grant` en production | aucun fichier en propre : tout est ligne partagée | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/006-…` (le texte de la précision, fin de §3.7) ; `crates/t3dd_engine/src/boot/mod.rs`, `crates/t3dd_engine/src/boot/arguments.rs`, `crates/t3dd_engine/src/events.rs` (lignes nommées en partie 026) | `jeu-livre-socle-commande` | `boot_phases_are_published_in_production`, `production_refuses_fact_and_grant` ; conformité du texte |
| `jeu-livre-precision-main` | précisions D-1 c et D-16 au texte de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6 ; relance au niveau x86-64-v3 ; appel du veilleur dans le `main` généré | `crates/t3dd_engine/src/boot/cpu_relaunch.rs` (neuf, sous la propriété de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/005-…` (§3.6, texte de la précision) ; `crates/t3dd_engine/src/boot/mod.rs` (la ligne `mod`) ; `crates/t3dd_project/src/generate.rs` (deux appels) | `jeu-livre-plantage` | `relaunch_never_loops` ; `monitor_entered_before_facade` |
| `jeu-livre-demarrage` | écriture de `boot.json` à partir de l'événement `engine.boot.finished` ; essais du dossier des données | `C/src/boot_record.rs`, `C/tests/boot_record.rs` | `C/src/lib.rs` (la ligne `mod`) | `jeu-livre-plantage`, `jeu-livre-precision-demarrage` | `boot_record_keeps_last_launches`, `data_folder_follows_project_name` |
| `jeu-livre-editeur` | panneau « Livraison », onglets « Correctifs » et « Plantages » | `crates/t3dd_editor/src/shipping_panel.rs` et `crates/t3dd_editor/src/shipping_panel/**` (neufs) | `crates/t3dd_editor/src/panels.rs` (une ligne d'enregistrement du panneau) ; `crates/t3dd_editor/src/lib.rs` (la ligne `mod`) | `jeu-livre-socle-commande`, `jeu-livre-symboles` | essai : chaque action du panneau est une commande |
| `jeu-livre-pgo-bolt` | étapes `profile_guided` et `layout_optimize`, profils rangés, règle `auto` (partie 027, §3.8.1) | `B/src/pgo/**` | coutures | `jeu-livre-socle-commande` ; résultats de `prep-pgo-bolt` | essais du lot ; `prep-pgo-bolt` publié |
| `jeu-livre-contenu-additionnel` | `project.addon.*` ; module `addon` de `t3dd_update`, trait `EntitlementSource`, sources `direct` et `steam` ; commandes `addon.*` | `B/src/addon/**`, `U/src/addon/**`, `crates/t3dd_steam_bridge/**` (neuve ; sa ligne de `tools/frontieres-autorisees.txt` demandée à l'agent qui conduit, DEC-086) | `U/src/lib.rs` (la ligne `mod`) ; `tools/crates.tsv` (une ligne) | `jeu-livre-mise-a-jour` ; D-17, D-18 tenues | essais du lot |
| `jeu-livre-paquets-plateforme` | découpe en paquets d'Android et d'Apple, carte des morceaux des consoles, demandes à la plateforme, `update.pack.request` | `B/src/packs/**`, `U/src/packs/**`, `crates/t3dd_android_assets_bridge/**`, `crates/t3dd_apple_assets_bridge/**` (neuves ; lignes de `tools/frontieres-autorisees.txt` demandées à l'agent qui conduit) | `U/src/lib.rs` (la ligne `mod`) ; `tools/crates.tsv` (deux lignes) | `jeu-livre-mobiles`, `jeu-livre-mise-a-jour` ; D-19 tenue | essais du lot ; conçu sans être mesuré sur téléphone et console |
| `jeu-livre-bancs` | fiches et programmes des bancs du §12.2 ; `examples/jeu-livre-essai` | `bench/build-application/**`, `bench/demarrage-premier-lancement/**`, `bench/delta-livraison/**`, `bench/signature-mac/**`, `bench/plantage-minidump/**`, `bench/binaire-sans-trace/**`, `bench/prep-pgo-bolt/**`, `examples/jeu-livre-essai/**` | `Cargo.toml` racine (liste `members` : une entrée par banc et une pour l'exemple, comme `bench/shared` et `examples/p1-simulation`) | les lots qu'il mesure | bancs publiés avec machine, commande, commit |

Chaque lot passe par la relecture complète, puis la conformité, avant la fusion (DEC-078, DEC-243).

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
| **Appareil du lancement rapide** | choisir l'appareil sur lequel lancer d'un clic | cette machine | personne | oui | tout | spec 023 (issue 333) |

### Essai du jeu dans l'éditeur

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Paquet avant le lancement** | mettre les contenus en paquet avant un essai sur appareil | non | personne | oui | tout | spec 023 (issue 335) |

### Journal, console et rapports de panne

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Droit d'être contacté** | demander si l'équipe peut répondre | demander | projet, personne | oui | tout | (issue 336) |
| **Nom et texte de la fenêtre de panne** | choisir le nom du studio et le texte | nom du projet | projet | oui | tout | (issue 336) |
| **Dossier des symboles** | choisir où vont les symboles qui rendent un rapport lisible | dossier du projet | projet | oui | tout | spec 023 (issue 336) |

### Projet, départ et fenêtre du jeu

**But (issue 338), à prouver par un essai** : Chaque projet dit son nom, sa première scène et sa fenêtre. Le joueur garde le dernier mot sur l'écran, la cadence et la qualité.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Description et adresse du site** | écrire un texte et une adresse | vides | projet | oui | tout | (issue 338) |
| **Studio** | écrire le nom du studio et son nom de signature | vide | projet | oui | tout | spec 023 (issue 338) |
| **Mentions légales** | écrire droits, licence, vie privée et contact | vides | projet | oui | tout | spec 023 (issue 338) |
| **Titre avec informations d'essai** | ajouter version et carte graphique au titre des versions d'essai | oui | projet | oui | tout | (issue 338) |
| **Image de départ** | choisir l'image montrée pendant le lancement | logo du projet | projet, plateforme | oui | tout | (issue 338) |
| **Films de départ** | choisir les films, leur ordre et s'ils se passent | aucun | projet | oui | tout | (issue 338) |
| **Fin des films attendue** | attendre la fin d'un film même si la scène est prête | non | projet | oui | tout | (issue 338) |
| **Place et mémoire du film de départ** | choisir sa place à l'écran et son mode de lecture | plein écran | projet | oui | tout | (issue 338) |
| **Demande d'avis au premier départ** | choisir quand demander le droit d'envoyer des avis | au premier usage | projet | oui | tout | (issue 338) |
| **Dossier des captures** | choisir le dossier et le format des captures du joueur | images de la personne | projet, personne | oui | tout | (issue 338) |
| **Réglages reçus après la vente** | charger des réglages depuis une adresse au départ | non | projet | oui | tout | spec 023 (issue 338) |
| **Optimisation du code livré** | choisir vitesse, taille, optimisation à l'édition de liens et guidage par mesures | vitesse | projet, plateforme | oui | code présent selon l'issue ; tout le réglage : profils de Cargo du projet, sans réglage déclaré | spec 023, 001 (issue 338) |
| **Appareils réservés** | empêcher deux programmes d'employer le même appareil | oui | personne | oui | tout | (issue 338) |

### Options de lancement

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Images de départ sautées** | passer le logo et le chargement | non | personne | non : lu au lancement | tout | (issue 340) |
| **Envoi de mesures au lancement** | éteindre l'envoi, ou l'essayer | éteint | personne | non : lu au lancement | tout | (issue 340) |
| **Lecture des paquets** | lire les fichiers libres d'abord, ou choisir les paquets | paquets | personne | non : lu au lancement | tout | spec 023 (issue 340) |
| **Contenus téléchargés pendant le jeu** | choisir cache, taille et source d'essai | éteints | personne | non : lu au lancement | tout | spec 023 (issue 340) |
| **Compression d'un paquet au lancement** | choisir format, force, taille des blocs et gain minimal | auto | personne | non : lu au lancement | tout | spec 023 (issue 340) |
| **Correctif d'un paquet** | comparer deux versions et écrire seulement la différence | aucun | personne | non : lu au lancement | tout | spec 023 (issue 340) |
| **Chiffrement et signature d'un paquet au lancement** | choisir clés, liste et contenu chiffrés | aucun | personne | non : lu au lancement | tout | spec 023 (issue 340) |
| **Ordre dans un paquet** | choisir l'ordre des fichiers et leur alignement | ordre appris | personne | non : lu au lancement | tout | spec 023 (issue 340) |
| **Lire et contrôler un paquet** | lister, extraire, contrôler et mesurer | à la demande | personne | non : lu au lancement | tout | spec 023 (issue 340) |
| **Fichiers mis dans un paquet** | choisir fichiers, filtre et contenus facultatifs | tout | personne | non : lu au lancement | tout | spec 023 (issue 340) |
| **Travail et sortie d'un paquet** | choisir mémoire, nombre de travaux et dossier du résultat | auto | personne | non : lu au lancement | tout | spec 023 (issue 340) |
| **Contenus ajoutés après la vente** | préparer seulement un ajout du jeu | aucun | personne | non : lu au lancement | tout | spec 023 (issue 340) |
| **Installer sur un appareil** | choisir appareil, installation et retrait | aucun | personne | non : lu au lancement | tout | spec 023 (issue 340) |
| **Bac à sable du système** | lancer le programme avec moins de droits | non | personne | non : lu au lancement | tout | (issue 340) |
| **Clés données au lancement** | donner une clé par un fichier ou l'environnement, jamais en clair | aucune | personne | non : lu au lancement | tout | spec 023 (issue 340) |

### Interface du jeu, sous-titres et langues

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Langues livrées** | choisir les langues et leur préparation | langue du projet | projet | oui | tout | spec 023 (issue 346) |
| **Contenu réservé aux adultes** | permettre les textes réservés aux adultes | non | projet, personne | oui | tout | (issue 346) |

### Monde ouvert et chargement des scènes

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Morceaux d'un paquet** | choisir si une scène garde son paquet | oui | projet | oui | tout | spec 023 (issue 351) |

### Réseau et sécurité

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Programme avec moins de droits** | empêcher le jeu de lancer un autre programme | non | projet, plateforme | oui | tout | (issue 353) |

### Services en ligne et vie privée

**But (issue 354), à prouver par un essai** : Le projet choisit ses services en ligne, un par un. Aucune donnée ne part sans un accord clair.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Succès et classements** | lier chaque succès et classement du jeu à la boutique | aucun | projet, plateforme | oui | tout | (issue 354) |
| **Achats dans le jeu** | permettre et choisir contrôle et pays refusés | non | projet, plateforme | oui | tout | (issue 354) |
| **Sauvegarde en ligne** | copier les sauvegardes et choisir la règle de conflit | non | projet, plateforme | oui | tout | (issue 354) |
| **Publicités** | choisir le service et ses numéros | aucune | projet, plateforme | oui | tout | (issue 354) |
| **Avis reçus du réseau** | permettre les avis envoyés au joueur | non | projet, plateforme | oui | tout | (issue 354) |
| **Temps de jeu limité** | prévenir après une durée | non | projet, plateforme | oui | tout | (issue 354) |
| **Lien qui ouvre le jeu** | choisir les adresses qui ouvrent le jeu | aucune | projet, plateforme | oui | tout | (issue 354) |
| **Recherche d'une mise à jour** | choisir quand chercher et quoi faire | au départ | projet | oui | tout | spec 023 (issue 354) |
| **Vitesse de téléchargement** | choisir nombre de demandes, bornes et baisse sur une ligne lente | auto | projet, personne | oui | tout | spec 023 (issue 354) |
| **Reprise d'un téléchargement** | choisir combien de fois réessayer, et l'attente | 6 | projet | oui | tout | spec 023 (issue 354) |
| **Mémoire et disque d'un téléchargement** | borner mémoire, écriture et réserve sur disque | auto | projet | oui | tout | spec 023 (issue 354) |
| **Contrôle des fichiers reçus** | choisir le nombre de contrôles et les prérequis | auto | projet | oui | tout | spec 023 (issue 354) |
| **Adresse et dossiers des parts** | choisir serveur, dossier reçu, réserve et dossier final | aucun | projet | oui | tout | spec 023 (issue 354) |
| **Suivi des téléchargements** | garder l'avancement et les durées | oui | projet | oui | tout | spec 023 (issue 354) |
| **Parts du jeu** | choisir ce que contient chaque part, son ordre et sa source | une part | projet | oui | tout | spec 023 (issue 354) |
| **Contenus ajoutés montés** | monter tout seuls les ajouts du jeu | oui | projet, plateforme | oui | tout | spec 023 (issue 354) |
| **Texte des avis de téléchargement** | écrire le texte de chaque état | livré | projet | oui | tout | (issue 354) |
| **Mesures d'usage** | permettre l'envoi, montrer ce qui part | non | personne | oui | tout | spec 023 (issue 354) |
| **Service de mesures** | choisir le service, pour essai et pour vente | aucun | projet | oui | tout | (issue 354) |
| **Numéro publicitaire** | lire ce numéro | non | projet, plateforme | oui | tout | (issue 354) |
| **Ancien identifiant accepté** | reconnaître un compte créé avant un changement de service | oui | projet | oui | tout | (issue 354) |
| **Contenus reçus en jouant, valeurs avancées** | choisir cache, reprises et débit | auto | projet, plateforme | oui | tout | spec 023 (issue 354) |

### Contenus préparés et jeu livré

**But (issue 358), à prouver par un essai** : Un jeu se prépare et se livre avec les mêmes choix à chaque fois. La fenêtre et la ligne de commande donnent le même résultat.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Scènes livrées** | choisir les scènes, ou tout le projet | scènes liées au départ | projet | oui | tout | spec 023 (issue 358) |
| **Dossiers toujours ou jamais livrés** | choisir ces dossiers | aucun | projet | oui | tout | spec 023 (issue 358) |
| **Fichiers ajoutés sans changement** | choisir ceux du jeu et du serveur, dans ou hors du paquet | aucun | projet | oui | tout | spec 023 (issue 358) |
| **Contenus de l'éditeur retirés** | ne pas livrer ce qui sert à l'éditeur | oui | projet | oui | tout | spec 023 (issue 358) |
| **Classes et modules retirés du serveur ou du joueur** | choisir ce que chacun n'emporte pas | aucun | projet | oui | tout | spec 023 (issue 358) |
| **Langues livrées et textes communs** | choisir les langues et leur paquet | langue du projet | projet | oui | tout | spec 023, 018 (issue 358) |
| **Prérequis du système** | ajouter leur installateur ou les fichiers seuls | installateur | projet, plateforme | oui | tout | spec 023 (issue 358) |
| **Sorte de version** | choisir essai, contrôle ou vente | essai | projet | oui | tout | spec 023, 014 (issue 358) |
| **Outils de diagnostic dans le jeu vendu** | permettre partage de fichiers et image à distance | non | projet | oui | tout | spec 023 (issue 358) |
| **Symboles de débogage** | livrer, garder à part ou retirer | gardés à part | projet | oui | tout | spec 023 (issue 358) |
| **Plateformes visées** | choisir systèmes, processeurs et consoles | cette machine | projet | oui | tout | spec 023 (issue 358) |
| **Cible construite** | choisir jeu, serveur, éditeur ou deux ensemble | jeu | projet | oui | tout | spec 023 (issue 358) |
| **Version de référence** | garder une version pour préparer un correctif | oui à la vente | projet | oui | tout | spec 023 (issue 358) |
| **Contenu ajouté après la vente préparé** | choisir nom, contenu et dossier de l'ajout | aucun | projet | oui | tout | spec 023 (issue 358) |
| **Travail avant et après la construction** | lancer une commande avant ou après | aucune | projet | oui | tout | spec 023 (issue 358) |
| **Même résultat deux fois** | obtenir deux paquets identiques | oui | projet | oui | tout | spec 023 (issue 358) |
| **Signature du jeu** | choisir l'identité, à la main ou automatique | aucune | projet, personne | oui | tout | spec 023 (issue 358) |
| **Envoi à la boutique** | choisir le compte, avec sa clé hors du projet | aucun | personne | oui | tout | (issue 358) |
| **Identité du jeu sur le système** `project.bundle.identity.data_folder` | choisir nom, identifiant, famille et droits | nom du projet | projet, plateforme | oui | tout | spec 023 (issue 358) |
| **Contenus en paquets** | ranger les contenus en paquets, ou en fichiers libres | paquets | projet | oui | tout | spec 023 (issue 358) |
| **Paquets découpés** | choisir taille, règle et dépendances | un paquet | projet | oui | tout | spec 023, 018 (issue 358) |
| **Compression** | choisir format, force et exceptions | forte à la vente | projet | oui | tout | spec 023, 018 (issue 358) |
| **Ordre des fichiers** `project.bundle.console.chunk_order` | ranger les fichiers dans l'ordre de lecture | appris en jouant | projet | oui | tout | spec 023 (issue 358) |
| **Chiffrement des paquets** | choisir ce qui est chiffré : liste, réglages ou tout | rien | projet | oui | tout | spec 023, 018 (issue 358) |
| **Clés des paquets** | créer et garder les clés hors du projet public | coffre du système | personne | oui | tout | spec 023 (issue 358) |
| **Contenus chargés depuis le réseau** | choisir adresses, cache et index | éteint | projet | oui | tout | spec 023 (issue 358) |
| **Dossiers du résultat** | choisir dossier de travail, de sortie et d'archive | dossier du projet | personne | oui | tout | spec 023 (issue 358) |
| **Profils de livraison** | enregistrer, nommer et partager un ensemble de choix | un profil | personne, projet | oui | tout | spec 023, 018 (issue 358) |
| **Installer et lancer** | choisir appareils, scène, options et journal | cet appareil | personne | oui | tout | spec 023, 365 (issue 358) |
| **Commandes de livraison complètes** | donner des options libres à chaque étape | aucune | personne | oui | tout | spec 023 (issue 358) |
| **Étapes choisies** | construire, préparer, ranger, emballer ou envoyer | toutes | personne | oui | tout | spec 023, 018 (issue 358) |
| **Fenêtre de texte d'une version d'essai** | choisir sa taille et sa place | gardées | personne | oui | tout | (issue 358) |
| **Compilateur** | choisir le compilateur du système | détecté | plateforme | oui | tout | spec 023 (issue 358) |
| **Lecture des paquets dans le jeu, valeurs avancées** | choisir réserve, taille des lectures et fils | auto | projet, plateforme | oui | tout | spec 023 (issue 358) |

### Téléphones, consoles et ordinateurs

**But (issue 359), à prouver par un essai** : Chaque plateforme a ses règles de boutique, d'écran et de droits. Le projet demande seulement les droits qu'il emploie.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Plus vieille version permise** | choisir la version minimale, visée et conseillée | celle de la boutique | projet, plateforme | oui | tout | (issue 359) |
| **Appareils visés** | choisir téléphone, tablette ou casque | tous | projet, plateforme | oui | tout | (issue 359) |
| **Processeurs visés** | choisir les processeurs livrés | 64 bits | projet, plateforme | oui | tout | (issue 359) |
| **Outils du système** | choisir leurs dossiers et leur version | détectés | personne | oui | tout | spec 023 (issue 359) |
| **Version sur la boutique** `project.bundle.version` | choisir numéro, nom de version et écart par processeur | celle du projet | projet, plateforme | oui | tout | spec 023 (issue 359) |
| **Contenu du paquet d'une console** | choisir morceaux, langues et ajouts | tout | projet, plateforme | oui | tout | spec 023 (issue 359) |
| **Couleurs de la tuile du jeu** | choisir fond et texte | charte du jeu | projet, plateforme | oui | tout | (issue 359) |
| **Nom et identifiant sur la boutique** `project.bundle.identity.publisher` | choisir nom, identifiant et éditeur | ceux du projet | projet, plateforme | oui | tout | spec 023 (issue 359) |
| **Numéros de service d'une console** | donner les numéros reçus de la boutique | aucun | projet, plateforme | oui | tout | (issue 359) |
| **Clé et profil de signature** | choisir clé et équipe, avec les secrets hors du projet | aucun | personne | oui | tout | spec 023 (issue 359) |
| **Fiches ajoutées au jeu** | ajouter lignes et droits aux fiches du système | aucune | projet, plateforme | oui | tout | (issue 359) |
| **Chiffrement déclaré** | répondre à la question de la boutique sur le chiffrement | non soumis | projet, plateforme | oui | tout | (issue 359) |
| **Âge du public** | déclarer enfants, adolescents et contenu | tout public | projet, plateforme | oui | tout | (issue 359) |
| **Paquet de boutique découpé** | couper par langue, écran et processeur | oui | projet, plateforme | oui | tout | spec 023 (issue 359) |
| **Gros contenus d'un téléphone** | ranger dans le jeu, à part, ou en plusieurs parts | dans le jeu | projet, plateforme | oui | tout | spec 023 (issue 359) |
| **Installation propre à une boutique** | choisir actions, dépendances et paquet automatique | auto | projet, plateforme | oui | tout | (issue 359) |
| **Micro et caméra** | demander le droit au premier usage | non demandés | projet, plateforme | oui | tout | (issue 359) |
| **Position** | demander la position, précise ou large, avec un texte | non demandée | projet, plateforme | oui | tout | (issue 359) |
| **Mouvement du téléphone** | lire les capteurs de mouvement | non | projet, plateforme | oui | tout | (issue 359) |
| **Fichiers du jeu visibles** | montrer les fichiers dans les outils du téléphone | non | projet, plateforme | oui | tout | (issue 359) |
| **Travail quand le jeu est caché** | permettre lecture en fond et avis gardés | non | projet, plateforme | oui | tout | (issue 359) |
| **Taille du programme** | choisir compression, symboles et retrait de l'inutile | petit à la vente | projet, plateforme | oui | tout | spec 023 (issue 359) |
| **Construire sur une autre machine** | choisir machine, compte et clé | aucune | personne | oui | tout | spec 023 (issue 359) |
| **Fichiers envoyés au téléphone** | choisir câble ou réseau, et compresser | câble | personne | oui | tout | (issue 359) |
| **Page web sur téléphone** | choisir taille et mémoire de page | auto | plateforme | oui | tout | (issue 359) |
| **Vidéo et caméra du téléphone** | choisir le nombre d'images gardées | 3 | projet, plateforme | oui | tout | (issue 359) |
| **Téléphone Android, valeurs avancées** | choisir mémoire, chaleur, fils et services | auto | projet, plateforme | oui | tout | (issue 359) |
| **Téléphone et ordinateur Apple, valeurs avancées** | choisir fenêtre, cadence, mémoire et services | auto | projet, plateforme | oui | tout | (issue 359) |
| **Windows, Linux et consoles, valeurs avancées** | choisir fenêtre, entrées et services | auto | projet, plateforme | oui | tout | (issue 359) |

### Construction du code du jeu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Force d'optimisation du code** | choisir vitesse, taille, ou aucun gain, par module | vitesse à la vente | projet | oui | tout | spec 023 (issue 365) |
| **Optimisation apprise en jouant** | mesurer une partie, puis construire d'après elle | éteinte | projet | oui | tout | spec 023 (issue 365) |
| **Jeu d'instructions visé** | choisir le plus vieux processeur accepté | large | projet, plateforme | oui | tout | spec 023 (issue 365) |
| **Symboles du code** | choisir complets, lignes seules ou aucun, par module | lignes seules | projet, personne | oui | tout | spec 023 (issue 365) |
| **Fiche du programme** | choisir société, produit, icône, mentions et taille de pile | ceux du projet | projet, plateforme | oui | tout | spec 023 (issue 365) |
| **Système visé par la construction** | choisir version du système et outils du fabricant | détectés | projet, plateforme | oui | tout | spec 023 (issue 365) |
| **Même programme deux fois** | obtenir les mêmes octets à chaque construction | oui à la vente | projet | oui | tout | spec 023 (issue 365) |
