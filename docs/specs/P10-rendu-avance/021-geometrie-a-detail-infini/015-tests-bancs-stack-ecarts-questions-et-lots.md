# Géométrie à détail infini — 10. Stack, 12. Tests et bancs, 13. Écarts et questions, 14. Lots
Index : [010-geometrie-a-detail-infini-sommaire-et-validation.md](010-geometrie-a-detail-infini-sommaire-et-validation.md)

## 10. Stack et dépendances

**Aucune dépendance tierce neuve** dans le jeu livré ni dans `t3dd_geometry`. Les API de mémoire
éparse et de rayons par paquet passent par les crates-frontière de `010` (demande `R-GDI-2`).

| Besoin du moteur (et le chantier où il arrive) | Candidate A | Candidate B | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------|-------------|-----------------------------------------------|
| structures de rayons par paquet (P10) | API de Direct3D 12, aperçu : offert | `VK_NV_cluster_acceleration_structure` : offert (NVIDIA) | sous Metal : absent ; chemin par instance, écrit ici |
| mémoire éparse (P10) | Metal 4, tas à placement : offert (Apple8 et plus) | Direct3D 12 réservées, Vulkan éparse : offert | repli : réserve de `014` |
| outils de banc (P10) | exemples NVIDIA `vk_lod_clusters`, `vk_tessellated_clusters` (Apache-2.0) | kit DGF d'AMD (MIT) | outils de banc seulement, comme dans `014` |

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| aucune neuve | — | — | — | — | — |

### Frontières non Rust

Aucune crate-frontière neuve. Les appels neufs (liaison éparse, opérations sur les structures par
paquet, positions dans la structure) s'ajoutent aux frontières existantes de `010`
(`t3dd_gpu_metal`, `t3dd_gpu_d3d12`, `t3dd_gpu_vulkan`), par la demande `R-GDI-2`, avec leur dossier
d'`unsafe` fait par le lot de frontière (DEC-083, DEC-242).

| Crate-frontière demandée | Bibliothèque enveloppée | Recherche sur le web d'une solution sans `unsafe` (sources, date) | Pourquoi aucune piste trouvée ne convient | Appels enveloppés |
|--------------------------|-------------------------|---------------------------------------------------------------------|--------------------------------------------|-------------------|
| aucune neuve (extension de celles de `010`) | Metal, Direct3D 12, Vulkan | faite par `010` pour ses frontières ; le lot de frontière la refait pour les appels neufs | les API de la carte sont en C ou Objective-C | liaison éparse ; construction par paquet ; positions dans la structure |

## 12. Plan de tests et de mesures

### 12.1 Critères

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-10 | images par seconde, géométrie virtualisée des deux côtés, image complète (ombres, lumière, rayons si les deux en ont) | `bench/cmp-geometrie-massive` | plancher > Unreal ; cible 2 × |
| C-11 | écart FLIP au rendu de référence d'Unreal, plus petit que le sien | `bench/cmp-geometrie-massive` ; `T-RND-18` en vérification | strictement plus petit |
| C-5 | scène immobile, chaque sous-module pris | `bench/scene-immobile-gpu` | 0 passe de bornes, de découpe, de rayons |
| C-3 | aucune recette créée après le chargement | tous les bancs | 0 |
| C-2 | aucune allocation dans l'image, blocs, structures et relief qui arrivent | essais d'allocation | 0 |
| C-6 | régularité pendant l'arrivée du détail et des structures | `bench/rayons-coupe`, `bench/relief` | centile 99,9 ≤ 1,10 × la période visée |
| coût par passe | temps de carte de chaque passe neuve | `bench/rendu-avance` | publié |

### 12.2 Bancs neufs

