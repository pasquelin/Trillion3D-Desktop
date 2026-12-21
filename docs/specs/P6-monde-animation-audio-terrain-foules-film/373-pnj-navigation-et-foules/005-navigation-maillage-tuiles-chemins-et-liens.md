# PNJ, navigation et foules — 3.9 à 3.18 : la navigation (partie 2/6)
Index : [Sommaire et validation](003-pnj-navigation-et-foules-sommaire-et-validation.md)

### 3.9 Les profils d'agent (EX-4, Q-10 de 367)

Un **profil** décrit ce qu'un agent peut franchir : rayon, hauteur, pente maximale, marche maximale,
hauteur accroupie, et les sortes de liens qu'il sait prendre (saut, échelle, porte, ascenseur, nage).
Un maillage par profil. Les profils sont une donnée du projet (`NavProfileSet`), nommés par le
projet (« humain », « enfant », « cheval », « véhicule léger »).

- Le nombre de profils actifs est un réglage (`nav.profiles.max`). Un profil sans agent vivant dans
  une cellule n'y génère rien (D16).
- Les bornes par défaut du profil « humain » sont **à mesurer** (EX-28 de Trillion3D) : on les lit
  sur la capsule du personnage de 027 ; aucune valeur ne vient d'un tiers.
- Un agent prend le profil le plus petit qui le contient ; la règle est écrite et testée
  (`agent_takes_smallest_fitting_profile`).

### 3.10 Les tuiles et les cellules du monde (EX-6, `NAV-F6`, D12)

- **Une tuile** est un carré de `nav.tile.size_m` de côté, aligné sur la grille des cellules du monde
  (372) : la taille d'une cellule est un multiple entier de la taille d'une tuile. Le défaut se fixe
  par `nav-generation` (compromis temps de correction contre nombre de portails).
