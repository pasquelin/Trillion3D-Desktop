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
| `world.grid.fit_tolerance` | 0,25 | point de départ ; banc `prep-monde-cle` |
| `world.grid.cluster_max_m` | 256 | quatre cellules |
| `world.source.velocity_smoothing` | 0,2 | lissage exponentiel d'un pas sur cinq |
| `world.source.predict_max_factor` | 3 | borne la prédiction à 278 m/s (T-MON-4) |
| `world.source.quantum_m` | `auto` (cellule ÷ 4) | D16 |
| `world.source.quantum_deg` | 10 | point de départ ; banc `prep-monde-prediction` |
| `world.stream.hysteresis` | 0,15 | entre 0,1 et 0,25 ; banc `prep-monde-prediction` |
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
| `world.server.linger_s` | 30 | banc `scene-traversee` serveur |
| `world.server.presentation` | `physics_nav` | serveur sans rendu |
| `world.hlod.enabled` | vrai | — |
| `world.hlod.fade_frames` | 4 (niveau) | 032 lisse le tramage |
| `world.hlod.max_triangles_per_cell` | niveau | 369 ; leçon de Trillion3D |
| `world.hlod.atlas_max_px` | niveau (1 024 au niveau moyen) | Trillion3D ; 369 |
| `world.hlod.collision_max_triangles` | 2 048 | coque grossière ; banc `prep-monde-lointain` |
| `world.layer.logic` | `all` | INV-5 de la spec |
| `world.delta.region_cells` | 32 | T-MON-15 ; banc `prep-monde-ecarts` |
| `world.origin.mode` | `absolute` | T-MON-1, T-MON-3 |
| `world.origin.rebase_m` | 4 096 | `f32` garde ~0,5 mm à 4 km |
| `world.max_tracked_chunks` | `auto` | §6 |
| `world.editor.show_hlod` | vrai | EX-15 |

**Constantes gardées en dur, avec leur raison.** Le niveau 63 réservé à la cellule permanente (format
de `CellKey`) ; 64 couches de contenu par monde (un mot de 64 bits par morceau ; au-delà, refus dit) ;
8 bits d'index de fille par grappe (8 filles au plus en 3D) ; 24 bits d'index d'objet par cellule
(16 M objets ; au-delà, la cuisson coupe la cellule). Ce sont des formats, pas des comportements.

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
| **Précision des grands mondes** | colorer les calculs de grande précision | à la demande | personne | oui | tout | spec 372 (issue 331) |
| **Sorte de chargement d'une scène ajoutée** | toujours chargée, ou à la demande | à la demande | projet | oui | tout | spec 372 (issue 331) |
| **Zones de chargement essayées dans l'éditeur** | charger selon la caméra de l'éditeur | non | personne | oui | tout | spec 372 (issue 331) |

### Essai du jeu dans l'éditeur

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Scènes visibles seulement** | charger seulement les scènes visibles dans l'éditeur | oui | personne | oui | tout | spec 372 (issue 335) |
| **Chargement comme dans le jeu** | charger les scènes à la demande pendant l'essai | non | personne | oui | tout | spec 372 (issue 335) |
| **Carte du monde qui suit le joueur** | centrer la carte sur le joueur pendant l'essai | oui | personne | oui | tout | spec 372 (issue 335) |
| **Journal du découpage du monde** | écrire le découpage à chaque essai | non | personne | oui | tout | spec 372 (issue 335) |

### Projet, départ et fenêtre du jeu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Origine qui suit la caméra** | garder la précision dans un très grand monde | auto | projet, scène | oui | tout | spec 372 (issue 338) |

### Rendu, lumière et image

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Formes lointaines regroupées** | remplacer un groupe lointain par une forme simple | allumé en monde ouvert | projet, scène | oui | tout | spec 372 (issue 341) |
| **Méthode de regroupement** | choisir répétition, fusion, réduction ou forme neuve | répétition | projet, scène | oui | tout | spec 372 (issue 341) |
| **Matière des formes lointaines** | choisir la matière et la taille de texture | matière du projet | projet, scène | oui | tout | spec 372 (issue 341) |
| **Scènes regroupées** | choisir les scènes préparées et où va le résultat | toutes | projet | oui | tout | spec 372 (issue 341) |
| **Refaire une forme lointaine** | comparer deux images et choisir l'écart permis | faible | projet | oui | tout | spec 372 (issue 341) |
| **Formes lointaines dans l'éditeur** | les montrer, choisir leur distance et les régler finement | montrées | personne | oui | tout | spec 372 (issue 341) |
| **Comparer une forme lointaine** | comparer couleur, lumière, relief et arêtes | lumière | personne | oui | tout | spec 372 (issue 341) |

