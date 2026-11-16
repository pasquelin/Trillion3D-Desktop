# Trillion3D : ce que l'export web d'un jeu Trillion3D Desktop doit viser

> **Notions, pas plafond (DEC-057).** Cette étude décrit Trillion3D, la cible de l'export web. Le moteur natif n'est pas tenu par elle : il vise plus haut, et on ne bride qu'à l'export. Les exigences `EX-#` sont des propositions de l'agent lecteur, à peser dans les designs (`docs/regles/11-trillion3d.md`).

> Référence d'étude, lecture seule de Trillion3D. Rédigée pour l'architecte de Trillion3D Desktop, qui n'a
> pas à ouvrir Trillion3D. Les deux projets appartiennent au même mainteneur : les noms de
> fichiers, de formats et de types de Trillion3D sont cités tels quels.
> Dernière lecture : 2026-11-16. Trillion3D bouge vite : les numéros de version cités sont ceux
> lus ce jour-là (voir « Limites »).
> Ce document décrit. Il ne propose aucune architecture : les exigences (`EX-`) et les questions
> (`Q-`) sont en section 9.

Légende : `[à vérifier]` = non lu, déduit, ou contradictoire entre deux sources. Les chemins sans
préfixe sont relatifs à la racine de Trillion3D (chemin local dans `.ue-ref/chemins.md`). `Motor/` = `Trillion3D-Motor/`,
`Editor/` = `Trillion3D-Editor/`.

---

## 1. Vue d'ensemble de Trillion3D

Trillion3D est un moteur 3D **pour le web** : un compilateur d'assets natif en Rust, un runtime
WebGPU en TypeScript, et, par-dessus, un éditeur de jeu qui tourne dans le navigateur. Le but
déclaré (`Motor/AGENTS.md`) : un monde ouvert sur le web, géométrie dont le détail suit les
pixels, monde streamé, lumière et ombres dynamiques, travail sur GPU. Licence PolyForm
Noncommercial 1.0.0 (usage commercial = licence séparée du détenteur, c'est-à-dire le
mainteneur). Jolt Physics (MIT) est la physique.

### 1.1 Les pièces

| Pièce | Rôle | Où |
|-------|------|----|
| **Compilateur** `trillion3d-compiler` | Exécutable Rust (crate `trillion3d-compiler` 0.8.0). Lit les modèles sources, construit la hiérarchie de clusters (DAG), cuit textures, colliders, lumières, HLOD ; écrit un dossier de cache versionné. Trois flux : événements JSON sur stderr, pointeur sur stdout, annulation sur stdin. | `Motor/packages/asset-compiler-rust` |
| **Compilateur dans le navigateur** | Le même code compilé en `wasm32-wasip1-threads` (`trillion3d-compiler.wasm`, ~17,6 Mo, mêmes options, mêmes événements, même dossier produit). `prepareInBrowser`. Exige une page isolée (COOP/COEP) et jusqu'à 3584 Mo de budget mémoire. | `Motor/docs/compiler/in-a-browser.md` |
| **Runtime** | Le moteur WebGPU : cut du DAG en compute, occlusion Hi-Z en deux phases, visibility buffer, shading différé par classe de matériau, TAA, textures virtuelles, ombres virtuelles. WebGPU seul : un appareil sans WebGPU est refusé par son nom (`WEBGPU_UNAVAILABLE`), jamais dégradé. | `Motor/packages/sdk-browser` |
| **Contrats** | Types, versions, jobs, annulation, politique de sûreté. TypeScript pur, sans DOM. | `Motor/packages/sdk-core` |
| **SDK** `trillion3d` | Façade publique, un seul spécificateur, trois branches (commune, navigateur, Node) + `trillion3d/llm` (outils et schémas pour agents) + `trillion3d/module` (un module ES prêt pour CDN). `SDK_VERSION` 1.0.0, indépendante de `FORMAT_VERSION`. | `Motor/packages/sdk`, `sdk-node` |
| **Modules WebAssembly du moteur** | Codec de pages de géométrie (`page-codec-wasm`), noyaux de calcul (`kernels.wasm` : codec + maths + géométrie), Jolt (`joltPhysics.wasm` et sa variante threadée). Ce sont des pièces internes du moteur, pas un point d'extension pour les jeux. | `Motor/packages/*-wasm`, `geometry-rust` |
| **Éditeur** | Page React (pas d'Electron). Édite un document de niveau, joue, exporte. Pilotable par actions (registre `src/core/actions`), MCP (pont Node sur `127.0.0.1:5198`) et WebMCP. | `Editor/` |
| **Lecteur de jeu (« player »)** | Bundle `player/player.js`, construit depuis `Editor/src/runtime/player.ts`. C'est le même runtime que le mode Jeu de l'éditeur (`createGame`), sans aucun code d'éditeur. | `Editor/src/runtime`, `public/player` |

L'éditeur épingle le moteur par commit (`Editor/package.json` → `trillion3d.commit` =
`ddd6f045a00386da409b7d5d68c54131194fae7e`) ; `pnpm engine` en fait un checkout sous `.engine/`.

### 1.2 Ce qui tourne où

| Étape | Où | Qui |
|-------|----|----|
| Compiler un modèle (glTF, FBX, OBJ, USD…) | Natif (binaire Rust) **ou** navigateur (WASM) | `trillion3d-compiler` |
| Éditer niveau, matériaux, scripts, GUI | Navigateur | Éditeur |
| Compiler les scripts de jeu (TS → JS) | Navigateur, à l'export ou à la volée | `sucrase` (`Editor/src/runtime/compile.ts`) |
| Exporter | Navigateur : l'éditeur assemble les fichiers et les zippe (`export.game`) | `Editor/src/features/export` |
| Jouer / servir | Navigateur du joueur, dossier statique servi en HTTP | player + moteur |
| Physique | Worker Jolt/WASM dans la page du joueur | `Motor/docs/PHYSICS.md` |
| Logique de jeu | Fil principal de la page, scripts TS | section 5 |

Il n'existe **pas de serveur de jeu**. Un jeu exporté est un dossier de fichiers statiques.

---

## 2. Le document de niveau

Source : `Editor/src/model/level.ts` (schéma zod, 1 300 lignes). Le niveau est « la source unique
de vérité » : l'éditeur, le mode Jeu, l'export et les agents le lisent et l'écrivent ; la scène
du moteur n'en est qu'une projection (`runtime/build.ts`, `levelSync.ts`). Un niveau est du JSON
simple : il s'enregistre, se compare et se valide comme tel.

### 2.1 Fichier, version, conventions

- Fichier `Scenes/<Nom>.scene.json` (extension `.scene.json`).
- `format: "t3d-level"` (`LEVEL_FORMAT`). `version` : `LEVEL_VERSION` = **6**. Un niveau de
  version 1 à 6 est lu : `parseLevel` passe d'abord par `upgradedLevel` (`levelUpgrade.ts`), qui
  monte les anciennes versions (1-2 : le joueur devient des « champs de personnage » du moteur ;
  3 : véhicule et avion deviennent des acteurs ; 4 : bras de ressort et capsule deviennent des
  acteurs ; 5→6 : bras de ressort aux champs du moteur). Le littéral `5` n'est pas dans l'union
  du schéma : il est toujours monté avant la validation `[à vérifier : levelUpgrade.ts lu en tête
  seulement]`.
- Unités : **mètres, degrés (Euler, ordre XYZ), secondes**. Couleurs `#rrggbb`. Gravité : un
  nombre, m/s², appliqué selon −Y (`settings.gravity`). Le repère est donc Y vers le haut ;
  la main (droite/gauche) n'est pas écrite dans le schéma : glTF étant main droite, c'est la
  convention attendue `[à vérifier]`.
- Le projet a son propre manifeste `.project.json` (`format: "t3d-project"`, `version: 1`) :
  `startLevel`, `game` (mode de jeu du projet), `engine` (réglages moteur), `compiler`
  (options du compilateur par défaut), `audio` (classes de son), `modules` (modules du moteur
  éteints : `{ "physics": false }`), `template`, etc.

### 2.2 Structure du niveau

```
Level {
  format, version, id, name,
  settings: LevelSettings,
  actors:   Actor[]            // liste PLATE, parents avant enfants
  partition?, editorCamera?, bookmarks?,
  world?,                      // terrains et dispersions (forme d'AI Desktop Studio)
  foliage?, landscape?         // feuillage peint, splines et couches du paysage
}
```

**Hiérarchie.** Les acteurs forment une liste plate ; l'arbre se lit par `parentId` (`null` à la
racine), les parents précédant leurs enfants (`hierarchy.ts` : `childrenOf`, `actorById`). Les
identifiants (`id`, texte non vide) sont uniques dans le niveau. L'acteur `group` n'est qu'un nœud.

**`ActorBase`** (tous les acteurs) : `id`, `name`, `parentId`, `transform { position, rotation,
scale }` (local au parent), `visible`, `tags[]`, `components[]`, `engine?` (surcharges de champs
du moteur, voir ci-dessous), `partition?` (règle HLOD/streaming propre à l'acteur, avec les noms
du compilateur : `hlodLayer`, `hlodInclude`, `hlodInstance`, `spatiallyLoaded`, `runtimeGrid`,
`drawDistance`, `farField`).

