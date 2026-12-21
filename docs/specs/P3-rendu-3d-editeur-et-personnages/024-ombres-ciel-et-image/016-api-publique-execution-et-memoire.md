# Ombres, ciel et image — 4. API publique, 5. Modèle d'exécution, 6. Mémoire (partie 8/11)
Index : [Sommaire et validation](008-ombres-ciel-et-image-sommaire-et-validation.md)

## 4. API publique

Esquisses de signatures, pas du code. Aucun générique de type dans une API publique entre crates (D14) :
types concrets, traits objets aux frontières froides. Les structures partagées avec les shaders sont
**écrites en Slang et générées** en Rust (`013` §3.7), leur empreinte vérifiée au chargement, comme celles
de `014`. Les noms `NameKey`, `define_handle!`, `ErrorCode` viennent de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; `Component`, `Reflect`,
`EntityRef`, `AssetRef` d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; `PassSetBuilder`, `VersionCell`, `DeclaredTexture` de `012` ;
`SectionHook`, `ViewFacts`, `ViewResources`, `ViewSection` de `014` ; `BindIndex`, `TextureId`, `BufferId`
de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` ; `DVec2`, `DVec3`, `Vec3`, `LinearRgb` de `t3dd_math`. `LightId` est **défini ici**, dans
`t3dd_shadows` (DEC-349 : 024 possède ce nom) ; `015` l'emploie pour indexer sa liste gardée (DEC-325 Q-5).

### 4.1 `t3dd_shadows`

```rust
// --- the index of a light, owned here (DEC-349); 015 reads it ---
#[derive(Clone, Copy, PartialEq, Eq, Hash, Reflect)] pub struct LightId(pub u32);   // stable for the life of the light

// --- what the author puts on a light (component, reflected, saved with the scene; owned here, DEC-349) ---
#[derive(Component, Reflect)]
pub struct LightShadow {
    pub enabled: bool,
    pub ladder: ShadowLadder,            // from best to cheapest; default per light kind
    pub importance: f32,                 // author weight in the rank, 1.0 by default
    pub hero: bool,                      // never degraded before the others
    pub penumbra_m: Option<f32>,         // None: shadows.filter.penumbra_m of the level
    pub contact_length_m: f32,           // 0: no contact for this light
    pub bias: Option<ShadowBias>,        // None: the level's bias settings
    pub colored_translucency: bool,
}
pub enum ShadowRungKind { Pages, Cascades, Atlas, AtlasSlow, Far, Contact, None }
pub struct ShadowLadder { rungs: [ShadowRungKind; 7], len: u8 }     // fixed size, Copy
pub struct ShadowBias { pub depth_m: f32, pub slope: f32, pub max_m: f32, pub normal_offset_texels: f32 }

// --- what the module tells (state readable by commands, PIL-4) ---
pub struct LightShadowState {
    pub light: LightId, pub rank: u32, pub rung: ShadowRungKind, pub previous: Option<ShadowRungKind>,
    pub fade_permille: u16, pub tile_texels: u16, pub update_period: u8,
    pub bytes: u64, pub reason: Option<DegradeReason>, pub content_version: u64,
}
pub enum DegradeReason { Memory, Time, NoTileFree, OutOfRange, Blocked(BlockedRung) }
pub enum BlockedRung { PagesNotInThisBuild, CapabilityMissing(NameKey) }
pub struct ShadowsStatus { /* budget (ms model, measured, memory), counts per rung, cascades per view with
                              their size and reached density, atlas occupancy, passes recorded last image */ }

// --- the module (state off the image; one per device) ---
pub struct ShadowsModule { /* table of records, atlas allocator, cascade sets per view, versions, budget model */ }
impl ShadowsModule {
    pub fn status(&self) -> ShadowsStatus;
    pub fn light(&self, light: LightId) -> Option<LightShadowState>;
    pub fn lights(&self, out: &mut Vec<LightShadowState>);                 // command side, off the image
    pub fn visibility_binding(&self) -> VisibilityBinding;                 // what a caller of shadow_visibility binds
    pub fn request_top_down(&mut self, request: TopDownRequest) -> Result<TopDownId, ShadowError>;  // weather, effects
    pub fn release_top_down(&mut self, id: TopDownId) -> Result<(), ShadowError>;
    pub fn freeze_cache(&mut self, frozen: bool);                          // inspection (brief): nothing is redrawn
    pub fn invalidate(&mut self, scope: InvalidateScope) -> u32;           // returns tiles marked
}
pub struct VisibilityBinding { pub table: BindIndex, pub matrices: BindIndex, pub atlas: BindIndex,
                               pub cascades: BindIndex, pub tile_tables: BindIndex, pub transmittance: BindIndex,
                               pub version: u64 }
