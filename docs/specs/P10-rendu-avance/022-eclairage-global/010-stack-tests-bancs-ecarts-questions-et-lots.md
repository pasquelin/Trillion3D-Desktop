# Éclairage global — 10. Stack ; 12. Tests et bancs ; 13. Écarts, demandes, risques, questions ; 14. Lots (partie 6/6)
Index : [Sommaire et validation](004-eclairage-global-sommaire-et-validation.md)

## 10. Stack et dépendances

**Aucune dépendance neuve.** Le design n'emploie que le workspace : `glam` par `t3dd_math`, le
compilateur de shaders de `013` (Slang), le graphe de `012`, les structures d'accélération de
`t3dd_gpu` (`010` §3.18), la suite Philox en Slang (lot `socle-philox-slang`). Les techniques publiées
(champ épars, collecte, reconstruction des reflets, ondelette) s'écrivent par nous d'après les
articles. Aucun code d'AMD (MIT), de NVIDIA (licence fermée) ni d'un autre moteur n'est lu ni repris.

| Besoin | Écrire nous-mêmes | Reprendre un code publié | Ce que coûte de le compléter |
|--------|-------------------|--------------------------|------------------------------|
| champ de distance épars construit sur la carte | offert, d'après la présentation d'AMD | Brixelizer (MIT, HLSL, D3D12 et Vulkan, pas Metal) | un portage vers Slang et Metal, plus long que l'écriture |
| débruiteur | offert (ondelette de `015` déjà écrite) | NRD : licence fermée, refusé | — |
| agrandisseur débruitant | appel du système ou du fabricant | MetalFX (système) ; DLSS Ray Reconstruction (licence fermée des SDK RTX) ; FSR Ray Regeneration (source MIT, bibliothèque signée précompilée) | par `t3dd_gpu` (crate-frontière déjà admise) ; aucun binaire ni code d'un fabricant dans le dépôt ; DLSS et FSR pris seulement si `032` §3.13 lit et admet leur licence |
| hiérarchie de boîtes du chemin « triangles en calcul » | offert, d'après H-PLOC (article d'AMD, HPG 2024) | aucun code repris | — |

| Dépendance | Version | Licence | Verdict |
|------------|---------|---------|---------|
| `glam` par `t3dd_math` (déjà) | celle du workspace | MIT ou Apache-2.0 | admise |

### Frontières non Rust

Aucune neuve. Le code de la carte est en Slang. L'appel de MetalFX passe par `t3dd_gpu`, crate-frontière
déjà inscrite ; aucun `unsafe` dans `t3dd_gi`.

## 12. Plan de tests et de mesures

### Bancs

Chaque banc vit dans `bench/` avec sa fiche (machine, commande, commit), un seul à la fois. Scènes :
mires de `t3dd_test_scenes_gi` et scène de comparaison du chantier. Référence : tracé de chemins de
T-RND-18 (spec `375` (tracé de chemins)), FLIP de T-RND-28. Chaque banc tourne **sur chaque chemin** du
§3.9 que la machine porte.

