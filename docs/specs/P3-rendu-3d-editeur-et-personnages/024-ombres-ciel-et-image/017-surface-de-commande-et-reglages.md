# Ombres, ciel et image — 9. Surface de commande, réglages, constantes (partie 9/11)
Index : [Sommaire et validation](008-ombres-ciel-et-image-sommaire-et-validation.md)

## 9. Surface de commande (détail)

Règle : `docs/regles/09-tout-pilotable.md` (PIL-1 à PIL-13). Chaque action et chaque état est une commande
déclarée une fois, exposée au terminal, en outil MCP et dans le manuel UTCP (PIL-2). Résultats en JSON,
codes d'erreur stables. Les commandes s'appliquent au point de service (PIL-10) : aucun client, aucun coût.
Une commande d'écriture d'état du monde (heure, météo) passe par une commande datée du pas (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`),
pour le rejeu et le réseau. Colonne « Dév. » : présente seulement dans les builds de développement et
l'éditeur (DEC-113).

### 9.1 Ombres (`shadows.*`)

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Dév. | Événements émis |
|---------------------|-----------|----------|-------|:---:|:---:|-----------------|
| `shadows.status` | `view?` | `ShadowsStatus` : budget (modèle, mesure, mémoire), comptes par barreau, tranches par vue (taille, densité atteinte), occupation de l'atlas, passes de la dernière image | lecture | non | non | — |
| `shadows.lights.list` | `filter?` (`degraded`, `rung`, `view`) | `LightShadowState` par lumière : rang, barreau, fondu, taille, période, octets, raison | lecture | non | non | — |
| `shadows.light.get` | `light` | `LightShadowState` | lecture | non | non | — |
| `shadows.budget.status` | — | ms visées et mesurées, modèle par barreau, mémoire comptée, dernières descentes et remontées | lecture | non | non | — |
| `shadows.cache.freeze` | `frozen: bool` | état | fige le cache pour l'inspecter : rien n'est redessiné | non | oui | `shadows.cache_frozen` |
| `shadows.cache.invalidate` | `scope` (`all`, `light`, `region`), `dry_run?` | cases et carreaux marqués | marque à refaire | non (se refait seul) | non | `shadows.invalidated` |
| `shadows.debug.view` | `view`, `mode` : `off`, `cascades`, `rungs`, `atlas`, `tiles_dirty`, `texel_density`, `contact`, `transmittance`, `penumbra` | mode posé | remplace la couleur de vue par la vue de diagnostic | non | oui | — |
| `shadows.atlas.dump` | `path` | octets écrits | écrit l'atlas en image (outil), hors de l'image | non | oui | `shadows.atlas_dumped` |

Événements sans commande : `shadows.light_degraded`, `shadows.light_restored`, `shadows.absent`,
`shadows.rung_blocked`.

### 9.2 Ciel, astres, nuages (`sky.*`)

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Dév. | Événements émis |
|---------------------|-----------|----------|-------|:---:|:---:|-----------------|
| `sky.status` | `view?` | versions (milieu, soleil, altitude), tables vivantes et paliers, dernière recompilation, capture (état, âge), couches, coût par passe | lecture | non | non | — |
| `sky.time.get` | — | date, heure, lieu, échelle, mode, directions du soleil et de la lune | lecture | non | non | — |
| `sky.time.set` | `utc?`, `latitude_deg?`, `longitude_deg?`, `time_scale?`, `mode?` | état posé, pas d'effet | commande datée du pas | non | non | `sky.time_changed` |
| `sky.sun.set` | `direction` ou `azimuth_deg`, `elevation_deg` | direction posée | passe en mode `manual` | non | non | `sky.time_changed` |
| `sky.medium.get` | — | `SkyMedium` effectif et sa version | lecture | non | non | — |
| `sky.medium.set` | champs de `SkyMedium`, ou `preset` | version neuve | écrit le milieu (transaction) | non | non | `sky.medium_changed` |
| `sky.cloud_layer.list` | — | couches, refus | lecture | non | non | — |
| `sky.cloud_layer.set` | `layer`, champs | couche posée | écrit (transaction) | non | non | `sky.cloud_layer_changed`, `sky.cloud_layer_refused` |
| `sky.ambient.capture` | — | ticket | force une capture de la lumière du ciel, répartie | non | non | `sky.ambient_captured` |
| `sky.debug.view` | `view`, `mode` : `off`, `transmittance`, `sky_view_table`, `far_veil`, `near_veil`, `clouds_only`, `cloud_shadow`, `light_grid`, `history_reject` | mode posé | vue de diagnostic | non | oui | — |

### 9.3 Météo (`weather.*`)

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Dév. | Événements émis |
|---------------------|-----------|----------|-------|:---:|:---:|-----------------|
| `weather.status` | — | tuiles actives, cellules, pas, piste endormie ou non, dernière tuile changée, octets envoyés | lecture | non | non | — |
| `weather.tile.get` | `at` (position du monde) | `WeatherTile` décodée | lecture | non | non | — |
| `weather.cells.list` | `near?` | cellules : sorte, centre, rayon, âge, intensité | lecture | non | non | — |
| `weather.cell.spawn` | `kind`, `centre`, `radius_m`, `life_s`, `seed?` | entité | commande datée du pas | non | non | `weather.cell_born` |
| `weather.cell.remove` | `cell` | — | retire la cellule (transaction) | **oui** (annulable) | non | `weather.cell_died` |
| `weather.climate.set` | champs de `WeatherClimate` | — | écrit le climat (transaction) | non | non | `weather.climate_changed` |
| `weather.region.set` | `region`, champs | — | écrit une région (transaction) | non | non | — |
| `weather.force` | `area` (cercle ou boîte), `overrides`, `duration_s` | ticket | impose un temps sur une zone (pluie, ciel clair), commande datée | non | non | `weather.forced` |
| `weather.ground.set` | `area`, `wetness?`, `standing_water?` | tuiles touchées | pose l'humidité (essai, mise en scène) | non | non | `weather.tile_changed` |
| `weather.lightning.strike` | `at`, `energy?` | événement | déclenche un éclair, commande datée | non | non | `weather.lightning` |
| `weather.debug.view` | `view`, `mode` : `off`, `coverage`, `rain`, `wind`, `wetness`, `standing_water`, `top_down`, `tiles` | mode posé | vue de diagnostic | non | oui | — |

### 9.4 Brouillard et transparence (`fog.*`, `transparency.*`)

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Dév. | Événements émis |
|---------------------|-----------|----------|-------|:---:|:---:|-----------------|
| `fog.status` | `view?` | grille, portée, gel (convergé, depuis quand), colonnes sales de la dernière image, volumes locaux visibles, coût | lecture | non | non | — |
| `fog.wake` | `view?` | — | réveille un volume figé (essais) | non | non | `fog.woken` |
| `transparency.status` | `view?` | méthode voulue et effective, raison d'un refus, instances transparentes de la scène et visibles (relues), coût par passe | lecture | non | non | — |
| `transparency.methods.list` | — | par méthode : disponible ou bloquée, et pourquoi | lecture | non | non | — |
| `transparency.debug.view` | `view`, `mode` : `off`, `layer`, `transmittance`, `overdraw`, `velocity`, `layers_used` | mode posé | vue de diagnostic | non | oui | — |

### 9.5 Image finale et effets de caméra

DEC-360 : le domaine `camera.*` appartient au module de jeu de `029` ; les commandes et réglages
d'objectif, d'obturateur, de flou, de grain, de vignette, de franges et d'éclats de ce design vivent sous
`camera_effects.*`, le nom du module `camera_effects`.

#### Domaines `image.*` et `camera_effects.*`

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Dév. | Événements émis |
|---------------------|-----------|----------|-------|:---:|:---:|-----------------|
| `image.status` | `view?` | mode d'exposition, VE cible et lissées (dernière relue), pose (posée ou non, depuis), courbe, crête reçue, version de la table, niveaux du bloom, coût par passe | lecture | non | non | — |
| `image.exposure.measured` | `view?` | dernière exposition relue en différé, avec son numéro d'image | lecture | non | non | — |
| `image.exposure.set` | `mode` (`auto`, `manual`), `ev100?`, `compensation_ev?` | état | écrit les réglages de l'exposition | non | non | `image.exposure_changed` |
| `image.grading.set` | champs de `ImageGrading` | version | écrit l'étalonnage (transaction) | non | non | `image.grading_changed` |
| `image.capture` | `view`, `stage` (`before_finish`, `after_exposure`, `after_bloom`, `final`), `path` | ticket | écrit l'image d'une étape en fichier linéaire, hors de l'image | non | non | `image.captured` |
| `image.debug.view` | `view`, `mode` : `off`, `histogram`, `ev_map`, `bloom_only`, `clipped`, `false_colour_ev` | mode posé | vue de diagnostic | non | oui | — |
| `image.zone.list` | `view?` | zones qui touchent la caméra de la vue, poids et fondu de chacune, version du résultat | lecture | non | non | — |
| `image.zone.explain` | `view?` ou `point` (coordonnées du monde), `field?` | par champ : valeur effective, valeur de la scène, zones qui ont joué (priorité, poids, fondu), caméra | lecture | non | non | — |
| `image.effects.list` | `view?` | pile d'effets : ancre, ordre, poids, état (prêt, sauté et raison), temps de carte de la dernière image relue | lecture | non | non | — |
| `image.effects.set` | `target` (scène ou caméra), champs de `ImageEffectStack` | version | écrit la pile (transaction) ; une variante manquante est demandée à la porte de chargement de `013`, jamais compilée en jeu | non | non | `image.effects_changed`, `image.effect_skipped` |
| `camera_effects.lens.set` | `camera`, champs de `CameraLens` | — | écrit la caméra (transaction) | non | non | — |
| `camera_effects.status` | `view?` | effets actifs, ordre (B7), coût | lecture | non | non | — |

**Lecture des réglages.** Tous les réglages des tables ci-dessous se lisent et s'écrivent par
`settings.get`, `settings.set`, `settings.list` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`), avec l'origine de la valeur effective
(REG-5) et la réponse « masquée par » quand une source plus forte l'emporte (REG-14).

