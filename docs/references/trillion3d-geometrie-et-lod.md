# Trillion3D : géométrie, LOD, HLOD et streaming de pages

> **Notions, pas plafond (DEC-057).** Cette étude décrit Trillion3D, la cible de l'export web. Le moteur natif n'est pas tenu par elle : il vise plus haut, et on ne bride qu'à l'export. Les exigences `EX-#` sont des propositions de l'agent lecteur, à peser dans les designs (`docs/regles/11-trillion3d.md`).

> **État lu le 2026-11-16.** Le mainteneur corrige en ce moment ce que Trillion3D tenait
> d'Unreal : des noms, des valeurs par défaut, l'architecture de la lumière indirecte et
> des ombres (DEC-037). Ces points ne se reprennent pas. Relire Trillion3D et remettre
> cette étude à jour avant de s'en servir (`docs/regles/11-trillion3d.md`, T3D-11).

> Référence d'étude, lecture seule de Trillion3D. Rédigée pour l'architecte de Trillion3D Desktop, qui n'a pas
> à rouvrir Trillion3D. Les deux projets appartiennent au même mainteneur : les noms de fichiers,
> de types, de réglages et de formats de Trillion3D sont cités tels quels pour la correspondance à l'export ;
> ils n'engagent pas Trillion3D Desktop, dont les noms l'emportent (DEC-060), et ceux que Trillion3D tient
> d'Unreal ne se reprennent pas (12.0). Dernière lecture : 2026-11-16. Trillion3D bouge vite (17 772 commits depuis le
> 2026-09-12) : les valeurs citées sont celles lues ce jour-là.
> Ce document décrit. Il ne propose aucune architecture : les exigences (`EX-`) et les questions
> (`Q-`) sont en section 12.

> **Trois classes, partout dans cette étude (décision du mainteneur du 2026-11-16).** Chaque élément de
> Trillion3D (nom, valeur, architecture, code) tombe dans une seule de ces classes, et l'étude dit laquelle.
> 1. **Établi repris d'Unreal** : un commit, un commentaire ou un audit de Trillion3D le dit. Jamais repris
>    (DEC-071, T3D-10). Ce n'est pas un indice : la valeur native se mesure sans partir de celle-là.
> 2. **Origine à établir** : rien dans le source ne le dit. C'est un **indice permis**, un point de départ
>    possible, à mesurer avant tout usage (T3D-9). Cela ne se traite pas comme venu d'Unreal.
> 3. **Du mainteneur** : il l'a mesuré, corrigé ou réglé lui-même. Une notion à peser (T3D-2).
>
> « Selon toute vraisemblance » n'est pas une classe : ou le source le dit (classe 1), ou il ne le dit pas
> (classe 2). Le 12.0 de cette étude donne la classe de chaque élément de géométrie ; **pour les noms et
> l'échelle des niveaux de rendu, la pression du pool et les niveaux de l'anticrénelage, la table 10.0 de
> l'étude des niveaux de rendu fait foi** (`trillion3d-niveaux-de-rendu.md`).

Légende : `[à vérifier]` = non lu, déduit, ou contradictoire entre deux sources. Les chemins sans
préfixe sont relatifs à `Trillion3D-Motor/` (`Motor/`).
`rust/` = `packages/asset-compiler-rust/src/`, `geo/` = `packages/geometry-rust/src/`, `codec/` =
`packages/page-codec-wasm/src/`, `core/` = `packages/sdk-core/src/`, `browser/` =
`packages/sdk-browser/src/`. Un numéro hexadécimal court (`f088fb191d`) est un commit de
Trillion3D, retrouvable par `git show`. Les noms internes d'un moteur tiers ne sont pas cités :
quand Trillion3D dit qu'il « suit la référence », on écrit « moteur de bureau de référence » : c'est
Unreal Engine (fonctionnalité Nanite pour la géométrie virtualisée). Ce qui en vient est rassemblé en 12.0.

---

## 1. Vue d'ensemble

Trillion3D traite la géométrie comme un moteur de géométrie virtualisée : un modèle est cuit une
fois en une **hiérarchie de clusters (DAG)**, chaque cluster porte l'erreur de simplification qui
l'a produit, et le runtime choisit à chaque image, sur GPU, une coupe de ce DAG dont l'erreur
projetée reste sous un seuil en pixels. Au-dessus, un **HLOD par cellules** remplace des groupes
d'objets lointains par un acteur fusionné, approché, voxélisé ou simplifié. Le tout est découpé en
pages de 128 Kio, streamé, et tient dans un pool GPU de budget fixe.

### 1.1 La chaîne, du modèle source au triangle affiché