| Banc | Dossier | Ce qu'il mesure | Seuil ou cible publiée |
|------|---------|-----------------|------------------------|
| B-eg-1 | `bench/gi-qualite` | FLIP à la référence, diffus et spéculaire indirects, par terme P10, contre le niveau de `370` seul (B-li-1) : intérieur, vallée de 4 km, rue étroite, salle émissive, **cour et véhicule rouge mobile**, **miroir et objet hors champ**, feuillage, **foule** ; tracé d'écran de la collecte avec et sans (mire foule) ; champ lointain logiciel avec et sans (mire vallée) ; matière du clipmap fin 4³ contre 8³ (mires miroir et rue) | écrit la clé « ouvert » de la politique (§3.6) : gain ≥ `gi.open.min_flip_gain` ; publie les trois retards de `370` fermés ou non, point par point ; fixe `gi.gather.screen_trace`, `gi.field.material_voxels_near` ; garde ou retire le gain annoncé du champ lointain logiciel |
| B-eg-2 | `bench/gi-cout` | temps de carte par passe et par terme, rayons, octets, lancements, à 1440p et 4K, par niveau, **sur chaque chemin** (`software`, `compute_triangles`, `hardware_compute`, `hardware`) ; scène immobile ; file asynchrone ; structure de haut niveau reconstruite au changement contre partitionnée ; tracé d'écran ; champ lointain (mémoire, construction par cellule) ; micro-cartes d'opacité avec et sans (mire feuillage) ; taille de la configuration « référence » ; **côté référence** : son chemin par défaut et son cache du monde piloté par la carte (5.8, étude `001` §17) là où la version mesurée le porte | immobile : zéro passe, zéro rayon, zéro octet ; total ≤ `indirect.budget_ms` du niveau ; LUM-F1 et LUM-F3 publiés contre les deux chemins de la référence |
| B-eg-3 | `bench/gi-saccades` | pire image pendant : 1 000 objets qui apparaissent, une foule de 100 personnages qui bouge, une caméra à 30 m/s, une bascule de traceur ; tri des rayons de reflets | pire image ≤ budget + 0,5 ms ; fixe les budgets de construction et de briques |
| B-eg-4 | `bench/gi-fuites` | lumière à travers des murs de 10, 20 et 40 cm ; auto-ombres sur pentes douces ; feuillage, par chemin | < 1 % pour un mur d'au moins deux voxels du champ ; auto-ombre publiée ; écart matériel contre logiciel publié |
| B-eg-5 | `bench/gi-suivi` | images entre un changement de lumière et 95 % de la valeur finale, sondes tracées contre capturées | ≤ `gi.probes.trace_images` ; fixe `gi.probes.traces_per_image` |
| B-eg-6 | `bench/gi-debruitage` | FLIP, traînées en mouvement, scintillement, temps : débruiteur commun contre les outils des fabricants, chacun là où son matériel existe (MetalFX ; DLSS Ray Reconstruction ; FSR Ray Regeneration) ; mode `direct` contre `light_resolve` de `015` ; mode `shadows` sur la scène de `025` ; mode `path_traced` sur l'aperçu de `375` | écrit chaque ligne de la table de politique (vue en temps réel, aperçu du tracé de chemins) ; choisit le mode `direct` ; publie la mémoire de chaque outil. Sur M2 Max : MetalFX mesuré ; DLSS et FSR conçus sans être mesurés (DEC-142) |
| B-eg-7 | `bench/gi-precalcul` | durée et écart du précalcul par rayons contre par capture (`370` B-li-9) | publiés ; choisit la source par défaut |
| comparaison | `bench/cmp-eclairage-global` | la scène de comparaison dans les deux moteurs, même niveau : (a) éclairage global logiciel d'Unreal contre notre chemin logiciel ; (b) avec rayons matériels contre notre chemin matériel, là où la machine les porte ; (c) son cache du monde piloté par la carte (5.8) contre nos deux chemins, là où la version mesurée le porte ; images par seconde, temps de carte, FLIP à la référence ; captures côte à côte | **C-10** : plus d'images par seconde ; termes ≤ 70 % ; **C-11** : écart FLIP plus faible ; C-5 avec le système actif |

Sur M2 Max : (a) mesuré ; chemin `hardware_compute` mesuré ; chemin `hardware` à unité dédiée « conçu
sans être mesuré » jusqu'à une machine de famille 9 ou plus (DEC-142).

### Essais (dans `crates/t3dd_gi/tests/`)