**Une session au terminal** (forme) :

```text
t3dd shadows.status --view main
t3dd shadows.lights.list --filter degraded
t3dd settings.set shadows.budget.gpu_ms 1.2 --scope platform
t3dd sky.time.set --utc 2026-06-21T19:40:00Z --latitude-deg 25.77 --longitude-deg -80.19
t3dd weather.force --area "circle(1200,-340,800)" --overrides "rain=12,coverage0=0.9" --duration-s 600
t3dd weather.tile.get --at 1200,-340
t3dd image.capture --view main --stage before_finish --path captures/avant.exr
t3dd transparency.methods.list
```

## Réglages

Règle : `docs/regles/10-tout-reglable.md`. Colonne « Valeur par niveau » : `minimal / bas / moyen / haut /
sans plafond` (T-RND-40 : niveaux de 0 « mini » à 4 « sans plafond » ; les noms sont ceux que choisira
`niveaux-de-rendu` ; DEC-348 : cinq niveaux dans toutes les specs, `032` s'aligne). « À mesurer » : défaut provisoire, fixé par le banc nommé (REG-3). Portées : `m`
moteur, `n` niveau, `p` projet, `pf` plateforme, `s` scène, `u` utilisateur. Prise d'effet : `i` immédiat
(frontière d'image), `r` rechargement (reconstruction de la contribution hors de l'image, aucune image
perdue).

### Ombres

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Effet | Valeur par niveau |
|---------|------|--------------------------|--------|-------|--------|:---:|-------------------|
| `shadows.enabled` | bool | vrai (brief) | — | — | m, p, s | i | — |
| `shadows.budget.gpu_ms` | f32 | à mesurer `B-oci-12` | 0,1 à 20 | ms | n, p, pf, u | i | 0,5 / 0,8 / 1,2 / 2,0 / 4,0 |
| `shadows.budget.memory_mib` | u32 | calcul §6.2 | 8 à 4 096 | Mio | n, p, pf | r | 16 / 64 / 80 / 192 / 384 |
| `shadows.budget.window_images` | u32 | 30, comme une seconde à 30 Hz ; à mesurer | 4 à 600 | images | m | i | — |
| `shadows.budget.climb_margin` | f32 | 0,15, inférence | 0 à 0,9 | part | m | i | — |
| `shadows.rank.camera_step_m` | f32 | 0,5, inférence | 0 à 100 | m | m | i | — |
| `shadows.method.blend_images` | u32 | 8, à mesurer `B-oci-15` | 0 à 120 | images | m, p | i | — |
| `shadows.method.distance_hysteresis` | f32 | 0,1, inférence | 0 à 0,5 | part | m | i | — |
| `shadows.sun.cascades.count` | u8 | à mesurer `B-oci-2` | 1 à 8 | — | n, p, s | r | 1 / 2 / 3 / 4 / 6 |
| `shadows.sun.near_m` | f32 | 0,1, inférence | 0,01 à 10 | m | p, s | i | — |
| `shadows.sun.distance_m` | f32 | à mesurer `B-oci-2` | 10 à 5 000 | m | n, p, s | i | 60 / 120 / 200 / 300 / 600 |
| `shadows.sun.centering` | enum `slice`, `camera` | `slice`, à mesurer `B-oci-2` (§3.13) | — | — | n, p | r | — |
| `shadows.sun.split_blend` | f32 | 0,8, à mesurer (PSSM) | 0 à 1 | — | n, p, s | i | — |
| `shadows.sun.texels_per_pixel` | f32 | à mesurer `B-oci-2` (DEC-326 Q-3) | 0,1 à 8 | texels par pixel | n, p, pf | i | 0,5 / 0,75 / 1,0 / 1,25 / 2,0 |
| `shadows.sun.resolution.min` | u32 | 256 | 64 à 8 192 | texels | n | r | 256 / 256 / 512 / 512 / 1 024 |
| `shadows.sun.resolution.max` | u32 | budget | 256 à 16 384 | texels | n | r | 1 024 / 2 048 / 2 048 / 4 096 / 8 192 |
| `shadows.sun.caster_reach_m` | f32 | 500, calcul §3.13 | 10 à 10 000 | m | p, s | r | — |
| `shadows.sun.depth_format` | enum `d16`, `d32f` | `d16` | — | — | n, p | r | d16 / d16 / d16 / d16 / d32f |
| `shadows.sun.fade_fraction` | f32 | 0,1, inférence | 0 à 0,5 | part | p, s | i | — |
| `shadows.sun.tile_texels` | u32 | 256 | 64 à 1 024 | texels | m | r | — |
| `shadows.sun.dynamic_tile_share` | f32 | 0,25, inférence | 0 à 1 | part | n, p | r | — |
| `shadows.sun.direction_step_deg` | f32 | 0,05, à mesurer `B-oci-2` (T-RND-34) | 0,001 à 2 | ° | n, p, s | i | 0,2 / 0,1 / 0,05 / 0,05 / 0,02 |
| `shadows.sun.far.enabled` | bool | vrai sauf `minimal` | — | — | n, p, s | r | non / oui / oui / oui / oui |
| `shadows.sun.far.distance_m` | f32 | à mesurer | 100 à 50 000 | m | n, p, s | i | — / 1 000 / 2 000 / 3 000 / 6 000 |
| `shadows.sun.far.resolution` | u32 | à mesurer | 256 à 8 192 | texels | n | r | — / 1 024 / 2 048 / 2 048 / 4 096 |
| `shadows.sun.far.refresh_images` | u32 | 16, ordre de grandeur publié ; à mesurer | 1 à 256 | images | m, p | i | — |
| `shadows.cache.enabled` | bool | **vrai** | — | — | m, p | i | — |
| `shadows.cache.still_after_images` | u32 | 60, à mesurer | 1 à 6 000 | images | m, p | i | — |
| `shadows.region.full_redraw_share` | f32 | 0,5, inférence | 0,05 à 1 | part | m | i | — |
| `shadows.atlas.size` | u32 | calcul §6.2 | 512 à 16 384 | texels | n, p, pf | r | 2 048 / 4 096 / 4 096 / 8 192 / 8 192 |
| `shadows.atlas.depth_format` | enum `d16`, `d32f` | `d16` | — | — | n, p | r | d16 / d16 / d16 / d16 / d32f |
| `shadows.atlas.min_tile` | u32 | 32 | 16 à 512 | texels | m | r | — |
| `shadows.atlas.max_tile` | u32 | 2 048 | 64 à 8 192 | texels | n | r | 512 / 1 024 / 1 024 / 2 048 / 4 096 |
| `shadows.atlas.texels_per_pixel` | f32 | 1,0, à mesurer | 0,1 à 8 | texels par pixel | n, p | i | 0,5 / 0,75 / 1,0 / 1,0 / 1,5 |
| `shadows.atlas.spot_margin_deg` | f32 | 2 | 0 à 20 | ° | m | i | — |
| `shadows.atlas.border_texels` | u8 | 2 (leçon D-3 de Trillion3D) | 0 à 8 | texels | m | r | — |
| `shadows.atlas.redraw_tiles_max` | u32 | à mesurer `bench/ombres-foule` | 1 à 1 024 | cases par image | n, p | i | 4 / 8 / 16 / 32 / 64 |
| `shadows.atlas.resize_hysteresis_images` | u32 | 30, inférence | 0 à 600 | images | m | i | — |
| `shadows.atlas.expire_images` | u32 | 600, inférence | 1 à 100 000 | images | m | i | — |
| `shadows.lights.max_shadowed` | u32 | à mesurer | 1 à 100 000 | lumières | n, p | i | 16 / 32 / 64 / 128 / 512 |
| `shadows.filter.taps` | u8 | à mesurer `B-oci-3` | 1 à 64 | prises | n, p | r | 1 / 4 / 8 / 16 / 32 |
| `shadows.filter.penumbra_m` | f32 | 0,03, à mesurer `B-oci-3` | 0 à 2 | m | n, p, s | i | — |
| `shadows.bias.depth_m` | f32 | 0,02 (Trillion3D D-2) | 0 à 1 | m | p, s | i | — |
| `shadows.bias.slope` | f32 | 0,08 (Trillion3D D-2 : 8 cm par unité de pente) | 0 à 2 | m | p, s | i | — |
| `shadows.bias.max_m` | f32 | 0,5 (Trillion3D D-2) | 0 à 5 | m | p, s | i | — |
| `shadows.bias.normal_offset_texels` | f32 | 1,5 (Trillion3D D-2) | 0 à 8 | texels | p, s | i | — |
| `shadows.bias.receiver_plane` | bool | vrai (`030` R-TV-4 (8), leçon D-13 de Trillion3D) | — | — | p, s | i | — |
| `shadows.contact.enabled` | bool | vrai | — | — | n, p | r | oui partout |
| `shadows.contact.max_lights` | u8 | à mesurer `B-oci-3` | 0 à 64 | lumières | n, p | r | 1 / 2 / 4 / 8 / 16 |
| `shadows.contact.steps` | u8 | à mesurer | 4 à 64 | pas | n | r | 8 / 12 / 16 / 24 / 32 |
| `shadows.contact.thickness_m` | f32 | 0,05, à mesurer | 0,001 à 1 | m | p | i | — |
| `shadows.contact.distance_m` | f32 | 50, inférence | 1 à 1 000 | m | n, p | i | — |
| `shadows.translucent.enabled` | bool | vrai dès `moyen` | — | — | n, p | r | non / non / oui / oui / oui |
| `shadows.translucent.resolution_share` | f32 | 0,5 | 0,125 à 1 | part | n | r | — |
| `shadows.simplified_lod_bias` | i8 | 2 | 0 à 8 | niveaux | p | r | — |
| `shadows.views.share_distance_m` | f32 | 0,2 (DEC-331) | 0 à 10 | m | m | i | — |
| `shadows.views.share_angle_deg` | f32 | 30 | 0 à 180 | ° | m | i | — |

### Ciel, nuages

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Effet | Valeur par niveau |
|---------|------|--------------------------|--------|-------|--------|:---:|-------------------|
| `sky.enabled` | bool | vrai | — | — | m, p, s | i | — |
| `sky.mode` | enum `dynamic`, `baked` | `dynamic` | — | — | p, s | r | — |
| `sky.medium.mie_phase` | enum `henyey_greenstein`, `table` | `henyey_greenstein` | — | — | n, p, s | r | hg / hg / hg / table / table |
| `sky.tables.transmittance_size` | [u16; 2] | 256 × 64 (Hillaire 2020) | 32 à 1 024 | texels | n | r | 128×32 / 256×64 / 256×64 / 256×64 / 512×128 |
| `sky.tables.multiscatter_size` | u16 | 32 (Hillaire 2020) | 8 à 128 | texels | n | r | — |
| `sky.tables.sky_view_size` | [u16; 2] | 256 × 128 (§3.25) | 64 à 1 024 | texels | n | r | 192×96 / 256×128 / 256×128 / 256×128 / 512×256 |
| `sky.tables.sky_view_mode` | enum `auto`, `sun_relative`, `world` | `auto` : `sun_relative` avec une seule lumière d'atmosphère levée, `world` sinon (§3.25) | — | — | p | r | — |
| `sky.tables.samples` | [u8; 2] | min et max par rayon, à mesurer `B-oci-5` | 2 à 256 | échantillons | n | r | 4–16 / 4–32 / 8–32 / 8–64 / 16–128 |
| `sky.aerial.size` | [u16; 3] | 64 × 32 × 32 (§3.26) | 8 à 256 | texels | n | r | 32×16×16 / 64×32×32 / 64×32×32 / 64×32×32 / 128×64×64 |
| `sky.aerial.max_distance_m` | f32 | 200 000, inférence | 100 à 10⁷ | m | p, s | i | — |
| `sky.recompute.sun_step_deg` | f32 | 0,1, à mesurer `B-oci-5` (DEC-294 (3)) | 0,001 à 5 | ° | n, p | i | 0,5 / 0,2 / 0,1 / 0,1 / 0,05 |
| `sky.recompute.altitude_step_m` | f32 | 50, à mesurer | 1 à 10 000 | m | n, p | i | — |
| `sky.recompute.haze_step` | f32 | 0,02 | 0,001 à 1 | — | m | i | — |
| `sky.space.blend_m` | f32 | 5 000 | 0 à 100 000 | m | m | i | — |
| `sky.views.max_altitude_buckets` | u8 | 4 | 1 à 16 | — | m | r | — |
| `sky.lights.max` | u8 | 2 (en plus du soleil et de la lune) | 0 à 8 | — | p | r | — |
| `sky.sun.angular_diameter_deg` | f32 | 0,533 (astronomie) | 0 à 30 | ° | s | i | — |
| `sky.moon.enabled`, `sky.stars.enabled`, `sky.milky_way.enabled` | bool | vrai | — | — | n, p, s | i | non pour Voie lactée en `minimal` |
| `sky.moon.angular_diameter_deg` | f32 | 0,518 (astronomie) | 0 à 30 | ° | s | i | — |
| `sky.stars.count` | u32 | 9 000, inférence (étoiles visibles à l'œil nu, ordre de grandeur) | 0 à 10⁶ | — | n, p | r | 2 000 / 5 000 / 9 000 / 9 000 / 50 000 |
| `sky.ambient.capture_size` | u16 | à mesurer | 16 à 1 024 | texels | n | r | 64 / 64 / 128 / 128 / 256 |
| `sky.ambient.threshold` | f32 | 0,02, à mesurer `B-oci-5` | 0 à 1 | part de luminance | n, p | i | — |
| `sky.light.spread_images` | u8 | 6 (DEC-331) | 1 à 64 | images | n, p | i | — |
| `sky.ambient.blend_images` | u8 | 8 | 0 à 120 | images | m, p | i | — |
| `sky.ambient.lower_hemisphere` | enum `ground_albedo`, `black` | `ground_albedo` | — | — | p, s | i | — |
| `sky.rainbow.enabled` | bool | niveaux hauts dès P3 (DEC-348) | — | — | n, p, s | r | non / non / non / oui / oui |
| `sky.clouds.max_layers` | u8 | 4 | 0 à 8 | couches | n, p | r | 1 / 2 / 2 / 4 / 4 |
| `sky.clouds.coverage_detail_m` | f32 | 8 000 | 500 à 100 000 | m | p, s | i | — |
| `sky.clouds.trace.scale` | f32 | ½ | ¼ à 1 | part de la définition | n, p | r | ¼ / ½ / ½ / ½ / 1 |
| `sky.clouds.trace.pixel_share` | f32 | ¼ | 1/16 à 1 | part des pixels par image | n, p | r | 1/16 / 1/8 / ¼ / ¼ / ½ |
| `sky.clouds.steps.max` | u16 | à mesurer `B-oci-7` | 8 à 1 024 | pas | n | r | 48 / 64 / 96 / 128 / 256 |
| `sky.clouds.transmittance_cutoff` | f32 | 0,01 | 0,0001 à 0,2 | — | n | i | — |
| `sky.clouds.octaves` | u8 | à mesurer | 0 à 4 | — | n | r | 0 / 1 / 1 / 2 / 3 |
| `sky.clouds.light.marched_samples` | u8 | 2 ; à mesurer `B-oci-7` | 0 à 16 | — | n | r | 1 / 2 / 2 / 2 / 4 |
| `sky.clouds.light_grid.size` | [u16; 3] | 256 × 256 × 16 | 32 à 1 024 | texels | n | r | 128×128×16 / 128×128×16 / 256×256×16 / 256×256×16 / 256×256×32 |
| `sky.clouds.light_grid.extent_m` | f32 | 32 000 | 1 000 à 500 000 | m | p | r | — |
| `sky.clouds.light_grid.spread_images` | u8 | 8 ; à mesurer `B-oci-7` | 1 à 64 | images | n | i | — |
| `sky.clouds.far.start_m` | f32 | 20 000, à mesurer | 1 000 à 10⁶ | m | n, p | i | 5 000 / 10 000 / 20 000 / 20 000 / 40 000 |
| `sky.clouds.far.blend_m` | f32 | 2 000 | 0 à 50 000 | m | m | i | — |
| `sky.clouds.far.refresh_images` | u8 | 16 ; à mesurer `B-oci-7` | 1 à 128 | images | n | i | — |
| `sky.clouds.history.max_speed_px` | f32 | 4, à mesurer `B-oci-7` | 0,5 à 64 | px par image | n, p | i | — |
| `sky.clouds.history.full_trace_share` | f32 | 0,25 | 0 à 1 | part | n | i | — |
| `sky.clouds.capture.steps` | u16 | 32 | 4 à 256 | pas | n | r | — |

### Météo

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Effet | Valeur par niveau |
|---------|------|--------------------------|--------|-------|--------|:---:|-------------------|
| `weather.enabled` | bool | vrai | — | — | m, p, s | i | — |
| `weather.tile_m` | f32 | 500, inférence (une averse de quelques kilomètres couvre plusieurs tuiles) | 50 à 10 000 | m | p | r | — |
| `weather.step_s` | f32 | 1 | 0,1 à 60 | s de temps du monde | p | r | — |
| `weather.window_tiles` | u16 | 64 | 8 à 512 | tuiles | n, p | r | 32 / 64 / 64 / 64 / 128 |
| `weather.tiles.max_active` | u32 | 16 384 | 64 à 10⁶ | tuiles | p | r | — |
| `weather.wet.saturated_film_mm` | f32 | 0,47 (FHWA-RD-87-105, 1988, figure 27 ; [W16]) | 0,01 à 10 | mm | p, s | i | — |
| `weather.wet.dry_threshold_mm` | f32 | 0,05 (FHWA-RD-87-105 ; [W16]) | 0,001 à 1 | mm | p, s | i | — |
| `weather.runoff_minutes` | f32 | 5 (FHWA-RD-87-105, conclusion 6) | 0 à 60 | min | p, s | i | — |
| `weather.dry.mean_minutes` | f32 | 31,6 (FHWA-RD-87-105, tableau 24) | 1 à 600 | min | p, s | i | — |
| `weather.dry.factors` | table de huit écarts | soleil −17,2 / +11,6 ; vent −11,6 / +11,6 ; humidité −4,5 / +6,1 ; température −3,0 / +3,7 (FHWA-RD-87-105, tableau 24) | −120 à 120 | min | p, s | i | — |
| `weather.dry.min_minutes` | f32 | 3 (FHWA-RD-87-105) | 0 à 60 | min | p, s | i | — |
| `weather.puddle.evaporation_mm_h` | f32 | 0,61 (FHWA-RD-87-105, figure 27) | 0 à 10 | mm/h | p, s | i | — |
| `weather.puddle.full_mm` | f32 | 3 : dix fois le film de Gallaway sous pluie modérée ([W17]), réglage d'auteur | 0,1 à 100 | mm | p, s | i | — |
| `weather.snow.enabled` | bool | vrai (DEC-351) | — | — | p, s | i | — |
| `weather.snow.density_kg_m3` | f32 | 140 (Senese et coll. 2014 ; [W21]) | 30 à 600 | kg/m³ | p, s | i | — |
| `weather.snow.melt_mm_per_day_c` | f32 | 4,2 (de Quervain 1979, cité par Braithwaite 2008 ; plage de Hock 2003 ; [W22]) | 0 à 20 | mm d⁻¹ °C⁻¹ | p, s | i | — |
| `weather.snow.melt_threshold_c` | f32 | 0 (Hock 2003 ; [W22]) | −10 à 10 | °C | p, s | i | — |
| `weather.snow.full_cover_m` | f32 | 0,05, inférence : épaisseur où le sol ne se voit plus, réglée sur la mire `snow-cover` | 0,001 à 1 | m | p, s | i | — |
| `weather.vortex.max_per_tile` | u8 | 4, inférence | 0 à 16 | — | p | i | — |
| `weather.calm_mps` | f32 | 0,3 (force 0 de l'échelle de Beaufort, OMM) | 0 à 5 | m/s | p | i | — |
| `weather.rain_fog.coefficient_per_km` | f32 | 0,25 (Atlas 1953 ; [W18]) | 0 à 5 | km⁻¹ | p, s | i | — |
| `weather.rain_fog.exponent` | f32 | 0,63 (Atlas 1953 ; [W18]) | 0,1 à 1,5 | — | p, s | i | — |
| `weather.occlusion.extent_m` | f32 | 128 | 16 à 2 048 | m | n, p | r | 64 / 96 / 128 / 128 / 256 |
| `weather.occlusion.resolution` | u32 | 1 024 | 128 à 8 192 | texels | n | r | 256 / 512 / 1 024 / 1 024 / 2 048 |
| `weather.ripples.enabled` | bool | vrai dès `bas` | — | — | n, p | r | non / oui / oui / oui / oui |
| `weather.lightning.flash_ms` | f32 | 200, inférence | 10 à 2 000 | ms | p, s | i | — |

### Brouillard, transparence

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Effet | Valeur par niveau |
|---------|------|--------------------------|--------|-------|--------|:---:|-------------------|
| `fog.volume.enabled` | bool | niveaux moyen et plus (§3.2) | — | — | n, p, s | r | non / non / oui / oui / oui |
| `fog.volume.grid` | [u16; 3] | §3.48 | 16 à 512 | cellules | n, p | r | — / — / 128×72×48 / 160×90×64 / 240×135×128 |
| `fog.volume.far_m` | f32 | §3.48 | 8 à 2 000 | m | n, p, s | r | — / — / 96 / 128 / 200 |
| `fog.volume.slice_law` | enum `auto`, `logarithmic`, `linear_blend` | `auto` : règle géométrique, la profondeur d'un froxel égale sa largeur à sa distance (tranches logarithmiques), ce que donne la grille du niveau ; à vérifier par le lot L14 au banc `B-oci-8` | — | — | n, p | r | — |
| `fog.volume.history_weight` | f32 | 0,9 en mouvement, à mesurer | 0 à 0,99 | — | n, p | i | — |
| `fog.volume.freeze_after_images` | u32 | 32, à mesurer | 1 à 1 000 | images | m, p | i | — |
| `fog.volume.octaves` | u8 | à mesurer | 0 à 3 | — | n | r | — / — / 0 / 1 / 2 |
| `fog.local.max_per_column` | u8 | 32 | 1 à 255 | volumes | n | r | — |
| `transparency.method` | enum `auto`, `tile_exact`, `weighted`, `sorted` | `auto` | — | — | n, p, pf | r | — |
| `transparency.tile_exact.layers` | u8 | 4, à mesurer `B-oci-9` | 2 à 8 | couches | n, pf | r | 2 / 4 / 4 / 4 / 8 |
| `transparency.weighted.near_scale_m`, `.far_scale_m` | f32 | 5 et 200 : fonction de poids générique, équation 7 de McGuire et Bavoil (JCGT 2(2), 2013, https://jcgt.org/published/0002/02/09/), réglée pour 0,1 ≤ \|z\| ≤ 500 en demi-flottants ; [W19] | 0,01 à 10 000 | m | p | i | — |
| `transparency.sort.triangles` | bool | faux | — | — | p | r | — |
| `transparency.effects.prefer_weighted` | bool | faux, à mesurer `B-oci-9` | — | — | p, pf | r | — |
| `transparency.velocity_alpha_min` | f32 | 0,5 | 0 à 1 | — | p | i | — |
| `transparency.refraction.copy_scale` | f32 | ½ | ¼ à 1 | part | n | r | ¼ / ½ / ½ / ½ / 1 |

### Image finale, effets de caméra

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Effet | Valeur par niveau |
|---------|------|--------------------------|--------|-------|--------|:---:|-------------------|
| `image.exposure.mode` | enum `auto`, `manual` | `auto` (DEC-163) | — | — | p, s, u | i | — |
| `image.exposure.manual_ev100` | f32 | 12 | −10 à 30 | VE | s | i | — |
| `image.exposure.compensation_ev` | f32 | 0 | −10 à 10 | VE | p, s, u | i | — |
| `image.exposure.bins` | u16 | à mesurer `B-oci-4` | 16 à 256 | cases | n | r | 64 / 64 / 128 / 128 / 128 |
| `image.exposure.ev_min`, `.ev_max` | f32 | −12, +24 | −20 à 40 | VE | p | i | — |
| `image.exposure.low_percent`, `.high_percent` | f32 | à mesurer `B-oci-4` | 0 à 1 | part | p | i | — |
| `image.exposure.key_curve` | [f32; 16] | identité, à mesurer | −10 à 10 | VE | p, s | i | — |
| `image.exposure.fast_time_s` | f32 | 0,4, à mesurer | 0,01 à 60 | s | p | i | — |
| `image.exposure.slow_time_s` | f32 | 60, à mesurer | 1 à 3 600 | s | p | i | — |
| `image.exposure.slow_share` | f32 | 0,2, à mesurer | 0 à 1 | part | p | i | — |
| `image.exposure.prior_weight` | f32 | 0 (éteint), à mesurer | 0 à 1 | — | n, p | i | — |
| `image.exposure.clip` | f32 | 32 256 (Trillion3D D-33) | 1 000 à 65 504 | — | m | i | — |
| `image.exposure.settle_jump_ev`, `.settle_ev` | f32 | 12 ; 0,05 | 0,1 à 40 ; 0,001 à 1 | VE | m | i | — |
| `image.local_exposure.enabled` | bool | faux (§3.62) | — | — | n, p | r | — |
| `image.bloom.enabled` | bool | vrai (DEC-163) | — | — | p, s, u | r | — |
| `image.bloom.levels` | u8 | à mesurer `B-oci-10` | 2 à 10 | niveaux | n | r | 4 / 5 / 6 / 6 / 7 |
| `image.bloom.level_weights` | [f32; 10] | égaux, normalisés | 0 à 1, somme 1 | — | p | i | — |
| `image.bloom.intensity` | f32 | 0,04, à mesurer `B-oci-10` | 0 à 1 | part | p, s, u | i | — |
| `image.grading.lut_size` | u8 | 33 | 16 à 65 | côtés | n | r | 17 / 33 / 33 / 33 / 65 |
| `present.final.tone_curve` (réglage de `present`, `014` §3.20) | enum : ce design ajoute la valeur `peak_adaptive` | `neutral` jusqu'au banc `B-oci-10` (DEC-348) | — | — | p, u | i | — |
| `image.output.channel_mix` | f32 | 0,2, à mesurer | 0 à 1 | — | p | i | — |
| `image.dither.enabled` | bool | vrai | — | — | p | i | — |
| `image.zone.enabled` | bool | vrai (coût nul sans zone) | — | — | p, s | i | — |
| `image.zone.max_active` | u8 | 16 ; règle : au-delà, la zone de plus basse priorité est laissée et dite dans `image.status` | 1 à 64 | zones par vue | p | i | — |
| `image.zone.grading_step` | f32 | 0,002, à mesurer `B-oci-16` (plus petit écart d'étalonnage qui refait la table sans saut visible) | 0 à 0,1 | part | p | i | — |
| `image.effects.enabled` | bool | vrai (ancres vides sans coût) | — | — | p, u | r | — |
| `image.effects.budget_ms` | f32 | 1,0, à mesurer | 0,05 à 50 | ms de carte | p, pf | i | 0,25 / 0,5 / 1 / 2 / 8 |
| `camera_effects.panini.d` | f32 | 0 (éteint) | 0 à 1 | — | p, s, u | i | — |
| `camera_effects.panini.fit` | f32 | 1 (remplit l'écran sans bord noir) | 0 à 1 | — | p, s, u | i | — |
| `camera_effects.motion_blur.enabled` | bool | faux (DEC-163) | — | — | p, s, u | r | — |
| `camera_effects.motion_blur.samples` | u8 | à mesurer | 4 à 64 | — | n | r | — / 8 / 8 / 12 / 16 |
| `camera_effects.motion_blur.max_screen_share` | f32 | 0,05 | 0 à 0,25 | part | p | i | — |
| `camera_effects.shutter_angle_deg` | f32 | 180 | 1 à 360 | ° | p, s | i | — |
| `camera_effects.dof.enabled` | bool | faux (DEC-163) | — | — | p, s, u | r | — |
| `camera_effects.dof.scatter` | bool | niveaux haut et plus | — | — | n | r | non / non / non / oui / oui |
| `camera_effects.dof.bench_order` | enum `after`, `before` | `after` (DEC-331) ; `before` dans un build de développement | — | — | m | r | — |
| `camera_effects.grain.enabled`, `camera_effects.flare.enabled` | bool | faux (DEC-163) | — | — | p, s, u | r | — |
| `camera_effects.vignette.strength`, `camera_effects.fringe.strength` | f32 | 0 (éteints) | 0 à 1 | — | p, s, u | i | — |

**L'essai des descriptions (EX-18, `CL-12`).** `every_setting_description_matches_its_effect` lit chaque
description et vérifie, pour les booléens et les choix, que la description dit la valeur par défaut
effective. Aucune aide ne doit dire l'inverse du code (`IMG-R15`).

### Constantes gardées en dur

| Constante | Valeur | Raison |
|-----------|--------|--------|
| taille de `ShadowRecord` | 32 octets | invariant de structure partagé avec le shader (empreinte vérifiée) |
| taille de `ExposureState` | 16 octets | format du contrat de `032` |
| taille de `WeatherTile` | 16 octets | invariant de structure partagé avec le shader |
| nombre de barreaux d'une échelle | 7 | invariant de structure (énumération) |
| `π`, constante de Planck, conversion des unités photométriques | — | constantes physiques |
| valeur finie maximale d'un demi-flottant | 65 504 | norme IEEE 754 binary16 |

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
| **Objets qui font une ombre** | colorer les objets qui font une ombre | à la demande | personne | oui | tout | spec 024 (issue 331) |
| **Exposition de la vue** | suivre l'exposition du jeu, ou la fixer | jeu | personne | oui | `render.plain_light.exposure_ev` règle le moteur, pas une vue | spec 024 (issue 331) |

### Éditeur, filtres d'affichage de la vue

**But (issue 332), à prouver par un essai** : La personne montre ou cache une sorte de contenu ou un effet dans une seule vue. Le projet ne change pas, et le jeu livré non plus.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Pyramides d'ombre** | montrer le volume couvert par chaque ombre | cachées | personne | oui | tout | spec 024 (issue 332) |
| **Ombres mobiles** | montrer ou cacher les ombres | montrées | personne | oui | tout | spec 024 (issue 332) |
| **Ombres de contact et de corps** | montrer ou cacher les petites ombres de contact | montrées | personne | oui | tout | spec 024 (issue 332) |
| **Lumière du ciel** | montrer ou cacher la lumière du ciel | montrée | personne | oui | tout | spec 024 (issue 332) |
| **Rayons de lumière** | montrer ou cacher les rais de lumière | montrés | personne | oui | tout | spec 024 (issue 332) |
| **Ciel** | montrer ou cacher l'atmosphère | montré | personne | oui | tout | spec 024 (issue 332) |
| **Nuages** | montrer ou cacher les nuages | montrés | personne | oui | tout | spec 024 (issue 332) |
| **Brume** | montrer ou cacher la brume | montrée | personne | oui | tout | spec 024 (issue 332) |
| **Brume en volume et fumées** | montrer ou cacher la brume épaisse, les fumées et le feu | montrées | personne | oui | tout | spec 024 (issue 332) |
| **Tous les effets d'image** | allumer ou éteindre tous les effets de l'image | allumés | personne | oui | tout | spec 024 (issue 332) |
| **Éclat des zones claires** | allumer ou éteindre l'éclat | allumé | personne | oui | tout | spec 024 (issue 332) |
| **Flou de mouvement** | allumer ou éteindre ce flou | allumé | personne | oui | tout | spec 024 (issue 332) |
| **Flou d'objectif** | allumer ou éteindre ce flou | allumé | personne | oui | tout | spec 024 (issue 332) |
| **Exposition automatique et locale** | allumer ou éteindre l'exposition | allumée | personne | oui | tout | spec 024 (issue 332) |
| **Couleurs finales** | allumer ou éteindre l'étalonnage et la courbe de l'image | allumés | personne | oui | tout | spec 024 (issue 332) |
| **Défauts d'objectif** | allumer ou éteindre grain, coins sombres, franges, reflets et déformation | allumés | personne | oui | tout | spec 024 (issue 332) |

### Éditeur, contenus du projet

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Effets d'image du décor** | choisir les effets d'image de l'aperçu, un par un | éteints | personne, projet | oui | tout | spec 024 (issue 334) |

### Rendu, lumière et image

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Précision de l'image intermédiaire** | choisir le format de couleur | 10 ou 16 bits selon l'écran | projet, plateforme | oui | tout | spec 024, 015 (issue 341) |
| **Transparence gardée dans l'image** | garder la transparence jusqu'à la fin | non | projet | oui | tout | spec 024 (issue 341) |
| **Espace de couleur de travail** | choisir l'espace, ou ses quatre points | sRGB | projet | oui | tout | spec 024 (issue 341) |
| **Ombres du soleil gardées** | réemployer les ombres d'objets immobiles | oui | projet | oui | tout | spec 024 (issue 341) |
| **Ombres des lumières en point** | permettre leurs ombres dans toutes les directions | oui | projet, plateforme | oui | tout | spec 024 (issue 341) |
| **Ciel calculé permis** | allumer le ciel et son effet sur la brume | oui | projet | oui | tout | spec 024 (issue 341) |
| **Brume calculée par sommet** | calculer la brume au sommet pour aller plus vite | non | projet, plateforme | oui | tout | spec 024 (issue 341) |
| **Brume locale** | permettre des poches de brume | oui | projet | oui | tout | spec 024 (issue 341) |
| **Portée de la brume épaisse** | employer les motifs de lumière dans la brume | oui | projet | oui | tout | spec 024 (issue 341) |
| **Exposition au départ** | choisir automatique ou fixe, sa valeur et sa plage | automatique | projet | oui | tout | spec 024 (issue 341) |
| **Exposition locale au départ** | choisir le contraste gardé dans le clair et le sombre | 0,8 | projet | oui | tout | spec 024 (issue 341) |
| **Éclat, reflets et flou au départ** | choisir les effets allumés dans une scène neuve | éclat seul | projet | oui | tout | spec 024 (issue 341) |
| **Teinte des scènes** | choisir la teinte générale | neutre | scène | oui | tout | spec 024 (issue 341) |
| **Clarté d'un écran simple** | choisir la courbe de l'écran | 2,2 | personne | oui | tout | spec 024 (issue 341) |
| **Ombres du soleil, valeurs avancées** | choisir nombre d'étages, distance, taille et écarts | selon le palier | projet, scène, plateforme | oui | tout | spec 024 (issue 341) |
| **Ombres des lumières locales, valeurs avancées** | choisir taille, écart, filtre et durée gardée | selon le palier | projet, scène, plateforme | oui | tout | spec 024 (issue 341) |
| **Ciel et atmosphère, valeurs avancées** | choisir finesse, échantillons et cadence | selon le palier | projet, scène, plateforme | oui | tout | spec 024 (issue 341) |
| **Nuages, valeurs avancées** | choisir échantillons, distance, ombres et finesse | selon le palier | projet, scène, plateforme | oui | tout | spec 024 (issue 341) |
| **Brume, valeurs avancées** | choisir taille des cases, historique, portée et départ | selon le palier | projet, scène, plateforme | oui | tout | spec 024 (issue 341) |
| **Exposition et couleurs, valeurs avancées** | choisir méthode, vitesse, tables et bornes | livrées | projet, scène | oui | tout | spec 024 (issue 341) |
| **Flou d'objectif et de mouvement, valeurs avancées** | choisir qualité, taille et filtre | selon le palier | projet, scène, plateforme | oui | tout | spec 024 (issue 341) |
| **Éclat, grain et défauts d'objectif, valeurs avancées** | choisir qualité et étapes | selon le palier | projet, scène, plateforme | oui | tout | spec 024 (issue 341) |
| **Effet d'image écrit par le projet ou appris** | choisir ordre, taille et carte employée | aucun | projet | oui | tout | (issue 341) |

### Paliers de qualité et appareils

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Ciel par palier** | choisir pas et tables du ciel | par palier | projet, personne | oui | tout | spec 024 (issue 342) |
| **Précision des couleurs par palier** | choisir le format de l'image | par palier | projet, personne, plateforme | oui | tout | spec 024 (issue 342) |
| **Brume par palier** | choisir taille des cases, mémoire et essais | par palier | projet, personne | oui | tout | spec 024 (issue 342) |
| **Ombres du soleil par palier** | choisir distance, taille, nombre et fondu | par palier | projet, personne, plateforme | oui | tout | spec 024 (issue 342) |
| **Ombres gardées par palier** | choisir mémoire et mises à jour par image | par palier | projet, personne, plateforme | oui | tout | spec 024 (issue 342) |
| **Éclat et couleurs par palier** | choisir taille, tables et courbe | par palier | projet, personne, plateforme | oui | tout | spec 024 (issue 342) |
| **Flou d'objectif par palier** | choisir anneaux, rayon et formes | par palier | projet, personne | oui | tout | spec 024 (issue 342) |
| **Flou de mouvement par palier** | choisir qualité et finesse | par palier | projet, personne | oui | tout | spec 024 (issue 342) |
| **Exposition par palier** | choisir la qualité de l'exposition | par palier | projet, personne, plateforme | oui | tout | spec 024 (issue 342) |
| **Défauts d'objectif par palier** | choisir franges, reflets et rais de lumière | par palier | projet, personne, plateforme | oui | tout | spec 024 (issue 342) |

### Terrain, eau et végétation

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Cycle du jour, valeurs avancées** | choisir vitesse, zones et aperçu | livrées | projet, scène | oui | tout | (issue 350) |

### Téléphones, consoles et ordinateurs

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Couleurs de film sur téléphone** | choisir la précision des tables de couleur | haute | projet | oui | tout | spec 024 (issue 359) |
