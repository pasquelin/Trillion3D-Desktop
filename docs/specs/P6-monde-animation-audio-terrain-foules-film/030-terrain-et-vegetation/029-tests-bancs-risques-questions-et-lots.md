# Terrain et végétation — 10. Stack ; 12. Tests et mesures ; 13. Écarts, risques, questions ; 14. Lots ; 15. Précisions
Index : [Sommaire et validation](020-terrain-et-vegetation-sommaire-et-validation.md)

## 10. Stack et dépendances

**Aucune dépendance neuve.** Ce design emploie ce que le moteur a déjà : `t3dd_math` (Philox, positions `f64`, demi-flottants),
`t3dd_ecs`, `t3dd_scene`, `t3dd_settings`, `t3dd_command`, `t3dd_tasks`, `t3dd_asset` et `t3dd_streaming` (`017`, `018`),
`t3dd_renderer` et `t3dd_geometry` (`014`), `t3dd_material` (`015`), `t3dd_weather` et `t3dd_shadows` (`024`),
`t3dd_physics` (`027`), `t3dd_render_graph`, `t3dd_shader`, `t3dd_gpu`. La lecture d'OpenEXR et de PNG 16 bits passe par
l'import de `018` (sa chaîne de licences y est contrôlée) ; aucune bibliothèque n'est ajoutée ici.