| Essai | Ce qu'il prouve |
|-------|-----------------|
| `neutral_gi_matches_370_exactly` | sans P10, l'image de `370` est identique (§3.3) |
| `switching_tracer_keeps_probe_light` | bascule fondue, rien de vidé (§3.6, LUM-F11) |
| `every_tracer_path_selects_from_simulated_caps` | DEC-142 (3) |
| `still_scene_traces_no_ray` | D16, C-5 |
| `still_scene_rebuilds_no_tlas` | LUM-F7 |
| `gi_service_allocates_nothing` | D4 |
| `gi_never_waits_for_a_readback` | D3 |
| `scene_tracker_takes_no_lock` | D2 |
| `every_gi_variant_is_prepared_at_load` | D6, LUM-F4 |
| `gi_passes_declare_their_reads` | D8 |
| `far_from_origin_traces_are_stable` | D12 |
| `cell_load_builds_under_budget` | D13 |
| `ray_bias_follows_cut_error` | §3.11, CL-11 |
| `full_field_falls_back_and_says_so` | LUM-F10 |
| `field_resize_keeps_tracing` | LUM-F6 |
| `moving_object_bounces_off_screen` | retard 1 de `370` |
| `hit_shadow_reuses_view_shadows` | EX-14, LUM-F13 |
| `exhausted_ray_reads_sky_never_black` | leçon D-13 |
| `reflection_reuse_rejects_hidden_hits` | REF-F2 |
| `no_reservoir_is_kept` | DEC-149 : aucune ressource gardée d'une image à l'autre ne porte un choix (revue des ressources du graphe déclarées par le module) |
| `denoiser_keeps_energy_under_jitter` | leçon de Trillion3D ; règle de `032` §3.36 |
| `denoiser_follows_an_exposure_jump` | Q-12 |
| `bake_by_rays_rebuilds_only_changed_bricks` | D10 |
| `module_off_costs_nothing` | DEC-101 |
| `denoiser_kernel_ignores_occluder_distance` | brevet US 10,740,954 évité : deux entrées qui ne diffèrent que par la distance à l'occulteur rendent la même sortie, dans tous les modes (cadre commun) |
| `history_box_uses_min_max_only` | brevet US 11,600,036 évité : la boîte d'historique ne lit ni moyenne ni écart (§3.29) |
| `compute_triangles_match_hardware_hits` | le chemin « triangles en calcul » rend le même impact que le chemin matériel (`006` §3.18) |
| `ray_kind_mask_hides_without_removing` | un bit de sorte de rayon cache un objet à cette sorte seule ; la structure ne change pas (`006` §3.12) |
| `reference_scene_drops_no_object` | la configuration « référence » n'omet aucun objet en silence ; elle se libère à l'arrêt (`006` §3.18) |
| `gather_range_differs_per_direction` | brevet US 12,354,210 évité : deux directions d'un même pixel ont deux portées, jamais tirées de l'espacement (`007` §3.20) |
| `noise_seed_makes_frames_repeat` | `gi.noise.seed` : deux exécutions rendent la même image |

### Mires (`t3dd_test_scenes_gi`)

