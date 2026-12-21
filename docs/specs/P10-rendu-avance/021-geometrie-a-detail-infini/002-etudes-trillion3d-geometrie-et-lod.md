# Trillion3D : géométrie, LOD, HLOD et streaming de pages

> **Notions, pas plafond (DEC-057).** Cette étude décrit Trillion3D, la cible de l'export web. Le moteur natif n'est pas tenu par elle : il vise plus haut, et on ne bride qu'à l'export. Les exigences `EX-#` sont des propositions de l'agent lecteur, à peser dans les designs (`docs/regles/11-trillion3d.md`).

> **État lu le 2026-11-16.** Le mainteneur corrige en ce moment ce que Trillion3D tenait
> de l'app de référence : des noms, des valeurs par défaut, l'architecture de la lumière indirecte et
> des ombres (DEC-037). Ces points ne se reprennent pas. Relire Trillion3D et remettre
> cette étude à jour avant de s'en servir (`docs/regles/11-trillion3d.md`, T3D-11).

> Référence d'étude, lecture seule de Trillion3D. Rédigée pour l'architecte de Trillion3D Desktop, qui n'a pas
> à rouvrir Trillion3D. Les deux projets appartiennent au même mainteneur : les noms de fichiers,
> de types, de réglages et de formats de Trillion3D sont cités tels quels pour la correspondance à l'export ;
> ils n'engagent pas Trillion3D Desktop, dont les noms l'emportent (DEC-060), et ceux que Trillion3D tient
> de l'app de référence ne se reprennent pas (12.0). Dernière lecture : 2026-11-16. Trillion3D bouge vite (17 772 commits depuis le
> 2026-09-12) : les valeurs citées sont celles lues ce jour-là.
> Ce document décrit. Il ne propose aucune architecture : les exigences (`EX-`) et les questions
> (`Q-`) sont en section 12.

> **Trois classes, partout dans cette étude (décision du mainteneur du 2026-11-16).** Chaque élément de
> Trillion3D (nom, valeur, architecture, code) tombe dans une seule de ces classes, et l'étude dit laquelle.
> 1. **Établi repris de l'app de référence** : un commit, un commentaire ou un audit de Trillion3D le dit. Jamais repris
>    (DEC-071, T3D-10). Ce n'est pas un indice : la valeur native se mesure sans partir de celle-là.
> 2. **Origine à établir** : rien dans le source ne le dit. C'est un **indice permis**, un point de départ
>    possible, à mesurer avant tout usage (T3D-9). Cela ne se traite pas comme venu de l'app de référence.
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
L'app de référence (fonctionnalité de la géométrie virtualisée de l'app de référence pour la géométrie virtualisée). Ce qui en vient est rassemblé en 12.0.

---


## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; cet index garde le titre, l'en-tête, les sections courtes et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [02-01-2-optimisation-des-triangles-a-la-comp.md](003-etudes-trillion3d-geometrie-et-lod-optimisation-des-triangles-a-la-comp.md) | 210 | 2. Optimisation des triangles à la compilation … 2.10 Paramètres de compilation de la géométrie (valeurs par défaut) |
| [03-01-3-lod-a-l-execution.md](004-etudes-trillion3d-geometrie-et-lod-lod-a-l-execution.md) | 119 | 3. LOD à l'exécution … 3.6 Dégradation sous pression |
| [04-01-4-hlod.md](005-etudes-trillion3d-geometrie-et-lod-hlod.md) | 100 | 4. HLOD … 4.6 Coût de construction |
| [07-01-7-reglages.md](006-etudes-trillion3d-geometrie-et-lod-reglages.md) | 94 | 7. Réglages … 7.4 Réglages du runtime |
| [12-01-12-propositions-et-questions-pour-tril.md](007-etudes-trillion3d-geometrie-et-lod-propositions-et-questions-pour-tril.md) | 133 | 12. Propositions et questions pour Trillion3D Desktop … 12.2 Questions pour les designs |
| [13-01-13-limites-de-l-etude-et-sources-lues.md](008-etudes-trillion3d-geometrie-et-lod-limites-de-l-etude-et-sources-lues.md) | 93 | 13. Limites de l'étude et sources lues … 13.2 Sources lues |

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
[02-01-2-optimisation-des-triangles-a-la-comp.md](003-etudes-trillion3d-geometrie-et-lod-optimisation-des-triangles-a-la-comp.md)
### 2.1 Lecture, nettoyage et soudure (`geo/dag/input/`, `how-a-mesh-coarsens.md`)
[02-01-2-optimisation-des-triangles-a-la-comp.md](003-etudes-trillion3d-geometrie-et-lod-optimisation-des-triangles-a-la-comp.md)
### 2.2 Niveau 0 : clusters (`codec/clusters.rs`, `codec/partition.rs`)
[02-01-2-optimisation-des-triangles-a-la-comp.md](003-etudes-trillion3d-geometrie-et-lod-optimisation-des-triangles-a-la-comp.md)
### 2.3 Hiérarchie de niveaux (`geo/dag/levels.rs`, `groups.rs`, `reduce.rs`, `solved.rs`)
[02-01-2-optimisation-des-triangles-a-la-comp.md](003-etudes-trillion3d-geometrie-et-lod-optimisation-des-triangles-a-la-comp.md)
### 2.4 Simplificateur (`geo/simplify/region.rs`, `region/collapse*.rs`, `region/quadric*.rs`)
[02-01-2-optimisation-des-triangles-a-la-comp.md](003-etudes-trillion3d-geometrie-et-lod-optimisation-des-triangles-a-la-comp.md)
### 2.5 Erreur, sphères et bornes stockées
[02-01-2-optimisation-des-triangles-a-la-comp.md](003-etudes-trillion3d-geometrie-et-lod-optimisation-des-triangles-a-la-comp.md)
### 2.6 Bords verrouillés et bord de coupe (`geo/dag/clusters.rs`, `border.rs`, `border/cut.rs`)
[02-01-2-optimisation-des-triangles-a-la-comp.md](003-etudes-trillion3d-geometrie-et-lod-optimisation-des-triangles-a-la-comp.md)
### 2.7 Rognage des niveaux les plus fins (`geo/dag/trim.rs`)
[02-01-2-optimisation-des-triangles-a-la-comp.md](003-etudes-trillion3d-geometrie-et-lod-optimisation-des-triangles-a-la-comp.md)
### 2.8 Quantification et compression (`codec/bits/*`, `codec/disk.rs`)
[02-01-2-optimisation-des-triangles-a-la-comp.md](003-etudes-trillion3d-geometrie-et-lod-optimisation-des-triangles-a-la-comp.md)
### 2.9 Ordre pour le cache
[02-01-2-optimisation-des-triangles-a-la-comp.md](003-etudes-trillion3d-geometrie-et-lod-optimisation-des-triangles-a-la-comp.md)
### 2.10 Paramètres de compilation de la géométrie (valeurs par défaut)
[02-01-2-optimisation-des-triangles-a-la-comp.md](003-etudes-trillion3d-geometrie-et-lod-optimisation-des-triangles-a-la-comp.md)
## 3. LOD à l'exécution
[03-01-3-lod-a-l-execution.md](004-etudes-trillion3d-geometrie-et-lod-lod-a-l-execution.md)
### 3.1 Critère de sélection
[03-01-3-lod-a-l-execution.md](004-etudes-trillion3d-geometrie-et-lod-lod-a-l-execution.md)
### 3.2 Parcours de la hiérarchie
[03-01-3-lod-a-l-execution.md](004-etudes-trillion3d-geometrie-et-lod-lod-a-l-execution.md)
### 3.3 Continuité entre niveaux : fissures et sauts visibles
[03-01-3-lod-a-l-execution.md](004-etudes-trillion3d-geometrie-et-lod-lod-a-l-execution.md)
### 3.4 Culling
[03-01-3-lod-a-l-execution.md](004-etudes-trillion3d-geometrie-et-lod-lod-a-l-execution.md)
### 3.5 Où tourne chaque étape
[03-01-3-lod-a-l-execution.md](004-etudes-trillion3d-geometrie-et-lod-lod-a-l-execution.md)
### 3.6 Dégradation sous pression
[03-01-3-lod-a-l-execution.md](004-etudes-trillion3d-geometrie-et-lod-lod-a-l-execution.md)
## 4. HLOD
[04-01-4-hlod.md](005-etudes-trillion3d-geometrie-et-lod-hlod.md)
### 4.1 Ce que c'est dans Trillion3D
[04-01-4-hlod.md](005-etudes-trillion3d-geometrie-et-lod-hlod.md)
### 4.2 Construction des groupes
[04-01-4-hlod.md](005-etudes-trillion3d-geometrie-et-lod-hlod.md)
### 4.3 Fusion et simplification de groupes d'objets
[04-01-4-hlod.md](005-etudes-trillion3d-geometrie-et-lod-hlod.md)
### 4.4 Critères de bascule
[04-01-4-hlod.md](005-etudes-trillion3d-geometrie-et-lod-hlod.md)
### 4.5 Lien avec le découpage du monde et le streaming
[04-01-4-hlod.md](005-etudes-trillion3d-geometrie-et-lod-hlod.md)
### 4.6 Coût de construction
[04-01-4-hlod.md](005-etudes-trillion3d-geometrie-et-lod-hlod.md)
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
[07-01-7-reglages.md](006-etudes-trillion3d-geometrie-et-lod-reglages.md)
### 7.1 Réglages de maillage du compilateur (`meshBuild`, extras de maillage, règles `objects`)
[07-01-7-reglages.md](006-etudes-trillion3d-geometrie-et-lod-reglages.md)
### 7.2 Réglages de job et de partition
[07-01-7-reglages.md](006-etudes-trillion3d-geometrie-et-lod-reglages.md)
### 7.3 Réglages d'une couche HLOD
[07-01-7-reglages.md](006-etudes-trillion3d-geometrie-et-lod-reglages.md)
### 7.4 Réglages du runtime
[07-01-7-reglages.md](006-etudes-trillion3d-geometrie-et-lod-reglages.md)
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

