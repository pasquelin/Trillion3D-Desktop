# Géométrie à détail infini — 3.1 à 3.6 : module, mémoire éparse, rayons, plusieurs cartes, chemins
Index : [010-geometrie-a-detail-infini-sommaire-et-validation.md](010-geometrie-a-detail-infini-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Vue d'ensemble

La géométrie dense de `014` choisit une coupe de la hiérarchie à chaque image, la dessine et lit ses
blocs du disque. Ce design s'y branche à quatre endroits, sans changer ses règles :

1. **sous la réserve** : la mémoire éparse remplace la sous-allocation là où la carte l'a ;
2. **à la lecture d'un sommet** : peau, formes, courbes, relief et décalage par la matière modifient la
   position lue, dans les deux dessins, la surface et les rayons, par une seule bibliothèque ;
3. **au choix d'un paquet** : bornes animées, bornes de relief, classe de raster, briques au loin ;
4. **après la coupe** : une coupe de rayons et ses structures, pour les modules qui tracent.

```
construction (t3dd_geometry, hors de l'image)
  hiérarchie (014) ─► os par paquet, sommet source représentant, pièces, briques, bornes de relief
                                       │
image (t3dd_virtual_geometry, sur la carte)
  poses et écarts de formes (019) ─► bornes animées ─► coupe (014) ─► classes de raster
                                                         │                 │
                                    découpe du relief ◄──┘                 ▼
                                                          dessin du circuit / dessin logiciel (014)
                                                         │
                                  coupe de rayons ─► structures par paquet ou par instance
                                                         │
                                         025 (ombres), 022 (éclairage), trace-de-chemins, 370
```

Le module `virtual_geometry` vit dans `t3dd_virtual_geometry` (couche 3, au-dessus de
`t3dd_renderer`). La construction vit dans `t3dd_geometry`, crate pure, hors de l'image.

### 3.2 Module au choix et sous-modules (DEC-101)

`virtual_geometry` est un **module au choix**. Il demande le sous-module `render_dense` de `014`.
Sans lui, il refuse de se charger : `virtual_geometry.needs_dense`. Il porte sept sous-modules, chacun
au choix, chacun pris ou non par le projet.

| Sous-module | Ce qu'il porte | Pris par défaut dans un nouveau projet ? | Raison |
|---|---|:---:|---|
| `dense_programmable` | matières à masque, à décalage de sommets, à décalage de profondeur, à deux faces | oui | sans lui, ces paquets passent au circuit seul (`014`) ; cas courant |
| `dense_deform` | peau, formes, courbes sur maillage dense | oui | personnages denses ; le film |
| `dense_foliage` | aire gardée, pièces ; briques après le conseil | oui (aire et pièces) ; briques non | les arbres de 030 |
| `dense_displace` | relief par la matière | oui | rochers et murs de 030 |
| `dense_sparse` | mémoire éparse ; décodage par la carte par défaut | oui | gratuit là où la capacité manque : le repli de `014` tourne |
| `dense_rays` | géométrie de la coupe pour les rayons | oui si un module qui trace est pris (022, 025, `trace-de-chemins`) | sans traceur, rien à servir |
| `dense_multi_gpu` | plusieurs cartes | non | rares machines ; choix explicite |

| Cas | Ce qui se passe |
|---|---|
| projet qui ne prend pas `virtual_geometry` | aucun code dans le jeu livré (option de compilation de `t3dd_virtual_geometry`) ; aucun réglage `render.dense.<sous-module>.*` ; les commandes répondent `module.absent` ; un maillage qui demande peau, formes ou relief reste dans la géométrie dense sans eux, et `render.mesh.get` le dit |
| sous-module non pris | ses passes, recettes, réglages et commandes n'existent pas ; ses données cuites sont ignorées à la lecture, sans coût |
| sous-module pris, éteint en marche | aucune passe ; ses tampons sont rendus au point de service suivant ; il se rallume sans redémarrage (`GDI-F5`) |
| scène qui nomme un réglage d'un sous-module absent | refus au chargement, `setting.unknown` (163) |

Essai : `off_virtual_geometry_declares_no_pass_and_no_setting`, et un essai par sous-module.

### 3.3 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

Tout se lit au démarrage : capacités de la carte (`010`), mémoire, nombre de cartes, présence des
rayons. Aucun trait de la machine de mesure n'est supposé.

| Machine | Ce que donne la règle |
|---|---|
| appareil sans rayons matériels ni mémoire éparse (vieux téléphone, navigateur, M1) | `dense_rays` sans structure : le traceur reçoit le repli réduit, ou rien s'il n'y a pas de traceur ; réserve sous-allouée de `014` ; relief à taux plus grossier par le niveau `minimal` ou `low` ; briques par le dessin logiciel en deux passes |
| petite mémoire | le cache de relief et les tampons de rayons sont dans le budget de `014` (règle par pixel) ; au-delà, ils se vident en premier, comptés |
| peu de cœurs | la construction (os, formes, briques) suit la famille de service ; aucune tâche de l'image n'est neuve |
| carte récente à rayons, Direct3D 12 ou Vulkan | structures par paquet si l'API les accorde ; sinon par instance |
| plusieurs cartes | §3.6 |
| écran à haute cadence | aucune passe neuve à l'arrêt (D16) ; budgets en millisecondes suivent la période visée (`010`) |

### 3.4 Mémoire éparse et décodage par la carte (`dense_sparse`)

**Le problème.** La réserve de blocs de `014` est un grand tampon sous-alloué par plages. Elle grandit
par pages ; la place perdue de l'allocateur se compte ; la croissance au-delà d'une page demande une
page neuve. Sur une carte qui a la mémoire éparse, une **plage virtuelle réservée une fois** peut
recevoir de la mémoire par pages, sans copie et sans déplacer un bloc.

**Ce que fait ce design.**

1. Au démarrage, `dense_sparse` lit la capacité (`010`, `R-GDI-2`) : tas à placement et ressources
   éparses à placement sous Metal 4 (Apple8 et plus) ; ressources réservées sous Direct3D 12 ; liaison
   éparse sous Vulkan. Il lit aussi la taille de page : 16, 64 ou 256 Kio sous Metal, 64 Kio sous
   Direct3D 12, la granularité lue sous Vulkan.
2. Il réserve une plage virtuelle de `render.dense.sparse.virtual_mib` (règle : le plus petit de
   quatre fois le budget résident de `014` et de la plage que la carte accorde).
3. L'allocateur à sous-classes de `010` reste le même. Il rend des décalages dans la plage. Quand une
   plage neuve touche une page sans mémoire, `dense_sparse` y lie une page **au point de service**,
   par la file de commandes, sans attente. Une page vidée de tous ses blocs perd sa mémoire après
   `render.dense.sparse.unmap_delay_images` images.
4. **La mémoire éparse est le défaut là où l'API l'accorde** (point 5 de `014`, DEC-264).
   `render.dense.sparse.backing = auto` prend `sparse` dès que la capacité est lue. La sous-allocation
   reste le chemin là où la capacité manque (web, vieux appareils, DEC-142). **Le banc garde** :
   `bench/rendu-dense` (place perdue, temps de liaison, images par seconde) écrit la table de
   politique ; une ligne ne rend la sous-allocation à une plateforme que sur une perte mesurée, dite par
   `render.dense.status` avec sa raison. Sans mesure, rien ne change : `sparse` là où l'API l'accorde.

**Le décodage des blocs par la carte comme défaut.** `014` (point 4.8) a écrit les chemins de décodage
sur la carte là où l'API les porte, et a laissé à P10 d'en faire le défaut **sur toutes les API**.
Règle : `render.dense.disk_codec = auto` choisit déjà la couche par plateforme ; ce design ajoute
`render.dense.sparse.decode_on_gpu = auto`, qui **prend la carte partout où l'API porte le chemin**.
Le décodage par le processeur reste seulement là où la carte ne le porte pas. **Le banc garde** :
`bench/rendu-dense` mesure à image égale (temps de carte compté dans C-10, arrivée du détail) ; une
ligne de la table ne rend le processeur à une plateforme que sur une perte mesurée, dite avec sa
raison. Sur une machine à mémoire unifiée, la même règle vaut ; rien n'est supposé.

**Ce qui ne change pas.** La règle de fermeture, l'ordre « plage prise, bloc écrit, case résidente »,
les âges, les retraits : tout reste celui de `014`. Essai `sparse_and_suballocated_give_the_same_cut`.

### 3.5 Rayons sur la coupe (`dense_rays`)

**Ce qu'Unreal fait** (étude `001` §4.3) : repli par défaut ; sinon une coupe par instance de rayons,
diffusée dans des tampons, et une structure reconstruite ; budget de 8 × 10⁶ triangles par image ;
tampon intermédiaire de 1 Gio ; une page arrivée invalide les structures qui en dépendent (`NAN-F13`).

**Ce que fait ce design.** Il produit une seule chose : une **géométrie de rayons**, consommée par
tout module qui trace. Il ne trace rien lui-même.

#### 3.5.1 La coupe de rayons

- **Une coupe par maillage** par défaut. Elle se choisit avec la règle de `014` (`refine`), vue depuis
  la caméra principale, au seuil `render.dense.rays.error_px` (pixels de sortie). Hors du champ, le
  seuil croît par `render.dense.rays.offscreen_scale` : un reflet ou une ombre d'un objet hors de
  l'écran n'a pas besoin du détail fin.
- **Une coupe par instance** seulement pour les instances à moins de `render.dense.rays.near_m`
  mètres de la caméra, au plus `render.dense.rays.near_instances` : là, une coupe partagée serait trop
  grossière.
- **Erreur bornée, pas de reconstruction par image.** Une coupe de rayons garde ses paquets tant que
  l'erreur de chacun, vue d'ici, reste entre `error_px × (1 − tolérance)` et
  `error_px × (1 + tolérance)` (`render.dense.rays.tolerance`). Hors de cette bande, seuls les groupes
  sortis changent.
- **Résidence.** La coupe de rayons ne lit que des blocs résidents. Elle ne demande rien au flux par
  défaut (`render.dense.rays.requests = off`) : les demandes de la vue suffisent. Le réglage `on`
  existe pour le film.

#### 3.5.2 Trois chemins de structures, choisis par capacité

| Chemin | Quand | Comment | Coût d'une page qui arrive |
|---|---|---|---|
| `clusters` | l'API accorde les structures par paquet (Direct3D 12 aperçu du 2026-10-28, modèle 6.10 ; `VK_NV_cluster_acceleration_structure`) | une structure par paquet résident, construite **une fois** à son arrivée, par un lancement indirect dont les arguments sont écrits par un calcul ; une structure basse par coupe, faite de références ; structure haute partitionnée (une partition par cellule de 372). Plafond de l'API : 256 triangles et 256 sommets par paquet ; nos paquets de 128 triangles passent sans découpe. Un paquet animé passe par un **modèle de paquet** (§3.5.5) | les seuls paquets arrivés ; la structure basse de la coupe se refait par références, sans retriangulation |
| `dgf` | Vulkan avec `VK_AMDX_dense_geometry_format` | les blocs DGF de la coupe vont **directement** à la construction de la structure basse, sans décodage dans un tampon de rayons ; les blocs se transcodent depuis notre format compact au point de service (le disque ne change pas) | les seuls blocs arrivés ; transcodage compté |
| `instances` | les rayons existent, pas les structures par paquet (Metal, cartes sans l'extension) | une structure basse par coupe partagée, construite depuis les paquets de la coupe décodés dans un tampon de rayons ; refaite **en fond, sous budget de temps**, l'ancienne sert jusqu'à l'échange ; mise à jour par réajustement quand seules les positions bougent (peau). Sous Metal, options de construction lues de `MTLAccelerationStructureUsage` : `preferFastIntersection` pour la coupe proche qui dure, `minimizeMemory` pour la coupe lointaine (`render.dense.rays.metal_usage`, choisi par `bench/rayons-coupe`) | les groupes sortis de la tolérance, au plus `render.dense.rays.build_ms` de carte par image |
| `fallback` | rayons sans budget, ou choix du projet | le maillage de repli réduit, tiré de la hiérarchie à l'erreur `render.dense.rays.fallback_error_m`, construit une fois | aucun |

Le choix : `render.dense.rays.path = auto` prend `clusters`, puis `dgf`, puis `instances`, puis
`fallback`, selon la capacité lue et la table de politique écrite par `bench/rayons-coupe`. Tant que
l'API par paquet de Direct3D 12 est en aperçu, `auto` ne la prend pas ; `clusters` se demande par le
réglage (question 2 du §13.5). De même, tant que `VK_AMDX_dense_geometry_format` reste provisoire,
`auto` ne prend pas `dgf` : le chemin est écrit et se demande par le réglage (DEC-142).

#### 3.5.3 Budget en temps, pas en triangles

Le budget est `render.dense.rays.build_ms` (millisecondes de carte par image, mesurées par les
horodatages de `010`). Une construction trop longue se coupe en morceaux d'une coupe ; le reste attend
l'image suivante ; l'ancienne structure sert. Le budget de mémoire de travail
`render.dense.rays.scratch_mib` grandit au point de service, jamais dans l'image.

#### 3.5.4 Ce qu'un rayon touché rend

Un rayon touché donne (paquet, triangle). Le traceur décode le point par la **même bibliothèque** que
le tramage (`compact.slang` de `014`, plus les lecteurs de peau, de formes et de relief de ce
design). Les attributs d'un reflet sont donc ceux de l'image directe. Là où l'API lit les positions dans
la structure (modèle 6.10), le traceur s'en sert pour la normale géométrique. Essai
`ray_hit_decodes_like_raster`.

#### 3.5.5 Peau, formes, relief, matières programmables et rayons

- **Peau et formes** : chemin `instances` par réajustement. Chemin `clusters` par **modèles de
  paquet** (DirectX aperçu, OptiX 9) : la topologie de chaque paquet animé se construit une fois en
  modèle, avec une boîte limite des positions futures tirée des bornes sûres (§3.8.1). À chaque pose
  qui change, un calcul écrit les positions courantes, et la carte **instancie** le modèle en structure
  de paquet. Rien ne se reconstruit. Une instance figée (au loin, §3.8) garde sa structure.
- **Feuillage animé, candidat du banc** : les cages tétraédriques d'AMD (Gruen et coll., TOG, juillet
  2026). La géométrie fixe de la plante se trace dans une cage animée par la peau ; aucune structure ne
  se met à jour par plante. `bench/rayons-coupe` les compare aux modèles de paquet sur la forêt de
  l'exemple (temps de préparation, temps de tracé, mémoire, écart FLIP). Retenues seulement sur gain
  mesuré, et après l'avis du conseil en brevets (lot `...-brevets`).
- **Relief** : la coupe de rayons reçoit le relief découpé jusqu'à `render.dense.rays.displace_levels`
  niveaux de découpe (0 : surface de base, l'écart borné et dit). Les paquets découpés d'une instance
  animée passent aussi par des modèles de paquet (topologie de grille fixe par facteur). **Option** :
  `VK_NV_displacement_micromap` attache une micro-carte de déplacement aux triangles ; extension
  provisoire et dépréciée au profit de `VK_NV_cluster_acceleration_structure` : citée, non prise par
  `auto`. Le relief du sol reste à 030 (`R-TV-21`).
- **Briques** : les rayons reçoivent les triangles du dernier niveau avant les briques, l'écart dit
  (question 1 du §13.5).

**Ce qu'un rayon voit d'une matière programmable.** La règle : un rayon voit la même forme que le
tramage, à la distance d'extinction près.

| Bit de la classe (§3.7) | Ce que voit un rayon | Comment |
|---|---|---|
| `masked` | les trous du masque | **micro-cartes d'opacité** (DXR 1.2 ; `VK_EXT_opacity_micromap`, promue en `VK_KHR_opacity_micromap`) : 2 ou 4 états par triangle, **cuites depuis la fonction de raster** de la matière (`R-GDI-4`), par paquet, à l'arrivée du paquet ; une partie « inconnue » appelle le test d'opacité. **Repli** (Metal, cartes sans micro-cartes) : un test d'opacité au rayon qui lit la même fonction de raster. Au-delà de `render.dense.programmable.mask_fade_px`, le paquet se trace plein (`masked` éteint), comme au tramage |
| `vertex_offset` | la forme décalée | les **positions décalées** s'écrivent dans la coupe de rayons : le calcul qui écrit les positions des modèles de paquet (ou le tampon de rayons du chemin `instances`) applique la fonction de raster ; une version de décalage par instance déclenche la mise à jour, seulement si le décalage dépend du temps ou d'un paramètre changé. Au-delà de `render.dense.programmable.offset_fade_px`, les positions de repos servent |
| `depth_offset` | la surface sans décalage de profondeur | un décalage de profondeur n'a pas de sens pour un rayon ; l'écart est borné par l'amplitude déclarée et dit ; au-delà de `render.dense.programmable.depth_offset_fade_px`, il s'éteint aussi au tramage |
| `two_sided` | les deux faces | le drapeau « sans élimination de face » par géométrie ; une matière à une face garde l'élimination demandée par le traceur |

022 possède la structure partagée des rayons. Elle porte les bits de masque par instance et par sorte
de rayon, et la liaison des micro-cartes. 021 donne la coupe de rayons par maillage et cuit ce qui y
entre : positions décalées, micro-cartes, drapeau de faces. Demande `R-GDI-12` à 022 : porter ces
positions décalées et ces micro-cartes dans sa structure, sans les recalculer.

#### 3.5.6 Le contrat donné aux traceurs

`dense_rays` publie, par vue de traceur, une **table de géométrie de rayons** (`RayGeometryTable`) :
adresse de la structure haute, version, liste des instances et de leurs coupes. Un traceur ne lit que
cette table. Le contrat s'écrit dans 022, 025 et `trace-de-chemins` par la demande `R-GDI-6`.

### 3.6 Plusieurs cartes (`dense_multi_gpu`)

`010` §3.19 ouvre plusieurs cartes. Le rendu alterné est rejeté (latence). Ce design suit **une carte
par rôle** :

- la carte principale garde la vue, la coupe et le dessin ;
- une carte secondaire peut porter les structures de rayons, les pages d'ombre (025) ou le décodage des
  blocs ; le rôle se choisit par `render.dense.multi_gpu.roles`, défaut : aucun ;
- un bloc se lit **une fois** du disque ; il s'envoie à chaque carte qui le demande ; chaque carte a sa
  propre réserve et sa propre résidence ; la règle de fermeture vaut par carte ;
- les données partagées entre cartes passent par les allocations partagées de `010` quand elles
  existent, sinon par copie au point de service.

Essai `second_card_reads_each_block_once`. Bloqué et dit sans seconde carte (`PathState`).

### 3.6 bis Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|--------|-----------------|------|
| mémoire éparse sous la réserve | ressources réservées, tuiles de 64 Kio | liaison éparse, granularité lue | tas à placement, Metal 4, Apple8 et plus ; page lue (16, 64, 256 Kio) | kit | WebGPU : absent | réserve sous-allouée de `014` | Metal : mesuré ici ; autres : conçus sans être mesurés |
| décodage des blocs par la carte | GDeflate par DirectStorage (`014`) | `VK_EXT_memory_decompression`, sinon calcul | calcul sur la carte, ou file d'entrées-sorties de Metal | kit | calcul | tâches de fond (`014`) | Metal : mesuré ici |
| structures de rayons par paquet | aperçu du 2026-10-28, modèle 6.10 | `VK_NV_cluster_acceleration_structure`, `VK_NV_partitioned_acceleration_structure` | absentes (à vérifier) | kit | absent | structures par instance | conçu sans être mesuré |
| modèles de paquet (paquets animés) | aperçu du 2026-10-28 | `VK_NV_cluster_acceleration_structure` (modèles lus comme capacité) | absents | kit | absent | réajustement par instance | conçu sans être mesuré |
| blocs DGF à la construction | absent | `VK_AMDX_dense_geometry_format` (provisoire, éteint dans `auto`) | absent | kit | absent | `clusters` ou `instances` | conçu sans être mesuré |
| micro-cartes d'opacité | DXR 1.2 | `VK_EXT_opacity_micromap` / `VK_KHR_opacity_micromap` | absentes | kit | absent | test d'opacité au rayon | conçu sans être mesuré |
| deux niveaux d'instances en plus (pièces) | absent | `VK_AMDX_multi_level_acceleration_structure` (provisoire, éteint dans `auto`) | absent | kit | absent | pièces aplaties dans la coupe de rayons | conçu sans être mesuré |
| structures de rayons par instance | DXR | `VK_KHR_acceleration_structure` | rayons de Metal, sur les cartes qui les accordent | kit | absent | maillage de repli réduit | Metal : mesuré ici si la carte trace ; autres : conçus |
| positions lues dans la structure | modèle 6.10 | lu comme capacité | à vérifier | kit | absent | décodage par `compact.slang` | conçu |
| dessin logiciel des matières programmables et des briques | atomiques 64 bits (`014`) | idem | Apple8 macOS et plus (`014`) | kit | WebGPU : deux passes de 32 bits | plan B de `014` | Metal : mesuré ici |
| découpe du relief par calcul indirect | oui | oui | oui | kit | WebGPU : oui, sans cache | relief coupé (surface de base) | Metal : mesuré ici |
| plusieurs cartes | adaptateurs lus | groupes de cartes lus | plusieurs cartes d'un Mac Pro, lues | sans objet | sans objet | une carte | conçu sans être mesuré |

### 3.6 ter Vue d'ombre « profondeur seule » (`R-OM-11` de 025)

**Qui possède quoi.** La hiérarchie, la coupe et le dessin des petits triangles sont à `014`. Les
pages d'ombre, leur cache et la sélection des pages sont à 025. Ce design sert le sujet « ombres
virtuelles » du point 5 de `014` : il donne à 025 une **vue d'ombre** de la coupe.

**Ce que la vue rend.**

- **Profondeur seule** : ni identifiant de triangle, ni attribut. La recette de la vue écrit la seule
  profondeur ; une classe de raster (§3.7) y garde son masque et son décalage, à leurs distances
  d'extinction.
- **Par lots de pages** : 025 donne une liste de pages cibles par lot ; la vue choisit les paquets dont
  la boîte projetée touche une page du lot, puis les dessine dans ces pages seules.
- **Seuil d'erreur** : le seuil des paquets de la vue d'ombre se lit dans `shadows.pages.lod_bias`
  (réglage de 025). Ce design n'en déclare pas de copie.
- **Journal** : un changement de paquets (arrivée, retrait, pose, relief) laisse sa boîte dans le
  journal des changements de `014` ; 025 invalide ses pages par ce journal.
- **Forme la plus fine** : une ombre ne dessine jamais plus grossier que la forme résidente la plus
  fine (`R-GDI-5`).

Sans ce module, 025 lit les paquets de `014` par la même sélection. Lot
`geometrie-a-detail-infini-vues-d-ombre`. Essais `shadow_view_writes_depth_only`,
`shadow_view_reads_lod_bias`, `cut_change_logs_its_box`.
