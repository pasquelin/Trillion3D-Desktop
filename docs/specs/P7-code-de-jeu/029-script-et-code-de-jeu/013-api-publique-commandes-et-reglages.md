# code de jeu — 4. API publique ; 9. Surface de commande ; Réglages ; Dans l'éditeur
Index : [code de jeu](006-code-de-jeu-sommaire-et-validation.md)

## 4. API publique

Esquisses de signatures. **Aucun générique dans une API publique entre crates** (D14), sauf un : le
paramètre de système `PlayerScoped<'_, T>`. Sa justification : c'est la forme exacte des paramètres de
`t3dd_ecs` admis par son design validé (`ResourceRead<'_, T>`, `ResourceWrite<'_, T>`, `EventInbox<'_, E>`,
`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.9) ; il est monomorphisé dans la crate du jeu, une seule fois par type de service ; une forme
sans générique demanderait une lecture par la réflexion à chaque accès, sur le chemin chaud (D4, D5). Les
minuteries et les reprises, elles, **n'ont aucun générique** : leur charge est un bloc de 16 octets
(`ResumeBytes`) adressé par un `ResumeId` ; la macro `resume_key!`, développée **dans la crate du jeu**,
écrit pour chaque sorte une constante et ses fonctions `encode` et `decode` typées : le typage reste à la
compilation, sans générique entre crates. Les erreurs sont des valeurs avec leur code
(`t3dd_base::error_codes!`).

### 4.1 `t3dd_game` (module `game`)

```rust
// Minuteries de pas (partie 008, §3.5)
pub struct GameTimer { slot: u32, generation: u32 }                // stale handles are harmless
pub enum CatchUp { Each, Once }
pub struct ResumeBytes(pub [u8; 16]);                              // the payload, written by the kind's encode
pub struct StepTimerSpec { pub resume: ResumeId, pub entity: Option<EntityHandle>,
    pub payload: ResumeBytes, pub period_steps: u32, pub catch_up: CatchUp }
pub struct StepTimers<'w> { /* SystemNeed: writes GameTimerTable through the deferred writer */ }
impl StepTimers<'_> {
    pub fn after(&mut self, steps: u32, spec: StepTimerSpec) -> Result<GameTimer, GameError>;
    pub fn after_duration(&mut self, ns: u64, spec: StepTimerSpec) -> Result<GameTimer, GameError>;
    pub fn cancel(&mut self, timer: GameTimer) -> bool;
    pub fn cancel_entity(&mut self, entity: EntityHandle) -> u32;
    pub fn pause_entity(&mut self, entity: EntityHandle);
    pub fn resume_entity(&mut self, entity: EntityHandle);
}
// Reprises (partie 008, §3.6)
pub struct ResumeId(u16);                                           // rank given at the freeze
pub struct ResumeDecl { pub name: &'static str, pub payload: &'static TypeDesc }  // payload checked ≤ 16 bytes
pub struct ResumeKey { pub decl: &'static ResumeDecl }              // resolved to its ResumeId at the freeze
#[macro_export] macro_rules! resume_key { /* ($NAME:ident : $P:ty = "stable.name"): expands in the game crate
    to a ResumeKey constant and to `encode(&P) -> ResumeBytes`, `decode(&ResumeBytes) -> P`, checked ≤ 16 */ }
pub struct Resumed { pub resume: ResumeId, pub entity: Option<EntityHandle>, pub payload: ResumeBytes,
    pub count: u32, pub timer: GameTimer }
pub struct Resumes<'w> { /* SystemNeed: EventInbox<'w, ResumeFired>; the kinds read are declared at build */ }
impl Resumes<'_> { pub fn of(&mut self, key: &ResumeKey) -> impl Iterator<Item = Resumed> + '_; }
// Modèles d'objets (partie 008, §3.7)
pub struct ModelRef(AssetRef);
pub struct ModelSpawner<'w> { /* SystemNeed: deferred writer + model table */ }
impl ModelSpawner<'_> {
    pub fn create(&mut self, model: &ModelRef, variant: Option<NameKey>, at: Placement) -> Result<PendingInstance<'_>, GameError>;
}
pub struct PendingInstance<'a> { /* creation batch rows */ }
impl PendingInstance<'_> { pub fn set(&mut self, origin: StableId, value: &dyn Reflect) -> Result<(), GameError>; }
#[derive(Component)] pub struct ConstructionDepth(pub u8);
// Travaux longs (partie 008, §3.10)
pub struct GameJobDecl { pub name: &'static str, pub run: fn(&JobInput) -> Result<JobOutput, GameError>,
    pub result_command: CommandRef }
