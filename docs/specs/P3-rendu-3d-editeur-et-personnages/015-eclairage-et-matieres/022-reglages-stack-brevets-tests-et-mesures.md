# Éclairage et matières — Réglages et constantes ; 10. Stack ; frontières ; brevets et autres voies ; 12. Tests et mesures
Index : [Sommaire et validation](016-eclairage-et-matieres-sommaire-et-validation.md)

## Réglages (§9)

Règle : `docs/regles/10-tout-reglable.md`. Chaque réglage est déclaré par le lot qui l'emploie (§14).
« À mesurer » : la valeur écrite est le point de départ ; le banc nommé la fixe. « Table » : la valeur
`auto` lit la table de politique mesurée de l'appareil (`lighting.policy`), sur le modèle de
`MeasuredPolicy` de `012`. Les valeurs par niveau de rendu sont proposées ici ; `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md`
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
| `material.surface.path` | choix (`auto`, `fused`, `split`, `tile_split`) | `auto` : la table par clé ; **par défaut, `split`** (DEC-346, DEC-350) ; `fused` par clé quand B-fusion la montre plus rapide | — | — | appareil, clé | recompilation en fond | — |
| `material.surface.extra_tiles_permille` | entier | 250 ; à mesurer (part des tuiles de classe étendue sur les scènes `scene-*`) | 0 à 1 000 | ‰ des tuiles de la vue | vue | point de service | — |
| `material.pixel_order` | choix (`auto`, `tile`, `material_sorted`) | `auto` : la table ; sans mesure, `tile` (B-cmd) | — | — | appareil | recompilation en fond | — |
| `material.dispatch_encoding` | choix (`auto`, `level1`, `gpu_encoded`) | `auto` : la table ; sans mesure, `level1` (B-cmd) | — | — | appareil | recompilation en fond | — |
| `material.storm_budget_us` | entier | 200 ; à mesurer (essai `material_storm_keeps_frame_time`) | 10 à 10 000 | µs | moteur (essai) | immédiat | — |
| `material.program.fallback_said` | booléen | vrai ; un repli de programme se dit toujours en développement ; dans un jeu livré, compté sans événement | — | — | projet | immédiat | — |
| `material.subsurface.enabled` (`material_subsurface`) | booléen | **faux** jusqu'à l'avis du conseil sur la méthode (DEC-166, appliquée à toute matière, §3.20 bis) | — | — | projet, utilisateur | recompilation en fond | faux, faux, faux, faux, faux (à revoir après l'avis) |
| `material.subsurface.samples` (`material_subsurface`) | entier | 12 ; à mesurer (B-sss : FLIP contre la marche aléatoire après `032`, contre temps) | 1 à 64 | points par pixel | appareil | immédiat | 4, 8, 12, 16, 32 |
| `material.subsurface.max_radius_px` (`material_subsurface`) | entier | 96 ; à mesurer (B-sss : énergie perdue des grands rayons contre lectures dispersées) | 8 à 512 | pixels de rendu | appareil | immédiat | 32, 64, 96, 128, 256 |
| `material.subsurface.half_resolution` (`material_subsurface`) | booléen | faux ; à mesurer (B-sss) | — | — | appareil | recompilation en fond | vrai, vrai, faux, faux, faux |
| `material.thin_film.sensitivity` (`material_thin_film`) | choix (`gaussian`, `table`) | `gaussian` ; à mesurer (B4 : temps et FLIP contre la vérité spectrale du mode de référence) | — | — | appareil | recompilation en fond | — |

### Lumières, arbre, éclairage (module `lighting`)

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `lighting.tile_px` | choix (8, 16, 32, 64) | 32 ; une seule taille pour le classement et la grille ; à mesurer (B-tuiles) | — | pixels | appareil | recompilation en fond (forme de la vue) | — |
| `lighting.light.cutoff_lux` | flottant | 0,01 ; à mesurer (captures, énergie perdue de B4) | 10⁻⁵ à 10 | lux | projet | immédiat (portées recalculées au point de service) | 0,05, 0,02, 0,01, 0,005, 0,001 |
| `lighting.light.max_range_m` | flottant | 10 000 ; règle : au-delà, l'éclairement d'une lumière locale courante est sous le seuil de coupure | 1 à 10⁶ | m | projet | immédiat | — |
| `lighting.light.window_exponent` | entier | 8 ; à mesurer (B4 : énergie perdue contre la loi en 1/d²) | 2 à 32 | — | projet | recompilation en fond | — |
| `lighting.exact.max_lights` | entier | 16 ; à mesurer (B-lum-2 : croisement du mode exact et de l'arbre, en temps et en FLIP) | 0 à 1 024 | lumières locales de la table de la scène | appareil | immédiat | 4, 8, 16, 16, 32 |
| `lighting.exact.blend_images` | entier | 8 ; règle : un fondu plus court qu'un huitième de seconde à 60 images par seconde ne se voit pas comme un saut (à vérifier sur `motion-reprojection`) | 0 à 64 | images | projet | immédiat | — |
| `lighting.tree.samples_per_pixel` | entier | 2 ; à mesurer (B-lum-2 : temps contre FLIP après `light_resolve` et `032`) | 1 à 16 | descentes par pixel | appareil | recompilation en fond | 1, 1, 2, 4, 8 |
| `lighting.tree.shared_levels` | entier | 6 ; à mesurer (B-lum-2) | 0 à 12 | niveaux en mémoire de groupe | appareil | recompilation en fond | — |
| `lighting.tree.two_level` | booléen | faux ; à mesurer (B-lum-2 : construction contre erreur, Moreau et al. 2019) | — | — | appareil | point de service | — |
| `lighting.tree.hysteresis` | flottant | 0,2 ; à mesurer (va-et-vient du nombre de tirages sous budget) | 0 à 1 | fraction du budget | projet | immédiat | — |
| `lighting.resolve.filter` | choix (`auto`, `atrous`, `bilateral`) | `auto` : la table (clé `resolve_filter`) ; sans mesure, `atrous` (§3.27) ; B-lum-2 tranche | — | — | appareil | recompilation en fond | — |
| `lighting.resolve.passes` | entier | 4 ; à mesurer (B-lum-2 : FLIP et temps de 3 à 5 passes) | 1 à 6 | passes de l'ondelette | appareil | immédiat | 3, 3, 4, 4, 5 |
| `lighting.resolve.luma_sigma` | flottant | 4 ; à mesurer (B-lum-2) ; poids de luminance en écarts-types de la variance spatiale 3 × 3 | 0,5 à 64 | écarts-types | projet | immédiat | — |
| `lighting.resolve.radius_px` | entier | 2 ; à mesurer (B-lum-2 : FLIP contre le mode de référence de `014`) ; lu par le filtre `bilateral` | 0 à 8 | pixels | appareil | immédiat | 1, 2, 2, 2, 3 |
| `lighting.resolve.depth_sigma` | flottant | 0,02 ; à mesurer (B-lum-2) | 10⁻⁴ à 1 | profondeur relative | projet | immédiat | — |
| `lighting.resolve.normal_power` | flottant | 32 ; à mesurer (B-lum-2) | 1 à 256 | — | projet | immédiat | — |
| `lighting.budget_ms` | flottant | règle : la part « éclairage direct » de l'enveloppe d'image (1,2 ms à 120 images par seconde au palier haut, une cible de design à valider, DEC-162) ; à mesurer | 0,1 à 100 | ms de carte | appareil | immédiat | 0,8, 1,0, 1,2, 2,0, 4,0 |
| `lighting.ltc.max_error` | flottant | 0,02 ; règle : erreur d'ajustement de la table sous l'écart de quadrature de l'essai | 10⁻³ à 0,1 | fraction | moteur (essai) | immédiat | — |
| `lighting.shading_rate.enabled` | booléen | **faux** jusqu'au banc B-VRCS et à la lecture par le conseil de US 9,934,606 et US 10,235,799 (§3.12) | — | — | projet, utilisateur | recompilation en fond | faux, faux, faux, faux, faux (à revoir) |
| `lighting.shading_rate.normal_cos` | flottant | 0,99 ; à mesurer (B-VRCS : FLIP contre le plein taux) | 0 à 1 | cosinus entre normales du carré | projet | immédiat | — |
| `lighting.shading_rate.min_roughness` | flottant | 0,3 ; à mesurer (B-VRCS : reflets nets gardés à plein taux) | 0 à 1 | rugosité perçue | projet | immédiat | — |
| `lighting.shading_rate.depth_ratio` | flottant | 0,02 ; à mesurer (B-VRCS : bords d'objets) | 0 à 1 | écart de profondeur relatif | projet | immédiat | — |
| `lighting.decals.grid.slices` | entier | 32 ; à mesurer (B9 : décalcomanies par case contre mémoire) | 8 à 128 | tranches | appareil | recompilation en fond | 16, 24, 32, 32, 48 |
| `lighting.decals.grid.far_m` | flottant | 1 000 ; règle : au-delà, une décalcomanie courante couvre moins d'un pixel (à vérifier sur B9) | 10 à 10⁶ | m | projet | immédiat | — |
| `lighting.decals.grid.mean_entries` | entier | 4 ; à mesurer (B9 : débordements) | 1 à 1 024 | entrées par case | appareil | point de service | — |
| `lighting.decals.grid.pool_entries` | entier ou `auto` | `auto` : cases × `mean_entries`, grandit au point de service | 2¹⁰ à 2³⁰ | entrées | vue | point de service | — |
| `lighting.decals.sort_shared_max` | entier | 64 ; règle : une liste de case tient dans la mémoire partagée d'un groupe de 64 fils | 8 à 1 024 | entrées | appareil | recompilation en fond | — |
| `lighting.profiles.resolution` | choix (128 × 32, 256 × 64, 512 × 128) | 256 × 64 ; à mesurer (B4 sur la galerie de profils) | — | texels | projet | rechargement | — |
| `lighting.profiles.capacity` | entier | 64 ; grandit au point de service | 1 à 2 048 | profils | projet | point de service | — |
| `lighting.patterns.tile_px` | entier | 128 ; à mesurer (netteté des motifs contre mémoire) | 32 à 1 024 | pixels | projet | rechargement | 64, 128, 128, 256, 256 |
| `lighting.patterns.capacity` | entier | 64 ; grandit au point de service | 1 à 4 096 | cases | projet | point de service | — |
| `lighting.patterns.max_rate_hz` | flottant | 30 ; règle : un motif animé plus vite ne se distingue pas sur un éclairage | 1 à 480 | Hz | projet | immédiat | 15, 30, 30, 60, 60 |
| `lighting.debug.tree_depth_scale` (`lighting_diag`) | entier | 32 ; lisibilité de la vue | 1 à 1 024 | nœuds | utilisateur | immédiat | — |

### Constantes gardées en dur, et pourquoi

| Constante | Valeur | Raison |
|-----------|--------|--------|
| taille de `MaterialRecord` | 128 octets | format de la carte, généré d'une source (§3.16) |
| taille de `LightRecord`, `LightShapeRecord`, `LightTreeNode` | 64, 32, 32 octets | idem (§3.23, §3.28) |
| taille de `DecalRecord`, `TileRecord` | 96, 16 octets | idem (§3.30, §3.8) |
| image intermédiaire, extension | 16 + 16 octets par pixel | contrat unique (§3.11, EX-11) |
| champ de classe, champ de traits | 8 bits, 32 bits | invariants de structure (§3.8) |
| index des décalcomanies | 16 bits, deux par mot ; au-delà de 65 535 décalcomanies de vue, un par mot | taille de l'index (§3.30) |
| forme de l'arbre | binaire, parfait, codes de Morton de 30 bits | invariants de la construction (§3.28) |
| matière 0 | la matière neutre | invariant de la table |
| tailles des tables LTC et d'énergie | 64 × 64, 32 × 32 | format des tables versionnées ; les changer est refaire les tables (`material.tables.rebuild`) |
| taille de `subsurface_profiles` | 32 albédos × 8 anisotropies × (64 + 64) ; albédo inverse : 256 | format de la table versionnée (§3.20 bis) |
| taille de `thin_film_sensitivity` | 128 × 64 RVB | format de la table versionnée (§3.20 ter) |
| noyau de l'ondelette | B-spline 5 × 5 (1/16, 1/4, 3/8, 1/4, 1/16) | forme publiée du filtre (§3.27) |
| angle de bord du F82-tint | μ̄ = 1/7 | constante du modèle publié (OpenPBR 1.1.2) |
| formules des lobes | EON, GGX à Smith corrélé, F82-tint, compensation de Turquin | EX-15 : un seul jeu, non réglable par projet ; le choix se fait au banc B4, pour tout le moteur |
| plage des températures de couleur | 1 000 à 40 000 K | table versionnée (§3.22) |

### Les réglages qui commandent un axe de shader

`013` §3.6 : un réglage déclare les valeurs d'axes qu'il commande ; la préparation en fait le produit,
borné par le budget. Ici :

| Réglage | Recette | Axe | Sorte | Valeurs atteignables |
|---------|---------|-----|-------|----------------------|
| (classe d'une tuile, donnée) | `shade_*`, `surface_write`, `light_apply` | classe | `constant` | les classes déclarées (5 de base, plus `subsurface` et `thin_film` quand leurs sous-modules sont pris) plus la mixte |
| `lighting.resolve.filter` | `light_resolve` | filtre | `constant` | `atrous`, `bilateral` (les deux demandées au chargement ; la table choisit) |
| `material.thin_film.sensitivity` | lobes de la classe `thin_film` | sensibilité | `constant` | `gaussian`, `table` |
| (mode de lumière de la vue, donnée) | `shade_*`, `light_apply` | mode | `constant` | exact, arbre |
| (décalcomanies dans la tuile, donnée) | `shade_*`, `surface_write` | décalcomanies | `constant` | 0, 1 (1 seulement si `lighting_decals`) |
| `material.surface.path` | `shade_fused`, `shade_split`, `tile_split` | recette choisie | — | les trois recettes demandées au chargement ; la table choisit |
| `material.half_precision` | toutes nos recettes de lobes | précision | `constant` | 16, 32 bits (16 seulement si la capacité `float16` est lue) |
| `lighting.light.window_exponent` | `lighting_sample` | — | `branch` (une constante poussée) | aucune variante |
| `lighting.tree.shared_levels` | `lighting_sample` | niveaux en mémoire de groupe | `constant` | 0 ou la valeur réglée |
| `lighting.shading_rate.enabled` | `shade_*` | taux | `constant` | plein, mixte (si allumé) |
| `lighting_diag` pris | `lighting_debug` | mode | `branch` | aucune variante de plus |

Compte au pire avec les cinq classes de base, la mixte (les deux classes des sous-modules ajoutent
deux valeurs à l'axe de classe, soit 256 variantes au pire), deux modes, deux bits de décalcomanies, deux
précisions, deux formes de l'arbre et deux taux : 6 × 2 × 2 × 2 × 2 × 2 = 192 variantes pour une recette, sous le
budget de `013` à fixer par la mesure ; en pratique, les capacités lues et les modules pris en retirent
la moitié au moins. `shader_build.variants.list` les dit à chaque préparation.

## 10. Stack et dépendances

**Aucune dépendance nouvelle** dans les crates du moteur. `t3dd_material` dépend de `t3dd_renderer`
(sections, ressources de vue), `t3dd_shader`, `t3dd_render_graph`, `t3dd_gpu`, `t3dd_gpu_kernels`,
`t3dd_frame`, `t3dd_ecs`, `t3dd_reflect`, `t3dd_settings`, `t3dd_command`, `t3dd_math`, `t3dd_base`, et de
`bytemuck` (déjà dans l'espace de travail). `t3dd_lighting` dépend des mêmes, de `t3dd_material`, de `t3dd_shadows` (type `LightId`) et de
`t3dd_sky` (type `CelestialLight`), DEC-349.
Aucun cycle : ni `t3dd_shadows` ni `t3dd_sky` ne dépendent de `t3dd_lighting` ; `t3dd_renderer` ne dépend d'aucune des deux (il les appelle par ses crochets de section,
des traits objets).

| Besoin du moteur (et le chantier où il arrive) | Écrit par nous | Bibliothèque tierce | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|----------------|---------------------|-----------------------------------------------|
| ajustement des tables LTC (P3) | oui, `examples/fit_tables.rs` | code de référence de Heitz et al. (licence de type BSD), étalon seulement | — |
| tables d'énergie, four blanc (P3) | oui, quadrature en Rust | — | — |
| arbre de lumières, importance de Conty Estevez et Kulla (P3) | oui | — | — |
| tri par base sur la carte (P3) | `t3dd_gpu_kernels` (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.15) | — | — |
| lecture IES LM-63 et EULUMDAT (P4) | à P4 (`018`) | — | — |
| FLIP (B4) | `mires` (P2, en Rust) | outil de NVIDIA (BSD-3) en contrôle (DEC-162) | — |

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `bytemuck` | celle de l'espace de travail (1.24.0 exigée, 1.25.2 résolue, lue par `014` le 2026-12-11) | celles de l'espace de travail | Zlib OR Apache-2.0 OR MIT | déjà contrôlées par `014` | admise (déjà) |

### Frontières non Rust

Aucune crate-frontière demandée. Les commandes de calcul encodées par la carte (§3.9) passent par la
crate-frontière de Metal existante (`t3dd_metal_bridge`) et, sous Vulkan, par celle de Vulkan : ce sont
des **demandes à `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`** (§13.6, G-E1), pas un `unsafe` de ce design. Les bibliothèques tierces lues
comme étalons (code LTC de Heitz et al.) ne sont liées à aucune crate.

### Brevets et autres voies (DEC-332)

Le mainteneur : « on doit jamais utiliser le code breveté mais on peut se baser dessus pour faire mieux,
il y a toujours une solution » (DEC-332). Lectures publiques, pas un avis juridique. Chaque ligne dit ce
que le brevet couvre (revendication de tête lue, sauf mention), l'autre voie prise ici, et si le conseil
doit lire avant le code.

| Brevet | État | Ce qu'il couvre | Notre autre voie | Conseil avant le code ? |
|--------|-----------------|-----------------|------------------|:---:|
| US 10,803,655 B2 | actif, échéance 2036-01-11 (revendications lues en entier, Google Patents, 2026-12-18) | rev. 1, 18, 26 : culling **par tuile** d'une liste de lumières en indices qui recouvrent chaque pixel, puis ombrage des matières avec chaque indice, dans un « graphics rendering pipeline » (pas seulement « forward ») ; rev. 3, 20 : tronc de tuile coupé par les profondeurs min et max ; rev. 6 (sur 3) et 15 (sur 12) : profondeur du tronc coupée en cellules, indice de cellule par pixel ; rev. 7 à 9, 16, 23 : masques de profondeur ; **rev. 11 : sans tuile**, culling en une liste d'indices qui affectent un pixel | **aucune liste de lumières** : arbre et tirage par descente ; mode exact sur toute la table de la scène, sans tri ni culling ; rev. 6 et 15 (cellules de profondeur, indice de cellule par pixel) : aucune cellule ; analyse élément par élément au §3.24 ; aucune grille de lumières | relecture avant toute vente ; le code avance (DEC-350) |
| US 12,136,165 B2 | accordé 2024-11-05 | même famille : masque de profondeur de tuile, liste par tuile | aucune liste, aucun masque | avec le précédent |
| US 11,948,246 (et la famille de DEC-149) | actif | garder le choix d'une lumière d'une image à l'autre | aucun historique de choix ; nombres brouillés neufs à chaque image (§3.27) | non (la voie l'évite) |
| US 12,039,633 B2, US 12,646,247 B2 | — | rééchantillonnage, réservoirs, réutilisation entre pixels | rien de tel ; chaque pixel tire seul | non |
| US 12,361,633 B2 | accordé 2025-07-15 | sous-ensemble de lumières dont les données tiennent dans le cache prévu | aucun sous-ensemble ; l'arbre entier en mémoire globale, ses premiers niveaux en mémoire de groupe pour **tous** les tirages | non |
| US 11,663,773 B2 | accordé 2023-05-30 | sous-ensemble tiré par deux facteurs aléatoires, tenant dans un cache | aucun tirage de sous-ensemble | non |
| US 12,299,801 B2 | accordé 2025-05-13 (revendication 1 lue sur l'USPTO, 2026-12-18) | dans chaque subdivision de la scène, un premier ensemble tiré selon la contribution, gardé dans une cellule ; un second tiré dedans pour un pixel | aucune cellule, aucun ensemble gardé ; la descente part de la racine pour chaque tirage de chaque pixel | non |
| US 8,131,770 B2 | déposé 2009-01-30 | arbre sur un domaine partitionné, découpé selon l'entropie et le nombre attendu de pas de descente | arbre parfait par codes de Morton, sans critère d'entropie (§3.28) | non |
| Conty Estevez et Kulla, Lin et Yuksel, Moreau et al. | aucun brevet trouvé (Google Patents, USPTO par le web, 2026-12-18) | — | les méthodes publiées, écrites à nous | liste du conseil, sans bloquer |
| US 12,064,688 B2 et US 2024/0408486 A1 | — | décalques par niveaux de plus en plus fins, chaque niveau ne testant que ceux du niveau grossier (jeu multijoueur sur serveur) | un seul niveau ; aucune liste fine dérivée d'une grossière (§3.30) | non (DEC-199 suivi) |
| US 2024/0412442 A1 | demande | ombrage des attributs dans le fragment, en contexte de tuiles matérielles | notre ombrage est en calcul ; le chemin `tile_split` (fragment en mémoire de tuile) s'en approche | **oui pour `tile_split`** : écrit, mesuré, gardé éteint hors banc jusqu'à l'avis |
| US 10,388,063 B2 | actif jusqu'au 2037-08-23 (Google Patents, 2026-12-18) | taux d'ombrage tiré de l'analyse de l'image d'avant, reprojetée | aucun regard sur l'image d'avant (§3.12) | non |
| US 2023/0086288 A1 | demande | carte de fréquence tirée d'une analyse de couleur d'une image précédente | idem | non |
| US 10,930,022 B2, US 11,308,658 B2 | — | taux d'ombrage tiré du mouvement (amorti sur deux images, ou seuils de vitesse) | aucun mouvement lu | non |
| US 9,934,606 B2 | déposé 2014-09-16 | régularité lue dans le G-buffer : d'abord dans le pixel, puis par groupe de pixels ; ombrage du taux bas d'abord, réutilisé aux taux hauts | un seul niveau (2 × 2) ; aucune analyse dans le pixel ; aucune réutilisation hiérarchique | **oui**, avant d'allumer le taux |
| US 10,235,799 B2 | actif jusqu'au 2037-06-30 (revendications lues, 2026-12-18) | primitives ombrées à taux variable ; par tuile, un tampon de coordonnées des échantillons ombrés et un tampon de contrôle d'exécution ; passes différées sur ce sous-ensemble | aucun ombrage de primitive à taux variable ; aucun tampon de coordonnées ni de contrôle ; copie dans le carré par le fil qui ombre (§3.12) | **oui**, avant d'allumer le taux |
| US 12,154,208 B2 | non lu | ombrage découplé en espace objet, mis en cache | aucun cache d'ombrage | non |
| US 12,802,279, US 12,810,486, US 12,777,173 ; demandes voisines | — | compression et transcodage neuronaux de textures | aucune compression neuronale (DEC-334) | non |
| US 9,659,404 B2 | actif, échéance 2035-03-24 | profil de diffusion normalisé ; points d'évaluation tirés par l'inverse de la répartition du profil | profil tiré de notre marche aléatoire ; points tirés par une loi exponentielle fixe, indépendante du profil (§3.20 bis) | **oui** : `material.subsurface.enabled` éteint jusqu'à l'avis (DEC-166) ; le code avance |
| US 8,064,726 B1 | — | profil en somme de gaussiennes, convolutions en espace texture | aucune gaussienne, aucune convolution en espace texture | avec le précédent |
| Belcour et Barla 2017 (film mince), Dammertz et al. 2010 (ondelette à trous) | aucun brevet trouvé (recherche web du 2026-12-19, sommaire) | — | formules écrites d'après les articles (§3.20 ter, §3.27) | liste du conseil, sans bloquer |
| LTC, sheen LTC | aucun brevet trouvé (deux recherches, 2026-11-18 et 2026-12-18) | — | tables refaites par nous | liste du conseil, sans bloquer (non tranché) |

## 12. Plan de tests et de mesures

### 12.1 Critères

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-2 zéro allocation | allocateur qui compte, 10³ lumières qui bougent, 10⁴ paramètres changés par image | `lighting_allocates_nothing_once_warm`, `material_change_allocates_nothing` | 0 |
| C-3 zéro compilation après le chargement | compteur de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, cause `on_demand` | `lighting_creates_no_pipeline_after_load` | 0 |
| C-5 scène immobile | passes soumises et octets envoyés, 300 images | `still_view_submits_none_of_its_passes` (avec les deux modules), `lights_still_send_nothing` | 0 passe, 0 octet |
| C-6 régularité | temps d'image sur `scene-eclairage` | `bench/scene-eclairage` | écart-type < 0,5 ms |
| C-7 latence | marqueurs du moteur | `bench/latence` avec 10³ lumières | celui de P2 |
| C-8, C-9 | parité des surfaces, couverture des réglages | essais de P1 | 100 % |
| C-10 images par seconde | temps de l'éclairage direct et images par seconde, scène par scène | `bench/scene-eclairage` | budget de C-10 (`docs/regles/05-criteres-chiffres.md`) (DEC-069) ; éclairage direct sous `lighting.budget_ms` (1,2 ms à 120 images par seconde au palier haut) |
| C-11 | captures côte à côte en P3 ; FLIP contre la référence quand l'image complète existe (DEC-074) | `bench/scene-eclairage`, B4 | écart à l'image de référence sous le budget de C-11 (`docs/regles/05-criteres-chiffres.md`) |
| four blanc | quadrature `f64` contre le shader | `white_furnace_holds_for_every_lobe` | écart ≤ `material.white_furnace_tolerance` |
| tables LTC | intégrales sur polygones tirés au hasard | `ltc_table_reproduces_brdf_integrals` | ≤ `lighting.ltc.max_error` |
| aucune lumière perdue | arbre de 10⁵ lumières ; réserve des décalcomanies forcée petite | `tree_holds_every_light`, `decal_grid_overflow_loses_nothing` | chaque lumière tirée au moins une fois sur 4 096 tirages en un point de sa portée ; image des décalcomanies identique à celle d'une grande réserve |
| aucun brevet relevé dans le code | structure des passes | `lighting_builds_no_light_list` | aucune ressource de liste de lumières par tuile, case ou pixel |

### 12.2 Essais par lot

| Lot | Essais |
|-----|--------|
| L1 table des matières | `material_record_bytes_are_upload_ready`, `stale_material_id_is_refused`, `material_change_allocates_nothing`, `material_storm_keeps_frame_time`, `openpbr_defaults_give_our_defaults`, `openpbr_round_trip_keeps_every_supported_field`, `unsupported_openpbr_layers_are_said`, `material_off_costs_nothing`, `shared_structs_match_their_slang_source` |
| L2 classes et commandes | `material_ids_match_the_reference_decode` (identifiant d'un pixel égal à celui du décodage processeur, mille poses), `tile_class_covers_its_pixels`, `mixed_tile_takes_the_branching_variant`, `dispatch_count_does_not_grow_with_lights_or_materials`, `program_not_ready_falls_back_and_is_said`, `masks_follow_the_material_table` |
| L3 lumières et arbre | `light_units_round_trip`, `lights_still_send_nothing`, `light_far_from_origin_lights_the_same`, `moving_light_is_seen_at_each_output_instant`, `tree_matches_reference_build` (nœuds égaux à une construction sur le processeur), `tree_holds_every_light`, `tree_refit_keeps_bounds`, `celestial_light_is_read_never_attenuated` (éclairement hors atmosphère lu tel quel ; aucune transmittance appliquée ici), `transient_light_follows_its_curve`, `two_directionals_light_everything`, `lighting_builds_no_light_list`, `exact_mode_reads_the_whole_table` (aucun tri, aucun test contre le cône de vue) |
| L4 éclairage direct | `ggx_has_no_rings_at_the_floor_roughness`, `white_furnace_holds_for_every_lobe`, `ltc_table_reproduces_brdf_integrals`, `no_light_no_light`, `exposure_jump_keeps_lighting_finite`, `surface_contract_is_one`, `extension_layout_is_declared_once`, `split_matches_reference_shading` (image du chemin `split` contre un ombrage de référence sur le processeur, cent pixels), `tree_sampling_is_unbiased` (moyenne de 4 096 tirages égale au mode exact), `exact_and_tree_modes_blend_without_a_jump`, `rect_light_lights_only_its_side`, `failed_lighting_section_falls_back_to_plain_light`, `lighting_off_costs_nothing` |
| L5 fusion | `fused_equals_split` (au bit près sur la même clé), `fused_with_surface_writes_the_same_surface`, `extra_reserve_overflow_takes_the_fused_path`, `tile_split_equals_split` (Metal) |
| L6 décalcomanies | `decal_grid_overflow_loses_nothing`, `decal_grid_matches_brute_force`, `decal_count_draws_nothing`, `decals_compose_in_order`, `fine_decal_list_never_reads_a_coarse_one`, `decal_gradients_are_exact` |
| L7 profils et motifs | `profile_shapes_the_light`, `light_pattern_redraws_only_on_change`, `animated_pattern_follows_its_rate`, `full_atlas_keeps_the_last_image` |
| L8 budget et arbre à deux niveaux | `budget_lowers_the_samples_and_says_it`, `two_level_tree_matches_one_level_in_the_limit` |
| L9 reconstruction du bruit | `resolve_converges_to_the_exact_mode` (mode arbre filtré et accumulé sur 256 images égal au mode exact sous une erreur bornée, pour `atrous` et pour `bilateral`), `tree_mode_keeps_no_choice_across_images` (essai de structure : aucune ressource lue d'une image à l'autre par le tirage), `atrous_reads_no_previous_image` (aucune ressource d'une image précédente dans les usages déclarés de `light_resolve`), `atrous_keeps_edges` (marche de profondeur et de normale : aucune fuite au-delà d'un pixel), `atrous_matches_reference_filter` (passe de la carte égale au filtre du processeur sur cent pixels) |
| L12 film mince | `thin_film_matches_spectral_reference` (écart FLIP au mode spectral de référence sous le seuil publié par B4), `thin_film_weight_zero_is_the_base` (au bit près), `thin_film_thick_film_goes_grey` (au-delà de 3 µm, l'irisation tend vers le Fresnel moyen, sans bandes), `thin_film_off_costs_nothing` |
| L13 diffusion sous la surface | `subsurface_profile_table_reproduces_random_walk` (table contre une marche aléatoire neuve, écart borné), `subsurface_conserves_energy` (four blanc : l'énergie sortie égale l'albédo de diffusion multiple, sous `material.white_furnace_tolerance`), `subsurface_sampling_ignores_the_profile` (essai de structure : la loi de tirage ne lit aucune table de profil), `subsurface_keeps_no_history`, `subsurface_never_bleeds_across_materials`, `subsurface_off_costs_nothing`, `subsurface_radius_zero_is_standard` |
| L10 taux d'ombrage | `shading_rate_keeps_texture_detail`, `shading_rate_off_costs_nothing`, `shading_rate_reads_no_previous_image` |
| L11 coûts et diagnostic | `cost_counters_never_stall_the_image`, `every_debug_view_is_captured`, `off_diag_module_declares_no_pass_and_no_setting` |
| tous | `frame_order_is_the_same_for_every_option`, `tree_is_kept_when_only_a_material_changes`, `animated_material_keeps_the_view_on`, `lighting_image_never_waits_on_the_gpu`, `lighting_passes_declare_every_access` |

### 12.3 Bancs

Un banc à la fois, au calme, sur la machine de mesure du moment ; chaque chiffre avec machine, commande
et commit (`docs/regles/05`). Les chemins absents de la machine sont « conçus sans être mesurés ».

| Banc | Question | Mesure | Décide |
|------|----------|--------|--------|
| `bench/eclairage-lumieres` (B-lum-2) | mode exact, arbre à 1 à 16 tirages, un ou deux niveaux, tirage uniforme (repère) ; 10 à 100 000 lumières ; ponctuelles et à surface ; filtre `atrous` (3 à 5 passes) contre `bilateral` (rayon 1 à 3) | ms de carte par passe (construction, tirage, reconstruction), FLIP contre le mode de référence de `014`, stabilité (part qui scintille sur vue fixe), mémoire | `exact.max_lights`, `tree.samples_per_pixel`, `tree.shared_levels`, `tree.two_level`, `resolve.filter`, `resolve.passes`, poids de reconstruction, coût par forme |
| `bench/sous-surface` (B-sss) | 1 à 64 points par pixel ; pleine et demi-définition ; rayons de 1 mm à 1 m ; cire, marbre, jade, lait, feuille | ms de carte de `subsurface_scatter`, FLIP contre notre marche aléatoire sur le processeur (après `032`), énergie perdue au bord de `max_radius_px`, scintillement | `subsurface.samples`, `max_radius_px`, `half_resolution` |
| `bench/matieres-commandes` (B-cmd, B-tuiles) | 10, 100, 1 000 matières ; 1 et 10 programmes ; tuiles de 8 à 64 ; ordre des pixels ; encodage par la carte | ms de processeur et de carte, occupation, lancements vides | `tile_px`, `pixel_order`, `dispatch_encoding` |
| `bench/matieres-fusion` (B-fusion, B2) | `fused`, `split`, `tile_split` par clé | ms, octets par pixel, registres relevés par l'outil de la plateforme | `surface.path` par clé |
| `bench/matieres-calibration` (B4) | sphères par famille, galerie d'OpenPBR, profils ; diffus Lambert, Chan, EON ; multi-diffusion ; fenêtre de portée | FLIP HDR contre notre intégrateur de référence, énergie perdue, stabilité | les formules (une fois pour le moteur), `window_exponent`, `half_precision` |
| `bench/decalcomanies` (B9) | 10, 100, 1 000 décalcomanies | ms, cases au maximum, débordements | `decals.grid.slices`, `far_m`, `mean_entries` |
| `bench/taux-d-ombrage` (B-VRCS) | plein taux contre taux en calcul | ms, FLIP, scintillement | `shading_rate.*` |
| `bench/scene-eclairage` | rue de nuit (1 000 lumières ponctuelles et à surface), intérieur (50 lumières à surface), scènes `scene-*` (`docs/regles/05`) | images par seconde (moyenne, 1 % le plus lent), ms de l'éclairage direct, mémoire, captures | C-10, C-11 (captures en P3) |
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
- Variantes : mode exact ; arbre à 1, 2, 4, 8, 16 tirages par pixel, un et deux niveaux ; tirage uniforme
  parmi toutes les lumières (repère publié par Moreau et al. 2019).
- Vérité : le mode de référence de `014` (§3.19), à 256 images accumulées, mode exact.
- Relevés : ms de carte de chaque passe, FLIP HDR contre la vérité, part de pixels qui scintillent sur
  vue fixe (règle des mires), mémoire.
- Repères publiés : les chiffres de Moreau et al. 2019 et de Lin et Yuksel 2020 (§3.24) sont
  écrits à côté des nôtres, avec leur machine ; aucun n'est présenté comme mesuré ici.
- Sortie : `exact.max_lights` et `tree.samples_per_pixel` par appareil et par niveau, le coût par forme
  de lumière (pour `lighting.cost.read`), la ligne `resolve_filter` de la table et `resolve.passes`.
- Filtres : `atrous` à 3, 4, 5 passes contre `bilateral` à rayon 1, 2, 3, à 1 et 2 tirages par pixel ;
  même entrée, même vérité. Le gagnant est celui de plus faible FLIP à temps égal ; à FLIP égal (écart
  sous le bruit de mesure), le plus rapide.

**`bench/sous-surface` (B-sss).**
- Scènes : sphères et statue de cire, de marbre, de jade, de lait ; une feuille à contre-jour (transmission).
- Variantes : 1 à 64 points par pixel ; pleine et demi-définition ; `max_radius_px` de 32 à 256.
- Vérité : notre marche aléatoire sur le processeur, sur la même géométrie (`fit_subsurface_profiles`
  en mode scène).
- Relevés : ms de carte, FLIP après l'agrandisseur de `032`, énergie perdue, part qui scintille.
- Repère publié à côté, jamais mesuré ici : la diffusion séparable (Jimenez et al. 2015, sous 0,5 ms à
  1080p sur leur machine).

**`bench/matieres-commandes` (B-cmd, B-tuiles).**
- Scène : 10⁴ instances de 100 maillages ; 10, 100, 1 000 matières ; 0, 1, 10 programmes de graphe.
- Variantes : tuiles de 8 à 64 ; ordre des pixels ; niveau 1 contre encodage par la carte.
- Relevés : ms de processeur de l'image, ms de carte par passe, lancements vides, occupation relevée par
  l'outil de la plateforme.
- Seuil : le temps processeur ne croît pas de 10 à 1 000 matières au-delà du bruit (EX-7).

**`bench/matieres-fusion` (B-fusion, B2).**
- Scènes `scene-*` et la rue ; chaque clé isolée par une scène où une seule classe est visible.
- Variantes : `fused`, `split`, `tile_split` (sur la machine de mesure ; ailleurs conçu sans être
  mesuré).
- Relevés : ms par clé, octets par pixel, registres et occupation.
- Sortie : la ligne `surface_path` par clé et par appareil.

**`bench/matieres-calibration` (B4).**
- Sphères : une par famille (diélectrique, métal, vernis, mouillé, anisotrope, film mince, sous-surface),
  rugosités de 0 à 1 par dixièmes ; films de 0 à 3 µm sur diélectrique et sur métal ; galerie d'OpenPBR ;
  galerie de profils.
- Film mince : vérité spectrale du mode de référence (§3.20 ter) ; variantes `gaussian` et `table`.
- Référence : notre intégrateur sur le processeur (quadrature `f64` des mêmes lobes sous une carte
  d'environnement et des lumières à surface), et, quand il existera, le rendu de référence du moteur
  (T-RND-18).
- Variantes : diffus Lambert, Chan, EON ; avec et sans compensation ; fenêtres de portée ; 16 et 32 bits.
- Relevés : FLIP HDR, énergie perdue, stabilité.
- Règle : la qualité d'abord, puis le temps à qualité égale.

**`bench/decalcomanies` (B9).** 10, 100, 1 000 décalcomanies sur la rue, recouvrements de 1 à 16 ;
relevés : ms de carte, cases au maximum, débordements, temps processeur (attendu constant) ; tranches
de 16 à 48, `far_m` de 100 m à 10 km.

**`bench/taux-d-ombrage` (B-VRCS).** Scènes `scene-*` en mouvement de caméra lent et rapide ; relevés :
ms, FLIP contre le plein taux, scintillement ; sortie : `shading_rate.normal_cos`, `min_roughness`, `depth_ratio`.

**`bench/scene-eclairage`.** La rue de nuit et l'intérieur (en P3 : sans ombres, ciel ni
post-traitement, `docs/regles/05`) ; définition de sortie et agrandisseur (aucun, ou un réglage nommé)
écrits dans la fiche ; relevés : images par seconde (moyenne, 1 % le plus lent), ms de l'éclairage direct
(`lighting.cost.read`), mémoire, captures.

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

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Éditeur, vue 3D

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Lumière seule** | montrer la lumière sur une matière grise, avec ou sans relief | à la demande | personne | oui | tout | spec 015 (issue 331) |
| **Reflets seuls** | montrer toutes les surfaces comme des miroirs | à la demande | personne | oui | tout | spec 015 (issue 331) |
| **Coût des lumières** | colorer selon le nombre de lumières d'une zone | à la demande | personne | oui | tout | spec 015 (issue 331) |

### Éditeur, filtres d'affichage de la vue

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Marques collées** | montrer ou cacher les images collées sur les surfaces | montrées | personne | oui | tout | spec 015 (issue 332) |
| **Rayon et influence des lumières** | montrer la portée des lumières et les objets qu'elles touchent | choisies | personne | oui | tout | spec 015 (issue 332) |
| **Toutes les lumières** | allumer ou éteindre toute la lumière | allumée | personne | oui | tout | spec 015 (issue 332) |
| **Lumières par sorte** | montrer ou cacher soleil, lampes en point, en cône et en surface | allumées | personne | oui | tout | spec 015 (issue 332) |
| **Beaucoup de lumières** | allumer ou éteindre le tirage de lumières et ses rayons | allumé | personne | oui | tout | spec 015 (issue 332) |
| **Motifs et profils de lumière** | montrer ou cacher les motifs et profils projetés | montrés | personne | oui | tout | spec 015 (issue 332) |
| **Couleur, brillance et relief** | montrer ou cacher chaque part de la matière | montrés | personne | oui | tout | spec 015 (issue 332) |
| **Lumière sous la peau** | montrer ou cacher la lumière qui traverse la matière | montrée | personne | oui | tout | spec 015 (issue 332) |

### Éditeur, contenus du projet

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Contrôle des matières** | compiler les matières pour des appareils choisis | non | projet | oui | tout | spec 015 (issue 334) |

### Rendu, lumière et image

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Beaucoup de lumières mobiles** | permettre des centaines de lumières avec ombres | auto | projet | oui | tout | spec 015 (issue 341) |
| **Plus petite lumière dessinée** | ne pas dessiner une lumière trop petite à l'écran | 3 % | projet | oui | tout | spec 015 (issue 341) |
| **Unité des lumières** | choisir candela, lumen ou sans unité | candela | projet | oui | tout | spec 015 (issue 341) |
| **Réserve des motifs de lumière** | choisir où servent les motifs et leur précision | lumières et brume | projet | oui | tout | spec 015 (issue 341) |
| **Marques collées avant la lumière** | permettre des marques qui changent la surface | oui | projet, plateforme | oui | tout | spec 015 (issue 341) |
| **Second relief d'un vernis** | donner un relief propre au vernis | non | projet | oui | tout | spec 015 (issue 341) |
| **Énergie exacte des matières** | garder toute la lumière reçue | oui | projet | oui | tout | spec 015 (issue 341) |
| **Choix des lumières mobiles** | choisir nombre d'essais, historique et nettoyage du bruit | selon le palier | projet, scène, plateforme | oui | tout | spec 015 (issue 341) |
| **Rayons des lumières mobiles** | choisir longueur, départ et finesse des rayons d'ombre | selon le palier | projet, scène, plateforme | oui | tout | spec 015 (issue 341) |
| **Ombre des creux, valeurs avancées** | choisir rayon, force, pas et filtre | selon le palier | projet, scène, plateforme | oui | tout | spec 015 (issue 341) |
| **Reflets d'écran, valeurs avancées** | choisir qualité, rugosité et historique | selon le palier | projet, scène, plateforme | oui | tout | spec 015 (issue 341) |
| **Sondes de reflet et lumière du ciel, valeurs avancées** | choisir taille, cadence et filtre | selon le palier | projet, scène, plateforme | oui | tout | spec 015 (issue 341) |
| **Lumières, valeurs avancées** | choisir réserve, motifs, profils et tri par zone | auto | projet, plateforme | oui | tout | spec 015 (issue 341) |
| **Peinture et caches de matière sur les formes** | choisir taille et mémoire | moyenne | projet, plateforme | oui | tout | spec 015 (issue 341) |
| **Peau traversée par la lumière, valeurs avancées** | choisir échantillons et finesse | selon le palier | projet, scène, plateforme | oui | tout | spec 015 (issue 341) |
| **Matières à plusieurs couches, valeurs avancées** | choisir nombre de couches, mémoire et simplification | auto | projet, plateforme | oui | tout | spec 015 (issue 341) |

### Paliers de qualité et appareils

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Peau par palier** | choisir finesse et nombre d'essais de la lumière sous la peau | par palier | projet, personne | oui | tout | spec 015 (issue 342) |
| **Beaucoup de lumières par palier** | choisir essais par point et finesse | par palier | projet, personne | oui | tout | spec 015 (issue 342) |
| **Portée des lumières par palier** | choisir distance et motifs | par palier | projet, personne, plateforme | oui | tout | spec 015 (issue 342) |

### Textures et matières

**But (issue 343), à prouver par un essai** : La personne règle l'éditeur de matières, la vue des textures et leur mémoire. Le jeu charge seulement les textures vues.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Forme de l'aperçu** | choisir boule, cube, plan, cylindre, boule d'essai ou objet choisi | boule | personne | oui | tout | spec 015 (issue 343) |
| **Fond et grille de l'aperçu** | montrer le fond et la grille | montrés | personne | oui | tout | spec 015 (issue 343) |
| **Taille de l'aperçu** | choisir la taille de départ | 250 | personne | oui | tout | spec 015 (issue 343) |
| **Aperçu vivant** | animer l'aperçu et recalculer à chaque geste | oui | personne | oui | tout | spec 015 (issue 343) |
| **Prises et boîtes cachées** | cacher prises vides et boîtes sans lien | non | personne | oui | tout | (issue 343) |
| **Tous les réglages d'une matière** | montrer aussi les réglages sans effet | non | personne | oui | tout | (issue 343) |
| **Recherche des boîtes** | choisir le poids du nom, des mots et de l'aide | livré | personne | oui | tout | (issue 343) |
| **Création guidée** | choisir les choix montrés à la création d'une matière | livrés | projet | oui | tout | (issue 343) |
| **Vue du graphe de textures** | montrer aperçu, réglages, export et mesures | aperçu | personne | oui | tout | (issue 343) |
| **Finesse d'un masque de forme** | choisir la finesse du calcul d'un masque | 1 | projet | oui | tout | (issue 343) |
| **Fabrique de textures** | choisir taille, mémoire et cadence d'une texture calculée | livrée | personne | oui | tout | (issue 343) |
| **Éditeur de matières, valeurs avancées** | choisir aperçu, coûts et mise à jour | livrées | personne | oui | tout | spec 015 (issue 343) |
| **Compilation des matières** | choisir versions, contrôles et traduction | auto | projet, personne | oui | tout | spec 015 (issue 343) |

### Débogage et mesure

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Matières de secours** | choisir la matière montrée quand une matière manque | damier | projet | oui | tout | spec 015 (issue 364) |