- **Coordonnées** : sommets en `f32` locaux au coin de la tuile ; la tuile est placée en `f64` dans le
  monde (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` EX-24). Un chemin à 100 km de l'origine est aussi exact qu'à l'origine
  (`far_from_origin_paths_are_exact`).
- **Chargement** : une tuile cuite entre et sort avec sa cellule, sur l'événement d'activation de la
  cellule (T-MON-6, demande R-PNJ-2 à 372). Aucun invocateur à poser.
- **Couches** : une tuile porte plusieurs couches (étages, ponts) ; le nombre est réglable et lu de la
  géométrie (`nav.tile.max_layers`).
- **Bordure** : chaque tuile se génère avec `nav.tile.border_cells` cellules de voxels de la géométrie
  voisine, pour que les bords se raccordent (pratique de Recast et de Godot, étude `002` §3).
- **Précision par tuile** : chaque tuile a sa propre taille de voxel, choisie dans la liste
  `nav.tile.resolutions` (par défaut trois précisions : basse, normale, haute ; valeurs « à mesurer »
  par `nav-generation`). Deux sources la posent, la plus fine l'emporte :
  - un **volume de zone** de l'auteur (`NavAreaVolume`, champ « précision ») ;
  - la **densité d'obstacles** de la tuile, lue à la cuisson : au-dessus de
    `nav.tile.fine_obstacle_density`, la tuile passe à la précision haute.

  Une plaine prend la précision basse ; un intérieur encombré, la haute. Les bords de deux tuiles de
  précisions différentes se raccordent par la bordure de voxels et par des portails recalés au bord
  commun (`mixed_resolution_tiles_connect`). La vue `nav.tiles` colore chaque tuile par sa précision.
  La correction en jeu (§3.12) garde la précision de la tuile ; `nav-mise-a-jour` mesure le temps de
  correction par précision.
- **Identifiant de polygone** : `(tuile : u32 de grille, couche : u8, polygone : u16, sel : u8)`. Le
  sel change à chaque publication de la tuile : un chemin qui pointe sur un polygone périmé le sait.
  La largeur de la clé de tuile suit `CellKey` de P1 : aucune borne de 2^20 tuiles.

### 3.11 La cuisson avec le monde (DEC-357, EX-1)

**Entrées** : la géométrie de collision statique de la cellule (027, données cuites) ; les hauteurs,
trous et `walkable` du terrain par `nav_geometry(cell)` (030 `R-TV-13`) ; les volumes de zone posés
par l'auteur (`NavAreaVolume`) ; les liens posés (`NavLink`) ; le profil.

**Étapes** par tuile et par profil : rastérisation en voxels ; filtres (rebords, basses hauteurs) ;
érosion par le rayon du profil ; marquage des zones ; régions (« monotone » ou « watershed », réglable
par `nav.gen.partition`) ; contours ; polygones ; maillage de détail ; **liens générés** (§3.15) ;
empreinte. La première réalisation est celle de `rerecast` 1.0.0, mesurée par `nav-generation` contre
Recast C++ (comparateur) ; elle est gardée, adaptée ou réécrite selon le banc (T-IA-4).

**Empreinte de contenu** : hachage des entrées de la tuile (géométrie, zones, liens posés, profil,
réglages de génération). Le cuit (P4) refait seulement les tuiles dont l'empreinte change (D10).

**Sortie** : un fichier rkyv par cellule et par profil, chargé sans copie (D13) ; il garde aussi la
**couche de voxels compacte** de la tuile (« hauteur ouverte » par colonne), compressée, pour la
correction en jeu (§3.12). Sa taille est publiée par `nav-generation` ; un projet peut l'éteindre
(`nav.bake.keep_voxels`), et la correction refait alors la tuile entière.

**Sol d'un modèle à peau** (EX-29 de Trillion3D) : un objet sans collision statique (un bateau animé)
porte un `NavSurface` : sa propre tuile locale, attachée à son placement, reliée au monde par des
liens d'abord (§3.15). Elle bouge avec lui sans regénération.

### 3.12 La correction en jeu, par tuile, sous budget (DEC-357, `NAV-F1`)

Une tuile devient **sale** quand : un objet `NavObstacle` entre, sort ou bouge au-delà de
`nav.obstacle.move_threshold_m` ; un volume de zone change ; le terrain change (événement de 030) ;
un objet statique est posé ou détruit en jeu.

1. **Marquage** (pas N, famille `nav_dirty`, quelques microsecondes) : la boîte du changement est
   ajoutée à la tuile ; aucune collecte de géométrie ici.
2. **Correction** (tâche de fond, bande de priorité « fond » de l'ordonnanceur) : la tâche part de la
   couche de voxels cuite ; elle ne rastérise que les objets mobiles qui touchent la tuile (leurs
   formes simples : boîte, capsule, cylindre, enveloppe convexe), lus par une copie publiée du monde ;
   puis régions, contours et polygones de la tuile.
3. **Publication** (frontière du pas) : la nouvelle tuile remplace l'ancienne d'un bloc ; le sel
   change ; le graphe des portails de tuiles est mis à jour (§3.14) ; un événement `NavTileRebuilt`
   part.

**Budget** : au plus `nav.rebuild.tiles_per_step` publications par pas et `nav.rebuild.workers_max`
tâches à la fois ; une tuile attend sinon, la plus proche des PNJ actifs d'abord. Le pas ne l'attend
jamais.

**Un obstacle qui bouge vite** (une caisse poussée) ne refait pas sa tuile à chaque pas : au-dessus de
`nav.obstacle.moving_speed_mps`, il passe en **obstacle d'évitement** (§3.21) ; il est rastérisé
seulement quand il s'arrête (`nav.obstacle.rest_s`).

**Brevet US 10,702,778** (DEC-172) : la correction à la suite d'un obstacle déplacé ressemble à sa
revendication. DEC-357 demande la correction en jeu : `nav.rebuild.enabled` vaut vrai. DEC-172 impose
la relecture du conseil **avant le code** : le lot L4 ne part qu'après elle (§13.3, §14). Si le
conseil la refuse, le repli est écrit : liens à état et obstacles d'évitement seuls, tuiles cuites
inchangées ; le mainteneur tranche alors (risque R-3).

### 3.13 Les requêtes, en fond et sans attente (EX-2, `NAV-F3`, `PNJ-F10`)

| Requête | Entrée | Sortie | Coût typique |
|---------|--------|--------|--------------|
| `find_path` | départ, but, profil, filtre, options (partiel permis) | chemin de portails et de points, coût, issue | file, en fond |
| `raycast` | départ, direction, longueur, profil, filtre | premier bord touché, polygone, distance | immédiat, lot |
| `project` | point, boîte de recherche, profil | point le plus proche sur le maillage | immédiat, lot |
| `reachable` | départ, but, profil | oui, non, inconnu (par composantes connexes) | immédiat |
| `random_point` | centre, rayon, profil, filtre, graine | point atteignable | immédiat |
| `area_at` | point, profil | zone, coût | immédiat |

- Les requêtes **immédiates** sont des fonctions pures sur la version publiée du maillage, appelées en
  lots par les familles (aucune allocation).
- `find_path` passe par une **file** (`NavQueue`) servie par la famille `nav_paths`, sur tous les
  workers, sous quota. Chaque demande a une priorité (niveau du PNJ, âge de la demande).
- **Chemin provisoire** : tant que son chemin n'est pas rendu, le PNJ marche vers le premier portail
  de la ligne droite (raycast) ou attend sur place, au choix du programme. Il n'attend jamais dans un
  pas, et aucune famille ne fait de requête synchrone (`crowd_never_queries_synchronously`).
- **Partage** : deux demandes du même profil, même tuile de départ, même but (à `nav.paths.share_radius_m`
  près) partagent le même calcul (`paths_are_shared_for_same_goal`).
- **Composantes connexes** : chaque publication de tuile met à jour un numéro de composante par
  polygone ; `reachable` répond sans recherche ; `find_path` vers une composante non atteignable
  échoue tout de suite, avec son motif.

### 3.14 Les chemins à deux niveaux (EX-3, `NAV-F5`)

- **Niveau haut** : un graphe des **portails de tuiles** (arêtes de bord partagées entre tuiles
  voisines, par composante). Le coût entre deux portails d'une même tuile est calculé à la publication
  de la tuile et mis en cache. Une recherche A\* sur ce graphe donne une suite de tuiles.
- **Niveau bas** : dans chaque tuile de la suite, A\* sur les polygones (ou Polyanya, choisi par
  banc), du portail d'entrée au portail de sortie ; seule la fenêtre de tuiles proche de l'agent est
  détaillée, le reste se détaille quand l'agent avance (`nav.paths.detail_ahead_tiles`).
- **Raffinement** : le dernier tronçon (dans la tuile du but) est toujours plat, donc exact. La perte
  d'optimalité du niveau haut est publiée par `nav-chemins` (écart à A\* plat).
- **Courts chemins** : sous `nav.paths.flat_below_m`, la recherche est plate, sur un seul niveau.
- **Nœuds** : aucune limite fixe ; une recherche s'arrête à `nav.paths.max_nodes` (réglage) et rend
  son issue (§3.17).
- **Index précalculés pour les tuiles non corrigées** : deux candidats entrent au banc `nav-chemins`,
  pour les tuiles cuites qu'aucune correction en jeu ne touche :
  - l'étiquetage par concentrateurs euclidien (Du, Shen et Cheema, AAAI 2023 ; version à mémoire
    bornée, arXiv 2408.11341, 2024) : requêtes de chemin optimal très rapides, au prix d'un index ;
  - les bases de chemins compressées (Shen et coll., Artificial Intelligence, 2022).

  Une tuile corrigée perd son index jusqu'à la cuisson suivante et revient à A\*. Le banc publie le
  gain par requête, la taille de l'index et son temps de cuisson.
- **Lissage** : tirage de fil dans le couloir de polygones ; avec Polyanya, le chemin est déjà
  optimal à angles libres.

### 3.15 Les liens : posés, générés, à état (EX-5, T-IA-6)

Un **lien** relie deux points du maillage hors des polygones : saut, chute, échelle, porte, ascenseur,
grimpe, nage, téléporteur. Données : `{ départ, arrivée, sens, sorte, profils admis, coût, état,
capacité, réservation }`.

- **État** : ouvert, fermé, verrouillé (ouvrable par un PNJ qui a la clé, 029 inventaire), occupé.
  Un changement d'état **ne refait aucune tuile** : il change un drapeau de coût lu par les requêtes
  (T-IA-6, T-NON-13) ; les chemins en cours qui passent par le lien reçoivent `NavLinkChanged` et se
  replanifient au besoin.
- **Capacité et réservation** : un ascenseur ou une porte étroite a une capacité ; un PNJ réserve son
  passage ; les autres attendent ou prennent un autre chemin.
- **Exécution** : traverser un lien est une **action** du programme du PNJ : animation à cible de 019
  (pose d'appui, racine recalée), corps de 027 en mode cinématique le temps du lien ; le jeu peut
  fournir sa propre action par sorte de lien.
- **Liens générés** (`NavLinkGenRule` par profil et par sorte) : à la cuisson, les bords de tuile sont
  échantillonnés ; un saut ou une chute est retenu si une trajectoire balistique de la capsule passe
  (balayage par la porte de requêtes de 027, en lots). Contrôle en CI : chaque lien généré se rejoue
  par une capsule (`generated_links_are_traversable`).
- **Liens d'abord** : un `NavSurface` mobile (bateau, plate-forme) se relie au monde par des liens dont
  l'état suit sa position (ouvert à quai).

### 3.16 Les zones et les portails (T-IA-7 ; demande de 020)

Le monde se découpe en **zones** (pièces, couloirs, places) reliées par des **portails** (portes,
fenêtres, arches). C'est un graphe petit et grossier, partagé :

- l'**audio** (020 §3.30) le lit pour la propagation, en version publiée, avec l'**ouverture** de
  chaque portail entre 0 et 1 ;
- l'**ouïe des PNJ** le lit pour propager les bruits (§3.34) ;
- la **perception** et la **décision** le lisent pour « dans quelle pièce est la cible ».

**Construction** : à la cuisson, les zones viennent des régions du maillage regroupées par
`nav.zones.merge_area_m2`, et des volumes `NavZoneVolume` posés par l'auteur, qui l'emportent ; les
portails sont les rétrécissements sous `nav.zones.portal_max_width_m` et les liens de sorte porte. Un
portail lié à une porte suit son ouverture (lue de l'état du lien ou de l'animation de la porte).

**Publication** : version entière qui monte à chaque changement ; lecture sans verrou par tous.

### 3.17 Les issues d'une requête (EX-22, CL-15 de 367)

| Issue | Quand | Ce que rend la requête |
|-------|-------|------------------------|
| `Complete` | chemin trouvé jusqu'au but | chemin, coût |
| `Partial` | but non atteignable, chemin partiel permis | chemin vers le point atteignable le plus proche du but, motif |
| `Unreachable` | composante différente, sans partiel | motif, sans recherche |
| `NodeLimit` | `nav.paths.max_nodes` atteint | meilleur chemin partiel, motif |
| `OffMesh` | départ ou but à plus de `nav.query.project_m` du maillage | motif, point projeté le plus proche |
| `TileNotLoaded` | une tuile de la suite n'est pas chargée | chemin jusqu'au bord chargé, motif ; replanifié au chargement |
| `Stale` | une tuile du chemin a été republiée | replanification automatique du tronçon touché |

Aucune issue n'est silencieuse : chacune est comptée (`nav.query.outcomes`) et visible dans la trace
du PNJ.

### 3.18 Rien ne change, rien ne coûte (D16)

- Aucune tuile sale : aucune tâche de correction.
- Aucun PNJ avec un but : `nav_paths` ne sert rien (une comparaison).
- Une cellule sans agent du profil : sa tuile du profil n'est ni chargée ni corrigée
  (`nav.profiles.load_without_agents`, faux par défaut).
- Essai : `still_world_rebuilds_no_tile`.

### 3.40 La navigation en volume (module `nav_volume`, éteint)

Les agents qui volent (oiseaux, drones, vaisseaux) ou nagent en pleine eau ne marchent pas sur un
maillage. Le module `nav_volume` leur donne un espace en volume.

- **Donnée** : un **octree de voxels creux** par cellule du monde, cuit avec elle (empreinte de
  contenu, rkyv). Seuls les nœuds proches d'un obstacle se divisent ; l'air libre reste en gros nœuds.
  Profondeur bornée par `nav.volume.max_depth` ; taille de la feuille par `nav.volume.leaf_m`.
- **Chemins** : A\* sur les nœuds libres et leurs voisins, puis lissage par lancers de rayons dans
  l'octree ; même file, mêmes issues et même quota que les chemins au sol (§3.13, §3.17).
- **Correction en jeu** : un obstacle qui bouge marque ses nœuds ; la cellule se corrige en fond,
  sous le budget de `nav.rebuild.*`.
- **Évitement** : ORCA en trois dimensions (même interface que le §3.21).
- **Lien avec le sol** : un lien de sorte « envol » ou « atterrissage » relie le maillage et l'octree.

Essai : `volume_path_avoids_obstacles`. Mesure : chemins en volume dans `nav-chemins`, mémoire d'un
octree dans `nav-generation`. Livré par le lot L20, tardif.
