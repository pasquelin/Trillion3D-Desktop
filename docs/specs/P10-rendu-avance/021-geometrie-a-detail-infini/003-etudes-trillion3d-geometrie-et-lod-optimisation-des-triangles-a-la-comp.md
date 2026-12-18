# trillion3d-geometrie-et-lod — 2. Optimisation des triangles à la compilation … 2.10 Paramètres de compilation de la géométrie (valeurs par défaut)
Index : [trillion3d-geometrie-et-lod.md](002-etudes-trillion3d-geometrie-et-lod.md)

## 2. Optimisation des triangles à la compilation

### 2.1 Lecture, nettoyage et soudure (`geo/dag/input/`, `how-a-mesh-coarsens.md`)

Étapes, dans l'ordre :

1. **Sommets.** Couleur RGB sRGB vers linéaire ; position non finie = origine ; normale ou tangente
   stockée non finie = rien ; coordonnées de texture non finies = (0, 0) ; couleur non finie =
   blanc. Un triangle dont deux coins sont le même sommet est jeté.
2. **Repères.** Par défaut, toutes les normales sont reconstruites (`recomputeNormals`) et les
   tangentes stockées par MikkTSpace (`recomputeTangents`, `useMikkTSpace`). Les triangles autour
   d'un sommet forment des groupes reliés par arêtes partagées (toutes les arêtes sont douces) ;
   chaque groupe somme les normales de ses triangles, pondérées par aire × angle au sommet si
   `computeWeightedNormals` (défaut faux). Un sommet dont les coins prennent des repères différents
   est coupé en un sommet par repère. Un maillage skinné garde les repères de sa source.
3. **Unitarisation.** Normale, tangente et bitangente rendues unitaires ; signe 1 sauf repère
   retourné. Canaux couleur ramenés à l'octet de leur encodage sRGB, alpha à sa valeur linéaire.
4. **Soudure, sans os.** Un triangle à deux coins au même point est jeté ; avec `dropNearCollapsed`
   (défaut faux), aussi un triangle à deux coins à moins de 200 nm par axe (`NEAR_POINTS` = 2e-7 m).
   Chaque coin pointe vers le premier sommet antérieur à même position dont normale, tangente,
   bitangente sont à 2·10⁻⁵ par axe, coordonnées de texture à 1/1024, octets de couleur et os égaux.
5. **Soudure, avec os.** Premier sommet antérieur à `skinnedWeldPosition` (2e-7 m) par axe, avec
   `skinnedWeldNormal` (2e-5) et `skinnedWeldTexture` (1/1024).
6. **Fin.** Couleur toute blanche supprimée. Valeurs tenues dans l'intervalle : position ±10¹⁰ m,
   coordonnée de texture ±10¹², couleur [0, 1].

Les copies de sommets séparées par une couture de texture ou une arête dure **ne sont pas
soudées** : elles restent distinctes tant que leurs attributs diffèrent ; la couture est tenue par
le quadrique d'arête (2.4). Cette décision est le résultat d'un bug (journal, D-2).

### 2.2 Niveau 0 : clusters (`codec/clusters.rs`, `codec/partition.rs`)

- Partition du **graphe des triangles** par bisection récursive multi-niveaux (couplage par arêtes
  lourdes, coupe au plus grossier, raffinement en remontant). Deux triangles qui partagent une
  arête, orientée en sens opposé, sont liés au coût `SHARED_EDGE_COST` = 260 (4 × 65). Un triangle
  d'une petite île relie en plus ses 5 plus proches voisins d'autres îles au coût `LOCALITY_COST`
  = 1 (`LINKS_PER_ELEMENT` = 5, regard de 16 pas le long de l'ordre de Morton, îles de 128 éléments
  au plus à chercher des liens). Résultat identique sur toute plateforme et tout nombre de fils : une
  graine fixe par bisection, égalités départagées par rang.
- Taille : `DAG_CLUSTER_TRIANGLES` = 128 au plus, parties de 124 à 128 (`PART_SLACK` = 4). Un maillage
  de 128 triangles ou moins est un seul cluster, en ordre de Morton.
- Plafond de sommets : `DAG_CLUSTER_VERTICES` = 256, jamais lu par la partition ; un cluster dont les
  bandes posent plus de 256 sommets est **coupé en deux à l'encodage** (`constrain_wide`), les deux
  moitiés partageant la même boîte dessinée (`whole_box`).
- Ordre source conservé (`keep_order`) pour les surfaces à ordre de peinture (transparents, lignes,
  sprites) : pas de niveaux grossiers pour elles.
- Triangles sans aire (deux ou trois coins sur une position) : conservés, sans arête partagée,
  rattachés par la localité seule (journal, D-7).

### 2.3 Hiérarchie de niveaux (`geo/dag/levels.rs`, `groups.rs`, `reduce.rs`, `solved.rs`)

