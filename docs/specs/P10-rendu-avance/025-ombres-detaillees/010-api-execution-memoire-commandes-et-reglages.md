# Ombres détaillées — 4. API publique, 5. Modèle d'exécution, 6. Mémoire, 9. Commandes et réglages (partie 4/5)
Index : [Sommaire et validation](006-ombres-detaillees-sommaire-et-validation.md)

## 4. API publique

Esquisses de signatures, pas du code. Aucun générique de type dans une API publique entre crates
(D14). Les structures partagées avec les shaders sont écrites en Slang et générées en Rust (`013`
§3.7). Noms repris : `LightId`, `LightShadow`, `ShadowRungKind`, `DegradeReason`, `BlockedRung`,
`InvalidateScope`, `ShadowQuery` de `024` ; `NameKey`, `define_handle!` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; `Component`,
`Reflect` d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; `BindIndex`, `TextureId`, `BufferId` de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` ; `ViewOutputId` de `012`.

### 4.1 `t3dd_virtual_shadows`

```rust
// --- what the author puts on a light, next to LightShadow (component, reflected, saved) ---
#[derive(Component, Reflect)]
pub struct PagedShadow {
    pub allow_pages: bool,          // true: the light may take the `pages` rung when ranked high enough
    pub resolution_bias: i8,        // author bias in levels, added to the level bias (§3.15)
    pub mask: MaskWish,             // whether the light may get a ray mask (penumbra stages b, c)
}
pub enum MaskWish { Never, WhenRanked, Always }

pub enum RasterPath { Auto, ComputeMin32, HardwareViews, Sparse, TileMemory }
pub enum RayPath { Auto, Hardware, Field, Off }
pub enum PenumbraStage { Fixed, Blocker, MapRays, SceneRays }

// --- what the module tells (state readable by commands) ---
pub struct PagesStatus {
    pub raster_path: RasterPath, pub blocked_paths: [Option<NameKey>; 4],
    pub pool_pages: u32, pub pool_used: u32, pub dynamic_used: u32, pub blocks_used: u32,
    pub served: u32, pub cached: u32, pub rendered: u32, pub overflowed: u32, pub deferred: u32,
    pub invalidated: u32, pub lod_invalidations_waiting: u32, pub tiles_marked: u32,
    pub passes_recorded: u16, pub image: u64,       // image the counts come from (read without waiting)
}
pub struct PagedLightState {
    pub light: LightId, pub level_bias: u8, pub author_bias: i8, pub pages: u32,
    pub levels: u8, pub sun_rotation: Option<SunRotationState>, pub map_version: u64,
}
pub struct SunRotationState { pub step: u64, pub levels_done: u8, pub levels_total: u8 }
pub struct RaysStatus { pub path: RayPath, pub rays_per_pixel: f32, pub masked_lights: u16,
                        pub uncertain_tiles: u32, pub stage: PenumbraStage, pub frozen: bool }
pub struct VerifyReport { pub pages_checked: u32, pub mismatches: u32, pub worst_texels: u32 }

// --- the module (state off the image; one per device) ---
pub struct VirtualShadowsModule { /* pool, block pool, maps per light, versions, masks per view */ }
impl VirtualShadowsModule {
    pub fn status(&self) -> PagesStatus;
    pub fn light(&self, light: LightId) -> Option<PagedLightState>;
    pub fn lights(&self, out: &mut Vec<PagedLightState>);              // command side, off the image
    pub fn rays_status(&self, view: ViewOutputId) -> Option<RaysStatus>;
    pub fn verify(&mut self, light: Option<LightId>, max_pages: u32) -> Result<VerifyId, PagesError>;
    pub fn verify_result(&self, id: VerifyId) -> Option<VerifyReport>;   // filled later, never waited
    pub fn binding(&self) -> PagesBinding;                              // what shadow_visibility binds
}
define_handle! { pub struct VerifyId; }
pub struct PagesBinding { pub directories: BindIndex, pub leaf_blocks: BindIndex, pub pool: BindIndex,
                          pub map_records: BindIndex, pub ray_masks: BindIndex, pub far_field: BindIndex,
                          pub version: u64 }
