# Monde ouvert — 4. API publique ; 5. Modèle d'exécution ; 6. Mémoire ; 9. Commandes et réglages (partie 4)

Index : [003-monde-ouvert-sommaire-et-validation.md](003-monde-ouvert-sommaire-et-validation.md)

## 4. API publique

Aucune générique publique. Les types de `t3dd_ecs`, `t3dd_math`, `t3dd_asset` et `t3dd_streaming`
sont nommés par leurs chemins publics.

```rust
// t3dd_world — module `world`
pub struct WorldService { /* owned by the module `world` */ }

pub struct GridId(u8);
pub struct ChunkId(u32);                                   // index in the cooked world index
pub struct ContentLayerId(u8);                             // at most 64 per world
pub struct HlodLayerId(u16);

pub enum GridDims { Two, Three }
pub struct GridDesc { pub name: NameKey, pub cell_m: f64, pub levels: u8, pub range_m: f64,
                      pub dims: GridDims, pub priority: u8, pub client_only: bool }

#[derive(Component)]
pub struct StreamingSource { pub shape: SourceShape, pub target: SourceTarget, pub priority: u8,
                             pub grids: GridMask, pub predict: bool, pub blocking_first_frame: bool }
pub enum SourceShape { Sphere { radius_m: f32 }, Cone { radius_m: f32, half_angle_rad: f32 } }
pub enum SourceTarget { Loaded, Active }

pub enum ChunkState { Absent, Requested, Read, Prepared, Loaded, Active, Leaving, Cancelled, Failed(ErrorCode) }
pub enum LatePolicy { Degrade, Slow, Block }
pub enum LayerState { Unloaded, Loaded, Active }
pub enum OriginMode { Absolute, Rebased }

pub struct ChunkInfo { pub key: CellKey, pub grid: GridId, pub layers: LayerMask, pub state: ChunkState,
                       pub bytes: u64, pub entities: u32, pub instances: u32, pub content: ContentHash }
pub struct StreamStatus { pub inflight_bytes: u64, pub inflight_budget: u64, pub queued: u32,
                          pub late: u32, pub activate_ms_p99: f32, pub latency_ms: f32 }

impl WorldService {
    pub fn chunk(&self, id: ChunkId) -> Option<ChunkInfo>;                 // lock-free read of the published copy
    pub fn chunks_in(&self, area: &WorldBox, out: &mut Vec<ChunkId>);     // outside a frame (tools, commands)
    pub fn state_of(&self, key: CellKey, grid: GridId) -> ChunkState;
    pub fn stream_status(&self) -> StreamStatus;
    pub fn force(&self, id: ChunkId, target: SourceTarget) -> Result<(), WorldError>;   // dated command
    pub fn release(&self, id: ChunkId);
    pub fn set_layer(&self, layer: ContentLayerId, state: LayerState) -> Result<(), WorldError>; // dated
    pub fn promote(&self, instance: InstanceRef) -> Result<Entity, WorldError>;         // same frame, no jump
    pub fn render_origin(&self) -> WorldPosition;
    pub fn cell_offsets(&self) -> &CellOffsetTable;                       // read by 014 and 024
    pub fn hlod_mask(&self) -> &HlodMask;                                  // read by the sort pass of 014
}

pub struct ObjectBirth { pub id: StableId, pub placement: ObjectPlacement }   // ObjectPlacement: 030
pub fn placed_object_id(world_seed: u64, cell: CellKey, rule: AssetId, rank: u32) -> StableId; // pure

pub trait DeltaMigration: Send + Sync {                                   // registered by a game module
    fn rule(&self) -> AssetId;
    fn migrate(&self, from: ContentHash, to: ContentHash, delta: &CellDeltaRead<'_>,
               ids: &[StableId], out: &mut CellDeltaWrite<'_>) -> Result<(), WorldError>;
}

pub enum WorldError { Off, UnknownChunk, UnknownLayer, NotAnInstance, LayerLimit, BaseMismatch,
                      ServerOnly, Io(ErrorCode) }
```

```rust
// t3dd_world_build — tool, never in a shipped build
pub struct BuildInputs<'a> { pub scene: &'a SceneRead<'a>, pub grids: &'a [GridDesc], pub hlod: &'a [HlodLayerDesc] }
pub fn assign_cells(inputs: &BuildInputs<'_>, out: &mut CellAssignment) -> Result<AssignReport, BuildError>;  // pure
pub fn write_index(assign: &CellAssignment, out: &mut IndexWriter) -> Result<(), BuildError>;
pub fn write_index_patch(old: &WorldIndexRead<'_>, assign: &CellAssignment, out: &mut IndexWriter) -> Result<(), BuildError>;
pub fn plan_hlod(assign: &CellAssignment, layers: &[HlodLayerDesc], out: &mut Vec<HlodTask>);  // keys only
pub fn run_hlod_task(task: &HlodTask, ctx: &mut BuildContext<'_>) -> Result<HlodCell, BuildError>;
pub fn build_minimap_tile(cell: CellKey, ctx: &mut BuildContext<'_>) -> Result<(), BuildError>;
```