Chaque niveau au-dessus du niveau 0 :

1. Calcule les boîtes des clusters courants, étendues à la boîte atteinte par tous les niveaux.
2. Si le niveau compte au plus `DAG_GROUP_MAX` = 32 clusters, c'est **un seul groupe**. Sinon,
   construit l'adjacence des clusters par leurs arêtes externes comptées.
3. **Regroupement** : partition du graphe des clusters en parties de `DAG_GROUP_MIN` = 8 à
   `DAG_GROUP_MAX` = 32 clusters, par le même partitionneur. Coûts : `EDGE_COST` = 16 par arête
   partagée, `SIBLING_EDGE_COST` = 12 si les deux clusters viennent du même groupe du niveau
   précédent, `LINK_COST` = 4 par paire, `LOCALITY_COST` = 1 entre îles voisines.
4. **Réduction de chaque groupe**, en parallèle (rayon, ordre par identité) : cible `parents` =
   ⌈triangles des enfants / 256⌉ clusters (un niveau divise par deux), au moins autant que ce qu'il
   faut pour tenir le bord de coupe (2.6). Chaque cible est simplifiée « à neuf » depuis la région
   donnée. Taille de cluster visée : 126 triangles, puis 124, 122… tant que la re-découpe a besoin
   de plus de `parents` clusters, jusqu'à 64 exclu ; au-delà, **le groupe cale** (`stall`).
5. **Re-découpe** du résultat par le même clusterer, avec les arêtes externes recomptées.
6. **Pose** des nouveaux clusters dans l'ordre de leur identité (niveau 0 : plage de la partition ;
   plus haut : condensat du groupe et plage dans la re-découpe), pour que rien ne dépende de
   l'ordre de fin des tâches. Un niveau d'un seul groupe pose dans l'ordre de réduction.
7. Un groupe qui cale n'est **pas gardé** : ses enfants sont passés tels quels au niveau suivant
   (regroupés, ou racines du DAG). Un niveau dont tous les groupes calent termine le DAG.

Chaque groupe garde `children` (représentation fine) et `outputs` (représentation grossière) : l'un
ou l'autre couvre le groupe, jamais les deux.

### 2.4 Simplificateur (`geo/simplify/region.rs`, `region/collapse*.rs`, `region/quadric*.rs`)

Algorithme : effondrement d'arêtes ordonné par erreur quadrique (Garland et Heckbert 1997), avec
attributs portés par les sommets (Hoppe 1999, 2000), contrainte de volume, quadriques d'arête pour
les bords ouverts et de couture, optimiseur qui place le point fusionné. Écrit en Rust, mais réécrit pas à pas sur celui du moteur de bureau de référence (D-3, 12.0) ; la crate
`meshopt` n'intervient que pour décoder les sources compressées.