pub struct TopDownRequest { pub extent_m: f32, pub resolution: u32, pub owner: NameKey }
define_handle! { pub struct TopDownId; }
pub enum InvalidateScope { All, Light(LightId), Region { min: DVec3, max: DVec3 } }

// GPU record, generated from shaders/visibility.slang (32 bytes, §3.10)
#[repr(C)] pub struct ShadowRecord { /* generated */ }

pub enum ShadowError { /* each with its code, shadows.*: unknown_light, rung_blocked, top_down_refused, ... */ }
```

L'interface Slang (§3.10) : `ShadowQuery`, `shadow_visibility`, et la variante neutre, dans le fichier
d'interface demandé à `014` (`R-OCI-1`) ; l'implémentation dans `t3dd_shadows/shaders/visibility.slang`.

### 4.2 `t3dd_sky`

```rust
#[derive(Component, Reflect)]
pub struct SkyMedium {
    pub planet: PlanetDesc,                 // ground radius, top altitude, ground albedo
    pub air: AirLayer,                      // Rayleigh scattering RGB (per metre), scale height
    pub aerosols: [AerosolLayer; 2],        // scattering, absorption, scale height, phase
    pub ozone: OzoneLayer,                  // absorption RGB, tent centre and width
    pub height_fog: [HeightFogLayer; 2],    // base density, base height, falloff per metre, albedo, phase
    pub preset: Option<AssetRef>,           // earth_clear, sea_mist, ...
}
pub enum PhaseDesc { HenyeyGreenstein { g: f32 }, DoubleHenyeyGreenstein { g0: f32, g1: f32, mix: f32 }, Table(AssetRef) }

#[derive(Component, Reflect)]
pub struct CelestialClock { pub utc: CivilDateTime, pub latitude_deg: f64, pub longitude_deg: f64,
                            pub time_scale: f32, pub mode: CelestialClockMode }
pub enum CelestialClockMode {   // our own name: t3dd_frame has a ClockMode
    Astronomical, Manual { sun_dir: Vec3, moon_dir: Option<Vec3> } }

#[derive(Component, Reflect)]                       // in t3dd_sky: the sun and the other bodies (DEC-349); 015 imports it from t3dd_sky
pub struct CelestialLight { pub role: CelestialRole, pub angular_diameter_deg: f32, pub limb_darkening: bool,
                            pub illuminance_lux: f32, pub colour: LinearRgb }   // illuminance outside the atmosphere
pub enum CelestialRole { Sun, Moon, Other }

#[derive(Component, Reflect)]
pub struct CloudLayer { pub base_m: f32, pub thickness_m: f32, pub kind: CloudKind, pub coverage: CoverageSource,
                        pub density_scale: f32, pub drift: f32, pub profile: Option<AssetRef>, pub flat: bool }
pub enum CloudKind { Cumulus, Stratus, Altocumulus, Cirrus }
pub enum CoverageSource { Weather { channel: u8 }, Constant(f32) }

pub struct SkyModule { /* tables, versions, altitude buckets, capture state */ }
impl SkyModule {
    pub fn status(&self) -> SkyStatus;
    pub fn sky_ambient(&self) -> SkyAmbientOutputs;          // for lumiere-indirecte, fog, clouds, transparency
    pub fn veil_binding(&self, view: ViewKey) -> VeilBinding;
    pub fn register_near_veil(&mut self, source: Box<dyn NearVeilSource>) -> Result<(), SkyError>;  // fog_volume
    pub fn request_capture(&mut self) -> CaptureTicket;   // command sky.ambient.capture
}
pub struct SkyAmbientOutputs { pub sh: BufferId, pub cube: TextureId, pub version: u64 }
pub struct VeilBinding { pub far_inscatter: BindIndex, pub far_transmittance: BindIndex, pub far_range_m: f32,
                         pub near: Option<NearVeilBinding>, pub version: u64 }
