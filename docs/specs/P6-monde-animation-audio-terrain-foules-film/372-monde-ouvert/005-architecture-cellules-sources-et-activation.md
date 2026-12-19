# Monde ouvert — 3.1 à 3.8 : architecture, grilles, index, sources, file, activation, retard, serveur (partie 2)

Index : [003-monde-ouvert-sommaire-et-validation.md](003-monde-ouvert-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Vue d'ensemble

Deux crates.

| Crate | Couche | Rôle | Dans le jeu livré ? |
|---|---|---|---|
| `t3dd_world` | 4 | module `world` : grilles, index lu, sources, cellules voulues, file, activation, retard, serveur, objets posés, écarts, bascule et masque du lointain, couches, origine de rendu | oui, si le projet choisit le module `world` |
| `t3dd_world_build` | outil | rangement des objets en cellules, index, paquets de cellule, lointain, carte réduite ; appelé par la cuisson (018) et par l'éditeur | jamais (contrôle `shipped-build`) |

Le module `world` est au choix du projet (DEC-101). Éteint : aucun nœud, aucune mémoire, aucune
commande sauf `world.status` qui répond « éteint ». Un nouveau projet ne l'a pas actif : un petit
monde n'en a pas besoin. Une scène ordinaire (006) reste chargée entière.

**Chemin d'une cellule, du disque à l'image.**

```
cuisson (t3dd_world_build)      jeu (t3dd_world)
objets de la scène ──► rangement ──► index des cellules (mémoire projetée)
                        │                │
                        ▼                ▼
                 paquets de cellule   sources ─► cellules voulues (fonction pure)
                 lointain, carte                     │
                                                     ▼
                                    file à priorité ─► 017 (lecture, prepare)
                                                     │
                                                     ▼
                                 point de service : lot d'autorité (ECS, daté)
                                                   + présentation (014, 027, 030, navigation)
                                                     │
                                                     ▼
                                     masque du lointain ─► 014 (dessin)
```

### 3.2 Grilles et rangement

**Une grille** (`GridDesc`, en données dans les réglages du monde) porte : un nom, une taille de
cellule au niveau 0, un nombre de niveaux, une portée par niveau, la dimension (2D ou 3D), une
priorité, un drapeau « client seulement », un drapeau « bloquante pour la première image ». Le
monde a une grille `main` par défaut. Un projet en ajoute (par exemple une grille fine pour les
petits objets, une grille large pour les bâtiments).

| Réglage | Défaut | Origine |
|---|---|---|
| `world.grid.main.cell_m` | 64 | tuile du terrain de 030 ; Q-1 ; confirmé par `prep-monde-cle` |
| `world.grid.main.levels` | 6 | 64 m à 2 048 m ; au-delà, le lointain du terrain (030) |
| `world.grid.main.range_m` | 256 | quatre cellules ; par niveau de rendu (369) |
| `world.grid.main.dims` | `2d` | un monde de surface ; `3d` pour l'espace, les villes hautes, les maquettes |
| `world.grid.level_range_factor` | 2 | chaque niveau double la portée, comme la taille |

**Le rangement** (cuisson). Pour chaque objet de la scène du monde :

1. Lire sa boîte englobante dans le repère du monde (`f64`).
2. Choisir le **plus petit niveau** dont la cellule contient la boîte agrandie de
   `world.grid.fit_tolerance` (défaut 0,25 de la cellule, comme le constat d'Unreal ; réglable).
3. Prendre la cellule de son centre à ce niveau : `CellKey(niveau, x, y, z)`.
4. Regrouper les objets liés par une référence forte (champ `entity_ref` marqué `strong` dans la
   réflexion de l'ECS) : le groupe va dans la cellule du plus grand. Un groupe plus grand que
   `world.grid.cluster_max_m` est signalé (`world.cluster_too_large`) et reste groupé.
5. Un objet sans position, ou marqué `always_loaded`, va dans la **cellule permanente** de sa grille
   (`CellKey` de niveau réservé 63).
6. Séparer par **jeu de couches de contenu** : une cellule et un jeu de couches font un **morceau**
   (`CellChunk`). Un morceau est l'unité de paquet, de chargement et d'activation.

Le rangement est une fonction pure de (scène, réglages de grille). Deux cuissons donnent les mêmes
octets. Un objet déplacé ne change que deux morceaux.

### 3.3 Index des cellules

L'index est un asset cuit (`world_index`), lu sans désérialisation en mémoire projetée (017). Il
porte, par morceau, un **descripteur** de taille fixe :

| Champ | Taille | Rôle |
|---|---|---|
| `key: CellKey` | 8 o (16 avec `cell-key-128`) | clé |
| `layers: LayerMask` | 8 o | jeu de couches (64 couches par monde ; au-delà, refus à la cuisson) |
| `bounds` | 24 o | boîte réelle du contenu, relative au coin de la cellule, en `f32` |
| `bytes_authority`, `bytes_presentation` | 8 o | octets à lire, pour le budget |
| `entities`, `instances` | 8 o | comptes, pour le budget d'activation |
| `package: AssetPackageId` | 16 o | paquet de 018 |
| `content: ContentHash` | 16 o | version (base des écarts, clé du lointain) |
| `hlod_first`, `hlod_count` | 8 o | lointain qui couvre ce morceau |
| `deps_first`, `deps_count` | 8 o | morceaux à charger avant (références fortes entre grilles) |

Soit environ 112 octets par morceau. Un monde de 10⁶ morceaux tient en ~107 Mio **projetés**, lus page
par page ; seule la partie touchée entre en mémoire résidente.

**La recherche spatiale.** Les morceaux d'un niveau sont triés par **ordre de Morton** de leur clé.
Une requête « cellules touchées par une sphère ou un cône » calcule la plage de cellules par niveau,
puis lit les morceaux par dichotomie dans l'ordre de Morton. Pas d'arbre à construire au départ
(Unreal construit un arbre au début du jeu). Le banc `prep-monde-cle` compare l'ordre de Morton à
une table de hachage et à l'ordre de Hilbert, à 10⁶ morceaux ; le meilleur devient le défaut.

**La mise à jour en édition.** L'éditeur ne recuit pas tout l'index : `t3dd_world_build` écrit un
**correctif** (morceaux ajoutés, retirés, changés), appliqué par-dessus l'index au chargement suivant
(`index_patch_is_local`).

### 3.4 Sources et cellules voulues

**Une source** est un composant de l'ECS, `StreamingSource` :

| Champ | Type | Défaut | Rôle |
|---|---|---|---|
| `shape` | `Sphere { radius_m }` ou `Cone { radius_m, half_angle }` | sphère, portée de la grille | forme |
| `target` | `Loaded` ou `Active` | `Active` | `Loaded` : en mémoire sans entrer (serveur, préchargement) |
| `priority` | `u8` | 128 | plus haut d'abord |
| `grids` | liste de noms, vide = toutes | vide | grilles visées |
| `predict` | `bool` | vrai | applique `r + v × L` |
| `blocking_first_frame` | `bool` | faux | la première image attend ses cellules (écran de chargement) |

La position vient du `GlobalPlacement` de l'entité (`f64`). La vitesse vient de la différence de deux
pas, lissée (`world.source.velocity_smoothing`, défaut 0,2). Les sources d'un joueur, d'une caméra
de l'éditeur, d'un client sur le serveur, d'un plan à venir du séquenceur (367) sont toutes des
entités avec ce composant. Les commandes `world.source.*` en créent et en déplacent.

**La prédiction** (T-MON-4). Le rayon voulu d'une source vaut `r + v × L`. `L` est la latence de
lecture lue par 017 (`IoStatus`, centile 95 de la classe `Soon`) plus le temps d'activation mesuré
(moyenne glissante). Le rayon est borné par `world.source.predict_max_factor` × `r` (défaut 3). Un
saut (téléportation, coupe de caméra) se déclare par `world.source.jump` : la source passe à sa
nouvelle place sans traîner l'ancienne.

**L'hystérésis.** Une cellule entre quand une source la touche à la portée `r`. Elle sort quand
aucune source ne la touche à `r × (1 + h)`, avec `h = world.stream.hysteresis` (défaut 0,15), **et**
qu'elle est voulue depuis plus de `world.stream.min_dwell_s` (défaut 2 s). Un joueur qui oscille au
bord ne charge qu'une fois (`edge_oscillation_loads_once`).

**Le quantum.** Chaque source garde sa cellule de quantum (`world.source.quantum_m`, défaut le quart
de la cellule du niveau 0) et sa direction quantifiée (`world.source.quantum_deg`, défaut 10°). Les
cellules voulues se recalculent seulement si une source change de quantum, si une couche change, ou
si une source naît ou meurt. Sinon, aucun travail (D16).

**Les cellules voulues** sont une **fonction pure** : `wanted(sources, index, couches) → ensemble trié
de (morceau, état visé, priorité, échéance)`. Elle tourne sur un worker, dans une arène de tâche,
sans allocation (`wanted_cells_allocate_nothing`). La différence avec l'ensemble courant donne les
demandes et les sorties.

### 3.5 La file et le chargement

**L'ordre de la file.** Les demandes se trient par, dans l'ordre :

1. priorité de la source ;
2. niveau de grille, **le plus haut d'abord** (le grossier avant le fin : rien de vide à l'écran) ;
3. échéance : temps d'arrivée prédit de la source au bord de la cellule ;
4. erreur projetée : taille de la cellule à l'écran, pondérée par le cône de vue (T-IO-2).

**Le budget de lecture.** La file garde en vol au plus `world.stream.inflight_bytes` octets. Le défaut
`auto` vaut le débit mesuré de 017 × `world.stream.inflight_horizon_s` (défaut 0,25 s), borné par une
part du budget de mémoire (`world.stream.memory_fraction`, défaut 0,25 de la mémoire de streaming
de 017). Un disque NVMe garde donc beaucoup de cellules en vol, un disque dur peu, sans valeur figée.

**La lecture.** Chaque morceau se demande à 017 par `AssetLoader::load(Package(id), class, requester)`.
La classe suit l'échéance : `Visible` si la source est déjà dedans, `Soon` sinon, `Prefetch` pour
une source `Loaded`. Une cellule plus voulue est annulée (`cancel`) ou baissée (`set_priority`).

**La préparation.** L'étape `prepare` de 017 (tâche de fond) construit, pour un morceau :

- le **lot d'autorité** : un `CreationBatch` de l'ECS, colonnes prêtes, identités stables ;
- la **présentation** : rangées d'instances pour les blocs de 014 ; formes cuites pour 027 ; tuiles
  de navigation ; données du terrain et de la végétation (030 `project_vegetation_cell`) ;
- les **objets posés** de la règle légère de 030 (§3.9) ;
- l'**écart** de la cellule, lu et appliqué au lot (§3.10).

Rien de cela ne touche le monde simulé.

### 3.6 Activation et désactivation

**États d'un morceau.**

```
Absent ─► Demandé ─► Lu ─► Préparé ─► Actif
                      │        │          │
                      ▼        ▼          ▼
                   Annulé   Chargé*   Sortant ─► Absent
```

`Chargé*` : préparé, gardé en mémoire, pas entré (source `Loaded`, serveur, préchargement).

**L'entrée** se fait au point de service de la piste du monde (boucle d'image P1). Elle a deux
parties (DEC-195) :

| Partie | Ce qui entre | Comment | Daté ? |
|---|---|---|---|
| autorité | entités de jeu, corps dynamiques, objets posés `interactive` | `CreationBatch` inséré par colonnes, `BatchOrigin::Cell { cell, version }` ; l'événement « la cellule X, version H, entre au pas N » est une commande datée | oui (DEC-169) |
| présentation | instances immobiles (014), formes cuites (027), tuiles de navigation, terrain et végétation (030) | rangées copiées dans les blocs ; aucune entité | non : hors de la photo du monde |

**L'étalement.** Un gros morceau entre en **tranches** de lignes. Chaque image, le nœud d'activation a
un budget exprimé en **part de la période d'image visée** : `world.activate.budget_fraction`
(défaut 0,08, par niveau de rendu, 369), soit ~0,67 ms à 120 Hz et ~1,33 ms à 60 Hz. Il prend les
tranches dans l'ordre de la file. Le budget est un moyen, pas un gain : le gain est l'absence de
saccade mesurée (§3.6.2).

#### 3.6.1 Le débit d'activation demandé

Le pire cas du brief est une source à 278 m/s (T-MON-4). Sur la grille par défaut (2D, 64 m, portée
256 m, niveaux qui doublent), le front de la portée balaie par seconde `2 × portée × v` mètres carrés
à chaque niveau **[calcul]** :

| Niveau | Cellule | Portée | Cellules neuves par seconde à 278 m/s |
|---|---|---|---|
| 0 | 64 m | 256 m | ~35 |
| 1 | 128 m | 512 m | ~17 |
| 2 | 256 m | 1 024 m | ~9 |
| 3 à 5 | 512 à 2 048 m | 2 à 8 km | ~8 en tout |
| **total** | | | **~70 morceaux par seconde** (par jeu de couches) |

Sur le monde dense du banc (cellules de niveau 0 à 10⁴ entités d'autorité au plus), cela fait
~3,5 × 10⁵ entités par seconde au niveau 0 **[calcul]**. **Seuil exigé** : un débit soutenu d'au
moins **2 ×** ce besoin, soit **140 morceaux et 7 × 10⁵ entités d'autorité par seconde** à 120 Hz,
dans le budget ci-dessus, sur la machine de mesure. Le banc `prep-monde-activation` le vérifie ; si
le seuil n'est pas tenu, le banc donne la part d'image nécessaire et le défaut se corrige par la
mesure, pas par une valeur choisie à la main.

#### 3.6.2 Saccade et gel : définitions mesurées

| Terme | Définition | Seuil exigé pendant `bench/cmp-traversee` |
|---|---|---|
| **saccade** | une image dont la durée dépasse 1,5 × la médiane glissante des 120 images précédentes | aucune saccade de plus que dans la même traversée **sans streaming** (monde déjà chargé), à l'écart de mesure près (C-6) |
| **gel** | une image de plus de 100 ms, **ou** un arrêt du temps du jeu | **zéro** gel, dans tous les profils de disque |
| **temps d'image du centile 99,9** | sur toute la traversée | ≤ 1,10 × la période visée (≤ 9,17 ms à 120 Hz) |

Le gain face à Unreal se lit sur ces trois lignes, des deux côtés du banc. On ne compare pas deux
budgets.

#### 3.6.3 La structure de rayons à l'entrée et à la sortie

Le lancer de rayons de 014 lit une structure d'accélération du niveau haut (la liste des instances).
Une cellule qui entre ou sort la change. **014 possède la structure et la construit** ; ce design lui
dit quoi changer et quand (demande `R-MO-15`).

**Chemin principal : structure partitionnée, une partition par morceau actif.** Les cartes qui ont la
structure partitionnée (RTX Mega Geometry ; Vulkan `VK_NV_partitioned_acceleration_structure` ;
préversion DirectX annoncée le 2026-10-28) reconstruisent seulement les partitions touchées.

| Événement | Ce que le monde publie | Ce que 014 fait |
|---|---|---|
| morceau préparé | identité de partition (= `ChunkId`), liste des instances immobiles | rien encore |
| entrée (dernière tranche) | « partition P active » | écrit les instances de P et reconstruit P, sur la file de calcul asynchrone |
| sortie | « partition P vide » | vide P |
| lointain masqué ou montré | partitions du lointain (une par cellule de lointain) | idem, avec le masque d'instance pour les grappes masquées |
| entité mobile | — | partition « mobiles », mise à jour à chaque image comme aujourd'hui |

Budget : la reconstruction tient dans `world.rt.build_budget_fraction` du temps de la carte (défaut
0,05, par niveau de rendu). Une partition qui ne tient pas attend l'image suivante. La cellule n'est
pas **prête** (§3.11) tant que sa partition n'est pas construite : le lointain reste dessiné et tracé.

**Repli sans cette extension** (Metal, autres cartes Vulkan et D3D12 sans la préversion). Deux
structures : une pour l'immobile, une petite pour les mobiles, reconstruite à chaque image. La
structure de l'immobile se reconstruit **en fond** sur une copie, sur la file asynchrone, étalée
sous le même budget, puis s'échange d'un coup. Entre deux échanges, une cellule qui entre est tracée
par son lointain (déjà dans la structure) ; une cellule qui sort est masquée par le masque d'instance.
Le retard d'échange est borné par `world.rt.fallback_max_frames` (défaut 8). Les deux chemins sont
écrits ; le chemin de chaque plateforme se lit au démarrage (DEC-142, DEC-148). Les tranches d'un même morceau d'autorité entrent toutes au
même pas logique : les lignes déjà copiées restent **cachées aux requêtes du jeu** jusqu'à la
dernière tranche. Le jeu ne voit jamais une cellule à moitié. Le moyen (lignes en attente d'un lot
d'origine) est demandé à l'ECS (§13.3, demande `R-MO-1`).

**Pas de code par objet.** L'entrée n'appelle aucune fonction par objet. Un système qui veut réagir
lit le journal des changements de l'ECS (entrées, sorties) et traite ses lignes en bloc.

**La sortie** suit l'ordre inverse. La présentation sort d'abord. L'autorité sort par lot de lignes
(`despawn` par lot de l'ECS) au pas daté. Les handles deviennent invalides par génération. Avant la
sortie, les champs `saved` changés vont dans l'écart (§3.10). Aucun ramasse-miettes, aucun parcours
du reste du monde (`cell_unload_touches_only_its_rows`).

**Les événements.** `world.cell_loaded`, `world.cell_activated`, `world.cell_deactivating`,
`world.cell_unloaded`. La navigation, la physique, le son et le jeu s'y abonnent. Un événement est un
message de la boucle, jamais un rappel.

### 3.7 Le retard

Un morceau est **en retard** quand une source est dedans et qu'il n'est pas actif. Ce que voit le
joueur dépend de `world.late.policy` :

| Politique | Effet | Défaut ? |
|---|---|---|
| `degrade` | le lointain du morceau reste dessiné ; sa **collision grossière** (coque du lointain, cuite en forme fixe de 027) reste active ; les entités d'autorité arrivent plus tard | **oui** |
| `slow` | en plus, le temps du jeu ralentit de `world.late.slow_factor` (défaut 0,5) tant que le retard dure ; jamais d'arrêt | non |
| `block` | la boucle montre l'écran de chargement du jeu (029) et attend ; à n'utiliser qu'au démarrage ou après une téléportation déclarée | non |

Aucune politique ne vide les chargements de façon synchrone. L'événement `world.stream_late` dit le
morceau, la source, le retard en ms. `world.stream.status` donne la part des morceaux en retard.

**La collision grossière** est une forme simple par morceau (coque convexe par grappe du lointain,
bornée à `world.hlod.collision_max_triangles`), cuite par `t3dd_world_build`. Elle tient le joueur sur
le sol pendant un retard. Elle n'existe que si la couche de lointain la demande (défaut : la couche
du niveau 0).

### 3.8 Le serveur

Un serveur garde en jeu ce que voient ses clients, pas tout le monde.

- **Sources du serveur** : une source par client (sa position, sa vitesse), plus les sources du serveur
  (IA hors vue, événements de jeu). `world.server.stream = true` par défaut.
- **Marge du serveur** : `world.server.extra_range_m` (défaut 64) s'ajoute à la portée, pour que le
  serveur ait la cellule avant le client.
- **Cellules accordées** : le serveur publie, par client, les morceaux actifs qu'il lui accorde. 028 les
  lit (`CellFilter`) et envoie le chargement daté (DEC-169). Le client confirme ; 028 tient l'accord.
- **Un morceau sans client** reste actif `world.server.linger_s` (défaut 30 s), puis sort, avec son
  écart.
- **Le serveur sans rendu** ne lit pas la présentation visuelle : instances et lointain ne sont pas
  demandés ; formes cuites et navigation, oui (`world.server.presentation = physics_nav`).

Les serveurs par zones (T-MON-17) sont à P9b : ils découperont l'ensemble des morceaux entre serveurs,
avec la même clé.