| # | Étape | Où | Quand |
|---|-------|----|-------|
| 1 | Lecture de la source (glTF, FBX, OBJ, USD, Alembic, `.blend`, Maya ASCII, Unity…), normalisation en glTF interne, décodage meshopt et Draco | `rust/plugins`, `rust/compiler/source/load.rs` | compilation |
| 2 | Partage des maillages au contenu identique (comparaison d'octets, pas de noms) | `rust/compiler/source/mesh_share.rs` | compilation |
| 3 | Admission mémoire : primitives compilées par vagues dans un budget de RAM | `rust/compiler/budget/admission.rs`, `rust/compiler/plan.rs` | compilation |
| 4 | Construction des sommets, repères de tangentes, soudure | `geo/dag/input/*` | compilation |
| 5 | Niveau 0 : partition du graphe de triangles en clusters de 124 à 128 triangles | `codec/clusters.rs`, `codec/partition.rs` | compilation |
| 6 | Niveaux suivants : groupes de 8 à 32 clusters, simplification du groupe à bords verrouillés, re-découpe, jusqu'à une racine | `geo/dag/levels.rs`, `reduce.rs`, `solved.rs`, `geo/simplify/region/*` | compilation |
| 7 | Contrôle de monotonie de l'erreur, rognage optionnel des plus fins niveaux | `geo/dag/quality.rs`, `trim.rs` | compilation |
| 8 | Sphères d'erreur, boîtes dessinées, grille de quantification des positions | `geo/dag/bounds.rs`, `codec/balls.rs`, `codec/bits/grid.rs` | compilation |
| 9 | Pages `WGP3` : bandes de triangles, références de sommets partagés, plans d'octets | `codec/encode.rs`, `codec/disk.rs`, `codec/clusters/strip.rs` | compilation |
| 10 | Affectation aux pages de streaming (128 Kio) et pages racines (32 Kio), dépendances | `rust/compiler/pages/bundles.rs`, `dependencies.rs` | compilation |
| 11 | Arbre de culling (4 enfants par nœud) sur les parties de groupes | `codec/culling/tree.rs` | compilation |
| 12 | Manifeste en colonnes binaires, objets adressés par contenu, pointeur | `rust/manifest_binary.rs`, `rust/compiler/cache/*` | compilation |
| 13 | HLOD : grilles, cellules, acteurs (fusion, coque, voxels, simplification), tables du monde | `rust/hlod/*` | compilation |
| 14 | Lecture des pages (une requête HTTP par paquet), contrôle de condensat, décompression raw-deflate | `browser/geometry/cluster/pages.ts` | exécution, worker |
| 15 | Installation : deux passes compute transcodent le disque vers la page résidente | `browser/geometry/pages/install/*` | exécution, GPU |
| 16 | Coupe du DAG : descente de l'arbre de culling, règle de coupe, occlusion Hi-Z en deux passes | `browser/geometry/dag/shader/*` | exécution, GPU |
| 17 | Liste des clusters visibles, classement, rastérisation matérielle (grands) ou logicielle en compute (petits) dans un visibility buffer | `browser/visibility/*` | exécution, GPU |
| 18 | Shading différé par classe de matériau | `browser/materials/*` | exécution, GPU |

Ce qui est décidé à la compilation : tout le LOD (niveaux, erreurs, sphères), les bords verrouillés,
la quantification, la disposition en pages, les dépendances de pages, l'arbre de culling, les
cellules et acteurs HLOD. Ce qui est décidé à l'exécution : le seuil, la coupe, l'occlusion, la
résidence, l'ordre de chargement. Le runtime ne recalcule jamais une simplification, sauf pour un
maillage fabriqué par la page (`geo/runtime.rs`, même code compilé en Wasm).

### 1.2 Principes qui reviennent partout

- **Un DAG, une règle.** Chaque cluster a `lod_error` (erreur du groupe qui l'a produit) et
  `parent_error` (erreur du groupe qui le remplace), monotones. Une coupe plate `parent_error > t
  >= lod_error` couvre la surface exactement une fois.
- **Les bords sont verrouillés à la compilation**, donc aucune fissure ni raccord au runtime.
- **Même code des deux côtés.** `trillion3d-geometry` et `trillion3d-page-codec` servent le
  compilateur natif et le module Wasm du navigateur : mêmes octets.
- **Déterminisme.** Tout est ordonné par identité, jamais par fin de tâche ; deux machines cuisent
  les mêmes octets (section 6).
- **Chaque dérive est nommée.** Un groupe qui ne se réduit pas est compté (`stall`), un budget
  dépassé coarsifie au lieu de refuser, un tampon trop petit émet un avertissement de débordement.

---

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

## 3. LOD à l'exécution

### 3.1 Critère de sélection

- Seuil : `pixelError` du monde, **1 pixel par défaut** (`DEFAULT_PIXEL_ERROR`, `core/lod/policy.ts`).
  `0` garde les feuilles exactes (« source »). Préréglages `LOD_QUALITY` : `source` 0 px, `high` 1 px,
  `balanced` 4 px. Les niveaux de qualité du moteur (`smooth`, `balanced`, `fine`, `max`,
  `cinematic`) **ne touchent pas** `pixelError` : ils écrivent seulement `cutViewDistanceScale`
  (0,4 ; 0,6 ; 0,8 ; 1 ; 10 pour `cinematic`). Échelles de distance : classe 1, reprises d'Unreal ; noms de niveaux : classe 2, origine à établir (table 10.0 de l'étude des niveaux de rendu).
- Seuil effectif = `pixelError / (biais d'upscale × échelle de qualité)`, avec :
  - biais d'upscale (`lodBiasFactor`, `cutLodBiasFollowsUpscale` vrai) : si le TAA reconstruit vers
    un affichage plus large, `min(largeur affichage / largeur rendue × 2^-cutLodBiasOffset,
    2^-cutLodBiasMin)` ; `cutLodBiasOffset` 0, `cutLodBiasMin` −2 (donc jusqu'à 4 fois plus fin) ;
  - échelle de qualité = `min(échelle de pression du pool, fraction du budget de temps GPU)`.
- Erreur projetée : l'erreur d'un cluster (mètres, échelle du placement par son **plus grand axe**,
  D-5) est transformée par sa sphère de LOD. Le shader compare `s · t <= F · échelle · E` où `s` est
  l'échelle d'arête projetée (profondeur × cosinus de l'angle à l'axe, minimale ou maximale sur la
  sphère, plan proche pris en compte, 1 en orthographique), `F` les pixels par unité à profondeur 1
  (moitié de l'échelle verticale de projection × hauteur de rendu), `t` le seuil. Écrit multiplié,
  pour qu'un seuil nul garde toute erreur non nulle. La version TypeScript de référence
  (`core/lod/screenErrorBound.ts`) donne un majorant certifié : `E = f·δ·√(w_m² + (p·(ℓ+ρ))²) /
  (w_m · w_{m−δ})` (δ erreur déformée, ρ rayon, ℓ distance de la sphère à l'axe), infini si la
  sphère atteint le plan proche ; la décroissance avec la distance garantit la monotonie de la coupe.
  `[à vérifier]` lequel des deux calculs fait foi côté GPU : la lecture montre `edgeScales` dans le
  shader et le majorant dans le miroir de test.

### 3.2 Parcours de la hiérarchie

1. **Arbre de placement** (groupes de `TREE_SPAN` placements, 64 d'après la description de
   `cutDrawDistanceCulling`, puis cellules) au-dessus de tous les placements ; boîtes du monde,
   refaites sur GPU par le bas.
2. Pour chaque placement, descente par **niveaux** de son arbre de culling (un arbre par niveau de
   DAG, 4 enfants par nœud, feuilles = parties de groupes sur une même page, un nœud porte boîte,
   boule de LOD, erreur de remplacement maximale, erreur propre minimale, premier enfant, nombre
   d'enfants, première page, nombre de pages). Les enfants d'un nœud n'entrent en file que si le nœud
   est gardé.
3. **Nœud gardé** si sa boîte (agrandie de la portée de déformation) rencontre le frustum et si
   l'erreur qu'il remplace se voit au seuil à sa boule de LOD.
4. **Feuille** : sa plus petite erreur propre ne se voit pas, même à sa plus proche, sauf si le
   groupe plus fin d'un cluster n'est pas résident (`cutMinLodCulling`) ; une feuille gardée et vue
   demande ses pages (première page, nombre, priorité).
5. **Cluster dessiné** : `résident && parentError > t && (ownError <= t || !résident(groupe fin))`.
   Le dernier terme garde le parent à l'écran tant que le groupe plus fin n'est pas arrivé : jamais de
   trou. La résidence est celle **fermée par groupe** (un groupe n'est résident que si tous ses
   clusters le sont).
6. Chaque vue (principale, ombres, cartes) a sa propre coupe ; les placements d'un même modèle
   partagent l'état de résidence (`PackedDag.shares`) : un million d'instances, un état.

### 3.3 Continuité entre niveaux : fissures et sauts visibles

- **Fissures** : impossibles entre clusters d'un même DAG puisque les arêtes partagées entre groupes
  sont verrouillées à chaque niveau ; entre deux maillages d'une même surface (tuiles, cellules
  fusionnées), le bord de coupe verrouillé joue ce rôle (2.6).
- **Recouvrement** : la règle de coupe couvre chaque surface exactement une fois ; une preuve « pas
  de trou » existe sur la coupe dessinée (`20814c9a2d`).
- **Sauts visibles** : aucun fondu entre niveaux. Le seuil de 1 pixel (`high`) rend la différence
  sous-pixel, et le TAA la lisse. Rien d'autre n'a été trouvé `[à vérifier]` : pas de dithering ni de
  morphing de sommets.
- **Bascule HLOD** : un acteur HLOD est dessiné « tant que sa cellule est visible et que la cellule
  qu'il remplace ne l'est pas » ; la bascule est **une image pour les deux côtés** (`worldFollow.ts`) :
  l'acteur d'un parent ne s'affiche jamais par-dessus ce que montre son enfant, aucune paire
  coplanaire n'est dessinée, et un acteur qui demande un échauffement (`hlodWarmupFrames` = 5)
  attend que sa géométrie et ses textures soient demandées pendant ces images avant d'être montré.

### 3.4 Culling

| Culling | Où | Réglage (défaut) |
|---------|----|------------------|
| Frustum (cellule, nœud, cluster) | GPU, descente | `cutFrustumCulling` (vrai) |
| Occlusion Hi-Z, **deux passes** | GPU | `cutTwoPassOcclusion` (vrai), `cutOcclusionCulling` (vrai) |
| Feuille trop grossière | GPU | `cutMinLodCulling` (vrai) |
| Distance de dessin par objet ou instance | GPU | `cutDrawDistanceCulling` (vrai), `cutViewDistanceScale` (1) |
| Plan de clip | GPU | `cutClipPlaneCulling` (vrai) |
| Boîte ne couvrant aucun centre de pixel | GPU, toutes passes | non réglable |
| Faces arrière | raster, par ligne de matériau à une face | pas de cône de normales (voir D-17) |

Occlusion en deux passes : (1) la passe principale teste cellules, nœuds, clusters contre la
**pyramide de profondeur de l'image précédente**, à la pose où cette image les a dessinés ; masqués,
ils sont gardés sur des listes « post » ; (2) le raster dessine les clusters de la passe principale,
la pyramide est reconstruite sur cette profondeur, la passe « post » reteste les éléments masqués à
la pose courante ; encore masqués, ils ne sont ni dessinés ni demandés. Première image, pyramide
refaite après redimensionnement, ou interrupteurs coupés : une passe, aucune occlusion. Une pyramide
« amorcée » (petit dessin de `hizPrime`, défaut `whenMissing`) évite l'image sans historique.

### 3.5 Où tourne chaque étape

| Étape | Lieu |
|-------|------|
| Seuil, uniformes de la coupe | CPU (fil principal), une fois par vue et par image |
| Descente, règle de coupe, occlusion, liste des visibles, demandes de pages, file d'éviction | GPU (compute) |
| Lecture du retour GPU (demandes triées, radix au-delà de quelques milliers de pages), priorités, victimes | CPU, un passage par image, en retard d'une ou plusieurs images |
| Décodage des paquets, contrôle de condensat | worker |
| Installation des pages | GPU, deux passes, un lot par tâche |
| Classement des clusters, raster matériel ou logiciel (groupes de 64 fils, 8 bits de sous-pixel, boîte de 64 pixels au plus par triangle) | GPU |
| Coupe CPU | **référence de test uniquement** (`geometry/cut/take.fixture.ts`) |

Choix du raster par cluster : matériel si sa boîte coupe le plan proche ou lointain, ou si son plus
long bord se projette à `hardwareRasterEdgePixels` = 32 pixels ou plus (au plus 64) à la plus proche
de sa sphère ; sinon logiciel. Faute d'atomique 64 bits dans le navigateur, le raster logiciel fait
deux phases (profondeur, puis identifiants).

### 3.6 Dégradation sous pression

- **Pool plein** : les demandes uniques en pourcentage des emplacements payés par le budget ; au-delà de
  `streamingQualityMaxPoolPercent` (85) deux mises à jour de suite, l'échelle chute de 3 % (×0,97) par
  mise à jour jusqu'à `streamingQualityMinScale` (0,3) ; en dessous de `streamingQualityMinPoolPercent`
  (70) trente mises à jour de suite, elle remonte de 1 % (×1,01). Au plancher, le pool saturé dessine
  les parents plus grossiers de ce qui ne tient pas.
- **Budget de temps GPU** : `cutEdgeScaleBudgetMs` (0 = aucun) et `cutEdgeScaleMinPercent` (30) font
  croître le seuil jusqu'à 3,33 fois.
- **Listes pleines** : `cutMaxNodes` 2 097 152, `cutMaxCandidateClusters` 16 777 216,
  `cutMaxVisibleClusters` 4 194 304 ; au-delà, le travail restant est abandonné, un avertissement nomme
  le haut-fond, et la vue coarsifie son seuil avec hystérésis jusqu'à tenir (`db75e4e8f6`, `913b13c527`).
- **Terrain** (hors DAG) : niveaux d'échantillonnage `2^L`, plus grossier niveau dont l'erreur est sous
  la distance de la boîte au seuil `pixelError`, remontée de niveau seulement au-delà de 10 % de plus
  (`COARSER_MARGIN`).

---

## 4. HLOD

### 4.1 Ce que c'est dans Trillion3D

Un HLOD est une **liste de couches** (`hlod.layers`), chacune avec un constructeur, ses réglages et
une couche parente. Un objet reçoit au plus une couche (marque `extras.hlod`, sinon première règle
`assign`, sinon couche de l'acteur du monde, sinon `default`) et suit la chaîne des parents ; chaque
couche produit **un acteur par cellule** de sa grille, chaque grille ayant sa cellule et sa portée de
chargement. Chaque acteur est construit **à partir des objets d'origine de sa cellule**, jamais à
partir des acteurs du niveau inférieur : les niveaux se construisent côte à côte.

| Constructeur | Ce que l'acteur est |
|--------------|---------------------|
| `instanced` | les objets eux-mêmes, au dernier LOD de leur maillage si `clusterDag: false` ; HLOD 0 par défaut |
| `merge` | les objets de la cellule fusionnés en un maillage (jamais simplifié), chaque source à son LOD (`calculate` : quand sa sphère couvre `lodScreenSize` = 0,25 de la vue ; ou `lowest` : le maillage de repli), matériaux gardés ou fusionnés en un atlas |
| `approximate` | une coque fermée par cellule (champ de voxels par nombre d'enroulement sur GPU, marching cubes, simplification), matériaux cuits dans un atlas |
| `voxel` | les objets voxélisés ensemble en niveaux de briques de 4³ voxels |
| `simplify` | les objets refondus à travers leur volume (champ de distance signé, effondrement quadrique à volume gardé), matériaux transférés par rayons |

### 4.2 Construction des groupes

1. Assignation : une seule couche par objet, avant tout travail ; une marque ou un acteur qui nomme
   une couche inconnue est jeté et signalé (`hlod-mark-dropped`).
2. Grilles : sous `hashSet` (défaut), grille lâche par niveau, chaque niveau doublant le précédent :
   niveau `i` = `2 << i` fois la cellule et la portée de la grille principale (HLOD 0 à 3 : cellules de
   256, 512, 1 024, 2 048 m, chargées à 512, 1 024, 2 048, 4 096 m). Grille principale par défaut :
   cellules de 128 m chargées à 256 m. Sous `spatialHash`, carrés centrés sur l'origine, 256 m et 512 m
   par défaut.
3. Chaque cellule construit un acteur par couche parente de la chaîne ; les couches d'un même parent
   partagent l'acteur.
4. Un objet qui bouge (peau, morphe, animation) ou marqué `hlodInstance` se tient lui-même dans chaque
   acteur de sa chaîne, par une ligne (maillage source, matrice du monde) livrée avec les pages racines
   de la cellule.
5. Une couche non chargée spatialement (`spatiallyLoaded: false`) est toujours chargée : rien n'est
   construit au-dessus, et la vue n'est jamais limitée.
6. Refus (`INVALID_OPTIONS`) : champ que le constructeur ne prend pas, nom en double, cycle, chaîne de
   plus de 256 niveaux (8 bits dans la table du monde), parent aux matériaux de ses sources au-dessus
   d'une couche aux matériaux propres, couche assignée à aucun objet.

### 4.3 Fusion et simplification de groupes d'objets

- `merge` ne simplifie jamais : la grossièreté d'un niveau vient (a) du LOD choisi par source, (b) de
  `clusterDag` (vrai par défaut pour `merge`), qui donne à chaque acteur son propre DAG (D-6).
- Maillage de repli d'une source (`merge/fallback.rs`) : simplifié une fois sur toute sa surface à
  `RELATIVE_ERROR` = 1 % de sa taille, triangles visés = tous (`TRIANGLES` = 1), au moins `AT_LEAST` =
  64, coupe poursuivie de `OVERSHOOT` = 4 096 triangles, plancher `LIMIT` = 256 ou le nombre qui tient
  le bord de coupe.
- `approximate` : voxels de `accuracy` (1 m par défaut, grille de 64 à `voxelClamp` 1 024 par arête),
  épaississement automatique (1,5 voxel), parties minuscules ignorées (0,05), seuil d'enroulement 0,5,
  comblement des trous (0,1 m), occlusion `visibility`, simplification de la coque à `deviation` 0,1 m,
  normales dures à 60°.
- `simplify` : voxel dérivé de la taille à l'écran (50 à 900 pixels × 1,95/3), effondrements quadriques
  jusqu'à un coût de un cube d'un pixel ou 1/500 des triangles ; transfert d'attributs à seize
  échantillons par texel, rayons jusqu'à six voxels.
- Atlas : taille automatique plafonnée à 1 024 (`MAX_AUTO_HLOD_TEXTURE_SIZE`), tout atlas abaissé pour
  tenir 2 Gio et dit (`hlod-atlas-lowered`). Les matériaux translucides sont cuits « vus à travers »
  (huit couches au plus).

### 4.4 Critères de bascule

- La bascule est une **distance** : une cellule de grille est voulue quand la source de streaming (la
  caméra par défaut, cercle ou secteur) est à moins de la portée de la grille ; l'acteur d'un niveau
  s'affiche quand sa cellule est visible et que la cellule qu'il remplace ne l'est pas. Ce n'est pas
  une erreur projetée : les `cellSize` et `loadingRange` fixent la distance.
- `hlodForcedLevel` (−1 = selon la distance) force un niveau ; `hlodEnabled` (vrai) coupe tout.
- Une couche avec `clusterDag` coarsifie en plus **à l'intérieur** de son acteur par le même seuil en
  pixels ; sans DAG, l'acteur est son niveau 0 seul, dessiné entier à toute distance.

### 4.5 Lien avec le découpage du monde et le streaming

La partition (`hashSet` ou `spatialHash`) place chaque objet dans une cellule d'une grille ; les
objets attachés sont chargés ensemble. Les cellules HLOD vivent sur les grilles de leur niveau. Ordre
de chargement (`hashSet`) : priorité de la source, niveau plus haut d'abord, priorité de grille, puis
rapport de distance (distance carrée à la boîte sur rayon carré, plafonné à 1, pondéré par le cosinus
de l'axe de vue). `worldStreamingMaxLoadingCells` = 4 cellules chargées à la fois ; rayon de
streaming par défaut `worldStreamingRadius` = 100 m ; priorité de source 128. Aucune image n'est
présentée avant que chaque cellule voulue visible ait son contenu et ses racines résidentes
(`firstImage.ts`), sauf saut de caméra de plus de 100 m. Un acteur reste dessiné jusqu'à ce que son
remplaçant soit prêt. `blockOnSlowStreaming` (compilé, défaut faux) peut faire attendre les cellules
proches.

### 4.6 Coût de construction

- Chaque tâche de cellule est un job d'une admission unique, estimée sur les objets lus (octets de
  travail, `merged_bytes`), admise quand ses octets tiennent à côté des jobs en cours, les plus longs
  d'abord (chemin critique) ; la pièce de RAM est fixe ou mesurée (octets résidents du processus), les
  estimations mises à l'échelle de ce que le processus a mesuré.
- **Incrémental** : la clé d'un job de cellule nomme le format (`HLOD_CELL_VERSION`,
  `WORLD_ROOTS_VERSION` 40), les réglages communs, les options résolues de la couche, la recette, le
  niveau et le contenu (empreinte de la géométrie, matrice, matériau et octets des textures de chaque
  objet, et pour une cellule haute le contenu de chaque cellule dessous). Un objet déplacé reconstruit sa
  cellule de niveau 0 et chaque cellule au-dessus ; le budget de RAM et les fils n'entrent dans aucune
  clé.
- La cuisson d'atlas se fait sur **un seul périphérique GPU sans tête par processus** (Metal, Vulkan,
  D3D12 ou GL) ; sans GPU : `GPU_UNAVAILABLE`. Une scène de coque tient dans une seule liaison de
  stockage : au-delà de `max_storage_buffer_binding_size`, `GPU_BAKE_FAILED`. L'atlas lit les sources par
  22 vues (6 axes, 8 coins, 4 arêtes hautes, 4 arêtes latérales).

---

## 5. Pages, streaming et résidence

### 5.1 Découpage

| Notion | Valeur |
|--------|--------|
| Page de géométrie (`WGP3`) | un cluster : 128 triangles, 256 sommets au plus |
| Page de streaming | 128 Kio résidents, 256 clusters au plus (`STREAM_BUNDLE_BYTES`, `STREAM_PAGE_CLUSTERS`) ; une seule case du pool |
| Page racine | 32 Kio, 64 clusters au plus (`ROOT_PAGE_BYTES`, `ROOT_PAGE_CLUSTERS`), autant que `alwaysResidentKib` en remplit, une au moins |
| Remplissage | groupes de la racine vers le fin ; par niveau, ordre de Morton des boules de LOD (grille de 1024) ; un cluster entre tant que la page tient ses octets résidents plus un cluster |
| Dépendances | une page liste chaque page de chaque groupe qui contient une sortie de ses clusters (pages racines pour ce que rien ne remplace), fermées transitivement ; une page racine ne liste que des pages racines |

### 5.2 Codec

Format disque 12 (`VERSION`), page résidente de mot de version 11 (`RESIDENT_VERSION`), dont les flux sont ceux du
format 10 derrière une table de décalages (la documentation du format appelle ce layout « format 10 » en tête
de son document, et le code le numérote 11 : le code fait foi) ; le disque est compact (bandes,
références, plans de deltas), le résident lisible en place par les shaders (flux à largeur propre
derrière une table de décalages de 15 mots). Un paquet de pages est compressé raw-deflate si
strictement plus petit ; lu par une requête HTTP Range, condensat sha256 vérifié, inflaté par
`DecompressionStream('deflate-raw')`. **Installation** : lot ouvert pendant les micro-tâches d'une
tâche, parti à 512 pages ou 4 Mio de zone de dépôt, au premier tour de tâche suivant, ou avant toute
autre soumission ; passe 1 (un groupe de travail par page) déplie les bandes et écrit chaque sommet
stocké, passe 2 (un niveau de pages par dispatch) copie les sommets nommés depuis les clusters qui les
tiennent ; chaîne de plus de 16 niveaux soumise en plusieurs tours.

### 5.3 Priorités et file de chargement

- Une vue demande une **feuille** de l'arbre de culling (clusters d'un groupe, pages consécutives) en
  trois mots : première page, nombre, priorité. Priorité = portée de l'erreur remplacée sur le seuil,
  dans un mot de priorité (catégorie sur les deux bits hauts, bits du flottant dessous).
- Demandes : tables de 65 536 entrées au départ (`streamingMinRequests`), croissance au quart, jusqu'à
  1 048 576 (`streamingMaxRequests`), restitution d'un cinquantième par lecture après trente sous la
  moitié.
- Pages demandées = pages des feuilles que chaque vue demande à la priorité la plus haute, plus les
  pages dont elles dépendent à priorité +1 par saut. Une page demandée n'est jamais victime. Mises à
  jour **différentielles** : on ne reconstruit pas la coupe entière, on diffère les listes triées.
- Départs : au plus `streamingMaxPendingPages` = 128 en attente, plus haute priorité d'abord ; chacune
  prend une case libre, sinon la première page de l'ordre d'usage que cette mise à jour ne demande pas, qui
  a atterri, ne contient aucune page racine et dont aucune page démarrée ne dépend.
- Installations : au plus `streamingMaxInstallsPerFrame` = 128 par image, dans l'ordre de départ ;
  `streamingBandwidthLimit` (−1 = aucune) simule une bande passante.
- Échec de lecture (réseau, 5xx, 404, 30 s sans rien reçu) : remis en file aussitôt, `streamingNumRetries` = 3.
  Après abandon l'objet est invalide.
- Lecteurs : `DEFAULT_PAGE_WORKERS` = 128 lectures, `DEFAULT_PAGE_TRANSFER_BYTES` = 16 Mio.

### 5.4 Budgets et éviction

| Budget | Défaut |
|--------|--------|
| `world.budget.gpu` | 2 007 Mio, divisé par `world.budget.split` |
| `world.budget.geometryPool` | 512 Mio : cases de 128 Kio, puis région racine en grains de 32 Kio |
| Région racine à l'ouverture | 2 048 grains (`DEFAULT_INITIAL_ROOT_PAGES`) |
| `world.budget.texturePool` | 512 Mio |
| Liste des clusters visibles | 12 octets par cluster |
| Mémoire hôte | 14 octets par page de streaming du catalogue |
| Magasin des coupes à l'exécution | 512 Mio d'IndexedDB (`CUT_STORE_BYTES`) |

Ce qui est ordonné d'abord au GPU est l'**ordre d'éviction** : chaque règle de dernier usage (horodatage
de groupe remonté jusqu'aux racines, toutes les vues sur l'horloge de l'hôte, la vue d'avance sous la
caméra) y est portée ; l'hôte ne tient aucune horloge (`b22e50cfb5`, `be6e4eca56`). Le pool est
**LRU** par cet ordre ; jamais de victime tant qu'une page démarrée ou résidente en dépend, ni tant
qu'une coupe tenue la dessine. La couverture racine (pages racines) est épinglée à vie ; un budget sans
case de streaming le dit (`root-cover`). Un budget dépassé n'est jamais refusé : on dessine plus
grossier (`coverageBudgetLimited`, `geometryPoolSaturated`) ; seules des valeurs absurdes ou un
plancher que l'appareil refuse échouent, nommées.

### 5.5 Ce qui est affiché quand une page manque

La **règle de coupe** garde le plus proche **ancêtre résident** : un groupe plus fin non résident garde
son parent à l'écran, jamais un substitut de tout le primitif ni de la racine. Une page absente
(mémoire courte, non téléversée, dépendance qui ne tient pas, caster d'ombre sans case) donne le même
repli, en coarsifiant le voisinage d'un niveau. Un acteur HLOD reste dessiné jusqu'à ce que son
remplaçant soit prêt ; une cellule n'apparaît que si son parent, voulu, est déjà montré. Une ombre ne
dessine jamais un niveau plus grossier au-dessus de la forme résidente la plus fine (`0ad3dcf8ac`).

---

## 6. Format

### 6.1 Fichiers produits

Un dossier de cache par clé : `native/<scope>/manifest.json` (le pointeur) nomme
`native/<scope>/<clé>/`, qui contient `clusters.json` (racine de taille fixe, une page de tête et des
pages de maillages, chacune avec son fichier de colonnes), les pages, et les produits ci-dessous. Les
objets partagés sont `native/objects/<sha256>.bin` (adressés par contenu), les textures sous
`native/textures/v<N>/<sha>/`, les dérivés relus sous `native/derived/<implémentation>/<type>/<clé>.bin`
(dont les jobs de cellule HLOD, `hlod-cell`).

| Famille | Version lue | Contenu géométrique |
|---------|-------------|---------------------|
| Colonnes du manifeste (`manifest-page-<sha>.bin`) | `MANIFEST_BINARY_VERSION` 23 (22 et 21 lisibles), 28 colonnes | erreurs, sphères, boîtes, premier/dernier enfant, `cullingNodes` à `CULLING_STRIDE` 16 nombres, dépendances |
| Pages `WGP3` | disque 12 ; résident : flux du format 10 derrière une table, mot de version résident 11 ; `HEADER_WORDS` 23 | clusters quantifiés |
| Tables du monde HLOD | `WORLD_ROOTS_VERSION` 40 | `world-roots.table` (en-tête 68 o, paquets 56 o, pages 24 o, cellules HLOD 140 o, acteurs du monde 8 o), `world-roots.dag`, `world-roots.bin` |
| Champs de distance, cartes de mailles, rayons | fichiers propres | hors périmètre ; leurs acteurs HLOD en reçoivent aussi |

### 6.2 Versionnement

« Une famille de fichiers ne change d'octets, pour des sources inchangées, qu'avec un changement de sa
constante de version » ; un workflow compare les cinq plateformes octet par octet et, contre la branche
principale, exige qu'un changement d'octets nomme la version incrémentée. Un lecteur refuse toute
version inconnue **avant** de lire un champ. `DAG_ERROR_MODEL` (v4) et `COMPILER_VERSION` entrent dans
l'identité : un recompilateur change de clé.

### 6.3 Cache adressé par contenu et déterminisme

- Clé = ce que la source déclare, dépouillé de ce qui est volatil (`importMs`, `ms`, `parseMs`,
  `path`), plus l'empreinte des ressources réellement consommées (binaire de géométrie et chaque
  image citée). Deux compilations qui donneraient les mêmes octets ont la même clé, et inversement.
- Un dossier existant est **prouvé en entier** (chaque produit, objet, niveau de texture nommé) avant
  d'être gardé ; un échec dit sa raison.
- Le déterminisme est une exigence de CI : pas de fusion multiply-add (`-ffp-contract=off` pour tout C
  et C++ compilé), arccosinus et sinus de libm (fdlibm) identiques sur toute plateforme, partitions à
  graine fixe, ordre par identité, cibles macOS arm64 fixées sur la première puce Apple.
- Le **compilateur est lui-même dans la clé** : une modification du codec rend le compilateur « périmé »
  et change toute clé (`f5395ad74d`).

---

## 7. Réglages

### 7.1 Réglages de maillage du compilateur (`meshBuild`, extras de maillage, règles `objects`)

Par réglage, le premier qui répond gagne : règle `objects` du job, `meshBuild`, `extras` du maillage,
défaut. Un réglage hors plage refuse le job (`INVALID_OPTIONS`) et change la clé.

| Réglage | Plage | Défaut | Effet |
|---------|-------|--------|-------|
| `storedTangents` | booléen | faux | les pages stockent des tangentes (pondérées 1/16 dans la simplification) |
| `recomputeNormals`, `recomputeTangents` | booléen | vrai, vrai | reconstruire tous les repères |
| `useMikkTSpace` | booléen | vrai | tangentes MikkTSpace |
| `computeWeightedNormals` | booléen | faux | aire × angle |
| `skinnedWeldPosition`, `Normal`, `Texture` | ≥ 0 | 2e-7 ; 2e-5 ; 1/1024 | soudure des maillages à os |
| `keptTriangles` | 0 à 1 | 1 | part de triangles du rognage |
| `trimmedError` | ≥ 0 (% de la taille) | 0 | erreur du rognage |
| `dropNearCollapsed` | booléen | faux | triangles à 200 nm |
| `alwaysResidentKib` | 0 à 4 294 967 295 | 0 | pages racines épinglées |
| `positionPrecision` | −20 à 43 | selon la densité, au moins 4 | cellule de `2^-n` cm |
| `normalPrecision` | 1 à 15 | 8 | bits par axe |
| `tangentPrecision` | 0 à 12 | 7 | bits d'angle |
| `shapePreservation` | `none`, `area`, `voxelize` | `none` | épaisseur du feuillage |
| `edgeLengthBound` | ≥ 0 | 0 | arêtes longues coûteuses |
| `holdTextureCoordinates` | booléen | faux | UV tenues, poids 0 |
| `voxelRays` | 0 à 1024 | 64 | rayons par voxel |
| `voxelLevel`, `voxelBackUp`, `voxelSeparable`, `voxelNdf`, `voxelOpacity` | | 0 ; 0 ; faux ; vrai ; faux | échantillonnage des voxels |
| `allowAssemblies` | booléen | faux | assemblages |
| `distanceField` (+ échelle, densité 0,2 voxel/cm, résolution 256) et `maxMeshCards` 12 | | | hors périmètre |
| `displacementMaps`, `displacementUvChannel` 0, `displacementEdgeSplit` `seams` | | | déplacement cuit |

### 7.2 Réglages de job et de partition

| Réglage | Défaut | Effet |
|---------|--------|-------|
| `scope` | requis (`slice`, `full`) | `slice` garde des instances entières jusqu'au budget |
| `triangleBudget`, `threads`, `ramBudgetMb` | voir 2.10 | |
| `partitionScheme` | `hashSet` | `spatialHash` hérité |
| `partitionGrid` | cellule 128 m, portée 256 m, priorité 0 | `false` : pas de streaming |
| `partitionGrids` | une grille | plusieurs grilles nommées |
| `objectSettings` | tout streame | `spatiallyLoaded`, `drawDistance`, `runtimeGrid`, `farField`, `hlodInclude`, `hlodInstance` |
| `hlod` | aucun | forme simple `{ levels (4), default (hlod0), assign }` ou forme experte |

### 7.3 Réglages d'une couche HLOD

| Réglage | Plage | Défaut | Effet |
|---------|-------|--------|-------|
| `builder` | `instanced`, `approximate`, `merge`, `voxel`, `simplify` | | |
| `parent`, `name`, `spatiallyLoaded` | | aucun ; ; vrai | |
| `cellSize`, `loadingRange` | m, > 0 | 256, 512 (spatialHash) ; selon le niveau (hashSet) | grille propre |
| `accuracy` | m | 1 | voxel de `approximate` |
| `deviation` | m | 0,1 | borne de simplification de la coque |
| `textureSize` | 16 à 8192, puissance de 2 | 1024 | côté d'atlas |
| `textureSizing` | `fixed`, `texelDensity`, `screenSize`, `drawDistance`, `biased`, `manual` | `drawDistance` (forme simple fusionnée) | |
| `lodSelection`, `lodScreenSize` | `calculate`/`lowest` ; 0 à 1 | `calculate` ; 0,25 | LOD par source |
| `clusterDag` | booléen | vrai (`merge`), faux (`approximate`, `simplify`) | un DAG par acteur |
| `disallowClusterDag` | booléen | faux | `instanced` au dernier LOD |
| `collapseEquivalentMaterials`, `mergeMaterials`, `bakeVertexColors` | | vrai ; faux ; faux | |
| `atlasGutter` | ≤ 64 | 2 (`merge`), 4 (`simplify`) | |
| `allowDistanceField` | booléen | vrai (`approximate`) | |
| `translucency`, `emptyTexels` | | `seenThrough`, `nearestChart` | |
| `sizeFilter`, `minExtent`, `minArea`, `minVolume` | | `none` | `instanced` |

Réglages de l'approximation (`approximation`), en bref : `voxelClamp` 64–1290 (1024),
`thicknessMultiplier` 1,5, `tinyPartMultiplier` 0,05, `windingThreshold` 0,01–0,99 (0,5),
`gapDistance` 0,1, `trianglesPerSquareMetre` 0,01 à max (2), `triangleCount` 16–2 147 483 647 (2000),
`hardNormalAngle` 60°, `uvAtlasStretch` 0–1 (0,1), `initialPatches` 250, `mergingThreshold` 1,5,
`maxAngleDeviation` 45°, capture `captureAnisotropy` 8. Réglages de `simplification` : `voxel` ≥ 0,001,
`gapWidth` 0, `hardAngle` 130, `gapSteps` 0–64 (7), `transferRays` `nearest`, `atlasGutter` 4.

### 7.4 Réglages du runtime

| Réglage | Plage | Défaut | Effet |
|---------|-------|--------|-------|
| `pixelError` | ≥ 0 | 1 | seuil en pixels |
| `cutViewDistanceScale` | ≥ 0 | 1 (0,4 smooth ; 0,6 balanced ; 0,8 fine ; 10 cinematic) | distances de dessin : seul réglage de géométrie lié au niveau de qualité |
| `cutFrustumCulling`, `cutOcclusionCulling`, `cutTwoPassOcclusion`, `cutMinLodCulling`, `cutDrawDistanceCulling`, `cutDistanceCullToSphereEdge`, `cutClipPlaneCulling` | booléens | vrai | |
| `cutLodBiasFollowsUpscale` / `Offset` / `Min` | | vrai / 0 / −2 | |
| `cutEdgeScaleBudgetMs`, `cutEdgeScaleMinPercent` | | 0 ; 30 | |
| `cutMaxNodes`, `cutMaxCandidateClusters`, `cutMaxVisibleClusters` | 1 à 2³¹−1 | 2 Mi ; 16 Mi ; 4 Mi | |
| `hardwareRasterEdgePixels`, `softwareRaster`, `depthBucketing` | | 32, vrai, vrai | |
| `streamingMaxPendingPages` / `MaxInstallsPerFrame` | ≥ 1 | 128 / 128 | |
| `streamingQualityMinPoolPercent` / `Max` / `MinScale` | 10–100 ; 10–100 ; 0,1–1 | 70 / 85 / 0,3 | |
| `streamingNumRetries`, `streamingMinRequests`, `streamingMaxRequests`, `streamingBandwidthLimit` | | 3 ; 65 536 ; 1 048 576 ; −1 | |
| `worldStreamingMaxLoadingCells` | | 4 | |
| `worldStreamingRadius`, `worldStreamingPriority`, `worldStreamingAngleWeight` | | 100 m ; 128 ; 0,4 | |
| `hlodEnabled`, `hlodForcedLevel`, `hlodWarmup` / `Frames` | | vrai ; −1 ; vrai / 5 | |
| `hlodWarmupTextureScale`, `hlodWarmupTextureClamp` | | 2 ; 2048 | |
| `geometryPoolBytes`, `texturePoolBytes`, `world.budget.gpu` | | 512 Mio, 512 Mio, 2 007 Mio | |

**Liens avec le niveau de qualité** : seul `cutViewDistanceScale` suit les niveaux : `smooth` 0,4, `balanced` 0,6, `fine` 0,8, `max` 1 (le défaut, rien d'écrit) et `cinematic` 10 (`qualityLevels.ts`). Ces échelles sont de classe 1, reprises d'Unreal (12.0) ; les noms de niveaux sont de classe 2 (étude des niveaux de rendu, 10.0). Le seuil `pixelError` a ses préréglages propres (`source`, `high`, `balanced`). Le
benchmark matériel (`auto`) choisit un niveau mais n'a pas été lu en détail `[à vérifier]`.

---

## 8. Journal des difficultés

Sources : messages de commit (les plus riches datent du 12 au 15 novembre), commentaires de module,
tests nommés, documents d'audit. Le dépôt ne remonte qu'au 2026-09-12 ; la partie initiale (CPU, avant
le DAG) n'a laissé que quelques sujets de commit.

| # | Symptôme | Cause | Correction retenue | Essais abandonnés ou limites | Preuve |
|---|----------|-------|--------------------|------------------------------|--------|
| D-1 | Fissure ou éclat entre deux tuiles voisines à distance ; trou le long d'une coupe | Le bord ouvert d'un maillage découpé était libre à tous les niveaux : deux tuiles amincissaient chacune à leur façon la rangée commune ; le repli d'une couche fusionnée ne verrouillait rien ; le dernier groupe divisait ses triangles par deux sans égard au bord ; au-delà de 4 098 positions de bord, aucun niveau n'était un groupe unique, les groupes calaient et étaient gardés sans sortie | `cut_border` : arêtes ouvertes sur les faces de la boîte verrouillées à tout niveau ; un groupe qui ne peut tenir son bord cale et passe ses enfants ; le DAG se termine quand le bord remplit autant de clusters qu'il en contient ; boîtes par pièce et par cellule ; repli verrouillé de même | Carte, feuille et vitre restent libres ; un ruban garde ses longs côtés libres | `f088fb191d`, `54f7a7638a`, `469a1167e3`, `308a4e4cc6`, `36857fcafa`, `4efaf31e25`, `aaa00b3415`, `52e3970de9`, `bcd19bdc66`, `bdb8148a10` ; test `cut_border.rs` |
| D-2 | Groupes qui ne se réduisent pas (`stall`) ; triangle grossier qui dessine l'autre côté d'une couture | Soudure de repli indexée sur `TEXCOORD_0` seul : deux copies d'une position ne différant que par `TEXCOORD_1` devenaient un point | Soudure indexée sur **tous** les jeux de texture que portent les pages ; diagnostic d'un groupe calé en le relançant avec une contrainte levée ; recensement par niveau (`seam`, `locked`, `islands`) ; corpus de 41 cas générés | Quatre dispositions calent de nature (tout sommet est un coin de couture) ; l'erreur est comptée, pas masquée | `f74857ed71`, `c6f2a46d8e`, `1e875f5d77`, `eab73be9bf` |
| D-3 | LOD qui se voit trop tôt ou trop tard, trous sur pièces retirées | Modèle d'erreur v1 : déviation de normale non bornée, pièces retirées sans coût, face entre deux îles de texture facturée trop bas | v2 : déviation de normale bornée par les triangles source du groupe ; pièce retirée facturée à l'étendue de ses coins ; face entre deux îles facturée à sa plus longue arête ; v3 : l'erreur publiée jamais sous la distance de Hausdorff mesurée (mesurée seulement au-delà de la borne quadrique) ; v4 (20 oct.) : simplificateur réécrit pas à pas sur celui d'un moteur de bureau (la référence : donc **repris**, 12.0) | Chaque changement refuse l'ancien cache ; deux calculs d'écran d'erreur ont coexisté, un seul garde (`74411ece11`) | `9eeb44d39e`, `776bb68345`, `4b8b0802ba`, `7eb88ea5a9`, `b5ff7d5ede`, `fcb6979bef` |
| D-4 | Murs fins, bardeaux, vitres, feuillage qui disparaissent ou s'amincissent avec la distance | Des milliers de parties fermées, chacune sous l'erreur d'un niveau grossier, ne partageant aucune arête : la bisection ne peut que les retirer | Coût d'une petite pièce borné à son aire ; réglages `shapePreservation: area` (bord repoussé de l'aire perdue), `edgeLengthBound`, `holdTextureCoordinates` ; maillages de test `thin_shapes.rs` (chalet de rondins, planches, bardeaux), `window_panes.rs`, famille `foliage.rs` (2 400 parties) | Les réglages sont **opt-in**, non par défaut ; `[à vérifier]` aucune mesure de couverture publiée | `03e989d724`, `d1cbef3186`, `window_panes.rs`, `foliage.rs` |
| D-5 | Forme écrasée coupée trop grossière (sphère de 32 côtés à l'échelle 0,25 sur un axe : environ 16 côtés, polygone en contour, 2 px d'écart pour 0,5 permis) | L'erreur d'un placement était mise à l'échelle par son plus **petit** axe | Plus **grand** axe, partout (coupe de la caméra, ombres, cartes, arbre de placement) ; coût mesuré nul dans le bruit (22,49 à 22,43 ms) | — | `95441fc648`, `909c4facb3` |
| D-6 | Niveaux HLOD fusionnés dessinant les mêmes triangles à toute distance | Chaque niveau fusionnait les objets de sa cellule et dessinait le maillage entier : 3 835 736 triangles aux niveaux 1 à 4 d'une ville ; acteur de champ lointain à 2,3 millions à toute distance | `clusterDag` vrai par défaut pour `merge` : chaque niveau, vu deux fois plus loin, dessine une coupe plus grossière | `approximate` et `simplify` gardent l'acteur entier (`clusterDag` faux) | `eff9f825d8`, `d91672c050` |
| D-7 | Compilation qui ne finit jamais sur une géométrie à un seul point ou sur un pôle de sphère | Triangles sans aire : les 96 774 arêtes d'une grille de 127 × 127 à zéro se liaient chacune à toutes les autres (liens au carré) ; treize copies d'un pôle à un cent-millionième de mètre verrouillées sur la face de la boîte | Un triangle sans aire ne lie aucune de ses arêtes (`Links::of_ends`), rattaché par la localité ; le bord de coupe ignore les arêtes aux bouts à un arrondi près | — | `e98eb2f194`, `b064859427` |
| D-8 | Explosion mémoire à la compilation | Concurrence de primitives larges ; table d'arêtes du bord de coupe de 36 octets par entrée, tiers des octets de la coupe, environ 190 Mo par million de triangles ; atlas > 2 Gio | Primitives par vagues dans le budget de RAM, publication du pic RSS ; admission en deux pools puis unique ; table dimensionnée sur la moitié des coins ; welds et bord de coupe faits seulement quand le build grimpe ; atlas abaissé et dit | Le budget d'admission n'est **pas** une limite RSS : il refuse ce qui ne tient manifestement pas | `05bcb304b5`, `e6f1c3cb58`, `6ffab3561c`, `88712b2c3c`, `50b37ca5fa` |
| D-9 | Compilation lente | Hachages dans la bisection ; tri complet pour la médiane d'un niveau ; pesée de paires relisant les coins ; BC7 recherché à fond | Tables de booléens, sélection partielle, coins lus une fois ; BC7 recherche de base ; incrémental HLOD par clés de cellules | Chiffre cité : un modèle de test compile en 37 s au lieu de 90 s (CPU 774 vers 246 s) en encodant BC7 une fois (textures, pas géométrie) | `64defb0f67`, `57c7a9a111`, `56753cf322`, `cc5c93a137` |
| D-10 | Ouverture très lente et images à intervalle de 789 ms | Une passe, une soumission et plusieurs écritures par page installée ; chaque racine d'un groupe notifiait toutes ses sœurs (62 719 526 envois pour 24 211 pages) | Lot d'installation ouvert le temps d'une tâche (28 698 passes devenues 83, pire écart 789 à 186 ms) ; un groupe compte ses racines résidentes et les annonce quand le compte atteint ou quitte le tout (5 374 à 7 ms ; première image 18,7 à 11,4 s) | — | `01b12e40fe`, `e34bbb8904` |
| D-11 | Trous à l'écran pendant le chargement | Un cluster disparaissait avant l'arrivée de son remplaçant | Règle de coupe à résidence fermée par groupe ; couverture racine épinglée ; compteur « non couvert » sans effet supprimé, remplacé par une preuve de non-trou ; pages demandées lues en ordre croissant pour qu'une coupe fixe publie la même liste | — | `5632955791`, `20814c9a2d`, `28f335a317` |
| D-12 | Image fixe jamais « tenue » (10 000 galets) | Les verdicts de culling varient d'une phase de jitter à l'autre | La signature de l'image garde ce qui décide des pixels (enregistrements, pages résidentes, dessins) et exclut les verdicts de culling | — | `1abeddada6` |
| D-13 | Listes de la coupe pleines : travail abandonné, trous | Capacités fixes | Les listes grandissent jusqu'à tenir ; la vue coarsifie avec hystérésis, revient à 1 dès qu'elle demande moins ; débordement signalé avec son haut-fond | Aucune borne n'est silencieuse | `db75e4e8f6`, `913b13c527`, `51f30c3279` |
| D-14 | Instances : retouche d'un maillage partagé lâchant les pages d'un autre ; règles qui divergent après partage | Pages nommées par adresse, partage par nom | Pages nommées par contenu ; partage de maillages par octets, sans rien changer à ce qu'une règle résout (deux maillages qu'une règle distingue restent deux) | `[à vérifier]` correctif encore « pas vu dans l'éditeur » (`ecarts-moteur.md`) | `ea38c01644`, éditeur |
| D-15 | Atlas HLOD : gouttière qui prend le dernier texel d'une cellule ; relief de normales penché du mauvais côté | Cellule plus étroite que deux gouttières ; carte de normales lue dans le repère du triangle sans `KHR_texture_transform` | Gouttière réduite pour laisser un texel par entrée ; carte lue dans le repère où le moteur la plie | — | `749aa35364`, `bf61975b5c` |
| D-16 | Maillage cassé par des peaux : boîtes de joints trop petites | Les boules de joints bornaient les sommets source, non ceux que les pages décodent | `drawn_balls` sur les sommets décodés, aux poses données par leurs os ; sommets sans poids bornés à part | — | `eef6a0254f`, `957dbbcddd`, `67d1d56402` |
| D-17 | Cône de normales par cluster : ajouté le 12 septembre, retiré du manifeste (version 18) autour du 20 octobre | `[à vérifier]` raison non lue : le retrait coïncide avec la réécriture « pas à pas » du simplificateur | Le dos des triangles est rejeté au raster par ligne de matériau à une face ; aucune coupe de cluster par cône | Tentative abandonnée | `33d5dec005`, `fcb6979bef` |
| D-18 | Première approche : LOD CPU par « gardes de couverture conservateurs » | — | Abandonnée le 14 septembre pour un runtime « DAG seulement » ; la coupe CPU n'est plus qu'un oracle de test ; l'oracle Hi-Z CPU a quitté le moteur | Tentative abandonnée | `0072b39dc2`, `51fd6dccc7`, `4b6c512305` |
| D-19 | Sauts de niveau HLOD : acteur parent par-dessus son enfant, ou paire coplanaire | Bascule d'un côté puis de l'autre | Bascule atomique en une image pour les deux ; échauffement de géométrie et de textures avant l'affichage ; première image bloquée tant que toute cellule voulue n'a pas ses racines | — | `worldFollow.ts` |
| D-20 | Précision de position insuffisante sur grandes primitives | Une seule grille par primitive | Un exposant par primitive borné par son étendue ; primitives de plus de 2 m sur `2^-15` m (plus tard : formule par densité), page trop large refusée | — | `f915cd6cfe`, `06045f9cc3` |
| D-21 | Blocs « ombres » sur des niveaux plus grossiers que la forme résidente | La descente d'ombre ne tenait pas la forme la plus fine | Les dessins GPU d'ombre gardent la forme résidente la plus fine de chaque surface | — | `0ad3dcf8ac` |

Autres points relevés : le raster logiciel exige 64 bits d'atomiques, absents du navigateur (deux
phases) ; un monde dont l'objet est modifié après construction ne peut pas cacher son acteur HLOD sans
recompilation (`ecarts-moteur.md`, ouvert).

---

## 9. Mesures

Machine du banc d'audit (`docs/AUDIT-PERF.md`, ticket 1339) : Apple M2 Max, macOS 27.0, Node 26.9.0 (Dawn,
chemin raster de Chrome), qualité `fine`, échelle de rendu 0,5 fixe, affichage 4112 × 2294 au ratio 2,
horloge 120 Hz, trois lectures en processus neufs, échauffement de 240 images. Tout est **limité par le
GPU**. Médianes sur les lectures.

| Scène | Triangles dessinés (immobile / mouvement) | GPU p50 en mouvement (ms) | CPU moteur (ms) | Prête (s) | Mémoire GPU Mio (cibles) |
|-------|--------------------------------------------|---------------------------|-----------------|-----------|---------------------------|
| `a-first-world` (un cube) | 24 | 21,07 | 6,0 | 12,1 | 2 420 (1 141) |
| `ten-thousand-objects` | 2 182 286 / 2 187 216 | 20,32 | 13,2 | 17,1 | 3 457 (1 141) |
| `long-district` (HLOD) | 482 544 / 482 983 | 40,75 | 15,2 | 54,4 | 3 525 (1 476) |
| `a-walk-down-the-bistro-street` | 533 218 / 449 122 | 45,61 | 18,6 | 77,1 | 4 139 (1 441) |
| `a-walk-across-emerald-square` (10 M triangles source) | 1 587 938 / 1 341 264 | 55,27 | 24,2 | 58,5 | 3 456 (1 169) |

Passes qui pèsent en mouvement (ms) : « DAG selection » 0,31 / 1,38 / 1,50 / 1,61 / 2,16 sur les cinq
scènes dans l'ordre du tableau précédent ; raster occluder depth 0,14 / 1,55 / 0,47 / 2,66 / 6,44 ;
raster identifiers 0,12 / 1,57 / 0,48 / 1,41 / 3,54 ; visibility primary 0,03 / 0,03 / 0,38 / 3,29 /
4,26 ; TSR 5,5 à 6,2 partout.

Scène immobile : 0,00 ms GPU et 0 dessin pour le cube (`held`) ; les scènes diffusées en continu ne
tiennent jamais (textures en cours d'arrivée).

Chiffres de commits (contexte : M2 Max, Chrome, profil neuf) :

| Chiffre | Contexte | Source |
|---------|----------|--------|
| 28 698 passes d'installation devenues 83 ; installation finie en 5,6 s au lieu de 10,6 (Emerald) ; images en 30 s de 403 à 568 | lot d'installation | `01b12e40fe` |
| 5 374 ms de disponibilité à 7 ms ; première image Bistro 18,7 à 11,4 s, long-district 8,2 à 6,3 s, Emerald 4,5 à 4,2 s | annonce des racines d'un groupe de 7 900 | `e34bbb8904` |
| 3 835 736 triangles aux niveaux 1 à 4 d'une ville avant `clusterDag` | HLOD fusionné | `eff9f825d8` |
| tuile de 2 048 triangles et 128 arêtes de bord : racines à 252 triangles en deux clusters | bord de coupe | `54f7a7638a` |
| 190 Mo par million de triangles pour la table d'arêtes de coupe | avant correction | `88712b2c3c` |
| un modèle de test compile en 37 s au lieu de 90 s | encodage BC7 seulement | `cc5c93a137` |

**Non publiés** : temps de compilation de la géométrie seule par million de triangles, ratio de
triangles source sur dessinés par scène, mémoire de pointe de compilation par scène. Aucun chiffre
Metal ni natif : Trillion3D ne mesure que dans Dawn et Chrome.

---

## 10. Web ou natif

> **Filiation (DEC-071, T3D-10).** La colonne « se transpose tel quel » dit ce qui est vrai de
> Trillion3D, pas ce que Trillion3D Desktop reprend. Chaque ligne dit la classe de son contenu (celles de
> l'en-tête, détaillées en 12.0) : le simplificateur, la forme de la hiérarchie, l'arbre de culling à
> 4 enfants, l'occlusion en deux passes, le raster mixte à 32 pixels, la pression du pool, les noms et
> défauts des réglages de maillage et du HLOD sont de **classe 1** (le source dit qu'ils suivent la
> référence) : cette architecture et ces valeurs ne se reprennent pas ; les clusters de 128 triangles, les
> groupes de 8 à 32, les pages de 128 Kio, le LRU du pool et le seuil de 1 pixel sont de **classe 2**
> (origine à établir : indices permis, à mesurer en natif) ; le bord de coupe, la soudure sur tous les
> jeux de texture, le `clusterDag` du HLOD fusionné, la bascule HLOD atomique, la résidence fermée par
> groupe sont de **classe 3** (du mainteneur : des notions). Ce que la section garde, ce sont les limites
> du web (règles de l'export) et les leçons.

| Technique | Tient aux limites du web | Se transpose tel quel | Ce qu'un moteur natif peut faire de mieux |
|-----------|--------------------------|-----------------------|-------------------------------------------|
| DAG de clusters, groupes de 8 à 32, bords verrouillés, erreur monotone | non | vrai de Trillion3D (Rust pur). Forme de la hiérarchie : classe 1, ne se reprend pas. Bornes 8 et 32 : classe 2, indices. Erreur monotone vérifiée et bords verrouillés : propriétés à garantir | à reconcevoir |
| Simplificateur quadrique à attributs | non | classe 1 : réécrit pas à pas sur celui du moteur de bureau (commits `fcb6979bef`, `9adf26636b`) ; ne se reprend pas | échelle d'un cœur à tous (déjà rayon) ; SIMD ; algorithme à concevoir |
| Bord de coupe, stalls, diagnostic | non | classe 3, notions du mainteneur (D-1) | |
| Clusters de 128 triangles, 256 sommets | indirectement : limites d'attribution de stockage de WebGPU | classe 2, indice permis, à mesurer pour Metal (Q-3) | tailles plus grandes ou meshlets d'une taille de wave Metal `[à vérifier]` |
| Raster logiciel des petits triangles, deux phases | oui : pas d'atomique 64 bits dans le navigateur (profondeur puis identifiants) | seuil de 32 px : classe 1, valeur de la référence selon le commentaire du réglage ; ne se reprend pas | atomiques 64 bits sur la génération M2 : une passe ; **mesh shaders** disponibles (le web n'en a pas) |
| Coupe du DAG sur GPU, file de descente, listes à capacité | oui : lecture GPU tardive, pas d'indirect imbriqué | règle de coupe sur l'erreur projetée et seuil de 1 pixel : classe 2, indices ; plus grand axe : classe 3 | dispatch indirect à partir du GPU, pas de relecture : la demande de pages peut se faire par mémoire partagée unifiée sans retour tardif |
| Occlusion Hi-Z en deux passes | non | classe 1 : défaut « de la référence » selon le commentaire des réglages de coupe ; ne se reprend pas | à concevoir et à mesurer |
| Pool de pages 512 Mio, cases de 128 Kio, LRU décidé sur GPU | oui : budget fixe, pas de mémoire virtuelle éparse | pool, taille de case et LRU : classe 2, indices ; pression du pool (× 0,97, × 1,01, 70 / 85 %) : classe 1 (commit `5e3284d815`) | mémoire unifiée, ressources éparses de Metal `[à vérifier]` |
| Décompression raw-deflate dans le navigateur, installation par compute | oui : pas d'accès direct au disque | format de page (bandes, références, plans de deltas) : classe 3, mesuré par le mainteneur (§ 5.2) | E/S natives asynchrones et décompression matérielle ; format disque pensé pour la lecture directe |
| Pages lues par HTTP Range avec condensat | oui | contrôle de condensat : classe 3 | lecture de fichier mappé |
| HLOD par cellules, acteurs cuits, bascule atomique | non | noms, constructeurs et défauts du HLOD : classe 1 ; bascule atomique avec échauffement, `clusterDag` des HLOD fusionnés, cuisson d'atlas sur GPU : classe 3 | cuisson d'atlas sur le GPU du poste (déjà fait avec un périphérique sans tête) |
| Compilateur dans le navigateur (Wasm, 3 584 Mio) | oui | sans objet | aucun plafond de 4 Gio |
| Déterminisme octet pour octet sur cinq plateformes | non | classe 3 | |
| Pas de fondu entre niveaux, TAA qui lisse | non | classe 3 (constat) | fondu ou dither possible `[à vérifier]` |
| Fils : une seule file de messages, workers | oui | | tâches parallèles natives, aucun aller-retour de messages |

Mesures de natif : aucune `[à vérifier]`.

---

## 11. Code Rust : ce qui peut servir, ce qui se reconçoit

| Crate | Rôle | Taille | API publique | Dépendances | Licence |
|-------|------|--------|--------------|-------------|---------|
| `trillion3d-geometry` (`packages/geometry-rust`) | DAG de clusters, simplificateur, coupe à l'exécution, bords verrouillés, rognage, assemblages | ~11 500 lignes | tableaux et tranches, sans générique : `dag::build_dag(positions, attributs portés, indices, réglages, point de contrôle) -> DagBuild` (clusters, groupes, tallies, stalls, sommets posés) ; `DagSettings` ; `Trim`, `cut_finest`, `find_cut`, `relative_size`, `cut_border`, `append_dag` ; `simplify::{Region, SolveRules, Attribute, Role}` ; `runtime::*` pour la coupe des maillages fabriqués ; module `wasm` | `trillion3d-math`, `trillion3d-page-codec`, `smallvec` =1.16.1 ; natif : `serde_json`, `rayon` 1.10 | PolyForm Noncommercial 1.0.0 (le même mainteneur peut la relicencier) ; dépendances MIT ou Apache-2.0 |
| `trillion3d-page-codec` (`packages/page-codec-wasm`) | partitionneur de graphe, clusterer de triangles, bandes, références, quantification, codec disque et résident, boules, arbre de culling, coupe à l'exécution (`cut`), rangs de streaming (`ranks`) | ~11 500 lignes | `partition::Partitioner`, `clusters::cluster`, `encode::encode_deformed`, `disk`, `resident`, `culling::build_culling_bvh`, `balls::{points_ball, balls_ball}`, `bits::grid::PageGrid`, `decode`, `ranks`, `proxy` | `trillion3d-math`, `libm` 0.2.16 | idem ; `libm` MIT |
| `trillion3d-math` (`packages/math/rust`) | vecteurs, boîtes, boules, tas indexé, union-find, aléa déterministe | ~5 400 lignes | primitives pures (sans état, sans horloge) | aucune hors `libm` | idem |
| `trillion3d-compiler` (`packages/asset-compiler-rust`) | CLI, importeurs, cache adressé par contenu, pages, HLOD, textures, physique | ~186 650 lignes dont ~59 300 pour le HLOD | exécutable à trois flux (événements JSON sur stderr, pointeur sur stdout, annulation sur stdin) ; lib `trillion3d_compiler` | `serde_json`, `sha2`, `rayon`, `meshopt` 0.6 (décodage), `ufbx` 0.11.3, `image`, `zip`, `flate2`, `tar`, `yaml-rust2`, `texture2ddecoder`, `block_compression` =0.10.0 (BC7, BC6H), `exr`, `half`, `basisu`, `ruzstd`, `openusd`, `draco-core` 2.1.0, `mimalloc` | idem ; notices MIT, Apache-2.0, BSD-3 ; **aucune dépendance GPL ou LGPL repérée** `[à vérifier : arbre complet de Cargo non parcouru]` |

Ce qui pourrait servir (DEC-071 : rien de ce que Trillion3D tient d'Unreal n'entre dans Trillion3D
Desktop, ni par ses noms, ni par ses valeurs, ni par son architecture, ni par son code ; « on ne copie
pas : on s'inspire et on fait mieux ». Une origine à établir (classe 2) n'est pas une origine Unreal : elle
donne un indice permis, jamais une obligation) :

- **Forme de l'API.** Les trois crates de calcul (`trillion3d-geometry`, `trillion3d-page-codec`,
  `trillion3d-math`) travaillent sur des tableaux et des tranches, sans générique dans leur API publique
  entre crates, **sans `Rc` ni `Arc`**, **sans entrée-sortie** (la crate de géométrie ne convertit qu'une
  erreur d'E/S ; la crate de maths ne lit des fichiers que dans ses aides de test de valeurs de référence),
  **sans horloge**. Le parallélisme est isolé : le partitionneur du codec reçoit un **trait de
  parallélisme** (`Fork`, avec une version en série), et la crate de géométrie range ses boucles
  parallèles dans un module (`par.rs`) qui devient série dans le noyau Wasm du navigateur. Ces faits valent
  aussi pour la bibliothèque de maths (11.1) ; aucun source ne les rattache à Unreal (classe 2 : une forme
  qui peut servir de point de départ) et ils sont conformes à la règle de
  Trillion3D Desktop « pas de générique dans une API publique entre crates ». C'est une **leçon de forme**,
  pas une raison d'importer le contenu.
- `trillion3d-geometry` **ne s'importe pas telle quelle.** Son simplificateur est réécrit pas à pas sur
  celui du moteur de référence (D-3, 12.0) et la forme de son graphe de clusters en est tirée (DEC-071) :
  classe 1, l'un et l'autre se **reconçoivent**, de même que l'algorithme de partition en clusters, l'arbre
  de culling et le HLOD qui les entourent. Les tailles de cluster, de groupe et de page, de classe 2, sont
  des indices à mesurer. `trillion3d-page-codec` porte la même réserve pour son partitionneur et son arbre
  de culling ; son format disque (bandes, références, plans d'octets) est de classe 3 et est à peser
  séparément (Q-9). Ni l'une ni l'autre ne se reprend « directement ».
- Ce qui reste utile de ces crates, ce sont des **notions** : le journal des difficultés (section 8), les
  tests, et ce que le mainteneur a mesuré et corrigé lui-même (liste en 12.0).
- Les tests : corpus de 41 cas générés, tests de bord de coupe, tests de stalls, panneaux de vitre, famille
  de feuillage, tests de monotonie. Ils portent la connaissance des cas dégénérés ; comme cas, ils
  servent (EX-36), à condition de ne rien en reprendre qui suppose la forme du graphe de la référence.
- `trillion3d-math` : candidate, voir 11.1 (DEC-072).

Ce qui ne se reprend pas tel quel : le HLOD (couplé aux tables du monde de Trillion3D et à un GPU sans tête
pour la cuisson d'atlas ; et dont les noms et défauts sont de classe 1), les importeurs, le code
TypeScript/WGSL de la coupe (à réécrire en MSL).

Contraintes de nommage de Trillion3D Desktop : le dépôt interdit tout nom d'Unreal, et le moteur a ses
noms (DEC-060) : les noms de Trillion3D que cette étude cite servent à la correspondance à l'export, ils
n'entrent pas dans le code natif, et ceux que Trillion3D tient d'Unreal n'entrent jamais (T3D-10). Le code
de Trillion3D est commenté en anglais, comme Trillion3D Desktop l'exige.


### 11.1 La bibliothèque de maths (DEC-072)

Relevé dans `packages/math/rust` (lu le 2026-11-16) :

- Crate `trillion3d-math`, environ 5 400 lignes, tests compris. Aucun `unsafe`.
- Calcul scalaire, surtout en `f64`, avec des formes en `f32` (vecteurs de largeur quelconque,
  produit de matrices). La seule voie SIMD est celle du WebAssembly (`simd128`) pour le produit de
  matrices 4×4, deux lignes par registre ; aucune voie NEON, aucune voie AVX.
- Écrite pour donner **les mêmes bits** que ses jumeaux TypeScript et WGSL, sur tout hôte : les
  fonctions transcendantes viennent de fdlibm, par la crate `libm` (MIT), jamais de la bibliothèque C de
  la plateforme ; des fonctions reproduisent `Math.min`, `Math.max` et `Math.hypot` de JavaScript au bit.
- Contenu : vecteurs de 2, 3 et n composantes, scalaires, matrices (produit, transformations,
  décomposition, rotations et ordres d'Euler), quaternions et interpolation sphérique, boîtes alignées
  et boîtes déplacées, rayons contre boîte, triangles, sphères englobantes, suites pseudo-aléatoires et
  hachages, courbe de transfert sRGB, tas binaire indexé, union-find.
- API : des fonctions pures sur des tranches et des valeurs, sans `Rc` ni `Arc`, sans entrée-sortie ni
  horloge (les lectures de fichiers sont dans ses aides de test de valeurs de référence), comme les deux
  crates de 11 ; aucune dépendance hors `libm`.
- Aucun banc de vitesse dans la crate.
- Licence déclarée dans son manifeste : PolyForm Noncommercial 1.0.0. C'est le code du mainteneur
  (DEC-038), qui peut la relicencier.

Ce que cela implique, sans concevoir : elle est faite pour **l'identité des résultats** entre le moteur
web et la préparation des assets, pas pour le débit des boucles chaudes en natif ; rien n'établit
qu'elle batte `glam` sur la machine de référence. DEC-072 la déclare candidate : le design `core.md` la
mesure face à `glam` et la retient là où elle gagne, ou là où il faut les mêmes résultats au bit près
que le moteur web (préparation des assets, export web).

---

## 12. Propositions et questions pour Trillion3D Desktop

Designs concernés : `renderer.md` (P3), `assets.md` (P4), `monde.md` (P6), `geometrie-virtualisee.md` (P10).
Pas d'architecture ici : des propositions et des questions. Trillion3D est une cible d'export
(DEC-060) : ses noms et ses constantes n'engagent pas Trillion3D Desktop, dont les noms l'emportent ; la
correspondance se fait à l'export. Les valeurs de Trillion3D sont des indices, à mesurer en natif (T3D-9).

### 12.0 Ce qui vient d'Unreal : ne se reprend pas (T3D-10)

Trillion3D dit lui-même, dans ses commentaires et ses messages de commit, qu'il suit « la référence » (le
moteur de bureau Unreal, dont Nanite est la fonctionnalité de géométrie virtualisée) sur certains points ;
l'étude le signale ici élément par élément, avec la classe de chacun (celles de l'en-tête : **1** établi
repris d'Unreal ; **2** origine à établir, indice permis ; **3** du mainteneur). Rien de la classe 1 ne se
reprend, ni le nom, ni la valeur par défaut, ni l'architecture : le design en tire ce qui est du
**principe**, et le justifie par une mesure native. Trillion3D est d'ailleurs en train de renommer ce
vocabulaire (DEC-037).

| Élément | Ce que dit le source de Trillion3D | Classe |
|---------|------------------------------------|--------|
| Simplificateur (effondrement quadrique à attributs, file d'erreur, quadriques d'arête, placement du point fusionné, poids d'attributs) | le journal (D-3, 20 octobre) dit « réécrit pas à pas sur celui d'un moteur de bureau » ; commits `fcb6979bef` et `9adf26636b` : « l'ordre et les coûts d'effondrement de la référence » | **1** : repris. Le modèle d'erreur v1, v2 et v3 qui le précède est, lui, **3** |
| Partition en clusters par le graphe des triangles (bisection) ; HLOD cuit | commit `fcb6979bef` : « le simplificateur, la partition en clusters et la cuisson du HLOD suivent la référence pas à pas » | **1** : l'algorithme. Les poids de liens (260, 1, 5 voisins) en font partie `[à vérifier : le message ne les nomme pas]` |
| Forme de la hiérarchie : graphe de groupes simplifiés à bords verrouillés, racines sans arête externe | commentaires de la construction des assemblages : « comme la référence les construit » ; DEC-071 le range ainsi | **1** : la forme ne se reprend pas ; les propriétés (couverture exacte, monotonie vérifiée à la cuisson) restent à garantir |
| Arbre de culling à 4 enfants, nœuds sur les parties de groupes | commentaire : « l'arbre sur les parties de groupes, tel que la référence le construit » | **1** : repris, arité de 4 comprise |
| Clusters de 128 triangles au plus (124 à 128) ; 256 sommets | le commentaire de la constante dit seulement qu'elle « correspond au budget de page du chemin exact » ; aucun commentaire ne la rattache à Unreal | **2** : indice permis, à mesurer pour Metal (Q-3) |
| Groupes de 8 à 32 clusters | aucun commentaire | **2** : indice permis, à mesurer |
| Pages de streaming de 128 Kio de 256 clusters au plus ; pages racines de 32 Kio de 64 clusters au plus ; couverture racine épinglée ; dépendances fermées | aucun commentaire ne les rattache à Unreal ; la page d'une case de pool est justifiée par le compilateur lui-même (« une case du pool ») | **2** : indices permis, à mesurer en natif (Q-10) |
| Seuil d'erreur de 1 pixel par défaut ; coupe sur l'erreur projetée d'une sphère de LOD | le seuil est justifié par le mainteneur dans son commentaire (« un niveau grossier s'écarte d'un pixel au plus ») ; les réglages de coupe voisins ont, eux, le défaut de la référence | **2** : indice permis. La correction par le plus grand axe (D-5) est **3** |
| Occlusion Hi-Z en deux passes ; réglages de coupe par champ (frustum, distance, feuille trop grossière) | le commentaire des réglages de coupe : chacun a « le défaut de la référence : deux passes, tous les rejets actifs » | **1** : repris |
| Raster mixte matériel / logiciel, seuil d'un bord de 32 pixels | le commentaire du réglage : « 32 pixels : celui de la référence » ; la documentation du raster dresse la liste de ses différences avec la référence | **1** : repris, seuil de 32 compris |
| Visibility buffer, classement des clusters, shading par classe de matériau | aucun commentaire | **2** : indice permis (technique publiée) |
| Pool de pages à ordre d'éviction par dernier usage (LRU), demandes de pages par feuille, priorités, installations limitées par image | aucun commentaire | **2** : indices permis, à mesurer |
| **Pression du pool** : lecture des demandes en pourcentage des emplacements que le budget paie ; × 0,97 après 2 mises à jour au-dessus de 85 % ; × 1,01 après 30 sous 70 % ; plancher 0,3 | message du commit `5e3284d815` (6 novembre) : « la qualité sous pression du pool est celle de la référence » ; les valeurs y sont écrites. **L'étude des niveaux de rendu (10.0) fait foi** | **1** : mécanisme et valeurs ; ce n'est pas un indice |
| Noms de réglages de maillage (précision de position, de normale, de tangente, part de triangles gardés, erreur de rognage, préservation de forme, borne de longueur d'arête, rayons de voxel, assemblages, cartes de déplacement, nombre de cartes de maillage) et leurs défauts | commentaires des constantes partagées : les réglages de construction d'un maillage « et leurs défauts, ceux de la référence » ; pour la préservation de la forme, « leurs défauts, ceux de la référence » | **1** : noms et défauts |
| Noms et valeurs du HLOD : couches, constructeurs `instanced`, `merge`, `approximate`, `voxel`, `simplify`, partition `hashSet` / `spatialHash`, grille par défaut 128 m chargée à 256 m, chargement spatial, distance de dessin, grilles d'exécution | commit `fcb6979bef` (cuisson du HLOD) ; documentation : « les réglages par défaut de la référence » pour les couches fusionnées, « les grilles par défaut de la référence » pour la partition | **1** : repris. Le doublement de la cellule par niveau de la forme simple (`2 << i`) : **2** |
| Échelles de distance de dessin 0,4 ; 0,6 ; 0,8 ; 1 ; 10 | un commentaire parle des « groupes de réglage de la référence » et de « la dernière ligne de la référence, 10 » | **1** : repris. **Les noms de niveaux `smooth`, `balanced`, `fine`, `max`, `cinematic` : classe 2** (étude des niveaux de rendu, 10.0, qui fait foi) |

La pression du pool n'est donc pas rangée parmi ce que le mainteneur a réglé seul : le message du commit
`5e3284d815` la dit de la référence, avec la lecture des emplacements et l'hystérésis. Rien de cette ligne
ne se reprend, et elle n'est pas un indice.

**Ce que le mainteneur a mesuré, corrigé ou réglé lui-même** (classe 3, qui garde donc sa valeur
d'enseignement, à confirmer en natif) : le bord de coupe verrouillé (D-1), la soudure sur tous les
jeux de texture (D-2), les modèles d'erreur v2 et v3 et la distance de Hausdorff (D-3 : le v4 est le
simplificateur réécrit sur celui de la référence, classe 1), les opt-in
de préservation de forme (D-4), le plus grand axe pour l'échelle d'erreur (D-5), le `clusterDag` des
HLOD fusionnés (D-6), les triangles sans aire (D-7), les budgets de RAM (D-8), le lot d'installation
(D-10), la résidence fermée par groupe (D-11), les listes croissantes à hystérésis (D-13), la bascule
HLOD atomique avec échauffement (D-19), le cache adressé par contenu, le déterminisme sur cinq
plateformes, le codec de pages
(bandes, références, plans d'octets) et ses douze versions, et la cuisson d'atlas HLOD sur GPU. Les
valeurs numériques de ces mécanismes sont mesurées dans Dawn et Chrome seulement (section 9).

### 12.1 Propositions

> **Avertissement (DEC-071, T3D-10).** Les EX-1 à 8, 12, 14, 21 et leurs voisines décrivent
> l'architecture de Trillion3D : clusters de 128 triangles, groupes de 8 à 32, arbre de culling à
> 4 enfants, pages de 128 Kio, hiérarchie à bords verrouillés. Chaque élément porte sa classe en 12.0 :
> la forme de la hiérarchie, la partition en clusters, le simplificateur, l'arbre de culling à 4 enfants,
> l'occlusion en deux passes, le seuil de 32 pixels, la pression du pool, les noms et défauts de maillage
> et de HLOD sont de **classe 1** (établis repris d'Unreal) : ils ne se reprennent pas, et ne sont pas des
> indices. Les tailles de cluster, de groupe et de page, le seuil de 1 pixel et le LRU sont de
> **classe 2** (origine à établir) : des indices permis, à mesurer en natif (T3D-9), sans être tenus pour
> venus d'Unreal. Dans ces exigences, ce qui est une leçon se garde dans tous les cas : un cas de test,
> une difficulté du journal, une propriété à garantir (couverture exacte de la surface, absence de trou,
> erreur monotone vérifiée à la cuisson).

Chaque `EX-#` est une proposition de l'agent lecteur, que le design pèse. Les constantes de
Trillion3D sont des constats et des indices (T3D-9), jamais des obligations. Un nom de Trillion3D
cité ici ne vaut que pour la correspondance à l'export.

| N° | Proposition ou à-peser | Design |
|----|------------------------|--------|
| EX-1 | Proposition : garantir qu'une coupe à seuil couvre la surface exactement une fois, sans trou ni recouvrement, et que l'erreur est monotone d'un niveau à son remplaçant, vérifiée à la cuisson avec refus d'un modèle qui ne l'est pas (Trillion3D la vérifie ainsi : D-3). C'est la propriété à garantir, une leçon ; la forme de la hiérarchie qui la porte est de classe 1 (12.0) : le design choisit la sienne, et ses noms | geometrie-virtualisee |
| EX-2 | Dans Trillion3D : partition du niveau 0 par le graphe des triangles (arête partagée 260, lien de localité 1, 5 voisins), clusters de 128 triangles au plus (124 à 128) ; l'algorithme de partition est de classe 1 (commit `fcb6979bef`), la taille de 128 est de classe 2 (12.0) : indice permis, à mesurer en natif (T3D-9) ; la taille est aussi la question Q-3. Proposition : partitionner le niveau 0 par le graphe d'adjacence des triangles, taille et poids des liens réglables | geometrie-virtualisee |
| EX-3 | Dans Trillion3D : regroupement de 8 à 32 clusters (arête 16, sœurs 12, paire 4, localité 1), un seul groupe sous 32 clusters. Bornes de classe 2 : indices permis, à mesurer en natif (T3D-9) ; la forme du regroupement fait partie de la hiérarchie (classe 1, 12.0). À peser : regrouper des clusters voisins pour les simplifier ensemble, bornes et poids réglables | geometrie-virtualisee |
| EX-4 | Dans Trillion3D : effondrement quadrique à attributs, bords verrouillés, volume gardé, cadre normalisé (triangle moyen 1/4 à 1/2 d'unité), poids normale 1, tangente 1/16 (signe 1/2), couleur 1/16, UV `1/(128·taille)` min 1/1024, os 0 ; le simplificateur est de classe 1, repris de la référence (D-3, 12.0), poids compris : ils ne se reprennent pas et ne sont pas des indices. Proposition : simplifier chaque groupe en gardant ses bords, avec des attributs pesés dans l'erreur ; le design choisit l'algorithme et ses poids par la mesure | geometrie-virtualisee |
| EX-5 | Dans Trillion3D : cible de la moitié des triangles par niveau, taille de cluster 126 puis −2 jusqu'à 64 exclu, puis calage du groupe, qui n'est pas gardé. Constat d'implémentation de Trillion3D, non une exigence. Proposition : prévoir qu'un groupe peut ne pas se réduire, le détecter, le compter et passer ses enfants au niveau suivant sans les perdre | geometrie-virtualisee |
| EX-6 | Proposition : verrouiller à tous les niveaux le bord de coupe d'un maillage découpé dans une surface plus grande (arêtes ouvertes posées sur les faces de la boîte, pièces et boîte de cellule), et terminer le graphe quand ce bord remplit les clusters du niveau. Seuils de Trillion3D (1e-6 du plus grand côté, profondeur 1/8) : indices | geometrie-virtualisee, monde |
| EX-7 | Proposition : ne pas souder les copies de sommets d'une couture de texture ou d'une arête dure, et tenir la clef de soudure sur tous les jeux de texture portés (D-2) | geometrie-virtualisee |
| EX-8 | Proposition : compter et nommer chaque groupe calé (niveau, triangles, sommets de couture, sommets verrouillés, îles) dans le rapport de cuisson | geometrie-virtualisee, assets |
| EX-9 | Proposition : versionner le modèle d'erreur et chaque famille de fichier, refuser un cache d'un modèle ancien et un fichier de version inconnue avant de lire un champ | assets |
| EX-10 | Proposition : projeter l'erreur par le plus grand axe de l'échelle du placement, jamais le plus petit (D-5, correction du mainteneur) | renderer, geometrie-virtualisee |
| EX-11 | Dans Trillion3D : seuil d'erreur de 1 pixel par défaut (préréglages 0 et 4), indépendant des niveaux de qualité, dont seul le facteur de distance de dessin dépend (0,4 ; 0,6 ; 0,8 ; 1 ; 10 pour `cinematic`). Les échelles de distance sont de classe 1 (12.0) : elles ne se reprennent pas ; les noms de niveaux sont de classe 2 (étude des niveaux de rendu, 10.0) ; le seuil de 1 pixel est de classe 2 : un indice permis. Proposition : un seuil en pixels réglable, défaut à mesurer en natif ; la relation entre niveaux de rendu et distance de dessin est à concevoir (voir l'étude des niveaux de rendu) | renderer |
| EX-12 | Proposition : une règle de coupe sur une résidence fermée par groupe (un groupe n'est résident que si tous ses clusters le sont) : une page absente garde le parent, aucun trou n'apparaît. La formule exacte de Trillion3D (résident, erreur de remplacement, erreur propre) en est une écriture | geometrie-virtualisee |
| EX-13 | À peser : comparer les erreurs en demi-flottants (arrondi au plus proche pour un cluster ou un groupe, par excès pour l'erreur minimale d'un nœud) ne vaut que si les tables GPU sont compactées ainsi ; le natif n'y est pas tenu | geometrie-virtualisee |
| EX-14 | Dans Trillion3D : un arbre de culling par niveau, 4 enfants par nœud, feuilles = parties de groupes d'une page, nœud portant boîte, boule de LOD, erreur de remplacement maximale, erreur propre minimale. L'arité de 4 et la construction de l'arbre sont de classe 1 (12.0) : elles ne se reprennent pas ; le contenu des nœuds (boîte, boule de LOD, erreurs) est de classe 2 : indice permis. Proposition : une hiérarchie de culling dont les nœuds portent assez pour décider d'y descendre | geometrie-virtualisee |
| EX-15 | Proposition : culler en frustum, en occlusion Hi-Z (image précédente, puis reteste après reconstruction de la pyramide), par distance de dessin et par feuille trop grossière ; le nombre de passes est à mesurer | renderer, geometrie-virtualisee |
| EX-16 | Dans Trillion3D : coupe, occlusion, demande de pages et ordre d'éviction sont décidés sur GPU, l'hôte ne tenant aucune horloge d'usage, parce que le navigateur relit tard le GPU et n'a pas d'indirect imbriqué (section 10). À l'export web : cette décision tout-GPU est la règle. Pour le natif : à peser, la mémoire unifiée et le dispatch indirect permettent peut-être de choisir le lieu de chaque décision (Q-11) | renderer, geometrie-virtualisee |
| EX-17 | Proposition : partager l'état de résidence entre tous les placements d'un même modèle | renderer |
| EX-18 | Dans Trillion3D : raster matériel si le bord le plus long dépasse 32 pixels (64 au plus) ou si la boîte coupe le plan proche ou lointain, logiciel sinon ; seuil de 32 pixels de classe 1, établi repris de la référence par le commentaire du réglage (12.0) : ne se reprend pas, n'est pas un indice ; la taille projetée comme critère se mesure en natif (Q-4). Proposition : choisir le raster par cluster selon sa taille projetée, seuil réglable. À l'export web : raster logiciel en deux phases, faute d'atomique 64 bits | renderer, geometrie-virtualisee |
| EX-19 | Proposition : ne jamais dégrader en silence : toute liste de la coupe grandit ou, à défaut, avertit avec son haut-fond, et la vue coarsifie son seuil avec hystérésis. Dans Trillion3D : capacités de départ de 2 Mi nœuds, 16 Mi candidats, 4 Mi visibles : ce sont des limites du web, à l'export web seulement ; en natif les capacités se déduisent de la mémoire et se règlent | geometrie-virtualisee |
| EX-20 | Proposition : coarsifier sous pression du pool plutôt que refuser. Dans Trillion3D : échelle ×0,97 au-dessus de 85 % deux mises à jour de suite, ×1,01 sous 70 % trente mises à jour de suite, plancher 0,3 ; la lecture des emplacements et l'hystérésis sont de classe 1, établis repris de la référence (commit `5e3284d815`, 12.0 ; étude des niveaux de rendu, 10.0) : ne se reprennent pas, ne sont pas des indices ; le design choisit ses seuils et ses pas par la mesure en natif | geometrie-virtualisee, assets |
| EX-21 | Dans Trillion3D : pages de streaming de 128 Kio (256 clusters au plus) et pages racines de 32 Kio (64 clusters), couverture racine épinglée, dépendances fermées, ordre de Morton ; tailles de pages de classe 2 (origine à établir, 12.0) : indices permis, à mesurer en natif (Q-10). Proposition : un découpage en unités de streaming, une couverture grossière toujours résidente et des dépendances fermées ; tailles réglables | assets, geometrie-virtualisee |
| EX-22 | Proposition : demander les pages par feuille de la hiérarchie (première page, nombre, priorité), fermer les dépendances (priorité +1 par saut), mettre à jour les demandes en différences | assets, geometrie-virtualisee |
| EX-23 | Dans Trillion3D : au plus 128 départs en attente et 128 installations par image, installations d'une tâche regroupées en une écriture et une passe. Les plafonds par image sont des limites du web : à l'export web seulement. Proposition pour le natif : regrouper les installations ; les plafonds éventuels sont des réglages à mesurer | assets, renderer |
| EX-24 | Proposition : ne jamais évincer une page demandée, ni dont dépend une page démarrée ou résidente, ni pendant qu'une coupe tenue la dessine | assets |
| EX-25 | Proposition : quantification réglable par primitive (position en cellules de `2^-n` cm, normale, tangente), avec refus nommé d'un cluster trop large. Défauts de Trillion3D (normale 8 bits, tangente 7 bits) : classe 2, indices permis ; noms de réglages de maillage : classe 1, repris de la référence selon les commentaires des constantes partagées (12.0), nos noms | assets |
| EX-26 | Proposition : une cuisson déterministe (mêmes octets sur toute plateforme, graines fixes, ordre par identité, pas de fusion multiply-add, libm pour les fonctions transcendantes) ; Trillion3D la tient en test de CI sur cinq plateformes | assets |
| EX-27 | Proposition : adresser le cache par contenu (clé = déclaré sans volatil + empreinte des ressources consommées), prouver un dossier existant en entier avant de le garder, inclure le compilateur dans la clé | assets |
| EX-28 | Proposition : cuire par vagues dans un budget de RAM, avec admission par estimation d'octets et pièce mesurée, sans prétendre à une limite RSS. Le plafond de 3 584 Mio est une limite du Wasm : il ne vaut qu'à l'export web | assets |
| EX-29 | Proposition : cuire le HLOD par cellule, chaque acteur construit depuis les objets d'origine de sa cellule, avec une clé de cellule incrémentale (format, réglages communs, options de couche, contenu des cellules en dessous) | assets, monde |
| EX-30 | Dans Trillion3D : cinq constructeurs de HLOD (`instanced`, `merge`, `approximate`, `voxel`, `simplify`), `clusterDag` vrai par défaut pour `merge` ; noms de notions, constructeurs et défauts de classe 1, établis repris de la référence (12.0), ne se reprennent pas. Proposition : plusieurs recettes d'acteur de HLOD (instances, fusion, coque, voxels, simplification) ; nos noms, la correspondance à l'export | monde, geometrie-virtualisee |
| EX-31 | Dans Trillion3D : cellule et portée doublées par niveau à partir de la grille principale (128 m, 256 m ; HLOD 0 à 3 : 256, 512, 1 024, 2 048 m chargés à 512, 1 024, 2 048, 4 096 m). Valeurs de la grille par défaut (128 m, 256 m) de classe 1, reprises de la référence (12.0) ; doublement par niveau de classe 2 : indice permis, à mesurer en natif. Proposition : une grille de HLOD hiérarchique dont cellules et portées sont des réglages | monde |
| EX-32 | Proposition : basculer un acteur HLOD de manière atomique en une image pour les deux côtés, avec échauffement de la géométrie et des textures, sans paire coplanaire (D-19). Les 5 images d'échauffement sont un indice | monde, renderer |
| EX-33 | Proposition : ne présenter aucune image tant que chaque cellule voulue visible n'a pas ses racines résidentes, sauf saut de caméra (100 m dans Trillion3D : indice) | monde |
| EX-34 | Proposition : ordonner le chargement de cellules par priorité de source, niveau, priorité de grille, puis rapport de distance. Dans Trillion3D : au plus 4 cellules à la fois, indice lié au navigateur, à mesurer en natif | monde |
| EX-35 | Proposition : publier pour chaque réglage de géométrie nom, plage, défaut et effet, et l'exposer par commande (règles 3 et 4). Les noms de réglages de Trillion3D n'engagent pas Desktop ; la correspondance se fait à l'export | renderer, assets |
| EX-36 | Proposition : porter la suite de tests de cas dégénérés (corpus généré, tuiles à bord de coupe, vitres, feuillage, sommets soupe, grille à un point, stalls) ; ces cas sont des enseignements du mainteneur, indépendants du navigateur | geometrie-virtualisee |
| EX-37 | À peser : laisser à l'artiste, par maillage, des réglages de préservation de la forme (aire, borne de longueur d'arête, UV tenues) ; opt-in dans Trillion3D (D-4, Q-6). Les noms et défauts sont de classe 1, établis repris de la référence (12.0) : nos noms, nos défauts | geometrie-virtualisee, assets |
| EX-38 | À peser : rogner les niveaux les plus fins (part de triangles gardés, erreur de rognage) sans toucher à la grille de quantification déjà fixée ; noms et défauts de classe 1, établis repris de la référence (12.0) : nos noms | geometrie-virtualisee, assets |

### 12.2 Questions pour les designs

| N° | Question | Design |
|----|----------|--------|
| Q-1 | Le seuil se calcule-t-il comme Trillion3D (échelles d'arête projetées, majorant certifié en test) ou autrement ? Quelle borne de pire cas accepter ? | geometrie-virtualisee |
| Q-2 | Faut-il garder le cône de normales par cluster (abandonné par Trillion3D le 20 octobre, raison non lue) ou rejeter les faces arrière au raster seulement ? | geometrie-virtualisee |
| Q-3 | Clusters de 128 triangles : la taille convient-elle à Metal (largeur de wave, mesh shaders) et à un meshlet commun avec le renderer de P3 ? | renderer, geometrie-virtualisee |
| Q-4 | Les atomiques 64 bits de la machine de référence suppriment-ils les deux phases du raster logiciel ? Que devient le plancher « apple-m1+ » ? | renderer, geometrie-virtualisee |
| Q-5 | Le fondu entre niveaux est-il utile en natif, où Trillion3D n'en a aucun ? | geometrie-virtualisee |
| Q-6 | Les réglages `shapePreservation`, `edgeLengthBound` et voisins doivent-ils rester opt-in ou devenir des défauts pour le feuillage ? Quelle mesure de couverture les justifie ? | geometrie-virtualisee |
| Q-7 | Le HLOD bascule sur une distance fixe (portée de grille). Une bascule sur erreur projetée serait-elle meilleure, ou la distance est-elle plus prévisible pour le streaming ? | monde |
| Q-8 | Le HLOD par cuisson d'atlas sur GPU sans tête est-il admissible dans la chaîne de cuisson de Trillion3D Desktop (un périphérique par processus, une seule liaison de stockage) ? | assets, monde |
| Q-9 | Le format de page disque (strip, références, plans d'octets, raw-deflate) convient-il à une lecture directe sans décodage sur CPU (D13), ou faut-il un format résident mappable ? | assets |
| Q-10 | La taille de page de streaming (128 Kio, 256 clusters) et le pool (512 Mio) sont-ils les bons pour la mémoire unifiée de la machine de référence ? | assets, geometrie-virtualisee |
| Q-11 | Le retour GPU arrive en retard de quelques images : en natif, la demande de pages peut-elle se passer de relecture ? | renderer, assets |
| Q-12 | Un seul matériau incompatible ne doit pas exclure tout l'objet de la géométrie virtualisée : Trillion3D le fait-il, et par quel mécanisme de matériau ? | geometrie-virtualisee |
| Q-13 | **Close par DEC-071** : `trillion3d-geometry` ne s'importe pas telle quelle ; le simplificateur et la forme de la hiérarchie se reconçoivent. Restent des notions : le journal des difficultés, les tests et ce que le mainteneur a mesuré et corrigé lui-même (11, 12.0). Numéro conservé. | assets, geometrie-virtualisee |
| Q-14 | L'ordre des sommets pour le cache GPU (aujourd'hui première utilisation le long des bandes) est-il à améliorer par une passe dédiée ? | assets |
| Q-15 | Le terrain a son propre LOD (niveaux `2^L`, marge 10 %) hors DAG : monde.md doit-il le garder séparé du DAG ? | monde |

---

## 13. Limites de l'étude et sources lues

### 13.1 Limites

- Lecture seule ; aucune compilation, aucun banc relancé. Aucun chiffre n'a été reproduit : tous viennent
  du dépôt (`AUDIT-PERF.md`, messages de commit).
- Le dépôt Trillion3D ne remonte qu'au 2026-09-12 (17 772 commits). Les raisons de la bascule d'un LOD CPU
  vers le DAG et du retrait du cône de normales n'ont pas été lues.
- Non lus ou seulement survolés `[à vérifier]` : le détail de l'algorithme d'approximation (nombre
  d'enroulement, marching cubes, simplification de coque), du dépliage UV (patches, charts, spectral), du
  raster logiciel et des shaders WGSL de la coupe ligne à ligne, de la voxélisation, des champs de
  distance, du texturing virtuel, des ombres virtuelles, de la physique, des importeurs, du benchmark matériel
  `auto`, du dossier `Trillion3D-Site`. La liste complète des dépendances transitives de Cargo et leurs
  licences n'a pas été établie. Le détail des fonctions de test du corpus n'a pas été lu cas par cas.
- Deux calculs d'erreur d'écran coexistent dans la lecture (échelles d'arête dans le shader, majorant certifié
  dans le module TypeScript de test) ; lequel fait foi côté GPU est `[à vérifier]`.
- La documentation de Trillion3D cite des comparaisons avec un moteur de bureau ; elles ont été omises ici.

### 13.2 Sources lues

Briefs Trillion3D Desktop : `AGENTS.md` (règles) ; `docs/plan/P3-renderer.md`, `P4-assets.md`, `P6-monde.md`,
`P10-rendu-avance.md` (ce que Trillion3D Desktop doit construire) ; `docs/references/trillion3d-export-web.md` (style et
périmètre voisin).

Documents de Trillion3D (`Motor/docs/`) :

1. `COMPILER.md` : carte du compilateur.
2. `compiler/how-a-mesh-coarsens.md` : lecture, soudure, bords verrouillés, `meshBuild`.
3. `compiler/hlod.md` : couches, grilles, enchaînement.
4. `compiler/hlod/the-two-forms.md` : forme simple et experte.
5. `compiler/hlod/assignment-and-marks.md` : assignation des objets.
6. `compiler/hlod/layer-settings.md` : tous les réglages de couche.
7. `compiler/hlod/simplified-layers.md` : algorithme `simplify`.
8. `compiler/hlod/refusals-and-the-merge-atlas.md` : refus, atlas de fusion.
9. `compiler/hlod/incremental-builds.md` : clés de cellules.
10. `compiler/hlod/gpu-baking.md` : cuisson d'atlas sur GPU.
11. `compiler/hlod/translucent-sources.md` : sources translucides.
12. `compiler/voxels-far-away.md` : voxels.
13. `compiler/the-partitions-grids.md` : grilles de partition.
14. `compiler/assemblies.md` : assemblages.
15. `compiler/internals.md` : étapes et modules.
16. `compiler/invocation.md` : arguments, défauts.
17. `compiler/reusing-a-compiled-folder.md` : réutilisation d'un dossier.
18. `FORMAT.md`, `format/clustersjson.md`, `format/pages.md`, `format/layout.md`, `format/the-version-rule.md`,
    `format/prepared-scene-tables.md` : formats, versions, tables du monde.
19. `RESIDENCY.md` : pool, requêtes, éviction, partitions.
20. `ENGINE.md`, `engine/webgpu-page-raster.md`, `the-cut.md`, `rasterizers-and-voxels.md`,
    `depth-pyramid-and-light-grid.md`, `engine/a-partitioned-scene.md`, `engine/dynamic-geometry.md`,
    `engine/terrain.md` : coupe, occlusion, raster, partitions, terrain.
21. `sdk/memory-budgets.md`, `sdk/canvas-camera-and-teardown.md` (via `world.pixelError`) : budgets.
22. `AUDIT-PERF.md` : mesures du banc d'audit.
23. `TESTS.md`, `bench/runner/README.md` : organisation des tests et du banc.
24. `README.md`, `THIRD_PARTY_NOTICES.md`, `.cargo/config.toml`, `MATHS.md` : présentation, licences, déterminisme.

Code Rust de Trillion3D :

25. `geo/lib.rs`, `geo/dag.rs`, `geo/dag/build.rs`, `levels.rs`, `groups.rs`, `reduce.rs`, `solved.rs`,
    `quality.rs`, `attributes.rs`, `bounds.rs`, `trim.rs`, `tally.rs`, `diagnosis.rs`, `border/cut.rs`,
    `assembly.rs` : le DAG.
26. `geo/simplify.rs`, `simplify/region.rs`, `region/collapse.rs`, `region/quadric.rs` et en-têtes de
    `collapse/*.rs` (`area`, `held`, `merge`, `moves`, `fixup`, `run`, `build`) : simplificateur.
27. `geo/runtime.rs`, `geo/abi_meshes.rs` : coupe à l'exécution et défauts.
28. `geo/dag/tests/{levels,boundary,stalls,soup,window_panes,cut_border,cut_holding,cut_fans}.rs` : tests
    de non-régression du DAG.
29. `codec/partition.rs`, `clusters.rs`, `balls.rs`, `culling/tree.rs`, `lib.rs` : partitionneur, clusterer,
    boules, arbre de culling.
30. `rust/lib.rs`, `shared_math/abi.rs`, `compiler/budget.rs`, `budget/admission.rs`, `compiler/plan.rs`,
    `compiler/cache/identity.rs`, `compiler/source/mesh_share.rs`, `compiler/source/fallback.rs` : constantes,
    admission, identité, partage, repli.
31. `rust/hlod/chain.rs`, `chain/cook.rs`, `chain/builds.rs`, `cells.rs`, `flatten/merge.rs`,
    `flatten/merge/fallback.rs` : HLOD.
32. `rust/tests/corpus.rs`, `corpus/invariants.rs`, `corpus/foliage.rs`, `tests/thin_shapes.rs`,
    `tests/dag_hausdorff.rs`, `tests/closed_solids.rs` : corpus et cas minces.
33. Manifestes `Cargo.toml` des crates `geometry-rust`, `page-codec-wasm`, `asset-compiler-rust`.

Code TypeScript de Trillion3D :

34. `core/lod/policy.ts`, `core/lod/screenErrorBound.ts` : seuil, majorant certifié.
35. `core/contracts/cutOptions.ts`, `streamingOptions.ts`, `worldStreamingOptions.ts` : réglages de coupe et de
    streaming, avec défauts.
36. `core/runtime/qualityLevels.ts` : niveaux de qualité.
37. `browser/geometry/cut/rule.ts` : règle de coupe.
38. `browser/geometry/dag/shader/shader.ts`, `error.ts` : cœur de la descente et projection de l'erreur.
39. `browser/geometry/dag/placement/placementTree.ts` : arbre de placement.
40. `browser/geometry/residency/poolPressure.ts`, `frame/render/gpuCut.ts` : pression du pool, uniformes de coupe.
41. `browser/geometry/dag/worlds/worldFollow.ts` : bascule des cellules HLOD.
42. Recherches de présence dans `browser/visibility/` (face arrière, `cullMode`).

Historique git de Trillion3D (lecture seule : `git log`, `git show -s`), environ 70 commits cités dans le
journal de la section 8.

Éditeur : `Trillion3D-Editor/docs/fr/ecarts-moteur.md` (HLOD d'un acteur modifié, deux géométries sur les
mêmes nombres) et `audit-performances.md` (survolé, sans lien avec la géométrie).