pub trait NearVeilSource: Send + Sync + 'static {   // cold boundary: called off the image
    fn binding(&self, view: ViewKey) -> Option<NearVeilBinding>;
}
pub struct NearVeilBinding { pub integrated: BindIndex, pub far_m: f32, pub slice_law: u32 }
```

Fonctions Slang publiées par `sky` : `atmosphere_light_transmittance`, `cloud_transmittance`,
`far_veil`, `compose_veil` (formule de §3.26), `sky_radiance`.

### 4.3 `t3dd_weather`

```rust
#[repr(C)] pub struct WeatherTile { /* 16 bytes, §3.40; generated from shaders/weather.slang */ }
#[derive(Clone, Copy, PartialEq, Eq, Hash)] pub struct TileCoord { pub x: i64, pub z: i64 }

#[derive(Component, Reflect)] pub struct WeatherClimate { pub coverage: [f32; 2], pub wind_mps: [f32; 2], pub gust_mps: f32, pub air_temperature_c: f32,
                                                          pub humidity: f32, pub seed: u64, pub cell_spawn_per_hour: f32 }
#[derive(Component, Reflect)] pub struct WeatherCell { pub centre: DVec2, pub radius_m: f32, pub kind: CellKind,
                                                       pub life_s: f32, pub age_s: f32, pub seed: u64 }
pub enum CellKind { Shower, Storm, CumulusCongestus, Cumulonimbus, FogBank, GustVortex }
#[derive(Component, Reflect)] pub struct WeatherRegion { pub shape: RegionShape, pub overrides: WeatherOverrides, pub blend_m: f32 }
#[derive(Component, Reflect)] pub struct WeatherState { /* active tiles, saved with the scene */ }

pub struct WeatherQueries { /* read-only view of the published tiles, lock-free (frame.md slots) */ }
pub struct GroundWater { pub wetness: f32, pub standing_water: f32 }   // tile values, 0 to 1 (§3.43)
pub struct SnowCover { pub depth_m: f32, pub water_equivalent_mm: f32, pub age_h: f32 }   // §3.43 bis
#[repr(C)] pub struct GroundTile { /* 8 bytes: snow water equivalent, snow age, air temperature, reserved; generated from shaders/weather.slang */ }
impl WeatherQueries {
    pub fn tile_at(&self, at: DVec2) -> WeatherTile;
    pub fn wind_at(&self, at: DVec3, time_s: f64) -> Vec3;   // vortices of gust_vortex cells included
    pub fn snow_cover_at(&self, at: DVec2) -> SnowCover;
    pub fn wind_calm(&self) -> bool;                        // the fact weather_wind_calm
    pub fn ground_water_at(&self, at: DVec2) -> GroundWater;  // tile values: wetness and standing water, 0 to 1
}
pub struct WeatherModule { /* systems, window, versions */ }
impl WeatherModule { pub fn status(&self) -> WeatherStatus; pub fn window_binding(&self) -> WeatherWindowBinding; }
pub struct WeatherWindowBinding { pub tiles: BindIndex, pub ground: BindIndex, pub origin: TileCoord, pub ripples: BindIndex,
                                  pub top_down: Option<BindIndex>, pub version: u64 }
```

Fonctions Slang publiées : `weather_tile`, `wind_at`, `wetness_at` (§3.43), `snow_at` (§3.43 bis), `rain_haze`.
Événements : `weather.cell_born`, `weather.cell_died`, `weather.lightning`, `weather.tile_changed` (agrégé
par pas).

### 4.4 `t3dd_fog_volume`, `t3dd_clouds_volume`

```rust
#[derive(Component, Reflect)]
pub struct FogVolume { pub shape: FogShape, pub density: f32, pub albedo: LinearRgb, pub g: f32,
                       pub edge_fade_m: f32, pub emission: LinearRgb }
