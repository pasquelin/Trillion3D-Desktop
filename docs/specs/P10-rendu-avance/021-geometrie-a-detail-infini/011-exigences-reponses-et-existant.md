# Géométrie à détail infini — 2. Exigences, réponses, existant, défauts locaux
Index : [010-geometrie-a-detail-infini-sommaire-et-validation.md](010-geometrie-a-detail-infini-sommaire-et-validation.md)

## 2. Exigences reprises des specs

### 2.1 Exigences de l'étude d'Unreal (`001`, §14)

La géométrie dense de `014` sert déjà une part des exigences (partie `016`, point 13). Ce design
reprend la liste entière : chaque ligne dit qui la sert.

| Exigence | Servie par | Section |
|----------|-----------|---------|
| `EX-1` hiérarchie monotone, sans fissure, construction annulable et déterministe | `014` point 4.1 | — |
| `EX-2` limites dites, refus clair | `014` ; ici, limites des os, des formes, des pièces, des briques, du relief : refus nommés (§9.6) | §3.8 à §3.10 |
| `EX-3` éligibilité interrogeable, causes par matière | `014` (`render.mesh.get`) ; ici, classe de raster par matière et son coût : `render.dense.material.cost` | §3.7 |
| `EX-4` choix du détail sur la carte, compensé pour l'agrandissement | `014` point 4.3 | — |
| `EX-5` occlusion en deux passes, tampon de visibilité | `014` point 4.5 | — |
| `EX-6` deux dessins, forçage pour le diagnostic | `014` (`micro_raster`) ; ici, les matières programmables suivent la même règle | §3.7 |
| `EX-7` Metal sans shaders de maillage ni garantie de progression | `014` ; ici, aucune étape neuve n'attend un autre groupe | §3.4 à §3.10 |
| `EX-8` flux piloté par les demandes, budget, retrait | `014` points 4.7, 4.8 ; ici, la mémoire éparse sous la même réserve | §3.4 |
| `EX-9` épuisement dégradé et signalé | `014` ; ici, files de découpe, tampons de rayons, cache de relief : jamais de troncature muette | §3.5, §3.10 |
| `EX-10` scène immobile moins chère | `014` (D16) ; ici, peau, découpe, rayons gardés | §3.5, §3.8, §3.10 |
| `EX-11` recettes bornées et précompilées | `014` ; ici, recettes par classe de raster | §3.7 |
| `EX-12` matières programmables en passes séparées, sans coût pour les fixes | **ce design** | §3.7 |
| `EX-13` repli pour les rayons, puis la coupe | **ce design** | §3.5 |
| `EX-14` vues d'ombre à seuil propre, profondeur | `014` (ombres de P3c) ; ici, vues de 025 et version de forme | §3.5, `R-GDI-5` |
| `EX-15` tout pilotable | `014` §15 ; ici, §9 | §9 |
| `EX-16` peau et formes, ou signal visible ; arrêt au loin réglable | **ce design** | §3.8 |
| `EX-17` bornes d'un nœud animé depuis ses os, plafond dit et essayé | **ce design** | §3.8 |
| `EX-18` coupe de rayons à erreur bornée, sans reconstruction par image, budget en temps | **ce design** | §3.5 |
| `EX-19` taux de découpe, fondu, réduction au loin réglables ; débordement signalé | **ce design** | §3.10 |

### 2.2 Questions de l'étude d'Unreal (`001`, §14)

