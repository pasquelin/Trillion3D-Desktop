# Lumière indirecte — 9. Surface de commande, réglages, constantes (partie 5/7)
Index : [Sommaire et validation](003-lumiere-indirecte-sommaire-et-validation.md)

## 9. Surface de commande

Règle : `docs/regles/09-tout-pilotable.md`. Chaque action et chaque état est une commande déclarée une
fois, exposée au terminal, en outil MCP et dans le manuel UTCP. Résultats en JSON, codes d'erreur
stables (`indirect.*`). Les commandes s'appliquent au point de service : aucun client, aucun coût.
Colonne « Dév. » : absente d'une sortie « production » (DEC-113) ; appelée ailleurs, elle rend
`indirect.dev_only`. Les composants se posent par `component.set` (commande du socle) : aucune
commande en double ici.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Dév. | Événements émis |
|---------------------|-----------|----------|-------|:---:|:---:|-----------------|
| `indirect.status` | `view?` | par terme : qualité voulue, effective, qui l'a baissée, capacité refusée ; fournisseur et version ; notes (volume figé périmé, image des surfaces absente, sondes en attente) | lecture | non | non | — |
| `indirect.cost` | `view?` | temps de carte par passe et par terme (image N−2), octets lus et écrits, lancements | lecture | non | non | — |
| `indirect.budget.status` | — | budget, somme mesurée, étape du repli, historique des étapes | lecture | non | non | — |
| `indirect.probes.status` | `volume?` | cascades (jeux, centres), sondes vivantes, dormantes, déplacées, éteintes, en attente de capture et de rallumage ; temps de suivi mesuré ; objets traités comme mobiles | lecture | non | non | — |
| `indirect.probes.recapture` | `scope` : `all`, `volume`, `probe`, `box` | ticket | recapture sous budget | non | non | `indirect.probes_recaptured` |
| `indirect.probes.relight` | `scope` | ticket | rallumage complet sous budget | non | non | `indirect.probes_relit` |
| `indirect.probes.sample` | `position`, `normal` | irradiance, sondes lues et poids, source (volume, cascade, brique, ciel) | lecture | non | oui | — |
| `indirect.reflections.status` | `probe?` | réserve (pages, octets, capacité), sondes chargées et laissées, âge, mode | lecture | non | non | — |
| `indirect.reflections.recapture` | `probe?` (toutes si absent) | ticket | recapture sous budget, fondue | non | non | `indirect.reflection_captured` |
| `indirect.baked_shadows.status` | `light?` | lumières à ombre figée, octets chargés, lumières fixes qui ont bougé (passées en ombre vive) | lecture | non | non | — |
| `indirect.planar.status` | — | plans, méthode effective, vues miroir rendues à la dernière image | lecture | non | non | — |
| `indirect.body.status` | `entity?` | formes, tuiles saturées, coût | lecture | non | non | — |
| `indirect.screen.cut` | `view?` | — | coupe les historiques d'occlusion et de reflets d'écran | non | non | `indirect.screen_cut` |
| `indirect.bake.start` | `scope` : `world`, `cell`, `volume` ; `profile?` | numéro de travail | lance le précalcul, incrémental | non | oui | `indirect.bake_progress`, `indirect.bake_done` |
| `indirect.bake.status` | `job?` | avancement, briques refaites et gardées, rebonds, écart de la dernière passe, durée | lecture | non | oui | — |
| `indirect.bake.cancel` | `job` | — | arrête ; les briques finies restent écrites | non | oui | `indirect.bake_cancelled` |
| `indirect.bake.clear` | `scope` | octets libérés | efface les briques et captures précalculées | oui (données du projet) ; confirmation par `confirm: true` | oui | `indirect.bake_cleared` |
| `indirect.debug.view` | `view`, `mode` : `off`, `probes`, `probe_weights`, `visibility`, `sky_cone`, `occlusion`, `bent_normal`, `near_bounce`, `body`, `reflection_source`, `screen_confidence`, `reflection_probes`, `planes`, `cost`, `quality` | mode posé | remplace la couleur de vue par la vue de diagnostic, après `Resolve` | non | oui | — |
| `indirect.capture.inputs` | `view`, `path` | numéro de capture | écrit les entrées et sorties d'une image (enquête), hors de l'image | non | oui | `indirect.capture_done` |

Événements d'état (sans commande) : `indirect.budget_step` (étape, terme, cause),
`indirect.quality_changed` (terme, voulue, effective, cause), `indirect.probe_buried` (position,
déplacée ou éteinte), `indirect.reflections_full` (sonde laissée).