pub enum FogShape { Box { half_extent: Vec3 }, Ellipsoid { radii: Vec3 }, DensityTexture { texture: AssetRef, half_extent: Vec3 } }
pub struct FogVolumeModule { /* per-view grids, histories, dirty columns */ }
impl FogVolumeModule { pub fn status(&self) -> FogStatus; }      // registers itself as the NearVeilSource of sky

pub struct CloudsVolumeModule { /* brick pool, per-cell grids */ }
impl CloudsVolumeModule { pub fn status(&self) -> CloudsVolumeStatus; }
```

### 4.5 `t3dd_transparency`

```rust
pub enum TransparencyMethod { Auto, TileExact, Weighted, Sorted, ExtinctionGrid /* code written by 026, DEC-341 */ }
// the list of methods lives in TR/src/methods.rs (lot L16); 026 adds the line of ExtinctionGrid's implementation
pub enum TransparencyClass { Default, HeroGlass, Effect }       // stored in 015's material table (R-OCI-6)
pub struct TransparencyModule { /* method in effect, refusals, last visible count */ }
impl TransparencyModule {
    pub fn status(&self) -> TransparencyStatus;                  // method wanted and in effect, reason, counts, cost
    pub fn layer_binding(&self, view: ViewKey) -> Option<TransparentLayerBinding>;   // for 032
}
pub struct TransparentLayerBinding { pub layer: DeclaredTexture, pub velocity: Option<DeclaredTexture> }
```

### 4.6 `t3dd_final_image`, `t3dd_camera_effects`

```rust
#[repr(C)] pub struct ExposureState { pub pre_current: f32, pub pre_previous: f32, pub exposure: f32, pub version: u32 }  // 16 bytes, 032 §3.5

#[derive(Component, Reflect)]                                    // on the scene, or on a camera to override
pub struct ImageGrading { pub white_balance_k: f32, pub tint: f32, pub saturation: f32, pub contrast: f32,
                          pub lift: LinearRgb, pub gamma: LinearRgb, pub gain: LinearRgb,
                          pub tables: [Option<GradingTableRef>; 4] }
pub struct GradingTableRef { pub table: AssetRef, pub weight: f32 }   // a .cube file imported as an asset

pub struct FinalImageModule { /* exposure buffers per view, grading table and its version, bloom pyramid desc */ }
impl FinalImageModule {
    pub fn status(&self, view: ViewKey) -> FinalImageStatus;
    pub fn exposure_binding(&self, view: ViewKey) -> ExposureBinding;       // read by lighting, 032
    pub fn exposure_settle_images(&self) -> u32;                           // the fact asked by 032 (R-U6)
    pub fn capture(&mut self, view: ViewKey, stage: ImageStage, path: &str, profile: Option<OutputProfileName>) -> Result<CaptureTicket, FinalImageError>;  // 367 (c)
    pub fn final_pass_inputs(&self, view: ViewKey) -> FinalPassInputs;     // for present (R-OCI-9, R-OCI-10)
}
pub struct ExposureBinding { pub state: BufferId, pub fallback: bool }
pub enum ImageStage { BeforeFinish, AfterExposure, AfterBloom, Final }
pub struct FinalPassInputs { pub grading: Option<BindIndex>, pub curve: OutputCurve, pub dither: BindIndex, pub version: u64 }
pub enum OutputCurve { Neutral, PeakAdaptive { channel_mix: f32, shoulder: f32 }, None }

#[derive(Component, Reflect, Animatable)]                        // on a camera; animatable by 367's tracks
pub struct CameraLens { pub focal_mm: f32, pub f_number: f32, pub focus_m: f32, pub sensor_mm: [f32; 2],
                        pub blades: u8, pub shutter: Shutter }
pub enum Shutter { Angle { degrees: f32 }, Seconds(f32), FrameFraction { open: Rational, length: Rational } }   // 367 (a)

#[derive(Component, Reflect, Animatable)]                        // §3.72; in t3dd_final_image
pub struct ImageZone { pub shape: ZoneShape, pub priority: i32, pub weight: f32, pub fade_m: f32,
                       pub overrides: ImageOverrides }
