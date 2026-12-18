# Éclairage et matières — Réglages et constantes ; 10. Stack ; frontières ; brevets et autres voies ; 12. Tests et mesures
Index : [Sommaire et validation](016-eclairage-et-matieres-sommaire-et-validation.md)

## Réglages (§9)

Règle : `docs/regles/10-tout-reglable.md`. Chaque réglage est déclaré par le lot qui l'emploie (§14).
« À mesurer » : la valeur écrite est le point de départ ; le banc nommé la fixe. « Table » : la valeur
`auto` lit la table de politique mesurée de l'appareil (`lighting.policy`), sur le modèle de
`MeasuredPolicy` de `012`. Les valeurs par niveau de rendu sont proposées ici ; `niveaux-de-rendu.md`
les arrête (paliers 0 à 4 de T-RND-40 ; les noms des niveaux sont les siens).

### Matières (module `material`)

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `material.table.block_records` | entier | 1 024 ; à mesurer (`bench/matieres-commandes` : envois et croissance) | 64 à 65 536 | enregistrements | moteur | point de service | — |
| `material.globals.capacity` | entier | 64 ; règle : de quoi tenir météo, heure, teintes d'ambiance d'un niveau ; grandit au point de service | 16 à 4 096 | vecteurs de 4 flottants | projet | point de service | — |
| `material.roughness_floor` | flottant | 0,02 ; à mesurer (mire `fine-detail-flicker` : scintillement des reflets nets) | 0 à 0,2 | rugosité perçue | projet | immédiat | — |
| `material.view_cosine_floor` | flottant | 10⁻⁴ ; règle : sous ce cosinus, la forme exacte de Smith sort de la précision du `f32` | 10⁻⁶ à 10⁻² | — | moteur | recompilation en fond | — |
| `material.white_furnace_tolerance` | flottant | 0,01 ; à resserrer après B4 | 10⁻⁴ à 0,1 | fraction d'énergie | moteur (essais, banc) | immédiat | — |
| `material.half_precision` | choix (`auto`, `on`, `off`) | `auto` : la table ; sans mesure, `off` | — | — | appareil | recompilation en fond | — |
| `material.half_precision_error` | flottant | 0,005 ; règle : sous le seuil de visibilité FLIP de B4, à mesurer | 0 à 0,05 | fraction d'énergie | moteur | immédiat (pour la mesure suivante) | — |
| `material.texture.anisotropy` | entier | 8 ; à mesurer (B4 : netteté au sol rasant contre temps) | 1 à 16 | échantillons | plateforme, utilisateur | rechargement (échantillonneurs refaits au point de service) | 2, 4, 8, 16, 16 |
| `material.surface.path` | choix (`auto`, `fused`, `split`, `tile_split`) | `auto` : la table par clé ; **sans mesure, `split`** (question 3 du §13.4) | — | — | appareil, clé | recompilation en fond | — |
| `material.surface.extra_tiles_permille` | entier | 250 ; à mesurer (part des tuiles de classe étendue sur les scènes `cmp-*`) | 0 à 1 000 | ‰ des tuiles de la vue | vue | point de service | — |
| `material.pixel_order` | choix (`auto`, `tile`, `material_sorted`) | `auto` : la table ; sans mesure, `tile` (B-cmd) | — | — | appareil | recompilation en fond | — |
| `material.dispatch_encoding` | choix (`auto`, `level1`, `gpu_encoded`) | `auto` : la table ; sans mesure, `level1` (B-cmd) | — | — | appareil | recompilation en fond | — |
| `material.storm_budget_us` | entier | 200 ; à mesurer (essai `material_storm_keeps_frame_time`) | 10 à 10 000 | µs | moteur (essai) | immédiat | — |
| `material.program.fallback_said` | booléen | vrai ; un repli de programme se dit toujours en développement ; dans un jeu livré, compté sans événement | — | — | projet | immédiat | — |