| Besoin du moteur (et le chantier où il arrive) | Candidate A | Candidate B | Si cela manque : ce que coûte de le compléter |
|---|---|---|---|
| maillage du sol sur la carte (P6) | quadtree et fondu à nous (CDLOD, publication) | `bevy_terrain` (MIT ou Apache-2.0, lié à Bevy : lecture seule, étude `019` §3) | écrit ici ; aucune dépendance |
| quantification et compression des hauteurs (P6, P4) | à nous + zstd de `017` | LERC (Apache-2.0 pour le code, brevet d'Esri hors de notre champ) : écarté | rien |
| générateur d'aléa (P1) | Philox du socle | PCG 32 bits (second générateur) : écarté | rien |

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|---|---|---|---|---|---|
| aucune neuve | — | — | — | — | — |

### Frontières non Rust

Aucune. Ce design n'appelle aucun code qui n'est pas du Rust ; les shaders sont en Slang (`docs/regles/04-stack-imposee.md`).
Les bibliothèques tierces qu'il traverse (couche GPU, Jolt partagé de DEC-296 et DEC-346, zstd de `017`) ont leurs
crates-frontière dans leurs propres designs.

## 12. Plan de tests et de mesures

### 12.1 Critères du chantier

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---|---|---|---|
| `C-2` zéro allocation | allocateur qui compte, caméra mobile, vent actif, opérations en cours | `terrain_image_allocates_nothing`, `vegetation_image_allocates_nothing`, `grass_image_allocates_nothing` | 0 |
| `C-3` zéro compilation après chargement | compteur de la couche GPU | `terrain_creates_no_pipeline_after_load` (et plantes, herbe) | 0 |
| `C-5` scène immobile | passes soumises, octets envoyés, temps processeur | `bench/scene-immobile-gpu` (terrain, forêt, prairie) ; `still_terrain_submits_nothing`, `still_forest_submits_nothing`, `still_grass_submits_nothing` | 0 passe ; seuil de `014` |
| `C-6` régularité | temps d'image sur la traversée | `bench/terrain-streaming` | écart-type < 0,5 ms ; 1 % ≥ 90 % de la moyenne |
| `C-8`, `C-9` | parité des commandes, couverture des réglages | essais de parité de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | 100 % |
| `C-10` | images par seconde contre l'app de référence, moyenne et 1 % | `bench/cmp-terrain-vegetation`, `bench/cmp-traversee` (CMP-3) | plancher : strictement plus ; cible : le double |
| `C-11` | écart à l'image de référence et stabilité | mêmes bancs ; FLIP en Rust de `mires-L2` | plus proche et plus stable que l'app de référence |
| coût GPU du sol | temps par passe selon l'étendue et le niveau | `bench/terrain` | publié par niveau ; cible ≤ 1 ms au niveau `moyen` sur la machine de la classe (étude `017` : FC5 ≈ 2 ms, non comparable) |
| coût GPU des plantes | par passe, 10⁴ à 10⁷ plantes, avec et sans ombres, au vent et immobile | `bench/vegetation` | publié ; cible `moyen` ≤ 2,25 ms (étude `004` §4, cible non prouvée) |
| coût GPU de l'herbe | par étage, trois régimes | `bench/herbe` | `grass.budget_ms` du niveau |
| coût d'une retouche | durée de la mise à jour d'une zone, sans saccade | `bench/terrain-edition` | aucune image > 1,5 × la période de l'écran pendant un trait de 50 m |
| chargement | traversée à 30, 55 et 278 m/s | `bench/terrain-streaming` | aucune image manquée ; mémoire ≤ budgets |
| `C-1` | build incrémental d'une crate feuille | mesure de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` | < 5 s |

### 12.2 Bancs

| Banc | Ce qu'il mesure | Qui l'écrit |
|---|---|---|
| `bench/terrain` | scénarios « plaine », « montagne », « vallée » (occlusion), « vue de 20 km », « relief fin » (galets, rochers, falaise rasante, §3.25 bis) ; ms par passe, nœuds, paquets testés et gardés, triangles | lot `terrain-bancs` |
| `bench/terrain-streaming` | traversée à vitesse de véhicule et d'avion ; images manquées, mémoire, tuiles en attente | lot `terrain-bancs` |
| `bench/terrain-edition` | traits de 10 et 50 m, érosion ; ms par coup, images au-dessus de la période, mémoire de l'historique | lot `terrain-bancs` |
| `bench/vegetation` (B-arbres-1, 6, 7, 9, 13) | forêt à graine fixée (mire `foret`) ; ms par étage, plantes gardées, mémoire, ombres au vent | lot `terrain-bancs` |
| `bench/herbe` (B-herbe-1, 2, 5 à 10) | mire `herbe` (prairie à graine fixée, trois zones, contre-jour, pousseur, vent réglable) ; trois régimes (fixe, 2 m/s, 30 m/s avec rotation brusque), dix tours | lot `terrain-bancs` |
| `bench/cmp-terrain-vegetation` | même scène que l'app de référence : herbe de paysage par défaut, génération sur la carte, feuillage virtualisé pour les arbres seulement ; trois régimes ; scène « relief fin » contre la tessellation de son terrain virtualisé | agent de mesures |
| `prep-monde-terrain` (existant) | quadtree contre clipmap contre CBT ; plage par tuile, raccords par paire de niveaux ; avec et sans occlusion | banc annoncé (code du moteur) |
| `prep-terrain-matiere` | indices 8 et 16 bits, chemin direct contre texture virtuelle, 4, 16, 64 couches de masques en comparaison ; ms par pixel, mémoire, scintillement | banc annoncé |
| `prep-terrain-deltas` | 1 000 cratères et une traînée de roues ; ms de rastérisation, `physics.heightfield.set` | banc annoncé |
| `prep-herbe-seuil` (B-herbe-3) | seuil Philox contre bruit bleu progressif contre Halton emboîté ; stabilité, motif, coût de Philox par candidat | banc annoncé |
| `prep-vegetation-estampe` | estampe contre instances de 100 m à 2 km | banc annoncé |
| `prep-arbre-lointain` | imposteur ré-éclairable contre simplification ; voxels après le conseil ; à erreur d'écran égale | banc annoncé |
| `prep-vent-arret` | distance d'arrêt selon la force du vent ; erreur en pixels | banc annoncé |
| `B-terrain-horizon` | coût par pixel de l'horizon, écart à des rayons | banc annoncé |
| `prep-terrain-deplacement` | relief fin (§3.25 bis) : erreur en pixels contre une référence subdivisée à 0,25 px, écart de l'ombre contre des rayons sur le processeur, ms par niveau négatif ; fixe `terrain.displacement.error_px` et `max_sub_levels` | banc annoncé |
| `B-herbe-4`, `B-herbe-8` | élargissement sous le pixel sous l'agrandisseur ; petits triangles sur carte à tuiles (1, 2, 4 px) et tramage logiciel 64 bits | banc annoncé |
| `prep-monde-cook` (existant) | 100 km² : cuisson entière et incrémentale, octets, facteur de compression des lignes prédites | banc annoncé |

Chaque banc suit la fiche `docs/regles/gabarits/banc.md` : machine, commande, commit, réglages effectifs ; un seul banc à la
fois ; jamais pendant que l'app de référence tourne (DEC-068).

### 12.3 Exemple

`examples/p6-terrain-monde-ouvert` : un terrain de 16 km² (relief importé en EXR), une forêt par règles, une prairie de trois
espèces, une route par spline, un véhicule qui traverse, un cratère par commande, le vent qui se lève par `weather.*` ; tout
par commandes, lançable sans fenêtre (capture). Il sert aux bancs `bench/terrain`, `bench/vegetation` et `bench/herbe`.

### 12.3 bis Les mires

| Mire | Contenu | Bancs qui la lisent |
|---|---|---|
| `herbe` | prairie à graine fixée, trois espèces, nombre de brins connu ; zones proche, moyenne, lointaine ; champ de contre-jour ; zone à pousseur ; vent réglable | `bench/herbe`, B-herbe-1 à B-herbe-10 |
| `foret` | forêt à graine fixée, une espèce par bande de hauteur connue, nombre d'arbres connu, zones proche, moyenne, lointaine ; champ de vent réglable ; personnage d'essai | `bench/vegetation`, B-arbres-1 à B-arbres-13 |
| `terrain-edition` | terrain de 4 km², traits enregistrés (commandes rejouées : PIL-8) de 10 et 50 m, érosion | `bench/terrain-edition` |
| `terrain-ombre-aretes` | arêtes vives sous un soleil rasant (leçon D-13 de Trillion3D) | essai d'image : aucune dent d'ombre |
| `vallee` | colline qui cache une vallée pleine d'arbres et d'herbe | `bench/terrain`, part écartée par l'occlusion |
| `traversee` | terrain de 100 km², route par spline, véhicule à 30, 55 et 278 m/s | `bench/terrain-streaming`, `bench/cmp-traversee` |

Chaque mire est une scène du projet d'essai, créée par commandes (un fichier de commandes datées, T-JEU-25) : elle se refait
à l'identique sur toute machine.

### 12.3 ter Couverture des exigences par les essais

| Exigences | Essais ou bancs |
|---|---|
| EX-1, EX-21 | `refine_waits_resident_tile`, `bench/terrain-streaming` |
| EX-2 | `seams_bit_exact_all_level_pairs`, `no_crack_pixel`, `shared_edge_decodes_identically`, `displaced_seams_bit_exact` |
| EX-3, EX-39 | `still_terrain_submits_nothing`, `still_forest_submits_nothing`, `still_grass_submits_nothing` |
| EX-4, EX-29 | `draw_count_does_not_grow_with_instances` |
| EX-5, EX-42 | essais d'allocation ; `grass_cap_is_counted` |
| EX-6, EX-7, EX-46, EX-59 | `edit_recooks_only_touched_tiles`, `undo_restores_bit_exact`, `bench/terrain-edition` |
| EX-8, EX-36 | `step_follows_tile_range`, `decoded_height_is_exact_f32` |
| EX-9 | `palette_size_changes_no_recipe` |
| EX-10, EX-65 | `ground_query_says_level_and_loaded` |
| EX-11, EX-25 | `crater_is_solid_next_step`, `raised_ground_lifts_resting_body` |
| EX-12, EX-63 | `hole_is_one_bit_everywhere`, `hole_lets_wheel_through`, `grass_never_in_hole` |
| EX-13, EX-17 | `instance_record_is_16_bytes`, `trunk_and_crown_switch_together` |
| EX-14, EX-37 | essai « herbe et arbre lisent le même vent » ; B-arbres-7 |
| EX-15, EX-33 | B-herbe-5, B-arbres-7, `wind_stops_below_error` |
| EX-16 | `far_forest_never_empty`, `prep-arbre-lointain` |
| EX-18, EX-19 | `placement_same_bits_x86_arm`, `neighbor_rebuild_moves_nothing`, `placement_has_no_period` |
| EX-20, EX-27, EX-64 | `same_place_same_blade`, `species_change_moves_no_other_blade` |
| EX-26 | `module_off_costs_nothing`, `module_off_during_load_leaves_nothing` |
| EX-28, EX-30 | B-herbe-1, B-herbe-3, B-herbe-4, `thinning_is_nested` |
| EX-32 | B-herbe-6 |
| EX-34 | `contact_relax_is_framerate_free`, `contact_bends_along_motion` |
| EX-57, EX-58, EX-61 | `blade_height_matches_law`, `blade_height_independent_of_distance_and_level` |
| EX-43, EX-51 | `regulator_never_changes_height` |
| EX-23 | parité des commandes et des réglages (C-8, C-9) |

### 12.4 Modules au choix

`module_off_costs_nothing` (chaque module : 0 passe, 0 octet de carte, 0 système) ; `module_off_during_load_leaves_nothing`
(leçon D-17) ; mesure de `bench/build-application` : taille du jeu livré avec et sans `terrain_render`, `vegetation_render`,
`grass` ; un serveur dédié sans aucune crate `*_render` ni `t3dd_grass` (essai de graphe des crates).

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts

| Écart | Coût | Ce qui le lève |
|---|---|---|
| `T-RND-8` (texture virtuelle du sol, SHOULD) : chemin écrit, actif seulement quand `031` (P10) existe | douze lectures par pixel de sol au lieu de deux à trois | design de `031` |
| `T-EDI-23` (pinceaux sur la carte) : adapté, pinceaux sur le processeur, érosion sur la carte | aucun ; collision au même trait | — |
| herbe : Philox au lieu de PCG conseillé par l'étude (EX-27) | coût par candidat à mesurer | `prep-herbe-seuil` ; DEC-351 : Philox seul, densité de candidats baissée s'il coûte trop |
| profils de l'étude remplacés par les niveaux de rendu | aucun | DEC-348 |
| `R-TV-1` et `R-TV-2` portent sur un design validé (`014`) | le code du sol, des plantes et de l'herbe attend la précision du texte de `014` | le lot `terrain-precision-014` l'écrit au texte de `014` (DEC-351), relu par la conformité ; il est **inscrit dans `A-FAIRE` avant** `terrain-rendu`, `terrain-vegetation-rendu` et `terrain-herbe-semis`, qui en dépendent |
| ce qui touche les cellules du monde (service de cellules, lot `Cell`, écarts sauvegardés et leur migration paresseuse à la première lecture, demande D-7 de la spec `029` du code de jeu au module `world`) attend la spec neuve « monde ouvert » (P6, inscrite dans `A-FAIRE` par DEC-360) | `project_terrain_cell`, `project_vegetation_cell`, la collision des troncs par cellule et la sauvegarde des opérations n'ont pas de service qui les appelle | **repli d'ici là** : un terrain se charge en entier par la scène (lot de service, comme toute scène de P1) ; les opérations et les retraits vivent sur l'entité du terrain dans la scène, sauvés par `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` ; la collision des troncs est une forme composée par terrain ; les fonctions pures sont écrites et essayées sans service ; quand la spec « monde ouvert » est validée, le service les appelle et l'écart de cellule (avec sa migration paresseuse de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) remplace la sauvegarde de scène, sans changer leurs formats |
| `024` (vent, ombres, horizon), `015` (classe), `017`, `018`, `027` sont des brouillons | ce design est écrit contre leurs textes du 2026-12-18 | leurs validations ; §13.5 |

### 13.2 Brevets (DEC-332)

« Actif » ou « expiré » vient des pages publiques : une supposition, pas un avis. Aucune technique brevetée n'est employée ;
toutes les lignes vont au conseil avant la sortie commerciale.

| Brevet | Ce qu'il couvre (revendication lue par l'étude `019` §2) | Notre voie, dite |
|---|---|---|
| US 12,263,404 B2 (Take-Two) | lumière rebondie du sol par une carte vue du dessus | aucune carte du sol qui garde de la lumière ; lumière indirecte à `022` (§3.25) |
| US 11,534,688 B2 (Take-Two) | marques hors de la vue enregistrées puis rejouées ; shader choisi par type de sol | opérations = état appliqué au pas ; un seul chemin, paramètres seulement (§3.32, §3.34) |
| US 7,436,405 B2 (Microsoft, clipmaps) | grilles emboîtées et zone de transition | quadtree et fondu vers la grille parente ; clipmaps au banc seulement |
| US 12,589,303 B2 (Activision) | nuage de points autour du paysage → maillage → substituts | aucun nuage de points ; la pyramide est le lointain (§3.15) ; imposteurs tramés depuis le maillage (§3.41) |
| US 8,115,765 B2, US 8,368,686 B2 (Sony Online) | règles de terrain procédurales en couches | le graphe ne produit ni relief ni matière (§3.39) ; durée de vie à vérifier par le conseil |
| US 2013/0278608 A1 (demande, Ragozin) | interaction de plantes par le modèle de Featherstone ; niveaux par blocs | aucun Featherstone ; champ de contact ; seuil par brin (§3.47, §3.53) |
| LERC (Esri) | compression de hauteurs | non employé ; lignes prédites et zstd (§3.18) |
| US 2023/0149812 A1 (demande, Activision, biomes à couches) | non lue | à lire par le conseil avant le lot `terrain-vegetation-placement` |
| brevets de l'éditeur de l'app de référence sur les voxels de feuillage et les assemblages | non cherchés | voxels et assemblages hors de la première version (§3.41) |
| US 12,260,486, US 12,249,022 (NVIDIA, micro-maillages déplacés) | format de micro-maillages déplacés pour rayons et tramage | aucun format de micro-maillage ; déplacement lu dans la carte de hauteur de la matière, niveaux CDLOD sous le niveau 0 (§3.25 bis) |
| alpha haché (demande NVIDIA) | test d'alpha stable dans le temps | aucun alpha haché (§3.41, §3.48) |
| élagage stochastique (Pixar 2007) | statut non cherché | non employé ; option après le conseil |

