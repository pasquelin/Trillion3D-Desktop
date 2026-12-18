# trillion3d-export-web — 2. Le document de niveau … 2.8 Exemple complet d'un niveau
Index : [trillion3d-export-web.md](015-etudes-trillion3d-export-web.md)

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

**Provenance du vocabulaire.** Les noms d'acteurs `playerStart`, `springArm`, le réglage `killZ`, le mot « pion » (Pawn), les modèles d'ombrage `preintegratedSkin`, `twoSidedFoliage`, `subsurfaceProfile`, `eye`, les « Layer Infos » du paysage, les « notifies » et les « montages » d'animation sont des noms que Trillion3D tient de l'app de référence, d'après ma connaissance des noms publics de l'app de référence ; le source lu ne le dit pas lui-même (origine à établir pour chacun), et Trillion3D est en train de renommer ce vocabulaire. Ce sont les noms de la **cible** : l'export les produit, Trillion3D Desktop ne les adopte pas (DEC-018, DEC-060, T3D-10). Voir la section « Ce qui vient de l'app de référence ».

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