pub enum ZoneShape { Everywhere, Box { half_extent: Vec3 }, Sphere { radius_m: f32 }, Capsule { half_height_m: f32, radius_m: f32 } }
pub struct ImageOverrides { /* one Option<T> per field of §3.72 (exposure, grading, bloom, fog scales, camera effects, effect weights); None touches nothing */ }

#[derive(Component, Reflect)]                                    // §3.73; on the scene, or on a camera
pub struct ImageEffectStack { pub effects: Vec<ImageEffectSlot> } // bounded by image.effects slots, filled off the image
pub struct ImageEffectSlot { pub effect: AssetRef, pub anchor: EffectAnchor, pub order: i16, pub weight: f32,
                             pub half_resolution: bool, pub params: AssetRef }
pub enum EffectAnchor { Scene, Display }                          // image_effects_scene, image_effects_display
pub struct ImageEffectDecl { /* recipe of 013, declared reads (colour, depth, motion, surface, exposure), writes, params layout */ }

impl FinalImageModule {
    pub fn zone_result(&self, view: ViewKey) -> ZoneResult;          // blended values and version (§3.72)
    pub fn explain_zone(&self, view: ViewKey, field: Option<NameKey>) -> ZoneExplanation;
}
```

## 5. Modèle d'exécution

### 5.1 Processeur

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| systèmes de la météo (avancer les cellules, écrire les tuiles, faire évoluer le sol, retirer) | piste du monde, systèmes ECS parallèles, au pas `weather.step_s` | seulement s'il y a une cellule, une tuile humide ou une région changée | accès déclarés (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) ; aucune attente |
| horloge céleste (directions du soleil et de la lune) | piste du monde | à chaque pas où l'heure change | idem |
| publication des tuiles changées et des directions | publication du pas (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.9) | à chaque pas qui a changé quelque chose | emplacements de frame, sans verrou |
| rang des lumières, échelles, budget, versions des ombres | consommateur au point de service, avant `PlanImageTask` (même place que `SceneIntake` de `014`) | si la caméra a passé son pas, si une lumière, un réglage ou une région a changé | lecture du modèle de coût (horodatages relus en différé) |
| faits du ciel, des nuages, du brouillard, de l'exposition | même consommateur | à chaque image demandée | — |
| construction des contributions (sections, passes) | hors de l'image, quand un réglage ou un module change | rare | `012` la recompile en fond |
| envoi des tuiles météo, des enregistrements d'ombre changés | anneau d'envoi de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | seulement les octets changés | — |

**Aucun travail par objet.** Le processeur ne parcourt aucune liste d'objets pour les ombres (EX-2) : il ne
voit que des lumières (`L`), des tranches, des cases et des compteurs de région.

### 5.2 Carte : les passes, une par une

| Passe | Section | Module | Lancement | Allumée par | Asynchrone candidate |
|-------|---------|--------|-----------|-------------|:---:|
| `weather_upload` | `Scene` | `weather` | copie | `weather_window_version` | non |
| `sky_tables_medium` | `Scene` | `sky` | calcul, 2 lancements | `medium_version` | oui |
| `sky_view_and_far_veil` | `Scene` | `sky` | calcul | `sun_step`, `altitude_step`, `medium_version`, brume | oui |
| `clouds_light_grid` | `Scene` | `sky` | calcul, 4 tranches par image | soleil, couverture | oui |
| `clouds_far_panorama` | `Scene` | `sky` | calcul, 1/16 par image | couche, soleil | oui |
| `sky_ambient_capture` | `Scene` | `sky` | rendu et calcul, une face par image | seuil de la lumière du ciel | oui (filtrage) |
| `clouds_volume_bricks` | `Scene` | `clouds_volume` | calcul, réparti | naissance ou stade d'une cellule | oui |
| `atlas_clear_dirty`, vues d'ombre des cases sales | `Scene` | `shadows` | dessins indirects | version de case | non |
| `shadow_dirty_tiles` | `Scene` / `Shadows` | `shadows` | calcul | journal de scène dans la portée | non |
| vues d'ombre des tranches sales, bandes neuves | `Shadows` | `shadows` (tramage de `014`) | dessins indirects | version de tranche | non |
| `top_down_view` | `Shadows` | `shadows` pour `weather` | dessins indirects | pluie proche, région sale | non |
| `contact_shadows` | `Shadows` | `shadows` | calcul plein écran | la vue tourne, une lumière rangée a un contact | non |
| `clouds_trace`, `clouds_reconstruct` | `Atmosphere` | `sky` (+ `clouds_volume`) | calcul | vue ou nuages qui bougent | non |
| `fog_bin`, `fog_inject`, `fog_scatter`, `fog_integrate` | `Atmosphere` | `fog_volume` | calcul, colonnes sales ou tout | `fog_converged` faux | oui (injection) |
| `atmosphere_compose` | `Atmosphere` | `sky` | plein écran | la vue tourne | non |
| `translucent_sort`, `translucent_draw`, `translucent_resolve`, `translucent_merge`, `scene_copy` | `Translucent` | `transparency` | dessins indirects et calcul | `transparent_visible` | non |
| `dof_*`, `motion_blur_*` | `Finish` | `camera_effects` | calcul | module actif, vue qui tourne | non |
| `finish_reduce0` (+ histogramme), `bloom_down`, `bloom_up` | `Finish` | `final_image` | calcul | la vue tourne | oui |
| `exposure_update` (dans `Finish`) ; `exposure_prior` (dans `Shadows`, avant `Lighting`) | `Finish`, `Shadows` | `final_image` | calcul, un groupe | la vue tourne, exposition non posée | non |
| `finish_apply` | `Finish` | `final_image` | calcul | la vue tourne | non |
| `grading_table_build` | `Scene` | `final_image` | calcul | version de l'étalonnage | oui |

Toutes ces passes sont `optional` et déclarent tous leurs pipelines (`013`, C-3). Aucune barrière n'est
écrite à la main (D8) : le graphe les déduit des usages.

### 5.3 Ce qui tourne en parallèle, et les points de synchronisation

- Les tables du ciel, la grille de lumière et le filtrage de la capture recouvrent la géométrie sur une file
  de calcul quand la politique mesurée de `012` l'a choisi.
- Les vues d'ombre des tranches et des cases sont tramées dans le même lancement d'élimination que les autres
  vues de la sortie (`014` §3.8 : une dimension par vue).
- **Seul point de synchronisation propre à ce design** : l'éclairage d'une vue attend ses vues d'ombre et son
  masque de contact (usage de lecture, déduit par le graphe). Il est voulu : l'ombre précède la lumière.
- Les relectures (horodatages pour le modèle de coût, exposition mesurée pour les outils, dernière liste
  transparente visible) passent par des emplacements de relecture en différé, jamais attendus.

## 6. Mémoire

### 6.1 Règles

- **Zéro allocation par image** dans tous les systèmes et toutes les passes (C-2). Réserves fixées au
  chargement du niveau de rendu ou à l'allumage d'un module, hors de l'image ; un changement de niveau
  réalloue hors de l'image, pendant que le graphe recompile en fond.
- **Rien ne grandit sans être compté** : la table creuse des tuiles météo actives a une capacité
  `weather.tiles.max_active` réservée ; au-delà, les tuiles les plus lointaines retournent au climat, compté
  et dit (`weather.tiles_dropped`).
- **Transitoires recouverts** : cibles de WBOIT, pyramide du bloom, cibles de trace des nuages au-delà de
  l'historique, masques de contact : transitoires du graphe, recouverts par alias (`012` §3.8).
- **Quand rien ne change** : aucune mémoire n'est touchée ; les caches et les tables restent.

### 6.2 Ce que chaque niveau réserve (calcul, sortie et rendu en 1 920 × 1 080)

| Ressource | `minimal` | `bas` | `moyen` | `haut` | `sans plafond` | Remarque |
|-----------|-----------|-------|---------|--------|----------------|----------|
| tranches du soleil, couche statique (par vue) | 1 × 1 024² D16 = 2 Mio | ≤ 2 tranches, ≤ 16 Mio | ≤ 3, ≤ 24 Mio | ≤ 4, ≤ 32 Mio | ≤ 6, D32F, ≤ 128 Mio | taille par tranche (§3.13) ; plafond = budget |
| réserve mobile des tranches | 25 % | 25 % | 25 % | 25 % | 25 % | `shadows.sun.dynamic_tile_share` |
| tranche `far` | — | 1 024² = 2 Mio | 2 048² = 8 Mio | 2 048² = 8 Mio | 4 096² D32F = 64 Mio | |
| atlas des lumières locales | 2 048² = 8 Mio | 4 096² = 32 Mio | 4 096² = 32 Mio | 8 192² = 128 Mio | 8 192² D32F = 256 Mio | réservé entier |
| cases de transmittance colorée | — | — | 4 Mio | 8 Mio | 16 Mio | dans le budget |
| **budget mémoire des ombres** (`shadows.budget.memory_mib`) | 16 | 64 | 80 | 192 | 384 | plafond tenu |
| tables du ciel (milieu, vue, voile lointain × 4 paliers) | 2 Mio | 4 Mio | 4 Mio | 4 Mio | 8 Mio | transmittance 128 Kio ; vue 256 Kio ; voile 768 Kio par palier |
| capture de la lumière du ciel (double tampon) | 0,7 Mio | 1,4 Mio | 2,8 Mio | 2,8 Mio | 11 Mio | 64 à 256 de côté |
| nuages : bruits, détail, profils | 8,4 Mio | 8,4 Mio | 8,4 Mio | 8,4 Mio | 8,4 Mio | 128³ + 32³ RGBA8, 512² R8 |
| nuages : grille de lumière | 0,5 Mio | 1 Mio | 2 Mio | 2 Mio | 4 Mio | 128 à 256 × 256 × 16 à 32, R16F |
| nuages : trace, historique, table lointaine | 6 Mio | 8 Mio | 11 Mio | 14 Mio | 28 Mio | à la définition de trace |
| nuages en volume : briques | — | — | — | 64 Mio | 128 Mio | `clouds_volume.pool_mib` |
| météo : fenêtre, anneaux, carte du dessus | 1,2 Mio | 2,2 Mio | 2,2 Mio | 2,2 Mio | 8,2 Mio | carte du dessus 1 024² D16 = 2 Mio |
| volume de froxels (4 volumes) | — | — | 14 Mio | 29,5 Mio | 133 Mio | 8 octets par cellule (§3.48) |
| transparence (transitoires) | 21 Mio | 21 Mio | 21 Mio | 21 Mio | 21 Mio | WBOIT ; `tile_exact` : 0 en mémoire globale |
| couche transparente et sa vitesse (transitoires) | 25 Mio | 25 Mio | 25 Mio | 25 Mio | 25 Mio | RGBA16F + RG16F |
| fin d'image : pyramide, histogramme, état, table | 6 Mio | 8 Mio | 11 Mio | 11 Mio | 12 Mio | table 33³ RGBA16F = 281 Kio |

**Comparaison avec Unreal (calcul, même format, même écran).** Volume de brouillard : 3 à 5 volumes
d'environ 33 Mo chez Unreal (`001` §7), contre 29,5 Mio pour les quatre volumes du niveau `haut`. Cache
d'ombre des lumières locales : 150 Mo de plafond chez Unreal (`001` §4.3), sans plafond de temps ; ici un
budget complet de 192 Mio au niveau `haut`, temps compris. Ce sont des calculs : `B-oci-8` et `B-oci-12`
publient les mesures.

### 6.3 Ce que coûte un état immobile

| Domaine | Processeur par image | Carte par image |
|---------|----------------------|-----------------|
| ombres | lecture des versions : quelques comparaisons par lumière visible | 0 passe |
| ciel et tables | lecture de trois faits | 0 passe |
| nuages | lecture des faits des couches | 0 passe si aucun vent |
| météo | rien si aucune tuile active (piste endormie) | 0 envoi |
| brouillard | lecture du fait de gel | 0 passe après convergence |
| transparence | lecture d'un compte | 0 passe si aucun transparent |
| fin d'image | lecture du fait de pose | 0 passe quand la vue est figée |

C'est la cible de C-5 pour ce design ; `bench/scene-immobile-gpu` la mesure avec chaque module actif.