| Question | Réponse |
|----------|---------|
| `Q-1` à `Q-9`, `Q-12`, `Q-14`, `Q-15` | tranchées par `014` (partie `016`, point 13) |
| `Q-10` matières programmables admises, coût dit | toutes les classes : masque, décalage de sommets, décalage de profondeur, deux faces ; le coût de chaque classe est mesuré par `bench/rendu-dense` et dit à l'auteur par `render.dense.material.cost` (§3.7) |
| `Q-11` maillage de repli et contrat avec les rayons sous Metal | repli **réduit par défaut**, tiré de la hiérarchie (une coupe à erreur fixe), jamais une copie du maillage source ; sous Metal, la coupe de rayons par instance (§3.5) |
| `Q-13` maillages déformables : bornes recalculées ou agrandissement fixe | bornes recalculées depuis les os du nœud, sûres pour la pose (§3.8) ; agrandissement déclaré par la matière pour le décalage de sommets (§3.7) |
| `Q-16` formes de visage : avant, après, ou chemin classique | **après**, à la lecture des sommets : chaque sommet de la hiérarchie lit l'écart de son sommet source représentant, calculé par la passe de formes de 019 (§3.8) |
| `Q-17` coupe de rayons par instance ou par ressource ; tolérance ; recul de caméra | une coupe par maillage par défaut, plus une par instance proche ; réemploi tant que l'erreur reste dans la tolérance réglable ; au recul, la coupe grossit par morceaux sous budget, l'ancienne sert jusque-là (§3.5) |

### 2.3 Propositions et questions de Trillion3D (`007`)

Les propositions `EX-1` à `EX-38` et questions `Q-1` à `Q-15` de `007` concernent surtout la
hiérarchie, le disque et le lointain : `014` et 372 les ont pesées. Ce design pèse celles qui restent.

| N° de `007` | Réponse |
|---|---|
| `EX-16` (lieu de chaque décision, mémoire unifiée) | la coupe de rayons et les bornes animées se décident sur la carte ; rien ne se relit dans l'image (§3.5, §3.8) |
| `EX-30` (recettes de lointain) | 372 ; ce design fournit les briques (`R-MO-13`) |
| `EX-36` (corpus de cas dégénérés) | corpus à nous : vitres, planches, feuillage de 2 400 parties, refaits pour `bench/feuillage-couverture` |
| `EX-37` (préservation de la forme à l'artiste) | réglages de maillage `render.dense.foliage.*` ; défaut « aire » pour les maillages marqués feuillage |
| `Q-2` (cône de normales) | test de dos par paquet en option (`render.dense.backface_cone`), éteint par défaut, tranché par `bench/rendu-dense` |
| `Q-5` (fondu entre niveaux) | `014` (fondu par groupe en option) |
| `Q-6` (préservation par défaut pour le feuillage) | oui, mesurée (§3.9) |
| `Q-12` (une matière incompatible) | aucune exclusion : une classe de raster par paquet (§3.7) |

### 2.4 Demandes reçues d'autres designs

| Demande | De | Réponse |
|---|---|---|
| `R-MO-13` constructeur en briques de voxels appelable par `t3dd_world_build` | 372 | `t3dd_geometry::build_bricks` (§4), lot `geometrie-a-detail-infini-feuillage-briques` ; d'ici là, 372 garde son lointain de végétation |
| déplacement des maillages ordinaires (rochers, murs) | 030 (§3.25 bis, ligne « Relief ajouté ») | §3.10 |
| arbres par la géométrie dense quand elle est prise | 030 (`T-RND-6` pour le feuillage) | §3.9 |
| « 021 fournit les voxels » | 372 (qui possède quoi) | §3.9.3 |
| `R-OM-11` vue d'ombre « profondeur seule » : ni identifiant de triangle ni attribut ; une liste de pages cibles par lot ; seuil d'erreur des paquets de la vue d'ombre lu dans `shadows.pages.lod_bias` ; un changement de paquets laisse une boîte dans le journal de `014` | 025 (§3.17 de sa partie `008`) | **acceptée**, §3.6 ter, lot `geometrie-a-detail-infini-vues-d-ombre`. Précision : la hiérarchie de paquets, le dessin des petits triangles et les niveaux continus sont à `014`, pas à 021 ; 021 sert le sujet « ombres virtuelles » du point 5 de `014`. 025 corrige son attribution (`R-GDI-11`) |
| `R-EG-7` coupe à une erreur donnée sans dépendre de la vue de tramage ; erreur géométrique publiée par paquet ; une structure par paquet là où l'API la porte | 022 | **acceptée**, §3.5.1 et §3.5.2 ; la structure partagée des rayons (bits de masque par instance et par sorte de rayon, micro-cartes d'opacité) est à 022 ; 021 donne la coupe de rayons par maillage et cuit ce qui y entre (§3.5.5, `R-GDI-12`) |

### 2.5 Décisions reprises