### 13.3 Risques

| Risque | Moyen de le lever |
|---|---|
| la règle des bords coûte trop de précision sur des bords à fort relief | `prep-monde-terrain` mesure l'écart maximal ; si besoin, une tuile peut porter un pas plus fin que ses voisines au prix d'un arrondi plus grossier des seuls bords |
| la condition de grain de CDLOD relève `R_0` sur des reliefs très accidentés | portée relevée et dite ; `bench/terrain` « montagne » |
| petits triangles de l'herbe sur carte à tuiles (Apple) | B-herbe-8 ; chemin `reduced` aux niveaux `minimal` et `bas` ; tramage logiciel 64 bits en option |
| coût de Philox par candidat | `prep-herbe-seuil` ; s'il dépasse le budget : densité de candidats baissée (DEC-351), jamais un second générateur |
| la phase 2 seule pour l'herbe : faux rejets en caméra très rapide | marge au bord ; régime « très vite » de B-herbe-1 |
| les brouillons voisins changent (`024`, `015`, `017`, `027`) | §13.5 : ce qui changerait |
| imposteur : saut visible à la bascule | erreur cuite, bascule sous le pixel ; `prep-arbre-lointain` |
| cuisson de l'horizon longue | tâches par tuile ; `B-terrain-horizon` ; niveau de départ réglable |

