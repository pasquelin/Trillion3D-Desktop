# physique — 3.19 Données cuites et grand monde ; 4. API publique ; 6. Mémoire
Index : [physique](009-physique-sommaire-et-validation.md)

### 3.19 Données de collision cuites (EX-29, EX-37, Q-22)

#### 3.19.1 Source stable, cuit rapide

| | Source | Cuit |
|---|---|---|
| Ce que c'est | la description d'une forme dans notre format : primitives, sommets d'enveloppe, triangles, hauteurs, matériaux, poupée, graphe de soutien | les données prêtes pour le module Jolt et pour l'index |
| Format | à nous, décrit par la réflexion, versionné, migré par les règles de `scene.md` | binaire du solveur plus nos tables, jamais le format principal |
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

**Les pas de la sorte `physics`** (`CookKind::steps`) : `shape` (une forme), `cell_leaves` (les feuilles fixes
d'une cellule, triées sur une courbe de Morton, qui lit les sorties `shape` de ses corps), `ragdoll`, `support_graph`.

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
| feuilles fixes d'une cellule | la suite des feuilles fixes, triée sur une courbe de Morton, sans nœuds (§3.8.2) | une donnée de la cellule |
| points de flottaison | quelques points et leur part de volume | §3.18 |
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
  sans faire monter le plancher du rejeu (`ecs.md` §3.22.2, T-MON-5).
- Leur arbre d'index arrive cuit ; la région qui contient la cellule le nomme dans son instantané.
- Les positions `f64` de la cellule deviennent des `f32` relatives à l'origine de la région à l'entrée,
  et redeviennent `f64` à la sortie (§3.5).
- Une cellule qui sort retire ses corps fixes en un lot, ses feuilles d'index d'un bloc.
- Banc `prep-physique-statique` : 10⁵, 10⁶, 2·10⁶ fixes, un arbre contre un arbre par cellule.

## 4. API publique

Esquisses de signatures, sans générique dans les API publiques entre crates (D14) : l'interface du
solveur est un objet de trait ; les lots sont des structures à colonnes.

```rust
// ---------------- t3dd_physics_solver ----------------
pub struct BodyKey { /* region: u8, index: u24, generation: u32 */ }
pub struct RegionId(u8);
pub enum BodyKind { Static, Kinematic, Dynamic, Sensor { support: SensorSupport } }
pub enum SensorSupport { Fixed, Moving, MovingSeesStatics }
pub enum MotionQuality { Discrete, LinearCast }
pub struct ShapeId(u64);                 // a cooked shape held by the backend
pub struct FilterWord { pub profile: u16, pub flags: u16 }
pub struct LocalPose { pub position: t3dd_math::Vec3, pub rotation: t3dd_math::Quat } // f32, region-relative

/// Columns of one region's input for one step, sorted by BodyKey then by entry kind.
pub struct InputBatch { /* destroys, creates, shapes, kinds, poses, velocities, forces, impulses,
                           kinematic targets, wakes, sleeps, joints, joint changes; fixed capacity */ }
/// Columns of one region's output for one step, sorted by BodyKey.
pub struct OutputBatch { /* active bodies (key, pose, linear, angular), fell asleep, woke,
                            islands (key lists), pairs added, pairs removed (with contact data),
                            joint impulses, overflow report */ }

pub struct RegionConfig { pub origin: t3dd_math::WorldPosition, pub capacities: Capacities,
                          pub gravity: t3dd_math::Vec3, pub determinism: DeterminismLevel }
pub struct Capacities { pub bodies: u32, pub pairs: u32, pub contacts: u32 }
pub enum DeterminismLevel { Machine, CrossPlatform }

/// Pure rules the solver may call from its tasks. No world access. Implemented by t3dd_physics_rules.
pub trait ContactRules: Sync {
    fn pair_response(&self, a: FilterWord, b: FilterWord) -> PairResponse;   // weakest side, symmetric
    fn combine(&self, a: MaterialRef, b: MaterialRef) -> CombinedMaterial;    // symmetric, versioned
}
/// An engine-owned substep hook (vehicles). Never game code.
pub trait SubstepHook: Send + Sync {
    fn bodies(&self) -> &[BodyKey];
    fn run(&self, substep: u32, dt: f32, states: &BodyStatesView, forces: &mut ForceSink);
}

/// Task adapter: every task the solver makes becomes a child of the calling node.
pub trait SolverTasks: Send + Sync {
    fn max_concurrency(&self) -> u32;
    fn spawn_batch(&self, jobs: &[SolverJob]);        // fixed-load tasks of the scheduler
    fn wait_helping(&self, barrier: &SolverBarrier);  // runs tasks while waiting
}

pub trait SolverBackend: Send {
    fn name_and_version(&self) -> (&'static str, &'static str);
    fn create_region(&mut self, config: &RegionConfig) -> Result<RegionId, SolverError>;
    fn destroy_region(&mut self, region: RegionId) -> Result<(), SolverError>;
    fn rebase_region(&mut self, region: RegionId, new_origin: t3dd_math::WorldPosition) -> Result<(), SolverError>;
    fn grow(&mut self, region: RegionId, capacities: Capacities) -> Result<(), SolverError>; // service lot only
    fn create_shape(&mut self, cooked: &[u8]) -> Result<ShapeId, SolverError>;
    fn release_shape(&mut self, shape: ShapeId);
    fn apply_inputs(&mut self, region: RegionId, input: &InputBatch) -> Result<(), SolverError>;
    fn step(&mut self, region: RegionId, plan: &StepPlan<'_>, rules: &dyn ContactRules,
            hooks: &[&dyn SubstepHook], tasks: &dyn SolverTasks, scratch: &t3dd_alloc::TaskScratch<'_>,
            out: &mut OutputBatch) -> Result<StepReport, SolverError>;
    // pure shape tests, used by the query gate; no body lock, no world state
    fn shape_ray(&self, shape: ShapeId, pose: &LocalPose, ray: &LocalRay, opts: &FineOptions, out: &mut FineHits);
    fn shape_sweep(&self, shape: ShapeId, pose: &LocalPose, cast: &LocalSweep, opts: &FineOptions, out: &mut FineHits);
    fn shape_overlap(&self, shape: ShapeId, pose: &LocalPose, probe: &LocalProbe, opts: &FineOptions, out: &mut FineHits);
    fn shape_contains(&self, shape: ShapeId, pose: &LocalPose, point: t3dd_math::Vec3) -> bool;
    // rollback
    fn save_bodies(&self, region: RegionId, filter: &[BodyKey], out: &mut SolverStateBlob);
    fn restore_bodies(&mut self, region: RegionId, filter: &[BodyKey], blob: &SolverStateBlob) -> Result<(), SolverError>;
    fn follow(&mut self, region: RegionId, bodies: &[BodyKey], poses: &[LocalPose]) -> Result<(), SolverError>;
    fn unfollow(&mut self, region: RegionId, bodies: &[BodyKey]) -> Result<(), SolverError>;
    fn hash_state(&self, region: RegionId, filter: Option<&[BodyKey]>) -> t3dd_collections::ContentHash; // stored in RegionDigest
    // terrain
    fn set_heights(&mut self, region: RegionId, body: BodyKey, rect: HeightRect, heights: &[f32], materials: &[u16]) -> Result<(), SolverError>;
    fn diagnostics(&self, region: RegionId) -> SolverDiagnostics;
}
pub struct StepPlan<'a> { pub dt: f32, pub substeps: u32, pub extra_substeps: &'a [(IslandRef, u32)] /* borrowed from the step's plan */ }
pub struct StepReport { pub overflow: OverflowReport, pub islands_solved: u32, pub nanos_by_stage: StageNanos }
#[cfg(feature = "testing")] pub fn test_solver() -> Box<dyn SolverBackend>;

// ---------------- t3dd_physics_rules ----------------
#[derive(Resource)] #[resource(predicted)] pub struct MaterialTable { /* fixed capacity, version */ }
pub struct Material { pub id: u16, pub friction: f32, pub restitution: f32, pub rolling: f32,
                      pub surface_velocity: t3dd_math::Vec3, pub density: f32,
                      pub friction_weight: f32, pub restitution_weight: f32,
                      pub friction_mode: Combine, pub restitution_mode: Combine,
                      pub sleep_velocity: f32, pub sleep_time: f32, pub surface_tag: u16 }
pub enum Combine { Weighted, Average, Min, Max, Product, Geometric }
pub fn combine(a: &Material, b: &Material, pair: Option<&PairException>) -> CombinedMaterial; // pure, symmetric
pub enum Response { Ignore, Report, Block }     // ordered: Ignore < Report < Block
pub struct Profile { pub name: NameKey, pub channel: u8, pub responses: [u64; 2] /* 2 bits x 64 */ }
#[derive(Resource)] #[resource(predicted)] pub struct ResponseTable { /* 2 bits per profile pair */ }
pub fn pair_response(a: FilterWord, b: FilterWord, table: &ResponseTable) -> PairResponse; // weakest side

// ---------------- t3dd_physics_query ----------------
pub struct QueryGate { /* snapshot ring, leases */ }
pub enum QueryKind { Ray { thickness: f32 }, Sweep, Overlap, Point, Bounds }
pub enum QueryMode { Closest, All { max: u16 }, Any }
pub struct QueryBatch { /* columns: kind, shape, origin (WorldPosition), direction, distance, filter,
                           ignore list, flags, mode; fixed capacity, reused */ }
pub struct HitColumns { /* body, entity, sub_shape, point (WorldPosition), normal, distance, material,
                           face (Option), flags: Deferred|Truncated|CellPending|Stale|InitialOverlap */ }
pub struct SnapshotLease<'g> { /* holds one ring slot; released on drop */ }
impl QueryGate {
    pub fn lease_published(&self) -> SnapshotLease<'_>;
    pub fn lease_step(&self, step: TickIndex) -> Result<SnapshotLease<'_>, QueryError>; // predicted readers, past snapshots
    pub fn run(&self, lease: &SnapshotLease<'_>, batch: &QueryBatch, out: &mut HitColumns,
               post: Option<fn(&HitRef) -> Keep>, tasks: &TaskScope) -> QueryReport;
    pub fn run_on_leaves(&self, leaves: &LeafColumns, batch: &QueryBatch, out: &mut HitColumns, tasks: &TaskScope) -> QueryReport; // P9 lag compensation
}

// ---------------- t3dd_physics_events ----------------
#[derive(Event)] pub struct ContactBegan { pub a: BodyKey, pub b: BodyKey, pub entity_a: EntityHandle,
    pub entity_b: EntityHandle, pub sub_a: u32, pub sub_b: u32, pub point: t3dd_math::WorldPosition,
    pub normal: t3dd_math::Vec3, pub impulse: f32, pub rel_velocity_before: t3dd_math::Vec3,
    pub rel_velocity_after: t3dd_math::Vec3, pub mass_a: f32, pub mass_b: f32, pub penetration: f32,
    pub material_a: u16, pub material_b: u16, pub flags: ContactFlags /* Report, Swept */ }
#[derive(Event)] pub struct ContactEnded { pub a: BodyKey, pub b: BodyKey, pub sub_a: u32, pub sub_b: u32, pub flags: EndFlags /* Destroyed */ }
// ContactPersisted, ContactHit (#[event(presentation)] for sound and sparks), SensorEntered, SensorLeft,
// BodySlept, BodyWoke, JointBroken, RegionRebased, CapacityExceeded: same shape rules.
#[derive(Resource)] #[resource(predicted)] pub struct ContactPairs { /* sorted PairKey, fixed capacity */ }
pub fn diff_pairs(previous: &ContactPairs, added: &[PairKey], removed: &[PairKey], next: &mut ContactPairs, events: &mut PairEvents);
pub fn sweep_sensors(lease: &SnapshotLease<'_>, fast: &FastBodies, out: &mut SensorCrossings, tasks: &TaskScope);

// ---------------- t3dd_physics_bodies ----------------
#[derive(Component)] #[component(predicted)] pub struct BodyMotion { pub linear: t3dd_math::Vec3, pub angular: t3dd_math::Vec3 }
#[derive(Component)] #[component(toggle, predicted)] pub struct BodyAwake;
#[derive(Component)] pub struct BodyDesc { pub kind: BodyKind, pub shapes: ShapeListRef, pub material: u16,
    pub profile: u16, pub motion_quality: MotionQuality, pub mass: Option<f32>, pub locked_axes: AxisMask,
    pub gravity_scale: f32, pub events: EventMask, pub floats: bool }
#[derive(Component)] #[component(role = "runtime")] pub struct BodyLink(pub BodyKey);
#[derive(Component)] pub struct ResimThresholds { pub position: f32, pub rotation: f32, pub velocity: f32, pub angular_velocity: f32 }
#[derive(Resource)] #[resource(predicted)] pub struct Regions { /* origins, cells, fixed capacity */ }
#[derive(Resource)] pub struct PhysicsInputs { /* per-step queues filled by dated actions */ }
pub struct SolverWorlds { /* Box<dyn SolverBackend> and region table; owned by the module */ }

// ---------------- t3dd_physics_replay ----------------
pub struct ReplaySet { pub replayed: Vec<BodyKey> /* reserved capacity */, pub followed: Vec<BodyKey>, pub from: TickIndex }
pub fn choose_replayed_islands(states: &ReceivedStates, step: TickIndex, view: &StepView<'_>,
                               thresholds: &ResimSettings, out: &mut ReplaySet) -> ChooseReport; // reads SolverState at step k through the view
#[derive(Resource)] #[resource(predicted)] pub struct SolverState { /* engine state of the active islands, island membership; fixed capacity (RollbackCopy) */ }
#[derive(Component)] #[component(predicted)] pub struct RegionDigest(pub t3dd_collections::ContentHash); // covered by world.get_fingerprint

// ---------------- t3dd_physics_character ----------------
#[derive(Component)] #[component(predicted)] pub struct CharacterState { /* §3.13.2 */ }
pub enum CharacterKind { Fast { light: bool }, Simulated }
pub struct ContactPlane { pub normal: t3dd_math::Vec3, pub offset: f32 }                          // one-sided: do not enter
pub struct GroundContact { pub normal: t3dd_math::Vec3, pub body: BodyKey, pub material: u16, pub walkable: bool } // measured by the ground probe
pub struct CharacterForce { pub source: u16, pub accel: t3dd_math::Vec3, pub until: TickIndex }           // m/s², dated action
pub enum HoldConstraint {                                                                            // two-sided, dated action
    Axis { origin: t3dd_math::WorldPosition, dir: t3dd_math::Vec3 },
    Curve { path: u32 /* path id from P6 navigation or the game */ },
    Tether { anchor: t3dd_math::WorldPosition, max_m: f32 },
}
pub struct CapsuleLimits { pub height: f32, pub radius: f32, pub max_speed: f32, pub max_accel: f32, pub gravity_scale: f32 } // dated action
pub struct CharacterSteer { pub direction: t3dd_math::Vec3, pub vertical_impulse: f32 }                   // one dated action per step
pub fn project_on_constraints(free_move: t3dd_math::Vec3, planes: &[ContactPlane], holds: &[HoldConstraint],
                              iterations: u32) -> t3dd_math::Vec3; // pure; same result on every machine
pub fn late_present_character(state: &CharacterState, input: &RawInputView, lease: &SnapshotLease<'_>) -> t3dd_math::WorldAffine; // writes nothing

// ---------------- t3dd_physics_ragdoll ----------------
#[derive(Component)] pub struct RagdollTargets { /* columns: joint local rotation, body weight, part_profile (u8 per part); fixed capacity */ }
#[derive(Component)] pub struct RagdollBlendedPose { /* columns: blended body pose, model space; written by physics.collect only */ }
pub enum RagdollMode { Animated, Driven, Limp }
#[derive(Component)] #[component(predicted)] pub struct RagdollState { pub mode: RagdollMode, pub broken: JointMask }

// ---------------- t3dd_physics ----------------
pub static MODULE: ModuleDecl;            // name "physics", systems of §3.7.1, settings of §9, commands of §9
pub fn physics_module() -> &'static ModuleDecl;

// ---------------- t3dd_physics_cook ----------------
pub struct PhysicsCookKind;              // implements t3dd_asset::CookKind (spec 018 §4.2): steps shape, cell_leaves, ragdoll, support_graph
pub static PHYSICS_COOK_KIND: PhysicsCookKind; // registered in the KindTable of the cook service; its key is the service's ActionKey
```

Toutes les commandes de §9 sont déclarées par la macro de `commandes.md` dans les crates qui
possèdent leur état ; `t3dd_physics` les rassemble dans la déclaration du module.

**Les erreurs du solveur et leurs codes.**

| Variante de `SolverError` | Code rendu par la commande ou le journal | Quand |
|---------------------------|------------------------------------------|-------|
| `UnknownBody` | `physics.body_unknown` | `BodyKey` périmé ou d'une autre région |
| `CapacityExceeded { kind, need }` | `physics.capacity_exceeded` | création au-delà du plafond ; débordement d'un pas |
| `InvalidShape { reason }` | `physics.uncooked_shape` ou `physics.backend_refused` | données cuites absentes, d'une autre clé, ou refusées |
| `InvalidInput { field }` | `physics.backend_refused` | valeur non finie, masse nulle d'un dynamique, échelle invalide |
| `RegionUnknown` | `physics.region_out_of_range` | région détruite ou jamais créée |
| `Unsupported { what }` | `physics.backend_refused` | sorte de liaison ou opération que le moteur d'essai n'offre pas ; la raison est dite |

**Ce que l'API garantit.**
- Une fonction qui rend `Err` n'a rien changé (contrat d'erreur classique d'une API Rust).
- Les valeurs non finies sont refusées **avant** le solveur, par le pont, quelle que soit la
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
| lots d'entrée et de sortie | colonnes à capacité gardée, une paire par région | tas, réservé au démarrage et au service | région | aucune allocation en régime |
| mémoire temporaire du moteur | prêt `TaskScratch` du `WorkerArena` de chaque fil | `t3dd_alloc` (`arena.rs`) | étape | aucune allocation sur le tas |
| état du solveur | interne au solveur, capacités fixées à la région | allocateur donné au solveur (tas, hors pas) | région | aucune allocation dans le pas (capacités) |
| feuilles de l'index | colonnes de 64 octets alignées | tas, réservé à l'entrée de cellule (hors pas) | cellule ou région | refit sans allocation |
| nœuds et feuilles de l'arbre mixte | pages de taille fixe, copie sur écriture des seules pages touchées | tas, réserve de pages à capacité gardée | région | sans allocation |
| lots de requêtes | colonnes à capacité gardée, par demandeur | tas, à la création du demandeur | demandeur | sans allocation |
| `ContactPairs` | suite triée de `PairKey`, capacité fixe | `RollbackCopy` de l'ECS | monde | fusion linéaire en place |
| tampons d'événements par tâche | colonnes à capacité gardée | tas, au démarrage | session | sans allocation |
| table de matériaux, profils, réponses | tableaux à capacité fixe | `RollbackCopy` | monde | lus sans copie |
| `SolverState`, `RegionDigest` | ressource et composant prédits, capacité fixe (`physics.solver_state.max_bytes`) | `RollbackCopy` de l'ECS ; segments de la photo du monde | monde | écriture sans allocation |
| liste des collisionneurs d'effets | colonnes, double tampon | tas ; copie GPU par P2 | session | sans allocation |
| formes cuites | données du solveur, comptées dans la crate-frontière | tas du solveur, au chargement | asset | jamais créées dans le pas |

**Budget d'allocation par pas** : zéro, pas de service exclu (C-2). Les croissances (capacités, lots,
anneaux) ont lieu au lot de service, comptées, hors de la fenêtre du test de C-2.