| Décision | Ce qu'elle impose ici |
|---|---|
| DEC-069, DEC-323 | Unreal est le minimum à battre ; chaque gain a son banc |
| DEC-071 | rien de ce que Trillion3D tient d'Unreal (simplificateur, forme de la hiérarchie, seuils) n'entre ici |
| DEC-101 | sept sous-modules au choix ; éteints, ils ne coûtent rien |
| DEC-138 | les trois cas difficiles du brief : feuillage, objets animés, relief ajouté |
| DEC-142, DEC-148 | tous les chemins écrits ; bloqués et dits là où le matériel manque ; rien de la machine de mesure n'est supposé |
| DEC-146 | simplificateur et paquets à nous |
| DEC-264 | aucune promesse de `014` n'est retirée ; le point 5 de `014` est servi en entier |
| DEC-319 | la géométrie massive est déjà avancée en P3 ; ce design ne la refait pas |
| DEC-363, DEC-348 | cinq niveaux de rendu ; une valeur par niveau quand le réglage en a besoin |

### 2.6 Ce qui existe déjà et que ce design réutilise

| Existant | Où | Usage ici |
|---|---|---|
| sous-module `render_dense` : hiérarchie, coupe, résidence, disque, dessin logiciel | `014`, parties `013` à `016` | la base de tout ; ce design s'y branche par coutures |
| `t3dd_geometry` : construction des paquets, de la hiérarchie, format compact | `014` | reçoit les constructions neuves (os, formes, pièces, briques, bornes de relief) |
| réserve à plages sans miroir, allocateur à sous-classes | `010` §3.8 et demande (d) de `014` | la mémoire éparse se met dessous |
| structures de rayons : construction, mise à jour, compaction | `010` §3.18 | les structures par instance ; les structures par paquet en demande (`R-GDI-2`) |
| plusieurs cartes, allocations partagées | `010` §3.19 | §3.6 |
| poses sur la carte, matrices courantes et précédentes, formes creuses | 019 §3.31, §3.32 | la peau par paquet lit les matrices ; les formes lisent les écarts par sommet source |
| graphe de matière et classes de matière | 015 | la classe de raster et la fonction de raster d'une matière (`R-GDI-4`) |
| niveaux de rendu, groupe `detail` | 369 | valeurs par niveau |
| table des décalages de cellule | 372 §3.14 | bornes et relief relatifs à la caméra |
| banc de calibration, FLIP, rendu de référence | `T-RND-28`, `T-RND-18` | couverture, relief, formes |

### 2.7 Qui possède quoi

| Sujet | Possédé par |
|---|---|
| hiérarchie, format, coupe, occlusion, résidence, disque, dessin logiciel | `014` (`render_dense`) |
| mémoire éparse sous la réserve ; décodage par la carte par défaut | **ce design** (`dense_sparse`) |
| géométrie de la coupe pour les rayons ; ce qu'on y cuit (positions décalées, micro-cartes d'opacité) | **ce design** (`dense_rays`) |
| structure partagée des rayons : bits de masque par instance et par sorte de rayon, liaison des micro-cartes d'opacité | 022 |
| ce que les rayons en font (ombres, éclairage, chemins) | 025, 022, `trace-de-chemins`, 370 |
| vue d'ombre « profondeur seule » de la coupe | **ce design** (§3.6 ter) |
| pages d'ombre, leur cache et leur sélection | 025 |
| outil d'audit et conversion en lot | **ce design** (`render.dense.audit`, `render.dense.convert`) |
| peau, formes, courbes sur maillage dense | **ce design** (`dense_deform`) |
| poses, poids, passe de formes | 019 |
| aire gardée, pièces, briques | **ce design** (`dense_foliage`) |
| placement de la végétation, vent du monde | 030 |
| lointain d'un monde | 372 |
| relief par la matière des maillages | **ce design** (`dense_displace`) |
| relief du sol | 030 |
| matières programmables au dessin | **ce design** (`dense_programmable`) |
| graphe de matière | 015 |
| plusieurs cartes pour la géométrie dense | **ce design** (`dense_multi_gpu`) |

### 2.8 Face à Unreal, choix par choix