| Banc | Ce qu'il mesure | Contre quoi |
|---|---|---|
| `bench/rayons-coupe` | temps de préparation des structures par image, mémoire, mémoire de travail, écart FLIP des reflets et ombres, par chemin (`clusters`, `dgf`, `instances`, `fallback`) ; lignes : paquets animés par modèles de paquet contre reconstruction ; **feuillage animé : cages tétraédriques d'AMD contre modèles de paquet** (préparation, tracé, mémoire, FLIP) ; pièces aplaties contre deux niveaux d'instances ; micro-cartes d'opacité contre test d'opacité au rayon ; options de construction de Metal | Unreal (repli, coupe diffusée) sur la même scène ; seuil : préparation ≤ 0,5 × Unreal ; une option n'entre dans `auto` que sur gain mesuré |
| `bench/feuillage-couverture` | écart de couverture au rendu de référence de 1 m à 2 km ; FLIP ; temps de carte ; corpus à nous (vitres, planches, feuillage de 2 400 parties) | Unreal 5.7 (feuillage expérimental pris) ; seuil : écart ≤ 2 % à toute distance, temps ≤ Unreal |
| `bench/cmp-personnages-denses` | foule de personnages denses à peau et formes : temps, écart FLIP au maillage source | Unreal (formes absentes) ; seuil : écart ≤ celui du niveau classique |
| `bench/relief` | relief en mouvement et à l'arrêt : temps, morceaux, débordements, cache ; file contre arbres binaires | Unreal ; seuils : à l'arrêt, 0 ms de découpe ; en mouvement, ≤ Unreal |
| `bench/rendu-dense` (de `014`, lignes neuves) | mémoire éparse contre sous-allocation ; décodage par la carte contre processeur ; coût par classe de raster ; coût des lecteurs choisis par bits contre une permutation dédiée ; test de dos par paquet | les chemins entre eux ; table de politique écrite ; **garde** : la mémoire éparse et le décodage par la carte restent le défaut là où l'API les porte, sauf perte mesurée écrite dans la table |
| `bench/relief` (ligne neuve) | relief cuit (`bake = on`) contre découpe à l'image : disque, mémoire, temps, FLIP | les deux chemins entre eux, et Unreal (relief cuit et relief par la matière) |

Chaque banc tourne sur chaque plateforme disponible (DEC-148). La machine de mesure n'est qu'une.

### 12.3 Essais

Essais nommés aux §3 et §9, et en plus : `off_virtual_geometry_declares_no_pass_and_no_setting`, un
essai « éteint » par sous-module, `shared_structs_match_their_slang_source`,
`deform_build_is_deterministic`, `bricks_build_is_deterministic`, `ray_build_keeps_its_time_budget`,
`ray_structure_swaps_without_wait`, `sparse_map_never_waits`, `one_programmable_material_keeps_the_rest_dense`,
`morph_error_keeps_error_monotone`, `displaced_far_from_origin_is_millimetric`,
`failed_bricks_keep_triangles`, `failed_morph_build_is_said`, `stale_instance_handle_is_refused`,
`animated_meshlet_instantiates_its_template`, `masked_ray_sees_the_raster_holes`,
`offset_positions_reach_the_ray_cut`, `faded_mask_traces_solid`, `dgf_path_off_in_auto_while_provisional`,
`sparse_is_default_where_the_api_grants_it`, `gpu_decode_is_default_where_the_api_carries_it`,
`shadow_view_writes_depth_only`, `shadow_view_reads_lod_bias`, `cut_change_logs_its_box`,
`animated_relief_reuses_its_topology`, `baked_displacement_matches_runtime_dicing`,
`audit_lists_blocking_materials`, `batch_convert_keeps_failed_meshes_unchanged`.
**Exemple** : `examples/p10-rendu-avance` gagne une scène « forêt et personnages denses » qui prend
chaque sous-module par commande. **Poids** : chaque lot publie le poids de son sous-module dans le jeu
livré, pris et non pris.

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts

| Écart | Coût | Ce qui le lève |
|---|---|---|
| briques de voxels bloquées jusqu'à l'avis du conseil | le feuillage très lointain garde l'aire seulement ; 372 attend pour sa couche `bricks` | le lot `...-brevets` et l'avis |
| structures de rayons par paquet hors de `auto` tant que l'API Direct3D 12 est en aperçu | le chemin par instance sert sous Windows | la sortie de l'API ; la question 2 |
| chemin `dgf` et deux niveaux d'instances hors de `auto` tant que leurs extensions Vulkan sont provisoires | `clusters` ou `instances` servent | la ratification des extensions (DEC-142) |
| recherche complète de brevets pas encore faite | relief, pièces et briques bloqués | le lot `...-brevets`, avant la validation |
| rien de mesuré hors Metal | chiffres valables pour leur seule machine | une machine par plateforme (DEC-148) |

### 13.2 Risques