pub struct GameJobHandle { slot: u32, generation: u32 }
pub struct GameJobs<'w> { /* SystemNeed */ }
impl GameJobs<'_> { pub fn spawn(&mut self, decl: &'static GameJobDecl, input: JobInput) -> Result<GameJobHandle, GameError>; }
// Services par joueur (partie 008, §3.11)
pub struct PlayerScoped<'w, T> { /* SystemNeed over a predicted resource: one T per player place (generic: see above) */ }
impl<T: Reflected + Default> PlayerScoped<'_, T> {
    pub fn get(&self, player: PlayerId) -> Option<&T>;
    pub fn get_mut(&mut self, player: PlayerId) -> Option<&mut T>;
}
// Conditions (partie 008, §3.13)
pub struct ConditionSourceDecl { pub name: &'static str, pub kind: ValueKind,
    pub read: fn(&ConditionView<'_>, EntityHandle, u32) -> ConditionValue }
pub struct PredicateDecl { pub name: &'static str, pub eval: fn(&ConditionView<'_>, EntityHandle) -> bool }
pub struct ConditionProgram { /* flat postfix ops, resolved ranks; built off-frame */ }
impl ConditionProgram {
    pub fn compile(tree: &ConditionTree, catalog: &ConditionCatalog, limits: &ConditionLimits) -> Result<ConditionProgram, ConditionError>;
    pub fn eval(&self, view: &ConditionView<'_>, subject: EntityHandle) -> bool;   // no allocation
}
// Mémoire d'intention (partie 008, §3.13)
#[derive(Component)] pub struct IntentMemory { /* game.intent.memory_slots × (command, step, value) */ }
impl IntentMemory {
    pub fn remember(&mut self, command: CommandRef, step: TickIndex, value: InputValue);
    pub fn within(&self, command: CommandRef, now: TickIndex, steps: u32) -> Option<InputValue>;
    pub fn consume(&mut self, command: CommandRef);
}
// Sentinelle (partie 009, §3.22)
pub struct SystemWatch { /* reads Scheduler::watch_slots, armed host timer while steps run */ }
pub enum WatchStage { Warned, Suspended, Stopping }
// Catalogue de l'API de jeu (partie 008, §3.4)
pub struct GameApiCatalog { /* view over registries; written by game.api.export */ }
impl GameApiCatalog { pub fn build(commands: &CommandCatalog, types: &FrozenTypes, settings: &SettingRegistry) -> GameApiCatalog;
    pub fn to_json(&self, out: &mut Vec<u8>); pub fn fingerprint(&self) -> ContentHash; }
pub static MODULE: ModuleDecl;   // `game`
```

### 4.2 `t3dd_hot_reload` (module `code_reload`, marque `development`)

```rust
pub struct CodeReloader { /* implements t3dd_frame::service::CodeSwap */ }
impl CodeSwap for CodeReloader {
    fn has_pending(&self) -> bool;
    fn swap(&mut self, ctx: &mut ServiceContext<'_>) -> Result<Option<SwapReport>, FrameError>;
}
pub enum ReloadPath { Patch, Restart, Refused }
pub struct ReloadReport { pub path: ReloadPath, pub stages_ns: [u64; 6], pub types_added: u32,
    pub systems_added: u32, pub systems_removed: u32, pub layout_changed: Option<NameKey> }
pub struct RestartSnapshot { /* saved fields in t3dd.save.v1, step, players, bindings, active camera */ }
impl RestartSnapshot {
    pub fn capture(world: &World, types: &FrozenTypes, out: &mut Vec<u8>) -> Result<(), GameError>;
    pub fn restore(bytes: &[u8], world: &mut World, migrations: &MigrationRegistry) -> Result<(), GameError>;
}
pub fn generate_dev_host(project: &ProjectPaths, out: &Path) -> Result<(), ReloadError>;   // tool side
pub static MODULE: ModuleDecl;   // `code_reload`
```

### 4.3 `t3dd_wasm_host` (module `mods`) et `t3dd_mod_guest`

```rust
pub struct IsolatedRuntime { /* wasmtime Engine (Cranelift or Pulley; components, fuel, epoch, NaN, SIMD, CoW, allocator)
    and wasmi Engine (fuel only; core module taken out of the component, reduced canonical ABI), cache */ }
impl IsolatedRuntime {
    pub fn new(settings: &IsolationSettings, facts: &MachineFacts) -> Result<IsolatedRuntime, ModError>;
    pub fn validate(&self, bytes: &[u8], world_name: &str, caps: &ModCaps) -> Result<ValidatedModule, ModError>;
    pub fn prepare(&self, module: ValidatedModule) -> Result<PreparedMod, ModError>; // compile or interpret; cache
}
pub struct ModManifest { pub name: String, pub version: String, pub author: String,
    pub interface: ExtensionApiRange, pub systems: Vec<ModSystemDecl>, pub caps: ModCaps,
    pub rights: ModRights, pub predicted: bool, pub on_stop: ModStopRule }
pub struct ModCaps { pub fuel_per_step: u64, pub max_entities: u32, pub memory_bytes: u64 }
pub enum ModStopRule { Keep, Destroy }
pub struct ModId { slot: u16, generation: u16 }
pub enum ModState { Loading, Running, Stopped { reason: ModStopReason, normal: bool }, Disabled }
pub enum ModStopReason { OutOfFuel, Memory, Trap, OutputRefused, EntityQuota, Watchdog, Asked }
#[derive(Component)] pub struct ModOwned { pub mod_id: ModId }
pub struct ModHost { /* per world: mods, their nodes, grants */ }
impl ModHost {
    pub fn load(&mut self, prepared: PreparedMod, manifest: ModManifest) -> Result<ModId, ModError>; // enters at next service point
    pub fn stop(&mut self, id: ModId, reason: ModStopReason);
    pub fn status(&self, id: ModId) -> Option<ModStatus>;
}
pub enum ModExecution { Auto, Native, Interpreter }
pub enum ModInterpreter { Wasmi, Pulley }   // Wasmi by default (DEC-361), Pulley as fallback
pub fn generate_interface(catalog: &GameApiCatalog, wit: &mut String, guest_views: &mut String); // mods.interface.generate
pub static MODULE: ModuleDecl;   // `mods`

// t3dd_mod_guest (wasm32-unknown-unknown, no_std + alloc)
pub struct StepInput<'a> { /* decoded tables by declared rank */ }
pub struct StepOutput { /* encoded ops */ }
impl StepOutput { pub fn write(&mut self, table: u16, row: u32, field: u16, value: Value);
    pub fn create(&mut self, model: u16, at: [f64; 3]); pub fn destroy(&mut self, table: u16, row: u32);
    pub fn emit(&mut self, event: u16, payload: &[u8]); pub fn send(&mut self, command: u16, args: &[u8]); }
```

### 4.4 Les mécaniques

```rust
// t3dd_camera (module `camera`)
#[derive(Component)] pub struct CameraRig { pub target: Option<EntityHandle>, /* layers, spring state (presentation) */ }
pub enum CameraLayerKind { Follow, Orbit, ShoulderAim, Rail, Fixed, Shot, Free }
pub struct CameraLayer { pub kind: CameraLayerKind, pub priority: i16, pub weight: f32, pub blend_in: CurveRef,
    pub blend_out: CurveRef, pub halflife_s: f32, /* kind parameters */ }
pub struct DampedSpring { pub halflife_s: f32 }
impl DampedSpring { pub fn step(&self, x: &mut f64, v: &mut f64, goal: f64, dt_s: f64); // exact critical form
    pub fn step_rotation(&self, q: &mut Quat, w: &mut Vec3, goal: Quat, dt_s: f32); }
pub fn late_present(ctx: &mut LatePresentContext<'_>);   // registered with 002-boucle-d-image/001-frame-sommaire-et-validation.md §3.12

// t3dd_save (module `save`)
pub struct SaveSlot { pub name: TextKey, pub header: SaveHeader, pub thumbnail: Option<AssetRef> }
pub struct SaveHeader { pub game_version: String, pub game_build: ContentHash, pub slot: String,
    pub step: u64, pub play_time_ms: u64, pub migrations: Vec<SchemaVersion> }
pub enum SaveStore { Local, Platform }
pub fn generate_migration_skeleton(old: &SchemaSnapshot, new: &TypeDesc, out: &mut String) -> Result<(), SlotError>;   // SlotError: the errors of the module save; scene's SaveError is wrapped, never redefined

// t3dd_inventory (module `inventory`)
pub struct ItemDef { pub name: NameKey, pub max_stack: u32, pub weight_g: u32, pub tags: GameTagSet, pub modifiers: ModifierList }
#[derive(Component)] pub struct ItemStack { pub def: ItemDefRank, pub quantity: u32, pub seed: u64 }
#[derive(Component)] pub struct ItemContainer { pub slots: u16, pub max_weight_g: u32, pub filter: GameTagSet }
#[derive(Component)] #[component(relation(targets = "one", on_target_destroyed = "destroy_source"))]
pub struct InContainer { pub slot: u16 }

// t3dd_ability (module `ability`)
pub struct AttributeDecl { pub name: &'static str, pub base: f32, pub min: f32, pub max: f32, pub stages: &'static [StageOp] }
pub enum StageOp { Add, Scale, Set, ClampMin, ClampMax }
#[derive(Component)] pub struct GameAttributes { /* fixed array: base, current, dirty */ }
#[derive(Component)] pub struct ModifierStack { /* fixed entries */ }
#[derive(Component)] pub struct ActiveEffects { /* fixed entries; ends and ticks are GameTimer */ }
pub struct GameTag(u16);
pub struct GameTagSet { /* sorted ranks or one 64-bit word */ }
impl GameTagSet { pub fn has(&self, tag: GameTag) -> bool; pub fn has_under(&self, prefix: GameTag) -> bool; }
pub struct EffectDef { /* duration, period, modifiers, tags, stacking */ }
pub struct AbilityDef { /* cost, cooldown_steps, tags, effects, resume: Option<ResumeId> */ }

// t3dd_dialogue (module `dialogue`) and t3dd_quest (module `quest`)
pub struct DialogueGraph { /* nodes, edges, conditions (ConditionProgram), actions; a scene document */ }
#[derive(Component)] pub struct DialogueRun { pub node: u32, pub offered: [u16; 8], pub offered_len: u8 }
pub struct QuestGraph { /* stages, passages, subscriptions by event type */ }
#[derive(Component)] pub struct QuestProgress { pub stage: u16, pub counters: [u32; 4], pub flags: u32 }
```

## 9. Surface de commande

Règle : `docs/regles/09-tout-pilotable.md`. Verbes de la liste fermée de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3. Chaque
commande existe dans le terminal, MCP et UTCP (C-8). Classes : `observe`, `control`, `edit`, `persist`,
`destroy`. Les commandes marquées « jeu » sont des commandes de jeu (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.16 : estampillées,
datées, attribuées au joueur, ouvertes au joueur d'un jeu livré seulement par la liste de l'auteur,
DEC-300 point 3).

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `game.timer.list` | `entity?`, `resume?`, `orphaned?`, page | entrées (échéance, période, sorte, entité) | aucun | non | — |
| `game.timer.create` | `resume`, `entity?`, `steps`, `period_steps?`, `payload` (JSON réfléchi) | `GameTimer` | arme (jeu) | non | — |
| `game.timer.cancel` | `timer` ou `entity` | nombre annulé | annule (jeu) | oui, retour : `game.timer.create` avec la valeur rendue | — |
| `game.timer.pause`, `game.timer.resume` | `timer` ou `entity` | — | pause ou reprise (jeu) | non | — |
| `game.service.list` | `scope?` | services vivants par portée | aucun | non | — |
| `game.instance.create` | `model`, `variant?`, `at`, `parent?` | entités nées | crée (jeu) | non | `game.instance.created` |
| `game.model.list` | — | modèles connus | aucun | non | — |
| `game.job.list`, `game.job.cancel` | `job?` | travaux en cours ; annulation | `cancel` : annule | oui (`cancel`), sans retour par nature : marque `no_way_back` (DEC-270) | `game.job.finished` |
| `game.player.profile.set`, `.get` | `player`, `profile?` | lien | lie un profil (session) | non | `game.player.profile_changed` |
| `game.watch.status` | — | systèmes en cours, durées, étages atteints | aucun | non | `game.watch.overran`, `game.watch.suspended` |
| `game.fault.list`, `game.fault.clear` | `source?` | fautes datées (système, module, source, pas) | `clear` vide le relevé | oui (`clear`), retour : aucun, relevé seulement | `game.system_error` |
| `game.condition.check` | `condition` (texte), `subject` | vrai, faux, ou erreur de compilation | aucun | non | — |
| `game.api.export` | `path?` | chemin du catalogue JSON, empreinte | écrit un fichier (`persist`) | non | — |
| `code_reload.status` | — | `ReloadReport` du dernier, chemin, durées | aucun | non | `code_reload.applied`, `.refused`, `.reverted`, `.restarted` |
| `code_reload.check` | — | ce qu'un rechargement ferait (correctif ou relance) | aucun | non | — |
| `code_reload.restore` | — | table d'avant réappliquée | revient au code d'avant | non | `code_reload.reverted` |
| `code_reload.cancel` | — | — | abandonne un correctif reçu non appliqué | non | — |
| `code_reload.launch` (hôtes `tool` et `editor`) | `target?` (bureau par défaut, `ios-device`) | processus lancé | lance l'hôte de développement | non | — |
| `mods.list`, `mods.describe` | `mod?` | mods, manifeste, état, droits, plafonds, consommation | aucun | non | — |
| `mods.load`, `mods.unload` | `path` ou `mod` | `ModId` | charge au point de service ; décharge | `unload` : oui, retour `mods.load` | `mods.loaded`, `mods.unloaded` |
| `mods.reload` | `mod` | — | remplace entre deux pas | non | `mods.reloaded` |
| `mods.enable`, `mods.disable` | `mod` | — | relance ; arrête normalement (`on-stop(normal = true)`) | non | `mods.stopped` |
| `mods.stop` | `mod`, `reason?` | — | arrête (jeu, datée sur l'autorité) | non | `mods.stopped` |
| `mods.status` | `mod?` | carburant, mémoire, entités, arrêts, durées par pas | aucun | non | — |
| `mods.grant.add`, `mods.grant.remove`, `mods.grant.list` | `mod`, `command` | droits | accorde, retire (`persist`, réglage `user`) | `remove` : non (retour : `add`) | `mods.grant_changed` |
| `mods.validate` | `path` | refus nommés ou « valide » | aucun | non | — |
| `mods.interface.generate` | `out?` | `.wit` et vues du côté du mod | écrit des fichiers (outil) | non | — |
| `mods.trim` | — | mémoire rendue | rend la réserve d'instances | non | `memory.trimmed` |
| `camera.get`, `camera.list` | `camera?` | couches, pose voulue, pose affichée | aucun | non | — |
| `camera.set` | `camera` | — | caméra active | non | `camera.active_changed` |
| `camera.layer.add`, `camera.layer.remove`, `camera.layer.set` | `camera`, `layer`, champs | — | change la pile (présentation) | `remove` : non (retour `add`) | — |
| `camera.aim.set` (jeu, émise par la présentation ; sous-domaine `aim`, verbe `set`) | `yaw`, `pitch` | — | intention de visée datée | non | — |
| `save.save` | `slot` | octets, durée | photo et écriture (`persist`) | oui si l'emplacement existe : la copie gardée par `persist`, retour `backup.restore` | `save.saved` |
| `save.load` | `slot` | migrations faites | remplace l'état du monde (au point de service) | oui (`loses_work` : la partie en cours), confirmation sous DEC-270 | `save.loaded` |
| `save.list`, `save.get` | `slot?` | en-têtes | aucun | non | — |
| `save.destroy` | `slot` | — | efface (`destroy`) | oui, retour `backup.restore` (la copie gardée) | `save.destroyed` |
| `save.migrate` | `slot` | versions traversées | réécrit migrée (`persist`) | oui, copie gardée | `save.migrated` |
| `save.validate` | `slot` ou `path` | refus nommés | aucun | non | — |
| `save.migration.generate` (outil) | `type` | fichier écrit | écrit un squelette | non | — |
| `save.migration.check` (outil) | — | marques `review` restantes | aucun | non | — |
| `save.golden.generate` (outil) | `version` | fichier d'or | écrit | non | — |
| `inventory.item.move`, `.add`, `.remove` (jeu) | §3.55 de la partie 012 (`move` coupe, fusionne ou échange selon ses arguments) | état des piles | tout ou rien | `remove` : oui, retour `add` | `inventory.item_moved`, `.item_added`, `.item_removed` |
| `inventory.item.list`, `inventory.container.get`, `inventory.def.list` | `container?`, `unknown?` | piles, conteneurs, définitions | aucun | non | — |
| `ability.run`, `ability.cancel` (jeu) | `entity`, `ability`, `target?` | accepté ou raison | applique tout ou rien | non | `ability.activated`, `ability.refused` |
| `ability.attribute.get`, `ability.attribute.set` (`set` : jeu, droit `admin` dans un jeu livré) | `entity`, `attribute`, `base?` | base, courante, étages | change la base | non | — |
| `ability.effect.list`, `ability.effect.add`, `ability.effect.remove` (jeu) | `entity`, `effect` | effets actifs | applique ou retire | `remove` : non (retour `add`) | `ability.effect_applied`, `.effect_removed` |
| `ability.tag.list` | `entity` | étiquettes | aucun | non | — |
| `dialogue.open`, `dialogue.step`, `dialogue.close` (jeu) | `graph`, `participants` ; `run`, `choice?` | nœud courant, choix offerts | avance | non | `dialogue.line_said`, `dialogue.closed` |
| `dialogue.list`, `dialogue.get`, `dialogue.validate` | `graph?`, `run?` | graphes, exécutions, refus | aucun | non | — |
| `dialogue.import` (outil, option `yarn_import`) | `format`, `path` | document écrit | écrit | non | — |
| `quest.list`, `quest.get`, `quest.validate` | `quest?`, `player?` | états, abonnements, refus | aucun | non | `quest.advanced`, `quest.completed` |
| `quest.set` (jeu, droit `admin` dans un jeu livré) | `quest`, `stage`, `player?` | — | force l'étape | non | `quest.advanced` |

Rien n'est accessible seulement par l'interface graphique. Une seule action ne peut pas être exposée à
l'identique : **le point d'arrêt dans le code natif**, qui appartient au débogueur de la plateforme (la
commande `game.watch.status` et `debugger_attached()` de 023 le rendent visible) ; ce trou est écrit ici et
remonté au mainteneur avec la partie 014, §13.

### Réglages

Règle : `docs/regles/10-tout-reglable.md`. Aucune valeur en dur. « À mesurer » nomme le banc qui fixera
la valeur ; d'ici là, la valeur écrite est le défaut et sa raison est donnée.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `game.timer.capacity` | entier | 16 384 (à mesurer : `bench/code-de-jeu-minuteries` ; 768 Kio à 48 octets) | 64 ‥ 4 194 304 | entrées | projet | rechargement (module) | — |
| `game.timer.max_fired_per_step` | entier | 4 096 (à mesurer, même banc) | 16 ‥ 1 048 576 | échéances | projet | immédiat | — |
| `game.construction.max_depth` | entier | 8 (règle : au-delà, une chaîne de modèles est une faute de données) | 1 ‥ 255 | niveaux | projet | immédiat | — |
| `game.job.max_in_flight` | entier | 64 (règle : deux fois les workers de service de la machine, lu au démarrage ; ce nombre est l'exemple de la machine de mesure) | 1 ‥ 65 536 | travaux | projet | immédiat | — |
| `game.condition.max_depth` | entier | 32 | 1 ‥ 256 | nœuds | projet | rechargement (asset) | — |
| `game.condition.max_stack` | entier | 64 | 8 ‥ 1 024 | valeurs | projet | rechargement (module) | — |
| `game.intent.memory_slots` | entier | 8 | 1 ‥ 64 | cases | projet | rechargement (module) | — |
| `game.watch.enabled` | booléen | vrai (DEC-352) | — | — | projet | immédiat | — |
| `game.watch.period_ms` | entier | 50 (à mesurer : `prep-sentinelle`) | 5 ‥ 1 000 | ms | projet | immédiat | — |
| `game.watch.warn_steps` | entier | 30 (règle : un quart de seconde à 120 pas par seconde ; à mesurer) | 2 ‥ 100 000 | pas nominaux | projet | immédiat | — |
| `game.watch.suspend_steps` | entier | 120 (à mesurer) | 4 ‥ 1 000 000 | pas nominaux | projet | immédiat | — |
| `game.watch.stop_ms` | entier | 10 000 (à mesurer ; au-delà d'un seuil courant de 5 s) | 1 000 ‥ 600 000 | ms | projet | immédiat | — |
| `game.watch.long_running_factor` | entier | 20 | 1 ‥ 1 000 | facteur | projet | immédiat | — |
| `game.watch.pause_when_debugged` | booléen | vrai | — | — | utilisateur | immédiat | — |
| `game.fault.max_reports_per_source` | entier | 10 | 1 ‥ 10 000 | par minute | projet | immédiat | — |
| `code_reload.host_shape` | choix `monolithic`, `workspace` | `monolithic` (doc de `subsecond` 0.7.10 ; à mesurer : `prep-recharge-code`) | — | — | utilisateur | rechargement (outil) | — |
| `code_reload.revert_window_steps` | entier | 120 (une seconde à 120 pas par seconde) | 0 ‥ 100 000 | pas | utilisateur | immédiat | — |
| `code_reload.patch_tool` | texte | `dx` (le programme de `dioxus-cli`) | chemin | — | utilisateur | immédiat | — |
| `code_reload.device_wasm` | booléen | faux (essai de DEC-353, allumé par `code_reload.launch {target: ios-device}`) | — | — | utilisateur | rechargement (outil) | — |
| `mods.execution` | choix `auto`, `native`, `interpreter` | `auto` (DEC-343, DEC-350 ; table du §3.34 de la partie 010) | — | — | projet | rechargement (module) | — |
| `mods.interpreter` | choix `wasmi`, `pulley` | `wasmi` (DEC-361 ; Pulley en repli ; confirmé par `prep-mods-moteurs`) | — | — | projet | rechargement (module) | — |
| `mods.caps.default_fuel_per_step` | entier | 1 000 000 (à mesurer : `prep-mods-moteurs` ; ordre d'une fraction de milliseconde en natif) | 1 000 ‥ `max` | unités de carburant | projet | immédiat | — |
| `mods.caps.max_fuel_per_step` | entier | 20 000 000 (à mesurer) | 1 000 ‥ 10¹¹ | unités | projet | immédiat | — |
| `mods.caps.default_entities` | entier | 256 | 0 ‥ `max` | entités | projet | immédiat | — |
| `mods.caps.max_entities` | entier | 65 536 | 0 ‥ 16 777 216 | entités | projet | immédiat | — |
| `mods.caps.default_memory_bytes` | entier | 4 194 304 (64 pages de 64 Kio) | 65 536 ‥ `max` | octets | projet | rechargement (mod) | — |
| `mods.caps.max_memory_bytes` | entier | 67 108 864 | 65 536 ‥ 4 294 967 296 | octets | projet | rechargement (mod) | — |
| `mods.fuel.per_host_op` | entier | 1 000 (valeur d'Oxeon ; à mesurer) | 1 ‥ 10⁹ | unités | projet | immédiat | — |
| `mods.fuel.per_copied_byte_quarter` | entier | 1 (même source) | 0 ‥ 10⁶ | unités | projet | immédiat | — |
| `mods.epoch.tick_ms` (Wasmtime seulement ; sans effet sur Wasmi, DEC-361) | entier | 10 | 1 ‥ 1 000 | ms | projet | immédiat | — |
| `mods.epoch.deadline_ticks` | entier | 10 (100 ms en filet) | 1 ‥ 100 000 | tics | projet | immédiat | — |
| `mods.nan_canonical` | booléen | vrai (doc « Deterministic Execution », <https://docs.wasmtime.dev/examples-deterministic-wasm-execution.html>) | — | — | projet | rechargement (module) | — |
| `mods.relaxed_simd` | choix `refused`, `deterministic` | `refused` | — | — | projet | rechargement (module) | — |
| `mods.memory_init_cow` | booléen | faux (carburant égal entre plateformes, même doc) | — | — | projet | rechargement (module) | — |
| `mods.instance_allocator` | choix `auto`, `pooling`, `on_demand` | `auto` (règle lue sur la machine, partie 010, §3.35) | — | — | plateforme | rechargement (module) | — |
| `mods.default_grants` | liste de noms de commandes | vide | ≤ 256 | — | projet | immédiat | — |
| `mods.enabled` | booléen | vrai quand le module est pris | — | — | utilisateur | immédiat | — |
| `camera.probe.radius_m` | flottant | 0,2 (rayon d'une tête ; à mesurer : `prep-camera-collision`) | 0,01 ‥ 2 | m | projet | immédiat | — |
| `camera.probe.pull_in_halflife_s` | flottant | 0,02 | 0 ‥ 1 | s | projet | immédiat | — |
| `camera.probe.push_out_halflife_s` | flottant | 0,25 | 0 ‥ 5 | s | projet | immédiat | — |
| `camera.default_halflife_s` | flottant | 0,1 (Holden 2021 : demi-vies de l'ordre du dixième de seconde dans ses exemples ; à mesurer) | 0 ‥ 5 | s | projet | immédiat | — |
| `camera.aim.send_on_change` | booléen | vrai (D16) | — | — | projet | immédiat | — |
| `save.store` | choix `local`, `platform` | `local` | — | — | projet | rechargement (module) | — |
| `save.slot.max_name_len` | entier | 64 | 1 ‥ 256 | caractères | projet | immédiat | — |
| `save.thumbnail.enabled` | booléen | vrai | — | — | projet | immédiat | — |
| `save.thumbnail.size_px` | entier | 256 | 32 ‥ 1 024 | px (côté long) | projet | immédiat | — |
| `inventory.max_items` | entier | 65 536 | 16 ‥ 16 777 216 | piles | projet | rechargement (module) | — |
| `ability.tags.max_per_entity` | entier | 16 | 1 ‥ 256 | étiquettes | projet | rechargement (module) | — |
| `ability.modifiers.max_per_entity` | entier | 32 | 1 ‥ 1 024 | modificateurs | projet | rechargement (module) | — |
| `ability.effects.max_per_entity` | entier | 16 | 1 ‥ 256 | effets | projet | rechargement (module) | — |
| `quest.max_active_per_player` | entier | 64 | 1 ‥ 4 096 | quêtes | projet | rechargement (module) | — |
| `dialogue.max_choices` | entier | 8 | 1 ‥ 32 | choix | projet | rechargement (module) | — |

Les réglages existants que ce design lit sans les redéclarer : `frame.reload.max_pause_steps`,
`frame.reload.snapshot_max_permille` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`), `task.panic.on_system` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`),
`scene.save_game.photo_budget_fraction` (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`), `input.*` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`), `persist.*`
(`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`).

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| `TIMER_WHEEL_LEVELS`, `TIMER_WHEEL_SLOTS` | 4 et 64 | format de la table, dans la photo et la sauvegarde ; un changement est une version du format |
| `TIMER_ENTRY_BYTES` | 48 | disposition de l'entrée (§3.5 de la partie 008), vérifiée à la compilation |
| `RESUME_PAYLOAD_MAX_BYTES` | 16 | taille de la charge dans l'entrée ; vérifiée par la dérivation |
| `MOD_WORLD_VERSION` | `1.0` | version de l'interface WIT, dans `ExtensionApiVersion` |
| `MOD_MANIFEST_SECTION` | `t3dd.mod` | nom de la section personnalisée, contrat du format |
| `WATCH_SLOT_BYTES` | 16 | disposition de la case de veille (demande D-2) |

### Dans l'éditeur

Le premier éditeur existe depuis P3 (DEC-063) ; ce chantier y livre son panneau « Jeu » (brief de P7).
Chaque action est une commande de la table ci-dessus ; l'éditeur lit au registre ce que chaque module
déclare (composants, commandes, réglages), sans connaître le code (Q-10, DEC-352). Les champs sont les
composants communs de l'éditeur (DEC-265) : aucun champ dessiné à la main.

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| état du rechargement : chemin pris, durées par étape, erreurs de `rustc`, retour sur faute, bouton « revenir » | panneau « Jeu », onglet « Rechargement » | `t3dd_editor` | `code-de-jeu-editeur` | `code_reload.status`, `code_reload.check`, `code_reload.restore`, `code_reload.cancel` |
| systèmes du jeu : liste, suspendus, durée par pas, fautes avec lien vers la source, relancer | onglet « Systèmes » | `t3dd_editor` | `code-de-jeu-editeur` | `system.list`, `task.status`, `task.system.resume`, `game.fault.list`, `game.watch.status` |
| minuteries, travaux, services | onglet « Temps et services » | `t3dd_editor` | `code-de-jeu-editeur` | `game.timer.list`, `game.timer.cancel`, `game.job.list`, `game.service.list` |
| mods : liste, plafonds, consommation, droits accordés, arrêts | onglet « Mods » | `t3dd_editor` | `code-de-jeu-editeur` | `mods.list`, `mods.describe`, `mods.status`, `mods.grant.*`, `mods.enable`, `mods.disable`, `mods.reload` |
| réglages des mécaniques | lignes d'inspecteur (composants communs) | `t3dd_editor` | `code-de-jeu-editeur` | `setting.*` |
| couches de caméra d'une entité caméra, aperçu de la pose voulue | lignes d'inspecteur ; aide de la vue 3D (traits de la sonde) | `t3dd_editor` | `code-de-jeu-editeur` | `camera.get`, `camera.layer.*` |
| emplacements de sauvegarde, en-têtes, migrations, fichiers d'or | onglet « Sauvegardes » | `t3dd_editor` | `code-de-jeu-editeur` | `save.list`, `save.get`, `save.validate`, `save.migrate`, `save.golden.generate` |
| graphes de dialogue et de quête ; éditeur de cartes d'entrées | **P8** (`editor_tools`, T-JEU-27) ; ici : la validation et la liste | `t3dd_editor_tools` (P8) | P8 | `dialogue.validate`, `quest.validate`, `input.row.*` |

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Projet, départ et fenêtre du jeu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Règles du jeu par défaut** | choisir les règles du jeu, du serveur et leur nom court | aucune | projet, scène | oui | tout | spec 029 (issue 338) |
| **Objet qui vit pendant toute la partie** | choisir le code qui dure d'une scène à l'autre | aucun | projet | oui | tout | spec 029 (issue 338) |
| **Écran partagé** | allumer le jeu à plusieurs sur un écran | allumé | projet | oui | tout | (issue 338) |
| **Partage à deux, trois et quatre** | choisir la forme de chaque partage | horizontal | projet, personne | oui | tout | (issue 338) |
| **Nombre de joueurs sur un écran** | choisir le plus grand nombre | 4 | projet | oui | tout | (issue 338) |
| **Première manette** | donner la première manette au joueur 1, ou au joueur 2 | joueur 1 | projet, personne | oui | tout | (issue 338) |
| **Interfaces sans partage** | montrer les interfaces de tous les joueurs quand le partage est éteint | non | projet | oui | tout | (issue 338) |
| **Personnages créés par image** | borner ce nombre et prévenir au-delà | prévenir | projet | oui | tout | (issue 338) |
| **Bas du monde** | choisir la hauteur où un objet tombé est retiré, et son effet | −1000 m | scène, projet | oui | tout | (issue 338) |
| **Boucle sans fin** | arrêter un code qui tourne trop longtemps | oui | projet | oui | tout | spec 029 (issue 338) |

### Code du jeu, modules, scripts et IA

**But (issue 339), à prouver par un essai** : La personne choisit les modules de son jeu et les outils qui l'aident. Une IA ne fait que ce que la personne permet.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Partie de jeu ajoutable** | allumer ou éteindre une partie du jeu pendant la partie | aucune | projet | oui | tout | (issue 339) |
| **Liste des étiquettes** | créer, ranger et décrire les étiquettes du jeu | vide | projet | oui | tout | spec 029 (issue 339) |
| **Étiquettes renommées** | garder les anciens noms valides | oui | projet | oui | tout | spec 029 (issue 339) |
| **Étiquettes réservées** | réserver des étiquettes à des personnes | aucune | projet | oui | tout | (issue 339) |
| **Contrôle des étiquettes** | prévenir d'une étiquette inconnue et retirer les inutiles | prévenir | projet | oui | tout | spec 029 (issue 339) |
| **Capacités des personnages** | choisir tables de valeurs, effets et dossiers | aucune | projet | oui | tout | (issue 339) |
| **Refus d'une capacité** | choisir l'étiquette envoyée pour chaque refus | livrées | projet | oui | tout | (issue 339) |
| **Ordre des calculs de valeurs** | choisir et nommer les étapes de calcul | une étape | projet | oui | tout | (issue 339) |
| **Aides d'essai des capacités** | ignorer coûts et attentes, et choisir la distance des dessins | non | personne | oui | tout | (issue 339) |
| **Tâches du jeu en conflit** | choisir la règle quand deux tâches veulent la même chose | la plus forte | projet | oui | tout | spec 029 (issue 339) |
| **Conversations** | choisir le code des dialogues et leur affichage | aucun | projet | oui | tout | (issue 339) |
| **Tables de données** | copier vers un tableur, cellule par cellule | oui | personne | oui | tout | (issue 339) |
| **Mouvement des personnages** | choisir la reprise d'un pas de calcul et ses aides | 1 | projet | oui | tout | (issue 339) |
| **Capacités, valeurs avancées** | choisir prévision, envoi, effets et contrôle | auto | projet, personne | oui | tout | spec 029 (issue 339) |
| **Étiquettes et tables, valeurs avancées** | choisir contrôle et recherche | auto | projet, personne | oui | tout | (issue 339) |

### Construction du code du jeu

**But (issue 365), à prouver par un essai** : Le jeu se construit depuis l'éditeur ou la ligne de commande avec les mêmes choix. L'outil de construction reste celui du langage Rust, et l'éditeur montre ses choix utiles.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Nombre de travaux de construction** | choisir travaux ensemble, mémoire par travail et priorité | auto | personne | oui | tout | spec 029 (issue 365) |
| **Cache de construction** | choisir dossier, taille et serveur partagé | dossier du projet | personne, projet | oui | tout | spec 029 (issue 365) |
| **Construire à plusieurs machines** | choisir machines, clé, repli local et compression | éteint | personne | oui | tout | spec 029 (issue 365) |
| **Construire sans l'avoir demandé** | construire au départ, à l'enregistrement ou à la main | à la main | personne | oui | tout | spec 029 (issue 365) |
| **Constantes et options du projet** | ajouter options de construction et constantes nommées | aucune | projet | oui | tout | spec 029 (issue 365) |
| **Gravité des avertissements** | choisir ignorer, avertir ou refuser, par sorte | avertir | projet | oui | tout | spec 029 (issue 365) |
| **Analyse du code** | choisir l'outil, sa portée et son rapport | outil du langage | projet, personne | oui | tout | spec 029 (issue 365) |
| **Journal de construction** | choisir détail, heures, copies gardées et chronologie | normal | personne | oui | tout | spec 029 (issue 365) |
| **Projet ouvert dans un programme de code** | choisir programme, dossiers inclus et débogage prêt | détecté | personne | oui | tout | spec 029 (issue 365) |