| Fonction d'Unreal | Ici | Égal, mieux, ou plus tard |
|---|---|---|
| maillage de repli, copie du source par défaut | repli réduit par défaut, tiré de la hiérarchie | mieux (mémoire) |
| rayons : repli, coupe diffusée, structures de paquets | les trois, budget en temps, coupe partagée, structures gardées | mieux (`NAN-F13`) |
| peau par paquet, os par paquet et par nœud | même principe ; plafond d'os réglable à la construction | égal |
| formes de visage | appliquées | mieux (`NAN-F12`) |
| arrêt de l'animation au loin, pose de liaison | arrêt réglable, dernière pose gardée | mieux (`GDI-F2`) |
| maillages le long d'une courbe | courbe par instance, bornes sûres | égal |
| déplacement par la matière, un bac par matière | une recette par classe | mieux (`NAN-F5`, `GDI-F4`) |
| masque, décalage de profondeur, deux faces | toutes les classes, aux deux dessins | égal ; mieux sur cartes à tuiles (pas d'effet de bord au circuit, `014`) |
| feuillage : aire, voxels, pièces, peau, vent (expérimental) | aire par défaut, pièces animées, briques après le conseil ; vent par 030 | mieux pour l'aire et les pièces ; briques plus tard |
| relief : découpe à 2 pixels, quart de facteur en dur, 2 Mi morceaux tronqués | taux, fondu et réduction par matière et par vue ; file qui grandit ; relief gardé à l'arrêt | mieux (`NAN-F14`, `GDI-F3`) |
| translucidité, courbes, voxels animés (expérimental) | translucidité : hors de la géométrie dense, par le chemin classique, dit ; courbes de cheveux : 371 ; briques animées par la peau | égal ou plus tard |
| ressources réservées (Windows seulement, expérimental) | mémoire éparse sur Metal 4, Direct3D 12, Vulkan | mieux (plateformes) |
| modes de diagnostic à l'écran, sans sortie machine | modes plus lectures structurées par commande | mieux (règle n° 3) |

### 2.9 Défauts locaux

Défauts de l'étude `001` (`NAN-F1` à `NAN-F14`) et défauts relevés par l'étude `009` (`GDI-F1` à
`GDI-F6`).

| Défaut | Réponse | Vérification |
|---|---|---|
| `NAN-F1` à `NAN-F11` | `014` (partie `016`, point 13) ; la mémoire éparse retire en plus la place perdue de l'allocateur | essais de `014` ; `bench/rendu-dense` |
| `NAN-F12` formes ignorées | formes appliquées à la lecture des sommets (§3.8) | `morph_shows_on_dense_mesh` |
| `NAN-F13` rayons : reconstruction par changement de coupe, budget en triangles | budget en millisecondes de carte ; structures par paquet ; structures par instance gardées dans une tolérance (§3.5) | `bench/rayons-coupe` ; `ray_build_keeps_its_time_budget` |
| `NAN-F14` relief : file fixe tronquée, taux unique, réduction en dur | file qui grandit ; taux, fondu, réduction par matière et par vue (§3.10) | `patch_overflow_is_counted_never_silent` |
| `GDI-F1` pièces d'un assemblage animées en bloc, dans leur pose de liaison | pièces animées par leurs os (§3.9.2) | `assembly_parts_follow_their_bones` |
| `GDI-F2` instance arrêtée au loin dessinée dans sa pose de liaison | dernière pose gardée (§3.8) | `far_instance_keeps_last_pose` |
| `GDI-F3` relief refait à chaque image, rien de gardé | relief gardé par instance immobile, sous budget (§3.10) | `still_displaced_view_dices_nothing` |
| `GDI-F4` un bac de dessin par matière qui déplace ses sommets | une recette par classe de raster (§3.7) | `programmable_recipes_are_bounded` |
| `GDI-F5` feuillage expérimental, activé par redémarrage | sous-module au choix, pris en marche sans redémarrage (§3.2) | `foliage_submodule_turns_on_without_restart` |
| `GDI-F6` vent en direction globale seulement, données importées par JSON | le vent est le champ du monde de 030, lu par les os ; aucune importation à part | essai de 030 ; `wind_field_moves_dense_bones` |