pub enum PagesError { /* each with its code, shadows.pages.*: unknown_light, not_paged, verify_busy, ... */ }
```

**L'interface Slang.** `pages_visibility(query, record) -> float`, `ray_mask_visibility(query, slot)
-> float` et `far_field_visibility(query) -> float`, chacune avec sa variante neutre (1), dans
`t3dd_virtual_shadows/shaders/`. `024` les appelle depuis `shadow_visibility` au barreau `pages`, au
segment « rayon » et à la tranche `far` (demande R-OM-4). La variante se choisit au chargement (axe
`Constant` de `013`) : sans le module, aucune compilation et aucun coût.

## 5. Modèle d'exécution

| Travail | Où | Quand | Dépendances |
|---------|----|-------|-------------|
| lecture des versions, décision « rien n'a changé » | point de service, processeur | chaque image | versions de `024`, `014`, `015` |
| matrices des niveaux en `f64`, biais d'auteur, liste des lumières à pages et à masque | workers de la piste, par blocs de lumières | si une version a bougé | rang de `024` |
| marquage, allocation, invalidation, sélection, rendu, pyramides | carte, passes de §3.5 | si leur version a bougé | profondeur et journal de `014` |
| classement, rayons, débruitage | carte, file asynchrone si le graphe la choisit | si la version du masque a bougé | §3.5 |
| comptes pour l'état | anneau de lecture de `P2/010` | relevés au point de service où ils sont prêts | aucune attente |
| recopie de la réserve | carte, par lots, entre les passes de l'image | après un changement `r` | §3.11 |
| vérification | carte, hors du budget de l'image, une page par lot | sur commande | §3.16 |

Aucun verrou sur le chemin de l'image. Aucune lecture attendue : l'image N décide sur les faits de N−1
et sur ce que la carte décide elle-même (biais, priorité). Le pipelining de `P1` est respecté : la
simulation de N+1 ne voit rien de ce module.

## 6. Mémoire

| Ressource | Taille | Vie | Quand rien ne change |
|-----------|--------|-----|----------------------|
| réserve de pages | `shadows.pages.memory_mib`, comptée dans le budget de `024` | jusqu'au changement `r` | intacte |
| réserve de pyramides | ¼ de la réserve de pages (moitié de côté) si `shadows.pages.depth_pyramid` | idem | intacte |
| réserve de blocs de feuilles | `shadows.pages.leaf_blocks` blocs de 256 octets (défaut dérivé : pages physiques ÷ 4, calcul) | idem | intacte |
| répertoires | environ 1,4 Kio par carte locale ; par niveau du soleil : 1 Kio (calcul §3.10) | vie de la lumière | intacts |
| listes (blocs occupés, pages changées, demandes, dessins) | capacités tirées de la réserve : au plus le nombre de pages physiques, ou `shadows.pages.redraw_pages_max` × grappes par page bornées | réserves fixes | vides, rien lancé |
| masque de rayons | 1 octet par pixel et par lumière à masque, par vue (2 au niveau `unbounded`) ; l'historique du débruitage est compté par `022` (mode `shadows`) | vie de la vue | intact |
| champ lointain | `shadows.far_field.resolution_share`² de la vue, 1 octet par pixel | vie de la vue | intact |

**Exemple de ce que donne la règle** (pas un défaut, DEC-148) : vue 3 840 × 2 160, quatre lumières à
masque : masque = 8 294 400 × 4 octets ≈ 32 Mio, sans l'historique tenu par `022`. Au niveau
`medium`, deux lumières à masque et une définition de rendu de moitié par axe : environ 4 Mio (calcul).

**Allocation dans l'image : zéro.** Toutes les réserves se fixent au chargement ou par un changement
`r` hors de l'image. Test `page_frame_allocates_nothing` (allocateur qui compte, `P1`).

## 9. Surface de commande (détail)

Règle : `docs/regles/09-tout-pilotable.md`. Chaque commande est déclarée une fois, exposée au terminal,
en outil MCP et dans le manuel UTCP. Résultats en JSON, codes d'erreur stables. Colonne « Dév. » :
présente seulement en développement et dans l'éditeur (DEC-113). Les commandes de `024`
(`shadows.status`, `shadows.lights.list`, `shadows.cache.freeze`, `shadows.cache.invalidate`,
`shadows.debug.view`) couvrent aussi les pages par les demandes R-OM-5 et R-OM-6 : aucune commande
ne double la leur. Le débruitage se pilote par les commandes `gi.denoise.*` de `022`.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Dév. | Événements émis |
|---------------------|-----------|----------|-------|:---:|:---:|-----------------|
| `shadows.pages.status` | — | `PagesStatus` | lecture | non | non | — |
| `shadows.pages.light` | `light` | `PagedLightState` | lecture | non | non | — |
| `shadows.pages.lights` | `filter?` (`biased`, `rotating`) | liste de `PagedLightState` | lecture | non | non | — |
| `shadows.pages.verify` | `light?`, `max_pages?` | `VerifyId`, puis `VerifyReport` par `shadows.pages.verify_result` | redessine dans une réserve d'essai et compare | non | oui | `shadows.pages_verify_mismatch` |
| `shadows.pages.verify_result` | `id` | `VerifyReport` ou `pending` | lecture | non | oui | — |
| `shadows.pages.stats.record` | `images`, `path` | lignes écrites | écrit les comptes de chaque image dans un fichier CSV, hors de l'image | non | oui | `shadows.pages_stats_written` |
| `shadows.pages.pool.dump` | `path`, `light?` | octets écrits | écrit les pages présentes en images (outil) | non | oui | `shadows.pages_dumped` |
| `shadows.rays.status` | `view?` | `RaysStatus` | lecture | non | non | — |
| `shadows.far_field.status` | `view?` | méthode prise, portée, version, gel | lecture | non | non | — |

**Événements.** `shadows.pages_overflow { light, pages }` (une fois par lumière et par seconde au
plus, `shadows.pages.event_period_ms`) ; `shadows.pages_pool_rebuilt { reason }` ;
`shadows.pages_pool_resized { from, to }` ; `shadows.pages_verify_mismatch { light, level, x, y,
texels }` ; `shadows.path_blocked { path, capability }` ; les descentes et remontées passent par
`shadows.light_degraded` et `shadows.light_restored` de `024`.

## Réglages

Règle : `docs/regles/10-tout-reglable.md`. Colonne « Valeur par niveau » : `minimal / low / medium /
high / unbounded` (`369`). Portées : `m` moteur, `n` niveau, `p` projet, `pf` plateforme, `s` scène,
`u` utilisateur. Prise d'effet : `i` immédiat (frontière d'image), `r` rechargement (hors de l'image,
aucune image perdue). « À mesurer » : défaut provisoire, fixé par le banc nommé.

### Pages

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Effet | Valeur par niveau |
|---------|------|--------------------------|--------|-------|--------|:---:|-------------------|
| `shadows.pages.enabled` | bool | vrai | — | — | m, p | r | — |
| `shadows.pages.sun` | bool | à mesurer B-om-1 (Q-OM-3) | — | — | n, p, s | i | non / non / oui / oui / oui |
| `shadows.pages.max_lights` | u32 | à mesurer B-om-6 | 0 à 4 096 | lumières par vue | n, p | i | 0 / 0 / 2 / 8 / 64 |
| `shadows.pages.virtual_texels` | u32 | 16 384, à mesurer B-om-4 | 2 048 à 65 536, puissance de deux | texels | n, p | r | 4 096 / 8 192 / 16 384 / 16 384 / 32 768 |
| `shadows.pages.page_texels` | u32 | 128, à mesurer B-om-4 | 32 à 512, puissance de deux | texels | m, pf | r | — |
| `shadows.pages.block_pages` | u8 | 8, inférence | 2 à 32 | pages par côté | m | r | — |
| `shadows.pages.memory_mib` | u32 | à mesurer B-om-4 ; borné par la mémoire dédiée lue | 0 à 65 536 | Mio | n, p, pf | r | 0 / 0 / 64 / 160 / 512 |
| `shadows.pages.leaf_blocks` | u32 | pages physiques ÷ 4, calcul | 16 à 1 048 576 | blocs | m | r | — |
| `shadows.pages.dynamic_share` | f32 | 0,25, à mesurer B-om-4 | 0 à 1 | part | n, p | r | — |
| `shadows.pages.depth_format` | enum `d32f`, `d16` | `d32f` ; `d16` seulement avec `hardware_views` | — | — | n, p | r | — |
| `shadows.pages.raster_path` | enum `auto`, `compute_min32`, `hardware_views`, `sparse`, `tile_memory` | `auto` | — | — | m, pf | r | — |
| `shadows.pages.compute_triangle_px` | f32 | 32, à mesurer B-om-2 | 1 à 4 096 | texels | m, pf | i | — |
| `shadows.pages.lod_bias` | f32 | 1, à mesurer | −4 à 8 | niveaux | n, p | i | 2 / 2 / 1 / 1 / 0 |
| `shadows.pages.redraw_pages_max` | u32 | à mesurer B-om-10 | 1 à 65 536 | pages par image | n, p | i | — / — / 256 / 512 / 4 096 |
| `shadows.pages.depth_pyramid` | bool | vrai | — | — | n | r | — |
| `shadows.pages.receiver_mask` | enum `off`, `moving_only` | `moving_only`, à mesurer | — | — | n, p | i | — |
| `shadows.pages.mark_tile_px` | u16 | 16, inférence | 8 à 128 | pixels | m | i | — |
| `shadows.pages.mark_stride` | u8 | 2, à mesurer | 1 à 8 | pixels | n | i | — / — / 2 / 2 / 1 |
| `shadows.pages.mark_dilation` | f32 | 0,1, à mesurer | 0 à 0,5 | part de page | m | i | — |
| `shadows.pages.mark_depth_epsilon` | f32 | 0,001, inférence | 0 à 0,1 | part | m | i | — |
| `shadows.pages.mark_camera_step_m` | f32 | 0, inférence (tout pas remarque) | 0 à 10 | m | m | i | — |
| `shadows.pages.mark_camera_step_deg` | f32 | 0, inférence | 0 à 10 | ° | m | i | — |
| `shadows.pages.mark_blur_levels` | u8 | 2, inférence | 0 à 8 | niveaux | m | i | — |
| `shadows.pages.mark_translucent` | bool | à mesurer | — | — | n, p | i | — / — / non / oui / oui |
| `shadows.pages.first_person_bias` | i8 | 0 | −4 à 4 | niveaux | p | i | — |
| `shadows.pages.coarse_pages` | u8 | 4, inférence | 1 à 64 | pages par côté | n, p | r | — |
| `shadows.pages.coarse_invalidate_px` | f32 | 4, inférence | 0 à 1 024 | texels | m | i | — |
| `shadows.pages.unused_images` | u32 | 120, inférence | 1 à 100 000 | images | m | i | — |
| `shadows.pages.offscreen_keep_images` | u32 | 60, inférence | 0 à 100 000 | images | m | i | — |
| `shadows.pages.priority_buckets` | u16 | 64, inférence | 8 à 4 096 | compartiments | m | r | — |
| `shadows.pages.bias_max` | u8 | 3, inférence | 0 à 8 | niveaux | n, p | i | — |
| `shadows.pages.bias_climb_images` | u32 | 30, inférence | 1 à 6 000 | images | m | i | — |
| `shadows.pages.moving_bias` | u8 | 1, à mesurer | 0 à 4 | niveaux | n, p | i | — |
| `shadows.pages.moving_bias_return_images` | u32 | 10, inférence | 0 à 600 | images | m | i | — |
| `shadows.pages.lod_invalidations_max` | u32 | 256, à mesurer | 1 à 65 536 | boîtes par image | m, p | i | — |
| `shadows.pages.small_light_images` | u32 | 30, inférence | 1 à 6 000 | images | m | i | — |
| `shadows.pages.point_layout` | enum `octahedral`, `cube` | `octahedral`, à mesurer B-om-14 | — | — | p | r | — |
| `shadows.pages.sun.min_texel_m` | f32 | à mesurer B-om-4 | 0,0005 à 1 | m | n, p, s | r | — / — / 0,02 / 0,01 / 0,004 |
| `shadows.pages.sun.distance_m` | f32 | à mesurer | 100 à 1 000 000 | m | n, p, s | r | — / — / 2 000 / 8 000 / 40 000 |
| `shadows.pages.sun.refresh_pages_max` | u32 | à mesurer B-om-10 | 1 à 65 536 | pages par image | n, p | i | — / — / 64 / 128 / 512 |
| `shadows.pages.sun.rotation_reserve_share` | f32 | 0,25, à mesurer B-om-10 | 0 à 0,5 | part | n, p | r | — |
| `shadows.pages.migrate_pages_per_image` | u32 | 256, inférence | 1 à 65 536 | pages par image | m | i | — |
| `shadows.pages.verify_tolerance` | f32 | 0, calcul (une page redessinée est identique) | 0 à 1 | profondeur normalisée | m | i | — |
| `shadows.pages.event_period_ms` | u32 | 1 000 | 0 à 60 000 | ms | m | i | — |

### Rayons, pénombre, ombre lointaine

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Effet | Valeur par niveau |
|---------|------|--------------------------|--------|-------|--------|:---:|-------------------|
| `shadows.rays.enabled` | bool | vrai | — | — | m, p | r | — |
| `shadows.rays.path` | enum `auto`, `hardware`, `field`, `off` | `auto` | — | — | m, pf, u | r | — |
| `shadows.rays.per_pixel` | f32 | à mesurer B-om-6 | 0 à 64 | rayons par pixel et par image | n, p, u | i | 0 / 0 / 0,5 / 1 / 4 |
| `shadows.rays.pixel_rate` | enum `full`, `half`, `quarter` | à mesurer B-om-6 | — | — | n, p | i | — / — / quarter / half / full |
| `shadows.rays.max_distance_m` | f32 | 200, inférence | 1 à 100 000 | m | p, s | i | — |
| `shadows.rays.normal_offset_m` | f32 | 0,01, à mesurer | 0 à 1 | m | p, s | i | — |
| `shadows.rays.alpha_test` | enum `omm`, `any_hit`, `opaque` | `omm` si la capacité « opacity micromap » existe, sinon la valeur par niveau ; à mesurer B-om-15 | — | — | n, p | r | sans la capacité : opaque / opaque / opaque / opaque / any_hit |
| `shadows.rays.sun` | bool | faux | permis au niveau `unbounded` seulement | — | n, p, s | i | non / non / non / non / non (option) |
| `shadows.penumbra.mode` | enum `fixed`, `blocker`, `map_rays`, `scene_rays` | à mesurer B-om-7 | — | — | n, p, u | i | fixed / fixed / blocker / map_rays / scene_rays |
| `shadows.penumbra.blocker_taps` | u8 | 16, à mesurer B-om-7 (16 prises citées) | 4 à 64 | prises | n | i | — / — / 12 / 16 / 32 |
| `shadows.penumbra.map_rays` | u8 | à mesurer B-om-7 | 1 à 32 | rayons | n | i | — / — / — / 4 / 16 |
| `shadows.penumbra.map_ray_steps` | u8 | à mesurer B-om-7 | 2 à 64 | pas | n | i | — / — / — / 8 / 16 |
| `shadows.penumbra.max_lights` | u8 | à mesurer | 0 à 64 | lumières par vue | n, p | r | 0 / 0 / 2 / 4 / 16 |
| `shadows.penumbra.tile_px` | u8 | 8 ; carré, à mesurer | 4 à 32 | pixels | m | r | — |
| `shadows.penumbra.freeze_after_ms` | f32 | durée d'historique du mode `shadows`, lue chez `022` ; à mesurer B-om-7 | 0 à 60 000 | ms | n, p | i | — |
| `shadows.sun.far.method` | enum `map`, `field`, `map_then_field` | à mesurer B-om-5 | — | — | n, p, s | i | map / map / map / map_then_field / map_then_field |
| `shadows.far_field.distance_m` | f32 | à mesurer B-om-5 | 100 à 1 000 000 | m | n, p, s | i | — / — / — / 10 000 / 40 000 |
| `shadows.far_field.resolution_share` | f32 | 0,5 (demi-définition) | 0,125 à 1 | part par axe | n | r | — |
| `shadows.far_field.steps` | u8 | à mesurer B-om-5 | 4 à 128 | pas | n | i | — / — / — / 32 / 64 |
| `shadows.far_field.camera_step_m` | f32 | 1, inférence | 0 à 100 | m | m | i | — |

**Débruitage.** Ce design ne déclare aucun réglage de débruitage. Les réglages du mode `shadows` sont
ceux de `t3dd_denoise` (`gi.denoise.*`, `022`). Leurs valeurs par niveau sont demandées par R-OM-9
(table du §3.27). L'historique se coupe par `gi.denoise.reset {mode: shadows}` de `022`.

**Composant `PagedShadow`.** `allow_pages` (vrai), `resolution_bias` (0, −8 à 8), `mask`
(`WhenRanked`) ; portée scène ; effet immédiat.

### Constantes gardées en dur

| Constante | Valeur | Raison |
|-----------|--------|--------|
| largeur du champ de barreau de la table des ombres | 3 bits | fixée par `024` (`ShadowRecord`, 32 octets) ; les 8 valeurs sont prises (§3.4) |
| largeur d'une entrée de répertoire et de page | 32 bits | une lecture atomique 32 bits partout ; la disposition interne est réglée par le lot L2, pas l'utilisateur |
| largeur de l'atomique de rendu | 32 bits | le choix de ce design (T-RND-32) ; un autre chemin n'est pas un réglage mais `raster_path` |
| nombre de niveaux de rendu | 5 | `369`, DEC-363 |
| profondeur stockée inversée | oui | la précision des lointains en dépend (§3.20) ; aucun usage de l'ordre direct |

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
| **Pages d'ombre** | montrer les pages d'ombre et leur réemploi | à la demande | personne | oui | tout | spec 025, 024 (issue 331) |

### Rendu, lumière et image

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Ombres en rayons** | employer les rayons pour les ombres | non | projet, plateforme | oui | tout | spec 025 (issue 341) |
| **Ombre indirecte sur soi** | choisir la force de l'ombre indirecte d'un corps | 0,8 | scène | oui | tout | spec 025 (issue 341) |
| **Technique d'ombre** | choisir carte classique ou carte découpée en pages | classique | projet, plateforme | oui | tout | spec 025 (issue 341) |
| **Ombres en rayons, valeurs avancées** | choisir écarts, nombre de rayons et nettoyage | selon le palier | projet, scène, plateforme | oui | tout | spec 025 (issue 341) |
| **Ombres en pages, valeurs avancées** | choisir réserve, finesse, flou et cadence | selon le palier | projet, scène, plateforme | oui | tout | spec 025 (issue 341) |
| **Ombres de contact, valeurs avancées** | choisir longueur, pas et objets admis | selon le palier | projet, scène, plateforme | oui | tout | spec 025 (issue 341) |

### Paliers de qualité et appareils

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Ombres en pages par palier** | choisir pages, finesse et rayons par point | par palier | projet, personne | oui | tout | spec 025 (issue 342) |
| **Ombres de contact par palier** | choisir ombres de corps et de champs de distance | par palier | projet, personne | oui | tout | spec 025 (issue 342) |