Ce qui pourrait servir (DEC-071 : rien de ce que Trillion3D tient de l'app de référence n'entre dans Trillion3D
Desktop, ni par ses noms, ni par ses valeurs, ni par son architecture, ni par son code ; « on ne copie
pas : on s'inspire et on fait mieux ». Une origine à établir (classe 2) n'est pas une origine de l'app de référence : elle
donne un indice permis, jamais une obligation) :

- **Forme de l'API.** Les trois crates de calcul (`trillion3d-geometry`, `trillion3d-page-codec`,
  `trillion3d-math`) travaillent sur des tableaux et des tranches, sans générique dans leur API publique
  entre crates, **sans `Rc` ni `Arc`**, **sans entrée-sortie** (la crate de géométrie ne convertit qu'une
  erreur d'E/S ; la crate de maths ne lit des fichiers que dans ses aides de test de valeurs de référence),
  **sans horloge**. Le parallélisme est isolé : le partitionneur du codec reçoit un **trait de
  parallélisme** (`Fork`, avec une version en série), et la crate de géométrie range ses boucles
  parallèles dans un module (`par.rs`) qui devient série dans le noyau Wasm du navigateur. Ces faits valent
  aussi pour la bibliothèque de maths (11.1) ; aucun source ne les rattache à l'app de référence (classe 2 : une forme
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

Contraintes de nommage de Trillion3D Desktop : le dépôt interdit tout nom de l'app de référence, et le moteur a ses
noms (DEC-060) : les noms de Trillion3D que cette étude cite servent à la correspondance à l'export, ils
n'entrent pas dans le code natif, et ceux que Trillion3D tient de l'app de référence n'entrent jamais (T3D-10). Le code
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
qu'elle batte `glam` sur la machine de référence. DEC-072 la déclare candidate : le design `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` la
mesure face à `glam` et la retient là où elle gagne, ou là où il faut les mêmes résultats au bit près
que le moteur web (préparation des assets, export web).

---

## 12. Propositions et questions pour Trillion3D Desktop
[12-01-12-propositions-et-questions-pour-tril.md](007-etudes-trillion3d-geometrie-et-lod-propositions-et-questions-pour-tril.md)
### 12.0 Ce qui vient de l'app de référence : ne se reprend pas (T3D-10)
[12-01-12-propositions-et-questions-pour-tril.md](007-etudes-trillion3d-geometrie-et-lod-propositions-et-questions-pour-tril.md)
### 12.1 Propositions
[12-01-12-propositions-et-questions-pour-tril.md](007-etudes-trillion3d-geometrie-et-lod-propositions-et-questions-pour-tril.md)
### 12.2 Questions pour les designs
[12-01-12-propositions-et-questions-pour-tril.md](007-etudes-trillion3d-geometrie-et-lod-propositions-et-questions-pour-tril.md)
## 13. Limites de l'étude et sources lues
[13-01-13-limites-de-l-etude-et-sources-lues.md](008-etudes-trillion3d-geometrie-et-lod-limites-de-l-etude-et-sources-lues.md)
### 13.1 Limites
[13-01-13-limites-de-l-etude-et-sources-lues.md](008-etudes-trillion3d-geometrie-et-lod-limites-de-l-etude-et-sources-lues.md)
### 13.2 Sources lues
[13-01-13-limites-de-l-etude-et-sources-lues.md](008-etudes-trillion3d-geometrie-et-lod-limites-de-l-etude-et-sources-lues.md)