**Quand rien ne change** : aucune écriture, aucune copie, aucune publication (§3.7.8).

**Ce que pèse un corps** (calcul de taille, à mesurer par `bench/physique-memoire`) :

| Corps | Données de jeu (ECS) | Index | Solveur |
|-------|---------------------:|------:|---------|
| fixe | `Placement` 56 + `BodyDesc` ≈ 32 + `BodyLink` 8 ≈ 96 o | 64 o de feuille + part des nœuds | le corps du solveur, sans données de mouvement (Jolt : un fixe n'en a pas, spec flux F point 1) |
| dynamique | ≈ 96 o + `BodyMotion` 24 + 1 bit ≈ 120 o ; un corps actif en écrit 80 par pas (`Placement` 56, `BodyMotion` 24) | 64 o + part des nœuds | le corps et ses données de mouvement |

Unreal tient deux copies complètes par corps, formes, matériaux et filtres compris (PHY-F6) : la
comparaison se fait au banc, sur la même scène, octets par corps.

**Mémoire au démarrage et au service.** Ce qui se réserve hors de la frame, et la règle qui en donne la
taille (jamais une valeur supposée de la machine, DEC-105) :

| Réserve | Règle de taille |
|---------|-----------------|
| capacités d'une région | `physics.capacity.*` à `auto`, du contenu chargé |
| lots d'entrée et de sortie | capacités de la région |
| tampons d'événements | `physics.events.capacity_per_step` |
| réserve de pages de l'arbre | l'arbre mixte de la capacité de la région, plus les versions de `physics.query.snapshots_kept` pas |
| `SolverState` | `physics.solver_state.max_bytes`, dans la borne de la photo du monde |
| arènes des fils | celles de `t3dd_alloc` ; la politique d'arène (`ArenaPolicy`) dit ce qu'un dépassement fait |
