# trillion3d-export-web — 3. Les formats d'assets … 3.5 Les fichiers du cache, champ par champ (lecture du 2026-12-05)
Index : [trillion3d-export-web.md](015-etudes-trillion3d-export-web.md)

## 3. Les formats d'assets

Index : `Motor/docs/FORMAT.md` (un fichier par section sous `docs/format/`). Principe : **le code
est le contrat** ; chaque lecteur refuse une version inconnue avant de lire un champ.

### 3.1 Entrées acceptées par le compilateur

(`Motor/docs/compiler/input-formats.md`.) « Fidélité d'abord : aucune perte ajoutée sans borne
mesurée. » Une source inconnue ou ambiguë est refusée avec la liste des formats acceptés.

| Famille | Formats |
|---------|---------|
| Scène/maillage | **glTF / GLB** (Draco et meshopt décodés), FBX (ufbx), OBJ/MTL, USD/USDA/USDC/USDZ, Alembic (géométrie statique seulement), `.blend` (2.8-5.x : maillages, UV, instances, Principled BSDF), Maya ASCII, scènes/prefabs Unity (YAML, données seulement), `.unitypackage`, ZIP |
| Monde | `.t3dworld` : JSON `{ format: "trillion3d-world-1", actors: [{ id, source, translation/rotation/scale ou matrix, settings }] }` ; chaque acteur est un modèle lu par son pilote, le tout compilé comme un seul modèle |
| Images | PNG, JPEG, TGA, TIFF, BMP, GIF (non animé), OpenEXR, Radiance HDR, PSD/PSB (composite), DDS, KTX2 (basisu), WebP |
| Non lus | `.uasset`/`.umap`, `.max`, `.mb`, SpeedTree natif, `.sbsar`, CAD, nuages de points, HEIC |