### Lumières, grille, éclairage (module `lighting`)

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `lighting.tile_px` | choix (8, 16, 32, 64) | 32 ; source : taille des tuiles de classement et des grappes d'id Software et de DFTS (étude `013`) ; à mesurer (B-tuiles) | — | pixels | appareil | recompilation en fond (forme de la vue) | — |
| `lighting.decals.grid.slices` | entier | 32 ; à mesurer (B-lum-3 : lumières par case contre mémoire) | 8 à 128 | tranches | appareil | recompilation en fond | 16, 24, 32, 32, 48 |
| `lighting.decals.grid.near_m` | flottant facultatif | aucun : le plan proche de la vue | 10⁻³ à 100 | m | vue | immédiat | — |
| `lighting.decals.grid.far_m` | flottant | 10 000 ; règle : au-delà, l'éclairement d'une lumière locale est sous le seuil de coupure | 10 à 10⁶ | m | projet | immédiat | — |
| `lighting.decals.grid.mean_entries` | entier | 16 ; à mesurer (B-lum-3 : débordements sur les scènes du banc) | 1 à 1 024 | entrées par case | appareil | point de service | — |
| `lighting.decals.grid.pool_entries` | entier ou `auto` | `auto` : cases × `mean_entries`, grandit au point de service | 2¹⁰ à 2³⁰ | entrées | vue | point de service | — |
| `lighting.decals.grid.build` | choix (`auto`, `light_centric`, `cell_centric`) | `auto` : la table ; sans mesure, `light_centric` | — | — | appareil | recompilation en fond | — |
| `lighting.decals.grid.two_level` | booléen | faux ; à mesurer (B-lum-3) ; lumières seulement, jamais les décalcomanies | — | — | appareil | recompilation en fond | — |
| `lighting.light.cutoff_lux` | flottant | 0,01 ; à mesurer (captures, énergie perdue de B4) | 10⁻⁵ à 10 | lux | projet | immédiat (portées recalculées au point de service) | 0,05, 0,02, 0,01, 0,005, 0,001 |
| `lighting.light.max_range_m` | flottant | 10 000 ; même raison que `grid.far_m` | 1 à 10⁶ | m | projet | immédiat | — |
| `lighting.light.window_exponent` | entier | 8 ; à mesurer (B4 : énergie perdue contre la loi en 1/d²) | 2 à 32 | — | projet | recompilation en fond | — |
| `lighting.sun.capacity` | entier | 4 ; règle : un soleil, une lune, deux de plus pour un monde étranger | 1 à 16 | soleils | projet | point de service | — |
| `lighting.lights.exact_max_per_cell` | entier | 64 ; à mesurer (B-lum-2 : temps de la boucle exacte par nombre de lumières) | 1 à 65 535 | lumières par case | appareil | immédiat | 16, 32, 64, 128, 256 |
| `lighting.subtile.enabled` | booléen | **faux** jusqu'à l'avis du conseil sur US 12,299,801 et au banc (question 4 du §13.4) | — | — | projet | recompilation en fond | — |
| `lighting.subtile.max_factor` | choix (2, 4, 8, 16) | 16 ; source : accélération presque linéaire jusqu'à 16 environ (DFTS, étude `013` §2.1) | — | pixels par sous-tuile | appareil | immédiat | 4, 8, 16, 16, 16 |
| `lighting.subtile.depth_sigma` | flottant | 0,02 ; à mesurer (B-lum-2 : FLIP contre le mode de référence) | 10⁻⁴ à 1 | profondeur relative | projet | immédiat | — |
| `lighting.subtile.normal_power` | flottant | 32 ; à mesurer (B-lum-2) | 1 à 256 | — | projet | immédiat | — |
| `lighting.tree.min_per_cell` | entier | 512 ; à mesurer (B-lum-2 : croisement boucle exacte, sous-tuiles, arbre) | 2 à 65 535 | lumières par case | appareil | immédiat | désactivé, désactivé, 1 024, 512, 256 |
| `lighting.tree.min_threshold` | entier | 64 ; règle : sous ce seuil, la boucle exacte coûte moins que l'arbre (à mesurer) | 2 à 65 535 | lumières par case | appareil | immédiat | — |
| `lighting.tree.samples_per_pixel` | entier | 1 ; à mesurer (B-lum-2) | 1 à 8 | lumières tirées | appareil | recompilation en fond | 1, 1, 1, 2, 4 |
| `lighting.tree.hysteresis` | flottant | 0,2 ; à mesurer (va-et-vient du seuil sous budget) | 0 à 1 | fraction du budget | projet | immédiat | — |
| `lighting.budget_ms` | flottant | règle : la part « éclairage direct » de l'enveloppe de l'étude `007` §3.3 (1,2 ms à 120 images par seconde au palier haut, une cible de design à valider, DEC-162) ; à mesurer | 0,1 à 100 | ms de carte | appareil | immédiat | 0,8, 1,0, 1,2, 2,0, 4,0 |
| `lighting.ltc.max_error` | flottant | 0,02 ; règle : erreur d'ajustement de la table sous l'écart de quadrature de l'essai | 10⁻³ à 0,1 | fraction | moteur (essai) | immédiat | — |
| `lighting.wave_uniform` | choix (`auto`, `on`, `off`) | `auto` : la capacité `subgroup`, puis la table | — | — | appareil | recompilation en fond | — |
| `lighting.shading_rate.enabled` | booléen | **faux** jusqu'au banc B-VRCS et à la lecture des brevets du taux d'ombrage en calcul | — | — | projet, utilisateur | recompilation en fond | faux, faux, faux, faux, faux (à revoir) |
| `lighting.shading_rate.threshold` | flottant | 0,04 ; à mesurer (B-VRCS : FLIP contre le plein taux) | 0 à 1 | écart de luminance relatif | projet | immédiat | — |
| `lighting.shading_rate.depth_ratio` | flottant | 0,02 ; à mesurer (B-VRCS : bords d'objets) | 0 à 1 | écart de profondeur relatif | projet | immédiat | — |
| `lighting.decals.sort_shared_max` | entier | 64 ; règle : une liste de case tient dans la mémoire partagée d'un groupe de 64 fils | 8 à 1 024 | entrées | appareil | recompilation en fond | — |
| `lighting.profiles.resolution` | choix (128 × 32, 256 × 64, 512 × 128) | 256 × 64 ; à mesurer (B4 sur la galerie de profils) | — | texels | projet | rechargement | — |
| `lighting.profiles.capacity` | entier | 64 ; grandit au point de service | 1 à 2 048 | profils | projet | point de service | — |
| `lighting.patterns.tile_px` | entier | 128 ; à mesurer (netteté des motifs contre mémoire) | 32 à 1 024 | pixels | projet | rechargement | 64, 128, 128, 256, 256 |
| `lighting.patterns.capacity` | entier | 64 ; grandit au point de service | 1 à 4 096 | cases | projet | point de service | — |
| `lighting.patterns.max_rate_hz` | flottant | 30 ; règle : une fonction animée plus vite ne se distingue pas sur un éclairage | 1 à 480 | Hz | projet | immédiat | 15, 30, 30, 60, 60 |
| `lighting.debug.light_count_scale` (`lighting_diag`) | entier | 64 ; lisibilité de la vue | 1 à 65 535 | lumières | utilisateur | immédiat | — |

### Constantes gardées en dur, et pourquoi

| Constante | Valeur | Raison |
|-----------|--------|--------|
| taille de `MaterialRecord` | 128 octets | format de la carte, généré d'une source (§3.16) |
| taille de `LightRecord`, `LightShapeRecord`, `ViewLight` | 64, 32, 32 octets | idem (§3.23, §3.24) |
| taille de `DecalRecord`, `TileRecord` | 96, 16 octets | idem (§3.30, §3.8) |
| image intermédiaire, extension | 16 + 16 octets par pixel | contrat unique (§3.11, EX-11) |
| champ de classe, champ de traits | 8 bits, 32 bits | invariants de structure (§3.8) |
| seuil de l'empaquetage des index | 65 535 lumières gardées par vue | un index de 16 bits (§3.24) |
| matière 0 | la matière neutre | invariant de la table |
| facteurs des sous-tuiles | 2, 4, 8, 16 ; formes 2 × 1, 2 × 2, 4 × 2, 4 × 4 | invariants du brouillage réversible (§3.27) |
| tailles des tables LTC et d'énergie | 64 × 64, 32 × 32 | format des tables versionnées ; les changer est refaire les tables (`material.tables.rebuild`) |
| angle de bord du F82-tint | μ̄ = 1/7 | constante du modèle publié (OpenPBR 1.1.2) |
| formules des lobes | EON, GGX à Smith corrélé, F82-tint, compensation de Turquin | EX-15 : un seul jeu, non réglable par projet ; le choix se fait au banc B4, pour tout le moteur |
| plage des températures de couleur | 1 000 à 40 000 K | table versionnée (§3.22) |

### Les réglages qui commandent un axe de shader

`013` §3.6 : un réglage déclare les valeurs d'axes qu'il commande ; la préparation en fait le produit,
borné par le budget. Ici :

| Réglage | Recette | Axe | Sorte | Valeurs atteignables |
|---------|---------|-----|-------|----------------------|
| (classe d'une tuile, donnée) | `shade_*`, `surface_write`, `light_apply` | classe | `constant` | les classes déclarées (5 de base) plus la mixte |
| (mode de lumière, donnée) | `shade_*`, `light_apply` | mode | `constant` | exact, sous-tuiles (si `lighting.subtile.enabled`), arbre (si `lighting_tree`) |
| (décalcomanies dans la tuile, donnée) | `shade_*`, `surface_write` | décalcomanies | `constant` | 0, 1 (1 seulement si `lighting_decals`) |
| `material.surface.path` | `shade_fused`, `shade_split`, `tile_split` | recette choisie | — | les trois recettes demandées au chargement ; la table choisit |
| `material.half_precision` | toutes nos recettes de lobes | précision | `constant` | 16, 32 bits (16 seulement si la capacité `float16` est lue) |
| `lighting.light.window_exponent` | `lighting_loop` | — | `branch` (une constante poussée) | aucune variante |
| `lighting.wave_uniform` | `lighting_loop` | lecture uniforme | `constant` | oui, non |
| `lighting.shading_rate.enabled` | `shade_*` | taux | `constant` | plein, mixte (si allumé) |
| `lighting_diag` pris | `lighting_debug` | mode | `branch` | aucune variante de plus |

Compte au pire avec les cinq classes de base, la mixte, trois modes, deux bits de décalcomanies, deux
précisions, deux lectures et deux taux : 6 × 3 × 2 × 2 × 2 × 2 = 288 variantes pour une recette, sous le
budget de `013` à fixer par la mesure ; en pratique, les capacités lues et les modules pris en retirent
la moitié au moins. `shader_build.variants.list` les dit à chaque préparation.

## 10. Stack et dépendances

**Aucune dépendance nouvelle** dans les crates du moteur. `t3dd_material` dépend de `t3dd_renderer`
(sections, ressources de vue), `t3dd_shader`, `t3dd_render_graph`, `t3dd_gpu`, `t3dd_gpu_kernels`,
`t3dd_frame`, `t3dd_ecs`, `t3dd_reflect`, `t3dd_settings`, `t3dd_command`, `t3dd_math`, `t3dd_base`, et de
`bytemuck` (déjà dans l'espace de travail). `t3dd_lighting` dépend des mêmes et de `t3dd_material`.
Aucun cycle : `t3dd_renderer` ne dépend d'aucune des deux (il les appelle par ses crochets de section,
des traits objets).

| Besoin du moteur (et le chantier où il arrive) | Écrit par nous | Bibliothèque tierce | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|----------------|---------------------|-----------------------------------------------|
| ajustement des tables LTC (P3) | oui, `examples/fit_tables.rs` | code de référence de Heitz et al. (licence de type BSD), étalon seulement | — |
| tables d'énergie, four blanc (P3) | oui, quadrature en Rust | — | — |
| arbre de lumières à importance gaussienne (P3, sous-module) | oui | `VSGL` (MIT), étalon seulement | — |
| lecture IES LM-63 et EULUMDAT (P4) | à P4 (`018`) | — | — |
| FLIP (B4) | `mires` (P2, en Rust) | outil de NVIDIA (BSD-3) en contrôle (DEC-162) | — |

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `bytemuck` | celle de l'espace de travail (1.24.0 exigée, 1.25.2 résolue, lue par `014` le 2026-12-11) | celles de l'espace de travail | Zlib OR Apache-2.0 OR MIT | déjà contrôlées par `014` | admise (déjà) |

### Frontières non Rust

Aucune crate-frontière demandée. Les commandes de calcul encodées par la carte (§3.9) passent par la
crate-frontière de Metal existante (`t3dd_metal_bridge`) et, sous Vulkan, par celle de Vulkan : ce sont
des **demandes à `gpu.md`** (§13.6, G-E1), pas un `unsafe` de ce design. Les bibliothèques tierces lues
comme étalons (code LTC de Heitz et al., `VSGL`) ne sont liées à aucune crate.

### Brevets et autres voies (DEC-332)

Le mainteneur : « on doit jamais utiliser le code breveté mais on peut se baser dessus pour faire mieux,
il y a toujours une solution » (DEC-332). Lectures publiques, pas un avis juridique. Chaque ligne dit ce
que le brevet couvre (revendication de tête lue, sauf mention), l'autre voie prise ici, et si le conseil
doit lire avant le code.

| Brevet | Titulaire, état | Ce qu'il couvre | Notre autre voie | Conseil avant le code ? |
|--------|-----------------|-----------------|------------------|:---:|
| US 11,948,246 (et la famille de DEC-149) | NVIDIA, actif | garder le choix d'une lumière d'une image à l'autre | aucun historique de choix ; aucune liste de lumières visibles reprojetée | non (la voie l'évite) |
| US 12,361,633 B2 | NVIDIA (déduit), accordé 2025-07-15 | un sous-ensemble de lumières dont les données tiennent dans le cache prévu | listes exactes en mémoire globale, aucune capacité fixée par une mémoire (§3.24) | oui, sur la grille (question 2) |
| US 11,663,773 B2 | NVIDIA, accordé 2023-05-30 | sous-ensemble tiré par deux facteurs aléatoires, tenant dans un cache | aucun tirage de sous-ensemble | non |
| US 12,299,801 B2 | NVIDIA, accordé 2025-05-13 | par subdivision, un premier ensemble tiré selon la contribution, puis un second dedans | étage 1 : **toutes** les lumières de la case ; étage 2 : répartition fixe entre pixels, sans tirage (§3.27) | **oui** : sous-tuiles éteintes jusqu'à l'avis (question 4) |
| US 12,039,633 B2 | NVIDIA, accordé 2024-07-16 | rééchantillonnage de lumières par similarité de surface | rien de tel | non |
| US 10,803,655 B2 | AMD, actif, échéance 2036-01-11 (Google Patents, lu le 2026-12-18) | culling par tuile d'une liste d'index de lumières, puis ombrage des matières (pipeline « forward ») ; dépendantes : masque de profondeur de tuile | grappes en profondeur sans masque, ombrage différé en calcul ; l'arbre de lumières, sans liste par tuile, écrit comme voie complète (§3.28) | **oui** (question 2) |
| US 12,136,165 B2 | AMD, accordé 2024-11-05 | masque de profondeur de tuile et masque de lumière, liste par tuile, dans un pipeline « forward » | aucun masque de profondeur | oui, avec le précédent |
| US 12,064,688 B2 et US 2024/0408486 A1 | Activision | décalques par niveaux de plus en plus fins, chaque niveau ne testant que ceux du niveau grossier (jeu multijoueur sur serveur) | un seul niveau ; aucune liste fine dérivée d'une grossière (§3.30) | non (DEC-199 suivi) |
| US 2024/0412442 A1 | AMD (déduit), demande | ombrage des attributs dans le fragment, en contexte de tuiles matérielles | notre ombrage est en calcul ; le chemin `tile_split` (fragment en mémoire de tuile) s'en approche | **oui pour `tile_split`** : écrit, mesuré, gardé éteint hors banc jusqu'à l'avis |
| US 12,154,208 B2 | non lu | ombrage découplé en espace objet, mis en cache | aucun cache d'ombrage | non |
| US 12,802,279, US 12,810,486, US 12,777,173 ; demandes d'Arm | NVIDIA, AMD, Arm | compression et transcodage neuronaux de textures | aucune compression neuronale (DEC-334) | non |
| LTC, sheen LTC | aucun brevet trouvé (deux recherches, 2026-11-18 et 2026-12-18) | — | tables refaites par nous | liste du conseil, sans bloquer (non tranché) |
| taux d'ombrage en calcul | non cherché (étude `015` §5) | — | éteint par défaut (§3.12) | oui, avant de l'allumer |

## 12. Plan de tests et de mesures

### 12.1 Critères

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-2 zéro allocation | allocateur qui compte, 10³ lumières qui bougent, 10⁴ paramètres changés par image | `lighting_allocates_nothing_once_warm`, `material_change_allocates_nothing` | 0 |
| C-3 zéro compilation après le chargement | compteur de `gpu.md`, cause `on_demand` | `lighting_creates_no_pipeline_after_load` | 0 |
| C-5 scène immobile | passes soumises et octets envoyés, 300 images | `still_view_submits_none_of_its_passes` (avec les deux modules), `lights_still_send_nothing` | 0 passe, 0 octet |
| C-6 régularité | temps d'image sur `cmp-eclairage` | `bench/cmp-eclairage` | écart-type < 0,5 ms |
| C-7 latence | marqueurs du moteur | `bench/latence` avec 10³ lumières | celui de P2 |
| C-8, C-9 | parité des surfaces, couverture des réglages | essais de P1 | 100 % |
| C-10 face à Unreal | temps de l'éclairage direct et images par seconde, scène par scène, Unreal à son meilleur réglage raisonnable (son mode stochastique ne tourne pas sur la machine de mesure : mode par défaut, puis « groupé par grille » s'il gagne) | `bench/cmp-eclairage` | plancher : plus rapide ; **cible : la moitié de son temps d'éclairage direct** |
| C-11 | captures côte à côte en P3 ; FLIP contre la référence quand l'image complète existe (DEC-074) | `bench/cmp-eclairage`, B4 | écart plus faible que celui d'Unreal |
| four blanc | quadrature `f64` contre le shader | `white_furnace_holds_for_every_lobe` | écart ≤ `material.white_furnace_tolerance` |
| tables LTC | intégrales sur polygones tirés au hasard | `ltc_table_reproduces_brdf_integrals` | ≤ `lighting.ltc.max_error` |
| aucune lumière perdue | réserve forcée petite | `grid_overflow_loses_no_light` | image identique au bit près à celle d'une grande réserve |