| Risque | Moyen de le lever |
|---|---|
| l'écart de forme approché aux niveaux grossiers se voit sur un visage | l'erreur entre dans l'erreur du groupe ; `bench/cmp-personnages-denses` ; repli : `keep_source_representative` couplé à un niveau fin forcé pour les visages |
| les recettes par classe coûtent plus qu'un bac par matière (appel indirect) | `bench/rendu-dense` : coût par classe ; aiguillage écrit au chargement en repli |
| l'aire gardée épaissit les silhouettes | la couverture est mesurée et bornée à la construction |
| la mémoire de travail des structures par paquet (Zorah : 526 Mio contre 1,83) | `scratch_mib` grandit au point de service ; constructions en morceaux |
| Metal n'offre aucune structure par paquet | chemin par instance sous budget ; relire la documentation d'Apple à chaque version |

### 13.3 Demandes aux autres designs

| N° | À | Demande |
|---|---|---|
| `R-GDI-1` | `014` | coutures : un appel aux lecteurs de sommet (peau, formes, courbe, relief, décalage) dans `compact.slang` et dans les recettes ; le tri par classe de raster après la coupe ; les bornes animées et de relief lues par le parcours ; une ligne chacun |
| `R-GDI-2` | `010` | la liaison éparse (tas à placement de Metal 4, ressources réservées de Direct3D 12, liaison éparse de Vulkan) au point de service, sans attente, taille de page lue ; les opérations de structures par paquet, les **modèles de paquet** et leur instanciation, et la structure haute partitionnée (Direct3D 12, Vulkan), arguments en mémoire de la carte ; la construction depuis des blocs DGF (`VK_AMDX_dense_geometry_format`) ; les deux niveaux d'instances (`VK_AMDX_multi_level_acceleration_structure`) ; les micro-cartes d'opacité (DXR 1.2, `VK_EXT_opacity_micromap`) ; les options de construction de Metal (`MTLAccelerationStructureUsage`) ; les positions lues dans la structure ; l'envoi d'un bloc à plusieurs cartes ; chaque extension provisoire lue comme capacité, à part |
| `R-GDI-3` | 019 | pour une instance dense : publier ses matrices courantes et précédentes dans le tampon de poses sans passe de peau par sommet ; garder l'écart des formes par sommet source ; écrire les poses des os d'arbre animés par le vent (§3.9.4) |
| `R-GDI-4` | 015 | chaque matière déclare sa classe de raster, l'amplitude de son décalage de sommets, l'amplitude de son relief, son taux de découpe, ses distances d'extinction (masque, décalage de sommets, décalage de profondeur) ; le graphe de matière compile une **fonction de raster** séparée de la fonction de surface, appelable par le calcul qui cuit les micro-cartes d'opacité et par le test d'opacité au rayon |
| `R-GDI-5` | 025 | les vues d'ombre lisent la classe de raster, les bornes animées et le relief (à leur taux) ; une ombre ne dessine jamais plus grossier que la forme résidente la plus fine (Trillion3D D-21) ; le cache de pages s'invalide par la version de pose, de forme ou de relief |
| `R-GDI-6` | 022, `trace-de-chemins`, 370 | lire la géométrie de rayons par la seule `RayGeometryTable` ; décoder un point touché par les lecteurs communs |
| `R-GDI-7` | 372 | `R-MO-13` servi par `build_bricks` ; la couche `bricks` reste SHOULD jusqu'à l'avis du conseil |
| `R-GDI-8` | 030 | les modèles d'arbres se marquent feuillage ; le vent du monde est lu par §3.9.4 |
| `R-GDI-9` | 369 | les colonnes « valeur par niveau » de la table des réglages, dans le groupe `detail` |
| `R-GDI-11` | 025 | corriger l'attribution : la hiérarchie de paquets, le dessin des petits triangles et les niveaux continus sont à `014`, pas à 021 (025, partie `006` ligne des non-objectifs ; partie `008`, sélection des casseurs : « les paquets de `014`, avec la vue d'ombre de `021` si le module est pris ») ; `R-OM-11` est servie par §3.6 ter |
| `R-GDI-12` | 022 | porter dans la structure partagée des rayons, sans les recalculer, ce que 021 cuit par maillage : positions décalées, micro-cartes d'opacité, drapeau de faces ; bits de masque par instance et par sorte de rayon pour les instances denses |
| `R-GDI-10` | l'agent qui conduit | `tools/crates.tsv` et `docs/regles/16-decoupage-en-crates.md` : le design de `t3dd_virtual_geometry` est ce dossier, plus `docs/specs/P10-rendu-avance/021-geometrie-a-detail-infini/010-geometrie-a-detail-infini-sommaire-et-validation.md` ; le brief de P10 : nommer cette spec |