Codes d'erreur publics (domaine `world`) : `world.off`, `world.unknown_chunk`, `world.unknown_layer`,
`world.not_an_instance`, `world.layer_limit` (plus de 64 couches), `world.base_mismatch`,
`world.server_only`, `world.cluster_too_large`, `world.hlod.gpu_unavailable`, `world.hlod_over_budget`.

## 5. Modèle d'exécution

| Étape | Où | Quand | Parallèle ? |
|---|---|---|---|
| lecture des sources, quantum | nœud `world.sources` de la piste du monde | chaque pas ; coût d'une comparaison par source si rien ne change | oui, par blocs de sources |
| cellules voulues | tâche de fond (worker), arène de tâche | seulement si un quantum, une couche ou une source change | oui, par grille |
| file, demandes à 017 | nœud `world.queue` | si l'ensemble voulu a changé ou si 017 a fini une lecture | non (petit, trié) |
| lecture et préparation | 017 (`prepare`), tâches de fond | en fond | oui |
| entrée et sortie | nœud exclusif `world.activate` au point de service, sous budget | si une tranche attend | oui à l'intérieur (colonnes, blocs) |
| masque du lointain, table des décalages | nœud `world.publish` | si une cellule devient prête ou sort ; si la caméra change de cellule | non (bits) |
| partitions de la structure de rayons | 014, file de calcul asynchrone, sous `world.rt.build_budget_fraction` | à l'entrée ou à la sortie d'un morceau (§3.6.3) | oui (par partition) |
| écriture des écarts | tâche de fond d'écriture | à la sortie ou à la sauvegarde | oui, par région |
| construction du lointain, carte réduite | `t3dd_world_build`, cuisson de 018 | hors jeu | oui, réparti |

**Sans travail, aucun nœud.** Le graphe de pas n'exécute pas un nœud sans travail (drapeau de piste,
boucle P1). Joueur immobile, rien en vol : les nœuds du monde ne tournent pas (`idle_world_costs_nothing`).

**Aucun verrou sur le chemin d'une image.** L'état publié des morceaux est une copie lue sans verrou
(même méthode que `ResidentView` de 017). Les commandes écrivent dans une file lue au point de service.

**Pipelining (D3).** La préparation du morceau tourne pendant les pas N et N+1 ; l'entrée a lieu au pas
N+k daté ; le rendu lit la présentation publiée au pas N+k pendant que la carte dessine N+k−1.

## 6. Mémoire

| Donnée | Taille | Durée de vie | Allocation |
|---|---|---|---|
| index des morceaux | ~112 o par morceau, projeté | partie | mémoire projetée (017) |
| état des morceaux | 16 o par morceau suivi (actif, en vol, chargé) | partie | table réservée au départ (`world.max_tracked_chunks`, défaut `auto` = 4 × morceaux visés à la portée maximale) |
| file | 24 o par demande | partie | anneau réservé |
| sources | 64 o par source | entité | composant de l'ECS |
| lots de préparation | taille du morceau | du `prepare` à l'entrée | lots de création réemployés (ECS 053) ; tampons de 017 |
| masque du lointain | 1 bit par fille de cellule dessinée | image publiée | double tampon réservé |
| table des décalages | 16 o par cellule proche | image publiée | double tampon réservé |
| index des descripteurs (éditeur) | ~64 o par objet | session d'édition | projeté |
| écarts en attente d'écriture | taille des écarts | jusqu'à l'écriture | arène d'écriture |

**Ordre de grandeur, calculé.** Une portée de 256 m sur des cellules de 64 m en 2D touche ~64
cellules au niveau 0 et ~16 à chaque niveau plus haut : ~150 morceaux actifs par source et par jeu de
couches. Pour 16 sources (serveur), ~2 400 morceaux suivis, soit ~38 Kio d'état. L'index de 10⁶
morceaux est projeté : seules ses pages touchées résident.

**Zéro allocation** dans `world.sources`, le calcul des cellules voulues, `world.queue`,
`world.activate` et `world.publish` (C-2, essais au §12).