### 12.2 Essais par lot

| Lot | Essais |
|-----|--------|
| L1 table des matières | `material_record_bytes_are_upload_ready`, `stale_material_id_is_refused`, `material_change_allocates_nothing`, `material_storm_keeps_frame_time`, `openpbr_defaults_give_our_defaults`, `openpbr_round_trip_keeps_every_supported_field`, `unsupported_openpbr_layers_are_said`, `material_off_costs_nothing`, `shared_structs_match_their_slang_source` |
| L2 classes et commandes | `material_ids_match_the_reference_decode` (identifiant d'un pixel égal à celui du décodage processeur, mille poses), `tile_class_covers_its_pixels`, `mixed_tile_takes_the_branching_variant`, `dispatch_count_does_not_grow_with_lights_or_materials`, `program_not_ready_falls_back_and_is_said`, `masks_follow_the_material_table` |
| L3 lumières et grille | `light_units_round_trip`, `lights_still_send_nothing`, `light_far_from_origin_lights_the_same`, `moving_light_is_seen_at_each_view_instant`, `grid_overflow_loses_no_light`, `grid_overflow_is_said_each_service_point`, `grid_matches_brute_force` (chaque case égale au test exhaustif), `rect_light_touches_only_its_cells`, `grid_reads_tile_depths`, `two_suns_light_everything` |
| L4 éclairage direct | `ggx_has_no_rings_at_the_floor_roughness`, `white_furnace_holds_for_every_lobe`, `ltc_table_reproduces_brdf_integrals`, `no_light_no_light`, `exposure_jump_keeps_lighting_finite`, `surface_contract_is_one`, `extension_layout_is_declared_once`, `split_matches_reference_shading` (image du chemin `split` contre un ombrage de référence sur le processeur, cent pixels), `failed_lighting_section_falls_back_to_plain_light`, `lighting_off_costs_nothing` |
| L5 fusion | `fused_equals_split` (au bit près sur la même clé), `fused_with_surface_writes_the_same_surface`, `extra_reserve_overflow_takes_the_fused_path`, `tile_split_equals_split` (Metal) |
| L6 décalcomanies | `decal_count_draws_nothing`, `decals_compose_in_order`, `fine_decal_list_never_reads_a_coarse_one`, `decal_gradients_are_exact` |
| L7 profils et motifs | `profile_shapes_the_light`, `light_pattern_redraws_only_on_change`, `animated_pattern_follows_its_rate`, `full_atlas_keeps_the_last_image` |
| L8 sous-tuiles | `every_light_mode_matches_the_exact_loop_in_the_limit` (sous-tuiles accumulées sur 256 images égales à la boucle exacte sous une erreur bornée), `subtile_keeps_no_choice_across_images` (essai de structure : aucune ressource lue d'une image à l'autre par le mode) |
| L9 arbre | `tree_refit_keeps_bounds`, `tree_sampling_is_unbiased` (moyenne de 4 096 tirages égale à la boucle exacte), `budget_lowers_the_threshold_and_says_it` |
| L10 taux d'ombrage | `shading_rate_keeps_texture_detail`, `shading_rate_off_costs_nothing` |
| L11 coûts et diagnostic | `cost_counters_never_stall_the_image`, `every_debug_view_is_captured`, `off_diag_module_declares_no_pass_and_no_setting` |
| tous | `frame_order_is_the_same_for_every_option`, `grid_is_kept_when_only_a_material_changes`, `animated_material_keeps_the_view_on`, `lighting_image_never_waits_on_the_gpu`, `lighting_passes_declare_every_access` |

### 12.3 Bancs

Un banc à la fois, au calme, sur la machine de mesure du moment ; chaque chiffre avec machine, commande
et commit (`docs/regles/05`). Les chemins absents de la machine sont « conçus sans être mesurés ».

| Banc | Question | Mesure | Décide |
|------|----------|--------|--------|
| `bench/eclairage-lumieres` (B-lum-2) | boucle exacte, sous-tuiles (F = 2 à 16), arbre ; 100 à 100 000 lumières ; ponctuelles et à surface | ms de carte par mode, FLIP contre le mode de référence de `014`, stabilité (part qui scintille sur vue fixe), mémoire | `exact_max_per_cell`, `tree.min_per_cell`, poids de reconstruction, coût par forme |
| `bench/eclairage-grille` (B-lum-3) | construction centrée sur les lumières ou sur les cases ; un ou deux niveaux ; taille de tuile et tranches | ms de construction, entrées par case, débordements, mémoire | `grid.build`, `two_level`, `slices`, `mean_entries` |
| `bench/matieres-commandes` (B-cmd, B-tuiles) | 10, 100, 1 000 matières ; 1 et 10 programmes ; tuiles de 8 à 64 ; ordre des pixels ; encodage par la carte | ms de processeur et de carte, occupation, lancements vides | `tile_px`, `pixel_order`, `dispatch_encoding` |
| `bench/matieres-fusion` (B-fusion, B2) | `fused`, `split`, `tile_split` par clé | ms, octets par pixel, registres relevés par l'outil de la plateforme | `surface.path` par clé |
| `bench/matieres-calibration` (B4) | sphères par famille, galerie d'OpenPBR, profils ; diffus Lambert, Chan, EON ; multi-diffusion ; fenêtre de portée | FLIP HDR contre notre intégrateur de référence, énergie perdue, stabilité | les formules (une fois pour le moteur), `window_exponent`, `half_precision` |
| `bench/decalcomanies` (B9) | 10, 100, 1 000 décalcomanies | ms, cases au maximum | — (preuve de l'absence de coût processeur) |
| `bench/taux-d-ombrage` (B-VRCS) | plein taux contre taux en calcul | ms, FLIP, scintillement | `shading_rate.*` |
| `bench/cmp-eclairage` | rue de nuit (1 000 lumières ponctuelles et à surface), intérieur (50 lumières à surface), scènes `cmp-*` ; mêmes fonctions des deux côtés (`docs/regles/05`) ; Unreal lancé par le mainteneur | images par seconde (moyenne, 1 % le plus lent), ms de l'éclairage direct, mémoire, captures | C-10, C-11 (captures en P3) |
| `bench/scene-immobile-gpu` (de `014`) | relancé avec les deux modules | passes, octets, énergie | C-5 |

**Exemple exécutable** : `examples/p3-eclairage` (lot L4, enrichi par L6 et L7) : une rue de nuit, des
réverbères à profils, des enseignes rectangulaires, des décalcomanies de flaques et d'affiches, une
voiture qui passe avec ses phares ; tout par commandes, lançable sans fenêtre (capture).

**Modules au choix.** `material_off_costs_nothing`, `lighting_off_costs_nothing`,
`off_diag_module_declares_no_pass_and_no_setting` ; la taille du binaire avec et sans chaque module est
publiée au rapport de chaque lot.

### 12.4 Les fiches des bancs, en bref

Chaque fiche complète suit `docs/regles/gabarits/banc.md` ; elle est écrite par le lot qui possède le
banc. Ce qui suit fixe ce qu'elle doit contenir.

**`bench/eclairage-lumieres` (B-lum-2).**
- Scènes : une rue (lumières ponctuelles en rangées), une salle (rectangles au plafond), une foule de
  petites lumières d'effets ; de 100 à 100 000 lumières, par décades ; portées tirées à graine fixe.
- Variantes : boucle exacte ; sous-tuiles F = 2, 4, 8, 16 ; arbre à 1, 2, 4 tirages par pixel.
- Vérité : le mode de référence de `014` (§3.19), à 256 échantillons, boucle exacte.
- Relevés : ms de carte de chaque passe, FLIP HDR contre la vérité, part de pixels qui scintillent sur
  vue fixe (règle des mires), mémoire.
- Sortie : les seuils `exact_max_per_cell` et `tree.min_per_cell` par appareil, le coût par forme de
  lumière (pour `lighting.cost.read`).

**`bench/eclairage-grille` (B-lum-3).**
- Mêmes scènes ; tuiles de 16, 32, 64 ; 16, 24, 32, 48 tranches ; construction centrée sur les lumières
  ou sur les cases ; un ou deux niveaux.
- Relevés : ms de construction, entrées moyenne et maximale par case, cases pleines, mémoire.
- Sortie : `grid.build`, `two_level`, `slices`, `mean_entries`.

**`bench/matieres-commandes` (B-cmd, B-tuiles).**
- Scène : 10⁴ instances de 100 maillages ; 10, 100, 1 000 matières ; 0, 1, 10 programmes de graphe.
- Variantes : tuiles de 8 à 64 ; ordre des pixels ; niveau 1 contre encodage par la carte.
- Relevés : ms de processeur de l'image, ms de carte par passe, lancements vides, occupation relevée par
  l'outil de la plateforme.
- Seuil : le temps processeur ne croît pas de 10 à 1 000 matières au-delà du bruit (EX-7).

**`bench/matieres-fusion` (B-fusion, B2).**
- Scènes `cmp-*` et la rue ; chaque clé isolée par une scène où une seule classe est visible.
- Variantes : `fused`, `split`, `tile_split` (sur la machine de mesure ; ailleurs conçu sans être
  mesuré).
- Relevés : ms par clé, octets par pixel, registres et occupation.
- Sortie : la ligne `surface_path` par clé et par appareil.

**`bench/matieres-calibration` (B4).**
- Sphères : une par famille (diélectrique, métal, vernis, mouillé, anisotrope), rugosités de 0 à 1 par
  dixièmes ; galerie d'OpenPBR ; galerie de profils.
- Référence : notre intégrateur sur le processeur (quadrature `f64` des mêmes lobes sous une carte
  d'environnement et des lumières à surface), et, quand il existera, le rendu de référence du moteur
  (T-RND-18).
- Variantes : diffus Lambert, Chan, EON ; avec et sans compensation ; fenêtres de portée ; 16 et 32 bits.
- Relevés : FLIP HDR, énergie perdue, stabilité.
- Règle : la qualité d'abord (étude `008` §5), puis le temps à qualité égale.

**`bench/decalcomanies` (B9).** 10, 100, 1 000 décalcomanies sur la rue, recouvrements de 1 à 16 ;
relevés : ms de carte, cases au maximum, temps processeur (attendu constant).

**`bench/taux-d-ombrage` (B-VRCS).** Scènes `cmp-*` en mouvement de caméra lent et rapide ; relevés :
ms, FLIP contre le plein taux, scintillement ; sortie : `shading_rate.threshold`, `depth_ratio`.

**`bench/cmp-eclairage`.** La rue de nuit et l'intérieur, reproduits à l'identique dans Unreal 5.8 ;
mêmes fonctions des deux côtés (en P3 : sans ombres, ciel ni post-traitement, `docs/regles/05`) ;
même définition de sortie ; agrandisseur : aucun, ou le même réglage des deux côtés ; Unreal à son
meilleur réglage raisonnable, écrit dans la fiche, jamais bridé ; relevés : images par seconde (moyenne,
1 % le plus lent), ms de l'éclairage direct de chaque côté (sa console de statistiques, notre
`lighting.cost.read`), mémoire, captures côte à côte. Le côté d'Unreal est lancé par le mainteneur.

### 12.5 Ce qu'un rapport de lot publie

- Les essais du lot, verts, sur le backend de référence et sur Metal.
- Les bancs du lot, au calme, avec machine, commande et commit.
- La taille du binaire avec et sans le module ou le sous-module.
- Les pipelines ajoutés à l'inventaire (`shader_build.variants.list`).
- La mémoire de carte par vue sur l'exemple `p3-eclairage`.
- Pour chaque chemin bloqué sur la machine de mesure : « conçu sans être mesuré », avec la capacité qui
  manque.

### 12.6 Les mires qui jugent ce design

Les mires sont à `mires` (P2) et à `014` ; ce design en emploie et en demande une.

| Mire | Ce qu'elle juge ici | D'où elle vient |
|------|---------------------|-----------------|
| `fine-detail-flicker` | rugosité plancher, reflets nets qui scintillent, taux d'ombrage | `014` (`mires-rendu-scintillement`) |
| `motion-reprojection` | lumières et décalcomanies qui bougent, vues à deux cadences | `014` (`mires-rendu-mouvement`) |
| `scale-render` (partie « loin de l'origine ») | lumières à 10⁷ m de l'origine | `014` (`mires-rendu-echelle`) |
| `ghost-resolve` | masques de réactivité et d'animation des matières | `032` |
| `lighting-calibration` (**demandée**) | sphères du four blanc, rectangles texturés, profils, mouillé, une lumière par forme ; captures comparées à notre intégrateur de référence | à écrire par le lot L4, dans les fichiers de `mires` nommés par son découpage |

Une mire verte est une condition de fin du lot qui la nomme ; une mire rouge bloque la fusion.