### Réglages

Règle : `docs/regles/10-tout-reglable.md`. Portées : m = moteur, p = projet, f = plateforme,
s = scène, u = utilisateur. Prise d'effet : i = immédiat, r = rechargement. Colonne de droite :
valeurs `minimal / bas / moyen / haut / sans plafond` (niveaux 0 à 4, `369`). « à mesurer » : le
défaut se fixe par le banc nommé, écrit ici par le lot qui le mesure.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `indirect.budget_ms` | f32 | à mesurer (B-li-2) | 0,1 à 50 | ms | p, u | i | 0,5 / 1 / 2 / 3 / sans borne |
| `indirect.budget.window_s` | f32 | 0,5 (règle : assez d'images pour lisser, assez court pour réagir) | 0,05 à 10 | s | p | i | — |
| `indirect.budget.hysteresis` | f32 | 0,1 | 0 à 0,5 | part | p | i | — |
| `indirect.screen.async` | enum `off`, `on`, `measured` | `measured` | — | — | f | r | — |
| `indirect.probes.quality` | u8 | niveau de rendu | 0 à 4 | niveau | p, u | i | 0 / 1 / 2 / 3 / 4 |
| `indirect.probes.cascade_count` | u8 | 5 | 1 à 8 | cascades | p | r | 3 / 4 / 5 / 6 / 7 |
| `indirect.probes.cascade_cells` | [u16; 3] | 20 × 10 × 20 | 4 à 128 par axe | cellules | p | r | 12×6×12 / 16×8×16 / 20×10×20 / 24×12×24 / 32×16×32 |
| `indirect.probes.spacing_m` | f32 | 0,5 | 0,05 à 16 | m | p, s | r | 1 / 0,75 / 0,5 / 0,4 / 0,25 |
| `indirect.probes.cascade_ratio` | f32 | 2 | 1,5 à 4 | rapport | p | r | — |
| `indirect.probes.cascade_blend` | f32 | 1,5 | 0 à 4 | cellules | p | i | — |
| `indirect.probes.cascade_share_m` | f32 | 50 | 0 à 10 000 | m | p | i | — |
| `indirect.probes.max_cascade_sets` | u8 | 2 | 1 à 8 | jeux | p | r | 1 / 1 / 2 / 2 / 4 |
| `indirect.probes.encoding` | enum `l1_derived`, `zh3`, `l2` | `zh3` (à confirmer par B-li-1) | — | — | p | r | l1_derived / zh3 / zh3 / zh3 / l2 |
| `indirect.probes.capture_size` | u16 | 12 | 4 à 64 | texels de côté | p | r | 8 / 10 / 12 / 16 / 24 |
| `indirect.probes.capture_face_px` | u16 | 8 | 4 à 64 | pixels | p | r | 6 / 6 / 8 / 12 / 16 |
| `indirect.probes.capture_lod_bias` | f32 | 2 | 0 à 8 | niveaux | p | i | 3 / 2,5 / 2 / 1 / 0 |
| `indirect.probes.captures_per_image` | u16 | à mesurer (B-li-3) | 0 à 4 096 | sondes | p, u | i | 8 / 16 / 64 / 128 / 512 |
| `indirect.probes.capture_cache_mib` | u32 | 48 | 4 à 8 192 | Mio | p, f | r | 12 / 24 / 48 / 96 / 512 |
| `indirect.probes.relights_per_image` | u32 | à mesurer (B-li-10) | 0 à 65 536 | sondes | p, u | i | 256 / 512 / 2 048 / 4 096 / 16 384 |
| `indirect.probes.relight_images` | u16 | 8 | 1 à 600 | images | p | i | 32 / 16 / 8 / 4 / 2 |
| `indirect.probes.blend` | f32 | 0,15 | 0,01 à 1 | part | p | i | — |
| `indirect.probes.blend_fast` | f32 | 0,6 | 0,01 à 1 | part | p | i | — |
| `indirect.probes.change_threshold` | f32 | 0,25 | 0 à 10 | part de luminance | p | i | — |
| `indirect.probes.converged_threshold` | f32 | 0,002 | 0 à 0,1 | part de luminance | p | i | — |
| `indirect.probes.blend_images` | u16 | 8 | 1 à 120 | images | p | i | — |
| `indirect.probes.bounce_scale` | f32 | 1 | 0 à 1 | facteur | p, s | i | — |
| `indirect.probes.storage_scale` | f32 | règle : 2⁻⁸, tirée de la borne du demi-flottant et du plus fort éclairement attendu | 2⁻²⁰ à 1 | facteur | p | r | — |
| `indirect.probes.visibility_size` | u16 | 8 | 4 à 32 | texels de côté | p | r | 6 / 6 / 8 / 8 / 16 |
| `indirect.probes.normal_bias` | f32 | 0,2 | 0 à 1 | espacement | p | i | — |
| `indirect.probes.view_bias` | f32 | 0,1 | 0 à 1 | espacement | p | i | — |
| `indirect.probes.buried_ratio` | f32 | 0,25 | 0 à 1 | part des texels | p | i | — |
| `indirect.probes.max_offset` | f32 | 0,45 | 0 à 0,5 | cellule | p | r | — |
| `indirect.probes.backside_weight` | f32 | 2⁻⁸ (leçon D-28 de Trillion3D : 2⁻⁹) | 0 à 1 | poids | p | i | — |
| `indirect.probes.sleep_images` | u16 | 120 | 1 à 10 000 | images | p | i | — |
| `indirect.probes.geometry_cell_m` | f32 | 4 | 0,5 à 64 | m | p | r | — |
| `indirect.probes.rare_motion_images` | u16 | 30 | 1 à 10 000 | images | p | i | — |
| `indirect.screen_occlusion.quality` | u8 | niveau de rendu | 0 à 4 | niveau | p, u | i | 0 / 1 / 2 / 3 / 4 |
| `indirect.screen_occlusion.slices` | u8 | 2 | 1 à 8 | tranches | p | i | 1 / 1 / 2 / 3 / 4 |
| `indirect.screen_occlusion.steps` | u8 | 8 | 2 à 64 | pas | p | i | 4 / 6 / 8 / 12 / 24 |
| `indirect.screen_occlusion.sectors` | u8 | 32 | 8 à 32 | bits | p | r | — |
| `indirect.screen_occlusion.thickness_m` | f32 | 0,25 | 0,01 à 4 | m | p, s | i | — |
| `indirect.screen_occlusion.radius_cells` | f32 | 1 | 0,1 à 4 | espacement | p, s | i | — |
| `indirect.screen_occlusion.radius_max_m` | f32 | 2 | 0,05 à 20 | m | p, s | i | — |
| `indirect.screen_occlusion.resolution` | enum `half`, `full` | `half` | — | — | p, u | i | half / half / half / full / full |
| `indirect.screen_occlusion.near_bounce` | bool | vrai | — | — | p, u | i | faux / faux / vrai / vrai / vrai |
| `indirect.screen_occlusion.history_images` | u8 | 6 | 1 à 32 | images | p | i | — |
| `indirect.screen_reflections.quality` | u8 | niveau de rendu | 0 à 4 | niveau | p, u | i | 0 / 1 / 2 / 3 / 4 |
| `indirect.screen_reflections.rays_per_pixel` | u8 | 1 | 1 à 16 | rayons | p | i | — / 1 / 1 / 1 / 2 |
| `indirect.screen_reflections.max_steps` | u16 | 32 | 4 à 1 024 | pas | p | i | — / 16 / 32 / 64 / 128 |
| `indirect.screen_reflections.max_roughness` | f32 | 0,5 | 0 à 1 | rugosité | p | i | — / 0,3 / 0,5 / 0,6 / 0,8 |
| `indirect.screen_reflections.resolution` | enum `quarter`, `half`, `full` | `half` | — | — | p, u | i | — / quarter / half / full / full |
| `indirect.screen_reflections.neighbor_rays` | u8 | 4 | 0 à 16 | rayons | p | i | — |
| `indirect.screen_reflections.edge_fade` | f32 | 0,1 | 0 à 0,5 | part de l'écran | p | i | — |
| `indirect.screen_reflections.thickness_m` | f32 | 0,3 | 0,01 à 10 | m | p, s | i | — |
| `indirect.screen_reflections.fallback_roughness` | f32 | 0,3 | 0 à 1 | rugosité | p | i | — |
| `indirect.screen_reflections.no_history_confidence` | f32 | 0,5 | 0 à 1 | facteur | p | i | — |
| `indirect.screen_reflections.history_images` | u8 | 8 | 1 à 32 | images | p | i | — |
| `indirect.reflections.quality` | u8 | niveau de rendu | 0 à 4 | niveau | p, u | i | 0 / 1 / 2 / 3 / 4 |
| `indirect.reflections.pool_mib` | u32 | 64 | 4 à 16 384 | Mio | p, f | r | 16 / 32 / 64 / 128 / 1 024 |
| `indirect.reflections.size_cap_px` | u16 | 512 (plafond appliqué à `size_px`) | 32 à 4 096 | pixels | p, u | r | 64 / 128 / 256 / 512 / 4 096 |
| `indirect.reflections.max_per_tile` | u8 | 8 | 1 à 32 | sondes | p | r | 2 / 4 / 8 / 8 / 16 |
| `indirect.reflections.captures_per_image` | u16 | 1 | 0 à 64 | sondes | p, u | i | — |
| `indirect.reflections.relight_texels_per_image` | u32 | à mesurer (B-li-7) | 0 à 2²⁴ | texels | p, u | i | — |
| `indirect.reflections.blend_images` | u16 | 15 | 1 à 600 | images | p | i | — |
| `indirect.reflections.normalize_min` | f32 | 0,25 | 0 à 1 | facteur | p, s | i | — |
| `indirect.reflections.normalize_max` | f32 | 2 | 1 à 16 | facteur | p, s | i | — |
| `indirect.planar.quality` | u8 | niveau de rendu | 0 à 4 | niveau | p, u | i | 0 / 1 / 2 / 3 / 4 |
| `indirect.planar.max_mirror_views` | u8 | 2 | 0 à 16 | vues | p, u | i | 0 / 0 / 1 / 2 / 8 |
| `indirect.planar.resolution_fraction` | f32 | 0,5 | 0,1 à 1 | part de la vue | p | i | — / — / 0,5 / 0,5 / 1 |
| `indirect.body.quality` | u8 | niveau de rendu | 0 à 4 | niveau | p, u | i | 0 / 1 / 2 / 3 / 4 |
| `indirect.body.max_shapes` | u16 | 32 | 1 à 256 | formes par personnage | p | r | — |
| `indirect.body.max_per_tile` | u8 | 16 | 1 à 64 | formes | p | r | 4 / 8 / 16 / 16 / 32 |
| `indirect.body.range_m` | f32 | 4 | 0 à 100 | m | p | i | — |
| `indirect.body.range_scale` | f32 | 4 | 1 à 16 | rayons | p | i | — |
| `indirect.body.direct_shadows` | enum `off`, `beyond_maps`, `always` | `beyond_maps` | — | — | p, u | i | off / beyond_maps / beyond_maps / beyond_maps / always |
| `indirect.body.direct_lights_max` | u8 | 1 | 0 à 8 | lumières par tuile | p | i | 0 / 1 / 1 / 2 / 4 |
| `indirect.baked_shadows.size_px` | u16 | 512 | 64 à 8 192 | pixels | p | r (précalcul) | 256 / 512 / 512 / 1 024 / 4 096 |
| `indirect.baked_shadows.sun_texel_m` | f32 | 0,1 | 0,01 à 4 | m | p | r (précalcul) | 0,25 / 0,15 / 0,1 / 0,05 / 0,02 |
| `indirect.baked_shadows.memory_mib` | u32 | 64 | 1 à 16 384 | Mio | p, f | r | 16 / 32 / 64 / 128 / 1 024 |
| `indirect.body.cone_deg` | f32 | 30 | 1 à 90 | degrés | p, s | i | — |
| `indirect.bake.levels` | u8 | 3 | 1 à 6 | niveaux | p | r | — |
| `indirect.bake.coarse_spacing_m` | f32 | 4 | 0,25 à 64 | m | p | r | — |
| `indirect.bake.capture_size` | u16 | 32 | 8 à 128 | texels de côté | p | r | — |
| `indirect.bake.convergence` | f32 | 0,005 | 0 à 0,1 | part de luminance | p | r | — |
| `indirect.bake.max_bounces` | u16 | 32 | 1 à 1 024 | rebonds | p | r | — |
| `indirect.bake.memory_mib` | u32 | 64 | 1 à 16 384 | Mio | p, f | r | 16 / 32 / 64 / 128 / 1 024 |
| `indirect.bake.editor_budget_ms` | f32 | 4 | 0 à 1 000 | ms par image | u | i | — |
| `indirect.bake.on_cook` | bool | vrai | — | — | p | — (cuisine) | — |

Les échelles artistiques (diffus, spéculaire, force et rayon de l'occlusion) et les plafonds de
qualité par terme sont des champs de la zone `ImageZone` de `024`, pas des réglages globaux
(R-LI-4).

**Constantes gardées en dur, et pourquoi** :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| octets d'un texel de capture | 12 | format de données lu par la carte ; un autre format est une autre version du fichier, pas un réglage |
| côté d'une brique | 4 sondes | format des fichiers précalculés ; idem |
| forme des coefficients (ZH3 : 15 ; ordre 2 : 27) | fixe par codage | définition mathématique ; le choix du codage, lui, est un réglage |

## Ce que les autres designs fixent pour ces réglages

`369-niveaux-de-rendu` reprend la colonne de droite dans sa table commune (demande R-LI-8) ; une valeur
qu'il change s'écrit ici.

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
| **Lumière refaite toute seule** | appliquer la lumière cuite dès sa fin | oui | personne | oui | tout | spec 370 (issue 331) |

### Éditeur, filtres d'affichage de la vue

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Lumière indirecte montrée** | montrer ou cacher la lumière rebondie et ses étages de rayons | montrée | personne | oui | tout | spec 370 (issue 332) |
| **Assombrissement des creux** | montrer ou cacher l'ombre douce des creux, par méthode | montré | personne | oui | tout | spec 370 (issue 332) |

### Éditeur, préférences

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Taille de carte de lumière par défaut** | choisir la densité des sondes cuites par défaut | moyenne | projet | oui | tout | spec 370 (issue 333) |

### Projet, départ et fenêtre du jeu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Lumière indirecte cuite de la scène** | choisir qualité, rebonds et contraste | moyenne | scène | oui | tout | spec 370 (issue 338) |

### Rendu, lumière et image

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Lumière indirecte** | choisir la méthode : aucune, image, sondes ou rayons | sondes | projet, plateforme | oui | tout | spec 370, 022 (issue 341) |
| **Ombre douce des creux au départ** | allumer cette ombre dans une scène neuve | oui | projet | oui | tout | spec 370 (issue 341) |
| **Aperçu d'ombre dans le jeu** | montrer les ombres pas encore cuites | oui | projet | oui | tout | spec 370 (issue 341) |
| **Rayons de la lumière indirecte** | choisir nombre de rayons, longueur et finesse des sondes | selon le palier | projet, scène, plateforme | oui | tout | spec 370 (issue 341) |
| **Stabilité de la lumière indirecte** | choisir l'historique, le nettoyage du bruit et la vitesse de réaction | équilibrée | projet, scène, plateforme | oui | tout | spec 370 (issue 341) |
| **Surfaces gardées de la lumière indirecte** | choisir taille, nombre et cadence de mise à jour | auto | projet, plateforme | oui | tout | spec 370 (issue 341) |
| **Reflets calculés par la lumière indirecte** | choisir rugosité maximale, finesse et nettoyage | selon le palier | projet, scène, plateforme | oui | tout | spec 370 (issue 341) |
| **Lumière indirecte dans la brume et le verre** | choisir finesse et portée des sondes de volume | moyenne | projet, scène, plateforme | oui | tout | spec 370 (issue 341) |
| **Calculs de la lumière indirecte** | choisir file de calcul, regroupement et chemin matériel ou logiciel | auto | plateforme | oui | tout | spec 370 (issue 341) |
| **Lumière cuite, valeurs avancées** | choisir densité, volumes et mélange | livrées | projet | oui | tout | (issue 341) |

### Paliers de qualité et appareils

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Lumière indirecte par palier** | choisir méthode, sondes, rayons et finesse | par palier | projet, personne | oui | tout | spec 370, 022 (issue 342) |
| **Lumière indirecte du verre par palier** | choisir la grille et ses sondes | par palier | projet, personne | oui | tout | spec 370, 022 (issue 342) |
| **Réserve de surfaces par palier** | choisir taille, densité et part mise à jour | par palier | projet, personne | oui | tout | spec 370, 022 (issue 342) |
| **Ombre des creux par palier** | choisir méthode, rayon et essais | par palier | projet, personne | oui | tout | spec 370 (issue 342) |

### Terrain, eau et végétation

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Lumière des plantes** | choisir lumière à l'envers des feuilles et ombre douce | par palier | projet, personne | oui | tout | spec 370, 022 (issue 350) |

### Monde ouvert et chargement des scènes

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Éclairage propre à une scène ajoutée** | employer cette scène comme jeu de lumière | non | scène | oui | tout | spec 370 (issue 351) |

### Import et export

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Zone importante de lumière** | agrandir la zone et prévenir si elle manque | oui | projet | oui | tout | spec 370 (issue 360) |