Pour glTF : un `.gltf` référence ses buffers en `data:` URI ou chemin relatif sous le dossier ;
primitives en strip/fan converties en listes de triangles ; **points et lignes ignorés**
(`primitive-mode-not-imported`) ; `extensionsRequired` non implémentée = refus
(`UNSUPPORTED_EXTENSION`), seulement dans `extensionsUsed` = lue et comptée. Extensions
implémentées (grep du code Rust, liste non exhaustive) : `KHR_lights_punctual`,
`KHR_materials_{transmission, volume, specular, sheen, clearcoat, unlit, iridescence, ior,
anisotropy, emissive_strength, dispersion, variants}`, `EXT_materials_bump`,
`KHR_texture_transform`, `KHR_texture_basisu`, `EXT_texture_webp/avif`, `KHR_mesh_quantization`
(les positions quantifiées sont refusées), `EXT_meshopt_compression`, `KHR_draco_mesh_compression`,
`EXT_mesh_gpu_instancing`, `KHR_node_visibility`, `KHR_animation_pointer`, `KHR_implicit_shapes`,
`KHR_physics_rigid_bodies` (lu à la cuisson d'un modèle ; **non placé** par un `.t3dworld`), `MSFT_lod`
(ignoré). Les événements d'animation voyagent dans `extras.events` d'une animation glTF ; les
paramètres de compilation par texture dans `extras.compression`. Les caméras d'un modèle sont
écartées (`camera-unsupported`) : l'hôte pose les siennes.

### 3.2 Ce que le compilateur produit

Un **dossier de cache** (`Motor/docs/format/layout.md`) :

```
native/<scope>/manifest.json        le pointeur : statut, format, clé, scope (slice|full), URL de clusters.json
native/<scope>/<clé>/clusters.json  le manifeste en arbre de pages (racine fixe, page de tête, pages de maillage)
         … manifest-page-<sha256>.bin    colonnes typées (version binaire 23)
native/objects/<sha256>.bin         objets adressés par contenu (pages de géométrie, bundles)
native/textures/v<N>/<sha>/         chaîne de mips de chaque texture, un dossier par source
native/derived/<impl>/<kind>/<clé>.bin   dérivés réutilisables (cartes de maillage, cellules HLOD)
+ scene-tables.json, lights.json, physics.json, animation-banks.bin, volumetric-lightmap.bin,
  distanceFields.bin, meshCards.bin, rayTracing.bin, sparseVolumes.bin, source.gltf/source.bin
```

Le pointeur sur stdout : `{ status, key, scope, url, pointer, formatVersion, selectedTriangles,
primitives, metrics, unsupported, reused }`. **La clé** est la même pour la même source, les
mêmes ressources liées, le même build du compilateur et les mêmes options, sur n'importe quelle
machine (`cache/identity.rs`) ; deux builds sur cinq plateformes doivent donner les mêmes octets
(contrôle CI `compiler-hashes.ts`).

| Famille de fichier | Constante de version (lue) |
|--------------------|----------------------------|
| Pointeur, copie source | `FORMAT_VERSION` **11** (`CLUSTERED_BLEND_FORMAT_VERSION` 12) |
| Colonnes de `clusters.json` | `MANIFEST_BINARY_VERSION` **23** (22 et 21 encore lus) |
| Page de géométrie sur disque (`WGP3`) | format **12** ; en mémoire (résident) format 10, `GEOMETRY_PAGE_RESIDENT_VERSION` 11 |
| Textures (prévisualisation et mips) | `TEXTURE_PREVIEW_VERSION` **12** |
| Tables de scène | `SCENE_TABLES_VERSION` **12** (nœuds 7, matériaux 6) |
| Animation banks | `ANIMATION_BANKS_VERSION` (magique `TBNK`, v2) |
| Lumières | `SCENE_LIGHTS_VERSION` **4**, `SCENE_LIGHT_CONTRACT` **4** (les deux valent 4 : `asset-compiler-rust/src/compiler/lights.rs`, relu le 2026-11-16) |
| Colliders | `PHYSICS_FORMAT_VERSION`, `PIECES_FORMAT_VERSION`, `JOLT_COMMIT` |

**La règle de version** (`format/the-version-rule.md`) : les octets d'une famille ne changent
que si la constante de cette famille change ; la CI refuse un changement d'octets sans
changement de version. `FORMAT_VERSION` (cache), `SDK_VERSION` et la version du compilateur sont
trois choses indépendantes.

**Géométrie.** Clusters de 128 triangles et 256 sommets au plus par page (`MAX_PAGE_TRIANGLES`,
`MAX_PAGE_VERTICES`) ; pages « racine » de 32 Kio/64 clusters, pages de streaming de 128 Kio/256
clusters ; positions quantifiées (la précision est un réglage : `positionPrecision`, etc.) ;
jusqu'à 8 jeux de coordonnées UV (`TEXCOORD_0..7`) ; peaux et cibles de morphing dans la page.
Un bundle de pages est lu par **une requête HTTP Range** puis inflaté (`DecompressionStream`
`deflate-raw`). Le simplificateur (QEM par défaut : `simplification = qem-endpoints`) produit des
niveaux plus grossiers jusqu'à une racine ; chaque cluster porte son erreur d'écran ; `none` =
clusters exacts seulement.

**Textures.** Famille de blocs **BC7** stockée par défaut (BC5 pour les normales), ASTC et
ETC2/EAC cuits sur demande (`--textures-format=bc7|astc|etc2|all`) et conservés là où ils passent
une porte de qualité ; un appareil sans BC lit les fichiers BC et décode en RGBA8. Mips : moyenne
de quatre texels, en lumière linéaire pour la couleur. Stockages nommés (`extras.compression`) :
`default`, `masks`, `normalmap`, `bc7`, `alpha` (BC4), `grayscale`, `displacementmap`,
`vectorDisplacementmap`, `hdr` (demi-flottant RGBA), `hdrF32`, `halfFloat`, `singleFloat`,
`hdrCompressed` (BC6H). Résidence par tuiles (texture virtuelle), voir §4.

**Autres produits.** `lights.json` : lumières ponctuelles de la source dans le contrat du moteur
(candela et lux), monde ; un type inconnu est compté `rejected`, jamais une erreur.
`physics.json` : colliders en **état binaire Jolt, lisible seulement par le commit Jolt qui l'a
écrit**, corps rigides déclarés, corps mous (tissu, corde, volume), surface de triangles par
tuile (`T3SF`). `scene-tables.json` : nœuds, caméras, peaux, clips (`events`, `length`),
matériaux, textures, partition du monde et HLOD, `ragdoll` ajusté au squelette. HLOD, champs de
distance, cartes de maillage, lightmap volumétrique, voxels lointains, tracé de rayons, courbes
splines : produits optionnels.

**Partition.** `--partition-grid(s)` : grilles de cellules (défaut 128 m, chargées à 256 m, priorité
0, centre à l'origine) ; objets marqués par `objectSettings` (`spatiallyLoaded`, `drawDistance`,
`runtimeGrid`, `farField`, `hlodInclude`, `hlodInstance`, `skinnedInstance`).

### 3.3 Cache et réutilisation

Le cache est **adressé par contenu** (`objects/<sha256>.bin` ; textures par dossier de chaîne).
Si le dossier de la clé existe, le compilateur le **prouve entier** (tous les produits, objets
et niveaux de texture nommés par le manifeste), le garde et saute au pointeur ; un changement de
source ne recompile que les cellules HLOD dont la clé a changé (`hlod/incremental-builds`).
`CACHE_LOCKED` si un autre job tient le dossier. Un job est refusé au-dessus de son budget RAM
(`RAM_ADMISSION_BUDGET_EXCEEDED`, 4096 Mo par défaut, 64 Mo au moins). Une licence est une
préoccupation à part (`pnpm audit:assets`).

### 3.4 Invocation

`trillion3d-compiler source cache slice|full triangleBudget [threads ramBudgetMb] resourceBaseUrl
[simplification]`, ou `--args FILE` (tableau JSON), ou `--jobs FILE|-` (lot). Sorties :
`status: ready|error`, codes d'erreur à catalogue. `--list-nodes` (liste les nœuds comme la
compilation les publierait), `--fit-ragdoll`. Depuis Rust : `trillion3d_compiler::compile(&Options,
progress)` est appelable directement (`main.rs` est une couche mince) ; Trillion3D Desktop n'en fait pas une bibliothèque : l'export lance le programme (décision du 2026-11-16) ; pas de binding N-API, pas
de binding WASM publié pour un hôte tiers (celui du navigateur est interne). Plateformes visées :
macOS arm64/x64, Linux x64/arm64, Windows x64 ; seul macOS arm64 est construit et exécuté chez le
mainteneur.