### 13.4 Ce qui n'a pas pu être vérifié

- Les structures de rayons par paquet sous Metal : absentes de ce qui a été lu ; à relire.
- Les brevets (Epic, titulaire et inventeurs ; NVIDIA ; AMD ; Intel) : recherche courte, aucun
  trouvé ; la recherche complète n'a pas pu se faire le 2026-12-19 (réserve de recherches web épuisée).
  Le lot `...-brevets` la fait **avant la validation** (étude `009` §8).
- Le numéro de version de Vulkan où DGF est entrée (1.4.324) : presse seulement.
- Le coût d'une lecture d'écart de forme par sommet représentant : estimé, à mesurer.

### 13.5 Questions pour le mainteneur

Le travail continue sans réponse : chaque question a un défaut, la recommandation.

| N° | Question | Options | Recommandation | Tranché le 2026-12-19 (DEC-367) |
|---|---|---|---|---|
| 1 | Briques de voxels : attendre l'avis du conseil en brevets ? | (a) attendre, l'aire gardée d'ici là ; (b) écrire sans avis | **(a)** : même prudence que 030 et `T-NON-34` ; aucune fonction ne manque, la couverture est tenue par l'aire | (a), attendre l'avis du conseil en brevets |
| 2 | Structures de rayons par paquet de Direct3D 12 : chemin écrit pendant l'aperçu ? | (a) écrire maintenant, éteint dans `auto` jusqu'à la sortie ; (b) attendre la sortie | **(a)** : DEC-142, aucun chemin remis à plus tard ; aucun risque pour le joueur | (a), chemin écrit pendant l'aperçu, éteint en automatique |
| 3 | Rayons sous Metal sans structure par paquet : la coupe par instance sous budget suffit-elle ? | (a) oui, mesurée ; (b) repli seul sous Metal | **(a)** : C-11 sur les reflets et ombres ; (b) reste le repli | (a), la coupe par instance suffit, mesurée |
| 4 | Plusieurs cartes : une carte par rôle ? | (a) une par rôle, aucune par défaut ; (b) partage de l'image | **(a)** : pas de latence ajoutée | (a), une carte par rôle, aucune par défaut |
| 5 | Formes de visage : écart par sommet représentant, erreur comptée ? | (a) oui ; (b) formes cuites par niveau (plus juste, plus de mémoire) | **(a)** : réemploie la passe de 019 ; (b) reste l'option si le banc montre l'écart visible | (a), écart par sommet représentant |

## 14. Découpage en lots

### 14.1 Lots