### 13.3 bis Demandes ouvertes, écrites ici

| Demande | Design | Ce qui est demandé | Pourquoi |
|---|---|---|---|
| `R-TV-19` | `024` (brouillon) | définir **dès P3** l'accumulation de neige au sol dans sa météo, avec le sol mouillé : épaisseur par tuile météo, montée par le taux de neige, fonte, persistance dans la scène ; une requête processeur et une fonction Slang `snow_at(position)` lisibles à la résolution du terrain ; sa ligne `010` §3.4 « L'accumulation de neige, les traces dans la neige : P6 (terrain) » devient « accumulation : ce design ; traces : P6 (terrain) » | DEC-351 ; ce design ne garde que les traces du champ de contact (§3.34) |
| `R-TV-20` | « monde ouvert » (P6, DEC-360 ; ni spec ni design écrits au 2026-12-19) | **renvoi suivi** : la spec « monde ouvert » dit comment son service de cellules fait naître les objets posés par nos règles (`ObjectPlacement`, §3.39) : entité de scène si `interactive`, sinon instance de `014` sans entité ; sauvegarde dans l'écart de cellule. **Servie** par la spec 372 `monde-ouvert` (§3.9, §3.10 ; validée le 2026-12-19) ; repli tant que son lot n'est pas fusionné : §3.39 (pose par l'éditeur, rien en jeu) | EX-19 ; un seul graphe pour les plantes et les objets |
| `R-TV-21` | `022` (P10) | prendre les triangles du sol déplacé (§3.25 bis) jusqu'à `terrain.displacement.rt_sub_levels` niveaux dans les structures de rayons | ombre par rayons sur le relief dessiné ; d'ici là, écart borné par l'amplitude et dit |
| `R-TV-10` | socle (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) et `026` | **tranché par DEC-360** : le miroir Slang de `t3dd_math::draw` (Philox 4 × 32-10) est porté par **un lot neuf du socle**, inscrit dans `A-FAIRE` avant les lots qui l'emploient (`024`, `026` et ce design) ; il porte aussi les fonctions transcendantes déterministes ; `026` ne le met pas dans sa crate ; l'essai `gpu_draw_matches_cpu_draw` vit avec lui. Ici, les lots qui tirent Philox **sur la carte** en dépendent : `terrain-matieres` (teinte lente), `terrain-vegetation-rendu` (seuil d'éclaircissement) et `terrain-herbe-semis` (semis) ; les lots qui tirent sur le processeur lisent `t3dd_math::draw` directement ; aucun de nos lots n'écrit le miroir | un seul générateur (T-MON-7, DEC-351, DEC-360) |

### 13.4 Réponses du mainteneur (DEC-351)

Les six questions de ce design ont reçu leur réponse ; ce design les applique à la lettre.

| Question | Réponse (DEC-351) | Où ce design l'applique |
|---|---|---|
| image des surfaces | sol, arbres et herbe écrivent dans le tampon de visibilité de `014` par des sources de paquets ; précision au texte de `014` portée par un lot nommé ; aucun G-buffer à part | décision 1 de la tête ; lot `terrain-precision-014` (§14) |
| cratères en jeu | autorité prédite et rejouée ; commandes datées ; collision au pas suivant | §3.32, §3.33 |
| générateur de l'herbe | Philox du socle seulement ; s'il coûte trop, baisser la densité de candidats | §3.47 ; `R-TV-10` |
| profils de qualité | les cinq niveaux de rendu (DEC-348) ; aucun profil propre à la végétation | §3.54, partie 028 |
| outils de sculpture | module au choix du jeu (DEC-101), absent par défaut du jeu livré | §3.5 (`terrain_edit`) |
| neige au sol | dans la météo de `024`, avec le sol mouillé ; le terrain la lit à sa résolution | §3.34 ; `R-TV-19` |

Aucune question ne reste ouverte pour le mainteneur à la date de ce texte.

### 13.4 bis Ce qui n'a pas pu être vérifié

| Point | Pourquoi | Ce qui le lève |
|---|---|---|
| tous les chiffres de coût de ce design | aucune mesure de notre moteur ; les chiffres publiés ne sont pas comparables (étude `018` §5) | les bancs du §12.2 |
| l'ordre de la série de Fourier de l'horizon (HPG 2025) | seuls le résumé et les diapositives ont été lus (étude `017` §2.4) | `B-terrain-horizon` |
| le statut des brevets de Sony Online (2004) et la demande Activision de 2023 | durée de vie non vérifiée ; demande non lue | le conseil |
| un brevet de l'éditeur de l'app de référence sur les voxels de feuillage | non cherché | le conseil, avant tout banc de voxels |
| la licence de Tallo pour la table d'espèces | CC BY 4.0 selon l'étude `005` ; texte de licence à relire avant import | relecture avant le lot `terrain-vegetation-registre` |
| le gain des lignes prédites avant zstd | aucun chiffre publié sur des hauteurs | `prep-monde-cook` |
| le coût de Philox par candidat sur une carte intégrée | aucun chiffre publié | `prep-herbe-seuil` |
| la stabilité de l'élargissement sous le pixel sous l'agrandisseur | aucune publication d'herbe (étude `012`) | B-herbe-4 |
| le dessin de maillage direct sur Apple8 | aucun banc publié ; fils de forum défavorables (`014` §3.13) | B-herbe-2, `bench/rendu-chemins` |
| le cubique de Ghost of Tsushima | seul le mot « Bézier » est dans les diapositives (étude `019` §7) | non pris |
| la forme exacte de `wind_at` quant aux tourbillons | `024` est un brouillon ; sa §3.41 dit que P6 écrit l'effet des tourbillons sur la végétation | demande `R-TV-4` (1) |
| PlayStation : capacités de la couche graphique | kit non accessible | « non lu », bloqué et visible (DEC-142) |

### 13.5 Ce qui changerait si un brouillon voisin changeait

| Brouillon | S'il change | Ce qui change ici |
|---|---|---|
| `024` (`wind_at`, vues `Shadow`, tranche lointaine) | forme du vent ou des vues d'ombre | §3.43, §3.44, §3.52, §3.27 : lecture seulement |
| `015` (`ShadingClassDecl`, programmes) | interface d'un programme | §3.25, §3.41, §3.50 |
| `017` (`ResidencyClient`) | forme du client | §3.19, §3.39 |
| `018` (sortes de cuisson) | forme du contrat | §3.18 |
| `027` (`physics.heightfield.set`) | forme de la commande | §3.33 |

## 14. Découpage en lots

Chaque lot vit dans son arbre de travail, sur sa branche (DEC-062). Deux lots ne possèdent jamais le même fichier. `T/` abrège
`crates/t3dd_terrain/`, `TR/` `crates/t3dd_terrain_render/`, `V/` `crates/t3dd_vegetation/`, `VR/`
`crates/t3dd_vegetation_render/`, `G/` `crates/t3dd_grass/`, `E/` `crates/t3dd_editor/`.

**Les coutures** : un lot n'écrit dans les fichiers d'un autre que les lignes nommées ici.

| Couture | Fichier (possédé par) | Ce qu'un lot y ajoute |
|---|---|---|
| modules d'une crate | `T/src/lib.rs`, `TR/src/lib.rs`, `V/src/lib.rs`, `VR/src/lib.rs`, `G/src/lib.rs` (`terrain-L0-crates`) | la ligne `mod` de ses modules |
| réglages, commandes | `*/src/settings/mod.rs`, `*/src/commands/mod.rs` (`terrain-L0-crates`) | la ligne `mod` ; ses réglages et commandes dans **un fichier neuf par lot**, nommé à sa ligne (`commands/<sujet>.rs`) ; aucun lot ne possède un dossier `commands/**` entier |
| modules de cuisson | `T/src/cook/mod.rs` (`terrain-source-et-cuisson`) | la ligne `mod` et la ligne de pas de la sorte `terrain_tile` |
| recettes | `TR/shaders/manifest.toml`, `VR/shaders/manifest.toml`, `G/shaders/manifest.toml` (`terrain-L0-crates`) | ses entrées |
| sources de paquets | `crates/t3dd_renderer/src/view/sources.rs`, `crates/t3dd_renderer/shaders/sources.slang` (créés par `terrain-precision-014`) | une ligne par source |
| sections de vue | `crates/t3dd_renderer/src/view/sections.rs` (créé par le lot `rendu-L1` de `014`, `014-rendu-de-la-scene/011-decoupage-en-lots.md`) | une ligne par passe |
| panneaux de l'éditeur | `E/src/panels.rs`, `E/src/labels.rs`, `E/src/session.rs`, `E/src/theme.rs`, `E/src/sample_data.rs` (fichiers existants, possédés par le design de l'éditeur, `009-editeur/009-editeur-sommaire-et-validation.md`) | une ligne par panneau, ses libellés, son `PanelId` ; les renommages nommés à la ligne de `terrain-editeur-plantes` |
| table des crates | `tools/crates.tsv`, `docs/regles/16-decoupage-en-crates.md` | les lignes des cinq crates (`terrain-L0-crates` seulement) |
| manuel | `docs/help/en/world/terrain.md`, `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/026-vegetation-arbres-placement-et-lointain.md`, `grass.md` (`terrain-L0-crates`) | sa section, sous son titre |

| Lot | Contenu | Fichiers possédés | Lignes partagées (coutures) | Dépend de | Critère de fin |
|---|---|---|---|---|---|
| `terrain-L0-crates` | les cinq coquilles, blocs de modules, manifestes, `settings` et `commands` vides, pages du manuel | `T/Cargo.toml`, `TR/Cargo.toml`, `V/Cargo.toml`, `VR/Cargo.toml`, `G/Cargo.toml`, les `lib.rs`, `settings/mod.rs`, `commands/mod.rs`, `shaders/manifest.toml` de chacune, `docs/help/en/world/{terrain,vegetation,grass}.md` | `tools/crates.tsv`, `docs/regles/16-decoupage-en-crates.md`, membres du `Cargo.toml` racine | ce design validé | `dev.crate_graph.check` ; `tools/check.sh` |
| `terrain-precision-014` | **écrit au texte de `014`** les précisions `R-TV-1` (sources de paquets : `GeometrySourceDecl`, trois bits de source, points d'accroche `after_phase1_occluders` et `phase2_candidates`, lecture des tables de maillages, `lod_pick` en Slang) et `R-TV-2` (faits `terrain_version`, `vegetation_version`, `foliage_animated` ; boîtes dans `SceneChangeLog`) (DEC-351) ; puis le code de la déclaration dans `t3dd_renderer` | `crates/t3dd_renderer/src/view/sources.rs`, `crates/t3dd_renderer/shaders/sources.slang`, `crates/t3dd_renderer/shaders/lod_pick.slang`, `crates/t3dd_renderer/tests/sources.rs` (neufs) | au texte de `014` : `004-vues-et-niveaux-de-detail.md` §3.10 et §3.17, `007-api-publique.md` (une précision chacun) ; dans le code : la ligne `mod` de `crates/t3dd_renderer/src/view/mod.rs`, une ligne d'appel dans `sections.rs` et `surface.slang` (lots de `014`) | ce design validé ; `rendu-L2`, `rendu-occlusion` de `014` | conformité relit la précision ; `source_entries_decode_in_surface` ; essais de `014` inchangés |
| `terrain-tuiles` | format de la tuile cuite, quantification et règle des bords, décodage exact, pyramide, trous, indices, palette (données) | `T/src/tile/**`, `T/src/palette/**`, `T/shaders/terrain_tile.slang`, `T/tests/tile.rs` | `lib.rs` (mod) | `terrain-L0-crates` | essais du §3.20 (tuile, bords, exactitude, pyramide, trous) |
| `terrain-source-et-cuisson` | source `t3dd.terrain_source.v1`, sortes de cuisson `terrain_tile` et `terrain_palette`, lignes prédites, cuisson incrémentale, import et export, `terrain.create`, `get`, `list`, `destroy`, `import`, `export`, `cook.*` | `T/src/source/**`, `T/src/cook/mod.rs`, `T/src/cook/tile.rs`, `T/src/cook/palette.rs`, `T/src/cook/predict.rs`, `T/src/cook/incremental.rs`, `T/src/commands/terrain.rs`, `T/tests/cook.rs` | `lib.rs`, `commands/mod.rs` ; une ligne de la table des sortes de `018` | `terrain-tuiles` ; `018` validé | `cook_same_bytes_two_machines`, `edit_recooks_only_touched_tiles`, `unknown_tile_section_round_trips` |
| `terrain-residence` | `ResidencyClient` des tuiles, sorte d'exécution `terrain_tile`, atlas, passes `terrain_tile_upload` et `terrain_tile_normals`, bornes, `terrain.residency.list`, `terrain.status` | `TR/src/residency/**`, `TR/src/atlas/**`, `TR/src/commands/residency.rs`, `TR/shaders/tile_upload.slang`, `TR/shaders/tile_normals.slang`, `TR/tests/residency.rs` | `lib.rs`, `commands/mod.rs`, `settings/mod.rs`, manifeste | `terrain-tuiles` ; `017` validé | `refine_waits_resident_tile` ; `terrain_never_waits_a_read` |
| `terrain-rendu` | choix des nœuds, paquets de 8 × 8, deux phases, fondu, vitesse, source `terrain`, faits, `terrain.stats.read`, `terrain.lod.set`, `terrain.debug.view` | `TR/src/select/**`, `TR/src/source.rs`, `TR/shaders/terrain_select.slang`, `TR/shaders/terrain_source.slang`, `TR/src/debug/**`, `TR/src/commands/render.rs`, `TR/tests/render.rs` | sources de paquets, sections, faits ; `commands/mod.rs` | `terrain-residence`, `terrain-precision-014` | essais du §3.28 ; `still_terrain_submits_nothing` |
| `terrain-matieres` | programme `terrain_ground` (chemin direct), mélange par hauteur, trois plans, teinte lente ; place des étapes 5 (estampe, couvert) | `TR/src/material/**`, `TR/shaders/terrain_ground.slang`, `TR/tests/material.rs` | manifeste | `terrain-rendu` ; `015` (programmes) validé ; le lot du socle du miroir Slang de Philox (DEC-360) | `palette_size_changes_no_recipe` ; C-3 |
| `terrain-relief-fin` | niveaux sous le niveau 0, critère d'erreur d'écran, déplacement par la palette, bornes étendues, `terrain_drawn_height`, collision `coarse`, réglages `terrain.displacement.*`, mode `displacement` de `terrain.debug.view` (§3.25 bis) | `TR/src/displace/**`, `TR/shaders/terrain_displace.slang`, `TR/tests/displace.rs` | une ligne d'appel dans `TR/shaders/terrain_source.slang` et dans `TR/shaders/terrain_select.slang` ; `settings/mod.rs` ; manifeste | `terrain-rendu`, `terrain-matieres`, `terrain-sol-et-collision` | essais `displaced_*`, `displacement_*`, `flat_material_adds_no_sub_level`, `grass_sits_on_drawn_ground` ; `prep-terrain-deplacement` lancé |
| `terrain-sol-et-collision` | `GroundQuery`, copies processeur, `nav_geometry`, matière de maille, `terrain_feed_collision`, `terrain.ground.get` | `T/src/ground/**`, `T/src/collision/**`, `T/src/commands/ground.rs`, `T/tests/ground.rs` | `lib.rs`, `commands/mod.rs` | `terrain-tuiles` ; `027` validé | `drawn_equals_solid`, `ground_query_says_level_and_loaded` |
| `terrain-modif-en-jeu` | `TerrainOp`, rastérisation entière, couches d'écart (rendu et pyramide), pliage, retour en arrière, écart de cellule, `terrain.op.*` | `T/src/ops/**`, `T/src/commands/op.rs`, `T/shaders/terrain_op.slang`, `TR/src/delta/**`, `T/tests/ops.rs` | `lib.rs` (deux crates), `commands/mod.rs`, une ligne d'appel dans `TR/shaders/terrain_source.slang` | `terrain-sol-et-collision`, `terrain-rendu` ; la sauvegarde par écart de cellule attend la spec « monde ouvert » (repli : sauvegarde de scène, §13.1) | `ops_replay_same_heights`, `crater_is_solid_next_step`, `rollback_refolds_deltas`, `ops_round_trip_in_cell_delta` |
| `terrain-edition` | couches, pinceaux processeur, tuiles d'édition, annulation par blocs, érosion sur la carte, `terrain.layer.*`, `sculpt`, `paint`, `hole.set`, `region.set`, `sample.set` | `T/src/edit/**`, `T/src/commands/edit.rs`, `TR/shaders/erode.slang`, `T/tests/edit.rs` | `lib.rs`, `commands/mod.rs`, manifeste | `terrain-source-et-cuisson`, `terrain-rendu` | `edit_preview_has_no_crack`, `undo_restores_bit_exact`, `brush_scales_with_workers` |
| `terrain-splines` | splines en données, composition, `terrain.spline.*` | `T/src/spline/**`, `T/src/commands/spline.rs`, `T/tests/spline.rs` | `lib.rs`, `commands/mod.rs`, une ligne d'appel dans `T/src/edit/compose.rs` | `terrain-edition` | `spline_move_replaces_not_stacks` |
| `terrain-contact` | champ de contact, `ContactPusher`, `contact_gather`, `contact_stamp`, traces lues sur la neige de `024` (`R-TV-19`), `terrain.contact.*` | `T/src/commands/contact.rs`, `T/src/contact/**`, `TR/src/contact/**`, `TR/shaders/contact.slang`, `T/tests/contact.rs` | `lib.rs` (deux crates), `commands/mod.rs`, manifeste | `terrain-rendu` | `contact_relax_is_framerate_free`, `contact_bends_along_motion` |
| `terrain-horizon` | cuisson de l'horizon, `terrain_horizon_visibility` | `T/src/cook/horizon.rs`, `TR/shaders/horizon.slang`, `T/tests/horizon.rs` | `T/src/cook/mod.rs` (la ligne `mod` et la ligne de pas, couture « modules de cuisson ») ; manifeste | `terrain-source-et-cuisson` ; `R-TV-4` (4) | `horizon_same_bytes_two_machines`, `horizon_matches_ray_reference` |
| `terrain-vegetation-registre` | espèces, `PlantRecord`, cellules, sorte `vegetation_cell` (fiches posées), `vegetation.species.*`, `instance.*`, `paint`, `cell.*`, `size.check` | `V/src/species/**`, `V/src/record/**`, `V/src/cell/**`, `V/src/commands/registry.rs`, `V/shaders/plant_record.slang`, `V/tests/registry.rs` | `lib.rs`, `commands/mod.rs` | `terrain-L0-crates`, `terrain-sol-et-collision` | `instance_record_is_16_bytes`, `vegetation_instances_are_not_entities`, `size_guard_refuses_on_export` |
| `terrain-vegetation-placement` | graphe, exécuteur lourd et léger, priorités tirées, éclaircissement, sortie « ensemble d'objets » et `ObjectPlacement` (§3.39), `vegetation.rule.*` | `V/src/rule/**`, `V/src/commands/rule.rs`, `V/tests/rule.rs` | `lib.rs`, `commands/mod.rs` | `terrain-vegetation-registre` ; lecture par le conseil de US 2023/0149812 | `placement_same_bits_x86_arm`, `placement_has_no_period`, `neighbor_rebuild_moves_nothing`, `object_outputs_exclude_plants` |
| `terrain-vegetation-rendu` | client de résidence, registre de la carte, tri à trois étages, niveaux par `lod_pick`, deux phases, sources `plant` et `impostor`, classe `thin_foliage`, programme `impostor_surface`, hauteur du sol dessiné | `VR/src/residency/**`, `VR/src/registry/**`, `VR/src/cull/**`, `VR/src/source.rs`, `VR/src/class.rs`, `VR/src/facts.rs`, `VR/src/commands/render.rs`, `VR/shaders/cull_*.slang`, `VR/shaders/plant_source.slang`, `VR/shaders/impostor_surface.slang`, `VR/tests/render.rs` | sources de paquets, sections, faits ; `commands/mod.rs` ; manifeste | `terrain-vegetation-registre`, `terrain-rendu`, `terrain-precision-014` ; le lot du socle du miroir Slang de Philox (DEC-360) ; `R-TV-3` | `trunk_and_crown_switch_together`, `still_forest_submits_nothing`, `tree_follows_sculpted_ground` |
| `terrain-vegetation-imposteurs` | sorte `impostor`, tramage logiciel, erreur cuite, `vegetation.impostor.generate` | `V/src/impostor/**`, `V/src/commands/impostor.rs`, `V/tests/impostor.rs` | `lib.rs`, `commands/mod.rs` | `terrain-vegetation-registre` | `impostor_bake_same_bytes` ; `far_forest_never_empty` (avec le lot rendu) |
| `terrain-vegetation-vent` | pivots cuits, réponse au vent, distance d'arrêt, saisons, pose de repos, région figée d'ombre | `V/src/wind/**`, `VR/shaders/plant_wind.slang`, `VR/src/shadow/**`, `V/tests/wind.rs` | une ligne d'appel dans `VR/shaders/plant_source.slang` ; manifeste | `terrain-vegetation-rendu` ; `R-TV-4` (1), (3), (6) | `wind_stops_below_error` ; B-arbres-7 |
| `terrain-vegetation-collision` | forme composée par cellule, abattage, sol creusé (`follow`, `stay`), `vegetation_ground_check` | `V/src/authority/**`, `V/tests/authority.rs` | `lib.rs` | `terrain-vegetation-registre`, `terrain-modif-en-jeu` ; `R-TV-7` ; le lot `Cell` attend la spec « monde ouvert » (repli : forme composée par terrain, §13.1) | `fell_creates_one_body`, `dug_tree_falls_beyond_threshold`, `dug_tree_stays_when_stay` |
| `terrain-vegetation-estampe` | carte d'estampe à la cuisson et à l'arrivée, lecture par `terrain_ground` | `V/src/stamp/**`, `TR/shaders/stamp.slang`, `V/tests/stamp.rs` | une ligne d'appel dans `TR/shaders/terrain_ground.slang` ; `T/src/cook/mod.rs` (couture « modules de cuisson ») | `terrain-matieres`, `terrain-vegetation-placement` | `prep-vegetation-estampe` lancé une fois |
| `terrain-herbe-semis` | passes `grass_tiles` et `grass_blades`, lecture du miroir Slang de Philox de la bibliothèque du socle (seul propriétaire, `R-TV-10`), espèces, couches de densité et de hauteur (sorte `grass_layer`), paquets de brins, source `grass`, plafond, `grass.species.*`, `density.paint`, `height.paint`, `exclusion.*`, `histogram.read` | `G/src/seed/**`, `G/src/species/**`, `G/src/layer/**`, `G/src/commands/species.rs`, `G/src/commands/layer.rs`, `G/shaders/grass_tiles.slang`, `G/shaders/grass_blades.slang`, `G/shaders/blade.slang`, `G/tests/seed.rs` | sources de paquets, sections ; `commands/mod.rs` | `terrain-residence`, `terrain-rendu`, `terrain-precision-014` ; le lot du socle du miroir Slang de Philox (DEC-360, `R-TV-10`), inscrit avant lui dans `A-FAIRE` | `species_change_moves_no_other_blade`, `same_place_same_blade`, `blade_height_independent_of_distance_and_level` |
| `terrain-herbe-lumiere` | programme `grass_blade`, classe `thin_foliage` côté herbe, teinte de couvert dans `terrain_ground` | `G/src/light/**`, `G/shaders/grass_blade.slang`, `TR/shaders/canopy.slang`, `G/tests/light.rs` | une ligne d'appel dans `TR/shaders/terrain_ground.slang` ; manifeste | `terrain-herbe-semis`, `terrain-matieres` ; `R-TV-3` | B-herbe-6 lancé une fois |
| `terrain-herbe-ombres` | brins dans les vues `Shadow`, pose de repos, ombre de couvert | `G/src/shadow/**`, `G/shaders/grass_shadow.slang`, `G/tests/shadow.rs` | une ligne d'appel dans `TR/shaders/canopy.slang` | `terrain-herbe-lumiere` ; `R-TV-4` (5) à (7) | B-herbe-5 lancé une fois |
| `terrain-herbe-regulateur` | valeurs par niveau, budget, régulateur, `grass.stats.read`, `grass.debug.view`, interaction et coupe | `G/src/budget/**`, `G/src/interact/**`, `G/src/commands/budget.rs`, `G/tests/budget.rs` | `commands/mod.rs`, `settings/mod.rs` | `terrain-herbe-semis`, `terrain-contact` | `regulator_never_changes_height`, `grass_cap_is_counted`, `still_grass_submits_nothing` |
| `terrain-editeur-sol` | panneau « Sol », outils de vue (sculpture, peinture, splines, trous), import et export, diagnostics, mesure | `E/src/terrain_panel/**`, `E/tests/terrain_panel.rs` | `E/src/panels.rs`, `E/src/labels.rs`, `E/src/session.rs` : une ligne chacun | `terrain-edition`, `terrain-splines` ; `R-TV-16` | chaque action est une commande (`editor_buttons_are_commands`) |
| `terrain-editeur-plantes` | panneau « Plantes », pinceau, règles, contrôle de taille, mosaïque, diagnostics, flèches du vent ; **renommage** des libellés et de la teinte que l'éditeur tient du mot « Foliage » (venu de l'app de référence par Trillion3D, `015` §8.2) : `Label::ModuleFoliage`, `Label::QualityFoliage`, `Label::QualityFoliageHelp`, `Label::KindFoliageType`, `Label::NewFoliageTypeTitle`, `Label::GroupFoliage` (`E/src/labels.rs`), la variante `Foliage` et `tint_foliage` (`E/src/theme.rs`, ligne 500 au 2026-12-18), leur usage dans `E/src/sample_data.rs` → noms tirés du module `vegetation` (`ModuleVegetation`, `QualityVegetation`, `Plants`, `tint_plants`) ; le texte affiché suit la charte de Trillion3D (T3D-6) et est montré à la porte | `E/src/plants_panel/**`, `E/tests/plants_panel.rs` | mêmes coutures ; dans `labels.rs`, `theme.rs`, `sample_data.rs` : les seules lignes de ces identifiants | `terrain-vegetation-placement`, `terrain-vegetation-rendu` | idem |
| `terrain-editeur-herbe` | panneau « Herbe », lois de taille, histogramme, pinceaux, pousseur d'essai, section « Sol et plantes » du panneau « Qualité » | `E/src/grass_panel/**`, `E/tests/grass_panel.rs` | mêmes coutures ; une ligne de `QUALITY_SECTIONS` | `terrain-herbe-regulateur` | idem |
| `terrain-exemple` | `examples/p6-terrain-monde-ouvert` | `examples/p6-terrain-monde-ouvert/**` | membre du `Cargo.toml` racine | `terrain-herbe-regulateur`, `terrain-vegetation-vent`, `terrain-modif-en-jeu` | l'exemple se pilote par commandes et se capture sans fenêtre |
| `terrain-bancs` | `bench/terrain`, `bench/terrain-streaming`, `bench/terrain-edition`, `bench/vegetation`, `bench/herbe` et leurs fiches ; mires `herbe`, `foret`, `terrain-edition`, `terrain-ombre-aretes` | `bench/terrain/**`, `bench/terrain-streaming/**`, `bench/terrain-edition/**`, `bench/vegetation/**`, `bench/herbe/**` | — | `terrain-exemple` | chaque banc lancé une fois, résultat versé (agent de mesures) |

**La disjonction, vérifiée.** Chaque lot possède des fichiers nommés ou des dossiers qu'aucun autre ne touche ; les fichiers
communs (`lib.rs`, `commands/mod.rs`, `settings/mod.rs`, `cook/mod.rs`, manifestes) ne reçoivent que les lignes des coutures.
Chaque lot a son propre fichier de commandes (`commands/<sujet>.rs`) : aucun dossier `commands/**` n'est possédé en entier.

**L'ordre des premiers lots** : `terrain-L0-crates` → `terrain-tuiles` → (`terrain-source-et-cuisson` ‖ `terrain-residence` ‖
`terrain-sol-et-collision`) → `terrain-rendu` → le reste en parallèle selon la colonne « Dépend de ». Aucun lot ne pose de
point d'accroche vide : sans `terrain-modif-en-jeu`, la tuile n'a pas de couche d'écart ; sans `terrain-matieres`, le sol prend
la matière neutre de `015` ; ce sont des formes justes, pas des manques.

