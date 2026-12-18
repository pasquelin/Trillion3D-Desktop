# Trillion3D : les mires, et le compilateur d'assets pour les niveaux de détail — partie 2/3
Index : [trillion3d-mires-et-niveaux-de-detail.md](111-etudes-trillion3d-mires-et-niveaux-de-detail.md)

## 2. Le compilateur d'assets en Rust et les niveaux de détail

> Cette partie complète `trillion3d-geometrie-et-lod.md` (lecture du 2026-11-16) sans la répéter. Ce qui a été relu ce jour est cité avec son fichier ; le reste est dit « reprise ».

### 2.1 Où il est

Le compilateur est le paquet `trillion3d-compiler` : `Motor/packages/asset-compiler-rust/` (`Cargo.toml:1-16` du paquet : une bibliothèque `trillion3d_compiler`, un binaire `trillion3d-compiler`, un binaire d'oracle sous la fonctionnalité `oracle`). Entrée : `Motor/packages/asset-compiler-rust/src/lib.rs` (« compilateur natif de clusters exacts ; le rendu, l'interface et les messages entre processus n'y ont pas leur place », `lib.rs:1`), avec un module `hlod` privé (`lib.rs:113`), `voxel`, `texture`, `distance_field`, `proxy`, `ray_tracing`, `physics_cook`, `baked_light_volume`, `hair_strands` et `plugins` (`lib.rs:2-20`, `:111-118`).

Il dépend de trois paquets du même dépôt : le **codec de pages** (`../page-codec-wasm`, en-tête, champs de bits, déquantification, partagé avec le module Wasm du navigateur), la **géométrie** (`../geometry-rust`, la hiérarchie de clusters et son simplificateur, que les noyaux du navigateur utilisent aussi) et les **maths** (`../math/rust`) (`Motor/packages/asset-compiler-rust/Cargo.toml:73-81`). Le même code sert à la compilation native et, compilé en Wasm, à la compilation dans la page (le module compilateur du navigateur) (`Motor/docs/COMPILER.md:3-7`, `Motor/docs/compiler/in-a-browser.md` [non lu] ; reprise).

Il est lancé en programme séparé, avec des arguments, des événements de progression, un pointeur de produit et un mode par lot (`Motor/docs/COMPILER.md:3-4`, `:20-27`, `:68-69`).

### 2.2 Ce qu'il fait d'un modèle (étapes)

Chaîne complète en 18 étapes : reprise de la table 1.1 de `trillion3d-geometrie-et-lod.md` (lecture lourde non refaite). Pour mémoire, les étapes qui comptent pour les niveaux de détail : lecture et normalisation de la source (glTF, FBX, OBJ, USD, Alembic, Blender, Maya ASCII, Unity, et une douzaine de formats d'image), partage des maillages identiques par octets, admission mémoire par vagues, soudure et repères, **clusters de niveau 0** (124 à 128 triangles), **niveaux suivants** (groupes de 8 à 32 clusters, simplification à bords verrouillés), contrôle de monotonie de l'erreur, sphères d'erreur, pages de 128 Kio, arbre de culling, manifeste, puis **HLOD** (`Motor/docs/COMPILER.md:3-7`, `Motor/packages/asset-compiler-rust/src/lib.rs:45-56` pour `DAG_ERROR_MODEL = "dag-group-qem-v4"` et `STREAM_BUNDLE_BYTES = 128 * 1024` ; reprise du reste).

Relu ce jour : le modèle d'erreur du DAG a eu quatre versions, « v1 positions seules, v2 erreur quadrique à nos poids, v3 distance de Hausdorff mesurée et pièces retirées, v4 » ; les caches des versions précédentes sont **refusés**, jamais réinterprétés (`Motor/packages/asset-compiler-rust/src/lib.rs:39-45`). Classe : le v4 est le simplificateur réécrit sur celui du moteur de bureau de référence (classe 1, repris) ; les v1 à v3 sont du mainteneur (classe 3), selon la reprise.

### 2.3 Niveaux de détail d'un objet

Un maillage devient une **hiérarchie de clusters** (un graphe de groupes simplifiés, bords verrouillés à la compilation, donc ni fissure ni raccord à l'exécution), avec pour chaque cluster une erreur propre et l'erreur du groupe parent, croissantes ; le moteur choisit à chaque image, sur GPU, une **coupe** dont l'erreur projetée reste sous un seuil en pixels (`Motor/CONTRIBUTING.md:5-8`, `:58-60` ; reprise de 1.2 et 3.1). Le maillage de **repli** d'une couche fusionnée est simplifié une fois à 1 % de sa taille ; les murs fins, vitres, feuillage ont des réglages d'opt-in de préservation de forme (reprise de 4.3 et D-4).

Les difficultés rencontrées sont au journal D-1 à D-21 de l'étude de géométrie (section 8, non répété ici) : fissures de bord (D-1), coutures de texture (D-2), modèle d'erreur (D-3), éléments minces qui disparaissent (D-4), échelle d'erreur par le plus grand axe (D-5), niveaux fusionnés qui redessinent tout (D-6), triangles sans aire (D-7), mémoire de compilation (D-8), trous pendant le chargement (D-11), listes de la coupe saturées (D-13), sauts de niveaux HLOD (D-19).

### 2.4 Niveaux de détail du monde : le HLOD (ce que le code fait vraiment)

Lu ce jour dans `Motor/docs/compiler/hlod.md:1-32` et ses pages `the-two-forms.md`, `layer-settings.md`, `simplified-layers.md`, `voxels-far-away.md`, `incremental-builds.md`, `gpu-baking.md` :

**Forme.** Un HLOD est une **liste de couches** ; chaque couche a un constructeur, ses réglages et une couche parente. Un objet est assigné à une couche (marque dans les « extras » du nœud, règle, défaut) et suit la chaîne de ses parents. Chaque couche produit **un acteur par cellule** de sa grille, chaque grille ayant sa taille de cellule et sa portée de chargement. **Tout acteur est construit à partir des objets d'origine de sa cellule, jamais des acteurs du niveau d'en dessous** : les acteurs de tous les niveaux se construisent côte à côte, autant à la fois que la mémoire le permet (`Motor/docs/compiler/hlod.md:3-19`).

**Constructeurs** (`Motor/docs/compiler/hlod/layer-settings.md:22`, `Motor/docs/compiler/hlod/simplified-layers.md:1-47`, `Motor/docs/compiler/voxels-far-away.md:1-28`) :

| Constructeur | Ce que fait le code |
|---|---|
| `instanced` | les objets eux-mêmes, chacun au dernier niveau de son maillage ; c'est le niveau 0 |
| `merge` | fusionne les maillages de la cellule en un seul ; la finesse de chaque source est son niveau (`calculate` : quand sa sphère couvre un quart de la vue ; `lowest` : le maillage de repli) ; matières gardées, ou fusionnées en un atlas, jamais simplifiées en soi ; un DAG de clusters donne à l'acteur sa propre grossièreté (`clusterDag`) |
| `approximate` | une coque fermée par cellule : un champ de voxels par nombre d'enroulement, calculé sur GPU, puis simplifié (écart de 0,1 m par défaut), matières cuites dans un atlas ; voxel de 1 m par défaut, 64 à 1 024 voxels par arête |
| `simplify` | refond les objets à travers leur **volume** : champ de distance signé, surface placée à un demi-voxel, effondrements quadriques jusqu'à ce qu'un effondrement coûte plus qu'un cube d'un pixel de large ou que reste 1/500 des triangles ; normales, cartes de dépliage (charts, partition spectrale), transfert de matières par seize rayons par texel jusqu'à six voxels ; taille du voxel tirée de la taille à l'écran (entre 50 et 900 pixels) |
| `voxel` | les objets voxélisés ensemble en niveaux de briques de 4³ voxels, chaque voxel d'un pixel de large là où la coupe le dessine ; 64 rayons par voxel ; le moteur dessine chaque brique comme sa boîte et trace ses voxels par pixel ; un groupe ne passe en voxels que si ses voxels tiennent mieux l'erreur que ses triangles |

**Grilles et distances.** Forme simple `{ levels }` : le niveau 0 est `instanced`, les suivants `merge` aux réglages par défaut de la fusion ; cellule et portée **doublent à chaque niveau** (256, 512, 1 024, 2 048 m de cellule, chargées de 512 à 4 096 m, sur la grille principale par défaut) ; le dernier niveau est chargé en flux, à moins qu'on le déclare toujours chargé pour que la vue ne soit jamais limitée (`Motor/docs/compiler/hlod/the-two-forms.md:14-30`, `Motor/docs/compiler/hlod.md:6-17`). La bascule est une **distance**, non une erreur projetée : `cellSize` et `loadingRange` la fixent (reprise de 4.4) ; seul un acteur avec `clusterDag` grossit en plus **à l'intérieur** de lui-même par le même seuil en pixels.

**Atlas de matières.** Un atlas cuit de 16 à 8 192 de côté, 1 024 par défaut ; la taille **automatique** est plafonnée à 1 024 (`MAX_AUTO_HLOD_TEXTURE_SIZE`) parce qu'un acteur se tient loin, sur une petite part de la vue ; un atlas qui dépasserait 2 Gio est abaissé et le dit au manifeste (`hlod-atlas-lowered`) (`Motor/docs/compiler/hlod/layer-settings.md:28`, `:35`, `Motor/docs/compiler/hlod/incremental-builds.md:12-20`). Les sources translucides sont cuites « vues à travers » (reprise).

**Cuisson sur GPU.** Les atlas et les coques d'`approximate`, de `merge` à matières fusionnées et de `simplify` se cuisent sur **un périphérique GPU sans fenêtre par processus** ; sans GPU, le travail échoue (`GPU_UNAVAILABLE`) ; une scène de coque tient dans **une seule liaison de stockage** : au-delà de la limite de l'adaptateur, il échoue (`GPU_BAKE_FAILED`) ; l'atlas lit les sources par **22 vues** (six axes, huit coins, quatre arêtes hautes, quatre arêtes latérales) (`Motor/docs/compiler/hlod/gpu-baking.md:16-22`). Les pilotes : la doc de la cuisson nomme Metal, Vulkan, Direct3D 12 « ou GL » (`gpu-baking.md:16`), alors que le `Cargo.toml` active `["std", "wgsl", "metal", "vulkan", "dx12"]` et écrit « no GL » : **la doc est en retard sur le manifeste** (`Motor/packages/asset-compiler-rust/Cargo.toml:109-113`). Deux GPU peuvent différer d'une unité dans l'octet d'un texel (`gpu-baking.md:47-48`), et l'octet cuit suit la version épinglée de wgpu (`Cargo.toml:111-113`).

**Incrémental.** La clé de chaque travail de cellule nomme : le format (`HLOD_CELL_VERSION`, `WORLD_ROOTS_VERSION`, le compilateur), les réglages communs, les options résolues de la couche, la recette, le niveau, la distance d'où il est dessiné, et le **contenu** (empreinte de la géométrie, matrice, matière, octets des textures, et pour une cellule haute le contenu de chaque cellule dessous) ; la RAM et les fils n'entrent dans **aucune** clé ; un objet déplacé reconstruit sa cellule de niveau 0 et chaque cellule au-dessus, pas les autres ; le GPU de cuisson **n'est pas** dans la clé (une cache déplacée à une machine d'un autre GPU garde les atlas cuits sur la première) ; ce que le compilateur produit est « les octets qu'un compilateur à cache vide écrit » (`Motor/docs/compiler/hlod/incremental-builds.md:1-58`). Les travaux gardés sont dans `native/derived/<empreinte du compilateur>/hlod-cell/<clé>.bin`, et le manifeste nomme les clés de son monde (`incremental-builds.md:59-70`). Les compteurs `hlodCellsBuilt` et `hlodCellsKept` sont publiés (`incremental-builds.md:69-71`).

### 2.5 Ce qu'il produit, formats

Fichiers (lus au code ou aux docs de ce jour) : le manifeste racine `clusters.json`, « de taille fixe, ses pages à côté » ; le pointeur `manifest.json` ; les **pages de streaming de 128 Kio** au plus, « l'unité qu'un moteur lit, installe, garde et lâche, une case du pool de géométrie » ; `distanceFields.bin` (champs de distance des maillages et des acteurs) ; `baked-light-volume.bin` (lumière indirecte cuite) ; `lights.json` ; des travaux de cellule sous `native/derived/` (`Motor/packages/asset-compiler-rust/src/lib.rs:47-56`, `Motor/docs/compiler/hlod/layer-settings.md:41`, `Motor/docs/COMPILER.md:99`, `Motor/docs/compiler/hlod/incremental-builds.md:61-65`). Format de page `WGP3` (bandes de triangles, références de sommets partagés, plans d'octets), `FORMAT.md` et ses sections : reprise de 6.1 de l'étude de géométrie, **non relus ici** (`Motor/docs/FORMAT.md` [non lu]). Versionnement : `formatVersion` à part de `compilerVersion` ; les formats inconnus et les caches incompatibles sont refusés (`Motor/CONTRIBUTING.md:94-95`).

### 2.6 Ses dépendances et leurs licences

Le compilateur lui-même est sous **PolyForm-Noncommercial-1.0.0** (`Motor/packages/asset-compiler-rust/Cargo.toml:5`, `Motor/package.json:26`). Cette licence n'est pas sur la liste blanche de notre `deny.toml` (MIT, Apache-2.0 avec ou sans exception LLVM, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, BSL-1.0, CC0-1.0, Unicode-3.0 ; ni MPL ni CDLA ni GPL ; `deny.toml:23-34`, `:8-10`). Elle ne change rien tant que le compilateur est **lancé comme un programme séparé** et que rien de lui n'est lié ni copié chez nous (DEC-077) ; en revanche, **aucune de ses crates ne s'importe telle quelle** chez nous (licence, et la part reprise du moteur de bureau de référence, T3D-14).

Dépendances directes (déclarations relues dans `Cargo.toml:21-116` du paquet) :

| Crate | Usage | Licence déclarée dans le manifeste | Passe notre liste ? |
|---|---|---|---|
| `serde_json`, `sha2`, `rayon` | JSON, condensat, parallélisme | non écrite au manifeste | `[à vérifier]` (licences habituelles MIT ou Apache-2.0, non lues) |
| `meshopt` 0.6 | optimisation de maillage (compression, ordre) | non écrite | `[à vérifier]` : la bibliothèque enveloppe du C++ ; sa licence et son besoin d'un compilateur C non lus |
| `ufbx` 0.11.3 | lecture FBX | non écrite | `[à vérifier]` : enveloppe d'une bibliothèque C ; licence non lue |
| `image` 0.25 | décodage d'images | non écrite | `[à vérifier]` |
| `zip`, `flate2`, `tar` | archives (ZIP, tar.gz) | MIT ; MIT OR Apache-2.0 | oui |
| `yaml-rust2` | scènes Unity | non écrite | `[à vérifier]` |
| `texture2ddecoder` 0.1.2 | décodage BCn | MIT or Apache-2.0 | oui |
| `block_compression` =0.10.0 (copie patchée sous `vendor/`) | encodage BC7 et BC6H, port Rust du compresseur ISPC d'Intel, déterministe | MIT | oui |
| `exr` 1.74.2 | lecture OpenEXR | BSD-3-Clause | oui |
| `half` 2.7.1 | demi-flottants | MIT OR Apache-2.0 | oui |
| `basisu` 0.1.0 | Basis Universal (ETC1S, UASTC), décodage seul | Apache-2.0 | oui |
| `ruzstd` 0.9.1 (et une copie `vendor/ruzstd-0.7`) | Zstandard, décodage seul | MIT | oui |
| `openusd` 0.8.0 | lecture USD | MIT | oui |
| `draco-core` =2.1.0 | décodage Draco | Apache-2.0 | oui |
| `regex-lite`, `smallvec` | motifs, petites listes | MIT OR Apache-2.0 | oui |
| `bytemuck` =1.25.2 | octets de mots GPU sans copie | Zlib OR Apache-2.0 OR MIT | oui |
| `memmap2`, `libc` | fichiers mappés, pic de mémoire (natif seulement) | non écrite | `[à vérifier]` |
| `mimalloc` | allocateur du binaire | MIT | oui |
| `wgpu` =30.0.1 (Metal, Vulkan, DX12 ; WGSL) | cuisson GPU des atlas | MIT OR Apache-2.0 | oui |
| `pollster` =1.0.1 | attendre les futurs | MIT OR Apache-2.0 | oui |

(`Motor/packages/asset-compiler-rust/Cargo.toml:21-125` ; la colonne licence ne reprend que ce que le manifeste écrit lui-même.) **Aucune crate directe n'est citée sous une licence refusée** par `deny.toml`. Ce qui reste **non établi** : les licences des crates marquées `[à vérifier]`, et **toutes les dépendances transitives** (`Cargo.lock` non lu ; une lecture précédente avait noté la même limite). Rappel : le compilateur de Trillion3D n'est qu'une **référence** ; si le natif écrit son propre compilateur, c'est son `deny.toml` qui décide, crate par crate.

Mise en garde de forme : la crate de géométrie (hiérarchie de clusters et simplificateur) et la partition en clusters sont, selon le journal de Trillion3D, des **reprises du moteur de bureau de référence, pas à pas** (reprise de 12.0, classe 1). Elles ne servent donc pas de base chez nous.

### 2.7 Ce qu'il mesure de lui-même

- **Mémoire** : la mémoire résidente de pointe du processus (`getrusage`) est publiée **à côté de chaque événement de progression** (`Motor/packages/asset-compiler-rust/Cargo.toml:102-104`) ; l'admission des travaux est un budget de RAM (`ramBudgetMb`), qui n'est pas une limite RSS : il refuse ce qui ne tient manifestement pas (reprise de D-8).
- **Travaux** : les compteurs `hlodCellsBuilt`, `hlodCellsKept`, `hlodGraphsRead`, `hlodGraphsChecked`, `hlodUnwrapsAsked`, `hlodUnwrapsMade` ; l'événement de progression d'une cellule dit si son travail a été **gardé** (`Motor/docs/compiler/hlod/incremental-builds.md:69-71`, `:89`). Un travail gardé enregistre « ce que sa fabrication a mesuré, **sauf les temps** » : le déterminisme prime sur la mesure (`incremental-builds.md:67-69`).
- **Tailles** : l'atlas abaissé est dit (`worldRoots.atlasLowered`), l'événement `prune` compte les travaux retirés (`removedHlodCells`) (`Motor/docs/compiler/hlod/layer-settings.md:28`, `incremental-builds.md:66-67`).
- **Identité** : `implementation_hash`, le condensat de tous les fichiers dont dépendent ses produits (`build.rs`), identique pour deux compilations des mêmes sources, quelle que soit la date (`Motor/packages/asset-compiler-rust/src/lib.rs:106-110`).
- **Temps de compilation** : **non publiés** par la géométrie seule par million de triangles (reprise de la section 9). Chiffres de contexte relus : une cuisson de la scène Emerald (0,8 Go de glTF) prend environ **quatre minutes** et Bistro (1,1 Go) **huit**, à 8 Go de RAM et quatre fils, d'après le README du site (`Site/README.md:46-51`). La mire `far-district` compile dans la page un quartier d'environ **880 000 triangles source**, « près du million qu'une page peut compiler dans ses 3 Gio en un temps qu'un lecteur attend » (`Motor/bench/kit/charts/far-district.ts:9-13`).

**Déterminisme.** Tout est ordonné par identité, jamais par fin de tâche ; l'ordre des travaux et la mémoire n'entrent dans aucune clé ; le compilateur écrit les mêmes octets sur toute machine, hors l'octet de texel de deux GPU (reprise de 1.2 et 6.3 ; `Motor/docs/compiler/hlod/gpu-baking.md:47-48`).

---

## 3. Ce que le moteur natif peut en tirer

> Proposition. Un architecte écrira le design ; le mainteneur le valide. Rien ici n'impose une architecture.

### 3.a Une liste de mires pour le moteur natif, une par phénomène

Principes tirés de la lecture (à peser, pas des obligations) : **une mire = un petit monde fait par du code, dont la bonne image est connue** ; **une preuve qui échoue si le problème revient** ; **un mutant nommé qui la fait virer au rouge** ; **un régime joué à un niveau de qualité nommé** ; **un plancher A/A** ; **des seuils qui ne font que baisser** ; et ce qui est propre au natif : la mire peut mesurer **la présentation réelle** (voir 3.d).

Pour chaque ligne : la scène, ce qu'on mesure, par quoi, et d'où vient l'idée. « Web » = une mire de Trillion3D citée plus haut. « Rien » = pas de mire web.

| # | Phénomène | Scène proposée | Ce qu'on mesure | Par quoi | Origine de l'idée |
|---|---|---|---|---|---|
| M1 | **Mouvement et reprojection** | un mobile coloré qui traverse une pièce neutre à plusieurs vitesses, puis la caméra qui tourne avec un pilier devant ; plus un saut de caméra qui ne doit **pas** être lu comme une coupure et une vraie coupure | où la reprojection rejette l'histoire : pas de traînée, pas de rejet à tort d'un pixel qui devait être gardé ; l'erreur de pose d'un objet transmis de l'étage de simulation à l'image (une image de retard) | image (écart à une image de vérité sans histoire) et un nombre (retard de pose en images) | web : `temporal-resolve`, `fine-detail` (stations 5 à 8), instrument `van-pose` |
| M2 | **Images fantômes** | les mires de traînée, une par histoire gardée (lissage temporel, lumière indirecte, ombres en cache, reflets, ombre de contact, brouillard volumétrique) et la rue qui les mêle | la signature de l'objet sur les pixels quittés, après l'arrêt et en mouvement ; zéro images de retard (ordre du mainteneur) | image : écart au jumeau ou au monde frais, tolérance tirée du moteur | web : famille A, `car` ; le jumeau et la présence sont des méthodes |
| M3 | **Lumière directe** | une salle noire à lumières locales de portées minuscules et énormes, rectangles, motifs, plus le « four » de matières (sphères du miroir au mat dans une boîte aux murs lumineux) | conservation d'énergie (le four disparaît dans son mur), forme d'un reflet de source jamais écrêtée, image contre un rendu de référence | image (écart à une référence au moteur de vérité du natif) | web : `many-lights`, `material-wall` |
| M4 | **Lumière indirecte** | une pièce blanche à murs rouge et vert, une colonne qui glisse ; des pièces scellées (murs minces, porte entrouverte, pièce éclairée par une perle) ; un couloir en S à deux rebonds | la teinte contre une référence ; aucune fuite dans la pièce noire ; la teinte suit un mobile sans traînée ni va-et-vient | image et teinte chiffrée contre un rendu de référence à très grand nombre d'échantillons | web : famille B, `bounce-rooms` ; la preuve de teinte y est **encore due** |
| M5 | **Reflets** | un hall à colonnes qui quittent l'écran, un côté jamais vu, miroir face à miroir, onze rugosités, lointain | un reflet ne disparaît pas quand ce qu'il montre sort de l'écran ; la rugosité s'élargit avec la distance ; contre une référence | image | web : `reflection-hall`, `mirror-reflection`, `rough-reflection` |
| M6 | **Ombres** | une cour d'un kilomètre sous un soleil bas ; casters plus minces qu'un texel ; contact aux pieds de 167 colonnes ; mobiles sur sol immobile (le cache ne jette que les pages qu'ils traversent) ; pénombre | trous, tirets, acné, fuites, bandes ; la fin d'une ombre ; coût selon la charge | image contre référence, et un nombre de pages redessinées par image | web : `shadow-yard`, `shadow-cache`, `contact-shadow` |
| M7 | **Niveaux de détail d'un objet** (les sauts visibles) | les cinq baies de `dense-geometry` : avenue de 31 arrêts de 2 m à 5 km, fissures, « popping » d'un nœud, coutures, fin et disjoint, murs minces ; plus un nœud qui tourne dans une approche lente | un saut = la différence entre deux images consécutives d'un même objet qui change de niveau, contre ce que donnerait le mouvement seul ; couverture de ce qui est mince ; zéro trou ; le niveau choisi loin, **gelé**, doit paraître grossier de près (la preuve que le gel marche) | image (différence entre deux images, écart à la vérité) et compteurs de clusters et de triangles | web : `dense-geometry` (jugée à l'œil, preuve due) |
| M8 | **Niveaux de détail du monde** (transitions, chargement) | un quartier de plusieurs kilomètres, chaque cellule d'une couleur forte, coutures qui traversent les bordures, intérieurs éclairés, choses fines, une conduite rapide où les cellules arrivent à temps ou non | pas de cellule manquante, pas de mauvais mandataire, pas de fuite de lumière par un intérieur fusionné, pas de saut visible à la bascule ; temps jusqu'à la première image ; cellules voulues non résidentes | image, comptes de trous, et temps | web : `far-district` (jugée à l'œil, preuve due) |
| M9 | **Scintillement** | un mur de cartes d'essai de détail plus fin qu'un pixel (étoile, plaque de zone, barres, fils, perles, voie de moiré à angle rasant) ; immobile, panoramique lent, coupure | part des pixels d'une vue immobile qui scintillent de plus de 3, 10 et 25 niveaux sur 255 ; pas de faux anneaux ni de franges | nombre (la part) et image | web : `fine-detail` et les nombres `still.over3|10|25` du banc de fantômes |
| M10 | **Cadence et temps d'image tenus** | un monde avec deux curseurs, charge GPU et charge CPU ; un cube qui devient dix mille cubes | l'intervalle entre images **présentées** (médiane, 95e percentile, max), l'attente du GPU, la cadence | nombre : sur l'écran réel, aux paires de charges ; coût mesuré contre ce qu'on dessine (règle `travail ≤ a·contenu + b`) | web : `cadence`, `cube`, `cube-budget` |
| M11 | **Latence** | un objet piloté par une entrée, sur un fond à repères | délai entre la commande et l'image qui la montre | un nombre | **rien** (aucune mire web de latence lue) |
| M12 | **Lois d'échelle** | un monde généré de 1 000 à 1 000 000 d'objets, des écrans de 1/4 à l'écran entier, des lumières, des distances | le travail d'une image est borné par la vue, pas par le monde | une table d'exposants | web : `laws/` (pas des mires, mais des mires pour le coût) |
| M13 | **Coût au repos** | le cube immobile ; une vue vide | une passe qui suit le changement ne fait rien où rien n'a changé | un nombre de travaux | web : `cube-budget` |

Remarque d'ordre : DEC-285 demande des mires pour le mouvement, la lumière directe et indirecte, le fantôme, les reflets, les ombres, le LOD, le HLOD, la lumière indirecte et surtout l'optimisation. Les lignes M1 à M9 sont les phénomènes visuels ; M10 à M13 sont l'optimisation.

### 3.b Ce qui se reprend comme notion du compilateur, et ce qui ne se reprend pas

**Notions à peser :**

- *Une cellule de HLOD se construit toujours à partir des objets d'origine, jamais du niveau d'en dessous* : les niveaux se construisent côte à côte, et l'erreur ne s'accumule pas de niveau en niveau (`Motor/docs/compiler/hlod.md:15-19`). Origine à établir (le choix est ici attesté, sa provenance non) ; le principe se pèse.
- *Clé de cellule par contenu*, qui exclut la RAM et les fils, avec reconstruction de la cellule modifiée et des seules cellules au-dessus (`incremental-builds.md:36-45`) : un export qui ne refait que ce qui a bougé. Du mainteneur (classe 3 d'après la reprise de 12.0 : « cache adressé par contenu »).
- *Le compilateur écrit les mêmes octets partout* : l'ordre par identité, jamais par fin de tâche ; la clé ne contient ni la RAM ni les fils ni le GPU de cuisson.
- *Le plafond de l'atlas automatique* par distance de dessin, et l'abaissement dit, jamais silencieux (`layer-settings.md:28`, `:35`).
- *Chaque dérive est nommée* : un groupe qui ne se réduit pas est compté, un tampon qui déborde le dit (reprise 1.2) ; le natif a besoin du même compte pour que ses mires puissent affirmer « aucun trou ».
- *Un constructeur « volume » pour le lointain* : le champ de distance signé, l'effondrement qui garde le volume, et le transfert des matières par rayons, qui évitent les trous d'une simplification de surface sur des coques fines (`simplified-layers.md:15-39`). Technique publiée en général ; sa forme précise chez eux [à vérifier : origine].
- *Les briques de voxels aux niveaux lointains* : seulement là où ses voxels tiennent mieux l'erreur que ses triangles (`voxels-far-away.md:22-23`).
- *Le compilateur peut tourner dans la page pour des mondes faits par code* : utile aux mires, qui donnent ainsi un HLOD à un monde sans asset.

**Ce qui ne se reprend pas :**

- Les **noms et valeurs du HLOD** (couches, constructeurs `instanced`, `merge`, `approximate`, `voxel`, `simplify`, partitions `hashSet` et `spatialHash`, grille 128 m chargée à 256 m, chargement spatial, distance de dessin) : repris du moteur de bureau de référence (classe 1) (section 3.e du présent document et 12.0 de l'étude de géométrie).
- Le **simplificateur**, la **partition en clusters** par bisection de graphe, la **forme de la hiérarchie** (groupes simplifiés à bords verrouillés), l'**arbre de culling à 4 enfants** : classe 1.
- La **bascule HLOD par seule distance** (une cellule voulue quand la source de streaming est à moins de la portée de la grille) : c'est la forme de la référence ; l'étude de géométrie 4.4 note que la distance fixe la bascule, non une erreur projetée. Le natif choisit : voir Q-3.
- **Une limite du web** : le seul périphérique GPU sans tête **dans une seule liaison de stockage** (`gpu-baking.md:20-21`) est un plafond de la cuisson actuelle ; à l'export web : les limites du navigateur (liaison de stockage, atomiques 64 bits absents → raster logiciel en deux phases, reprise de D-section 8 fin) ne bornent pas le natif.
- Les **licences** : la crate du compilateur est sous PolyForm Noncommercial, hors de notre liste ; on n'importe rien (DEC-077) ; certaines dépendances restent non vérifiées (2.6).
- **Les chiffres de cadence du moteur web** (21 à 55 ms de GPU à l'échelle 0,5 sur un M2 Max, 1.8) ne sont pas une cible : le natif doit les battre.

### 3.c Les difficultés rencontrées qui valent d'être connues avant de concevoir

Du journal D-1 à D-21 de l'étude de géométrie (reprise, non relu), ce qui concerne directement les mires et le HLOD : D-1 (fissures de bord entre tuiles), D-6 (niveaux fusionnés qui redessinent les mêmes triangles à toute distance), D-11 (trous pendant le chargement), D-13 (listes de la coupe saturées), D-19 (sauts de niveau HLOD : un parent par-dessus son enfant, ou une paire coplanaire ; correction : bascule atomique en une image, échauffement de la géométrie et des textures, première image bloquée tant que les racines des cellules voulues ne sont pas là). Lues ce jour dans les mires :

1. **Une traînée ne se trouve pas dans une scène lourde.** Un mouvement qui ne passe pas dans une pièce neutre sans couleur ne dit pas quelle passe a gardé l'histoire. D'où l'isolation (1.2) ; d'où la mire de la rue, qui juge leur **rencontre** (`Motor/bench/kit/charts/car.ts:9-17`).
2. **Les mouvements ne sont pas les mêmes à 12, 30 et 120 images par seconde.** Un plafond de cadence allonge la traînée sans changer le rythme ; il faut jouer plusieurs cadences, vitesses et le régime de la page avec échelle de rendu qui bouge (`Motor/tests/gpu/ghost/ghostProof.ts:65-93`). Et un monde ouvert au niveau `auto` de Node n'a pas les niveaux d'un navigateur de la même machine.
3. **Une preuve peut ne rien lire et passer.** D'où les échecs par nom (un cas lu à aucun instant, un mouvement sans sillage, une vue qui n'a pas tenu) (`Motor/docs/TESTS.md:298-305`).
4. **Une erreur sous le plancher A/A n'est pas une mesure** ; deux parties du même chemin doivent donner zéro (`Motor/docs/TESTS.md:188-193`).
5. **Le temps d'image ne se somme pas passe par passe** : les passes se recouvrent sur le GPU ; le banc réserve le temps partagé à la première encodée ; « le temps par passe dit où, jamais combien : comparer les totaux d'image » (`Motor/CONTRIBUTING.md:33-34`, `Motor/bench/runner/README.md:196-211`).
6. **La cadence ne se mesure pas avec une horloge virtuelle** ; la mire de cadence demande un navigateur et un écran (`cadenceCheck.ts:1-5`).
7. **Une preuve de coût compte le travail, pas le temps** : les règles « au repos » et « vue vide » ont déjà attrapé du travail refait à chaque image (`Motor/tests/gpu/cost/cube-budget.gpu.ts:5-31`).
8. **Les mires dures n'ont pas encore de preuve** : elles se jugent à l'œil (1.4) ; Trillion3D lui-même n'a donc pas encore de test qui casse sur `far-district` ni `dense-geometry`. Le natif a l'occasion de faire mieux, mais pas de modèle chiffré à prendre.
9. **Les teintes de rebond sont estimées à la main**, la preuve contre une référence est due (1.3).
10. **Un export atlas peut dépasser 2 Gio** (D-8) et l'atlas HLOD a connu une gouttière qui prend le dernier texel d'une cellule (D-15).

### 3.d Ce qui manque : les phénomènes sans mire sur le web

Lu et sans mire : **la latence** (de l'entrée à l'image) ; **la présentation réelle** (le moteur web ne la mesure que dans un navigateur par la page de site, jamais dans le banc par lots) ; **les sauts de niveau d'un objet comme différence mesurée entre images** (la mire `dense-geometry` est jugée à l'œil) ; **les cellules qui arrivent en retard sous une conduite rapide comme nombre** (jugée à l'œil) ; **la teinte de la lumière indirecte** contre une référence (due) ; **les cadences du matériel** autres que celle d'un seul écran. Non vérifiés faute de lecture : transparence très profonde au-delà de la liste par pixel, particules, eau, terrain et végétation [non lus : aucun fichier de mire ne les a été relu].

Les 23 mires ne sont pas toutes lues : trois en-têtes de la famille B (`colour-bounce-lamps`, `colour-bounce-car`), les modules d'aide de chaque mire (`room.ts` en partie, `ghostWalk`, `ghostPlay`, `presencePlay`, `references`, `blocks`), le détail des preuves `tests/gpu/ghost/*.gpu.ts`, les valeurs des fichiers de seuils, les huit chemins de la mission, `bench/kit/controls.ts`, la page `chart.html` du site, `FORMAT.md` et ses pages, le code Rust du HLOD lui-même (`src/hlod/…`) restent `[non lus]`.

### 3.e Ce qui vient de l'app de référence : ne se reprend pas (T3D-10)

L'étude de géométrie dresse la liste, élément par élément (12.0 de `trillion3d-geometrie-et-lod.md`) ; cette lecture-ci en confirme et en ajoute :

| Élément | Ce que dit le source | Classe |
|---|---|---|
| Noms et valeurs du HLOD (couches, constructeurs, partitions, grille 128 m / 256 m) | reprise : commit de cuisson du HLOD de l'étude de géométrie ; relu ce jour : `hlod.md:6-17` donne les mêmes noms et valeurs | **1** : repris ; ne se reprend pas |
| Simplificateur et partition en clusters ; forme de la hiérarchie | reprise de 12.0 ; relu : le modèle d'erreur v4 est dit un « simplificateur réécrit » (`lib.rs:39-45`, reprise du reste) | **1** |
| Arbre de culling à 4 enfants ; occlusion Hi-Z en deux passes ; raster mixte | reprise de 12.0 | **1** |
| Réglages de coupe par champ, échelles de distance de dessin | reprise de 12.0 | **1** |
| Idée d'une mire, de ses seuils, de la preuve de fantôme, de l'isolation, du jumeau, de la loi de présence | rien dans le source ne dit qu'elles viennent d'une autre source ; l'ordre « zéro fantôme » est celui du mainteneur (`ghostPasses.ts:3-5`) | **3** (du mainteneur), sauf l'usage de la distance LDR-FLIP, technique publiée |
| Seuil d'erreur d'un pixel (`PIXEL_ERROR = 1`) | `laws/points.ts:12-13` le fixe ; l'étude de géométrie le range en **2** | **2** : origine à établir |
| Fenêtres de dix images autour d'une désocclusion (une avant, neuf) ; marge de 5 % + 0,002 ; plans de prises | du banc du mainteneur (`shots.ts:21-27`, `thresholds.ts:56-64`) | **3** |
| Noms de niveaux de qualité (`smooth`, `balanced`, `fine`, `max`, `cinematic`) vus aux tables de preuve | classe 2 selon `trillion3d-niveaux-de-rendu.md` 10.0 | **2** |

---