`G/` = `crates/t3dd_geometry/`, `V/` = `crates/t3dd_virtual_geometry/`. Deux lots ne possèdent
jamais le même fichier. Tous partent après les lots de la géométrie dense de `014`
(`rendu-hierarchie`, `rendu-flux-geometrie`, `rendu-tramage-micro`) et après la validation de ce design.

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| `geometrie-a-detail-infini-brevets` | recherche **complète** de brevets, avant la validation de ce design, par un agent `recherche` : Epic (titulaire **et** inventeurs connus : hiérarchie, briques, pièces, relief, rayons sur la coupe) ; NVIDIA (micro-cartes d'opacité et de déplacement, structures par paquet, modèles de paquet, structure haute partitionnée) ; AMD (DGF, cages tétraédriques, deux niveaux d'instances) ; Intel (arbres binaires concurrents, micro-cartes d'opacité) ; familles aux États-Unis, en Europe et en Chine ; note pour le conseil | une étude dans ce dossier | — | étude sourcée ; avis demandé |
| `geometrie-a-detail-infini-module` | crate, module, sept sous-modules, options de compilation, `render.dense.status`, `render.dense.memory`, essais « éteint » | `V/Cargo.toml`, `V/src/lib.rs`, `V/src/module.rs`, `V/src/status.rs`, `V/tests/off.rs` | `rendu-hierarchie` | `off_virtual_geometry_declares_no_pass_and_no_setting` et un essai par sous-module verts |
| `geometrie-a-detail-infini-eparse` | §3.4 ; ses réglages ; lignes de `bench/rendu-dense` | `V/src/sparse/**`, `V/tests/sparse.rs` | `...-module`, `rendu-flux-geometrie`, lot de frontière de `R-GDI-2` | `sparse_and_suballocated_give_the_same_cut`, `sparse_map_never_waits` ; table de politique écrite |
| `geometrie-a-detail-infini-matieres` | §3.7 : classes, recettes, tri, bornes, coût dit | `V/src/programmable/**`, `V/shaders/raster_class.slang`, `V/tests/programmable.rs` | `...-module`, `R-GDI-4` (015) | `programmable_recipes_are_bounded`, `one_programmable_material_keeps_the_rest_dense` ; coût par classe publié |
| `geometrie-a-detail-infini-deformes-construction` | §3.8 côté construction : influences, `BoneSpan`, représentants, amplitude des formes, borne d'arête | `G/src/deform/**`, `G/shaders/deform.slang`, `G/tests/deform.rs` | `geometrie-hierarchie` | `deform_build_is_deterministic`, `morph_error_keeps_error_monotone`, `bones_over_limit_splits_the_meshlet` |
| `geometrie-a-detail-infini-deformes-rendu` | §3.8 côté image : bornes animées, lecteurs de peau, formes, courbes, arrêt au loin ; modes `dense_bones`, `dense_morphs`, `dense_bounds` | `V/src/deform/**`, `V/shaders/deform_read.slang`, `V/shaders/deform_bounds.slang`, `V/tests/deform.rs`, `bench/cmp-personnages-denses/**` | `...-deformes-construction`, `R-GDI-1`, `R-GDI-3` | `morph_shows_on_dense_mesh`, `skinned_bounds_never_drop_a_visible_meshlet`, `far_instance_keeps_last_pose`, `curve_deformed_meshlet_bounds_hold` ; banc versé |
| `geometrie-a-detail-infini-feuillage-aire` | §3.9.1 : aire gardée, couverture, seuil de masque ; modes `dense_coverage` | `G/src/foliage/area/**`, `V/src/foliage/coverage.rs`, `G/tests/foliage_area.rs`, `bench/feuillage-couverture/**` | `geometrie-hierarchie`, `...-matieres` | couverture ≤ 2 % d'écart sur le corpus ; banc versé |
| `geometrie-a-detail-infini-feuillage-pieces` | §3.9.2 et §3.9.4 : pièces, os par pièce, vent ; mode `dense_parts` | `G/src/foliage/parts/**`, `G/shaders/parts.slang`, `V/src/foliage/parts.rs`, `V/src/foliage/wind.rs`, `V/tests/parts.rs` | `...-feuillage-aire`, `...-deformes-rendu`, `...-brevets` et l'avis | `assembly_parts_follow_their_bones`, `wind_field_moves_dense_bones` |
| `geometrie-a-detail-infini-feuillage-briques` | §3.9.3 : briques, dessin par marche, `build_bricks` pour 372 ; mode `dense_bricks` | `G/src/foliage/bricks/**`, `G/shaders/bricks.slang`, `V/src/foliage/bricks.rs`, `V/shaders/bricks_raster.slang`, `V/tests/bricks.rs` | `...-feuillage-pieces`, `...-brevets` et l'avis | `bricks_build_is_deterministic`, `failed_bricks_keep_triangles` ; écart de couverture au loin plus petit qu'avec l'aire seule |
| `geometrie-a-detail-infini-relief` | §3.10 : bornes, découpe, cache, fondu, débordements ; mode `dense_dicing` ; `bench/relief` | `G/src/displace/**`, `G/shaders/displace.slang`, `V/src/displace/**`, `V/shaders/dice.slang`, `V/tests/displace.rs`, `bench/relief/**` | `...-module`, `...-matieres`, `R-GDI-4`, `...-brevets` et l'avis | `still_displaced_view_dices_nothing`, `patch_overflow_is_counted_never_silent`, `displaced_far_from_origin_is_millimetric`, `no_crack_between_diced_neighbours`, `animated_relief_reuses_its_topology`, `baked_displacement_matches_runtime_dicing` |
| `geometrie-a-detail-infini-rayons-coupe` | §3.5 : coupe de rayons, chemins `instances` et `fallback`, budget, table, options de Metal ; matières programmables dans les rayons (micro-cartes d'opacité cuites, test d'opacité, positions décalées, faces) ; mode `dense_ray_cut` ; `bench/rayons-coupe` | `V/src/rays/cut.rs`, `V/src/rays/instances.rs`, `V/src/rays/table.rs`, `V/src/rays/opacity.rs`, `V/shaders/ray_cut.slang`, `V/shaders/opacity_bake.slang`, `V/tests/rays.rs`, `bench/rayons-coupe/**` | `...-module`, `...-matieres`, `010` §3.18 | `ray_hit_decodes_like_raster`, `ray_build_keeps_its_time_budget`, `ray_structure_swaps_without_wait` ; banc versé |
| `geometrie-a-detail-infini-rayons-paquets` | §3.5.2 chemin `clusters` (Direct3D 12, Vulkan) et modèles de paquet des paquets animés ; chemin `dgf` (Vulkan) ; deux niveaux d'instances pour les pièces ; lignes « cages tétraédriques » du banc (après l'avis) | `V/src/rays/clusters.rs`, `V/src/rays/templates.rs`, `V/src/rays/dgf.rs`, `V/src/rays/levels.rs`, `V/shaders/ray_cluster_args.slang` | `...-rayons-coupe`, lot de frontière de `R-GDI-2` | mêmes essais sur la référence et sur chaque API qui l'accorde ; conçu sans être mesuré ailleurs |
| `geometrie-a-detail-infini-plusieurs-cartes` | §3.6 | `V/src/multi_gpu/**`, `V/tests/multi_gpu.rs` | `...-module`, `010` §3.19 | `second_card_reads_each_block_once` sur la référence à deux appareils |
| `geometrie-a-detail-infini-vues-d-ombre` | §3.6 ter : vue d'ombre « profondeur seule » par lots de pages, seuil lu dans `shadows.pages.lod_bias`, boîtes au journal de `014` | `V/src/shadow_view.rs`, `V/shaders/shadow_view.slang`, `V/tests/shadow_view.rs` | `...-module`, `...-matieres`, lot de 025 qui déclare `shadows.pages.lod_bias` | `shadow_view_writes_depth_only`, `shadow_view_reads_lod_bias`, `cut_change_logs_its_box` |
| `geometrie-a-detail-infini-editeur` | panneau « Détail infini », lignes d'inspecteur d'un maillage et d'une matière ; **outil d'audit** : `render.dense.audit`, `render.dense.convert`, panneau « Audit du détail infini » | fichiers du panneau dans `t3dd_editor` (nommés au départ) ; `V/src/audit.rs`, `V/tests/audit.rs` | `...-module` et les lots dont il montre l'état | chaque ligne n'appelle qu'une commande du §9 ; `audit_lists_blocking_materials`, `batch_convert_keeps_failed_meshes_unchanged` |
| `geometrie-a-detail-infini-cmp` | CMP-2 des deux côtés, image complète ; lignes de `bench/rendu-avance` | `bench/cmp-geometrie-massive/**` (lignes neuves) | tous les lots ci-dessus pris par défaut | C-10 et C-11 publiés avec machine, commande, commit |

