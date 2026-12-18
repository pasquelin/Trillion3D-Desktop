# trillion3d-export-web — 4. Le SDK et le runtime … 4.5 Autres sous-systèmes
Index : [trillion3d-export-web.md](015-etudes-trillion3d-export-web.md)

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
L'app de référence, lecteur, caméra ciné. **Terrain** : `terrain.create(world, {components, grain, quad,
heights})` (exactement `composants · grain + 1` échantillons de côté), niveaux de détail, couches
peintes, herbe, trous, collision en heightfield. **Particules** : pools GPU par émetteur,
champs de forces. **Spline meshes**, **décalques** (domaine de graphe de matériau), **cheveux**
(brins, plusieurs passes), **volumes hétérogènes**, **eau mono-couche**.

---