`mires-gi-vehicule` (cour, véhicule rouge mobile), `mires-gi-miroir-hors-champ`, `mires-gi-murs-fins`,
`mires-gi-feuillage`, `mires-gi-foule`, `mires-gi-vallee` (4 km), `mires-gi-bascule` (traceur changé
en boucle). Chacune déclare ses sources et sa référence (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`).

### Exemple

`examples/p10-eclairage-global` : la scène de `370` plus un véhicule mobile, un miroir et un objet hors
champ ; le traceur et chaque terme se changent par commande.

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief et aux règles

| Écart | Coût | Pourquoi |
|-------|------|----------|
| le brief cite « rééchantillonnage » pour l'éclairage global | aucun | DEC-149 l'écarte ; T-RND-9 amendé |
| le brief demande un amendement validé de `docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md` | aucun | DEC-322 : plus d'amendement ; les précisions s'écrivent au texte de `370` par les lots nommés (§13.2) ; aucune promesse de `370` retirée |
| le brief cite `docs/specs/P10-rendu-avance/022-eclairage-global/004-eclairage-global-sommaire-et-validation.md` | aucun | les designs vivent dans ce dossier (DEC-323) |
| ombres tracées de lumières nombreuses hors d'ici | aucun | `P10/025` les porte ; ce design donne la bibliothèque et le mode `shadows` |

### 13.2 Demandes aux autres designs

Ce design n'écrit dans aucun autre dossier. Chaque demande s'écrit au texte du design visé, par le lot
nommé ; aucune promesse n'y est retirée (DEC-264).

| Id | Design visé | Demande | Où dans son texte | Lot |
|----|-------------|---------|-------------------|-----|
| R-EG-1 | `370` | `indirect.slang` importe `gi_terms.slang` (une ligne) ; la formule de §3.26 gagne le terme tracé (§3.3 ici) ; `IndirectQuery` gagne le drapeau `TRANSLUCENT_TRACED` ; `ambient_version` entre `gi_version` | §3.6, §3.26 | L1 |
| R-EG-2 | `370` | `TermStatus` et sa table §3.8 gagnent les quatre termes P10 ; le repli ordonné §3.9 place les étapes P10 en tête | §3.8, §3.9, §4 | L1 |
| R-EG-3 | `024` | `ImageZone`, famille « lumière indirecte » (R-LI-4 de `370`) : champs `gi_trace_distance_m`, `gi_max_traced_roughness`, `gi_sky_leak`, `gi_probes_cap`, `gi_gather_cap`, `gi_reflections_cap`, `gi_denoise_cap`, `gi_rays_scale` (§9 de `009`) ; chacun ne fait que **baisser** (DEC-364) | §3.72 | L1 |
| R-EG-4 | `370` | `indirect.bake.source` (`capture`, `rays`) ; `indirect.probes.status` dit la source de chaque sonde ; `probe_integrate` accepte des texels venus de rayons ; une sonde tracée ne se capture pas | §3.13, §3.14, §3.20, §9 | L5 |
| R-EG-5 | `015` | lecture d'une matière par indice hors du tampon de visibilité (à un impact), masque d'opacité dans la table ; `sample_lights` appelable hors d'un pixel | §3.28, §3.29 | L4 |
| R-EG-6 | `369` | colonnes des réglages marqués « groupe » du §9 ici, dans le groupe `indirect_light` | sa table commune | L1 |
| R-EG-7 | `P10/021` | rendre une coupe de la hiérarchie à une erreur donnée, sans dépendre de la vue de tramage ; publier l'erreur géométrique de chaque grappe ; une structure de grappe par page là où l'API les porte | son design, à écrire | L9 |
| R-EG-8 | `024` | la passe translucide appelle la bibliothèque de tracé pour le reflet et la réfraction tracés (drapeau `TRANSLUCENT_TRACED`) | §3.42 (translucide) | L8 |
| R-EG-9 | `026` | lire `field_sample` pour les collisions et la lumière des volumes, à la place de la profondeur d'écran (DEC-349) | son rendu et ses collisions | — |
| R-EG-10 | `372-monde-ouvert` | publier les coupes HLOD de chaque cellule pour la scène lointaine, au chargement de la cellule | ses sorties par cellule | L9 |
| R-EG-11 | `P10/025` | prendre le mode `shadows` de `t3dd_denoise` ; tracer par `gi_trace.slang` (trois chemins, triangles en calcul compris) avec le bit « ombre » ; choisir ses objets par ce bit, sans rien retirer ; aucun débruiteur d'ombre à part | son texte | L6, L13 |
| R-EG-12 | `015` | l'ondelette à trous de §3.27 vit dans une bibliothèque Slang importable ; le mode `direct` peut remplacer `light_resolve` par la même entrée, selon la politique (B-eg-6) | §3.27 | L6 |
| R-EG-13 | `032` | §3.13 : « l'agrandisseur débruitant reste hors de P3 (T-RND-19, P10) » nomme `P10/022` ; pris, il remplace l'agrandisseur de la vue, sous le budget de mémoire de DEC-331 | §3.13 | L10 |
| R-EG-14 | `010` | capacités lues et forçables : structure de haut niveau partitionnée, grappes d'accélération (à côté de réordonnancement et micro-cartes, déjà listées) | §3.18 | L2 |
| R-EG-15 | `020-audio` | lire la scène tracée par `gi_trace.slang` (déjà prévu par sa table) | — | — |
| R-EG-16 | `030` | publier la coupe de triangles des tuiles de terrain à une erreur donnée, et la version d'une tuile modifiée (`006` §3.11) | ses sorties de tuiles | L2 |
| R-EG-17 | `371` | publier, à une erreur donnée, la primitive de brins pour les rayons (sphères balayées, courbes, boîtes) ou ses cartes lointaines ; une forme englobante par chevelure (`006` §3.11) | ses sorties de rayons | L2 |
| R-EG-18 | `P10/375` | débruiter son aperçu par le mode `path_traced` de `t3dd_denoise` ; tracer par `gi_trace.slang` sur la configuration « référence » (`006` §3.18) ; aucune crate de débruitage à part | son texte | L6, L2 |
| — | `tools/crates.tsv`, `docs/regles/16-decoupage-en-crates.md` | lignes `t3dd_gi` (P10, couche 3), `t3dd_denoise` (P10, couche 3) et `t3dd_test_scenes_gi` | lignes neuves | L1, L6 (DEC-226) |
| — | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | les huit modules du §3.5 | table des modules | L1, puis chaque lot |
| — | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | le domaine `gi` à l'annuaire | annuaire | L1 |

### 13.3 Risques

| Risque | Ce qui le lèverait | Repli écrit |
|--------|--------------------|-------------|
| le traceur logiciel coûte trop sur un appareil modeste | B-eg-2 par niveau | la politique le ferme (§3.6) ; `370` seul |
| le chemin `hardware_compute` du M2 Max est plus lent que le champ | B-eg-1, B-eg-2 | la politique prend `software` sur cet appareil (Q-EG-1) |
| fuites ou auto-ombres du champ à 0,1 m | B-eg-4 | voxel plus fin par niveau ; chemin matériel là où il existe |
| reconstruction de la structure de haut niveau trop chère sans partitions | B-eg-2, B-eg-3 | structure des mobiles à part (§3.12) ; budget |
| feuillage découpé mal représenté dans le champ (faiblesse connue d'AMD) | B-eg-4, mire `mires-gi-feuillage` | masque d'opacité lu à la construction des briques ; densité réduite dite |
| brevets : US 10,614,613 (hachage), US 12,354,210 (rayons de même longueur tirée de l'écart des sondes, puis retracés), US 10,621,774 et US 10,796,474 (EA, rayons de reflet selon la rugosité ; le second reprend aussi les reflets des voisins « atteignables »), US 10,740,954 (NVIDIA, noyau d'ombre tiré de la distance à l'occulteur), US 11,600,036, US 12,423,905, US 12,437,371 (débruitage), US 12,423,906 (mémoire par pixel), US 12,749,148 (Arm, débruitage avec gigue) | un conseil en propriété industrielle avant la vente (DEC-149, DEC-161) | la forme écrite évite chaque revendication 1 lue : portée propre à chaque direction ; nombre de rayons fixé par niveau, jamais tiré de la rugosité ; noyau isotrope ; boîte par minimum et maximum (étude `003` §6, §7) |
| texte source de US 10,740,954 non relu (site indisponible le 2026-12-19) | relire avant L6 | lecture de la spec `025` reprise ; essai `denoiser_kernel_ignores_occluder_distance` |
| revendications autres que la 1 non lues | même conseil | idem |

### 13.4 Questions au mainteneur

Elles ne bloquent pas les lots L1 à L9.

- **Q-EG-1 — Chemin par défaut sur une carte sans unité de rayons (M2 Max, beaucoup de PC).**
  1. **La mesure choisit, par appareil** (recommandé) : `auto` prend le chemin que B-eg-1 et B-eg-2
     classent premier (`software` ou `hardware_compute`), écrit dans la table de politique ; rien
     n'est supposé. Raison : DEC-142 et DEC-148 ; aucune donnée ne tranche avant la mesure.
  2. Toujours `software` sans unité dédiée.
  3. Toujours `hardware_compute` quand l'API existe.
  Tranché le 2026-12-19 (DEC-367) : option 1, la mesure choisit, par appareil.
- **Q-EG-2 — L'agrandisseur débruitant du système (MetalFX et outils des fabricants).**
  1. **Option éteinte par défaut, allumée par la politique si B-eg-6 le montre meilleur** (recommandé).
     Raison : DEC-146 (4), jamais le seul chemin ; le gain se prouve.
  2. Allumé par défaut là où il existe.
  3. Jamais.
  Tranché le 2026-12-19 (DEC-367) : option 1, éteint par défaut ; allumé par la politique si B-eg-6 le montre meilleur.
- **Q-EG-3 — Lecture des brevets du §13.3 par un conseil.**
  1. **Avant la vente commerciale, avec ceux de `370` et `025`** (recommandé). Raison : même logique
     que DEC-149 et DEC-161 ; la forme écrite évite déjà chaque revendication 1 lue.
  2. Avant le code de P10.
  Tranché le 2026-12-19 (DEC-367) : option 1, avant la vente commerciale, avec 370 et 025.

## 14. Découpage en lots

Abréviation : `G/` = `crates/t3dd_gi/`. Les lots portent le nom court de la spec, `eclairage-global`,
un numéro sans trou et un nom en français. Un lot, un arbre, une branche (DEC-062). **Chaque fichier a
un seul propriétaire.** Seule exception : une **ligne de déclaration** dans un fichier d'un autre lot,
nommée ci-dessous. Réglages et commandes de chaque lot : `G/src/settings/<lot>.rs`,
`G/src/commands/<lot>.rs`.

| Lot | Contenu | Fichiers possédés | Lignes de déclaration ailleurs | Dépend de | Critère de fin |
|-----|---------|-------------------|--------------------------------|-----------|----------------|
| `eclairage-global-L1-contrat` | crate, modules, `GiModule`, état, coût, table des chemins, bascule et fondu, politique « ouvert », `gi_terms.slang` neutre, termes P10 dans le budget, mires | `G/Cargo.toml`, `G/src/lib.rs`, `G/src/status.rs`, `G/src/paths.rs`, `G/src/switch.rs`, `G/src/budget.rs`, `G/src/settings/mod.rs`, `G/src/settings/base.rs`, `G/src/commands/mod.rs`, `G/src/commands/base.rs`, `G/shaders/gi_terms.slang`, `G/tests/contract.rs`, `crates/t3dd_test_scenes_gi/**` | `tools/crates.tsv`, `members` ; modules à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; domaine à l'annuaire ; l'import de `gi_terms.slang` dans `indirect.slang` de `370` (une ligne) ; R-EG-1, R-EG-2, R-EG-3, R-EG-6 au texte des designs visés | `370` L1 ; `010` (rayons) | `neutral_gi_matches_370_exactly`, `every_tracer_path_selects_from_simulated_caps`, `switching_tracer_keeps_probe_light` verts |
| `eclairage-global-L2-scene-tracee` | coupes (terrain et brins compris), structures de bas et de haut niveau persistantes, partitions, mobiles à part, budgets, compaction, `TraceProxy`, bits de sorte de rayon, micro-cartes d'opacité, configuration « référence », chemin matériel de `gi_trace.slang` | `G/src/scene/**`, `G/src/settings/scene.rs`, `G/src/commands/scene.rs`, `G/shaders/gi_trace.slang`, `G/tests/scene.rs` | `mod scene;` dans `G/src/lib.rs` ; lignes dans `settings/mod.rs`, `commands/mod.rs` ; R-EG-14 | L1 | `still_scene_rebuilds_no_tlas`, `ray_bias_follows_cut_error`, `ray_kind_mask_hides_without_removing`, `reference_scene_drops_no_object` verts |
| `eclairage-global-L3-champ` | champ épars, briques de matière, champs d'objets mobiles, formes des personnages, chemin logiciel de `gi_trace.slang`, `field_sample` | `G/src/field/**`, `G/src/settings/field.rs`, `G/shaders/field_build.slang`, `G/shaders/field_trace.slang`, `G/tests/field.rs`, `bench/gi-fuites/**` | `mod field;` dans `G/src/lib.rs` ; ligne dans `settings/mod.rs` ; l'import de `field_trace.slang` dans `gi_trace.slang` (une ligne) | L2 | `full_field_falls_back_and_says_so`, `field_resize_keeps_tracing` verts ; B-eg-4 publié |
| `eclairage-global-L4-impacts` | `gi_hit.slang` : direct par l'arbre de `015`, ombre `maps_then_rays`, rebond par les sondes, ciel, émission | `G/shaders/gi_hit.slang`, `G/src/settings/hit.rs`, `G/tests/hit.rs` | ligne dans `settings/mod.rs` ; R-EG-5 | L2, L3 | `hit_shadow_reuses_view_shadows`, `exhausted_ray_reads_sky_never_black` verts |
| `eclairage-global-L5-sondes-tracees` | `probe_trace`, sondes de reflets rallumées par rayons, objets mobiles dans les sondes, précalcul par rayons | `G/src/probes.rs`, `G/shaders/probe_trace.slang`, `G/src/settings/probes.rs`, `G/tests/probes.rs`, `bench/gi-suivi/**`, `bench/gi-precalcul/**` | `mod probes;` dans `G/src/lib.rs` ; ligne dans `settings/mod.rs` ; la source `rays` dans l'outil de précalcul de `370` (une ligne) ; R-EG-4 | L4 ; `370` L4, L6, L10 | `moving_object_bounces_off_screen`, `still_scene_traces_no_ray`, `bake_by_rays_rebuilds_only_changed_bricks` verts ; B-eg-5, B-eg-7 publiés |
| `eclairage-global-L6-debruiteur` | crate `t3dd_denoise` : cadre commun, modes `diffuse`, `reflections`, `shadows`, `direct`, `path_traced`, ondelette importée, réglages `gi.denoise.*` | `crates/t3dd_denoise/**`, `bench/gi-debruitage/**` | ligne de `t3dd_denoise` dans `tools/crates.tsv` et `members` ; dépendance dans `G/Cargo.toml` ; R-EG-11, R-EG-12, R-EG-18 | L1 ; `032` L3 | `denoiser_keeps_energy_under_jitter`, `denoiser_follows_an_exposure_jump`, `no_reservoir_is_kept`, `denoiser_kernel_ignores_occluder_distance`, `history_box_uses_min_max_only` verts ; B-eg-6 (partie commune) publié |
| `eclairage-global-L7-collecte` | sondes d'écran, guidage par le monde, résolution, occlusion qui remplace celle d'écran, gel | `G/src/gather.rs`, `G/shaders/gather_*.slang`, `G/src/settings/gather.rs`, `G/tests/gather.rs` | `mod gather;` dans `G/src/lib.rs` ; ligne dans `settings/mod.rs` ; l'appel dans `gi_terms.slang` (une ligne) | L4, L6 | B-eg-1 (collecte, mire foule) publié ; essais de gel et `gather_range_differs_per_direction` verts |
| `eclairage-global-L8-reflets-traces` | reflets tracés, tri, reconstruction, rebonds, translucide et réfraction tracés, remplacement de la vue miroir | `G/src/reflections.rs`, `G/shaders/reflect_*.slang`, `G/src/settings/reflections.rs`, `G/tests/reflections.rs` | `mod reflections;` dans `G/src/lib.rs` ; ligne dans `settings/mod.rs` ; l'appel dans `gi_terms.slang` (une ligne) ; R-EG-8 | L4, L6 | `reflection_reuse_rejects_hidden_hits` vert ; B-eg-1 (reflets) publié |
| `eclairage-global-L9-lointain-et-grappes` | scène lointaine par HLOD ; champ épars par cellule HLOD au chemin logiciel ; coupe de `021` et grappes d'accélération | `G/src/far.rs`, `G/src/scene_clusters.rs`, `G/src/settings/far.rs`, `G/tests/far.rs` | `mod far; mod scene_clusters;` dans `G/src/lib.rs` ; ligne dans `settings/mod.rs` ; R-EG-7, R-EG-10 | L2, L3 ; `021` (coupe) ; `372` (HLOD) | `far_from_origin_traces_are_stable` vert ; B-eg-1 (vallée) publié |
| `eclairage-global-L10-debruiteur-systeme` | module `gi_denoise_system` : appel des outils des fabricants, table de politique unique (vue en temps réel, aperçu du tracé de chemins), mémoire et libération | `crates/t3dd_denoise/src/system.rs`, `crates/t3dd_denoise/tests/system.rs` | `mod system;` dans `crates/t3dd_denoise/src/lib.rs` ; R-EG-13 | L6 ; `032` L6 et L7 (socle des fabricants, MetalFX) | B-eg-6 (outil du système) publié |
| `eclairage-global-L11-editeur` | sous-section « Rayons », lignes d'état, vues de diagnostic | `crates/t3dd_editor/src/quality_gi.rs`, `crates/t3dd_editor/tests/quality_gi.rs` | l'appel dans la section « Lumière indirecte » de `370` L11 (une ligne) ; libellés | L1 à L10 | parité du panneau : aucune action sans commande |
| `eclairage-global-L13-triangles-en-calcul` | chemin « triangles en calcul » de `gi_trace.slang` : construction H-PLOC sur la carte, hiérarchie large, parcours exact en calcul, valeur `compute_triangles` de `gi.tracer` | `G/src/compute_bvh.rs`, `G/shaders/bvh_build.slang`, `G/shaders/bvh_trace.slang`, `G/tests/compute_triangles.rs` | `mod compute_bvh;` dans `G/src/lib.rs` ; l'import de `bvh_trace.slang` dans `gi_trace.slang` (une ligne) | L2 | `compute_triangles_match_hardware_hits` vert ; B-eg-2 (chemin `compute_triangles`) publié |
| `eclairage-global-L12-comparaison` | banc de comparaison, coût global, saccades, qualité, exemple | `bench/cmp-eclairage-global/**`, `bench/gi-cout/**`, `bench/gi-saccades/**`, `bench/gi-qualite/**`, `examples/p10-eclairage-global/**` | ligne de l'exemple dans `members` | L1 à L9 | B-eg-1, B-eg-2, B-eg-3 et la comparaison publiés ; C-10, C-11, C-5 écrits au rapport du chantier |

**Ordre.** L1 ; puis L2 et L6 en parallèle ; L3 et L13 après L2 ; L4 après L3 ; L5, L7, L8 après L4
(L7 et L8 après L6 aussi) ; L9 après L3 ; L10 après L6 ; L11 et L12 à la fin (L12 après L13 aussi).
