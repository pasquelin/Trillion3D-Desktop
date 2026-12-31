# Éclairage global — 4. API ; 5. Exécution ; 6. Mémoire ; 9. Commandes et réglages (partie 5/6)
Index : [Sommaire et validation](004-eclairage-global-sommaire-et-validation.md)

## 4. API publique

Crate `t3dd_gi`. Esquisse ; les noms sont ceux du code. Aucun générique dans l'API publique.

```rust
// ---- components (ECS data, posed by component.set) ------------------------------------------------

#[derive(Component, Reflect)]                                   // module gi_scene
pub struct TraceProxy {
    pub visible_to_rays: bool,            // false: masked out of every trace
    pub motion: TraceMotion,              // Auto: from the placement history (370 §3.17 rule)
    pub forced_cut: Option<CutLevel>,     // None: chosen by gi.scene.error_px
    pub simplified_material: bool,        // hits read albedo only, even in `full` mode
    pub ray_kinds: RayKindMask,           // default: all kinds; 025 and others clear bits, nothing is removed
}
pub struct RayKindMask(u8);               // bits: SHADOW, GLOBAL_LIGHT, REFLECTION, REFERENCE
pub enum TraceMotion { Auto, Static, Rare, Mobile }

// ---- the module -------------------------------------------------------------------------------------

pub struct GiModule { /* scene, field, budgets, denoiser state, versions */ }
impl GiModule {
    pub fn status(&self) -> GiStatus;                            // gi.status
    pub fn cost(&self) -> GiCost;                                // gi.cost (timestamps of N-2)
    pub fn scene_status(&self) -> GiSceneStatus;                 // gi.scene.status
    pub fn field_status(&self) -> GiFieldStatus;                 // gi.field.status
    pub fn denoise_status(&self, view: ViewOutputId) -> DenoiseStatus;
    pub fn request_rebuild(&mut self, scope: RebuildScope) -> RebuildTicket;
    pub fn debug_view(&mut self, view: ViewOutputId, mode: GiDebugView) -> Result<(), GiError>;
    pub fn set_frozen(&mut self, frozen: bool);                  // gi.freeze
    pub fn set_noise_seed(&mut self, seed: Option<u64>);         // gi.noise.seed (None: per frame)
    pub fn request_reference_scene(&mut self) -> ReferenceSceneTicket;   // 375, gi.scene.reference build
    pub fn release_reference_scene(&mut self, ticket: ReferenceSceneTicket);
}
pub enum TracerPath { Off, Software, ComputeTriangles, HardwareCompute, Hardware }
pub struct GiStatus {
    pub wanted: TracerPath, pub effective: TracerPath, pub reason: TracerReason,
    pub terms: [TermStatus; GI_TERM_COUNT],                      // TermStatus of t3dd_indirect (370 §4)
    pub gi_version: u64, pub notes: NoteList,
}
pub enum TracerReason { Setting, Level, Capability(CapabilityRef), ClosedByMeasure, Budget }
pub enum RebuildScope { All, Field, Scene, Entity(Entity), Box { centre: DVec3, half_extent_m: Vec3 } }

// ---- resources published to other crates (read only) -----------------------------------------------

pub struct GiSceneResources { /* top-level structures, instance table, masks, field pool and tables */ }
pub struct ReferenceSceneResources { /* same shape, reference configuration (006 §3.18) */ }

// ---- the common denoiser: crate t3dd_denoise (owned by 022) -----------------------------------------

pub struct Denoiser { /* common frame per view, mode states, policy table */ }
pub enum DenoiseMode { Diffuse, Reflections, Shadows, Direct, PathTraced }
pub struct DenoiseInput { pub mode: DenoiseMode, pub signal: TextureRef, pub hit_distance: Option<TextureRef> }
// hit_distance feeds reflection reprojection only; no kernel size is ever derived from it (008 §3.31)
pub fn register_denoise_input(denoiser: &mut Denoiser, view: ViewOutputId, input: DenoiseInput)
    -> Result<DenoiseOutput, DenoiseError>;  // called by t3dd_gi, 025 (Shadows), 015 (Direct), 375 (PathTraced)

pub enum GiError { /* each with its code, gi.* */ }
```

