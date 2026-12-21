# physique — 3.19 Données cuites et grand monde ; 4. API publique ; 6. Mémoire
Index : [physique](009-physique-sommaire-et-validation.md)

### 3.19 Données de collision cuites (EX-29, EX-37, Q-22)

#### 3.19.1 Source stable, cuit rapide

| | Source | Cuit |
|---|---|---|
| Ce que c'est | la description d'une forme dans notre format : primitives, sommets d'enveloppe, triangles, hauteurs, matériaux, poupée, graphe de soutien | les données prêtes pour la bibliothèque : l'état binaire de Jolt, restauré sans arbre ni enveloppe (l'état binaire cuit, le module des formes restaurées et des lancers) |
| Format | à nous, décrit par la réflexion, versionné, migré par les règles de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | binaire de Jolt écrit par `joltCook` (la cuisson native) plus nos tables, jamais le format principal |
| Stabilité | stable d'une version du moteur à l'autre | refait quand sa clé change |
| Qui l'écrit | l'import (P4) et l'éditeur | la sorte `physics` (`CookKind`) de `t3dd_physics_cook`, exécutée par le cuiseur de P4 (un programme à part, DEC-332) |

Jolt prévient que son état binaire « cuit » est très probablement incompatible d'une version à l'autre,
et qu'il ne doit jamais être le format principal (spec flux I) : la source est notre format principal.

#### 3.19.2 La physique est une sorte de la cuisson de P4

La cuisson n'est pas à la physique : c'est le service de la spec 018 (`018-…/012-…` §3.18 et §3.19,
`018-…/015-…` §4.2). La physique y apporte **une sorte**, `physics`, qui implémente le trait
`CookKind` (`t3dd_asset`), écrite dans `t3dd_physics_cook` (« dans la crate d'outil de chaque domaine »,
spec 018 §4.2). Ce qu'elle reprend tel quel, sans le redéclarer :

- **la clé** : `ActionKey`, l'empreinte `ContentHash` (`t3dd_collections`) de la sorte, du pas, du profil
  de plateforme, du niveau, de l'empreinte du code du cuiseur (calculée par le script de build de
  `t3dd_cook`, §3.19 de la spec 018), de la recette et de l'entrée principale. La version du module Jolt
  entre par l'empreinte du code du cuiseur et par la recette (option de déterminisme, `f32`) ;
- **le magasin, le plan, les messages** : ceux du service (`ContentStore`, `cook.plan`, `cook.failed`) ;
- **la classe de déterminisme** : `CookDeterminism::Identical` (spec 018 EX-36, DEC-298 (1)) ;
- **le domaine** : `physics` (`CookKind::domains`), si bien qu'un profil sans physique (un client sans
  simulation, s'il en existe) n'appelle pas la sorte.

Unreal ajoute une marque pour les processeurs ARM parce que x64 et ARM ne produisent pas la même
donnée (spec flux I, PHY-F21). **Ici, aucune marque d'architecture** : la sorte cuit avec l'option de
déterminisme de Jolt et les maths de `t3dd_math` sous `deterministic`, et le test
`cook_same_bytes_x86_arm` compare les octets cuits des mêmes sources sur les deux architectures
(DEC-298 (1) : « cuisson identique partout »).

**Les pas de la sorte `physics`** (`CookKind::steps`) : `shape` (une forme ; le pas appelle `joltCook`,
la cuisson native de la bibliothèque, par le pont, sans rien refaire), `ragdoll`, `support_graph`. Le
pas `cell_leaves` n'existe plus : il n'y a plus d'index à nous (§3.8).

**Ce que `joltCook` fait déjà** (la cuisson native) : maillages, enveloppes convexes, champs de hauteur et
corps mous, construits par Jolt et écrits dans son état binaire, avec les mêmes réglages que le module
web. Il construit en `CMAKE_POSITION_INDEPENDENT_CODE`, sans optimisation entre unités. Demande D-6 :
la même option de déterminisme que la bibliothèque, pour des octets identiques sur x86-64 et arm64.

#### 3.19.3 Ce qui se cuit