## 9. Surface de commande

Domaine `world`. Toutes les commandes passent par le registre de P1 : terminal, MCP, UTCP.

### 9.1 Lectures

| Commande | Arguments | Résultat |
|---|---|---|
| `world.status` | — | module actif ou non ; grilles ; morceaux par état ; origine |
| `world.grid.list` | — | grilles : nom, cellule, niveaux, portées, dimension |
| `world.cells.list` | `area?` (boîte `f64`), `grid?`, `state?`, `level?` | morceaux : clé texte, état, octets, couches |
| `world.cell.get` | `key` (forme texte `L3:12,-4,0`), `grid?` | descripteur, état, dépendances, lointain, écart |
| `world.stream.status` | — | `StreamStatus` ; latence lue de 017 ; file triée (20 premiers) |
| `world.position.get` | `entity` | position `f64`, clé de cellule |
| `world.render_origin.get` | — | origine de rendu `f64`, cellule de la caméra, mode d'origine |
| `world.index.find` | `text?`, `kind?`, `area?`, `layer?` | objets du monde entier, même non chargés (éditeur) |

### 9.2 Sources

| Commande | Arguments | Effet |
|---|---|---|
| `world.source.add` | `at` (`f64`), `shape`, `target`, `priority`, `grids?` | crée une entité source ; rend son identité |
| `world.source.move` | `source`, `at`, `jump?` | déplace ; `jump` coupe la prédiction |
| `world.source.remove` | `source` | retire |
| `world.source.list` | — | sources, vitesse, rayon prédit |

### 9.3 Cellules et couches

| Commande | Arguments | Effet |
|---|---|---|
| `world.cell.load` | `key`, `grid?`, `target?` | force la présence (datée en réseau) |
| `world.cell.release` | `key`, `grid?` | lève le forçage |
| `world.position.set` | `entity`, `at` (`f64`) | place l'entité (commande de scène de 006, passe par ici pour la clé) |
| `world.layer.list` | — | couches : état, état initial, origine (monde ou injectée) |
| `world.layer.set_state` | `layer`, `state` | change l'état (datée ; serveur) |

### 9.4 Lointain

| Commande | Arguments | Effet |
|---|---|---|
| `world.hlod.status` | `area?` | cellules de lointain : à jour, périmées, en construction, hors budget |
| `world.hlod.build` | `area?`, `all?` | lance la construction en travail de fond (`job.*`) |
| `world.hlod.force_level` | `level` (−1 = auto) | force un niveau, pour comparer |
| `world.hlod.show` | `bool` | montre ou cache le lointain (diagnostic) |

### 9.5 Objets posés et écarts

| Commande | Arguments | Effet |
|---|---|---|
| `world.instance.promote` | `instance` | instance → entité, même image |
| `world.placed.bake` | `key`, `ids` | copie des objets posés dans la scène (éditeur) |
| `world.delta.list` | `area?` | cellules avec écart : taille, base, à jour ou non |
| `world.delta.get` | `key` | entrées de l'écart |
| `world.delta.clear` | `key` | efface l'écart (outil, annulable) |
| `world.delta.migrate` | `rule?` | relance les migrations déclarées |

### 9.6 Édition

| Commande | Arguments | Effet |
|---|---|---|
| `world.region.load` | `name`, `box` | projette les objets de la boîte (006) |
| `world.region.unload` | `name` | retire |
| `world.region.list` | — | régions de l'utilisateur |
| `world.pin.add`, `world.pin.remove` | `objects` | épingle, désépingle |
| `world.minimap.get` | `area?` | tuiles de la carte réduite |
| `world.minimap.build` | `area?` | reconstruit en fond |
| `world.stream.preview` | `source` | simule une source dans l'éditeur, sans charger le jeu |
| `world.subworld.edit_begin` | `placement`, `target?` (`source` ou `override`) | édition en place du sous-monde, dans son contexte (§3.13) |
| `world.subworld.edit_commit` | — | enregistre le document du sous-monde ; morceaux et lointain marqués périmés |
| `world.subworld.edit_cancel` | — | annule par l'historique de 006 |
| `world.subworld.placements` | `subworld` | placements : total, chargés, cellules |
| `world.index.check` | — | vérifie l'index contre la scène (outil) |

### 9.7 Événements du domaine