**Bibliothèques Slang publiques** (une seule écriture chacune) :

| Bibliothèque | Ce qu'elle donne | Qui l'importe |
|--------------|------------------|---------------|
| `shaders/gi_trace.slang` | `trace_closest`, `trace_any`, `field_sample`, masques, variante neutre ; trois chemins (matériel, triangles en calcul, logiciel) | ce design, `025`, `026`, `020`, `375` |
| `shaders/gi_hit.slang` | `gi_hit_radiance(hit)` | ce design (sondes, collecte, reflets) ; `370` (sondes de reflets rallumées par rayons, §3.22) |
| `shaders/gi_terms.slang` | `gi_gather_diffuse`, `gi_traced_reflection`, variantes neutres | `370` (`indirect.slang`, une ligne d'import, R-EG-1) |
| `shaders/denoise.slang` (crate `t3dd_denoise`) | cadre et modes | ce design ; `025` ; `375` ; `015` si le mode `direct` est pris |

`IndirectQuery`, `TermStatus`, `indirect_light` viennent de `370` ; `sample_lights`, table des
matières et ondelette à trous de `015` ; `shadow_visibility` et ciel de `024` ; structures
d'accélération et capacités de `010` ; vitesse, tampon de visibilité, niveaux de détail de `014` ;
causes de coupure et état d'exposition de `032` ; coupe de grappes de `021`. `t3dd_gi` dépend de
`t3dd_indirect`, `t3dd_lighting`, `t3dd_sky`, `t3dd_shadows`, `t3dd_upscale` (types) et
`t3dd_denoise` ; aucune ne dépend de lui : aucun cycle. `t3dd_denoise` dépend seulement de
`t3dd_gpu`, du graphe de `012` et des types de `032` ; `t3dd_gi`, `025` et `375` dépendent de lui. `t3dd_indirect` ne connaît `t3dd_gi` que par l'import Slang de
`gi_terms.slang` et sa variante neutre, choisie au chargement (axe `Constant` de `013`).

## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| extraction des changements (placements, poses, coupes, matières) | systèmes du module, workers de la piste, par blocs | publication du pas | canaux du module ; aucun verrou |
| planification (constructions, briques, sondes, budget) | nœud du point de service, tâche courte | image où une version a bougé | faits de N−1, temps de N−2 ; aucune attente |
| constructions, remises en forme, compaction | carte, `Scene` ; file asynchrone si le graphe la choisit | sous budget | barrières du graphe ; taille compactée lue par l'anneau, jamais attendue (`010` §3.18) |
| briques du champ | carte, `Scene` | briques sales | idem |
| sondes tracées | carte, `Scene` | sous budget | couche d'avant lue, couche courante écrite (`370` §5) |
| collecte, reflets tracés, débruiteur | carte, `AfterGeometry` | vue changée ou non convergée | barrières du graphe |
| listes de briques et d'instances en attente | écrites par la carte à N, lues à N+1 par copie différée | chaque image où elles existent | `012` |

**Ce qui ne peut pas être parallèle.** La structure de haut niveau d'une image est finie avant tout
tracé de cette image (barrière du graphe). Une sonde tracée lit la couche d'avant : deux mises à jour
d'une même image sont indépendantes.

## 6. Mémoire

Valeurs au niveau haut, calculées ; B-eg-2 publie la mesure.

| Ressource | Forme | Taille |
|-----------|-------|--------|
| structures de bas niveau (compactées) | par coupe | `gi.scene.memory_mib` (256 Mio au niveau haut) |
| structures de haut niveau (décor, mobiles, lointain) | 64 octets par instance | 100 000 instances ≈ 6,4 Mo |
| champ épars : brique de distance | 8³ × 1 o = 512 o | dans `gi.field.memory_mib` |
| brique de matière, sans spéculaire | 4³ × (3 + 4 + 4) o = 704 o | idem |
| brique complète (distance + matière) | 512 + 704 = **1 216 o** ; avec `f0` : 512 + 4³ × 15 = 1 472 o | 256 Mio ≈ **220 000** briques (≈ 182 000 avec `f0`) |
| brique du clipmap le plus fin, matière 8³ (§3.14 de `006`) | 512 + 8³ × 15 o = 8 192 o | à part dans la même réserve ; B-eg-2 publie leur nombre |
| champ lointain logiciel (§3.25 de `007`) | 1 216 o par brique | `gi.far.memory_mib` (64 Mio ≈ 55 000 briques) |
| hiérarchie de boîtes du chemin « triangles en calcul » | ≈ 64 o par nœud large, ≈ 1 nœud pour 4 triangles | à la place des structures de l'API, dans `gi.scene.memory_mib` |
| micro-cartes d'opacité | par matière découpée, construites à la cuisson | comptées dans `gi.scene.memory_mib` ; B-eg-2 les publie |
| configuration « référence » (pour `375`) | coupe la plus fine résidente | construite à la demande, libérée à l'arrêt ; B-eg-2 publie sa taille |
| tables d'indirection du champ | 4 clipmaps × 64³ × 4 o | ≈ 4 Mo |
| champs d'objets mobiles | par coupe, en cache | `gi.field.object_cache_mib` (32 Mio) |
| sondes d'écran | 14 400 × ZH3 (32 o) + état | 1440p : ≈ 0,6 Mo |
| sorties bruitées et débruitées, historiques | diffus et reflets RGBA16F, deux couches | 1440p, reflets à demi-résolution : ≈ 45 Mo |
| réserves de sondes de `370` | inchangées | `370` §6 |

Tout se dimensionne au chargement et grandit hors de l'image ; zéro allocation par image
(`gi_service_allocates_nothing`). Quand rien ne change, la mémoire ne bouge pas.

## 9. Surface de commande

Règle : `docs/regles/09-tout-pilotable.md`. Terminal, MCP, UTCP. JSON, codes d'erreur stables
(`gi.*`). Colonne « Dév. » : absente d'une sortie « production » (DEC-113). Les composants se posent
par `component.set`. Les commandes de `370` (`indirect.*`) restent ; aucune n'est doublée ici.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Dév. | Événements |
|---------------------|-----------|----------|-------|:---:|:---:|------------|
| `gi.status` | `view?` | traceur voulu et effectif, raison, termes P10 (voulue, effective, qui l'a baissée), version, notes | lecture | non | non | — |
| `gi.cost` | `view?` | temps par passe (N−2), rayons par terme, octets, rejets de reconstruction | lecture | non | non | — |
| `gi.scene.status` | — | instances, structures (construites, en attente, compactées), mémoire, partitions touchées | lecture | non | non | — |
| `gi.field.status` | — | briques par clipmap, sales, mémoire, champs d'objets en cache | lecture | non | non | — |
| `gi.scene.rebuild` | `scope` | ticket | reconstruit sous budget | non | non | `gi.scene_rebuilt` |
| `gi.denoise.status` | `view` | modes actifs, âge moyen, coupures, outil du système pris ou non et sa mémoire | lecture | non | non | — |
| `gi.denoise.reset` | `view?`, `mode?` | — | coupe les historiques du débruiteur | non | non | `gi.denoise_reset` |
| `gi.denoise.system_release` | — | octets libérés | libère la mémoire de l'agrandisseur débruitant du système | non | non | `gi.denoise_system_released` |
| `gi.trace.ray` | `origin`, `direction`, `mask?` | impact (distance, instance, matière, normale), chemin utilisé | lecture (un rayon, hors de l'image) | non | oui | — |
| `gi.field.sample` | `position` | distance, normale, niveau, matière | lecture | non | oui | — |
| `gi.debug.view` | `view`, `mode` : `off`, `rays`, `hits`, `field`, `field_bricks`, `hit_material`, `probe_source`, `gather`, `gather_confidence`, `traced_reflection`, `reflection_rejects`, `history_age`, `cost` | mode posé | vue de diagnostic après `Resolve` | non | oui | — |
| `gi.capture.inputs` | `view`, `path` | numéro | écrit les entrées et sorties d'une image (enquête), hors de l'image | non | oui | `gi.capture_done` |
| `gi.freeze` | `on` (booléen) | état | gèle les tracés et le débruiteur : les dernières sorties servent, aucun rayon ; pour comparer deux images | non | oui | `gi.frozen` |
| `gi.noise.seed` | `seed?` (u64 ; absent : tirage par image) | graine | fixe la graine Philox de tous les tirages (sondes, collecte, reflets) : deux exécutions rendent la même image | non | oui | — |
| `gi.scene.reference` | `build`, `release`, `status` | ticket ou état | construit ou libère la configuration « référence » (`006` §3.18) | non | non | `gi.reference_ready`, `gi.reference_released` |

Événements d'état : `gi.tracer_changed` (voulu, effectif, raison), `gi.scene_full`, `gi.field_full`,
`gi.term_closed_by_measure` (terme, appareil). Les étapes de budget passent par
`indirect.budget_step` de `370`.

### Réglages

Règle : `docs/regles/10-tout-reglable.md`. Portées : m, p, f, s, u (comme `370`). Prise d'effet :
i = immédiat, r = rechargement. Colonne de droite : `minimal / bas / moyen / haut / sans plafond`
(`369`). « à mesurer » : le défaut se fixe par le banc nommé. Les réglages marqués « groupe » entrent
dans le groupe `indirect_light` de `369` (R-EG-6).

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Effet | Par niveau (groupe) |
|---------|------|--------------------------|--------|-------|--------|:---:|---------------------|
| `gi.tracer` | enum `off`, `auto`, `software`, `compute_triangles`, `hardware_compute`, `hardware` | niveau de rendu | — | — | p, f, u | i | off / off / auto / auto / auto |
| `gi.open.min_flip_gain` | f32 | 0,05 (règle du brief : un gain d'image mesurable) | 0 à 1 | part de FLIP | p | i | — |
| `gi.switch.fade_images` | u16 | 16 | 1 à 240 | images | p | i | — |
| `gi.scene.error_px` | f32 | 2 | 0,25 à 64 | pixels | p, u | i | 8 / 6 / 4 / 2 / 1 |
| `gi.scene.lod_bias` | f32 | 1 | 0 à 8 | niveaux | p | i | — |
| `gi.scene.lod_hysteresis` | f32 | 0,25 | 0 à 1 | part | p | i | — |
| `gi.scene.bias_scale` | f32 | 1 | 0 à 8 | erreur de coupe | p | i | — |
| `gi.scene.build_triangles_per_image` | u32 | à mesurer (B-eg-3) | 0 à 2³⁰ | triangles | p, u | i | — / — / 2 M / 4 M / 32 M |
| `gi.scene.refit_triangles_per_image` | u32 | à mesurer (B-eg-3) | 0 à 2³⁰ | triangles | p, u | i | — / — / 1 M / 2 M / 16 M |
| `gi.scene.memory_mib` | u32 | 256 | 16 à 65 536 | Mio | p, f | r | — / — / 128 / 256 / 4 096 |
| `gi.scene.near_distance_m` | f32 | 1 000 | 10 à 100 000 | m | p, s | i | — / — / 500 / 1 000 / 5 000 |
| `gi.field.brick_voxels` | u8 | 8 | 4 à 16 | voxels | p | r | — |
| `gi.field.material_voxels` | u8 | 4 | 1 à 8 | voxels | p | r | — |
| `gi.field.levels` | u8 | 4 | 1 à 8 | clipmaps | p | r | — / — / 3 / 4 / 6 |
| `gi.field.voxel_m` | f32 | 0,1 | 0,01 à 2 | m | p, s | r | — / — / 0,2 / 0,1 / 0,05 |
| `gi.field.level_ratio` | f32 | 2 | 1,5 à 4 | rapport | p | r | — |
| `gi.field.bricks_per_image` | u32 | à mesurer (B-eg-3) | 0 à 2²⁰ | briques | p, u | i | — / — / 2 048 / 8 192 / 65 536 |
| `gi.field.memory_mib` | u32 | 256 | 8 à 65 536 | Mio | p, f | r | — / — / 128 / 256 / 2 048 |
| `gi.field.object_cache_mib` | u32 | 32 | 0 à 4 096 | Mio | p, f | r | — / — / 16 / 32 / 256 |
| `gi.field.mobile_cell_m` | f32 | 8 | 1 à 128 | m | p | r | — |
| `gi.field.hit_threshold` | f32 | 0,5 | 0,05 à 2 | voxels | p | i | — |
| `gi.field.material_voxels_near` | u8 | 8 aux niveaux haut et sans plafond ; fixé par B-eg-1 | 1 à 8 | voxels | p | r | — / — / 4 / 8 / 8 |
| `gi.field.store_specular` | bool | vrai aux niveaux haut et sans plafond | — | — | p | r | — / — / faux / vrai / vrai |
| `gi.hit.mode` (sondes, collecte) | enum `cached`, `full` | `cached` | — | — | p, u | i | — / — / cached / cached / full |
| `gi.hit.light_samples` | u8 | 1 | 1 à 16 | tirages | p | i | — / — / 1 / 1 / 4 |
| `gi.hit.shadows` | enum `maps_then_rays`, `maps`, `rays` | `maps_then_rays` (EX-14) | — | — | p, u | i | — / — / maps / maps_then_rays / rays |
| `gi.probes.quality` | u8 | niveau de rendu | 0 à 4 | niveau | p, u | i | 0 / 0 / 2 / 3 / 4 |
| `gi.probes.rays` | u16 | 64 | 8 à 1 024 | rayons par sonde | p | i | — / — / 32 / 64 / 256 |
| `gi.probes.traces_per_image` | u32 | à mesurer (B-eg-5) | 0 à 65 536 | sondes | p, u | i | — / — / 512 / 2 048 / 16 384 |
| `gi.probes.trace_images` | u16 | 8 | 1 à 600 | images | p | i | — / — / 16 / 8 / 2 |
| `gi.probes.prefer_capture` | bool | vrai | — | — | p | i | — |
| `gi.gather.quality` | u8 | niveau de rendu | 0 à 4 | niveau | p, u | i | 0 / 0 / 0 / 3 / 4 |
| `gi.gather.probe_px` | u8 | 16 | 4 à 64 | pixels | p | i | — / — / — / 16 / 8 |
| `gi.gather.extra_per_tile` | u8 | 2 | 0 à 8 | sondes | p | i | — |
| `gi.gather.rays` | u16 | 32 | 4 à 256 | rayons par sonde d'écran | p | i | — / — / — / 32 / 64 |
| `gi.gather.screen_trace` | bool | vrai dès le niveau moyen ; fixé par B-eg-1 (mire foule) | — | — | p, u | i | — / — / vrai / vrai / vrai |
| `gi.gather.screen_steps` | u8 | 16 | 4 à 64 | pas | p | i | — / — / 8 / 16 / 32 |
| `gi.gather.screen_max_px` | u16 | 64 | 8 à 512 | pixels | p | i | — / — / 32 / 64 / 128 |
| `gi.gather.screen_thickness_m` | f32 | 0,25 | 0,01 à 4 | m | p, s | i | — |
| `gi.gather.range_visibility_scale` | f32 | 1 | 0,25 à 8 | distance de visibilité de la sonde | p | i | — |
| `gi.gather.range_jitter` | f32 | 0,25 | 0 à 1 | part | p | i | — |
| `gi.gather.range_min_m` | f32 | 0,1 | 0,01 à 10 | m | p, s | i | — |
| `gi.gather.range_max_m` | f32 | 50 | 1 à 10 000 | m | p, s | i | — / — / — / 50 / 200 |
| `gi.gather.guide_mix` | f32 | 0,5 | 0 à 1 | part | p | i | — |
| `gi.gather.replaces_screen_occlusion` | bool | vrai aux niveaux haut et sans plafond | — | — | p, u | i | — / — / — / vrai / vrai |
| `gi.reflections.quality` | u8 | niveau de rendu | 0 à 4 | niveau | p, u | i | 0 / 0 / 0 / 3 / 4 |
| `gi.reflections.rays_per_pixel` | u8 | 1 | 1 à 4 | rayons | p | i | — / — / — / 1 / 1 |
| `gi.reflections.resolution` | enum `quarter`, `half`, `full` | `half` | — | — | p, u | i | — / — / — / half / full |
| `gi.reflections.max_roughness` | f32 | 0,5 | 0 à 1 | rugosité | p | i | — / — / — / 0,5 / 0,7 |
| `gi.reflections.roughness_fade` | f32 | 0,1 | 0 à 0,5 | rugosité | p | i | — |
| `gi.reflections.hit_mode` | enum `cached`, `full` | `full` aux niveaux haut et sans plafond | — | — | p, u | i | — / — / cached / full / full |
| `gi.reflections.max_distance_m` | f32 | 200 | 1 à 100 000 | m | p, s | i | — / — / — / 200 / 2 000 |
| `gi.reflections.max_ray_luminance` | f32 | 64 | 1 à 10⁶ | luminance pré-exposée | p | i | — |
| `gi.reflections.reuse_neighbors` | u8 | 4 | 0 à 16 | rayons | p | i | — |
| `gi.reflections.reuse_max_depth_ratio` | f32 | 0,05 | 0 à 1 | part | p | i | — |
| `gi.reflections.reuse_max_normal_deg` | f32 | 25 | 0 à 90 | degrés | p | i | — |
| `gi.reflections.reuse_max_hit_ratio` | f32 | 1,5 | 1 à 10 | rapport | p | i | — |
| `gi.reflections.sort` | enum `off`, `on`, `measured` | `measured` | — | — | f | r | — |
| `gi.reflections.bounces` | u8 | 1 | 1 à 4 | rebonds | p | i | — / — / — / 1 / 2 |
| `gi.reflections.translucent` | bool | vrai aux niveaux haut et sans plafond | — | — | p, u | i | — / — / — / vrai / vrai |
| `gi.reflections.refraction` | bool | faux sauf sans plafond | — | — | p, u | i | — / — / — / faux / vrai |
| `gi.reflections.replaces_mirror_view` | bool | vrai | — | — | p | i | — |
| `gi.far.enabled` | bool | vrai aux niveaux haut et sans plafond | — | — | p | r | — / — / faux / vrai / vrai |
| `gi.far.distance_m` | f32 | 10 000 | 100 à 10⁶ | m | p, s | i | — / — / — / 10 000 / 50 000 |
| `gi.far.voxel_m` | f32 | 2 | 0,25 à 64 | m | p, s | r | — / — / — / 2 / 1 |
| `gi.far.memory_mib` | u32 | 64 | 0 à 8 192 | Mio | p, f | r | — / — / — / 64 / 512 |
| `gi.far.build` | enum `load`, `cook` | `load` | — | — | p | r | — |
| `gi.trace.compare_epsilon_m` | f32 | 0,001 | 0 à 1 | m | p | i | — |
| `gi.scene.opacity_micromaps` | enum `off`, `auto` | `auto` (pris là où la capacité existe) | — | — | p, f | r | — |
| `gi.denoise.quality` | u8 | niveau de rendu | 1 à 4 | niveau | p, u | i | — / — / 2 / 3 / 4 |
| `gi.denoise.history_ms` | f32 | 200 | 10 à 5 000 | ms | p | i | — |
| `gi.denoise.path_traced.history_ms` | f32 | 500 | 10 à 60 000 | ms | p | i | — |
| `gi.denoise.clamp_extend` | f32 | 0,1 | 0 à 2 | part de la boîte | p | i | — |
| `gi.denoise.depth_ratio` | f32 | 0,02 | 0 à 1 | part | p | i | — |
| `gi.denoise.normal_deg` | f32 | 25 | 0 à 90 | degrés | p | i | — |
| `gi.denoise.reflection_parallax_roughness` | f32 | 0,3 | 0 à 1 | rugosité | p | i | — |
| `gi.denoise.mirror_history_ms` | f32 | 33 | 0 à 1 000 | ms | p | i | — |
| `gi.denoise.spatial_passes` | u8 | 1 | 0 à 5 | passes | p | i | — / — / 1 / 1 / 2 |
| `gi.denoise.spatial_passes_young` | u8 | 4 | 0 à 5 | passes | p | i | — / — / 3 / 4 / 5 |
| `gi.denoise.young_ms` | f32 | 50 | 0 à 1 000 | ms | p | i | — |

Les plafonds par terme et les échelles artistiques sont des champs de la zone `ImageZone` de `024`
(famille « lumière indirecte », R-EG-3), pas des réglages globaux. Chaque champ peut seulement
**baisser** la valeur du niveau, jamais la monter (DEC-364) :

| Champ de `ImageZone` | Ce qu'il borne | Réglage qu'il baisse |
|----------------------|----------------|----------------------|
| `gi_trace_distance_m` | portée de tout rayon de la zone | `gi.reflections.max_distance_m`, `gi.gather.range_max_m`, `gi.far.distance_m` |
| `gi_max_traced_roughness` | rugosité maximale tracée | `gi.reflections.max_roughness` |
| `gi_sky_leak` | part du ciel lue par un rayon sans impact (0 à 1), pour un intérieur | aucun réglage : multiplie la visibilité du ciel, plafonnée à 1 |
| `gi_probes_cap`, `gi_gather_cap`, `gi_reflections_cap`, `gi_denoise_cap` | plafonds de qualité des quatre termes P10 | `gi.probes.quality`, `gi.gather.quality`, `gi.reflections.quality`, `gi.denoise.quality` |
| `gi_rays_scale` | part des rayons par terme (0 à 1) | `gi.probes.rays`, `gi.gather.rays`, `gi.reflections.rays_per_pixel` |

**Constantes gardées en dur, et pourquoi** :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| octets d'une distance de brique | 1 | format lu par la carte ; un autre format est une autre version de la réserve |
| octets d'un texel de matière | 11 (+ 4 avec le spéculaire) | idem |
| forme des coefficients ZH3 | 15 | définition mathématique (celle de `370`) |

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
| **Vue de la lumière indirecte** | montrer la scène simplifiée et les données de lumière indirecte | à la demande | personne | oui | tout | spec 022 (issue 331) |
| **Rayons** | montrer la scène vue par les rayons, proche ou lointaine | à la demande | personne | oui | tout | spec 022 (issue 331) |

### Éditeur, filtres d'affichage de la vue

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Reflets** | montrer ou cacher les reflets, par sorte | montrés | personne | oui | tout | spec 022 (issue 332) |

### Rendu, lumière et image

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Rayons calculés par la carte** | allumer les rayons, avec ou sans carte adaptée | auto | projet, plateforme | oui | tout | spec 022 (issue 341) |
| **Lumière exacte au bout des rayons** | calculer la lumière au point touché, ou lire une réserve | réserve | projet | oui | tout | spec 022 (issue 341) |
| **Finesse des textures vues par rayons** | choisir le détail selon la distance | oui | projet | oui | tout | spec 022 (issue 341) |
| **Champs de distance** | préparer ces formes, leur densité et leur portée | si besoin | projet, scène | oui | tout | spec 022 (issue 341) |
| **Reflets de la scène** | choisir la méthode des reflets | image | projet, plateforme | oui | tout | spec 022 (issue 341) |
| **Sondes de reflet** | choisir la taille des images de reflet | 128 | projet | oui | tout | spec 022, 370 (issue 341) |
| **Reflets sur le verre** | calculer les reflets et la déformation des objets transparents | non | projet | oui | tout | spec 022 (issue 341) |
| **Rayons par plateforme** | éteindre, permettre ou allumer les rayons | permettre | plateforme | oui | tout | spec 022 (issue 341) |
| **Structure des rayons** | choisir objets admis, distance, mise à jour et mémoire | auto | projet, plateforme | oui | tout | spec 022 (issue 341) |
| **Reflets et verre en rayons** | choisir rebonds, rugosité et distance | selon le palier | projet, scène, plateforme | oui | tout | spec 022 (issue 341) |
| **Champs de distance, valeurs avancées** | choisir finesse, portée, mémoire et mise à jour | moyenne | projet, plateforme | oui | tout | spec 022 (issue 341) |

### Paliers de qualité et appareils

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Rayons par palier** | choisir effets, corps mis à jour et mode de construction | par palier | projet, personne, plateforme | oui | tout | spec 022 (issue 342) |
| **Ciel et champs de distance par palier** | choisir force du ciel et champs calculés | par palier | projet, personne, plateforme | oui | tout | spec 022, 024 (issue 342) |
| **Reflets par palier** | choisir méthode, finesse et part d'image | par palier | projet, personne, plateforme | oui | tout | spec 022 (issue 342) |

### Import et export

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Densité des champs de distance** | choisir la finesse de ces formes | 1 | personne | oui | tout | spec 022 (issue 360) |