| Donnée | Ce que la cuisson fait | Notes |
|--------|------------------------|-------|
| enveloppe convexe | construction depuis les sommets source, tolérance et rayon d'arrondi réglés par asset | rayon d'arrondi de Jolt : 0,05 m par défaut, plus grand = plus rapide, moins fidèle (spec flux F point 2) |
| maillage de triangles | nettoyage des sommets, retrait des triangles dégénérés, arbre de triangles du solveur, **indices de matière par triangle toujours**, arêtes actives | qualité de construction réglable (vitesse d'exécution d'abord, défaut) ; Jolt : jusqu'à 110 M de triangles (notes de 5.3.0) |
| tables de face et de sommet d'origine | **sur demande** (`physics.cook.face_tables_default` faux, drapeau par asset) | servent à lire une coordonnée de texture ou un masque depuis une requête (Q-22) |
| champ de hauteur | échantillons, taille de bloc, bits par échantillon (Jolt : jusqu'à 16 bits depuis 5.6.0), matériau par cellule, trous | une tuile de terrain = un champ |
| forme composée | arbre fixe de sous-formes | les composés modifiables se font en jeu, pas à la cuisson |
| variante miroir | **seulement** si une instance placée a une échelle négative (le cuiseur de scène le voit) | Unreal cuit les deux variantes par défaut pour gérer le miroir (spec flux I) |
| asset de ragdoll | corps, liaisons, table de paires sans collision, profils, classe | §3.14 |
| graphe de soutien | morceaux, liens, ancrages | §3.16 |
| épaisseur d'un capteur | la plus petite épaisseur de la forme | sert `physics.sensor_sweep.min_m` à `auto` |

#### 3.19.4 Cuisson parallèle, refus des formes interdites

- **Une forme est une tâche** du cuiseur : la cuisson est parallèle (PHY-F22) et donne les mêmes octets
  quel que soit l'ordre (`cook_parallel_same_bytes`).
- **Maillage dynamique** (CL-18) : refusé à la cuisson pour un corps dynamique, avec la raison et une
  proposition (enveloppes convexes, décomposition au choix de l'import).
- **Échelle invalide** (CL-21) : corrigée à la cuisson vers la plus proche valide, et dite.

#### 3.19.5 Une forme non cuite en jeu (EX-37, PHY-F33)

| Hôte | Ce qui arrive |
|------|---------------|
| jeu livré | la création du corps est **refusée** (`physics.uncooked_shape`), journal et compteur ; le contenu livré doit être cuit : une forme absente est une erreur de la cuisson elle-même (spec 018 EX-36), vue par `cook.plan` et `cook.failed` avant la livraison |
| éditeur, mode Play | le corps naît **sans cette forme**, marqué « en cuisson » ; le service de cuisson de P4 la cuit (rechargement à chaud de la spec 018) ; elle entre par une action datée quand le service la livre ; l'éditeur le montre |
| jamais | une cuisson synchrone sur le fil qui crée le corps |

### 3.19.6 Grand monde : cellules et régions

- Les corps fixes d'une **cellule** (P6) entrent par `BatchOrigin::Cell` de P1, au pas daté : rejouable,
  sans faire monter le plancher du rejeu (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.2, T-MON-5).
- Leurs formes arrivent cuites ; la bibliothèque les restaure sans construire d'arbre (`RESTORE`, le module des formes restaurées et des lancers) ; la phase large de Jolt les range (demande D-9 : ajout par lots).
- Les positions `f64` de la cellule deviennent des `f32` relatives à l'origine de la région à l'entrée,
  et redeviennent `f64` à la sortie (§3.5).
- Une cellule qui sort retire ses corps fixes en un lot de mots `REMOVE`.
- Banc `prep-physique-statique` : 10⁵, 10⁶, 2·10⁶ fixes, une couche de phase large contre deux.

## 4. API publique

Esquisses de signatures, sans générique dans les API publiques entre crates (D14) : le pont expose
des types concrets ; les lots sont des structures à colonnes. Aucune fonction ci-dessous ne refait ce
que la bibliothèque fait (§3.1.1).

```rust
// ---------------- t3dd_physics_backend (frontier crate, the only one with unsafe) ----------------
pub struct BodyKey { /* region: u8, index: u24, generation: u32 */ }
pub struct RegionId(u8);
pub struct EngineId(u32);                 // the library's id: slot (24 bits, INDEX_MASK) and generation (8 bits)
pub struct LayoutDigest(u32);             // jolt_layout_digest; the bridge refuses any other
pub struct WorldConfig { pub max_bodies: u32, pub body_pairs: u32, pub contact_constraints: u32,
                         pub temp_bytes: u32, pub step_s: f32, pub restitution_threshold: f32 }
/// One world of the library (one region). Needs D-1 (several worlds) and D-2 (caller's tasks).
pub struct World { /* handle; owned by PhysicsWorlds */ }
impl World {
    pub fn create(config: &WorldConfig, tasks: &dyn LibraryTasks) -> Result<World, BridgeError>;
    pub fn commands(&mut self) -> CommandWriter<'_>;          // words of la disposition des mots, written in order
    pub fn step(&mut self, frame_steps: u32) -> Result<StepReport, BridgeError>; // jolt_step
    pub fn poses(&self) -> PoseReader<'_>;                    // POSE_WORDS records, ASLEEP_BIT
    pub fn events(&self) -> EventReader<'_>;                  // EVENT_WORDS records, already in pair-key order
    pub fn cast(&mut self, batch: &CastColumns, out: &mut CastHits);       // jolt_cast, between steps only
    pub fn overlap(&mut self, batch: &OverlapColumns, out: &mut OverlapHits); // jolt_overlap (D-4: batched)
    pub fn character(&self, id: u32) -> CharacterRecord;      // jolt_character (D-14: N characters)
    pub fn ragdolls(&self) -> RagdollReader<'_>;              // jolt_ragdolls, jolt_ragdoll_words
    pub fn vehicles(&self) -> VehicleReader<'_>;              // jolt_vehicles, jolt_vehicle_words
    pub fn water_pieces(&mut self, out: &mut WaterPieces);    // jolt_water_query, jolt_water_pieces
    pub fn save(&self, filter: &[EngineId], out: &mut StateBlob);          // D-5
    pub fn restore(&mut self, filter: &[EngineId], blob: &StateBlob) -> Result<(), BridgeError>; // D-5
    pub fn digest(&self, filter: Option<&[EngineId]>) -> t3dd_collections::ContentHash;          // stored in RegionDigest
}
/// The caller's task system handed to the library (D-2): every Jolt job becomes a child of the node.
pub trait LibraryTasks: Send + Sync {
    fn max_concurrency(&self) -> u32;
    fn spawn_batch(&self, jobs: &[LibraryJob]);
    fn wait_helping(&self, barrier: &LibraryBarrier);
}
pub struct StepReport { pub update_error: u32, pub refused: u32, pub diverged: u32, pub dropped_events: u32, pub owed_leaves: u32 }
#[cfg(feature = "cook")] pub fn cook_shape(source: &[u8], out: &mut Vec<u8>) -> Result<(), CookError>; // joltCook

// ---------------- t3dd_physics_rules ----------------
#[derive(Resource)] #[resource(predicted)] pub struct MaterialTable { /* fixed capacity, version; sent to the library (D-8) */ }
pub struct Material { pub id: u16, pub friction: f32, pub restitution: f32, pub rolling: f32,
                      pub surface_velocity: t3dd_math::Vec3, pub density: f32,
                      pub friction_weight: f32, pub restitution_weight: f32,
                      pub friction_mode: Combine, pub restitution_mode: Combine,
                      pub sleep_velocity: f32, pub sleep_time: f32, pub surface_tag: u16 }
pub enum Combine { Weighted, Average, Min, Max, Product, Geometric } // evaluated by the library, never here
pub enum Response { Ignore, Report, Block }     // the library's Ignore, Sense, Stop
pub struct Profile { pub name: NameKey, pub channel: u8, pub stop: u64, pub sense: u64, pub query: bool, pub physics: bool, pub still: bool }
pub fn filter_words(profile: &Profile, filter_id: u16, out: &mut CommandWriter<'_>); // FILTER

// ---------------- t3dd_physics_query ----------------
pub struct QueryGate { /* per-region batches; windows W1 and W2 */ }
pub enum QueryKind { Ray { thickness: f32 }, Sweep, Overlap, Point, Bounds }
pub enum QueryMode { Closest, All { max: u16 }, Any }
pub struct QueryBatch { /* columns: kind, shape, origin (WorldPosition), direction, distance, profile or
                           sought channels, ignore set, flags, mode; fixed capacity, reused */ }
pub struct HitColumns { /* body, entity, sub_shape, point (WorldPosition), normal, fraction,
                           flags: Deferred|Truncated|InitialOverlap */ }
pub enum Window { W1, W2 }
impl QueryGate {
    pub fn submit(&self, window: Window, batch: &QueryBatch) -> QueryTicket;
    pub fn read(&self, ticket: QueryTicket, out: &mut HitColumns, post: Option<fn(&HitRef) -> Keep>) -> QueryReport;
    pub fn run_at_step(&self, step: TickIndex, view: &StepView<'_>, batch: &QueryBatch, out: &mut HitColumns) -> QueryReport; // P9 lag compensation (D-4)
}

// ---------------- t3dd_physics_events ----------------
#[derive(Event)] pub struct ContactBegan { pub a: BodyKey, pub b: BodyKey, pub entity_a: EntityHandle,
    pub entity_b: EntityHandle, pub sub_a: u32, pub sub_b: u32, pub point: t3dd_math::WorldPosition,
    pub normal: t3dd_math::Vec3, pub impulse: f32, pub rel_velocity_before: t3dd_math::Vec3,
    pub rel_velocity_after: t3dd_math::Vec3, pub mass_a: f32, pub mass_b: f32, pub penetration: f32,
    pub material_a: u16, pub material_b: u16, pub flags: ContactFlags /* Report, Swept */ } // fields beyond the library's 7 words wait for D-7
#[derive(Event)] pub struct ContactEnded { pub a: BodyKey, pub b: BodyKey, pub sub_a: u32, pub sub_b: u32, pub flags: EndFlags /* Destroyed */ }
// ContactPersisted, ContactHit (#[event(presentation)] for sound and sparks), SensorEntered, SensorLeft,
// BodySlept, BodyWoke, JointBroken, RagdollStruck, RegionRebased, CapacityExceeded: same shape rules.
pub fn translate_events(reader: &EventReader<'_>, ids: &IdTable, out: &mut EventQueues); // keeps the buffer's order
pub fn sweep_sensors(fast: &FastBodies, gate: &QueryGate) -> QueryTicket;                // window W2

// ---------------- t3dd_physics_bodies ----------------
#[derive(Component)] #[component(predicted)] pub struct BodyMotion { pub linear: t3dd_math::Vec3, pub angular: t3dd_math::Vec3 }
#[derive(Component)] #[component(toggle, predicted)] pub struct BodyAwake;
#[derive(Component)] pub struct BodyDesc { pub kind: BodyKind, pub shapes: ShapeListRef, pub material: u16,
    pub profile: u16, pub motion_quality: MotionQuality, pub mass: Option<f32>, pub locked_axes: AxisMask,
    pub gravity_scale: f32, pub events: EventMask, pub floats: bool }
pub enum BodyKind { Static, Kinematic, Dynamic, Sensor { support: SensorSupport } }
pub enum SensorSupport { Fixed, Moving, MovingSeesStatics }
pub enum MotionQuality { Discrete, LinearCast } // the library's CCD flag
#[derive(Component)] #[component(role = "runtime")] pub struct BodyLink(pub BodyKey);
#[derive(Component)] pub struct ResimThresholds { pub position: f32, pub rotation: f32, pub velocity: f32, pub angular_velocity: f32 }
#[derive(Resource)] #[resource(predicted)] pub struct Regions { /* origins, cells, fixed capacity */ }
#[derive(Resource)] pub struct PhysicsInputs { /* per-step queues filled by dated actions */ }
pub struct PhysicsWorlds { /* one t3dd_physics_backend::World per region; owned by the module */ }

// ---------------- t3dd_physics_replay ----------------
pub struct ReplaySet { pub replayed: Vec<BodyKey> /* reserved capacity */, pub followed: Vec<BodyKey>, pub from: TickIndex }
pub fn choose_replayed_islands(states: &ReceivedStates, step: TickIndex, view: &StepView<'_>,
                               thresholds: &ResimSettings, out: &mut ReplaySet) -> ChooseReport; // reads SolverState at step k through the view
#[derive(Resource)] #[resource(predicted)] pub struct SolverState { /* engine state of the active islands, island membership; fixed capacity (RollbackCopy) */ }
#[derive(Component)] #[component(predicted)] pub struct RegionDigest(pub t3dd_collections::ContentHash); // covered by world.get_fingerprint

// ---------------- t3dd_physics_character ----------------
#[derive(Component)] #[component(predicted)] pub struct CharacterState { /* §3.13.2 */ }
pub enum CharacterKind { Fast { light: bool }, Simulated }
pub struct GroundContact { pub normal: t3dd_math::Vec3, pub body: BodyKey, pub material: u16, pub walkable: bool } // read from the library's character (D-14)
pub struct CharacterForce { pub source: u16, pub accel: t3dd_math::Vec3, pub until: TickIndex }           // m/s², dated action
pub enum HoldConstraint {                                                                            // two-sided, dated action
    Axis { origin: t3dd_math::WorldPosition, dir: t3dd_math::Vec3 },
    Curve { path: u32 /* path id from P6 navigation or the game */ },
    Tether { anchor: t3dd_math::WorldPosition, max_m: f32 },
}
pub struct CapsuleLimits { pub height: f32, pub radius: f32, pub max_speed: f32, pub max_accel: f32, pub gravity_scale: f32 } // dated action
pub struct CharacterSteer { pub direction: t3dd_math::Vec3, pub vertical_impulse: f32 }                   // one dated action per step
pub fn project_on_holds(free_velocity: t3dd_math::Vec3, position: t3dd_math::WorldPosition,
                        holds: &[HoldConstraint]) -> t3dd_math::Vec3; // pure; contacts are the library's
pub fn late_present_character(state: &CharacterState, input: &RawInputView, world: &World) -> t3dd_math::WorldAffine; // D-14 preview; writes nothing

// ---------------- t3dd_physics_ragdoll ----------------
#[derive(Component)] pub struct RagdollTargets { /* columns: joint local rotation, body weight, part_profile (u8 per part); fixed capacity */ }
#[derive(Component)] pub struct RagdollBlendedPose { /* columns: blended body pose, model space; written by physics.collect only */ }
pub enum RagdollMode { Animated, Driven, Limp, Asleep } // the library's RAGDOLL_ANIMATED, ACTIVE, LIMP, ASLEEP
#[derive(Component)] #[component(predicted)] pub struct RagdollState { pub mode: RagdollMode, pub broken: JointMask }

// ---------------- t3dd_physics ----------------
pub static MODULE: ModuleDecl;            // name "physics", systems of §3.7.1, settings of §9, commands of §9
pub fn physics_module() -> &'static ModuleDecl;
#[derive(Component)] pub struct PhysicsCachePlayer { pub cache: AssetRef, pub mode: CachePlayMode, pub time: SequenceTime, pub speed: f32 } // §3.16.2, src/cache/
pub enum CachePlayMode { Visual, Kinematic }

// ---------------- t3dd_physics_bodies (fields, §3.16.1) ----------------
#[derive(Component)] #[component(predicted)] pub struct PhysicsField { pub volume: FieldVolume, pub falloff: FieldFalloff,
    pub direction: FieldDirection, pub action: FieldAction, pub magnitude: f32, pub filter: ProfileId,
    pub duration: FieldDuration, pub seed: u64 } // one FIELD word per step (D-16); fixed size, Copy
pub enum FieldAction { Impulse, Force, VelocityTarget, Wake, Sleep, Freeze, Kill, Strain, Anchor }

// ---------------- t3dd_physics_cook ----------------
pub struct PhysicsCookKind;              // implements t3dd_asset::CookKind (spec 018 §4.2): steps shape (via joltCook), ragdoll, support_graph
pub static PHYSICS_COOK_KIND: PhysicsCookKind; // registered in the KindTable of the cook service; its key is the service's ActionKey
```

Toutes les commandes de §9 sont déclarées par la macro de `commandes.md` dans les crates qui
possèdent leur état ; `t3dd_physics` les rassemble dans la déclaration du module.

**Les erreurs du pont et leurs codes.**

| Variante de `BridgeError` | Code rendu par la commande ou le journal | Quand |
|---------------------------|------------------------------------------|-------|
| `UnknownBody` | `physics.body_unknown` | `BodyKey` périmé ou d'une autre région |
| `CapacityExceeded { kind, need }` | `physics.capacity_exceeded` | création au-delà du plafond ; débordement d'un pas |
| `InvalidShape { reason }` | `physics.uncooked_shape` ou `physics.backend_refused` | données cuites absentes, d'une autre clé, ou refusées |
| `InvalidInput { field }` | `physics.backend_refused` | valeur non finie, masse nulle d'un dynamique, échelle invalide |
| `RegionUnknown` | `physics.region_out_of_range` | région détruite ou jamais créée |
| `Unsupported { what }` | `physics.backend_refused` | sorte de liaison ou opération que la bibliothèque n'offre pas encore (demande en cours) ; la raison est dite |
| `LayoutMismatch` | `physics.layout_mismatch` | `jolt_layout_digest` n'est pas celui du pont |
| `Refused`, `Diverged` | `physics.body_refused`, `physics.body_diverged` | corps rendu par `jolt_refused` ou `jolt_diverged` |

**Ce que l'API garantit.**
- Une fonction qui rend `Err` n'a rien changé (contrat d'erreur classique d'une API Rust).
- Les valeurs non finies sont refusées **avant** la bibliothèque, par le pont, quelle que soit la
  bibliothèque (Rapier 0.35 met en quarantaine les corps non finis, journal du 2026-08-02 ; nous les
  refusons à l'entrée).
- Aucun type de l'API ne nomme la bibliothèque du moteur, hors de `t3dd_physics_backend`.
- Aucune fonction de l'API n'alloue dans un pas, sauf ce que son nom dit (`grow`, la cuisson).
- Toute fonction appelée depuis une tâche du solveur est pure et `Sync`.


## 6. Mémoire

| Donnée | Disposition | Allocateur | Durée de vie | Sur le chemin d'une frame ? |
|--------|-------------|------------|--------------|-----------------------------|
| `BodyMotion`, `BodyAwake`, `Placement` | colonnes de l'ECS (SoA), blocs | stockage de l'ECS | entité | écrits par lots, sans allocation |
| `BodyDesc`, `BodyLink` | colonnes de l'ECS | stockage de l'ECS | entité | lus par lots |
| tampons de commande, de poses et d'événements | tampons de la bibliothèque (`jolt_buffer`), un jeu par région | tas de la bibliothèque, réservé au démarrage et au service | région | aucune allocation en régime |
| mémoire temporaire du moteur | prêt `TaskScratch` du `WorkerArena` de chaque fil | `t3dd_alloc` (`arena.rs`) | étape | aucune allocation sur le tas |
| état de la bibliothèque | interne, capacités fixées à `jolt_init` | tas de la bibliothèque (hors pas ; D-2 pour l'allocateur de l'appelant) | région | aucune allocation dans le pas (capacités) |
| lots de requêtes | colonnes à capacité gardée, par demandeur | tas, à la création du demandeur | demandeur | sans allocation |
| table de matériaux, profils, réponses | tableaux à capacité fixe | `RollbackCopy` | monde | lus sans copie |
| `SolverState`, `RegionDigest` | ressource et composant prédits, capacité fixe (`physics.solver_state.max_bytes`) | `RollbackCopy` de l'ECS ; segments de la photo du monde | monde | écriture sans allocation |
| liste des collisionneurs d'effets | colonnes, double tampon | tas ; copie GPU par P2 | session | sans allocation |
| formes cuites | données de Jolt, comptées dans la bibliothèque | tas de la bibliothèque, au chargement | asset | jamais créées dans le pas |

**Budget d'allocation par pas** : zéro, pas de service exclu (C-2). Les croissances (capacités, lots,
anneaux) ont lieu au lot de service, comptées, hors de la fenêtre du test de C-2.

**Quand rien ne change** : aucune écriture, aucune copie, aucune publication (§3.7.8).

**Ce que pèse un corps** (calcul de taille, à mesurer par `bench/physique-memoire`) :

| Corps | Données de jeu (ECS) | Bibliothèque |
|-------|---------------------:|---------|
| fixe | `Placement` 56 + `BodyDesc` ≈ 32 + `BodyLink` 8 ≈ 96 o | le corps de Jolt, sans données de mouvement (spec flux F point 1), sa feuille de phase large, son emplacement |
| dynamique | ≈ 96 o + `BodyMotion` 24 + 1 bit ≈ 120 o ; un corps actif en écrit 80 par pas (`Placement` 56, `BodyMotion` 24) | le corps et ses données de mouvement, sa feuille, son emplacement |

Unreal tient deux copies complètes par corps, formes, matériaux et filtres compris (PHY-F6) : la
comparaison se fait au banc, sur la même scène, octets par corps.

**Mémoire au démarrage et au service.** Ce qui se réserve hors de la frame, et la règle qui en donne la
taille (jamais une valeur supposée de la machine, DEC-105) :

| Réserve | Règle de taille |
|---------|-----------------|
| capacités d'une région | `physics.capacity.*` à `auto`, du contenu chargé |
| tampons de commande et de poses | capacités de la région |
| tampon d'événements | `physics.events.capacity_per_step` |
| `SolverState` | `physics.solver_state.max_bytes`, dans la borne de la photo du monde |
| arènes des fils | celles de `t3dd_alloc` ; la politique d'arène (`ArenaPolicy`) dit ce qu'un dépassement fait |