### Monde ouvert et chargement des scènes

**But (issue 351), à prouver par un essai** : Un très grand monde se charge par morceaux, sans arrêt visible. La personne voit et charge la part où elle travaille.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Scène neuve découpée** | découper une grande scène neuve dès sa création | oui pour un monde ouvert | projet | oui | tout | spec 372 (issue 351) |
| **Grilles de chargement** | choisir taille de case, distance et ordre de chaque grille | une grille | scène, projet | oui | tout | spec 372 (issue 351) |
| **Hauteur comptée** | découper aussi selon la hauteur | non | scène | oui | tout | spec 372 (issue 351) |
| **Objet sur deux cases** | choisir la règle de rangement | par position | scène | oui | tout | spec 372 (issue 351) |
| **Grille des plantes, courbes et chemins** | choisir la taille de case de chacun | auto | scène | oui | tout | spec 372 (issue 351) |
| **Objets simplifiés dans une case** | permettre ou refuser des sortes d'objets rapides à charger | livrés | projet | oui | tout | spec 372 (issue 351) |
| **Couches de monde** | créer des couches et leurs règles de chargement | aucune | scène, projet | oui | tout | spec 372 (issue 351) |
| **Chargement caché par la distance** | charger selon la place du joueur | oui | scène | oui | tout | spec 372 (issue 351) |
| **Temps de chargement par image** | borner lecture, ajout et retrait | 5 ms | projet | oui | tout | spec 372 (issue 351) |
| **Taille d'un pas de chargement** | choisir combien d'objets par pas | 10 | projet | oui | tout | spec 372 (issue 351) |
| **Contacts mis à jour au chargement** | choisir quand chercher les contacts d'un objet chargé | au besoin | projet | oui | tout | spec 372 (issue 351) |
| **Objets changés gardés** | garder l'état des objets d'une case retirée | oui | projet | oui | tout | spec 372 (issue 351) |
| **Façon de charger une scène ajoutée** | choisir toujours chargée, ou à la demande | à la demande | scène | oui | tout | spec 372 (issue 351) |
| **Chargement par zone dans l'éditeur** | charger seulement les zones choisies | oui | personne | oui | tout | spec 372 (issue 351) |
| **Carte du monde** | montrer image, cases, coordonnées, objets et zones chargées | image et zones | personne | oui | tout | spec 372 (issue 351) |
| **Arbre d'un monde découpé** | cacher objets non chargés, couches ou scènes imbriquées | non | personne | oui | tout | spec 372 (issue 351) |
| **Tuiles verrouillées** | empêcher le déplacement des tuiles | oui | personne | oui | tout | (issue 351) |
| **Grille des plantes montrée** | dessiner la grille des plantes | non | personne | oui | tout | (issue 351) |
| **Monde créé par des règles** | recalculer à chaque changement, ou à la demande | au changement | personne, projet | oui | tout | (issue 351) |
| **Couleurs des règles** | choisir la couleur de chaque sorte de boîte et de prise | charte | personne | oui | tout | (issue 351) |
| **Bouton de pause des règles** | montrer le bouton, son texte et son effet | montré | personne | oui | tout | (issue 351) |
| **Menu et texte de l'atelier des règles** | choisir actions du menu, texte et modèles proposés | livrés | personne | oui | tout | (issue 351) |
| **Règles qui suivent le terrain** | suivre les changements du terrain, avec un délai | 1 s | projet | oui | tout | (issue 351) |
| **Dessiner avec des règles** | permettre les outils et choisir les noms donnés | permis | personne | oui | tout | (issue 351) |
| **Vue des règles** | suivre l'objet choisi et montrer réglages et arbre | suivi | personne | oui | tout | (issue 351) |
| **Scène imbriquée chargée à la demande** | permettre le chargement et le changement sur place | oui | projet | oui | tout | spec 372 (issue 351) |
| **Monde découpé, valeurs avancées** | choisir sources, priorité, budget et débogage | auto | projet, scène | oui | tout | spec 372 (issue 351) |
| **Monde par règles, valeurs avancées** | choisir temps, cache, carte graphique et contrôle | auto | projet, personne | oui | tout | spec 372 (issue 351) |
| **Formes chargées vite, valeurs avancées** | choisir lots, tâches et portée | auto | projet, plateforme | oui | tout | spec 372 (issue 351) |

### Import et export

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Place sur la Terre** | choisir latitude, longitude, altitude et projection | aucune | scène | oui | tout | (issue 360) |
