# Design — Géométrie à détail infini : mémoire éparse, rayons sur la coupe, feuillage qui garde sa couverture, objets déformés avec leurs formes, relief par la matière, matières programmables, plusieurs cartes

| | |
|---|---|
| **Chantier** | P10 |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-19 |
| **Specs d'entrée** | `docs/specs/P10-rendu-avance/021-geometrie-a-detail-infini/001-etude-reference.md` (en entier, §4.3 et §11 à §16 compris) ; étude `009-etude-recherche-geometrie-a-detail-infini.md` (2026-12-19) ; études de Trillion3D `002` à `008` de ce dossier ; brief `docs/specs/P10-rendu-avance/000-presentation-du-chantier/001-chantier-rendu-avance.md` ; demande `R-MO-13` de 372 (`008-tests-bancs-stack-ecarts-questions-et-lots.md` §13) |
| **Crates concernées** | `t3dd_virtual_geometry` (existe, vide ; module `virtual_geometry`, couche 3) ; `t3dd_geometry` (construction, hors de l'image) ; lignes de couture listées au §14.3 de la partie 015 |
| **Designs dont celui-ci dépend** | validés : `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` et sa géométrie dense (parties `013` à `016`, sous-module `render_dense`) ; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (§3.8 réserves, §3.18 rayons, §3.19 plusieurs cartes) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` (groupe `detail`) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md` ; `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md` ; `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` ; `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/009-animation-sommaire-et-validation.md` (§3.31 à §3.33) ; `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/020-terrain-et-vegetation-sommaire-et-validation.md` ; `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` (matières et leur graphe) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` (ombres de P3c) ; écrits en même temps : 022 éclairage global, 025 ombres détaillées, 031 textures virtuelles ; à écrire : `trace-de-chemins` |

Sources de ce design, lues le 2026-12-19 : l'étude d'Unreal `001` et l'étude de recherche `009` en
entier ; les études de Trillion3D `002` à `008` ; le brief du chantier ; la géométrie dense de `014`
(parties `013` à `016`, en entier) ; les décisions DEC-057, DEC-069, DEC-071, DEC-101, DEC-138,
DEC-142, DEC-146, DEC-148, DEC-264, DEC-313, DEC-319, DEC-322, DEC-323, DEC-348, DEC-363 ; les designs
ci-dessus aux sections citées. Rien ne vient du code d'Unreal : ses constats sont ceux de l'étude `001`.
« Unreal » nomme l'app de référence, le concurrent à battre, jamais un modèle (DEC-323).

## Parties du document

Le texte de ce design est rangé en parties. Cet index garde le titre, la table, les sections tenues
par les contrôles (§7, §8, §9, « Dans l'éditeur », §11, §16, Statut) et, pour chaque section
déplacée, son titre avec le lien vers sa partie.

| Partie | Contenu |
|---|---|
| [011-exigences-reponses-et-existant.md](011-exigences-reponses-et-existant.md) | 2. Exigences EX-1 à EX-19 et questions Q-1 à Q-17 de `001` (ce que `014` a déjà servi, ce que ce design sert), exigences et questions de Trillion3D, demande `R-MO-13`, ce qui existe et que ce design réutilise, qui possède quoi, face à Unreal choix par choix, défauts locaux |
| [012-architecture-module-memoire-eparse-rayons-et-cartes.md](012-architecture-module-memoire-eparse-rayons-et-cartes.md) | 3.1 à 3.6 ter : vue d'ensemble, module et sous-modules, très petite et très grosse machine, mémoire éparse et décodage par la carte, rayons sur la coupe, plusieurs cartes, table des chemins, vue d'ombre |
| [013-cas-difficiles-feuillage-deformes-relief-et-matieres.md](013-cas-difficiles-feuillage-deformes-relief-et-matieres.md) | 3.7 à 3.11 : matières programmables, objets déformés (peau, formes, courbes), feuillage (aire, pièces, briques), relief par la matière, ce qui reste aux niveaux classiques |
| [014-api-execution-memoire-commandes-et-reglages.md](014-api-execution-memoire-commandes-et-reglages.md) | 4. API publique ; 5. Modèle d'exécution ; 6. Mémoire ; 9. Commandes, événements, réglages, constantes |
| [015-tests-bancs-stack-ecarts-questions-et-lots.md](015-tests-bancs-stack-ecarts-questions-et-lots.md) | 10. Stack ; 12. Tests et bancs ; 13. Écarts, risques, demandes aux autres designs, questions ; 14. Lots |

## 1. Objectifs et non-objectifs

**Ce que ce design fait.** Il finit la géométrie à détail infini. La géométrie dense de `014` existe
déjà : hiérarchie de paquets, choix du détail par groupe, résidence par groupe, disque compressé,
dessin logiciel des triangles minuscules. Son point 5 laisse à P10 sept sujets, sans retrait
(DEC-264). Ce design les sert tous, et rien d'autre. Les sept sujets, dans l'ordre du point 5 :

1. le décodage des blocs par la carte comme défaut sur toutes les API, les ressources éparses, la crate
   `t3dd_virtual_geometry` (§3.2, §3.4) ;
2. les ombres virtuelles : la vue d'ombre « profondeur seule » de la coupe ; les pages sont à 025 (§3.6 ter) ;
3. les rayons sur la coupe (§3.5) ;
4. les cas difficiles : feuillage, objets animés et leurs formes, relief ajouté (§3.8 à §3.10) ;
5. les matières programmables au dessin logiciel (§3.7) ;
6. plusieurs cartes (§3.6) ;
7. la mesure de CMP-2, géométrie virtualisée des deux côtés, image complète (§12).

**La hiérarchie appartient à `014`.** Hiérarchie de paquets, choix de la coupe, dessin des petits
triangles et niveaux continus sont à `014` (`render_dense`). Ce design ne sert que les sept sujets
ci-dessus. Tout design qui attribue la hiérarchie à 021 se corrige (demande `R-GDI-11` à 025).

| Ce que ce design ajoute | Section |
|-------------------------|---------|
| le module `virtual_geometry` et ses sept sous-modules au choix | §3.2 |
| la réserve de blocs sur mémoire éparse, sans copie quand elle grandit, **par défaut** là où l'API l'accorde ; le décodage des blocs par la carte **par défaut** là où l'API le porte ; le banc garde : il ne rend l'ancien chemin qu'à une perte mesurée | §3.4 |
| la vue d'ombre « profondeur seule » de la coupe, par lots de pages, au seuil `shadows.pages.lod_bias` (`R-OM-11` de 025) | §3.6 ter |
| la géométrie de la coupe pour les rayons : coupe de rayons partagée, structures par paquet là où l'API les a, modèles de paquet pour les paquets animés, chemin `dgf` sous Vulkan, structures par instance sous budget de temps ailleurs, repli grossier ; micro-cartes d'opacité cuites pour les matières à masque | §3.5 |
| l'outil d'audit de l'éditeur : maillages à passer en géométrie dense, matières qui l'empêchent, erreurs, conversion en lot (`render.dense.audit`) | §9, « Dans l'éditeur » |
| plusieurs cartes : une lecture du disque, une résidence par carte | §3.6 |
| les matières programmables (masque, décalage de sommets, décalage de profondeur) aux deux dessins, en peu de recettes | §3.7 |
| les objets déformés : peau par paquet, **formes de visage** (Unreal les ignore), courbes ; bornes sûres ; pose gelée au loin | §3.8 |
| le feuillage : aire gardée, pièces instanciées animées, briques de voxels après le conseil ; mesure de couverture | §3.9 |
| le relief par la matière : découpe adaptative sans fissure, relief gardé quand rien ne bouge | §3.10 |
| la mesure de CMP-2 avec la géométrie virtualisée des deux côtés et l'image complète | §12 |

**Non-objectifs, et où ils sont traités.**

| Sujet | Où |
|---|---|
| hiérarchie, format, choix du détail, occlusion, résidence par groupe, disque, dessin logiciel | `014` (géométrie dense) ; ce design n'en change rien |
| pages d'ombre et leur cache | 025 ; ce design leur donne la vue d'ombre « profondeur seule » de la coupe (`R-OM-11`, §3.6 ter), les bornes animées et de relief, et une version de forme |
| éclairage global par rayons, débruitage | 022 ; ce design leur donne la géométrie de la coupe |
| tracé de chemins de référence et de film | `trace-de-chemins` (à écrire) ; même géométrie de la coupe |
| lumière indirecte sans rayons | 370 |
| valeurs par niveau de rendu | 369 fixe les valeurs ; ce design déclare les réglages |
| lointain d'un monde (couches, bascule, masque par cellule) | 372 ; ce design fournit le constructeur en briques (`R-MO-13`) |
| relief du sol, végétation placée, vent du monde | 030 |
| poses, poids de formes, passes de peau des maillages classiques | 019 |
| cheveux et tissu | 371, 376 |
| image temporelle et marge d'agrandissement | 032 ; `014` exprime déjà le seuil en pixels de sortie |
| textures virtuelles | 031 |

**En quoi ce système fait mieux qu'Unreal.** Unreal est le minimum (DEC-069).

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **les formes de visage se voient** sur un maillage dense animé ; Unreal les reçoit et ne les applique pas | `NAN-F12`, EX-16 | `morph_shows_on_dense_mesh` ; `bench/cmp-personnages-denses` : écart FLIP au maillage classique ≤ celui du niveau de détail classique |
| **une instance arrêtée au loin garde sa dernière pose** ; Unreal la dessine dans sa pose de liaison (saut visible) | `GDI-F2` | `far_instance_keeps_last_pose` ; écart d'image au passage du seuil |
| **rayons sans pic** : budget de construction en millisecondes de carte, structure par paquet là où l'API l'offre ; Unreal : 8 × 10⁶ triangles par image, tampon de 1 Gio | `NAN-F13`, EX-18 | `bench/rayons-coupe` : temps de préparation par image ≤ 0,5 × Unreal sur la même scène et la même carte ; centile 99 du temps d'image pendant l'arrivée du détail |
| **feuillage qui garde sa couverture** sans module expérimental : écart de couverture au rendu de référence ≤ 2 % à toute distance | constat `009` §2 ; Trillion3D D-4 | `bench/feuillage-couverture` : écart de couverture, des deux côtés |
| **relief gardé à l'arrêt** : une instance immobile ne redécoupe rien ; Unreal refait la découpe à chaque image | `GDI-F3`, `NAN-F14` | `still_displaced_view_dices_nothing` ; C-5 sur `bench/scene-immobile-gpu` avec relief |
| **aucune troncature muette du relief** : file qui grandit au point de service, débordement compté | `NAN-F14` | `patch_overflow_is_counted_never_silent` |
| **peu de recettes pour les matières programmables** : une par classe de raster, pas une par matière ; Unreal fait un bac par matière | `NAN-F5`, `GDI-F4` | `programmable_recipes_are_bounded` ; C-3 |
| **pièces de feuillage animées par la peau** ; chez Unreal elles bougent en bloc | `GDI-F1` | `assembly_parts_follow_their_bones` |
| **réserve qui grandit sans copie** sur mémoire éparse | `NAN-F1`, `014` point 4.7 | `bench/rendu-dense` : place perdue, temps de croissance |
| **plus d'images par seconde** sur CMP-2, géométrie virtualisée des deux côtés, image complète : plancher > Unreal, cible 2 × (C-10) | brief P10 | `bench/cmp-geometrie-massive` |
| **image plus belle** (C-11) : normales en 16 bits, formes de visage, couverture gardée, aucune troncature | brief P10, C-11 | `bench/cmp-geometrie-massive` : écart au rendu de référence, plus petit que celui d'Unreal |

## 2. Exigences reprises des specs
[011-exigences-reponses-et-existant.md](011-exigences-reponses-et-existant.md)
### 2.6 Ce qui existe déjà et que ce design réutilise
[011-exigences-reponses-et-existant.md](011-exigences-reponses-et-existant.md)
### 2.7 Qui possède quoi
[011-exigences-reponses-et-existant.md](011-exigences-reponses-et-existant.md)
## 3. Architecture
[012-architecture-module-memoire-eparse-rayons-et-cartes.md](012-architecture-module-memoire-eparse-rayons-et-cartes.md)
### 3.1 à 3.6 Module, mémoire éparse, rayons, plusieurs cartes, chemins
[012-architecture-module-memoire-eparse-rayons-et-cartes.md](012-architecture-module-memoire-eparse-rayons-et-cartes.md)
### 3.7 à 3.11 Matières programmables, objets déformés, feuillage, relief
[013-cas-difficiles-feuillage-deformes-relief-et-matieres.md](013-cas-difficiles-feuillage-deformes-relief-et-matieres.md)
## 4. API publique
[014-api-execution-memoire-commandes-et-reglages.md](014-api-execution-memoire-commandes-et-reglages.md)
## 5. Modèle d'exécution
[014-api-execution-memoire-commandes-et-reglages.md](014-api-execution-memoire-commandes-et-reglages.md)
## 6. Mémoire
[014-api-execution-memoire-commandes-et-reglages.md](014-api-execution-memoire-commandes-et-reglages.md)

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Tableaux `Pod` indexés par paquet, par os, par pièce, par brique ; aucun objet par paquet ; instances par leurs poignées de `014` ; aucun `Rc` ni `Arc` | revue ; `stale_instance_handle_is_refused` |
| D2 | oui | Construction des os par paquet, des écarts de formes, des pièces et des briques en parallèle, posée dans un ordre fixé par le contenu ; constructions de rayons en lots sur la carte | `deform_build_is_deterministic` ; `bricks_build_is_deterministic` |
| D3 | oui | Rien n'est lu de la carte dans l'image : tailles de structures de rayons, comptes de découpe et de débordements lus des images plus tard (anneau de `010` §3.13) | `render_image_never_waits_on_the_gpu` avec chaque sous-module pris |
| D4 | oui | Files de découpe, tampons de rayons, cache de relief et réserve éparse dimensionnés au point de service ; ils grandissent par pages, jamais dans l'image | **C-2** : `image_allocates_nothing_once_warm` avec chaque sous-module pris |
| D5 | oui | `BoneSpan`, `MorphBlock`, `PartRef`, `BrickHeader`, `DisplaceBound` générés d'une source Slang ; une seule bibliothèque de lecture par sous-module, importée par les deux dessins, la surface et les rayons | `shared_structs_match_their_slang_source` |
| D6 | oui | Recettes fixes, déclarées au chargement : une par classe de raster et par chemin, pas une par matière ; recettes de découpe, de peau, de briques, de rayons comptées (§9) | `render_creates_no_pipeline_after_load` ; `programmable_recipes_are_bounded` |
| D7 | oui | Tout sur la carte : bornes animées, découpe, coupe de rayons, arguments de construction écrits par un calcul ; aucune boucle du processeur par instance, par os, par paquet | `draw_count_does_not_grow_with_the_scene`, lancements compris |
| D8 | oui | Toutes les passes déclarées au graphe de rendu, avec leurs accès | validation du graphe |
| D9 | non | sans objet : aucun script ; la matière programmable est un graphe de matière compilé (015), pas une logique | — |
| D10 | oui | Une reconstruction (os, formes, briques, relief) en fond par `render.mesh.rebuild` ; conteneur adressé par le contenu ; shaders à chaud | `mesh_reregistered_replaces_in_place` étendu |
| D11 | oui | Une construction qui échoue laisse le maillage dans la géométrie dense sans la partie en échec, dit ; jamais un arrêt | `failed_bricks_keep_triangles` ; `failed_morph_build_is_said` |
| D12 | oui | Bornes, relief et rayons relatifs à la caméra (table des décalages de 372) ; aucune grille relevée par le relief | `displaced_far_from_origin_is_millimetric` |
| D13 | oui | Lectures par `014` ; changements de liaison éparse au point de service, sans attente ; structures de rayons construites en fond, l'ancienne sert jusque-là | `sparse_map_never_waits` ; `ray_structure_swaps_without_wait` |
| D14 | oui | Une crate déjà prévue, couche 3 ; aucune générique publique ; la construction reste dans `t3dd_geometry` | C-1 ; `dev.crate_graph.check` |
| D15 | oui | Caméra lue à son adresse ; aucun pic à l'arrivée d'un bloc : budget de temps des rayons, de la découpe et des briques | C-6 pendant l'arrivée du détail |
| D16 | oui | Scène, caméra et poses immobiles : aucune passe de peau, de découpe ni de rayons ; relief gardé ; structures gardées ; réveil une fois par version de pose, de résidence ou de matière | **C-5** : `still_view_submits_none_of_its_passes` étendu à chaque sous-module ; `bench/scene-immobile-gpu` |

Défauts locaux relevés par l'étude : `NAN-F1` à `NAN-F14` (ceux que `014` a servis, et `NAN-F12` à
`NAN-F14`, servis ici) et `GDI-F1` à `GDI-F6`, chacun avec sa réponse et sa vérification, en
[011-exigences-reponses-et-existant.md](011-exigences-reponses-et-existant.md) (§2.9).

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-RND-6` géométrie virtualisée | SHOULD | oui (fin) | `014` en porte le cœur ; ce design porte les cas difficiles, les rayons, la mémoire éparse | mesurable |
| `T-GPU-17` structures de rayons | SHOULD | oui (usage) | coupe de rayons ; structures par paquet ou par instance (§3.5) | par instance : mesurable sous Metal si la carte trace ; par paquet : conçu sans être mesuré |
| `T-GPU-15` second GPU | SHOULD | oui | une lecture, une résidence par carte (§3.6) | conçu sans être mesuré |
| `T-GPU-12` graphes de travail | NICE | non | file de découpe par calcul indirect ; les graphes restent un module optionnel (`T-RND-13`, `T-NON-8`) | — |
| `T-IO-9` pages et flux | MUST | oui (usage) | mémoire éparse sous la réserve de `014` | mesurable (Metal 4, Apple8 et plus) |
| `T-RND-14` neuronal | NICE | non | préfiltrage neuronal des briques : après P10, si la mesure le justifie | — |
| `T-RND-18` rendu de référence | SHOULD | oui (usage) | vérifie la couverture du feuillage et le relief | mesurable |
| `T-RND-38` chaque matière déclare son ombre | SHOULD | oui (usage) | la classe de raster de la matière vaut pour les vues d'ombre de 025 | mesurable |

### État de l'art

Vérifié sur internet le 2026-12-19 (étude `009`). L'état de l'art de `014` (2026-12-14) reste valable.

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| structures de rayons par paquet et structure haute partitionnée | Microsoft, aperçu du 2026-10-28 ; `VK_NV_cluster_acceleration_structure` (2025) ; Zorah : préparation de 788 à 3,11 ms, mémoire −89,7 % | rayons sur la géométrie dense sans reconstruction entière | oui, sous Direct3D 12 et Vulkan, éteint tant que l'API est en aperçu | `bench/rayons-coupe` |
| positions lues dans la structure de rayons | modèle de shader 6.10, aperçu 2026 | même décodage au rayon qu'au tramage | oui, là où accordé | `ray_hit_decodes_like_raster` |
| briques de voxels pour le feuillage lointain | Unreal 5.7 (expérimental) | silhouette gardée au loin | plus tard : après le conseil en brevets | `bench/feuillage-couverture` |
| agrégation qui garde l'apparence par voxels | Zhou et coll., ACM TOG 2025 | attributs d'une brique justes à la lumière | oui (forme des attributs) | `bench/feuillage-couverture` (FLIP) |
| bornes sûres des paquets animés | Unterguggenberger et coll., 2021 | aucun paquet visible écarté | oui | `skinned_bounds_never_drop_a_visible_meshlet` |
| relief découpé, puis grille | Karis, février 2026 | à égalité de principe | oui ; **et** relief gardé à l'arrêt | `still_displaced_view_dices_nothing` |
| arbres binaires concurrents pour la découpe | Benyoub et Dupuy, 2024 | réserve de découpe sans fragmentation | à mesurer contre une file simple | `bench/relief` |
| format de géométrie dense lu par la carte | AMD DGF ; `VK_AMDX_dense_geometry_format` (provisoire, 2025-07-10 ; en-têtes Vulkan 1.4.324) ; pilote AMD 25.10.25.02 en aperçu | structure de rayons construite depuis les blocs, sans décodage ; octets par triangle des rayons | oui : chemin `dgf` sous Vulkan, écrit, **éteint dans `auto`** tant que l'extension est provisoire (DEC-142) | `bench/rayons-coupe` ; `bench/geometrie-compacte` (étalon, `014`) |
| modèles de paquet (« cluster templates ») | DirectX aperçu du 2026-10-28 ; OptiX 9 (NVIDIA) | paquet animé instancié depuis sa topologie, sans reconstruction | oui, chemin `clusters` des paquets animés | `bench/rayons-coupe` (préparation par image, scène animée) |
| micro-cartes d'opacité | DXR 1.2 (modèle 6.9, février 2026) ; `VK_EXT_opacity_micromap` | feuillage à masque tracé sans fonction d'impact sur les parties pleines et vides | oui : cuites depuis la fonction de raster ; repli : test d'opacité au rayon | `bench/rayons-coupe` (feuillage) |
| cages tétraédriques animées | Gruen et coll. (AMD), ACM TOG, juillet 2026 ; 3ᵉ prix à HPG 2026 ; ~500 × 10⁶ triangles animés tracés à plus de 60 images par seconde (RX 9070 XT, chiffre d'AMD) | feuillage animé dans les rayons sans mise à jour de structure par plante | candidat du banc ; après la recherche de brevets | `bench/rayons-coupe` (ligne « feuillage animé ») |
| deux niveaux d'instances en plus | `VK_AMDX_multi_level_acceleration_structure` (provisoire, 2026-11-01) | pièces du feuillage tracées comme instances d'instances | évaluée ; éteinte dans `auto` tant que provisoire | `bench/rayons-coupe` (ligne « pièces ») |
| micro-cartes de déplacement | `VK_NV_displacement_micromap` (provisoire, dépréciée) | relief dans les rayons sans micro-triangles | option seulement ; le relief des rayons passe par les paquets | — |
| options de construction de Metal | `MTLAccelerationStructureUsage` : `preferFastIntersection`, `minimizeMemory` | intersection plus rapide d'une coupe qui dure ; structure plus petite au loin | oui, sous Metal | `bench/rayons-coupe` |
| pages éparses à placement | Apple, Metal 4 ; pages de 16, 64, 256 Kio | réserve sans copie ni place perdue d'allocateur | oui | `bench/rendu-dense` |

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| D-4 : murs fins, vitres, feuillage qui disparaissent au loin ; réglages opt-in, aucune mesure de couverture | **dépassé** : l'aire gardée est le défaut des maillages marqués « feuillage » ; la couverture se mesure | `bench/feuillage-couverture` ; corpus `thin_shapes`, `window_panes`, `foliage` refaits à nous (EX-36) |
| D-16 : bornes des joints sur les sommets source, pas décodés | **retenu** : bornes des os calculées sur les sommets décodés de chaque niveau | `skinned_bounds_never_drop_a_visible_meshlet` |
| D-17 : cône de normales par paquet abandonné | **à mesurer** : test de dos par paquet en option, éteint par défaut (Q-2 de `007`) | `bench/rendu-dense` |
| D-21 : une ombre ne dessine jamais plus grossier que la forme résidente la plus fine | **retenu**, demandé à 025 (`R-GDI-5`) | essai de 025 |
| Q-6 de `007` : préservation de la forme opt-in ou défaut pour le feuillage | **défaut** pour les maillages marqués feuillage ; opt-in ailleurs | `bench/feuillage-couverture` |
| Q-12 de `007` : un matériau incompatible exclut-il l'objet | **dépassé** : aucune matière n'exclut un paquet ; une classe de raster par paquet | `one_programmable_material_keeps_the_rest_dense` |

### Export web

| Fonction du système | Chemin 1 : par Trillion3D | Chemin 2 : notre moteur avec WebGPU | Ce que fait l'export |
|---------------------|:---:|:---:|----------------------|
| mémoire éparse | perdue | perdue | réserve sous-allouée de `014` |
| rayons sur la coupe | perdue | perdue | refus nommé ou perte écrite au rapport (`T-NON-65`) |
| matières programmables | réduite | gardée | chemin 1 : masque gardé ; décalage de sommets par la cible si elle l'a, sinon avertissement |
| peau et formes sur maillage dense | réduite | gardée | chemin 1 : peau par la cible ; formes converties en maillage classique, dit |
| feuillage : aire gardée | gardée | gardée | données cuites, sans coût de rendu |
| feuillage : pièces | réduite | gardée | chemin 1 : pièces aplaties en un maillage |
| feuillage : briques | perdue | réduite | chemin 1 : dernier niveau de triangles ; chemin 2 : briques par le dessin logiciel en deux passes |
| relief par la matière | perdue | réduite | chemin 1 : relief cuit dans le maillage à la cuisson d'export ; chemin 2 : découpe sans cache |
| plusieurs cartes | sans objet | sans objet | — |

## 9. Surface de commande
[014-api-execution-memoire-commandes-et-reglages.md](014-api-execution-memoire-commandes-et-reglages.md) : lectures d'état, rayons, déformés, feuillage, relief, matières, cartes, événements (§9.1 à §9.6). Tout l'état de chaque sous-module se lit par commande ; toute action de construction ou de diagnostic est une commande.
### Réglages
[014-api-execution-memoire-commandes-et-reglages.md](014-api-execution-memoire-commandes-et-reglages.md) : table complète `render.dense.sparse.*`, `render.dense.rays.*`, `render.dense.deform.*`, `render.dense.foliage.*`, `render.dense.displace.*`, `render.dense.programmable.*`, `render.dense.multi_gpu.*`, défauts et leur origine, constantes gardées et leur raison.
### Dans l'éditeur

Décision : DEC-063. Les panneaux sont faits des composants communs de l'interface (DEC-265) et
n'appellent que des commandes de §9.

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| état de chaque sous-module, chemin pris et sa raison, mémoire, budgets, débordements | panneau « Détail infini » | `t3dd_editor` | `geometrie-a-detail-infini-editeur` | `render.dense.status`, `render.dense.memory`, `render.cull.stats` |
| vue des os par paquet, des formes actives, des bornes animées | vue de diagnostic | `t3dd_virtual_geometry` (passe), `t3dd_editor` (menu) | `geometrie-a-detail-infini-deformes-rendu` | `render.debug.view` (`dense_bones`, `dense_morphs`, `dense_bounds`) |
| couverture du feuillage, briques et triangles, pièces | vue de diagnostic | idem | `geometrie-a-detail-infini-feuillage-aire` | `render.debug.view` (`dense_coverage`, `dense_bricks`, `dense_parts`) |
| relief : découpe, taux, débordements, relief gardé | vue de diagnostic | idem | `geometrie-a-detail-infini-relief` | `render.debug.view` (`dense_dicing`), `render.dense.displace.stats` |
| classes de raster et coût par matière, avertissement à l'auteur | lignes d'inspecteur d'une matière | `t3dd_editor` | `geometrie-a-detail-infini-matieres` | `render.dense.material.cost` |
| erreur de la coupe de rayons, structures, budget | vue de diagnostic | idem | `geometrie-a-detail-infini-rayons-coupe` | `render.debug.view` (`dense_ray_cut`), `render.dense.rays.status` |
| réglages d'un maillage : feuillage, os, formes, relief, briques, reconstruction | lignes d'inspecteur d'un maillage | `t3dd_editor` | `geometrie-a-detail-infini-editeur` | `render.mesh.get`, `render.mesh.set_build`, `render.mesh.rebuild` |
| **audit du projet** : les maillages à passer en géométrie dense (triangles, gain estimé), les matières qui l'empêchent et pourquoi (translucide, déformation par sommet), les erreurs de construction ; puis la conversion en lot des maillages cochés, en fond, avec sa progression | panneau « Audit du détail infini » : une liste triable, une case par maillage, un bouton « Convertir » | `t3dd_editor` | `geometrie-a-detail-infini-editeur` | `render.dense.audit`, `render.dense.convert` |

Rien n'est accessible uniquement par ces panneaux : ils n'appellent que des commandes de §9.

## 10. Stack et dépendances
[015-tests-bancs-stack-ecarts-questions-et-lots.md](015-tests-bancs-stack-ecarts-questions-et-lots.md) : aucune dépendance tierce neuve dans le jeu livré ; les API de rayons par paquet et de mémoire éparse passent par les crates-frontière de `010` (demande `R-GDI-2`).

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| rayons par le seul maillage de repli | simple ; c'est le défaut d'Unreal | l'ombre et le reflet ne suivent pas le détail vu ; écart d'image (C-11) ; reste le repli |
| reconstruire la structure de rayons à chaque changement de coupe | toujours juste | `NAN-F13` : pics de carte et de mémoire |
| une coupe de rayons par instance | erreur juste partout | coût et mémoire suivent le nombre d'instances ; une coupe par maillage, plus une par instance proche seulement (§3.5) |
| formes de visage appliquées au maillage source avant la hiérarchie, hiérarchie refaite à chaque image | exact | coût de construction par image ; impossible en temps réel |
| formes de visage par le seul chemin classique | aucun travail neuf | perd la géométrie dense sur les personnages, cas courant du film ; `NAN-F12` reste |
| un bac de raster par matière programmable | chaque matière a son programme | `NAN-F5` ; permutations et compilations ; une recette par classe suffit (§3.7) |
| renvoyer tout l'objet hors de la géométrie dense pour une matière | simple | `NAN-F7` ; `014` l'a déjà refusé |
| briques de voxels avant le conseil en brevets | fidèle au loin | risque de brevet non lu ; l'aire gardée sert d'ici là |
| relief refait à chaque image | simple, aucune mémoire | `GDI-F3` ; D16 |
| relief cuit dans la hiérarchie à la construction, **comme seul chemin** | aucun coût à l'image ; Unreal l'offre (cartes de déplacement dans les réglages d'un maillage, étude `009` §6) | disque et mémoire multipliés ; perd le relief animé et réglable. **Gardé en option** par maillage (`render.dense.displace.bake`, §3.10) : à égalité avec Unreal, et la forme de l'export web |
| reconstruire les paquets animés dans les rayons à chaque pose | toujours juste | coût par pose ; les modèles de paquet instancient sans reconstruire (§3.5.5) |
| ressources éparses et décodage par la carte seulement après une mesure | prudent | contraire au point 5 de `014` (défaut partout, DEC-264) ; le banc garde au lieu d'ouvrir (§3.4) |
| rendu alterné sur deux cartes | simple | latence ajoutée ; contraire à la règle d'or de latence ; une carte par rôle à la place (§3.6) |
| mémoire éparse partout, sans repli | une seule voie | absente du web, de vieux appareils ; DEC-142 : le repli tourne toujours |

## 12. Plan de tests et de mesures
[015-tests-bancs-stack-ecarts-questions-et-lots.md](015-tests-bancs-stack-ecarts-questions-et-lots.md) (§12.1 à §12.3)

## 13. Écarts, risques, questions ouvertes
[015-tests-bancs-stack-ecarts-questions-et-lots.md](015-tests-bancs-stack-ecarts-questions-et-lots.md) (§13.1 à §13.5)
### Questions pour le mainteneur
[015-tests-bancs-stack-ecarts-questions-et-lots.md](015-tests-bancs-stack-ecarts-questions-et-lots.md) (§13.5)
### Ce qui n'a pas pu être vérifié
[015-tests-bancs-stack-ecarts-questions-et-lots.md](015-tests-bancs-stack-ecarts-questions-et-lots.md) (§13.4)
## 14. Découpage en lots
[015-tests-bancs-stack-ecarts-questions-et-lots.md](015-tests-bancs-stack-ecarts-questions-et-lots.md) (§14 à §14.3)

## 15. Précisions après validation

Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de promesse repasse
par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264). Aucune à ce jour.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet. Relue contre Unreal 5.8 (fonctions, relief cuit, audit de l'éditeur), D1–D16 et l'état de l'art du web 2025-2026 ; 014 + 021 couvrent la géométrie virtualisée sans doublon. Manques comblés : matières programmables dans les rayons (micro-cartes d'opacité, positions décalées), modèles de paquet pour l'animé, chemin DGF, mémoire éparse et décodage par la carte par défaut (promesse de 014 tenue), vue d'ombre pour 025, outil d'audit. La recherche complète de brevets n'est pas faite (quota de recherche épuisé) : le lot des brevets ferme le code des briques, du relief et des pièces.

## Choix du mainteneur

- Les formes de déformation (visage, muscles) s'appliquent sur la géométrie virtualisée. L'app de référence les ignore (DEC-303).