**Les 17 espèces d'acteur** (`kind`, union discriminée) :

| `kind` | Rôle et champs notables |
|--------|-------------------------|
| `mesh` | Une primitive : `shape` ∈ box, sphere, cylinder, cone, torus, plane, capsule ; `size` (dimensions nommées) ; `material` (`MaterialDesc`) ; `materialFile?` (`.mtlx`) ; `geometry?` (une partie d'un modèle ouvert comme scène) ; `castShadow` ; `physics` ∈ none/static/dynamic/kinematic ; `mass?` ; `skin?` (os et matrices inverses) ; `aircraft?` |
| `model` | Un modèle **compilé** : `source` = chemin projet du `manifest.json` du cache ; `animation?` (mode asset/graph, clip, boucle, vitesse, notifies) ; `animator?` (graphe `.anim.json` + corps) ; `ragdoll?` ; `physicsAsset?` |
| `light` | `light` ∈ directional, point, spot, rectArea, ambient, hemisphere ; `color`, `intensity`, `distance?`, `angle?`/`innerAngle?` (demi-angles, degrés), `castShadow`, `lightFunction?`, `iesProfile?`, `sourceTexture?` |
| `camera` | `fov` 10-150, `main`, `projection` perspective/orthographic, `near`, `far`, `zoom`, `overscan`, `constrainAspectRatio`/`aspectRatio`, `postProcess?`, `cine?` (objectif ciné : focale, mise au point, suivi d'acteur) |
| `group`, `bone` | Nœud vide ; os de squelette d'un modèle ouvert comme scène |
| `trigger` | Volume invisible (box/sphere/capsule), `changeScene?` ; prévient les scripts quand le joueur entre/sort |
| `constraint` | Joint physique entre deux acteurs `mesh` (ou un et le monde) : fixed, point, hinge, slider, distance, cone, swingTwist, sixDof ; limites, ressort, moteur, seuils de rupture |
| `playerStart`, `springArm`, `bodyCapsule` | Pion du joueur : repère de départ (étiquette), bras de ressort de la caméra, capsule de collision (champs « personnage » du moteur) |
| `cameraRail`, `cameraCrane` | Rigs de caméra (éditeur seulement pour le dessin ; pilotés par séquences) |
| `particleEffect` | Joue un système `*.particles.json` ; paramètres utilisateur |
| `ambientSound`, `audioVolume` | Son placé (fichier audio, atténuation, classe) ; volume de réverbération |
| `sequencePlayer` | Joue une séquence `.seq.json` (quand, boucle, vitesse, blocage des contrôles, fin) |

**Composants** (`components[]` : `id`, `type`, `enabled`, `props`) : quatre types seulement,
`script` (`props.source` = `Scripts/x.ts` + valeurs de props), `rotator`, `oscillator`,
`streamingSource` (l'acteur est une source de streaming du monde).

**Surcharges moteur** (`engine: { object, material, light, physics, vehicle }`) : n'importe
quel champ inscriptible de l'objet, du matériau, de la lumière, du corps physique ou du véhicule
du moteur, par nom (`schema.json`, voir §4). C'est la porte de service vers « tout le moteur » :
un niveau peut donc contenir des champs que l'éditeur ne modélise pas.

**Matériau** (`MaterialDesc`) : `kind` ∈ standard (défaut), physical, basic, lambert, phong, toon,
shadow ; `color`, `roughness`, `metalness`, `emissive`, `emissiveIntensity`, `opacity` ; cartes
(`map`, `normalMap`, `roughnessMap` lue dans le canal G, `metalnessMap` canal B, `aoMap` canal R,
`emissiveMap`) ; `tilesPerMetre` (0,05-20), `uvMode` stretch/repeat/world, décalage et rotation
UV ; pour `physical` : transmission, ior (1-3), thickness, clearcoat (+ rugosité et normal),
sheen (+ couleur, rugosité), specularIntensity ; modèle d'ombrage (`defaultLit`, `subsurface`,
`preintegratedSkin`, `subsurfaceProfile`, `twoSidedFoliage`, `eye`) ; `wireframe`, `flatShading`.
Les cartes sont des **chemins projet** (`Images/…`).

**Réglages de niveau** (`settings`) : `sky` (booléen ou par partie : atmosphere, sun, skyLight,
heightFog, clouds, chacune on/off ou avec champs), `background` (couleur), `skybox?` (chemin d'un
`.gltf` de ciel, image ou vidéo 360°), `gravity`, `killZ` (sous cette hauteur le joueur
réapparaît), `player` (mode `firstPerson`/`thirdPerson`/`topDown`/`vehicle`/`aircraft`, champs
de personnage, vitesse de rotation, caméra de poursuite, pion, étiquette du départ), `engine`
(valeurs par champ, qualité : preset, groupes, résolution ; physique), `post` (exposition,
tone mapping `none`/`filmic`, vignette, netteté, bloom, profondeur de champ, matériaux de
post-traitement), `gui` (liste de `.ui.json` ouverts au lancement), `controls` (carte
d'entrées `.input.json`).

**Autres blocs** : `world` (terrains `relief` : heightmap OpenEXR float32 de base + couches de
retouche par morceaux en base64 de float32, jusqu'à 4 matériaux de sol ; `scatter`), `foliage`
(types de feuillage et instances), `landscape` (splines, Layer Infos), `partition` (couches HLOD
et grilles de streaming dans la forme du compilateur : `hlod`, `partitionGrids`). Ces blocs ont
leur propre schéma (`world.ts`, `foliage.ts`, `landscape.ts`) `[à vérifier : seul l'en-tête de
world.ts est lu]`.

### 2.3 Références d'assets

Tout se référence par **chemin projet** (chaîne), jamais par identifiant opaque. Les rôles de
dossiers par défaut (`shared/domain/folderRole.ts`) : `Images`, `Video`, `Audio`, `Materials`,
`Skyboxes`, `Scripts`, `Scenes`, `Models`, `Animations`, `GUI`, `Controls`, `Sequences`,
`Effects`, `Terrain`, `Data`, `HLOD`, `Pawns`. Un dossier est lié à son rôle par un fichier
marqueur `.ai-desktop-studio-role` (le rôle survit à un renommage). Un modèle compilé est **un
dossier** `Models/<Nom>/` qui contient le cache du compilateur sous `native/` et souvent la
source ; la scène pointe `Models/<Nom>/native/full/manifest.json`
(`compiledManifestPath`, `model/compiledModel.ts`). L'index des références
(`project/references.ts`) relit tous les documents JSON pour savoir qui cite quoi.

### 2.4 Autres documents du projet

Même esprit (JSON versionné, `format` + `version`) : `.pawn.json` (`trillion3d-pawn`, version 3,
liste d'acteurs), `.seq.json` (`trillion3d.levelSequence`, version 2, temps en microsecondes),
`.particles.json` (`trillion3d.particles`), `.anim.json` (graphe d'animation, hérité d'ADS),
`.ui.json` (interface, format d'AI Desktop Studio, tolérant à la lecture), `.input.json` (cartes
d'entrées, version 2), `.table.json` (tables de données), `.mtlx` (matériaux, MaterialX 1.39 avec
l'état de l'éditeur dans un attribut du studio), `.physics.json` (asset physique/ragdoll),
`.foliage.json`, hlod. La règle de l'éditeur : pas d'extension inventée pour une œuvre
(images, sons, modèles, matériaux) ; une extension propre seulement pour de la configuration.

### 2.5 Versionnement et migration

Chaque document porte `format` + `version`. Les migrations vivent dans `src/project/*Migration.ts`
(pion, sequence, mode de jeu, parts, layout) et dans `levelUpgrade.ts` ; un fichier plus ancien
est relu et réécrit au format courant. Un fichier d'un autre `format` n'est ni lu ni converti :
il reste un fichier ordinaire du projet.

---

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
| Lumières | `SCENE_LIGHTS_VERSION` 3, `SCENE_LIGHT_CONTRACT` 4 |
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
progress)` est appelable directement (`main.rs` est une couche mince) ; pas de binding N-API, pas
de binding WASM publié pour un hôte tiers (celui du navigateur est interne). Plateformes visées :
macOS arm64/x64, Linux x64/arm64, Windows x64 ; seul macOS arm64 est construit et exécuté chez le
mainteneur.

---

## 4. Le SDK et le runtime

### 4.1 L'API

Treize familles (`Motor/docs/sdk/families.md`) : `geometry`, `material`, `object`, `light`,
`camera`, `math`, `texture`/`loader`, `helper`, `controls`, `animation`, `buffer`, `effect`, et
des constantes. Entrée :

```js
const world = createWorld(canvasOrId)         // possède scène, caméra, rendu, boucle ; se met en pause quand l'image est stable
world.scene.add(object.mesh(geometry.box(1,1,1), material.meshStandard({ color: 0x8899aa })))
await world.scene.load('assets/city/native/full/manifest.json')   // modèle compilé
world.onFrame(({ delta }) => { … world.invalidate() })
```

Points structurants : `world.ready` (appareil WebGPU accordé) ; `scene.load(manifestUrl,
{scope, onProgress})` (scope `slice` par défaut, `full` à demander ; un autre scope = `SCOPE_MISMATCH`) ;
placements multiples d'un même modèle (pages lues une fois) ; `object.instances(model, {capacity})`
pour des milliers de copies ; plusieurs mondes sur un seul appareil ; **mondes sans GPU**
(`headless()`, Node sans DOM) pour tests et outils ; `scene.toJSON()` / `await scene.fromJSON(json,
camera)` (sérialisation de scène du moteur, **partielle** : sans textures ni vitesses `[à vérifier :
état actuel]`) ; `scene.exportGlb/exportGltf` (module `gltfExport`) ; `world.raycast` (GPU, async) ;
`world.partition()` (sources de streaming) ; `world.modules` (interrupteurs de modules) ;
`world.quality` (presets et groupes) ; `world.budget` ; `world.diagnostic` (vues de debug, `why`,
`time`) ; `world.listener`/`object.sound` (son) ; `animation.createMixer/clip/graph/sequence/curve`
et `camera.cine` ; `terrain.create` ; `world.particles` ; `world.physics`. Tout fichier lu par HTTP
passe par un seul chargeur (nouvel essai sur réseau/408/429/5xx, délai de 30 s sans octet,
`RESOURCE_HTTP_ERROR`). `trillion3d/llm` publie les **schémas** de tous les champs (valeur par
défaut, bornes, unité) : l'éditeur en tire `public/engine/schema.json` (52 familles, plus de 1 800
réglages, 83 vues de diagnostic).

**Modules.** Chaque fonction du moteur est un module avec interrupteur (`world.modules.set(nom,
true|false|{parties})`), gratuit éteint, et dont le code n'est téléchargé que quand il tourne.
Éteints par défaut : sky, stats, physics, pathTracing, sampledLights. Allumés par défaut : les
autres (terrain, particles, animation, audio, effects, foliage, compiler, gltfExport…). La
source la plus forte l'emporte : éditeur > page > qualité > scène > défaut. L'export de l'éditeur
laisse à la maison les fichiers des modules éteints (`modules.json`).

### 4.2 Rendu

Cadre : cut du DAG sur GPU (une coupe par vue), occlusion Hi-Z en deux phases, rasterisation
par pages (calcul) dans un **visibility buffer**, tri des pixels par classe de matériau puis
shading en compute, translucides à part, TAA, effets (bloom, profondeur de champ, flou de
mouvement, contour, étalonnage), exposition (`auto` par défaut : moyenne mesurée sur le GPU
ramenée au gris moyen, ou multiplicateur), tone mapping `filmic` par défaut. **Pas d'ambiante
fixe** : « seule une lumière déclarée éclaire une surface opaque » ; sans lampe, la vue montre
l'albédo.

- **Matériaux.** Familles `meshStandard`, `meshPhysical`, `meshBasic`, `meshLambert`, `meshPhong`,
  `meshToon`, `meshNormal`, `meshDepth`, `meshMatcap`, `shadow`. Un **graphe de matériau** (en
  code : `material.graph('surface'|'lightFunction'|'volume')`, nœuds, paramètres, fonctions,
  instances) donne `baseColor`, `metallic`, `specular`, `roughness`, `emissive`, `opacity`,
  `opacityMask`, `normal`, `ambientOcclusion`, `subsurfaceColor`, `anisotropy`, `clearCoat`,
  `refraction`, `worldPositionOffset`, déplacement/tessellation, modèles d'ombrage (dont peau,
  œil, feuillage deux faces, eau mono-couche, cartoon). Au plus 256 matériaux créés par la page
  par session (`MATERIAL_CEILING`) ; plafond de 64 Mio de cartes créées à l'exécution.
- **Textures.** Mémoire virtuelle : un pool de tuiles borné, résidence pilotée par ce que le
  cadre a échantillonné ; jusqu'à 3 textures échantillonnées pour l'atlas couleur, 4 pour l'atlas
  de données ; images hôtes (canvas, vidéo) via `textureLiveBytes`.
- **Lumières** (`sdk/lights/declared-lights.md`, `SceneLight` version 4) : `point`, `spot`
  (demi-angles `innerConeAngle`/`outerConeAngle`, radians), `rect` (taille, `right`, direction),
  `directional` (direction de propagation, lux, 10 par défaut), `ambient`, `hemisphere`
  (donne l'irradiance à l'environnement), `probe` (27 coefficients d'harmoniques sphériques,
  9 triplets RGB). `intensityUnits` pour point/spot/rect : `candelas`, `lumens`, `nits`, `ev`,
  `unitless` (défaut : 5000 unitless = 8 cd). Options : `castsShadow`, `fogScattering`,
  `shadowsFog`, `shadowDistance` (soleil), fonctions de lumière, profils IES, images de source
  rectangulaire, canaux d'éclairage.
- **Ombres** (`Motor/docs/SHADOWS.md`) : **cartes d'ombre virtuelles** (pages en mémoire seulement
  là où l'image les lit ; pool physique de taille fixe, `shadowMaxPhysicalPages`), cartes classiques
  en option, ombres de contact, ombres lointaines, ombres de matériaux translucides. Tout maillage
  projette sauf `castShadow = false`. Aucun jeu d'ombres n'est alloué tant que rien ne projette
  (un aperçu de 256×144 est passé de 1197 Mio à 315 Mio).
- **Éclairage indirect et ciel** : sondes écran, surface cache, réservoirs, lightmap volumétrique
  cuite (option), AO, diffusion sous la surface, brouillard (hauteur et volumes), atmosphère,
  nuages, lumière de ciel, **tracé de chemin de référence** (outil de mesure). **Pas d'IBL
  spéculaire par carte d'environnement** (liste des limites, `README.md`) ; des captures de
  réflexion et des réflexions planaires existent. Pas de lancer de rayons matériel.
- **Résolution** : `renderScale` (fraction par axe), résolution dynamique pilotée par le temps
  GPU, TAA reconstruisant l'image.

### 4.3 Budgets mémoire (`Motor/docs/sdk/memory-budgets.md`)

| Réglage | Défaut |
|---------|--------|
| `world.budget.gpu` | 2 007 Mio (total GPU ; borne d'allocation si fixé, `GPU_BUDGET_EXCEEDED`) |
| `world.budget.geometryPool` | 512 Mio (emplacements de 128 Kio + région racine) |
| `world.budget.texturePool` | 512 Mio (tuiles ; les queues de mips sont résidentes) |
| `world.budget.canvas` | 3840 × 2160 |
| `world.budget.cpu` | cache de pages par défaut |
| `world.budget.physics` | `DEFAULT_PHYSICS_BUDGET` (voir 4.4) |

Principes : *« Fixed budgets »* (octets et millisecondes fixés, pas découverts), résidence par le
cadre, compression à la cuisson, aucun travail dans une scène immobile ; manque de mémoire
absorbé (repli sur l'ancêtre résident, jamais sur la racine), appareil perdu = récupéré sans
rechargement (`gpu-device-recovered`) ; un appareil sans formats ou compute requis refuse la scène
(`WEBGPU_MATERIAL_PIPELINE_UNAVAILABLE`).

### 4.4 Physique (Jolt en WebAssembly)

Un worker pas à pas sur l'horloge des frames (`physicsWorker.ts`), module `joltPhysics.wasm` (et
sa variante threadée, utilisée seulement si la page est « isolée » COOP/COEP, sinon un seul
worker, silencieusement). Pas fixe **1/60 s**, rattrapage de **4 pas au plus** par image
(`MAX_CATCH_UP_STEPS`). Un corps = un maillage dont `physics` est posé :

- Types `static` | `dynamic` | `kinematic`, ou options `{type, mass, shape, gravityScale, sensor,
  ccd, decorative, friction, restitution, damping, collision, maxAngularVelocity,
  centerOfMassOffset, inertiaScale, startAwake}`.
- Formes : box, sphere, capsule, cylinder (primitives mises à l'échelle) ; maillage quelconque =
  triangles si statique, enveloppe convexe si mobile (un dynamique en triangles est refusé) ;
  `compound` (primitives) ; `heightField` (statique) ; formes cuites des modèles compilés.
- Matériau physique `wood|metal|rubber|ice|stone|glass`, densité, friction, restitution.
- Canaux de collision et réponses ; requêtes (raycast exact, overlaps, sweeps) ; événements
  `contact`/`enter`/`leave` ; joints (fixed, point, hinge, slider, distance, cone, swing-twist,
  six-DOF, moteurs, ressorts, rupture) ; **véhicules** (voiture ; avion, bateau, sous-marin,
  fusée absents) ; **ragdolls** (ajustés au squelette à la compilation) ; **corps mous** ;
  personnage contrôleur ; eau (flottaison, vagues).
- Un corps dynamique doit être un **enfant direct de la scène** (`PHYSICS_NESTED` sinon).
- Hook `world.physics.onStep((step, dt) => …)` : exécuté sur la page à chaque pas fixe ; ce que
  la page lit de la simulation est l'état de `stepDelay` = **5** pas plus tôt (83 ms à 60 Hz).
- Budgets (`DEFAULT_PHYSICS_BUDGET`) : 16 384 corps, 1 024 décoratifs, 8 ragdolls, mémoire module
  128 Mio (plancher 32 Mio), 65 536 paires, 32 768 contacts, 4 096 événements de contact, 8 threads,
  16 384 sommets mous.

### 4.5 Autres sous-systèmes

**Animation.** Mixeurs, actions (poids, vitesse, boucle, additif), fondus, couches, masques d'os,
montages, événements de clip, graphe (`animation.graph`), root motion (documenté avec le graphe), déformation GPU (peaux, morphs, vagues, corps mous), banques d'animation cuites pour
foules instanciées. **Son** : module `audio` sur Web Audio (écouteur, sons placés, atténuation,
occlusion par rayon, classes, volumes audio, horloge de son) ; formats WAV/Ogg/MP3 selon le
navigateur ; un tampon est décodé en entier. **Séquenceur** : pistes (nombre, booléen, énumération,
couleur, transformation, événements, audio, animation, coupes de caméra), courbes à tangentes
Unreal, lecteur, caméra ciné. **Terrain** : `terrain.create(world, {components, grain, quad,
heights})` (exactement `composants · grain + 1` échantillons de côté), niveaux de détail, couches
peintes, herbe, trous, collision en heightfield. **Particules** : pools GPU par émetteur,
champs de forces. **Spline meshes**, **décalques** (domaine de graphe de matériau), **cheveux**
(brins, plusieurs passes), **volumes hétérogènes**, **eau mono-couche**.

---

## 5. La logique de jeu

Source principale : `Editor/docs/fr/scripts.md`, confirmé dans `src/runtime/scripting.ts`,
`compile.ts`, `contract.ts`, `sessionScripts.ts`, `player.ts`. **Le moteur Trillion3D n'a pas de
framework de gameplay** (« hors périmètre : l'hôte possède la boucle via `beforeFrame`/`onFrame` »,
`audit-parite.md` §3). Tout le gameplay est de l'**éditeur** (`Editor/src/runtime/`).

### 5.1 Langage et chaîne de compilation

- Un script est un fichier **TypeScript** dans `Scripts/`, attaché à un acteur par un composant
  `script` (`props.source`). Il exporte par défaut `defineScript({ props?, … hooks })`.
- Compilation : `sucrase` (types retirés, lignes conservées) ; `import … from '@game'` devient une
  lecture de `globalThis.__t3dGame` ; **seul `@game` peut être importé** : tout autre import,
  `import()` dynamique et ré-export sont refusés avec leur position (`compileScript`).
  Un export refuse l'ensemble si un script ne compile pas.
- Dans l'éditeur : module chargé par URL Blob ; dans un jeu exporté : fichier `game/scripts/
  Scripts/X.js` chargé par `import()`.

### 5.2 Cycle de vie

`onStart(self, game)` (au lancement) ; `onUpdate(self, game, dt)` (chaque image, `dt` en s,
dilaté par `game.timeDilation` et borné) ; `onTriggerEnter/Leave(self, game, other)` ;
`onCollision(self, game, other)` ; `onDestroy(self, game)` ; `onUiAction(self, game, event)`. Une
fonction qui échoue est journalisée (`chemin:ligne:colonne (acteur, fonction) : message`) ; **au
bout de trois échecs (`MAX_FAULTS`) le script est désarmé** et le jeu continue. Une promesse
rejetée compte comme un échec. Entre deux scènes : `onDestroy` de la scène quittée, `onStart` de
la nouvelle ; `game.state` est vidé, `game.saved` persiste.

### 5.3 API offerte

- **`self`** (ActorHandle) : position/rotation(degrés)/échelle (get/set/move/rotate/lookAt),
  `visible`, `setColor`, `material` (fichier de matière porté, paramètres), `hasTag`, `distanceTo`,
  `destroy`, `impulse`, `getVelocity`/`setVelocity`, `walk`, `jump`, `drive`, `fly`, `anim`
  (modèles), `ragdoll`, `props`, et **`self.object`** : l'objet moteur brut.
- **`game`** : `time`, `input` (touches, axes nommés `axis/axis2/button`, contextes de commandes),
  `ui` (texte HUD, messages, interfaces `.ui.json` : open/close/set/get/setVisible), `player`,
  `post`, `state` (partagé, vide à chaque scène), `saved` (JSON persistant dans le navigateur),
  `data` (tables et JSON du dossier `Data`, **lecture seule**, figées), `find/findAll`, `spawn`
  (7 formes), `log`, `emit/on` (bus d'événements), `after`, `sequence`/`playSequence`,
  `effect/spawnEffect`, `sound/playSound/audio`, `surfaceAt`, `streaming`, `restart`,
  `loadScene`, `newGame`, `pause/resume`, `timeDilation`, et **`game.world`, `game.engine`**
  (typés `unknown` dans `game.d.ts`) : accès direct à l'objet monde et au module du moteur.
- Entrées par **actions nommées** (cartes `.input.json`, clavier et manette), pas par touche.
- La référence exacte est `Editor/src/runtime/game.d.ts` (954 lignes).

### 5.4 Isolation

Les scripts tournent **dans le fil principal de la page**, dans le même realm que le moteur : aucun
Worker, aucune sandbox (aucune occurrence de worker/vm/ShadowRealm dans `scripting.ts`,
`sessionScripts.ts`, `compile.ts`). L'« isolation » est (1) la restriction statique des imports,
(2) la garde d'exceptions et le désarmement, (3) la poignée `ActorHandle` qui rend une cible
détruite inerte. Rien n'empêche un script d'utiliser les API du navigateur ni `self.object`
`[inférence de lecture, non testée]`. Les scripts d'un même niveau partagent `game.state`. La
physique, elle, est dans un worker, mais les scripts la lisent via l'objet monde, avec un retard
de `stepDelay` pas lorsqu'un hook `onStep` est posé.

### 5.5 Peut-on brancher un module WebAssembly compilé depuis Rust ?

**Ce qui n'existe pas.** Aucun chargement de WebAssembly par l'éditeur ou son runtime de jeu : la
recherche de `wasm`/`WebAssembly` dans `Editor/src`, `scripts`, `bridge` ne trouve que le
compilateur et les modules internes du moteur. Aucune API `game.*` pour charger un binaire, aucun
ABI de jeu, aucun hôte pour appeler du Rust depuis un hook, aucune sérialisation d'état de
logique, aucun rechargement à chaud de logique compilée. `game.data` ne lit que des JSON. Les
modules WASM du moteur (Jolt, kernels, codec, compilateur) sont internes.

**Ce qui existe et pourrait servir** (à décrire, pas à choisir) :

1. Les hooks de scripts (§5.2) sont du JavaScript appelé à chaque image : un script TypeScript
   mince peut, en principe, appeler des fonctions exportées d'une instance WASM obtenue par
   `fetch` + `WebAssembly.instantiate`, puisque `fetch` et `WebAssembly` ne sont pas filtrés par
   `compileScript` (qui ne refuse que `import`) `[à vérifier : jamais fait, et l'URL de base d'un
   fichier de jeu n'est pas exposée aux scripts ; les fichiers du projet sont copiés sous
   `game/` à l'export, les `.wasm` sont servis avec le bon type MIME par `serve.json`]`.
2. Le SDK `trillion3d` s'utilise **sans l'éditeur** : une page peut appeler `createWorld`,
   `scene.load`, `world.onFrame`, `world.physics.onStep`, et héberger sa propre logique, y compris
   du WASM, sans passer par `createGame`. C'est ce que fait déjà le site d'exemples du moteur
   (215 exemples ; `couverture-exemples.md` §1 : « 119 n'emploient que des fonctions natives »).
3. Le bus d'événements (`game.emit/on`) et les entrées/sorties de `game.state` JSON sont des
   frontières sérialisables.
4. Un jeu exporté se compose d'un `player.js` ; l'éditeur reconstruit ce bundle à chaque requête
   quand ses sources ont changé (`fresh-player.ts`, empreintes d'esbuild). Remplacer ou prolonger
   ce lecteur est possible dans les faits (c'est un fichier du dossier), mais n'est pas une
   fonction prévue ni documentée.

**Ce qui manque (liste d'exigences amont, voir §9)** : un ABI entre un module Rust/WASM et l'API
de jeu ; un mode d'exécution hors fil principal ; la limite mémoire (WASM 32 bits, 4 Gio
adressables, budget 3584 Mio vu pour le compilateur) ; le déterminisme (un pas de logique couplé
au pas de physique de 1/60 s avec 5 pas de retard de lecture) ; la sérialisation de l'état pour
`game.saved` ; le pont de types entre `ActorHandle` et des identifiants Rust ; la gestion d'un
appel `await` (les hooks peuvent être asynchrones, rien ne les attend).

---

## 6. Mode Play et export

### 6.1 Mode Play

`features/play/play.ts` : l'état de l'éditeur dit « un jeu tourne » ; `PlayOverlay` construit le jeu
au-dessus du viewport à partir du niveau **tel qu'il est maintenant, modifications non
enregistrées comprises**. Les autres scènes sont relues depuis leur fichier enregistré. C'est le
même `createGame` que le lecteur exporté (`player.test.ts` compare les deux pour un même projet).
`game.saved` a sa propre sauvegarde (efface : action `play.clearSave`). Pause, ralenti
(`world.clock.timeDilation`, 0,0001 à 20), pendant le chargement l'horloge du monde est arrêtée
(`world.clock.paused`) puis repart quand les `onStart` sont passés. Un sol sans corps physique est
traversé : une ligne du panneau Problèmes le signale avant de jouer (`playerGround.ts`).

### 6.2 Construction d'un jeu exporté

Actions `export.game` (zip `<projet>-web.zip`, téléchargé) et `export.gameToFolder`
(`features/export/actions.ts`, `buildGame.ts`). L'export est **purement l'assemblage de fichiers
déjà produits** : il ne compile pas de modèle (la compilation a lieu à l'import) ; il compile les
scripts TS, et s'arrête avec fichier et ligne si l'un échoue.

Disposition (`features/export/layout.ts`) :

```
index.html            la page : canvas plein écran, calque HUD, chargeur
engine/               le moteur tel que l'éditeur le sert (moins les fichiers des modules éteints)
engine/schema.json    pour qu'un changement de scène applique les réglages moteur
player/player.js      le runtime de jeu (bundle)
game/project.json     le manifeste du projet (copié tel quel ; sans point : certains hébergeurs
                      statiques refusent les fichiers cachés)
game/<chemins projet> tout le contenu du projet (Scenes/, Models/<X>/native/…, Images/…, Audio/…)
game/scripts/Scripts/X.js   chaque script compilé
game/scenes.json, gui.json, controls.json, sequences.json, tables.json, data.json   index des documents par genre
fonts/                polices embarquées des interfaces
README.txt, serve.json, _headers
```

Sont exclus : le manifeste historique `project.json`, les `.d.ts`, la corbeille et les fichiers
cachés de l'éditeur. Les clips d'animation de la bibliothèque nommés par un graphe ou un script
sont copiés (`libraryClipsFor`). Les modules du moteur éteints dans le projet ne sont pas
emportés (liste `modules.json` de la construction du moteur ; si elle est illisible, tout le moteur
part et une note le dit).

### 6.3 Service et lancement dans un navigateur

- Servir le dossier en **HTTP statique** (file:// refusé). Tout hébergeur statique convient
  (GitHub Pages, Netlify, Cloudflare Pages, itch.io « HTML »). Les pages de géométrie sont lues par
  **requêtes Range** : l'hôte doit les honorer `[inférence de §3.2 ; non testée sur ces hôtes]`.
- En-têtes `Cross-Origin-Opener-Policy: same-origin` et `Cross-Origin-Embedder-Policy:
  credentialless` fournis par `serve.json` (pour `npx serve`) et `_headers` (Netlify/Cloudflare) ;
  `.wasm` servi en `application/wasm`. Sans isolation : la physique tourne sur un seul worker.
- Navigateurs : Chrome ou Edge récents, ou Safari 26+ (README exporté). WebGPU obligatoire.
- `index.html` charge `./player/player.js` (module) : le lecteur lit `game/project.json`, la
  scène de départ (ou la scène sauvegardée du visiteur : `resume`), vérifie `navigator.gpu`
  (sinon affiche une erreur dans le chargeur), charge le moteur depuis `engine/` (`loadEngine`),
  construit `createGame` avec les sources de scènes/scripts/documents lues par `fetch`, applique la
  langue du visiteur (15 langues), met la partie en pause quand l'onglet est caché.
- Le jeu exporté retient la scène et le départ courants ; une nouvelle visite reprend là.

### 6.4 Où se fait la compilation des modèles

À l'**import** d'un modèle dans l'éditeur : soit dans la page (compilateur WASM, un job à la fois,
tous les cœurs et jusqu'à 3,5 Go), soit par le pont Node qui lance le binaire natif (`bridge/
compile.ts` : le client envoie les fichiers, le compilateur écrit le cache, la page le rapatrie
dans le projet). Le dossier `native/` est donc déjà dans le projet au moment de l'export.

---

## 7. Ce que le moteur ne fait pas

Source : `Editor/docs/fr/ecarts-moteur.md` (liste vivante des écarts ouverts, une entrée
« Constat / En attendant / À ajouter au moteur / Statut »), les `audit-*.md` (datés, 5-7
novembre 2026, parfois **dépassés par le moteur**), `couverture-exemples.md`.
Rappel de lecture : ces écarts sont ceux d'un éditeur « aussi bon qu'un éditeur de référence » ;
beaucoup concernent l'éditeur, pas ce qu'un export exige. Je ne retiens ci-dessous que ce qui
touche un jeu exporté.

**Contradictions à connaître.** `audit-audio.md` (début novembre) dit « le moteur n'a aucun son » ;
`Motor/docs/sdk/sound.md` décrit aujourd'hui un module `audio` complet (écouteur, atténuation,
occlusion, classes) et `ecarts-moteur.md` dit que l'éditeur joue encore ses sons sur **son propre**
contexte audio (`Editor/src/runtime/audio/`) et que le moteur ne lui sert qu'en lecture. De même
`audit-parite.md` (5 nov.) dit « séquenceur : absent », « UI : absent », alors que
`Motor/docs/sdk/sequencer.md` existe et que `ecarts-moteur.md` parle d'« un Sequencer sur les séquences
du moteur ». Règle de lecture : le moteur du dépôt `Motor/` est plus récent que les audits ; le
commit épinglé par l'éditeur peut être plus ancien `[à vérifier]`.

| Domaine | État constaté |
|---------|---------------|
| **Audio** | Moteur : module Web Audio (écouteur, sons, atténuation, occlusion, classes, volumes, horloge). Éditeur : mixeur propre, atténuations « de l'éditeur de référence » en mètres ; pas de HRTF ; pas de courbe d'atténuation sur mesure ; l'occlusion suit `world.raycast` (ce qui est dessiné), pas le canal de visibilité de la physique ; pause du jeu = contexte audio suspendu. Formats : wav, ogg, mp3, m4a, flac, aac, opus selon le navigateur ; tampon décodé en entier (musique longue lourde). |
| **Animation, personnages** | Moteur : mixeur, graphe (`animation.graph`), fondus, couches, masques d'os, montages, événements de clip, root motion de graphe, déformation GPU, `twoBoneIK` seulement. Manque : **reciblage de clip** (fait dans la page par l'éditeur), compilation d'un **clip sans maillage** (`IMPORT_EMPTY`), aide « squelette », sockets, IK chaînes (FABRIK), blend spaces 2D natifs, `hold`/`lockedBy`/`onFinished`/`timeScale` du graphe (l'éditeur joue ses graphes par **sa propre machine**), première personne « réaliste » (os cachés par vue). |
| **Particules** | Moteur : pools GPU, forces (vent, curl, attracteur, vortex), maillages de forme. Manque : plusieurs émetteurs dans un pool (≈0,08 ms par pool vide passé une douzaine), espace local, maillage de particule pris d'un modèle chargé. |
| **Végétation** | `EXT_mesh_gpu_instancing` et instances, HLOD instancié, `windClip`. Manque : herbe **générée sur GPU** (aujourd'hui sur CPU, cellule par cellule, près de l'œil). Le feuillage peint est un document de l'éditeur. |
| **Terrain** | Existe (`terrain.create`). Manque (côté moteur, lu par l'éditeur le 2d50a600) : LOD et `loadingRange` à l'échelle du nœud, `surfaceAt` borné, impact nommant le terrain, **pas d'éclairage indirect** (géométrie dynamique : ni champ de distance ni triangles tracés), nombre d'échantillons libre, promesse « construit », couches réglables après création, poids de la couche dans `surfaceAt`, hauteur par couche. |
| **Séquenceur** | Moteur : pistes, courbes, lecteur, caméra ciné (`sdk/sequencer.md`). L'éditeur en tire un format `.seq.json` et plusieurs écarts ouverts (profondeur de champ par caméra, post-traitement animé, fondu de caméra, caméra visant une liaison…). |
| **Interface en jeu** | **Aucune dans le moteur** (« aucun texte »). L'éditeur rend ses `.ui.json` (13 widgets, liaisons) en **DOM** au-dessus du canvas (`runtime/ui`, `hud.ts`) : l'interface fait donc partie du lecteur, pas du moteur. |
| **Véhicules** | Voiture seulement. Avion (portance, décrochage), bateau, sous-marin, fusée, propulseurs : **absents** ; l'éditeur fait voler l'avion par un modèle de vol qui lui est propre (`aerodynamics.ts`). |
| **Physique** | Pas de rattrapage au-delà de 4 pas par image : à rythme ×4+ la physique avance moins vite que l'horloge. Un modèle compilé est un sol **statique par défaut** (option `collision: false` par modèle). Pas de destruction, pas de navmesh/pathfinding, pas de foules. |
| **Matériaux** | Pas d'interrupteur statique natif (résolu côté éditeur). Pas d'IBL spéculaire. Paramètres de matériau ignorés d'un matériau de page. Le graphe est en code, pas en MaterialX complet (l'éditeur garde l'état dans un attribut du studio). |
| **Réseau, localisation, sauvegarde** | Pas de réseau. Pas de localisation de jeu. Sauvegarde de scène `toJSON` partielle ; `game.saved` est du JSON dans le stockage du navigateur. |
| **Compilateur** | Pas d'N-API ; seul macOS arm64 construit ; messages en anglais ; progression figée dans une grosse primitive ; défaut de `scope` (slice) mauvais pour un lot. |
| **Rendu** | WebGPU seul ; pas de lancer de rayons matériel ; pas d'IBL spéculaire ; TAA et résolution dynamique par défaut. |
| **Prefabs** | Aucun (une scène Unity est aplatie à la cuisson). |

---

## 8. Correspondance Trillion3D Desktop → Trillion3D

Du côté Trillion3D Desktop, je n'ai lu que `AGENTS.md`, `docs/plan/decisions.md`, `risques.md`, `P7-code-de-jeu.md`,
`docs/regles/04-stack-imposee.md` et `docs/plan/ETAT.md` : le détail des specs (`docs/specs/`)
n'est pas lu. Les lignes « côté Trillion3D Desktop » sont donc génériques `[à vérifier contre les designs
quand ils existent]`. « Sous-ensemble exportable » = ce qui a un équivalent à gauche de « Forme ».

| Domaine | Trillion3D accepte | Sous quelle forme | Sans équivalent |
|---------|--------------------|-------------------|-----------------|
| **Géométrie** | Maillages triangulés indexés, jusqu'à 8 UV, normales, tangentes, couleurs, peaux (4 influences), morph targets, instances | glTF 2.0/GLB (ou FBX, OBJ, USD…) → compilateur → cache `native/`. En code : `geometry.*` primitives, `createBuffer`, splines. Dans un niveau : 7 formes primitives, ou un `model` compilé | **Géométrie virtualisée propre à Trillion3D Desktop** (clusters, formats de pages) : non importable, il faut la **source** triangulée ; points et lignes ignorés ; positions quantifiées (`KHR_mesh_quantization`) refusées ; pas de NURBS/CSG/brosses |
| **Matériaux** | PBR métal-rugosité (`standard`, `physical`), non éclairés, cartoon ; graphe de nœuds du moteur | Champs de `MaterialDesc` + cartes (chemins) ; extensions glTF `KHR_materials_*` ; graphes `.mtlx` (éditeur) → code de graphe du moteur | **Shaders Slang** de Trillion3D Desktop (règle : seule exception « tout en Rust ») : aucun chemin de Slang vers WGSL côté Trillion3D ; matériaux spécialisés (cheveux, eau, œil) seulement par les modèles d'ombrage existants |
| **Textures** | Images listées §3.1, cuites en BC7/ASTC/ETC2, mips auto | Fichiers image du projet, `extras.compression` | Textures virtuelles/streaming propres à Trillion3D Desktop (le moteur a les siennes) ; formats exotiques (HEIC) |
| **Lumières** | directional, point, spot, rect, ambient, hemisphere, probe ; unités physiques (lux, candela, lumen, nit, EV) ; profils IES ; fonctions de lumière ; ombres par lumière | `light` (niveau) ou `SceneLight` v4 (moteur) ; `KHR_lights_punctual` | Lumières de zone non rectangulaires (disque, tube) ; IBL spéculaire par carte HDR ; lumières cuites par UV (lightmaps UV absentes, seule la lightmap volumétrique) |
| **Ombres** | Cartes virtuelles (pool fixe), classiques, contact, translucides | `castShadow`, `castsShadowMaps`, `shadowQuality`, réglages `shadow*` | Ombres lancer de rayons ; réglages d'ombre de Trillion3D Desktop sans équivalent nom pour nom |
| **GI / ciel** | Sondes écran, surface cache, réservoirs, lightmap volumétrique cuite, AO, atmosphère, nuages, brouillard | `settings.sky` par partie, `engine.settings.values`, cuisson `--lightmap-bake` | Lumen-like de Trillion3D Desktop : approximé, pas reproduit ; résultat visuel différent |
| **Physique** | Jolt (WASM) : corps, formes, joints, véhicules (voiture), ragdoll, tissus, personnage, eau | `physics` sur le maillage, `physics.json` cuit, acteurs `constraint` | **Réglages Jolt de Trillion3D Desktop** à reporter nom pour nom ; moteur de physique différent si Trillion3D Desktop n'utilisait pas Jolt (risque R-8 : « bindings Jolt en 0.3 ») ; avions, bateaux ; déterminisme inter-moteurs (voir Q) |
| **Monde / streaming** | Partition en cellules (grilles nommées, priorité, plage de chargement), HLOD, sources de streaming, terrain, feuillage | `partition`, `--partition-grid(s)`, `objectSettings`, `streamingSource`, `world.partition()` | Data layers ; partition avec règles propres à Trillion3D Desktop ; mondes à coordonnées 64 bits `[à vérifier]` ; terrains à plusieurs grains |
| **Audio** | Fichiers wav/ogg/mp3… ; sons placés, atténuations (sphère/capsule/boîte/cône ; 5 courbes), classes (Master/Music/SFX/Voice), volumes de réverbération | `ambientSound`, `audioVolume`, `game.playSound` | Graphes audio/DSP, synthèse, moteur audio natif de Trillion3D Desktop ; HRTF ; courbes sur mesure |
| **Animation** | Clips glTF, graphes `.anim.json` (états, transitions, blend 1D/2D), fondus, montages, root motion « sur place/avec déplacement », ragdoll, banques GPU | glTF `animations` + `extras.events` ; `.anim.json` | Graphe d'animation de Trillion3D Desktop (format propre) ; IK avancé ; retargeting automatique hors reciblage de l'éditeur ; clip seul sans maillage |
| **Interface** | `.ui.json` (13 widgets, liaisons, `onUiAction`), HUD texte/message | Données `.ui.json` rendues en DOM | Toute interface dessinée par code dans le moteur Trillion3D Desktop ; texte 3D dans le moteur |
| **Logique de jeu** | Scripts TypeScript `defineScript`, API `@game`, bus d'événements, séquences | `components[].script` + `Scripts/*.ts` ; `game.*` | **Logique en Rust** : aucun chemin existant ; voir §5.5 |
| **Caméra, post** | perspective/orthographique, ciné, exposition, tone mapping, bloom, DoF, vignette, matériaux de post-traitement | `camera`, `settings.post` | Pile de post de Trillion3D Desktop (upscaling temporel de Trillion3D Desktop : le moteur a sa TAA et sa résolution dynamique) |
| **Cinématiques** | `.seq.json` : pistes, coupes de caméra, événements, audio | `sequencePlayer` | Séquenceur de Trillion3D Desktop, s'il existe |
| **Particules** | `.particles.json` → pools GPU | `particleEffect` | Particules à simulation sur GPU propres à Trillion3D Desktop, collisions |
| **Terrain, végétation** | Heightmap EXR + couches, splines, dispersion, feuillage | `world`, `landscape`, `foliage` | — |
| **Réseau** | rien | — | Tout (P9 réseau de Trillion3D Desktop) : non exportable |
| **Pilotage** | Actions de l'éditeur par MCP ; SDK `trillion3d/llm` ; compilateur en CLI | — | Règle 3 de Trillion3D Desktop (« tout est pilotable » : terminal, MCP, UTCP) : l'UTCP n'existe pas côté Trillion3D |

---

## 9. Ce que Trillion3D Desktop doit prévoir

Pas de solution d'architecture. Chaque exigence se lit : « pour être exportable vers le web via
Trillion3D, un projet Trillion3D Desktop doit… ». Les questions sont pour le design, pas pour moi.

### 9.1 Exigences

**Scène et données**

- **EX-1** … pouvoir énumérer son monde comme un arbre de nœuds : identifiant stable et unique
  (texte), nom, parent, transformation locale (position en mètres, rotation, échelle), visibilité,
  étiquettes. Trillion3D attend une liste plate « parents avant enfants » et des identifiants
  uniques par niveau.
- **EX-2** … déclarer ses unités et son repère (mètres, Y vers le haut, main droite : à confirmer
  contre glTF) et savoir convertir ses rotations vers des Euler en degrés XYZ ou des quaternions.
- **EX-3** … référencer ses assets par des **chemins ou des identifiants stables et résolubles** en
  fichiers sources : un export doit retrouver, pour chaque asset, un fichier dans un format que
  Trillion3D lit (§3.1).
- **EX-4** … conserver, pour chaque maillage exportable, sa **source triangulée** (ou savoir la
  régénérer) : le format interne virtualisé de Trillion3D Desktop n'est pas lisible par Trillion3D, qui exige
  du glTF/GLB (ou FBX/OBJ/USD) et refuse points, lignes et positions quantifiées.
- **EX-5** … décrire un maillage exportable en triangles indexés, au plus 8 jeux d'UV, normales,
  tangentes optionnelles, 4 influences d'os par sommet, morph targets ; un bornage explicite du
  nombre de triangles (le compilateur prend un `triangleBudget` positif en `slice`).
- **EX-6** … exprimer ses matériaux exportables dans le sous-ensemble métal-rugosité (couleur,
  métal, rugosité, émission, opacité/alpha mode, cartes : couleur, normale, rugosité, métal, AO,
  émission ; extensions glTF clearcoat, sheen, transmission, volume, spécularité, iridescence,
  anisotropie, ior, dispersion, bump). Un matériau fait de shaders Slang libres n'est pas
  exportable tel quel ; il doit déclarer un repli.
- **EX-7** … fournir ses textures en formats lisibles (PNG, JPEG, TGA, TIFF, BMP, EXR, HDR, DDS, KTX2,
  WebP, PSD), avec espace colorimétrique connu (couleur sRGB, données linéaires) et
  convention de normal map (espace tangent) connue.
- **EX-8** … décrire ses lumières avec type, couleur linéaire, **intensité dans une unité
  physique déclarée**, portée, demi-angles de cône, drapeau d'ombre, orientation ; Trillion3D
  n'éclaire que par lumières déclarées (pas d'ambiante implicite).
- **EX-9** … décrire sa physique par type de corps (static/dynamic/kinematic), forme (box, sphere,
  capsule, cylinder, compound, heightfield, maillage), masse ou densité, friction, restitution,
  amortissements, canaux de collision, joints (liste §4.4) ; un dynamique n'est pas imbriqué sous
  un autre corps. La description doit rester **indépendante du solveur** (voir Q-10).
- **EX-10** … décrire son streaming de monde en cellules (taille, portée de chargement, priorité,
  grille nommée, objets `spatiallyLoaded`/`hlod`) si l'on veut garder le streaming à l'export.
- **EX-11** … décrire caméras (perspective ou orthographique, FOV, plans), ciel (atmosphère,
  soleil, nuages, brouillard) et post-traitement par paramètres nommés et unités connues.
- **EX-12** … exprimer sons, interfaces, séquences, graphes d'animation et effets comme **des
  données** (fichiers décrits), jamais comme du code de dessin : tout ce qui n'a pas de
  description exportable est perdu ou refusé.

**Logique de jeu**

- **EX-13** … produire la logique de jeu comme un module Rust compilable pour la cible
  `wasm32` (sans threads, sans système de fichiers, sans horloge système, sans dépendances
  natives), appelable depuis un hôte JavaScript.
- **EX-14** … déclarer l'**ensemble des fonctions d'API de jeu** qu'il utilise, afin que l'export
  vérifie que chacune a un équivalent web, et refuse ou signale les autres.
- **EX-15** … avancer par pas de temps fourni par l'hôte (aucune horloge propre, aucun thread
  propre) ; supporter un pas fixe de 1/60 s et des lectures de physique en retard de 5 pas lorsque
  les hooks de pas sont utilisés.
- **EX-16** … sérialiser l'état de logique à persister en données simples (JSON) ; Trillion3D ne
  persiste que du JSON (`game.saved`).
- **EX-17** … exprimer ses entrées par **actions nommées** (axes 1D/2D, boutons), liées aux
  contrôles dans des données, pas par lecture de périphérique.
- **EX-18** … rester dans les budgets web : mémoire WASM 32 bits, budget GPU par défaut
  ≈ 2 Gio, pools de géométrie et de textures à 512 Mio chacun, physique 16 384 corps, 8 ragdolls
  simultanés.

**Export lui-même**

- **EX-19** … produire, à l'export, un **rapport de traduction** : pour chaque élément non traduit
  ou approximé, une ligne (code, élément, cause) ; aucune perte silencieuse (Trillion3D compte déjà
  ses pertes par code : `unsupported`, `*-dropped`, `*-not-imported`).
- **EX-20** … rendre l'export **reproductible et versionné** : il enregistre la version de Trillion3D Desktop,
  celle du pivot, `FORMAT_VERSION`/`LEVEL_VERSION` visés et le commit de Trillion3D utilisé ; même
  entrée + mêmes options = mêmes octets (à l'image de la clé du compilateur).
- **EX-21** … être une action du moteur au sens de la règle 3 (terminal, MCP, UTCP), avec
  progression, annulation et codes d'erreur ; l'export de l'éditeur Trillion3D l'est déjà
  (`export.game`).
- **EX-22** … documenter pour le jeu exporté les contraintes d'hébergement : serveur statique avec
  requêtes Range, en-têtes COOP/COEP pour la physique threadée, `application/wasm`, WebGPU
  obligatoire, navigateurs supportés.
- **EX-23** … porter la licence des assets et du code livrés (Trillion3D copie `THIRD_PARTY_NOTICES`
  et les licences de polices dans l'export) et savoir ce que la licence de Trillion3D impose à un
  jeu commercial (Q-13).
- **EX-24** … posséder des **jeux d'essai** exportables de bout en bout (un niveau, un modèle
  animé, une physique, une logique WASM) pour mesurer l'écart visuel et de comportement natif ↔ web ;
  Trillion3D fournit captures et comparaisons d'images (`sdk/captures-and-image-checks.md`).

### 9.2 Questions pour le design

**Formats pivots**

- **Q-1** Le pivot de géométrie est-il glTF 2.0/GLB (que le compilateur lit, avec ses extensions et
  `extras`) ? Qui écrit les `extras` (`compression`, `events`, paramètres d'objet) et dans quel
  fichier ?
- **Q-2** Le pivot de **scène** : Trillion3D Desktop écrit-il directement un `t3d-level` (version 6) et un
  `.project.json`, ou pilote-t-il l'éditeur Trillion3D par ses actions MCP (`level.addActor`…), ou
  écrit-il un `.t3dworld` (placements seuls, sans lumières ni logique), ou s'appuie-t-il sur le SDK
  seul (`createWorld`, `scene.load`) avec son propre lecteur ? Chaque voie n'exporte pas les mêmes
  fonctions (voir §2, §6).
- **Q-3** Quel est le point d'entrée de l'export : le lecteur de l'éditeur (`player.js`, qui ne
  comprend que le niveau de l'éditeur et son API `@game`) ou un lecteur de Trillion3D Desktop construit sur le
  SDK ? Qui possède ce lecteur, et qui l'héberge ?
- **Q-4** Qui possède le convertisseur : un outil Rust de Trillion3D Desktop, une crate de Trillion3D (le
  compilateur offre `compile(&Options, progress)` en bibliothèque Rust), ou un hôte tiers ?

**Logique de jeu en Rust → WebAssembly**

- **Q-5** Comment le module WASM est-il chargé et appelé dans la page : par un script TypeScript
  mince attaché à un acteur, par le lecteur lui-même, par un point d'extension à créer dans
  Trillion3D ? Quel ABI entre le Rust et l'API de jeu (handles d'acteurs, événements, requêtes
  physiques) ?
- **Q-6** Le même artefact `.wasm` doit-il tourner dans wasmtime côté natif (DEC-016, P7) **et** dans
  le navigateur ? Si oui, quelles fonctions de l'hôte (WASI, horloge, mémoire) sont communes aux
  deux hôtes ?
- **Q-7** Où tourne la logique : fil principal (comme tous les scripts de Trillion3D aujourd'hui,
  budget d'image partagé avec le rendu) ou worker (alors comment lire et écrire la scène, la physique
  étant déjà dans un worker avec 5 pas de retard de lecture) ?
- **Q-8** Hot reload, débogage et traces de pile dans le navigateur : à garder ou à abandonner pour le
  web ? Trillion3D ne désarme un script qu'après trois échecs ; la même politique pour du Rust
  (une panique WASM) ?
- **Q-9** L'état de la logique (sauvegardes, reprise de scène) est-il toujours sérialisable en JSON ?

**Ce qui n'existe pas côté Trillion3D**

- **Q-10** Quelle politique quand une fonction de Trillion3D Desktop n'a pas d'équivalent : refuser l'export,
  dégrader avec rapport, retirer ? Par classe (rendu, physique, audio, interface, logique) ? Faut-il
  une **déclaration de capacités** par projet pour décider avant l'export ?
- **Q-11** Qui comble un écart : on demande l'ajout à Trillion3D (le processus existe côté éditeur :
  `ecarts-moteur.md`, « Constat / En attendant / À ajouter au moteur »), on l'implémente côté
  Trillion3D Desktop (par exemple en convertissant en données), ou on l'exclut du sous-ensemble ?
- **Q-12** Fidélité attendue : un jeu exporté doit-il ressembler au natif (alors, quels écarts
  sont tolérés : GI, ombres, matériaux, anti-aliasing) ou seulement se comporter pareil ? Un
  mesureur d'écart visuel est-il une exigence de P7/P10 ?
- **Q-13** Licence : Trillion3D est PolyForm Noncommercial ; un jeu Trillion3D Desktop exporté vers le web est-il
  concerné ? Comment le mainteneur accorde-t-il et consigne-t-il la licence commerciale ? Le moteur
  Trillion3D est-il redistribué avec le jeu (c'est le cas de l'export de l'éditeur : dossier `engine/`) ?

**Physique, matériaux, audio, interface**

- **Q-14** La physique de Trillion3D Desktop est-elle Jolt (R-8 parle de bindings Jolt 0.3) ? Dans ce cas les
  paramètres sont-ils portables nom pour nom ? Faut-il **cuire** les colliders à l'export
  (le format `physics.json` n'est lisible que par le commit Jolt qui l'a écrit : `JOLT_COMMIT`) ou
  livrer des descriptions de formes et laisser Trillion3D cuire ? Le déterminisme natif ↔ web est-il
  exigé ?
- **Q-15** Les matériaux : se limiter à un sous-ensemble PBR exportable, ou traduire des graphes de
  matériaux Trillion3D Desktop vers le graphe de Trillion3D (qui accepte une traduction fournie par l'hôte :
  `materials.<nom>.graph` dans le job du compilateur) ? Quel est le format de matériau pivot
  (champs glTF, `.mtlx`) ?
- **Q-16** L'audio : l'export cible-t-il le module `audio` du moteur ou le mixeur de l'éditeur (deux
  chemins aujourd'hui, `ecarts-moteur.md` « Le son ») ?
- **Q-17** L'interface de jeu de Trillion3D Desktop est-elle décrite par données (le format `.ui.json` d'ADS
  rendu en DOM) ou dessinée par code ? Le moteur n'a pas d'interface propre.

**Cuisine, versions, environnement**

- **Q-18** Où et quand se compile un modèle : au cook natif de Trillion3D Desktop (appel direct du binaire ou de
  la crate), à l'export, ou dans le navigateur de l'éditeur (WASM) ? Comment partager le cache
  adressé par contenu entre les deux projets ?
- **Q-19** Quelle version de Trillion3D l'export vise-t-il (commit épinglé à la manière de l'éditeur ?),
  et qui met à jour les constantes (`FORMAT_VERSION` 11, `LEVEL_VERSION` 6, `SCENE_TABLES_VERSION` 12…)
  quand elles changent ? Un export garde-t-il l'engine copié ou l'adresse d'un CDN (`trillion3d/module`) ?
- **Q-20** L'export est-il à sens unique, ou faut-il pouvoir rouvrir le niveau exporté dans l'éditeur
  Trillion3D et rapatrier les modifications ?
- **Q-21** Le réseau (P9) et les parties du monde propres à Trillion3D Desktop (coordonnées, partition) sont-ils
  explicitement hors périmètre exportable ?

---

## 10. Limites de l'étude et sources lues

### 10.1 Limites

- **Version.** J'ai lu le dépôt `Motor/` tel qu'il est le 2026-11-16 et `Editor/` en cours de
  développement ; l'éditeur épingle le moteur au commit `ddd6f045…`. Je n'ai pas comparé ce commit
  à l'état de `Motor/` (aucune commande git). Les écarts entre les audits (début novembre) et le
  moteur actuel sont signalés en §7 ; d'autres peuvent exister `[à vérifier]`.
- **Pas exécuté.** Rien n'a été lancé : ni compilateur, ni éditeur, ni export. Les affirmations
  sur le comportement viennent de la documentation et du code lu, pas de tests.
- **Trillion3D Desktop.** Les designs n'existent pas encore ; la correspondance du §8 est écrite à partir des
  décisions et de `AGENTS.md` seulement.
- **Non lu ou lu en partie :** `PHYSICS.md` (lu : monde, corps, budgets ; non lu : canaux, joints
  en détail, véhicules, ragdolls, corps mous, personnage) ; `RESIDENCY.md`, `MATHS.md`,
  `AUDIT-PERF.md`, `TESTS.md` (non lus, ou seulement l'en-tête) ; `docs/engine/` hors `physics`,
  `particles`, `gltf-export`, `loading-a-model`, `material-surfaces` ; `docs/compiler/hlod*`,
  `ragdoll`, `distance-fields`, `ray-tracing`, `volumetric-lightmap` (non lus) ; `docs/sdk/` hors
  les pages listées en 10.2 ; `bench/`, `tests/`, les sources Rust du compilateur (lues seulement par
  recherche de motifs pour la liste d'extensions glTF) ; `Editor/src/model/{world,foliage,landscape,
  sequence,particleSystem,pawn,gameMode}.ts` (en-têtes seulement), `levelUpgrade.ts` (chaîne de
  version seulement) ; `Editor/docs/fr/{guide,bibliotheque,regles-panneaux,dependances,audit-iso,
  audit-details,audit-vue-organiseur,couverture-exemples}.md` (en-têtes ou extraits) ;
  `audit-paysage`, `audit-vegetation`, `audit-materiaux`, `audit-performances` (début seulement).
- **Hypothèses non testées :** qu'un script puisse charger du WASM par `fetch` ; que l'hébergeur
  statique choisi honore les requêtes Range ; que `fov` soit vertical ; que la main du repère soit
  celle de glTF ; que les scripts n'aient aucune barrière d'exécution autre que leurs imports.
- **Licence de Trillion3D** : lue dans les README, pas dans `LICENSE` ni `THIRD_PARTY_NOTICES.md`.

### 10.2 Sources lues

**Trillion3D-Motor (documentation et code)**

1. `Motor/README.md` — présentation, limites actuelles, licence.
2. `Motor/AGENTS.md` — but, règles de travail du dépôt, langage (TypeScript ; Rust où un gain est mesuré).
3. `Motor/packages/README.md` — architecture des paquets, hôtes, travail de release restant.
4. `Motor/docs/README.md`, `FORMAT.md`, `COMPILER.md`, `SDK.md`, `ENGINE.md`, `SHADOWS.md` — index des sections.
5. `Motor/docs/format/the-version-rule.md` — règle de version et contrôle CI.
6. `Motor/docs/format/layout.md`, `pointer.md` — dossier de cache et pointeur.
7. `Motor/docs/format/clustersjson.md` — colonnes, DAG, pages de streaming.
8. `Motor/docs/format/pages.md` (début) — pages `WGP3` disque/résident.
9. `Motor/docs/format/textures.md` — familles de blocs, stockages nommés.
10. `Motor/docs/format/lightsjson.md`, `physicsjson-cooked-colliders.md`, `animation-banksbin.md` — produits annexes.
11. `Motor/docs/format/prepared-scene-tables.md` (début), `source-files.md`, `source-gltf.md`.
12. `Motor/docs/compiler/input-formats.md` — formats, monde `.t3dworld`, extensions glTF.
13. `Motor/docs/compiler/invocation.md`, `the-pointer.md`, `reusing-a-compiled-folder.md`.
14. `Motor/docs/compiler/in-a-browser.md`, `using-it-from-any-other-host.md`, `internals.md` (début).
15. `Motor/docs/sdk/create-a-world.md`, `entry-points.md`, `families.md`, `principles.md`, `loop.md`.
16. `Motor/docs/sdk/memory-budgets.md`, `modules.md`, `installation-and-environment-api.md`, `what-draws.md`.
17. `Motor/docs/sdk/lights.md`, `lights/declared-lights.md`, `scene-hierarchy-foundation.md`, `page-materials.md`.
18. `Motor/docs/sdk/sound.md`, `terrain.md`, `sequencer.md`, `animation-graph.md` (débuts).
19. `Motor/docs/sdk/material-graph/making-a-graph.md`, `outputs-and-types.md`.
20. `Motor/docs/sdk/canvas-camera-and-teardown/render-scale-and-frame-rate.md`, `picking-moving-and-saving.md` (début).
21. `Motor/docs/engine/physics.md`, `particles.md`, `gltf-export.md`, `loading-a-model.md`, `material-surfaces.md` (débuts).
22. `Motor/docs/PHYSICS.md` — monde, corps, budgets, tables.
23. `Motor/docs/RESIDENCY.md` (début), `shadows/pages-and-the-pool.md`, `shadows/memory.md`.
24. `Motor/packages/asset-compiler-rust/Cargo.toml` et recherche de motifs d'extensions glTF dans `src/`.

**Trillion3D-Editor**

25. `Editor/README.md`, `AGENTS.md`, `package.json` — rôle, règles, commit moteur épinglé.
26. `Editor/src/model/level.ts` — le document de niveau (lu en entier).
27. `Editor/src/model/project.ts`, `compiledModel.ts`, `hierarchy.ts` — projet, modèles compilés, arbre.
28. `Editor/src/model/levelUpgrade.ts` (chaîne de version), `world.ts`, `sound.ts`, `gameMode.ts`, `pawn.ts`, `sequence.ts`, `particleSystem.ts` (en-têtes).
29. `Editor/src/shared/domain/folderRole.ts` — rôles de dossiers.
30. `Editor/src/project/references.ts` (début) — index de références.
31. `Editor/src/runtime/scripting.ts`, `compile.ts`, `contract.ts`, `sessionScripts.ts` (début) — exécution des scripts.
32. `Editor/src/runtime/player.ts`, `build.ts` (début), `game.d.ts` (extraits), `hud.ts`, `ui/` (début), `gameStreaming.ts` (début).
33. `Editor/src/features/export/buildGame.ts`, `layout.ts`, `page.ts`, `actions.ts` — export.
34. `Editor/src/features/play/play.ts` (début), `features/compile/jobs.ts` (début), `bridge/compile.ts` (début).
35. `Editor/docs/fr/scripts.md` — API de script, cycle de vie, erreurs.
36. `Editor/docs/fr/ecarts-moteur.md` — écarts ouverts du moteur.
37. `Editor/docs/fr/architecture.md` (principe, moteur, jeu, interfaces).
38. `Editor/docs/fr/mcp.md` (début), `guide.md` (recherche des mentions d'export).
39. `Editor/docs/fr/audit-audio.md`, `audit-personnages.md`, `audit-particules.md`, `audit-sequencer.md` (débuts et tableaux).
40. `Editor/docs/fr/audit-paysage.md`, `audit-vegetation.md`, `audit-materiaux.md`, `audit-performances.md` (débuts).
41. `Editor/docs/fr/audit-parite.md` (§3), `couverture-exemples.md` (§1), `audit-contenu-outils.md`, `audit-details.md`, `audit-vue-organiseur.md`, `audit-iso.md` (en-têtes).

**Trillion3D Desktop (contexte)**

42. `AGENTS.md` de ce dépôt, `docs/plan/ETAT.md`, `decisions.md`, `risques.md`, `P7-code-de-jeu.md`, `docs/regles/04-stack-imposee.md`, `docs/00-brief.md` (extraits sur WASM et wasmtime).