### 14.2 Ordre

1. `...-brevets`, avant la validation de ce design.
2. `...-module`, puis en parallèle : `...-eparse`, `...-matieres`, `...-deformes-construction`,
   `...-plusieurs-cartes`.
3. Puis : `...-rayons-coupe`, `...-vues-d-ombre`, `...-deformes-rendu`, `...-feuillage-aire`,
   `...-relief` (après l'avis), `...-rayons-paquets`.
4. Puis : `...-feuillage-pieces` (après l'avis), `...-feuillage-briques` (après l'avis), `...-editeur`.
5. Enfin : `...-cmp`.

### 14.3 Lignes partagées (coutures)

| Couture | Fichier (possédé par) | Ce qu'un lot y ajoute |
|---|---|---|
| lecteurs de sommet | `shaders/compact.slang` de `014` (`geometrie-compacte`) | un appel par lecteur (`...-deformes-rendu`, `...-relief`, `...-matieres`) |
| tri par classe | `R/src/dense/cut.rs` de `014` (`rendu-hierarchie`) | une ligne d'appel (`...-matieres`) |
| bornes animées et de relief | `R/shaders/dense_traverse.slang` de `014` | la lecture des bornes, une ligne (`...-deformes-rendu`, `...-relief`) |
| réserve | `R/src/dense/residency.rs` de `014` | la source « éparse » (`...-eparse`) |
| modes de diagnostic | `R/src/diag/mod.rs` de `014` | une ligne par mode |
| table des modules connus | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (P1) | le module `virtual_geometry` et ses sous-modules (`...-module`) |
| tables du monde | `t3dd_world_build` (372) | l'appel de `build_bricks` (lot de 372 `monde-ouvert-briques`) |
