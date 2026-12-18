# trillion3d-geometrie-et-lod — 4. HLOD … 4.6 Coût de construction
Index : [trillion3d-geometrie-et-lod.md](002-etudes-trillion3d-geometrie-et-lod.md)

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

