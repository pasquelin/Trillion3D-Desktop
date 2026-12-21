# Ombres, ciel et image — 10. Stack et dépendances, 12. Plan de tests et de mesures (partie 10/11)
Index : [Sommaire et validation](008-ombres-ciel-et-image-sommaire-et-validation.md)

## 10. Stack et dépendances

### 10.1 Aucune dépendance tierce de plus

Ce design n'ajoute **aucune** crate tierce. Tout ce qu'il demande existe déjà dans le dépôt ou s'écrit à
nous :

| Besoin du moteur (et le chantier où il arrive) | Ce qui le porte | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-----------------|-----------------------------------------------|
| demi-flottants côté processeur (P3) | `t3dd_math::half` (`to_half`, `from_half`) | — |
| code octaédrique d'une direction, pour les essais de l'atlas (P3) | `t3dd_math::octahedral` (Cigolle et coll., JCGT 2014) | — |
| positions du monde en `f64`, réduction relative à la caméra (P3) | `t3dd_math` (`double`, `world`) | — |
| tri et somme préfixe sur la carte (P3) | noyaux de `333-carte-graphique-noyaux-somme-prefixe-et-tri` | — |
| compilation des shaders, axes `Constant`, porte de chargement (P2, P3) | `013` (Slang) | — |
| mesures d'image (FLIP, scintillement, traînée) (P2, P3) | `mires` (module `measure`) | — |
| bruits de nuages (Perlin, Worley), bruit de flaque, anneaux de pluie (P3) | écrits par nous, générés au chargement ; leurs tirages viennent du Philox du socle (`t3dd_math::draw`, et son miroir Slang de la bibliothèque du socle, seul propriétaire) ; aucun générateur à nous | quelques centaines de lignes de Slang et leurs essais (lot L9) |
| formules de position du soleil et de la lune (P3) | écrites par nous d'après des formules publiques | un module et ses essais contre des éphémérides publiées (lot L7) |
| textures de bruit bleu (P3) | fichiers CC0 de Christoph Peters ([S35]), versés comme asset | si le lot ne peut pas confirmer la licence CC0 à la source, il génère son bruit bleu (algorithme « void and cluster » d'Ulichney, 1993) |

**Les trois critères de DEC-102** ne s'appliquent pas : aucun choix entre bibliothèques n'est fait.

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| aucune dépendance tierce directe | — | — | — | celles des crates du moteur déjà admises | admise |

### 10.2 Codes et données d'autrui : ce qui entre, ce qui sert d'étalon, ce qui est refusé

| Élément | Licence relevée | Usage ici | Verdict |
|---------|-----------------|-----------|---------|
| ombres de contact de Bend Studio | Apache-2.0 ([S22]) | étalon du banc `B-oci-3`, dans `bench/` seulement ; notre passe est écrite d'après la présentation | admise comme étalon |
| atmosphère précalculée de Bruneton | BSD-3-Clause ([S3]) | étalon possible du banc `B-oci-5` | admise comme étalon |
| modèle de ciel de Prague (code) | Apache-2.0 ([S9]) | étalon du banc `B-oci-5` ; ses fichiers de coefficients ont une licence **non vérifiée** : refusés tant que `B-oci-11` ne l'a pas lue | code admis, données en attente |
| CosmoScout VR (phase de Mie, éclipses) | MIT ([S8]) | lecture pour comprendre ; la table de phase est calculée par notre outil de cuisson | lecture seule |
| code d'exemple de l'atmosphère d'Epic | MIT, © Epic Games ([S4]) | **jamais lu pour écrire** (DEC-071) : nous écrivons d'après l'article | refusé |
| paquet de nuages de Nubis³ | aucun fichier de licence ([S14]) | rien | refusé |
| Gaia DR3 | contradiction de licence ([S11]) | rien | refusé (DEC-335) |
| code d'exemple de *GT7* | MIT selon la presse, **non vérifié** ([S32]) | rien : la courbe est écrite par nous | non utilisé |
| textures de bruit bleu de C. Peters | CC0 ([S35]) | asset de bruit | admise (liste blanche) |
| Oklab | article et formules publiés ([W10]) | les matrices de l'article, recopiées comme constantes nommées | formules : admises |

### 10.3 Frontières non Rust

**Aucune** crate-frontière demandée. Toutes les passes passent par `t3dd_gpu` et ses backends. Deux
capacités doivent être exposées par `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` pour la transparence exacte en mémoire de tuile : la lecture
locale de la tuile existe déjà dans l'API de `012` (`local_read`, `tile_dispatch`) ; **l'ordre de
tramage** (groupes d'ordre de tramage de Metal, vues ordonnées par le tramage de Direct3D 12, verrou de
fragment de Vulkan) est demandé à `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` par `R-OCI-17`, dans ses crates-frontière existantes. Sans
elle, `tile_exact` est bloqué et dit, `weighted` prend la place.

Bibliothèques à `unsafe` interne dont ce design dépend : aucune de plus que celles des designs dont il
dépend (`012`, `013`, `014`, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`).

### 10.4 Sources ajoutées par ce design (consultées le 2026-12-18)

Une source marquée « lu » ou « extrait » a été ouverte. Une source marquée « **non relu ici** » est citée par
son titre : le lot nommé la lit avant d'écrire l'algorithme qui s'y appuie (DEC-313).

| Id | Source | Ce qu'elle appuie |
|----|--------|-------------------|
| W1 | Hillaire, « A Scalable and Production Ready Sky and Atmosphere Rendering Technique », EGSR 2020, texte sur l'Eurographics Digital Library, https://diglib.eg.org/server/api/core/bitstreams/f17c98cb-60c8-4a58-b459-181dd009ef4e/content (§5.3, figure 4 : table de vue orientée selon la verticale locale, latitude non linéaire) ; diapositives du cours de 2020, https://blog.selfshadow.com/publications/s2020-shading-course/hillaire/s2020_pbs_hillaire_slides.pdf (lues par extrait) | §3.25 |
| W2 | JolifantoBambla, *webgpu-sky-atmosphere*, README, https://github.com/JolifantoBambla/webgpu-sky-atmosphere (paramétrisation uniforme de la table de vue pour plusieurs lumières) | §3.25 |
| W3 | Bauer, « Creating the Atmospheric World of *Red Dead Redemption 2* », SIGGRAPH 2019, Advances in Real-Time Rendering, https://www.realtimerendering.com/advances/s2019/index.htm (résumé) | §3.33 à §3.35, §3.48 |
| W4 | notes d'un projet tiers sur les diapositives de *RDR2*, https://github.com/pmndrs/clouds/blob/main/docs/research/rdr2-atmosphere.md (**source secondaire**) | §3.33, §3.34, §3.48 |
| W5 | Chan, « Dynamic Weather System for Project Dark », GDC 2022, https://media.gdcvault.com/GDC+2022/Speaker+Slides/DynamicWeatherSystemForProjectDark_Kaming_Chan.pdf (extrait : carte d'abri défilante comme une cascade) | §3.42 |
| W6 | Lagarde, série « Water drop » (2012-2013), https://seblagarde.wordpress.com/2013/03/19/water-drop-3a-physically-based-wet-surfaces et articles liés | §3.43 |
| W7 | Rockstar (Owen Shepherd) cité par Game Informer, 2026-09-29, repris par Eurogamer le 2026-09-30, https://www.eurogamer.net/gta6-rockstar-weather-systems-hurricanes-rainbows-rain | §3.32, §3.37, §3.45 |
| W8 | Rockstar (Aaron Garbut) cité par Edge n° 430, repris par Notebookcheck le 2026-11-05 | §3.32, §3.43 |
| W9 | Digital Foundry, critique de *GTA 6*, 2026-11-18, https://www.digitalfoundry.net/reviews/grand-theft-auto-6-a-landmark-achievement-that-redefines-a-console-generation | §3.32, §3.36 |
| W10 | Ottosson, « A perceptual color space for image processing », 2020, https://bottosson.github.io/posts/oklab/ (**non relu ici** : lu par le lot L18) | §3.64 |
| W11 | revendications 1 de US 12,263,404 B2, US 10,685,152 B2, US 11,534,688 B2 (Take-Two), https://patents.justia.com/patent/12263404, …/10685152, …/11534688 | §3.42, §3.43 |
| W12 | Rong et Tan, « Jump Flooding in GPU with Applications to Voronoi Diagram and Distance Transform », I3D 2006 (**non relu ici** : lu par le lot L15) | §3.39 |
| W13 | Engelhardt et Dachsbacher, « Octahedron Environment Maps », VMV 2008 (**non relu ici** : lu par le lot L4) | §3.15 |
| W14 | Chen, Paris et Durand, « Real-time Edge-Aware Image Processing with the Bilateral Grid », SIGGRAPH 2007 ; Mertens, Kautz et Van Reeth, « Exposure Fusion », Pacific Graphics 2007 (**non relus ici** : lus par le lot L17) | §3.62 |
| W15 | Andersson et coll., « Visualizing Errors in Rendered High Dynamic Range Images », Eurographics 2021 (**non relu ici** : lu par le lot L21) | §3.70 |
| W16 | FHWA, *Wet Weather Exposure Measures*, FHWA-RD-87-105, 1988, https://rosap.ntl.bts.gov/view/dot/897/dot_897_DS1.pdf (extrait lu : durée de séchage, tableaux 24 et 25, figure 27) | §3.43 |
| W17 | « Prediction of pavement water film depth and estimation of critical rainfall conditions », 2025, https://pmc.ncbi.nlm.nih.gov/articles/PMC11825053/ (extrait lu) | §3.43 |
| W18 | Atlas, « Optical Extinction by Rainfall », *Journal of Meteorology* 10, 1953, doi 10.1175/1520-0469(1953)010<0486:OEBR>2.0.CO;2 (lu) | §3.44 |
| W19 | McGuire et Bavoil, « Weighted Blended Order-Independent Transparency », JCGT 2(2), 2013, https://jcgt.org/published/0002/02/09/ (extrait lu : équations 7 à 10) | §3.52 |
| W20 | revendication 1 de US 12,315,068 B2 (Warner), https://patents.google.com/patent/US12315068B2/en (lue) | §3.15 |
| W21 | Senese et coll., « Using daily air temperature thresholds to evaluate snow melting occurrence and amount on Alpine glaciers by T-index models », *The Cryosphere* 8, 2014, https://tc.copernicus.org/articles/8/1921/2014/tc-8-1921-2014.pdf (extrait lu : densité de neige fraîche 140 kg/m³, tableau 6 des facteurs degré-jour) | §3.43 bis |
| W22 | Hock, « Temperature index melt modelling in mountain areas », *Journal of Hydrology* 282, 2003, doi 10.1016/S0022-1694(03)00257-9 ; Braithwaite 2008 (Weissfluhjoch 4,2 mm d⁻¹ K⁻¹) (extraits lus) | §3.43 bis |

## 12. Plan de tests et de mesures

### 12.1 Critères

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-2 zéro allocation | allocateur de test sur chaque système (météo, horloge céleste, rang des ombres, faits) et chaque enregistrement de passe | essais `*_allocates_nothing` | 0 |
| C-3 zéro compilation | compteur de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` après la porte de chargement, en changeant d'heure, de météo, de méthode de transparence et de niveau de qualité de filtrage | `bench/image-complete` | 0 |
| C-5 scène immobile | passes soumises et temps de carte, chaque module actif, scène et caméra immobiles | `bench/scene-immobile-gpu` (brief) ; `B-oci-1` | 0 passe de ce design après convergence et pose |
| C-6 régularité | temps d'image pendant un cycle jour-nuit accéléré et une averse qui traverse la vue | `bench/image-complete` | écart-type < 0,5 ms (C-6) |
| C-8, C-9 | parité des commandes et des réglages | essais de parité du socle | 100 % |
| C-10 | images par seconde, moyenne et 1 % le plus lent, sur `cmp-objets-dynamiques` et `cmp-geometrie-massive` en image complète, les deux moteurs au même réglage raisonnable | bancs `cmp-*` | plancher : plus que l'app de référence ; cible : le double |
| C-11 | écart HDR-FLIP à l'image de référence et stabilité (§3.70) | bancs `cmp-*` | plus proche et au moins aussi stable que l'app de référence |
| C-S1 | 1 M d'instances avec ombres et ciel | `bench/rendu-1m-instances` | ≥ 60 images par seconde ; l'écart avec P3 sans ombres est publié |
| coût par passe | temps de carte de chaque passe du §5.2, par niveau | `bench/image-complete` | publié (brief) |

### 12.2 Les bancs de ce design

Un banc à la fois, sur la machine de mesure du moment, qui n'est pas une référence (DEC-148). Les noms
`B-oci-n` sont ceux de l'étude (partie 5, §4), complétés.

| Banc | Scène | Mesure | Compare | Seuil proposé (validé par le mainteneur) |
|------|-------|--------|---------|-------------------------------------------|
| `B-oci-1` gel | ville de mesure, soleil, ciel, deux couches, brouillard, verre ; puis un soleil lent ; puis une lampe qui bouge | passes enregistrées et ms par domaine | l'état d'Unreal de `001` §4.10 (calculé) et sa mesure sur `cmp-*` | immobile : 0 passe ; soleil lent : une table du ciel par pas de 0,1°, une tranche par image |
| `B-oci-2` tranches | caméra qui tourne, qui avance à 5, 50, 500 m/s ; un décor qui change | ms par image ; texels par pixel atteints par tranche ; octets redessinés | cache défilant contre redessin complet | rotation : bandes neuves seules (`slice`) ou 0 redessin (`camera`) ; densité atteinte ≥ 90 % de la cible pour toute tranche non bornée |
| `B-oci-3` filtrage | mire `shadow-acne-grazing`, mire de pénombre, contact | FLIP du masque contre le mode de référence de `014` ; ms ; part qui scintille | PCF en mètres, ombres à moments (lointain), contact de Bend (étalon), filtre 5 × 5 d'Unreal | contact à l'arrêt : part qui scintille = 0 |
| `B-oci-4` exposition | tunnel, entrée et sortie | images jusqu'à 0,25 VE ; dépassement ; pompage ; pixels bornés | tampon sur la carte, avec et sans estimation a priori | aucune image hors de 2 VE de la cible après 0,5 s (à valider) |
| `B-oci-5` ciel | coucher de soleil, vallée et sommet, nuit, deux soleils | erreur contre le modèle de Prague (étalon) ; ms par table ; recalculs par seuil | tables de l'article, phase HG contre table de Mie | rotation : 0 recalcul |
| `B-oci-6` voile lointain | plaine de 200 km, monde de 2 km | bandes visibles ; écart à l'intégration par pixel | tranches non linéaires contre linéaires ; portée adaptée contre fixe | écart FLIP < 0,02 (à valider) |
| `B-oci-7` nuages | deux couches, cumulonimbus proche, vent fort, vol rapide | ms, mémoire, FLIP contre une marche dense, traînées | grille de lumière contre 80 échantillons ; 2,5D contre volume ; rejet de l'historique | aucune traînée sur la mire `fast-clouds` |
| `B-oci-8` brouillard | vallée brumeuse, lampes, volumes locaux | ms, mémoire, part qui scintille, FLIP | 160 × 90 × 64 contre 240 × 135 × 128 ; gel contre recalcul ; boîte min et max contre aucun historique | à l'arrêt : 0 passe après convergence |
| `B-oci-9` transparence | verre sur verre, fumée, feuillage | ms, mémoire, FLIP contre l'ordre exact du mode de référence | `tile_exact`, `weighted`, `sorted` | publié ; choix du défaut de `auto` |
| `B-oci-10` fin d'image | scène de nuit éclairée, scène de plein jour | ms, octets lus et écrits, énergie (somme de la lumière avant et après le bloom) | pyramide normalisée contre six gaussiennes ; exposition locale ; courbe `peak_adaptive` contre `neutral` | énergie conservée à 0,1 % près |
| `B-oci-11` licences | — | lecture des licences des données candidates (carte lunaire, catalogue d'étoiles, coefficients de Prague) | — | une donnée n'entre qu'après lecture (DEC-335) |
| `B-oci-12` repli d'ombres | 100 à 2 000 lumières (avec `bench/ombres-foule`) | ms, mémoire, FLIP, barreaux | repli rang par rang contre un facteur commun (pour mesure seulement, jamais livré) | budget tenu à 5 % près |
| `B-oci-13` météo | averse qui traverse une rue, puis soleil ; deux rues ; orage | coût processeur du pas météo, octets envoyés, ms des passes, temps de séchage, mire `rainbow` | — | temps clair : 0 tuile active, 0 octet envoyé |
| `B-oci-14` voile unique | brouillard de hauteur fort, horizon | double compte : écart entre voile composé et intégration de référence | raccord §3.26 contre deux voiles additionnés | écart FLIP < 0,02 (à valider) |
| `B-oci-15` bascule | une lampe s'éloigne, le budget baisse | saut visible (FLIP entre images successives), ms au 1 % le plus lent | fondu sur 0, 4, 8, 16 images | aucun saut au-dessus de la part qui scintille de référence |
| `B-oci-16` zones et effets | rue qui entre dans une grotte (trois zones imbriquées, fondus de 2 à 20 m) ; caméra fixe ; puis une pile de trois effets d'utilisateur à chaque ancre | µs de processeur par évaluation ; évaluations par seconde (fixe : 0) ; tables d'étalonnage refaites ; saut visible pendant un fondu ; ms de carte des ancres vides et pleines | même traversée dans Unreal (volumes de post-traitement), mêmes réglages ; `grading_step` de 0 à 0,01 | caméra fixe : 0 évaluation ; ancre vide : 0 passe ; aucun saut au-dessus de la part qui scintille de référence |

### 12.3 Essais nommés (unitaires et d'intégration)

| Essai | Vérifie |
|-------|---------|
| `still_scene_records_no_shadow_pass` | `OCI-INV-1`, EX-3 |
| `every_degradation_is_said` | `OCI-INV-2`, DEC-294 (1) |
| `atlas_tiles_are_powers_of_two` | `OCI-INV-3` |
| `pages_slot_is_reserved` | barreau `pages` bloqué et dit en P3 |
| `same_visibility_for_all_callers` | EX-6 : surfaces, froxels, translucides lisent la même valeur au même point |
| `rung_switch_blends_without_jump` | EX-7 : fondu borné |
| `budget_never_scales_all_maps_together` | voie de [P1] : une baisse ne touche qu'une lumière à la fois |
| `cascade_size_follows_density` | EX-5 : taille de chaque tranche pour une densité donnée |
| `cascades_are_rotation_stable` | rotation de 360° : taille des tranches inchangée ; seules les bandes neuves redessinées (`slice`), aucune (`camera`) |
| `dirty_tiles_cover_changed_boxes` | région sale exacte |
| `octahedral_tile_has_no_seam` | bordure (leçon D-3 de Trillion3D) |
| `contact_mask_is_stable_when_still` | bruit fixe |
| `colored_glass_tints_shadow` | §3.18 |
| `sky_view_table_is_rotation_free` | `OCI-INV-5` |
| `veil_is_counted_once` | §3.26 : composition proche et lointaine égale à l'intégration complète |
| `three_suns_are_drawn`, `night_sky_has_moon_and_stars` | `OCI-INV-6`, §3.28 |
| `ephemeris_matches_published_positions` | §3.29 |
| `sky_capture_is_spread_and_double_buffered` | §3.30, DEC-331 |
| `still_clouds_trace_nothing` | `OCI-INV-7` |
| `fast_clouds_reject_history` | DEC-294 (4) |
| `cloud_layer_overflow_is_refused` | `CL-20` |
| `clouds_volume_off_costs_nothing` | DEC-101 |
| `idle_weather_costs_nothing` | `OCI-INV-11` |
| `weather_is_deterministic_across_machines` | `OCI-INV-12`, T-MON-13 |
| `ground_dries_over_time` | DEC-334 |
| `snow_accumulates_and_melts` | §3.43 bis : chute, épaisseur, fonte au degré-jour, eau de fonte dans le film |
| `snow_at_matches_snow_cover_at` | même épaisseur sur la carte et sur le processeur, abri et pente compris |
| `wind_at_includes_vortices` | `R-TV-4` (1) |
| `weather_persists_through_save_and_load` | persistance |
| `top_down_map_holds_depth_only` | voie de US 12,263,404 |
| `standing_water_never_flows_between_tiles` | voie de US 10,685,152 |
| `fog_freezes_after_convergence`, `fog_dirty_columns_only` | §3.50 |
| `fog_grid_is_never_upsampled` | voie de [P6] |
| `no_transparent_no_pass` | EX-13 |
| `extinction_grid_slot_is_listed` | la méthode de `026` a sa place dans la liste ; sans le module de `026`, elle est refusée et dite |
| `tile_exact_matches_sorted_reference` | `OCI-INV-8` |
| `translucent_reads_fog_per_pixel` | EX-14 |
| `exposure_never_reads_back` | `OCI-INV-9`, EX-15 |
| `frozen_view_keeps_its_exposure` | §3.61 |
| `peak_change_keeps_the_grading_table` | `OCI-INV-10` |
| `bloom_conserves_energy` | §3.69 |
| `motion_blur_follows_shutter_time` | `CL-15` |
| `camera_effects_off_costs_nothing` | DEC-101, T-RND-48 |
| `zone_blend_is_order_independent`, `zone_fade_has_no_jump`, `zone_still_camera_evaluates_nothing`, `camera_grading_wins_over_zones`, `zone_explain_lists_every_contributor` | §3.72 |
| `empty_effect_anchor_costs_nothing`, `effect_not_ready_is_skipped_and_said`, `effect_undeclared_read_is_refused`, `screen_effects_anchor_is_unchanged`, `display_anchor_keeps_one_final_pass_when_empty` | §3.73 |
| `panini_zero_is_identity`, `panini_helpers_stay_on_their_object`, `panini_pick_inverts_the_warp` | §3.74 |
| `every_setting_description_matches_its_effect` | EX-18, `CL-12` |
| `*_allocates_nothing` (un par système et par enregistrement de passe) | C-2 |
| `module_absent_scene_still_loads` | §3.2 : une scène qui nomme un module absent se charge |

### 12.4 Mires (images de réglage)

Les mires vivent dans `mires` (P2) ; ce design en ajoute, chacune avec son lot : `shadow-acne-grazing`,
`colored-glass-shadow`, `sunset-altitude`, `moonrise`, `two-layers`, `cloud-kinds`, `fast-clouds`,
`sun-behind-camera`, `glass-in-fog`, `drying-street`, `rainbow`, `bloom-energy`. Chacune a son image de
référence (mode de référence de `014`, ou rendu hors temps réel décrit dans la fiche) et son seuil FLIP.

### 12.5 L'exemple livré

`examples/p3-image` (brief) : une scène éclairée par un soleil qui bouge, avec ciel, deux couches de
nuages, une averse qui traverse la rue puis sèche, brouillard, verre coloré et réglages d'image, pilotée
par commandes (`sky.time.set`, `weather.force`, `image.exposure.set`, `shadows.debug.view`). Il se lance
sans fenêtre (PIL-5) pour les bancs, et il dit, à chaque étape, les passes enregistrées.

### 12.6 Ce que pèse chaque module dans un jeu livré

Mesuré par chaque lot : taille du binaire du jeu d'exemple avec et sans le module (cible : moins de 1 % par
module, à mesurer), pipelines ajoutés à l'inventaire de `013`, mémoire de carte par niveau (§6.2). Pour
chaque module, l'essai « éteint ne coûte rien » : aucune passe, aucune mémoire de carte, aucun système
ordonnancé.

### 12.7 Les scènes de mesure à fabriquer

Chaque scène est fabriquée par un générateur à graine fixe (comme `scale-render` de `014`), sans asset
d'autrui ; la même scène est reproduite dans l'app de référence pour les bancs `cmp-*` (DEC-050).

| Scène | Contenu | Bancs |
|-------|---------|-------|
| `ville-de-mesure` | 2 km², 50 000 instances, rues, toits, vitrines, 500 lumières locales dont 64 rangées, un soleil | `B-oci-1`, `B-oci-2`, `B-oci-9`, `B-oci-12`, `B-oci-13`, `cmp-*` |
| `vallee-et-sommet` | relief de 3 km de dénivelé, deux caméras (vallée, sommet), coucher de soleil | `B-oci-5`, mire `sunset-altitude` |
| `plaine-200-km` | plaine plate de 200 km, balises tous les 10 km | `B-oci-6`, `B-oci-14` |
| `monde-maquette` | même plaine à l'échelle de 2 km | `B-oci-6` |
| `tunnel` | tunnel de 200 m, entrée et sortie en plein soleil | `B-oci-4` |
| `vallee-brumeuse` | brouillard de hauteur dense, 40 lampes, 12 volumes locaux | `B-oci-8` |
| `ciel-d-orage` | deux couches, trois cellules dont un cumulonimbus, vent de 15 m/s | `B-oci-7`, `B-oci-13` |
| `verre-sur-verre` | 6 vitres colorées qui se croisent, fumée, feuillage | `B-oci-9`, mire `colored-glass-shadow` |
| `foule-de-lumieres` | 100, 500, 2 000 lumières locales qui bougent | `B-oci-12`, `bench/ombres-foule` |

### 12.8 Ce que chaque banc décide

Un banc fixe un défaut ; il ne change jamais une promesse. La règle du bruit (DEC-103) et « tout gain
compte » (DEC-130) s'appliquent.

| Banc | Réglages dont il fixe le défaut | Défaut provisoire, d'ici le banc |
|------|---------------------------------|----------------------------------|
| `B-oci-2` | `shadows.sun.texels_per_pixel`, `.cascades.count`, `.split_blend`, `.direction_step_deg`, `.distance_m` | valeurs de la partie 017 |
| `B-oci-3` | `shadows.filter.taps`, `.penumbra_m`, biais, `shadows.contact.*` ; ombres à moments pour `far` ou non | PCF, biais de Trillion3D (leçon D-2) |
| `B-oci-4` | centiles, cases, temps d'adaptation, poids de l'estimation a priori | estimation éteinte |
| `B-oci-5` | `sky.recompute.*`, `sky.tables.samples`, `sky.ambient.threshold`, phase par table ou non | phase HG aux niveaux bas |
| `B-oci-6`, `B-oci-14` | tailles et répartition du voile lointain | 64 × 32 × 32, répartition au carré |
| `B-oci-7` | `sky.clouds.steps.max`, `.trace.*`, `.octaves`, `.history.max_speed_px`, voxel du volume | valeurs de la partie 017 |
| `B-oci-8` | `fog.volume.grid`, `.slice_law`, `.history_weight`, `.freeze_after_images`, fusion des passes | 160 × 90 × 64 au niveau `haut` |
| `B-oci-9` | `auto` de `transparency.method`, `tile_exact.layers`, `effects.prefer_weighted` | `tile_exact` là où la capacité est lue |
| `B-oci-10` | `image.bloom.*`, courbe par défaut, exposition locale | `neutral` d'ici le banc (DEC-348) |
| `B-oci-12` | `shadows.budget.*`, `shadows.atlas.redraw_tiles_max` | valeurs de la partie 017 |
| `B-oci-13` | vérifie les constantes de mouillage, de séchage, de flaques et de brume de pluie contre leurs sources ; arc-en-ciel aux niveaux hauts (DEC-348) | FHWA-RD-87-105 ([W16]), Gallaway ([W17]), Atlas 1953 ([W18]) |
| `B-oci-15` | `shadows.method.blend_images` | 8 |

### 12.9 Les réglages équitables face à Unreal

| Domaine | Réglage de l'app de référence, écrit dans la fiche | Notre réglage |
|---------|----------------------------------------------------|---------------|
| ombres du soleil | ombres classiques en cascades, au niveau de qualité le plus proche, **et** une seconde mesure avec son cache de cascades allumé par la console (son meilleur réglage raisonnable) | niveau `haut` |
| lumières locales | son cache de lumières locales par défaut ; même nombre de lumières à ombre | budget du niveau `haut` |
| ciel | atmosphère physique, mêmes coefficients ; capture de la lumière du ciel en temps réel allumée (pour suivre le soleil) | mêmes coefficients |
| nuages | son composant de nuages, couche équivalente à notre couche basse ; nos deux couches comptées à part | niveau `haut` |
| brouillard | §3.57 ter | §3.57 ter |
| fin d'image | exposition par histogramme, bloom par défaut, courbe filmique ; même définition de sortie, même agrandisseur ou aucun des deux | `final_image` par défaut |

### 12.10 Le résultat d'un banc de ce design

Chaque banc écrit un fichier JSON (règle 1 de `05-criteres-chiffres.md`) avec : la machine, la commande,
le commit, les réglages effectifs qui diffèrent des défauts (REG-10), la scène et sa graine, puis, par
passe : temps de carte médian et dispersion, passes enregistrées par image, octets lus et écrits quand le
compteur existe, mémoire de carte du module ; enfin les mesures d'image (FLIP, part qui scintille, traînée)
avec l'image de référence nommée. Un chiffre sans ces trois repères (machine, commande, commit) n'est pas
publié.

### 12.11 Les mires, une par une

| Mire | Ce qu'elle vérifie | Image de référence | Seuil |
|------|--------------------|--------------------|-------|
| `shadow-acne-grazing` | aucune acné ni décollement sous un soleil rasant (2° à 10°) | mode de référence de `014` | FLIP du masque < 0,05 (à valider) |
| `colored-glass-shadow` | l'ombre d'un vitrail est colorée, un récepteur devant la vitre ne l'est pas | rendu hors temps réel décrit dans la fiche | FLIP < 0,05 |
| `sunset-altitude` | la couleur du soleil change entre vallée et sommet | intégration par pixel de notre ciel (étalon interne) et modèle de Prague | écart de teinte publié |
| `moonrise` | la lune et les étoiles rougissent près de l'horizon | idem | publié |
| `two-layers` | deux couches se recouvrent, l'ombre de la haute tombe sur la basse | marche dense | FLIP < 0,05 |
| `cloud-kinds` | quatre sortes de nuages reconnaissables | marche dense | revue par le mainteneur |
| `fast-clouds` | aucune traînée quand le vent et la caméra vont vite | marche dense sans historique | traînée < seuil de `mires` |
| `sun-behind-camera` | des rayons de lumière quand le soleil est derrière la caméra | intégration par pixel | FLIP < 0,05 |
| `glass-in-fog` | le verre lit le brouillard par pixel | intégration par pixel | FLIP < 0,05 |
| `snow-cover` | la neige blanchit toits et pentes douces, pas les surfaces abritées ni les murs ; la fonte suit le degré-jour | courbe de la fiche | écart < 10 % |
| `drying-street` | une rue sèche en un temps fixé par la fiche, les creux gardent l'eau plus longtemps | courbe de séchage écrite dans la fiche | écart < 10 % |
| `rainbow` | l'arc à 42° de l'opposé du soleil, l'arc secondaire plus pâle | angle mesuré dans l'image | ± 1° |
| `bloom-energy` | la somme de la lumière avant et après le bloom | calcul | 0,1 % |
| `planet-from-orbit` | terminateur et ombre de la planète vus de l'espace | intégration par pixel | FLIP < 0,05 |

### 12.12 Les cas de non-régression tirés de Trillion3D (T3D-4)

Le journal des difficultés de Trillion3D (`015-…/011-etudes-trillion3d-lumiere-et-reflets-journal-des-difficultes.md`)
porte des difficultés qui concernent aussi le natif. Chacune reçoit ici son cas.

| Difficulté de Trillion3D | Cas de non-régression ici |
|--------------------------|---------------------------|
| D-2 aucune ombre visible (biais en profondeur normalisée) | biais en mètres (§3.17) ; mire `shadow-acne-grazing` |
| D-3 coutures entre faces d'un cube, acné rasante | bordure de l'octaèdre ; `octahedral_tile_has_no_seam` |
| D-4 bandes dans les ombres | disque de Poisson à rotation par bruit bleu fixe ; mire de pénombre de `B-oci-3` |
| D-5 dents le long d'un soleil rasant | densité par tranche (§3.13) ; mire `shadow-acne-grazing` à 2° |
| D-6 cascade qui glisse redessinée en entier | défilement en anneau ; `cascades_are_rotation_stable`, `B-oci-2` |
| D-7 ombre qui change avec la distance de la caméra (ouvert chez Trillion3D) | essai `shadow_does_not_depend_on_camera_distance` : un objet seul, caméra de 2 à 200 m, masque comparé à la référence |
| D-33 débordement des demi-flottants | borne `image.exposure.clip` ; `B-oci-4` compte les pixels bornés |
| D-35 image fixe jamais calme | gel exact (`032` §3.19) et bruit fixe du contact et du filtre ; part qui scintille = 0 à l'arrêt |
| D-37 changement de résolution dynamique : quelques images de grain | nuages et brouillard reprojettent à travers un changement de fraction (§3.38, §3.50) |
| D-38 boucle d'images bloquée par une capture de ciel | capture répartie, jamais dans l'image (§3.30) ; `sky_capture_is_spread_and_double_buffered` |

### 12.13 Les essais et bancs, par lot

| Lot | Essais | Bancs |
|-----|--------|-------|
| L1 | `same_visibility_for_all_callers`, `pages_slot_is_reserved`, `module_absent_scene_still_loads` | — |
| L2 | `every_degradation_is_said`, `budget_never_scales_all_maps_together` | `B-oci-12` |
| L3 | `still_scene_records_no_shadow_pass`, `cascade_size_follows_density`, `cascades_are_rotation_stable`, `dirty_tiles_cover_changed_boxes`, `shadow_does_not_depend_on_camera_distance` | `B-oci-1` (ombres), `B-oci-2` |
| L4 | `atlas_tiles_are_powers_of_two`, `octahedral_tile_has_no_seam` | `bench/ombres-foule` |
| L5 | `contact_mask_is_stable_when_still` | `B-oci-3` (contact) |
| L6 | `colored_glass_tints_shadow` | `B-oci-3` |
| L7 | `sky_view_table_is_rotation_free`, `veil_is_counted_once` | `B-oci-5`, `B-oci-6`, `B-oci-14` |
| L8 | `ephemeris_matches_published_positions`, `three_suns_are_drawn`, `night_sky_has_moon_and_stars` | — |
| L9 | `sky_capture_is_spread_and_double_buffered` | `B-oci-5` (capture) |
| L10 | `still_clouds_trace_nothing`, `fast_clouds_reject_history`, `cloud_layer_overflow_is_refused` | `B-oci-7` |
| L11 | `idle_weather_costs_nothing`, `weather_is_deterministic_across_machines`, `weather_persists_through_save_and_load` | `B-oci-13` (champ) |
| L12 | `ground_dries_over_time`, `top_down_map_holds_depth_only`, `standing_water_never_flows_between_tiles` | `B-oci-13` (sol) |
| L13 | déterminisme des éclairs ; mire `rainbow` | `B-oci-13` (orage) |
| L14 | `fog_freezes_after_convergence`, `fog_dirty_columns_only`, `fog_grid_is_never_upsampled` | `B-oci-8` |
| L15 | `clouds_volume_off_costs_nothing` | `B-oci-7` (volume) |
| L16 | `no_transparent_no_pass`, `tile_exact_matches_sorted_reference`, `translucent_reads_fog_per_pixel`, `extinction_grid_slot_is_listed` | `B-oci-9` |
| L17 | `exposure_never_reads_back`, `frozen_view_keeps_its_exposure` | `B-oci-4` |
| L18 | `bloom_conserves_energy`, `peak_change_keeps_the_grading_table` | `B-oci-10` |
| L19 | `motion_blur_follows_shutter_time`, `camera_effects_off_costs_nothing` | B7 de `032` |
| L20 | parité du panneau, `every_setting_description_matches_its_effect` (partie de l'éditeur) | — |
| L21 | exemple piloté sans fenêtre | `bench/image-complete`, `bench/scene-immobile-gpu`, `cmp-*` |

Chaque lot ajoute ses essais `*_allocates_nothing` (C-2) pour ses systèmes et ses enregistrements de passe.