### 14.1 Le chemin le plus court vers un premier sol visible

| Pas | Lot | Ce qu'on voit à la fin |
|---|---|---|
| 1 | `terrain-L0-crates` | rien ; les crates compilent |
| 2 | `terrain-tuiles` | rien ; les essais de quantification passent |
| 3 | `terrain-source-et-cuisson` | un relief importé, cuit en tuiles, relu à l'identique |
| 4 | `terrain-residence` | les tuiles arrivent dans l'atlas autour de la caméra |
| 5 | `terrain-rendu` | le sol se voit, en gris de la lumière simple de `014`, sans fissure, éteint à l'arrêt |
| 6 | `terrain-matieres` | le sol a ses matières |
| 7 | `terrain-sol-et-collision` | un corps se pose sur le sol |

Les plantes partent après le pas 5, l'herbe après le pas 6 ; l'éditeur après `terrain-edition`. Les lots de bancs partent dès
que l'exemple existe.

**L'inscription dans `A-FAIRE`.** L'agent qui conduit inscrit `terrain-precision-014` et le lot du socle du miroir Slang de
Philox (DEC-360) **avant** les lots de ce design qui en dépendent ; la spec « monde ouvert » (DEC-360) précède les parties
« cellules » de `terrain-modif-en-jeu` et `terrain-vegetation-collision`, qui partent d'abord avec leur repli.

**La porte du code.** Aucun lot ne commence avant que ce design porte `Statut : VALIDÉ`. Les lots qui lisent une précision
d'un autre design (colonne « Dépend de ») attendent cette précision.

## 15. Précisions après validation

Aucune. Une précision s'écrira dans le texte de la section concernée, à sa place (DEC-322) ; un changement de promesse repasse
par le mainteneur (DEC-264).
