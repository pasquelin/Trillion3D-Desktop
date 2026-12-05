# Trillion3D : ce que l'export web d'un jeu Trillion3D Desktop rencontre

> **Notions, pas plafond (DEC-057).** Cette étude décrit Trillion3D, la cible de l'export web. Le moteur natif n'est pas tenu par elle : il vise plus haut, et on ne bride qu'à l'export. Les exigences `EX-#` sont des propositions de l'agent lecteur, à peser dans les designs (`docs/regles/11-trillion3d.md`).

> Référence d'étude, lecture seule de Trillion3D. Rédigée pour l'architecte de Trillion3D Desktop, qui n'a
> pas à ouvrir Trillion3D. Les deux projets appartiennent au même mainteneur : les noms de
> fichiers, de formats et de types de Trillion3D sont cités tels quels.
> Dernière lecture : 2026-11-16 ; complétée le 2026-12-05 (schémas champ par champ, fichiers de tables, exemple complet : §2.6 à 2.8, §3.5). Trillion3D bouge vite : les numéros de version cités sont ceux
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
| `model` | Un modèle **compilé** : `source` = chemin projet du `manifest.json` du cache ; `animation?` (mode asset/graph, clip, boucle, vitesse, notifies) ; `animator?` (graphe `.anim.json` + corps) ; `ragdoll?` ; `ragdollAsset?` (nom lu le 2026-12-05 ; l'ancien nom de ce champ était `physicsAsset`) |
| `light` | `light` ∈ directional, point, spot, rectArea, ambient, hemisphere ; `color`, `intensity`, `distance?`, `angle?`/`innerAngle?` (demi-angles, degrés), `castShadow`, `lightPattern?` (nom lu le 2026-12-05, ancien `lightFunction`), `lightPatternScale?`, `iesProfile?`, `sourceTexture?` |
| `camera` | `fov` 10-150, `main`, `projection` perspective/orthographic, `near`, `far`, `zoom`, `overscan`, `constrainAspectRatio`/`aspectRatio`, `postProcess?`, `cine?` (objectif ciné : focale, mise au point, suivi d'acteur) |
| `group`, `bone` | Nœud vide ; os de squelette d'un modèle ouvert comme scène |
| `trigger` | Volume invisible (box/sphere/capsule), `changeScene?` ; prévient les scripts quand le joueur entre/sort |
| `constraint` | Joint physique entre deux acteurs `mesh` (ou un et le monde) : fixed, point, hinge, slider, distance, cone, swingTwist, sixDof ; limites, ressort, moteur, seuils de rupture |
| `playerStart`, `armCamera`, `bodyCapsule` | Point de départ et corps du joueur (noms lus le 2026-12-05 ; l'acteur `armCamera` s'appelait `springArm`) : repère de départ (étiquette `label`), bras de caméra, capsule de collision (champs « personnage » du moteur dans `character`) |
| `cameraRail`, `cameraCrane` | Rigs de caméra (éditeur seulement pour le dessin ; pilotés par séquences) |
| `particleEffect` | Joue un système `*.particles.json` ; paramètres utilisateur |
| `ambientSound`, `audioVolume` | Son placé (fichier audio, atténuation, classe) ; volume de réverbération |
| `sequencePlayer` | Joue une séquence `.seq.json` (quand, boucle, vitesse, blocage des contrôles, fin) |

**Provenance du vocabulaire.** Les noms d'acteurs `playerStart`, `springArm`, le réglage `killZ`, le mot « pion » (Pawn), les modèles d'ombrage `preintegratedSkin`, `twoSidedFoliage`, `subsurfaceProfile`, `eye`, les « Layer Infos » du paysage, les « notifies » et les « montages » d'animation sont des noms que Trillion3D tient d'Unreal Engine, d'après ma connaissance des noms publics d'Unreal ; le source lu ne le dit pas lui-même (origine à établir pour chacun), et Trillion3D est en train de renommer ce vocabulaire. Ce sont les noms de la **cible** : l'export les produit, Trillion3D Desktop ne les adopte pas (DEC-018, DEC-060, T3D-10). Voir la section « Ce qui vient d'Unreal ».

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

Même esprit (JSON versionné, `format` + `version`) : `.avatar.json` (`trillion3d-avatar`, version 3, liste d'acteurs ; l'ancienne extension `.pawn.json` est encore lue), `.seq.json` (`trillion3d.levelSequence`, version 2, temps en microsecondes),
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

### 2.6 Les blocs du niveau, champ par champ (lecture du 2026-12-05)

Lu dans `Editor/src/model/level.ts`, `world.ts`, `foliage.ts`, `landscape.ts`, `hlodLayer.ts` et `Motor/docs/compiler/the-partitions-grids.md`, `hlod/the-two-forms.md`. « Obligatoire » = le schéma ne le déclare ni facultatif ni muni d'un défaut. Les nombres sont en mètres, les angles en degrés, sauf mention.

**Le niveau (racine).** Obligatoires : `format` (le texte `t3d-level`), `version` (1, 2, 3, 4 ou 6 ; la 5 est montée avant lecture, §2.1), `id`, `name`, `settings`, `actors`. Facultatifs : `partition`, `editorCamera` (`position`, `target`), `bookmarks` (jusqu'à dix, `slot` 0 à 9, `position`, `target`), `world`, `foliage`, `landscape`. Un niveau refusé l'est avec une raison lisible ; un niveau ancien est monté avant la validation (§2.5).

**Réglages (`settings`).** Obligatoires : `sky` (booléen, ou objet dont les cinq parties `atmosphere`, `sun`, `skyLight`, `heightFog`, `clouds` valent chacune vrai, faux ou un objet de champs moteur ; une partie non nommée est allumée), `background` (`#rrggbb`), `gravity` (m/s², selon −Y), `killZ`, `player` (objet obligatoire dont tous les champs sont facultatifs). Facultatifs : `skybox` (chemin projet ou nul), `skyAside`, `engine` (`values`, `quality` avec `preset`, `groups`, `resolution` ; `physics`), `post`, `gui` (liste de chemins `.ui.json` ; absente = celle du projet, vide = aucune), `controls` (chemin `.input.json` ; absent = celui du projet, nul = touches intégrées).
- `player` : `mode` (`firstPerson`, `thirdPerson`, `topDown`, `vehicle`, `aircraft` ; absent = celui du projet, sinon `firstPerson`), `character` (champs « personnage » du moteur, par leurs noms, en radians pour un angle), `turnSpeed` (degrés par seconde), `camera` (véhicule ou avion : `distance`, `height` obligatoires, `pitch` −89 à 89, `lag`, `collision`), `avatar` (acteur conduit ou volé), `start` (étiquette du départ).
- `post` : `exposure` (nombre positif ou `auto`), `toneMapping` (`none`, `filmic`), `vignette` (≥ 0), `sharpness` (0 à 10), `bloom` et `depthOfField` (champs moteur), `materials` (liste de `{ path, weight }`, poids dans ]0, 1], 1 par défaut).
- Valeurs de départ d'un niveau neuf dans l'éditeur : ciel allumé, fond `#33363b`, gravité 9,81, `killZ` −30, `player` vide (tout vient du projet).

**Acteurs : ce qui est obligatoire, par espèce.** Commun à tous (obligatoire) : `id` (texte non vide, unique), `name`, `parentId` (texte ou nul), `transform` (`position`, `rotation`, `scale` : trois nombres chacun), `visible`, `tags`, `components`. Commun (facultatif) : `engine` (`object`, `material`, `light`, `physics`, `vehicle` : des champs moteur par nom), `partition` (règle HLOD/streaming de l'acteur). Les 17 espèces :

| `kind` | Obligatoires en plus | Facultatifs notables |
|---|---|---|
| `mesh` | `shape`, `size` (dictionnaire de dimensions nommées), `material` (`color`, `roughness`, `metalness` obligatoires), `castShadow`, `physics` | `materialFile`, `geometry`, `materialShare`, `mass` (> 0), `aircraft` (`maxThrust` 12 000 N, `wingArea` 16 m², `stallAngle` 15°, `agility` 1, `drag` 0,04 : défauts de l'avion léger), `skin` (`joints`, `inverseBind` : seize nombres par os, par colonnes) |
| `light` | `light`, `color`, `intensity` (≥ 0), `castShadow` | `distance` (0 = infini), `angle` (1 à 89), `innerAngle` (0 à 89 ; absent = 0,6 de `angle`), `lightPattern`, `lightPatternScale` (10,24 m par défaut), `iesProfile` (`.ies`), `sourceTexture` |
| `camera` | `fov` (10 à 150), `main` | `projection`, `orthoHeight` (10 m), `near` (0,1), `far`, `zoom`, `overscan` (0 à 1), `constrainAspectRatio`, `aspectRatio` (1,778), `postProcess`, `postProcessWeight` (1), `cine` (objectif ciné : focale en mm, ouverture, distance de mise au point, capteur…), `focusActor`, `focusOffset`, `focusSmoothing`, `focusPlane` (aide d'éditeur seulement) |
| `group`, `bone` | — | — |
| `armCamera` | — | `character` (`armLength`, `armOffset`, `armInheritPitch`, `armLag`…) |
| `cameraRail` | `points` (au moins 2, trois nombres chacun), `mountPosition` (0 à 1) | `lockOrientation` ; dessiné par l'éditeur seulement |
| `cameraCrane` | `armLength` (5 m sur une nouvelle grue), `armPitch`, `armYaw` | `lockMountPitch`, `lockMountYaw` ; dessiné par l'éditeur seulement |
| `bodyCapsule` | — | `character` (`capsuleHeight`, `capsuleRadius`) |
| `playerStart` | — | `label` |
| `trigger` | `extent` (demi-dimensions) | `shape` (`box`, `sphere`, `capsule`), `radius` (1), `halfHeight` (1), `changeScene` (`scene` obligatoire, `start`) |
| `constraint` | `joint` (`fixed`, `point`, `hinge`, `slider`, `distance`, `cone`, `swingTwist`, `sixDof`), `actorA` | `actorB` (absent = le monde), `limitMin`, `limitMax`, `swing` (0 à 180), `axes` (`locked` par défaut, ou `free`), `springFrequency`, `springDamping` (0 à 1), `motor` (`none`, `velocity`, `position`), `motorTarget`, `motorMaxForce`, `breakForce`, `breakTorque` |
| `model` | `source` | `animation` (`mode` obligatoire : `asset` ou `graph` ; `clip`, `loop` vrai par défaut, `playing` vrai, `playRate`, `start`, `notifies` de `{ clip, at, name }`), `animator` (`graph` et `body` obligatoires), `ragdoll`, `ragdollAsset` |
| `particleEffect` | `system` | `autoActivate` (vrai), `parameters` (nombre, trois nombres ou couleur, par nom) |
| `ambientSound` | `sound` | `autoActivate`, `loop` (vrai), `volume` (0 à 4), `pitch` (0,125 à 4), `startTime`, `fadeIn`, `group` (`music`, `sfx`, `voice`), `attenuation` |
| `audioVolume` | `extent` | `priority`, `enabled`, `reverb`, `ambientZone` |
| `sequencePlayer` | — | `sequence`, `when` (`start`, `trigger`, `event`, `script`), `trigger`, `event`, `loop`, `playRate` (≤ 16), `pauseAtEnd`, `lockControls`, `hidePlayer`, `hideHud`, `carryOver`, `skipKey`, `atEnd` (`nothing`, `openScene`, `playSequence`), `endScene`, `endSequence`, `bindings` |

Constats : un champ moteur écrit par nom peut figurer dans `engine`, `character`, `cine`, `postProcess`, `ragdoll`, `partition` : le niveau contient donc des champs que le schéma ne détaille pas. Depuis la lecture du 2026-11-16, Trillion3D a **terminé en code le renommage de son vocabulaire** : un fichier ancien est lu sous les anciens noms puis réécrit sous les nouveaux, à la lecture, par le schéma, sans toucher à ce que l'utilisateur a écrit (props de script, lignes de table) ; la table des anciens et nouveaux noms du moteur compte environ mille entrées (`Motor/packages/sdk-core/src/contracts/renamedNames.ts`, lue par l'éditeur). `springArm` est devenu `armCamera`, `lightFunction` `lightPattern`, `physicsAsset` `ragdollAsset`, le « pion » `avatar` (fichier `.avatar.json`). Pour l'export : **la table de correspondance se construit sur ces noms-là**, pas sur ceux de la première lecture.

**Matériau d'un acteur (`MaterialDesc`).** Obligatoires : `color`, `roughness` (0 à 1), `metalness` (0 à 1). Tous les autres sont facultatifs : `kind`, `emissive`, `emissiveIntensity`, `opacity`, six cartes (`map`, `normalMap`, `roughnessMap`, `metalnessMap`, `aoMap`, `emissiveMap`), `tilesPerMetre` (0,05 à 20), `uvMode`, `uvOffsetU`, `uvOffsetV`, `uvRotation` (−360 à 360), `shininess`, les champs `physical` (`transmission`, `ior`, `thickness`, `clearcoat`, `clearcoatRoughness`, `sheen`, `sheenColor`, `sheenRoughness`, `specularIntensity` et leurs six cartes), `shadingModel`, `subsurfaceColor`, `subsurfaceOpacity`, `irisMask`, `irisDistance`, `wireframe`, `flatShading`. Sans `uvMode` : étirement, sauf si `tilesPerMetre` est posé, alors répétition.

#### 2.6.1 `world` : terrains et dispersions

`world.layers` est une liste ordonnée de couches de deux espèces. La forme est celle de l'application de bureau d'AI Desktop Studio, à une différence près : un `assetId` est ici un chemin projet. Une référence de fichier est `{ assetId }`.

**Couche `relief` (un terrain).** Obligatoires : `kind`, `id`, `name`, `enabled`, `locked` (`sculpt`, `placement`, booléens), `heightmap` (fichier OpenEXR flottant 32 bits, premier canal), `origin` (`x`, `z` : coin minimal), `size` (`x`, `z` strictement positifs), `elevation` (`min`, `max` : les hauteurs monde de l'échantillon 0 et 1), `grain` (échantillons par côté de morceau, entier ≥ 1 ; 64 ou 128 d'après le commentaire), `edits`, `groundMaterials` (au plus quatre), `groundWeights` (image PNG RGBA des poids, ou nul = un seul matériau). Plusieurs reliefs sont des zones distinctes, jamais mélangées ; le premier l'emporte là où deux se recouvrent.
- Une couche de retouche (`edits[]`) : `id`, `name`, `enabled`, `locked`, `alpha` (poids signé : 1 = les deltas tels quels, négatif soustrait), `sculpt` facultatif (`chunks` : liste de `{ column, row, payload }`), `mask` facultatif.
- `payload` : base64 de flottants 32 bits, jamais de flottants JSON. Premier octet : 0 = creux (nombre `n` sur quatre octets, puis `n` paires indice-valeur sur huit octets), 1 = dense (les flottants à la suite) ; chaîne vide = rien. Les morceaux manquants valent zéro. L'ordre exact des échantillons dans un morceau dense `[à vérifier : disposition de morceau, non lue]`.
- Masque : `painted` (`weights` : mêmes morceaux), `height` (`min`, `max`) ou `slope` (`min`, `max`). Absent = 1 partout.
- Matériau de sol : `albedo` (fichier), `normal` (fichier ou nul), `channel` (`r`, `g`, `b`, `a` : le canal des poids qui le dose).

**Couche `scatter` (dispersion de props).** Obligatoires : `kind`, `id`, `name`, `enabled`, `locked`, `category` (`props` ou `grass`), `collision` (vrai ou faux pour `props` ; toujours faux pour `grass`), `assets` (liste de `{ assetId` = le `manifest.json` d'un modèle compilé, `weight` ≥ 0 `}`), `seed`, `rules`, `followRelief` (`none`, `brush`, `layer`), `origin`, `size`, `grain`. Facultatif : `mask`. Règles : `density` (points acceptés par m² avant espacement), `spacing`, `minScale`, `maxScale`, `randomRotation`, `randomTilt` (degrés), `slopeAlign` (0 = vertical monde, 100 = normale du terrain), `altitudeMin`, `altitudeMax`, `slopeMin`, `slopeMax` ; facultatifs `waterDistance`, `roadDistance`. Les instances ne sont **pas stockées** : elles se régénèrent depuis la graine et les règles `[à vérifier : générateur non lu]`.

#### 2.6.2 `foliage` : feuillage peint et procédural

`foliage` : `types` (obligatoire), `volumes` (obligatoire), `grass` (facultatif), `blockingVolumes` (facultatif). La densité s'exprime pour 10 m × 10 m. Rangée à côté de `world`, que l'application de bureau d'AI Desktop Studio ignore.

- **Type de feuillage** : `id`, `name`, `enabled`, `locked`, `mesh` (le `manifest.json` d'un modèle compilé ; vide = rien n'est posé), `asset` facultatif (un fichier `.foliage.json` qui porte les réglages partagés), `painting`, `placement`, `instance`, `procedural`, `instances`.
  - `painting` : `density` (≥ 0), `radius` (distance minimale entre deux instances), `scaling` (`uniform`, `free`, `lockXY`, `lockXZ`, `lockYZ`), `scaleX`, `scaleY`, `scaleZ` (`min`, `max`), `densityAdjustmentFactor` (défaut 1, 0 à 1000).
  - `placement` : `zOffset` (intervalle), `alignToNormal`, `alignMaxAngle` (0 = sans limite), `randomYaw`, `randomPitchAngle`, `groundSlopeAngle` (intervalle), `height` (intervalle), `landscapeLayers` et `exclusionLandscapeLayers` (listes de canaux), `minimumLayerWeight`, `collisionWithWorld` (faux), `collisionScale` (0,9 par axe), `averageNormal` (faux), `averageNormalSingleComponent` (vrai), `averageNormalSampleCount` (10).
  - `instance` : `cullDistance` (intervalle : où l'on éclaircit, où l'on n'en dessine plus ; 0 = jamais), `enableDensityScaling` (faux).
  - `procedural` : `collisionRadius`, `shadeRadius`, `numSteps` (0 à 100), `initialSeedDensity`, `averageSpreadDistance`, `spreadVariance`, `seedsPerStep`, `distributionSeed`, `maxInitialSeedOffset`, `canGrowInShade`, `spawnsInShade`, `maxInitialAge`, `maxAge`, `overlapPriority`, `proceduralScale`, `scaleCurve` (au moins deux points `{ t, value }` ; défaut de (0, 0) à (1, 1)), `densityFalloff` (`useCurve`, `curve` ; défaut éteint).
  - `instances.chunks` : une cellule de **32 m** de côté par morceau (`column`, `row`, `payload` en base64). Chaque instance occupe **11 flottants 32 bits** : position (3), rotation (3, radians, ordre XYZ), échelle (3), décalage en Z, étiquette du volume (0 = peint).
- **Volume procédural** : `id`, `name`, `tag` (entier ≥ 1, unique), `origin`, `size`, `seed`, `tileSize`, `types` (identifiants), `surfaces` (`landscape`, `staticMesh`). Ce qu'il place est rangé avec les instances des types, marqué de son `tag`.
- **Volume bloquant** : `id`, `name`, `origin`, `size`, `volume` (le volume procédural bloqué, ou nul = tous), `densityFalloff`.
- **Herbe (`grass`)** : `id`, `name`, `enabled`, `layer` (canal de peinture), `varieties`, `enableDensityScaling` (vrai). Une variété : `mesh`, `density`, `useGrid`, `placementJitter` (0 à 1), `cullDistance`, `scaling`, `scaleX`, `scaleY`, `scaleZ`, `randomRotation`, `alignToSurface`. L'herbe est **régénérée près de l'œil, jamais stockée**.

#### 2.6.3 `landscape` : routes, rivières et propriétés des couches de peinture

Trois listes, chacune facultative et vide par défaut.
- `splines` : `id`, `name`, `terrainId`, `points` (chacun : `x`, `z`, `y`, `width` ≥ 0,1 = largeur totale, `sideFalloff` ≥ 0), `endFalloff` (≥ 0 ; 20 m par défaut dans l'éditeur), `raise`, `lower` (booléens), `paint` (un canal ou nul). Un point neuf : largeur 20, fondu latéral 10.
- `splineEdits` : `{ terrainId, editId }` : la couche de retouche réservée aux splines de ce terrain.
- `layerInfos` : `terrainId`, `channel`, `physicalMaterial` (nom, vide = aucun), `hardness` (0 à 1), `minimumWeight` (0 à 1), puis avec défauts : `blend` (`weight`, `height`, `alpha` ; défaut `weight`), `friction` (0,7), `restitution` (0), `rubber` (1), `print` (0). C'est ce que le jeu lit sous les pieds.

#### 2.6.4 `partition` du niveau, fichiers de couche HLOD et règles d'objet

- Le bloc `partition` du niveau est un dictionnaire libre de champs du compilateur, sans schéma strict côté éditeur. Il porte `hlod` et `partitionGrid` ou `partitionGrids` ; les noms et les défauts sont ceux du compilateur.
- **`partitionGrid`** : `cellSize` (défaut 128 m), `loadingRange` (256 m), `priority` (0), `origin` (`[x, z]`, ou `[x, y, z]` en `hashSet`), `blockOnSlowStreaming` (faux), `streamBounds` (`content`, `cell`, `clipped` ; défaut `clipped`), `flat` (vrai), `hlodGrids`, `hlodLayers`, `hlodLayerGrids`, et pour le schéma `spatialHash` : `nestedLevels` (faux), `pullCoarser` (faux), `smallByCentre` (vrai). `partitionGrid: false` coupe le streaming. Le schéma de partition (`partitionScheme`) vaut `hashSet` par défaut. **`partitionGrids`** : liste de grilles, chacune avec un `name` (obligatoire sauf pour la première ; pas de `:` ni de `.`) ; la première est la grille par défaut ; un objet choisit la sienne par `runtimeGrid`.
- **`hlod`** : forme simple `{ levels }` (1 à 256, défaut 4 : le niveau 0 `instanced`, les autres `merge` ; `default` ; `assign`), ou forme experte `{ layers: [ { name, builder, parent, cellSize, loadingRange, spatiallyLoaded, … } ], default }`. Les cases de la forme simple sont écrites par le compilateur sous la forme experte, et la clé de cache suit la forme experte. Constructeurs : `instanced`, `merge`, `simplify`, `approximate`, `voxel`.
- **Fichier de couche `.hlod.json`** : `format` (`trillion3d.hlodLayer`), `version` (1), `builder` (obligatoire), `parent` (chemin d'un autre fichier de couche), puis tous les autres champs sont ceux d'une couche du compilateur (ex. `lodSelection`, `mergeMaterials`, `textureSizing`, `allowDoubleSided`, `maps`). Un chemin qui ne mène à aucun fichier est un lien cassé, pas un refus du tout.
- **Règles d'objet de l'acteur** (`partition` d'un acteur, noms du compilateur) : `spatiallyLoaded` (vrai), `drawDistance` (faux, ou `{ min, max, perInstance }`, valeurs ≥ 0), `runtimeGrid`, `farField` (faux), `hlodInclude` (vrai), `hlodInstance` (faux), `hlodLayer` (nom de la couche), et `skinnedInstance` (`clip`, `looping`, `playRate`, `position`, `boundsScale`, `animationMinScreenSize`, `mobility` : `movable` par défaut).
- Le niveau n'est **pas** passé tel quel au compilateur : un modèle compilé est un cache (§3). Nommer un schéma ou une grille change la clé de cache.

### 2.7 Les autres documents du projet, champ par champ

Lus dans `Editor/src/model/{project,avatar,sequence,dataTable,gameMode}.ts`, `Editor/src/shared/domain/{inputMap,animationGraph,ui,uiSchema}.ts`, `Editor/src/runtime/inputMap.ts`. Un exemple de chacun a été passé dans le lecteur de l'éditeur le 2026-12-05 et accepté (§2.8).

- **`.project.json`** : `format` (`t3d-project`), `version` (1), `id`, `name` (non vide), `description`, `startLevel`, `created` (nombre), `template` obligatoires ; `game`, `engine`, `compiler`, `editor` (`autosaveSeconds`, `startLevel`), `audio`, `modules` (booléens par module : un module éteint n'est pas exporté) facultatifs. `game` : `player` (`avatar`, `mode` à pied seulement, `character`, `turnSpeed`), `gui`, `controls`, `startSequence` (les réglages d'un lecteur de séquence plus `sequence`).
- **`.avatar.json`** : `format` (`trillion3d-avatar`), `version` (3), `name`, `actors` (au moins un acteur du niveau, mêmes schémas). Versions 1 et 2 montées à la lecture.
- **`.input.json`** : `version` (2 ; 1 lue et complétée), `id`, `priority` (nombre), `defaultActive` (booléen), `actions` : `{ id (unique), kind (button, axis1, axis2), bindings }`. Liaisons : clavier (`code`, `axis` x ou y, `scale`), souris (`control` `primary`), manette (`control` parmi les sticks, axes et boutons de la correspondance standard, `deadZone` ≥ 0 et < 1, `invert`, `scale`). Un jeu qui ne sait pas jouer une liaison la jette et continue ; l'éditeur, lui, refuse le fichier.
- **`.anim.json`** : `version` (1), `id`, `parameters` (`{ id, kind }`, `number` ou `boolean`), `layers` (**exactement une** couche : `id`, `part`, `initial`, `states`, `transitions`). État : `id`, `source` (`embedded` avec `name` ; `bundled` avec `name`, `clipIndex` ; `asset` avec `assetId`, `name`, `clipIndex`), `loop` (vrai), `speed` (bornes du moteur, 1), `speedFrom`, `rootMotion` (`inPlace` par défaut, `travel`, `auto`), `part`, `events` (`{ id, at` 0 à 1`, name }`), `blend` (`param`, `paramY`, `samples` d'au moins deux `{ at, atY, source }`). Transition : `from` (vide = depuis n'importe quel état), `to`, `fade` (0 à 1 s), `when` (conditions `{ param, op, value }` avec `>`, `>=`, `<`, `<=`, `==`, `!=`), `exitTime`, `priority` (−1000 à 1000). Paramètres que le moteur publie à chaque pas, que tout graphe peut lire : `speed`, `forward`, `strafe`, `grounded`, `airborne`, `verticalSpeed`, `jumped`, `turning`.
- **`.seq.json`** : `format` (`trillion3d.levelSequence`), `version` (2), `template` (`cinematic`, `dialogue`, `intro`, `gameplay`, `custom`), `levelId` (ou nul), `fps` (1 à 240 ; 25 par défaut), `start`, `end` (microsecondes entières, `end` > `start`), `bindings`, `cuts`, `events`, `audio` (vide par défaut), `subs` (vide par défaut). Un `binding` : `id`, `actorId`, `name`, `tracks`, et facultatifs `animation`, `spawn` (un acteur complet : la séquence le fait apparaître), `lookAt`, `follow`, `focusOn`, `player`. Une piste : `id`, `property` (`transform`, `visible`, `active`, `spawned`, `mountPosition`, `armLength`, `armPitch`, `armYaw`, ou `field` avec `target`, `field`, `type`), `channels` (**un canal par valeur** : transformation = 9, couleur = 3, le reste 1), `completion`. Une clé : `time` (µs), `value`, `interpolation` (`cubic`, `linear`, `constant`), `tangentMode`, `arrive`, `leave`, poids facultatifs. Une coupe de caméra : `id`, `cameraId`, `start`, `duration`, `easeIn`, `easeOut`, `blend`. Un événement : `id`, `at`, `name`, `payload`, `until`, `fireForwards`, `fireBackwards`, `then` (`openScene` ou `playSequence`). Son : `id`, `path`, `start`, `duration`, `offset`, `volume` (0 à 4), etc. Sous-séquence : `id`, `path`, `start`, `duration`, `offset`, `bias`.
- **`.ui.json`** : `version` (1 à `UI_VERSION` = 1), `mode` (`screen` ou `world`), `design` (`width`, `height`), `root` (un élément `screen`), `bindings`. Treize types d'éléments : `screen`, `panel`, `stack`, `grid`, `scroll`, `spacer`, `text`, `image`, `button`, `progress`, `slider`, `input`, `checkbox`. Tout élément a `id`, `name`, `visible`, `enabled`, `locked`, `place` (ancre, pivot, décalage, taille fixe/auto/étirée en px ou %, min, max, ratio, marges, `grow`), `style` (fond, bordure, opacité, marge intérieure), `interaction` (`action`, `focusable`, `cursor`). Un `button` porte aussi un `text` et un `onClick` facultatif (`openScene`, `playSequence`, `closeInterface`). Une liaison : `element`, `property`, `source` (`component` avec `entity`, `component`, `field`, ou `game` avec `path`), `fallback`. La lecture est tolérante : des valeurs absentes reçoivent leurs défauts. Format hérité d'AI Desktop Studio.
- **`.table.json`** : `format` (`trillion3d.table`), `version` (1), `columns` (`name`, `type` parmi `text`, `number`, `boolean`, `color`, `asset`, `default` ; `asset` ajoute `accepts`), `rows` (`name` unique, `values`). La colonne `Name` est implicite.

### 2.8 Exemple complet d'un niveau

Composé à la main d'après le schéma ci-dessus, puis **passé dans le lecteur de niveau de l'éditeur** (il l'accepte tel quel). Il porte sept espèces d'acteur (point de départ, deux maillages dont l'un dynamique avec des composants, soleil, caméra, déclencheur de changement de scène, son d'ambiance, lecteur de séquence) et chacun des blocs `partition`, `world`, `landscape`, `foliage`. Les chemins qu'il nomme (images, modèles, sons, séquence) ne sont pas résolus par le lecteur de niveau : seul le schéma est vérifié.

```json
{
  "format": "t3d-level",
  "version": 6,
  "id": "lvl_demo",
  "name": "Demo",
  "settings": {
    "sky": {"atmosphere": true, "sun": true, "skyLight": true, "heightFog": false, "clouds": false},
    "background": "#33363b",
    "gravity": 9.81,
    "killZ": -30,
    "player": {"mode": "thirdPerson", "start": "main"},
    "post": {"exposure": "auto", "toneMapping": "filmic", "bloom": {"intensity": 0.3}},
    "gui": ["GUI/Hud.ui.json"],
    "controls": "Controls/Game.input.json"
  },
  "actors": [
    {"id": "a_start", "name": "Player Start", "parentId": null, "transform": {"position": [0, 0.1, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]}, "visible": true, "tags": [], "components": [], "kind": "playerStart", "label": "main"},
    {"id": "a_floor", "name": "Floor", "parentId": null, "transform": {"position": [0, 0, 0], "rotation": [-90, 0, 0], "scale": [1, 1, 1]}, "visible": true, "tags": ["ground"], "components": [], "kind": "mesh", "shape": "plane", "size": {"width": 40, "height": 40}, "material": {"color": "#868a91", "roughness": 1, "metalness": 0, "map": "Images/floor.png", "uvMode": "world", "tilesPerMetre": 0.5}, "castShadow": false, "physics": "static"},
    {"id": "a_crate", "name": "Crate", "parentId": null, "transform": {"position": [3, 0.5, -2], "rotation": [0, 30, 0], "scale": [1, 1, 1]}, "visible": true, "tags": [], "components": [{"id": "c_spin", "type": "oscillator", "enabled": true, "props": {"axis": "y", "amplitude": 0.2}}, {"id": "c_logic", "type": "script", "enabled": true, "props": {"source": "Scripts/crate.ts", "health": 3}}], "kind": "mesh", "shape": "box", "size": {"width": 1, "height": 1, "depth": 1}, "material": {"color": "#a0702a", "roughness": 0.8, "metalness": 0}, "castShadow": true, "physics": "dynamic", "mass": 20},
    {"id": "a_sun", "name": "Sun", "parentId": null, "transform": {"position": [3, 6, 2], "rotation": [-50, 30, 0], "scale": [1, 1, 1]}, "visible": true, "tags": [], "components": [], "kind": "light", "light": "directional", "color": "#fff2dd", "intensity": 10, "castShadow": true},
    {"id": "a_cam", "name": "Camera", "parentId": null, "transform": {"position": [0, 3, 6], "rotation": [-15, 0, 0], "scale": [1, 1, 1]}, "visible": true, "tags": [], "components": [], "kind": "camera", "fov": 50, "main": true},
    {"id": "a_door", "name": "Door", "parentId": null, "transform": {"position": [8, 1, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]}, "visible": true, "tags": [], "components": [], "kind": "trigger", "shape": "box", "extent": [1, 1, 0.5], "changeScene": {"scene": "Scenes/House.scene.json", "start": "entrance"}},
    {"id": "a_wind", "name": "Wind", "parentId": null, "transform": {"position": [0, 2, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]}, "visible": true, "tags": [], "components": [], "kind": "ambientSound", "sound": "Audio/Wind.ogg", "loop": true, "volume": 0.6},
    {"id": "a_intro", "name": "Intro player", "parentId": null, "transform": {"position": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]}, "visible": true, "tags": [], "components": [], "kind": "sequencePlayer", "sequence": "Sequences/Intro.seq.json", "when": "start", "lockControls": true, "skipKey": "Space"}
  ],
  "partition": {
    "hlod": {"levels": 3},
    "partitionGrid": {"cellSize": 128, "loadingRange": 256}
  },
  "world": {
    "layers": [
      {"kind": "relief", "id": "t_hills", "name": "Hills", "enabled": true, "locked": {"sculpt": false, "placement": false}, "heightmap": {"assetId": "Terrain/Hills/height.exr"}, "origin": {"x": -512, "z": -512}, "size": {"x": 1024, "z": 1024}, "elevation": {"min": 0, "max": 120}, "grain": 64, "edits": [{"id": "e_base", "name": "Sculpt", "enabled": true, "locked": false, "alpha": 1, "sculpt": {"chunks": [{"column": 3, "row": 4, "payload": ""}]}}], "groundMaterials": [{"albedo": {"assetId": "Images/grass.png"}, "normal": null, "channel": "r"}, {"albedo": {"assetId": "Images/rock.png"}, "normal": {"assetId": "Images/rock_n.png"}, "channel": "g"}], "groundWeights": {"assetId": "Terrain/Hills/weights.png"}},
      {"kind": "scatter", "id": "s_rocks", "name": "Rocks", "enabled": true, "locked": false, "category": "props", "collision": true, "assets": [{"assetId": "Models/Rock/native/full/manifest.json", "weight": 1}], "seed": 7, "rules": {"density": 0.01, "spacing": 4, "minScale": 0.8, "maxScale": 1.4, "randomRotation": true, "randomTilt": 5, "slopeAlign": 50, "altitudeMin": 0, "altitudeMax": 120, "slopeMin": 0, "slopeMax": 45}, "followRelief": "layer", "origin": {"x": -512, "z": -512}, "size": {"x": 1024, "z": 1024}, "grain": 64}
    ]
  },
  "landscape": {
    "splines": [
      {"id": "r_road", "name": "Road", "terrainId": "t_hills", "points": [{"x": 0, "z": 0, "y": 10, "width": 8, "sideFalloff": 6}, {"x": 120, "z": 40, "y": 14, "width": 8, "sideFalloff": 6}], "endFalloff": 20, "raise": true, "lower": true, "paint": "g"}
    ],
    "splineEdits": [
      {"terrainId": "t_hills", "editId": "e_base"}
    ],
    "layerInfos": [
      {"terrainId": "t_hills", "channel": "g", "physicalMaterial": "gravel", "hardness": 0.6, "minimumWeight": 0.2}
    ]
  },
  "editorCamera": {
    "position": [8, 6, 10],
    "target": [0, 0, 0]
  },
  "bookmarks": [
    {"slot": 1, "position": [20, 10, 20], "target": [0, 0, 0]}
  ],
  "foliage": {
    "types": [
      {"id": "f_pine", "name": "Pine", "enabled": true, "locked": false, "mesh": "Models/Pine/native/full/manifest.json", "painting": {"density": 10, "radius": 2, "scaling": "uniform", "scaleX": {"min": 0.8, "max": 1.3}, "scaleY": {"min": 0.8, "max": 1.3}, "scaleZ": {"min": 0.8, "max": 1.3}}, "placement": {"zOffset": {"min": 0, "max": 0}, "alignToNormal": true, "alignMaxAngle": 20, "randomYaw": true, "randomPitchAngle": 3, "groundSlopeAngle": {"min": 0, "max": 35}, "height": {"min": 0, "max": 100}, "landscapeLayers": ["r"], "minimumLayerWeight": 0.5, "exclusionLandscapeLayers": ["g"]}, "instance": {"cullDistance": {"min": 200, "max": 300}}, "procedural": {"collisionRadius": 2, "shadeRadius": 3, "numSteps": 3, "initialSeedDensity": 0.2, "averageSpreadDistance": 8, "spreadVariance": 2, "seedsPerStep": 2, "distributionSeed": 1, "maxInitialSeedOffset": 4, "canGrowInShade": false, "spawnsInShade": false, "maxInitialAge": 5, "maxAge": 20, "overlapPriority": 0, "proceduralScale": {"min": 0.7, "max": 1.4}}, "instances": {"chunks": []}}
    ],
    "volumes": [
      {"id": "v_forest", "name": "Forest", "tag": 1, "origin": {"x": 0, "z": 0}, "size": {"x": 200, "z": 200}, "seed": 42, "tileSize": 50, "types": ["f_pine"], "surfaces": {"landscape": true, "staticMesh": false}}
    ],
    "grass": [
      {"id": "g_grass", "name": "Grass", "enabled": true, "layer": "r", "varieties": [{"mesh": "Models/Grass/native/full/manifest.json", "density": 300, "useGrid": true, "placementJitter": 0.5, "cullDistance": {"min": 30, "max": 60}, "scaling": "uniform", "scaleX": {"min": 0.8, "max": 1.2}, "scaleY": {"min": 0.8, "max": 1.2}, "scaleZ": {"min": 0.8, "max": 1.2}, "randomRotation": true, "alignToSurface": true}]}
    ]
  }
}
```

Exemples minimaux, eux aussi acceptés par leur lecteur : une carte d'entrées à deux actions (une touche et une manette pour un bouton, un stick et une touche pour un axe), un graphe d'animation d'un état au suivant sur `speed` > 0,1, une séquence d'une piste de transformation de caméra et d'une coupe, et une table d'une ligne. Ils ne sont pas recopiés ici : leurs champs sont tous listés en §2.7.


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

**Où vit la physique depuis le 2026-12-05 (DEC-296).** Le module de physique n'est plus dans le dépôt du moteur web : c'est un dépôt partagé, Trillion3D-Physics (licence MIT, Jolt épinglé en sous-module et jamais modifié). Il offre une interface C aplatie : un appel par pas lit un tampon de mots de commande et écrit un tampon de poses et un d'événements, quel que soit le nombre de corps ; des filtres de collision par canal ; des événements d'entrée et de sortie de contact ; un personnage (capsule qui glisse, monte les marches, est portée) ; la flottaison ; des joints, des véhicules, des terrains en champ de hauteur ; des corps mous et des ragdolls actifs ; des formes cuites que le compilateur produit avec une bibliothèque de cuisson ; et un transfert d'état entre modules. Il se construit en module WebAssembly (un jumeau à fils multiples) et en **bibliothèque statique native**. La disposition des mots est celle du moteur web (`Motor/packages/sdk-core/src/physics/layout.ts`), imprimée dans le dépôt partagé. À l'export web : le jeu exporté charge ce module, et la cuisson (`physics.json`) doit être faite avec le commit de Jolt que ce module épingle (§3.5).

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
adressables, budget 3584 Mio vu pour le compilateur : une contrainte de la cible, que l'export vérifie, pas du moteur natif) ; le déterminisme (un pas de logique couplé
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
- **Politique de sécurité de la page (journal des difficultés, lu le 2026-12-05).** Une page qui interdit `connect-src` à l'origine des fichiers du moteur les voit refusés : le moteur entend l'événement de violation, refuse la lecture aussitôt (pas d'attente, pas de sondes) et répond par un code d'erreur propre. Les fichiers dont il a besoin au démarrage (le noyau de calcul, la table de peaux, le bruit bleu) existent aussi en copie sous forme de module JavaScript, importée à la place quand la lecture est refusée ; les modules de la physique et les fichiers de nuages (16 Mio) n'en ont pas. Une page sans `'wasm-unsafe-eval'` dans `script-src` ne peut compiler aucun module WebAssembly (noyau, physique, compilateur du navigateur) : l'erreur nomme la source à ajouter. À l'export web : l'hébergeur doit donc servir `connect-src` pour l'origine des fichiers et autoriser `'wasm-unsafe-eval'` (`Motor/docs/sdk/create-a-world.md`).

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
du moteur ». Règle de lecture : le moteur du dépôt `Motor/` est plus récent que les audits. **Constat (par git, lecture
seule) : l'éditeur épingle un commit du moteur plus ancien que celui lu ici** : le commit épinglé
(`ddd6f045a0`, 15 novembre 2026, 23 h 44) est un ancêtre de la tête lue de `Motor/` (`4fa3b9d2d8`,
16 novembre 2026, 15 h 57), dont il est séparé de **930 commits**, soit environ seize heures de travail du
moteur ; ce que dit l'éditeur du moteur reste donc vrai du commit épinglé, pas forcément de la tête.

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
| **GI / ciel** | Sondes écran, surface cache, réservoirs, lightmap volumétrique cuite, AO, atmosphère, nuages, brouillard | `settings.sky` par partie, `engine.settings.values`, cuisson `--lightmap-bake` | La lumière indirecte de Trillion3D Desktop, quelle que soit sa technique : la cible n'a que ses sondes d'écran, son cache de surface et sa lightmap cuite, donc le résultat est approché et visuellement différent |
| **Physique** | Jolt (WASM) : corps, formes, joints, véhicules (voiture), ragdoll, tissus, personnage, eau | `physics` sur le maillage, `physics.json` cuit, acteurs `constraint` | **Réglages de la physique de Trillion3D Desktop** : l'export les traduit par une table de correspondance, sans les reprendre tels quels ; moteur de physique différent si Trillion3D Desktop n'utilisait pas Jolt (risque R-8 : « bindings Jolt en 0.3 ») ; avions, bateaux ; déterminisme inter-moteurs (voir Q) |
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

## 9. Propositions pour l'export

Pas de solution d'architecture. Depuis la décision du 2026-11-16 (DEC-060), Trillion3D est une cible d'export parmi d'autres : il faut prévoir cet export, rien de plus. Chaque `EX-#` est une **proposition de l'agent lecteur**, que le design pèse. Sauf EX-17 et EX-24, qui portent sur le projet natif et se lisent comme des propositions pour le design, elles se lisent comme des **règles de l'export web** : ce que l'export convertit, réduit, signale ou refuse pour que la cible accepte le contenu. Le projet natif n'y est tenu par rien (T3D-3) : ses maillages, ses repères, ses corps et ses hiérarchies peuvent être plus riches, et c'est l'export qui s'adapte, avec un rapport de ce qu'il a changé. Les EX-1 à EX-12 portent sur les données, les EX-13 à EX-18 sur la logique et les budgets, les EX-19 à EX-24 sur l'export lui-même. Les noms de Trillion3D n'engagent pas Trillion3D Desktop : la correspondance de noms se fait à l'export. **Décision du mainteneur du 2026-11-16** : l'export lance le compilateur d'assets de Trillion3D comme un **programme séparé** ; aucun code de Trillion3D n'est lié ni copié dans le dépôt du moteur natif. Les questions sont pour le design, pas pour moi.

### 9.1 Exigences

**Scène et données**

- **EX-1** À l'export web : la cible attend une liste plate « parents avant enfants », avec un identifiant
  unique par niveau (texte), un nom, un parent, une transformation locale (position en mètres, rotation,
  échelle), une visibilité et des étiquettes. Proposition : l'export aplatit la hiérarchie du projet dans
  cet ordre, fabrique les identifiants manquants ou en collision et le dit au rapport (EX-19). Le projet
  n'a aucune obligation de tenir ses mondes en liste plate.
- **EX-2** À l'export web : la cible lit des mètres, un repère Y vers le haut et, d'après l'hypothèse non
  testée de § 10.1, une main droite `[à vérifier contre glTF]`, et des rotations en Euler (degrés XYZ) ou en
  quaternions. Proposition : l'export convertit les unités, le repère et les rotations du projet et dit
  ce qu'il a converti ; le projet natif garde les siens.
- **EX-3** À l'export web : la cible lit des fichiers sources, dans un format qu'elle accepte (§ 3.1), par
  chemin. Proposition : l'export retrouve pour chaque asset un fichier source résoluble et refuse, avec
  une ligne de rapport, l'asset qu'il ne peut pas retrouver.
- **EX-4** À l'export web : la cible ne lit pas le format interne de géométrie virtualisée du moteur natif :
  elle exige du glTF/GLB (ou FBX, OBJ, USD) et refuse points, lignes et positions quantifiées.
  Proposition : l'export repart de la source triangulée du maillage, ou la régénère depuis le format
  interne ; le natif garde sa géométrie telle quelle.
- **EX-5** À l'export web : un maillage s'exporte en triangles indexés avec au plus 8 jeux d'UV, des
  normales, des tangentes optionnelles, 4 influences d'os par sommet au plus et des cibles de morphing,
  et le compilateur prend un `triangleBudget` positif en `slice`. Ce sont des limites de la cible, pas du
  moteur natif, qui peut tenir plus de jeux d'UV et plus d'influences. Proposition : l'export réduit au
  plus proche (jeux d'UV au-delà de 8 retirés, influences renormalisées aux 4 plus fortes) et le dit au
  rapport (EX-19).
- **EX-6** À l'export web : un matériau s'exporte dans le sous-ensemble métal-rugosité (couleur, métal,
  rugosité, émission, opacité et mode alpha, cartes : couleur, normale, rugosité, métal, AO, émission ;
  extensions glTF clearcoat, sheen, transmission, volume, spécularité, iridescence, anisotropie, ior,
  dispersion, bump). Un matériau fait de shaders libres ne s'exporte pas tel quel. Proposition : l'export
  le remplace par un repli déclaré au projet, ou le refuse avec une ligne de rapport ; le projet natif
  n'est pas limité à ce sous-ensemble.
- **EX-7** À l'export web : les textures sont lues dans les formats PNG, JPEG, TGA, TIFF, BMP, EXR, HDR,
  DDS, KTX2, WebP, PSD, avec un espace colorimétrique connu (couleur sRGB, données linéaires) et une
  convention de carte de normales en espace tangent. Proposition : l'export convertit ce qui est dans un
  autre format ou une autre convention et signale ce qu'il n'a pas su convertir.
- **EX-8** À l'export web : la cible n'éclaire que par lumières déclarées (pas d'ambiante implicite), chacune
  avec un type, une couleur linéaire, une intensité dans une unité physique déclarée, une portée, des
  demi-angles de cône, un drapeau d'ombre et une orientation. Proposition : l'export déclare les lumières
  implicites du projet, convertit les unités d'intensité et signale les types sans équivalent (disque,
  tube).
- **EX-9** À l'export web : la physique s'exporte par type de corps (static, dynamic, kinematic), forme
  (box, sphere, capsule, cylinder, compound, heightfield, maillage), masse ou densité, friction,
  restitution, amortissements, canaux de collision et joints (liste § 4.4) ; la cible n'admet pas un
  corps dynamique imbriqué sous un autre corps. Proposition : l'export décrit la physique de façon
  indépendante du solveur (Q-10) et, pour un corps dynamique imbriqué du projet, le remonte au rang d'enfant
  direct de la scène ou le refuse, avec une ligne de rapport. Le natif n'est pas tenu de cette contrainte.
- **EX-10** À l'export web : le streaming de monde s'exporte en cellules (taille, portée de chargement,
  priorité, grille nommée, objets `spatiallyLoaded` et `hlod`). Proposition : l'export traduit le
  streaming du projet en cellules de la cible, ou, s'il ne peut pas, charge le monde d'un bloc et le
  signale ; le natif garde son propre découpage.
- **EX-11** À l'export web : caméras (perspective ou orthographique, FOV, plans), ciel (atmosphère, soleil,
  nuages, brouillard) et post-traitement se lisent par paramètres nommés et unités connues. Proposition :
  l'export traduit ce qu'il peut, approche le reste et signale l'écart.
- **EX-12** À l'export web : sons, interfaces, séquences, graphes d'animation et effets ne passent que
  comme **des données** (fichiers décrits), jamais comme du code de dessin ; ce qui n'a pas de description
  exportable est perdu ou refusé. Proposition : l'export refuse ou approche, avec une ligne de rapport,
  ce que le projet exprime par du code ; le projet natif n'y est pas tenu.

**Logique de jeu**

- **EX-13** À l'export web : la logique de jeu est livrée comme un module compilé pour la cible
  `wasm32` (sans threads, sans système de fichiers, sans horloge système, sans dépendances
  natives), appelable depuis un hôte JavaScript. Proposition : c'est une règle de l'export, que
  l'export vérifie ; le moteur natif n'y est pas tenu et sa logique peut utiliser threads, fichiers et
  horloge.
- **EX-14** Proposition : l'export établit l'**ensemble des fonctions d'API de jeu** que le projet
  utilise, afin de vérifier que chacune a un équivalent web, et de refuser ou signaler les autres
  (rapport de l'EX-19).
- **EX-15** À l'export web : la logique avance par pas de temps fourni par l'hôte ; l'export signale ce
  qui suppose une horloge ou un thread propres, et tient compte d'un pas fixe de 1/60 s et de lectures
  de physique en retard de 5 pas lorsque les hooks de pas sont utilisés. Ces contraintes sont celles
  du web, pas du natif.
- **EX-16** À l'export web : l'état de logique à persister est converti en données simples (JSON),
  car Trillion3D ne persiste que du JSON (`game.saved`) ; l'export signale ce qui ne s'y convertit pas.
- **EX-17** Proposition : les entrées du projet sont exprimées par **actions nommées** (axes 1D/2D,
  boutons) liées aux contrôles dans des données, ce qui rend la traduction vers les cartes d'entrées de
  Trillion3D possible ; à peser avec le design des entrées natives.
- **EX-18** À l'export web : l'export vérifie, réduit ou signale ce qui dépasse les budgets du web
  (mémoire WebAssembly 32 bits, budget GPU par défaut ≈ 2 Gio, pools de géométrie et de textures à 512 Mio
  chacun, physique à 16 384 corps, 8 ragdolls simultanés). Ce sont des limites de la cible, jamais
  une limite du jeu natif ni une condition du projet ; l'export dit ce qu'il a réduit.

**Export lui-même**

- **EX-19** Proposition : l'export pourrait produire un **rapport de traduction** : pour chaque élément non traduit
  ou approximé, une ligne (code, élément, cause) ; aucune perte silencieuse (Trillion3D compte déjà
  ses pertes par code : `unsupported`, `*-dropped`, `*-not-imported`).
- **EX-20** Proposition : l'export pourrait être **reproductible et versionné** : il enregistre la version de Trillion3D Desktop,
  celle du pivot, `FORMAT_VERSION`/`LEVEL_VERSION` visés et le commit de Trillion3D utilisé ; même
  entrée + mêmes options = mêmes octets (à l'image de la clé du compilateur).
- **EX-21** Proposition : l'export pourrait être une action du moteur au sens de la règle 3 (terminal, MCP, UTCP), avec
  progression, annulation et codes d'erreur ; l'export de l'éditeur Trillion3D l'est déjà
  (`export.game`).
- **EX-22** Proposition : l'export pourrait documenter pour le jeu exporté les contraintes d'hébergement : serveur statique avec
  requêtes Range, en-têtes COOP/COEP pour la physique threadée, `application/wasm`, WebGPU
  obligatoire, navigateurs supportés.
- **EX-23** Proposition : l'export pourrait porter la licence des assets et du code livrés (Trillion3D copie `THIRD_PARTY_NOTICES`
  et les licences de polices dans l'export) et savoir ce que la licence de Trillion3D impose à un
  jeu commercial (Q-13).
- **EX-24** Proposition : le projet pourrait posséder des **jeux d'essai** exportables de bout en bout (un niveau, un modèle
  animé, une physique, une logique WASM) pour mesurer l'écart visuel et de comportement natif ↔ web ;
  Trillion3D fournit captures et comparaisons d'images (`sdk/captures-and-image-checks.md`).

- **EX-25** À l'export web : le niveau écrit doit passer le lecteur de l'éditeur de Trillion3D : champs obligatoires par espèce d'acteur (§2.6), identifiants uniques, `parentId` nul ou antérieur, un canal par valeur de piste de séquence, une seule couche par graphe d'animation, au plus quatre matériaux de sol par terrain. Proposition : l'export vérifie ces règles avant d'écrire et nomme chaque refus au rapport, au lieu de laisser la cible refuser le fichier à l'ouverture.
- **EX-26** À peser : les blocs `world`, `foliage` et `landscape` stockent des deltas en base64 de flottants 32 bits par morceau (relief : morceaux de `grain` échantillons ; feuillage : cellules de 32 m, 11 flottants par instance) et laissent la dispersion et l'herbe à regénérer. Si le moteur natif a un autre découpage, une conversion à l'export (rééchantillonnage, regroupement en cellules) est à prévoir et à signaler.
- **EX-27** À peser : le renommage du vocabulaire de Trillion3D est fini en code et se lit à la volée (§2.6) ; la table de correspondance de l'export pourrait suivre ses tables de renommage plutôt que ses premiers noms, et écrire toujours les noms courants.

### 9.2 Questions pour le design

**Formats pivots**

Rappel : les noms d'actions et de champs de Trillion3D n'engagent pas Trillion3D Desktop (DEC-018, DEC-060). Toute voie qui passe par les actions de l'éditeur Trillion3D suppose une table de correspondance tenue par l'export.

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
- **Q-4** Qui possède le convertisseur : un outil Rust de Trillion3D Desktop qui lance le compilateur de Trillion3D comme programme séparé (décision du 2026-11-16 : aucun code de Trillion3D n'est lié ni copié dans le dépôt natif ; la bibliothèque Rust du compilateur n'est donc pas une voie), ou un hôte tiers ? Qui lance le programme, avec quels arguments, comment lit-il ses événements et son code de sortie ?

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

- **Q-14** La physique de Trillion3D Desktop est-elle Jolt (R-8 parle de bindings Jolt 0.3) ? Dans ce cas,
  quelle table de correspondance l'export tient-il entre les réglages du projet, qui portent nos noms
  (DEC-060), et ceux de la cible, sans reprendre les siens ? Faut-il **cuire** les colliders à l'export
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

- **Q-18** Où et quand se compile un modèle : au cook natif de Trillion3D Desktop (lancement du programme du compilateur, jamais un lien à sa crate), à l'export, ou dans le navigateur de l'éditeur (WASM) ? Comment partager le cache
  adressé par contenu entre les deux projets ?
- **Q-19** Quelle version de Trillion3D l'export vise-t-il (commit épinglé à la manière de l'éditeur ?),
  et qui met à jour les constantes (`FORMAT_VERSION` 11, `LEVEL_VERSION` 6, `SCENE_TABLES_VERSION` 12…)
  quand elles changent ? Un export garde-t-il l'engine copié ou l'adresse d'un CDN (`trillion3d/module`) ?
- **Q-20** L'export est-il à sens unique, ou faut-il pouvoir rouvrir le niveau exporté dans l'éditeur
  Trillion3D et rapatrier les modifications ?
- **Q-21** Le réseau (P9) et les parties du monde propres à Trillion3D Desktop (coordonnées, partition) sont-ils
  explicitement hors périmètre exportable ?

- **Q-22** Les trois blocs de terrain (`world`, `foliage`, `landscape`) sont une forme d'AI Desktop Studio plus des ajouts de l'éditeur ; le moteur natif doit-il produire exactement cette forme (relief par morceaux, plus quatre matériaux de sol) ou une forme à lui convertie à l'export ?
- **Q-23** Le jeu exporté charge le module de physique du dépôt partagé : l'export fixe-t-il le commit de Jolt de la cuisson sur celui que ce dépôt épingle, et qui avertit quand ils divergent ?

---

## Ce qui vient d'Unreal : ne se reprend pas (T3D-10)

Trillion3D tient d'Unreal Engine une part de son vocabulaire, de ses dispositions et de ses valeurs. Ce que le code ou les audits de l'éditeur établissent ne se reprend pas dans Trillion3D Desktop (DEC-037, DEC-071, T3D-10) ; Trillion3D est d'ailleurs en train de renommer ce vocabulaire. L'export produit ces noms parce que la cible les attend. Le source lu ne désigne pas lui-même toutes ces origines : ce qui est établi est dit « établi », ce qui ne l'est pas porte « origine à établir » et est un indice permis, à mesurer (T3D-9), pas une chose venue d'Unreal ; Desktop nomme de toute façon ses propres notions, et la table de correspondance relève de l'export.

- **Établi** (audits de l'éditeur, qui comparent à « l'éditeur de référence » en citant des dossiers du source d'Unreal) : le vocabulaire du paysage (dont les « Layer Infos », le mode Landscape, ses réglages), du feuillage et du séquenceur ; les courbes « à tangentes Unreal » du séquenceur, écrites ainsi dans le source de Trillion3D (valeurs et conventions d'Unreal).
- **Origine à établir** : `playerStart`, `springArm`, `killZ`, le mot « pion » (Pawn) et les documents de pion ; les modèles d'ombrage `defaultLit`, `subsurface`, `preintegratedSkin`, `subsurfaceProfile`, `twoSidedFoliage`, `eye` et, dans le graphe, les noms d'entrées d'un matériau comme `worldPositionOffset` ; en animation, « notifies », « montages », root motion, mixeur à couches et masques d'os. Plusieurs sont des noms publics d'Unreal d'après ma connaissance, ce que le source ne dit pas.
- **Valeurs par défaut** : (1) **établi par les audits de l'éditeur** : les formules d'atténuation des sons et les classes de son Master/Music/SFX/Voice (audit du son, qui les compare à l'éditeur de référence), et les valeurs d'une nouvelle lampe dans l'éditeur, en candelas (8 cd, portée 10 m), et du soleil à 10 lux, « comme l'éditeur de référence » (audit des détails) ; ces valeurs ne se reprennent pas. (2) **Origine à établir** : les défauts du moteur lui-même (lampe sans unité à 5 000 = 8 cd, soleil à 10 lux) : le commentaire du code et la page de documentation des lumières déclarées les donnent sans en nommer l'origine, et l'étude de la lumière ne trouve aucun commentaire non plus ; ce sont des indices, à mesurer (T3D-9), mais leur identité avec les valeurs de (1) pèse à leur détriment. Les valeurs que je n'ai pas recoupées sont à établir.
- **Vocabulaire des actions** de l'éditeur : voir l'étude des actions et du pont MCP.
- **Renommage fini en code (lu le 2026-12-05)** : Trillion3D a remplacé en code, avec une table d'environ mille entrées lue à la volée, une grande part du vocabulaire du moteur (réglages, familles, modules, profils de collision, modes de vue) et, dans l'éditeur, `springArm` par `armCamera`, `lightFunction` par `lightPattern`, `pawn` par `avatar`, `physicsAsset` par `ragdollAsset`. Ce qui reste d'« origine à établir » ci-dessus est donc en partie périmé : la liste des noms encore en usage se relit dans cette table au début du chantier.

Conséquence pour l'export : une table de correspondance entre les noms de Desktop et ceux de la cible relève de l'export ; Desktop ne reprend jamais le nom d'origine.

---

## 10. Limites de l'étude et sources lues

### 10.1 Limites

**Ce qui manquait pour concevoir un exporteur : comblé le 2026-12-05, sauf ce qui suit.** Les schémas champ par champ du niveau, de `world`, `foliage`, `landscape` et `partition`, des documents de projet (manifeste, avatar, cartes d'entrées, graphes d'animation, séquences, interfaces, tables), des fichiers du cache (tables de scène, lumières, physique, banques d'animation) et un exemple complet de niveau sont en §2.6 à 2.8 et §3.5. Reste :

- l'ordre exact des échantillons dans un morceau de relief dense, et le générateur des dispersions, non lus (§2.6.1) ;
- les schémas des fichiers `.particles.json`, `.foliage.json`, `.physics.json` (asset de ragdoll), `.mtlx` et des graphes de matière : non lus champ par champ ;
- la disposition binaire de `clusters.json`, des pages de géométrie et des fichiers `rayTracing.bin`, `distanceFields.bin` : décrite dans `Motor/docs/format/`, non reprise (aucun n'est produit par l'export) ;
- le dictionnaire exhaustif des champs moteur acceptés par `engine`, `character`, `cine`, `postProcess` (le moteur les publie par un schéma et une commande de description) : non relevé ;
- aucune interface offerte par Trillion3D pour de la logique de jeu écrite en Rust : elle est à concevoir entièrement (§ 5.5). Relu le 2026-12-05 : aucune n'est apparue dans la documentation du moteur ni de l'éditeur ;
- la correspondance du § 8 est écrite sans les designs de Trillion3D Desktop, et sur les noms d'avant le renommage fini : elle se refait sur les noms du moment (§2.6) ;
- l'exemple de niveau a passé le lecteur de l'éditeur (schéma seul) ; aucun export n'a été lancé de bout en bout.

**Autres limites.**

- **Version.** J'ai lu le dépôt `Motor/` tel qu'il est le 2026-11-16 et `Editor/` en cours de
  développement ; l'éditeur épingle le moteur au commit `ddd6f045a0`, **plus ancien de 930 commits** que la tête de `Motor/`
  lue ici (`4fa3b9d2d8`) : voir § 7. Les écarts entre les audits (début novembre) et le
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

**Lectures du 2026-12-05 (complément)**

43. `Editor/src/model/{level,world,foliage,landscape,hlodLayer,sequence,dataTable,gameMode,project,avatar}.ts` (entiers ou presque), `Editor/src/shared/domain/{inputMap,animationGraph,ui,uiSchema}.ts`, `Editor/src/runtime/inputMap.ts`, `Editor/src/model/foliageInstances.ts`, `Editor/src/shared/domain/reliefPacking.ts`, `Editor/src/shared/legacyNames.ts`, `Editor/src/templates/build.ts`.
44. `Motor/docs/format/{prepared-scene-tables,lightsjson,physicsjson-cooked-colliders,animation-banksbin}.md`, `Motor/docs/compiler/{the-partitions-grids,hlod,hlod/the-two-forms}.md`, `Motor/docs/sdk/create-a-world.md` (politique de sécurité), `Motor/packages/sdk-core/src/scene/core/table*.ts`, `scene/light/{contracts,validate}.ts`, `contracts/renamedNames.ts` (en-tête), `sdk-browser/src/lighting/importedLights.ts`.
45. Un cache réel de modèle (le personnage « Hero » de l'éditeur) et deux caches de scènes d'essai du moteur : `scene-tables.json`, `lights.json`, `physics.json`, `scene-cell-*.json`.
46. Trillion3D-Physics : `README.md` (dépôt partagé de la physique, DEC-296).

**Trillion3D Desktop (contexte)**

42. `AGENTS.md` de ce dépôt, `docs/plan/ETAT.md`, `decisions.md`, `risques.md`, `P7-code-de-jeu.md`, `docs/regles/04-stack-imposee.md`, `docs/00-brief.md` (extraits sur WASM et wasmtime).