- **Cadre.** Positions lues en centimètres (×100), puis mises à l'échelle par la puissance de deux
  qui ramène la taille du triangle moyen (racine de l'aire moyenne, au moins 200 nm) entre 1/4 et
  1/2 d'unité. Les poids d'attributs sont écrits pour ce cadre, quelle que soit la taille du modèle.
  Une position qu'un effondrement laisse sur un sommet source est rendue au bit près.
- **Poids d'attributs** (`geo/dag/attributes.rs`) : normale 1 par flottant ; direction de tangente
  1/16 (`0.0625`), signe de bitangente 1/2 (`TANGENT_SIGN_WEIGHT`) ; couleur 1/16 par canal ;
  coordonnée de texture `1 / (128 · taille)` où la taille est la racine de l'aire moyenne d'un
  triangle dans l'espace de texture, au moins 1/1024 (donc au plus 8), 0 si `holdTextureCoordinates` ;
  os 0 (jamais mélangés, pris sur le sommet le plus proche).
- **Quadrique** : distance carrée à l'aire pondérée au plan de chaque triangle plus distance de chaque
  attribut à la valeur interpolée ; poids d'arête de bord `EDGE_WEIGHT` = 2 par unité de longueur
  (moitié sur une couture, dont le jumeau compte l'autre moitié).
- **Placement** du point fusionné : celui d'erreur minimale qui garde le volume, sinon d'erreur
  minimale, sinon le meilleur sur l'arête, sinon le milieu ; retenu seulement s'il reste dans le
  voisinage (deux fois la diagonale de sa boîte) et ne retourne aucun triangle. Une position
  verrouillée est la position fusionnée, quoi qu'elle coûte.
- **Coût** d'un effondrement : erreur des coins plus erreur des arêtes de bord ; chaque coin au plus
  son aire, le total au plus l'aire touchée (« une petite pièce coûte aussi peu qu'elle est petite »).
  Avec `edgeLengthBound` > 0, au moins le carré de chaque arête créée divisé par cette borne.
  Pénalités de file : sommet de plus de 24 triangles (`DEGREE_LIMIT`) 0,5 ; deux positions verrouillées
  fusionnées ou position « tenue » laissée sans triangle `LOCK_PENALTY` 1e8 ; triangle retourné
  `INVERSION_PENALTY` 100. L'erreur publiée est le plus grand coût réel, pénalités exclues.
- **Épuisement.** Si les effondrements s'épuisent au-dessus de la cible, des triangles sont retirés
  dans l'ordre jusqu'à la cible ; le plus grand triangle de la région est remis s'il n'en reste aucun.
- **`shapePreservation: area`** : après la résolution, le bord ouvert du matériau qui a perdu le plus
  d'aire est repoussé vers l'extérieur de ce qu'il a perdu (graine d'un LCG, facteur dans
  [0,75 ; 1,25[) ; un matériau qui a perdu plus de quatre fois l'aire qu'il garde ne bouge pas.

### 2.5 Erreur, sphères et bornes stockées

- Erreur d'un groupe : racine de la plus grande erreur quadrique, ramenée du cadre à l'objet (mètres),
  **jamais inférieure à l'erreur de ses enfants** (`max(error, child_error)`). Le cuiseur refuse un
  DAG dont l'erreur baisse d'un cluster à son parent (`DAG_ERROR_NOT_MONOTONE`).
- Sphère de projection : au niveau 0, boule des sommets du cluster (Ritter 1990) ; au-dessus, boule
  des boules des enfants du groupe producteur, donc emboîtée. Elle ne borne aucun sommet d'un cluster
  grossier : la **boîte dessinée** (`drawn_box`) borne ce que la page dessine et sert au culling.
- Par cluster stocké : `lod_error` (nul au niveau 0 et sur une feuille rognée), `parent_error`
  (infini pour une racine), `sphere`, `parent_sphere`, `whole_box`, `source_rank` (garde l'ordre
  d'un transparent), `group`, `source`.
- Modèle d'erreur versionné : `DAG_ERROR_MODEL` = `dag-group-qem-v4` (`rust/lib.rs`) ; un cache d'un
  autre modèle est refusé et recuit.
- Le runtime compare les erreurs **en demi-flottants** : erreur propre et de remplacement du cluster
  arrondies au plus proche, erreur minimale d'un nœud arrondie au plus grand demi-flottant ≤.

### 2.6 Bords verrouillés et bord de coupe (`geo/dag/clusters.rs`, `border.rs`, `border/cut.rs`)

1. Chaque arête d'un cluster de niveau 0 compte ses liens vers des triangles d'autres clusters.
2. Un groupe retire les arêtes que ses autres enfants parcourent et **verrouille les extrémités de ce
   qui reste** (arêtes partagées avec un autre groupe). Une arête que la simplification laisse
   identique rend son compte ; chaque cluster re-découpé ajoute ses liens vers les autres nouveaux
   clusters du groupe.
3. **Bord de coupe** (`cut_border`, ajouté les 14-15 novembre) : un maillage découpé dans une surface
   plus grande (tuile de terrain, bloc, cellule HLOD fusionnée) verrouille, à tous les niveaux de tous
   les groupes, chaque arête ouverte posée sur une face de sa boîte dont le triangle quitte cette
   face. Seuils : sur la face à `ON_FACE` = 1e-6 du plus grand côté de la boîte ; la face n'est une
   coupe que si la boîte a au moins `DEEP` = 1/8 du plus grand côté de profondeur (un ruban garde ses
   longs côtés libres ; un objet bien plus petit que le maillage fusionné n'en a aucun). Les pièces
   d'un maillage fusionné lisent leur propre boîte (`DagSettings::pieces`) et la boîte de leur cellule
   (`DagSettings::cell`). Un pli posé sur la coupe la garde ; une vitre à part reste libre.
4. Un niveau d'un seul groupe fait assez de clusters pour tenir ce bord (environ un triangle par
   sommet du bord) ; un niveau dont le bord remplit autant de clusters qu'il en contient **termine le
   DAG** (ses clusters sont les racines). Une tuile de 2048 triangles et 128 arêtes de bord finit sur
   252 triangles en deux clusters, pas 126 en un ; une feuille ouverte de 8192 finit sur 378 en trois.
5. Un groupe dont la résolution a déplacé une position du bord de coupe, ou l'a laissée dessinée par
   aucun triangle, **cale** et passe ses enfants tels quels (`HeldCut::holds`, `collapse/held.rs`).

### 2.7 Rognage des niveaux les plus fins (`geo/dag/trim.rs`)

`keptTriangles` (0 à 1, défaut 1) et `trimmedError` (≥ 0, pourcent de la taille du maillage, défaut
0) coupent le détail le plus fin : la coupe est cultivée depuis les racines, en remplaçant à chaque
pas le cluster d'erreur maximale par les clusters de son groupe, jusqu'à dépasser la part de
triangles ou passer sous l'erreur, et s'arrête sur un cluster source. Les clusters restants sont des
feuilles d'erreur 0 ; ceux dessous sont jetés. La grille de quantification reste fixée par les
clusters construits, rognés compris. Taille du maillage : racine du plus petit de 2 × aire et du
quart de la surface de la boîte.

### 2.8 Quantification et compression (`codec/bits/*`, `codec/disk.rs`)

- Positions : cellules de `2^-p` cm ; `p` = `positionPrecision` ou, par défaut, 7 moins la moyenne du
  log₂ des demi-diagonales des plus fins clusters en cm, arrondi, au moins 4 (`AUTO_MIN_POSITION_
  PRECISION`), tenu dans −20..43 puis abaissé jusqu'à ce que chaque cluster tienne sur au plus 21
  bits par axe (`MAX_POSITION_BITS`) ; un cluster trop large pour −20 refuse la compilation
  (`PAGE_ATTRIBUTE_RANGE`). Une cellule vaut `floor(p·100·2^p + 0,5)` en flottant simple ; la
  page garde la plus petite cellule par axe et, par sommet, son écart.
- Normales : projection octaédrique, `normalPrecision` bits par axe (1 à 15, défaut 8), code choisi
  parmi les quatre cellules voisines.
- Tangentes (si `storedTangents`) : angle autour de la normale en `2^tangentPrecision` pas (0 à 12,
  défaut 7) plus le signe de bitangente.
- Couleur : 4 canaux de 8 bits, minimum et largeur par page. Coordonnées de texture : jusqu'à 8
  jeux, codes de 20 bits (signe, exposant 5, mantisse 14), ordre des codes = ordre des valeurs.
- Disque : triangles en **bandes** (fenêtre `STRIP_WINDOW` = 32 sommets, distances de 5 bits, trois
  mots de masques S, L, W par 32 triangles) ; les sommets partagés avec d'autres clusters sont des
  **références** (paires cluster/index, rang de paire jusqu'à `MAX_PAIR_RANK` = 255, chaîne relative
  d'au plus `MAX_RELATIVE_CHAIN` = 6 pages) ; tous les autres champs en flux de deltas, signe replié,
  octets répartis en trois plans. Une page de 128 triangles sur 75 sommets : 1 012 octets résidents,
  1 396 en première version du format 10 (flux disque en plans de deltas), 1 144 en format 11 (bandes et
  références, page seule), 784 si la moitié des sommets est nommée (formules de la documentation du format
  des pages de Trillion3D ; le format disque courant est le 12).
- Un paquet de pages est stocké raw-deflate (niveau le meilleur) seulement s'il est strictement plus
  petit.

### 2.9 Ordre pour le cache

Trillion3D n'a pas de passe d'optimisation de cache de sommets au sens classique. L'ordre des
sommets d'une page est l'**ordre de première utilisation** le long des bandes (`first_use`), les
triangles sont dans l'ordre des bandes, et les clusters d'une page de streaming sont dans l'ordre de
remplissage (grossier vers fin, ordre de Morton sur une grille de 1024 cellules par niveau,
bits inversés un niveau sur deux). `[à vérifier]` aucune mesure du gain d'un autre ordre n'a été lue.

### 2.10 Paramètres de compilation de la géométrie (valeurs par défaut)

| Paramètre | Valeur par défaut | Note |
|-----------|-------------------|------|
| Triangles par cluster | 128 (parties de 124 à 128) | `DAG_CLUSTER_TRIANGLES` |
| Sommets par cluster à l'encodage | 256 | coupe en deux au-delà |
| Clusters par groupe | 8 à 32 | `DAG_GROUP_MIN`, `DAG_GROUP_MAX` |
| Cible de cluster d'une réduction | 126, −2 par essai, arrêt à 64 | `solved.rs` |
| `simplification` | `qem-endpoints` (ou `none` : niveau 0 seul, chaque cluster racine) | argument de job |
| `triangleBudget` (scope `slice`) | 150 000 | `DEFAULT_TRIANGLE_BUDGET` |
| `ramBudgetMb` | 4 096 (minimum 64 ; 3 584 maximum en Wasm) | admission |
| `threads` | tous les cœurs, 1 à 64 | |
| `keptTriangles`, `trimmedError` | 1 ; 0 | rognage |
| `dropNearCollapsed` | faux | 200 nm |
| `alwaysResidentKib` | 0 (une page racine) | pages racines épinglées |
| `shapePreservation`, `edgeLengthBound`, `holdTextureCoordinates` | `none`, 0, faux | par maillage (`extras`) |

---