| Événement | Charge | Abonnés typiques |
|---|---|---|
| `world.cell_loaded` | clé, grille, version | diagnostic |
| `world.cell_activated` | clé, grille, version, pas | navigation (T-IA-4), son, jeu |
| `world.cell_deactivating` | clé, grille, pas | navigation, jeu (sauvegarde) |
| `world.cell_unloaded` | clé, grille | diagnostic |
| `world.stream_late` | clé, source, retard ms | jeu, diagnostic |
| `world.layer_changed` | couche, état, pas | jeu, réseau |
| `world.hlod_over_budget` | cellule, triangles | éditeur |
| `world.cluster_too_large` | objets, taille | éditeur |

## Réglages

Tous déclarés avec un défaut (règle n°4). « niveau » = défaut par niveau de rendu, valeurs fixées par
369.

| Réglage | Défaut | Origine du défaut |
|---|---|---|
| `world.grid.main.cell_m` | 64 | tuile de 030 ; banc `prep-monde-cle` |
| `world.grid.main.levels` | 6 | 64 à 2 048 m |
| `world.grid.main.range_m` | 256 (niveau) | quatre cellules ; 369 |
| `world.grid.main.dims` | `2d` | monde de surface |
| `world.grid.level_range_factor` | 2 | doublement, comme la taille |
| `world.grid.fit_tolerance` | 0,25 | constat de lecture (étude `001`) ; banc `prep-monde-cle` |
| `world.grid.cluster_max_m` | 256 | quatre cellules |
| `world.source.velocity_smoothing` | 0,2 | lissage exponentiel d'un pas sur cinq |
| `world.source.predict_max_factor` | 3 | borne la prédiction à 278 m/s (T-MON-4) |
| `world.source.quantum_m` | `auto` (cellule ÷ 4) | D16 |
| `world.source.quantum_deg` | 10 | constat de lecture ; banc `prep-monde-prediction` |
| `world.stream.hysteresis` | 0,15 | entre 0,1 (constat PCG) et 0,25 ; banc `prep-monde-prediction` |
| `world.stream.min_dwell_s` | 2 | banc `prep-monde-prediction` |
| `world.stream.inflight_bytes` | `auto` | débit mesuré de 017 × horizon |
| `world.stream.inflight_horizon_s` | 0,25 | banc `prep-monde-prediction` |
| `world.stream.memory_fraction` | 0,25 | part de la mémoire de streaming de 017 |
| `world.activate.budget_fraction` | 0,08 de la période d'image (niveau) | ~0,67 ms à 120 Hz ; seuils et débit exigé au §3.6.1 et §3.6.2 ; banc `prep-monde-activation` |
| `world.rt.build_budget_fraction` | 0,05 du temps de la carte (niveau) | §3.6.3 ; banc `prep-monde-rayons` |
| `world.rt.fallback_max_frames` | 8 | repli sans structure partitionnée (§3.6.3) |
| `world.subworld.dim_context` | vrai | édition en place (§3.13) |
| `world.late.policy` | `degrade` | Q-2 |
| `world.late.slow_factor` | 0,5 | politique `slow` |
| `world.first_frame.wait` | vrai | notion de Trillion3D ; écran de chargement net |
| `world.server.stream` | vrai | EX-6 |
| `world.server.extra_range_m` | 64 | une cellule |
| `world.server.linger_s` | 30 | banc `cmp-traversee` serveur |
| `world.server.presentation` | `physics_nav` | serveur sans rendu |
| `world.hlod.enabled` | vrai | — |
| `world.hlod.fade_frames` | 4 (niveau) | 032 lisse le tramage |
| `world.hlod.max_triangles_per_cell` | niveau | 369 ; leçon de Trillion3D |
| `world.hlod.atlas_max_px` | niveau (1 024 au niveau moyen) | Trillion3D ; 369 |
| `world.hlod.collision_max_triangles` | 2 048 | coque grossière ; banc `prep-monde-lointain` |
| `world.layer.logic` | `all` | INV-5 de l'étude |
| `world.delta.region_cells` | 32 | T-MON-15 ; banc `prep-monde-ecarts` |
| `world.origin.mode` | `absolute` | T-MON-1, T-MON-3 |
| `world.origin.rebase_m` | 4 096 | `f32` garde ~0,5 mm à 4 km |
| `world.max_tracked_chunks` | `auto` | §6 |
| `world.editor.show_hlod` | vrai | EX-15 |

**Constantes gardées en dur, avec leur raison.** Le niveau 63 réservé à la cellule permanente (format
de `CellKey`) ; 64 couches de contenu par monde (un mot de 64 bits par morceau ; au-delà, refus dit) ;
8 bits d'index de fille par grappe (8 filles au plus en 3D) ; 24 bits d'index d'objet par cellule
(16 M objets ; au-delà, la cuisson coupe la cellule). Ce sont des formats, pas des comportements.