### 3.5 Les fichiers du cache, champ par champ (lecture du 2026-12-05)

Lus dans `Motor/docs/format/{prepared-scene-tables,lightsjson,physicsjson-cooked-colliders,animation-banksbin}.md`, `Motor/packages/sdk-core/src/scene/core/table*.ts` et `Motor/packages/sdk-core/src/scene/light/`, et sur un cache réel (le personnage « Hero » de l'éditeur, version 11 des tables, et deux caches de scènes d'essai du moteur). Chaque lecteur refuse une version inconnue avant de lire un champ ; un fichier d'une version non lue doit être recompilé.

**`scene-tables.json`.** Racine : `version` (12 écrit ; 12, 11, 10, 9 lues), `nodeTableVersion` (7), `materialTableVersion` (6), `geometryTableVersion` (1), `scene` (`name`, `nodes` : rangs de tête), `nodes`, `partition` (la racine seulement, ou nul), `meshPages`, `cameras`, `skins`, `animations`, `materials`, `textures`, `document`, `hlodMaterials`, `ragdoll`.
- **Nœud** : `name`, `children` (rangs), `mesh`, `camera`, `skin` (rang ou nul), `weights` (poids de morphing ou nul), `matrix` (par colonnes) ou `translation`, `rotation` (quaternion), `scale` (chacun nul quand le fichier source se tait), `visible` ; facultatifs : `sourceNode` (rang source en huit chiffres hexadécimaux), `streamed`, `meshStreams`, `bank` (numéro d'élément des banques d'animation), `drawDistance` (`min`, `max`, `perInstance`), `farField`, `rootParents`. Plusieurs nœuds qui nomment le même maillage, c'est l'instanciation.
- **Caméra** : `name`, `type` (`perspective` ou `orthographic`), `yfov` (radians, vertical), `aspectRatio`, `xmag`, `ymag`, `znear`, `zfar` (chaque champ muet = nul).
- **Peau** : `name`, `joints`, `skeleton`, `inverseBindMatrices`. **Animation** : `name`, `channels` (chacun : `node`, `path` ∈ `translation`, `rotation`, `scale`, `weights` ; `interpolation` ∈ `LINEAR`, `STEP`, `CUBICSPLINE` ; `times`, `values`), et facultatifs `events` (`name`, `time`, `duration` > 0 pour une fenêtre) et `length` (pour un clip d'événements seuls).
- **Matériau** : `name`, `derivativeTangents`, `kind` (`standard`, `physical`, `unlit`), `alphaMode` (`OPAQUE`, `MASK`, `BLEND`), `opacity`, `extensions`, drapeaux (`lit`, `doubleSided`, `backSide`, `hasIor`), nombres (`metalness`, `roughness`, `alphaTest`, `normalScale`, `normalScaleY`, `aoIntensity`, `transmission`, `ior`, `thickness`, `attenuationDistance`), triplets (`baseColor`, `emissive`, `attenuationColor`), six emplacements de carte (`map`, `metalnessMap`, `roughnessMap`, `normalMap`, `aoMap`, `emissiveMap` : `{ texture, texCoord, slotTexCoord, transform }` ou nul) ; facultatifs `responsive`, `sky`, `displacement`.
- **Texture** : `name`, `sampler`, `image`, `wrapS`, `wrapT`, `magFilter`, `minFilter` (six filtres nommés). **Document** : `buffer` (nom du `.bin` source), `views`, `accessors` (types glTF), `meshes` (`name`, `weights`, `primitives` : `attributes`, `targets`, `indices`, `material`), `images`.
- **Partition (racine)** : `version` (17 écrit), `scheme`, `flat`, `cube`, `content`, `pages`, `parents`, `meshes`, `hlod` (`grids`, `coarser`, `cells`, et pour plusieurs grilles `names`, `mains`). Les nombres y sont des motifs de bits en chaînes hexadécimales ; une cellule est un fichier `scene-cell-<n>.json` (`version` 4, `nodes` : `sourceNode`, `parent`, `mesh`, pose, `track`, `source`…), une page `scene-page-<sha256>.json`.
- **Ragdoll** : `null`, ou `{ parts: [...] }` (os, parent, rôle, côté, centre, rotation, rayon, demi-hauteur, masse, articulation).

**`lights.json`.** `version` (4), `sceneLightVersion` (4), `count`, `counts` (par espèce), `rejected` (par raison), `lights`. Chaque lumière : `id`, `kind` ∈ `point`, `spot`, `directional`, `rect`, `color` (≥ 0), `castsShadow`, puis `intensity` (candelas ou lux), `intensityUnits`, `position`, `direction` (obligatoire pour la directionnelle et le spot), `range` (absent = sans borne), `innerConeAngle`, `outerConeAngle`, `size` et `right` (rectangle seulement), et de nombreux champs d'ombre, de température, de motif lumineux, de brouillard. Les champs propres à la directionnelle sont refusés sur une autre espèce, et inversement. Une lumière d'une autre espèce, une matrice fausse ou une intensité non positive est comptée dans `rejected`, sans échec de compilation. Un fichier d'une autre version = aucune lumière. Exemple lu : un soleil `{ id, kind: directional, color, direction, intensity: 2400, castsShadow }`.

**`physics.json`.** `formatVersion` (2), `compilerVersion`, `jolt` (l'empreinte du commit de Jolt qui a écrit les états), `stage` (`name`, `version`), `bodies`, `colliders`, `instances`, `softBodies`, `report` (comptes, refus, tolérance, écart de Hausdorff). Un collider : `kind`, `material`, `primitive`, `hausdorff`, `tolerance`, `triangles`, `tiles` (chacune : `bounds`, `bytes`, `sha256`, `url` d'un objet adressé par contenu, `triangles`, `surface` : objet `T3SF` de triangles pour les requêtes synchrones). Les états sont lisibles **seulement** par le commit de Jolt qui les a écrits. La physique du web vit maintenant dans le dépôt partagé Trillion3D-Physics (DEC-296 ; licence MIT) : Jolt épinglé en sous-module, une interface C aplatie « un appel par pas », module WebAssembly (avec un jumeau à fils multiples) **et bibliothèque statique native**, plus `cook/`, la bibliothèque que le compilateur lie pour cuire. L'empreinte `jolt` du cache doit donc correspondre au commit épinglé là.

**`animation-banks.bin`.** Magie `TBNK`, version 2, petit-boutiste : en-tête de 5 mots (magie, version, nombre de cuissons, d'éléments, longueur du réservoir en flottants), cuissons de 5 mots, éléments de 12 mots, réservoir de flottants (matrices inverses à 12 flottants par os, clés à 7 flottants par os et par image). Cadence de la cuisson : la première parmi 30, 24, 23,976, 25, 29,97, 48, 50, 60, 59,94, 72, 90, 100, 120, 144, 165, 240, 480 qui donne un nombre entier d'images à la milliseconde près, sinon 30.

**Autres.** `clusters.json` et ses pages (version binaire 23), `source.gltf` et `source.bin` (le glTF publié), `distanceFields.bin`, `rayTracing.bin`, `voxels.bin`, `preview-pixels-*.bin` : décrits dans `format/`, non repris champ par champ ici (aucun n'est produit par l'export : ils sortent du compilateur).

**Où se tient chaque fichier.** Pointeur `manifest.json` → dossier `native/<scope>/<clé>/` : `clusters.json`, tables, lumières, physique, banques, objets et textures adressés par contenu à côté. Le jeu exporté les sert tels quels (§6.2).


---

