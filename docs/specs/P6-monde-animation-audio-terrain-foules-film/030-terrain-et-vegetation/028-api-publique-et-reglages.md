# Terrain et végétation — 4. API publique ; 9 (suite). Réglages et constantes
Index : [Sommaire et validation](020-terrain-et-vegetation-sommaire-et-validation.md)

## 4. API publique

Esquisses, en anglais comme le code. Aucun générique public entre crates : types concrets, traits objets aux frontières
froides (installation, cuisson). Les structures partagées entre Rust et shaders (`TileHeader`, `PlantRecord`, `BladeRecord`,
`TerrainOp`, les arguments des passes) sont **écrites en Slang et générées** en Rust (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` §3.7), leur
empreinte vérifiée au chargement.

```rust
// t3dd_terrain — module `terrain` (processor side; no GPU)
#[derive(Component, Reflect)] pub struct Terrain {
    pub source: AssetRef,                 // the .terrain source folder (§3.18)
    pub palette: AssetRef,                // TerrainPalette
    pub origin: CellKey,                  // level-0 cell of the minimal corner
    pub extent_cells: [u32; 2],
}
pub struct TileHeader { /* 32 bytes, generated from shaders/terrain_tile.slang (§3.18 table) */ }
pub struct HeightTile<'a> { pub header: TileHeader, pub q: &'a [u16], pub material: &'a [u16], pub holes: &'a [u32],
                            pub second: Option<(&'a [u16], &'a [u8])> }
impl HeightTile<'_> {
    pub fn decode(&self, i: u32, j: u32) -> f32;              // exact (offset_steps + q) * 2^step_exp (§3.14)
    pub fn quad_material(&self, i: u32, j: u32) -> u16;       // the one rule of §3.33
    pub fn is_hole(&self, i: u32, j: u32) -> bool;
}
pub struct QuantizedTile { pub header: TileHeader, pub q: Vec<u16> }   // cook only, never in a frame
pub fn quantize_tiles(heights: &TileNeighborhood<'_>, min_step_exp: i8) -> Result<QuantizedTile, TerrainError>; // edge rule (§3.14)
pub struct TileNeighborhood<'a> { /* the f64 composite of a tile and the edge samples of its eight neighbours */ }

#[derive(Clone, Copy)] pub struct PaletteEntry {
    pub material: MaterialId,             // 015, 32 bits
    pub physics_material: PhysicsMaterialId, // 027, 16 bits
    pub height_blend_m: f32, pub triplanar: bool, pub far_color: [u8; 3],
    pub grass: [(GrassSpeciesId, u8); 4], pub walkable: bool,
    pub deformable: Option<Deformable>, pub tint_variation: u8,
    pub displacement_m: f32, pub displacement_mid: f32,   // relief fin (§3.25 bis): amplitude of the material height map; 0 = flat
}
pub struct Deformable { pub max_trace_m: f32, pub stiffness: f32 }

#[repr(C)] pub struct TerrainOp { /* 32 bytes, §3.32 table; generated from shaders/terrain_op.slang */ }
pub enum OpKind { Crater, Raise, Flatten, Imprint, Paint, Hole, Raster }
pub fn rasterize_ops(tile: CellKey, level: u8, ops: &[TerrainOp], out: &mut DeltaTile);  // integer, deterministic (§3.32)
pub struct DeltaTile { /* i32 per sample in DELTA_UNIT, material override u16, hole set/clear bits */ }

pub struct GroundQuery { /* Send + Sync view of the processor copies, read without lock (published at the service point) */ }
pub struct GroundSample { pub height_m: f64, pub normal: Vec3, pub slope_deg: f32, pub material: u16,
    pub second: Option<(u16, u8)>, pub physics_material: PhysicsMaterialId, pub hole: bool,
    pub loaded: GroundLoad, pub level: u8, pub trace_m: f32,     // snow depth: 024's weather query (DEC-351)
    pub drawn_minus_solid_m: f32 }                               // §3.25 bis: drawn ground (displaced) minus collision ground
pub enum GroundLoad { Active, Resident, Absent }
#[derive(Clone, Copy)] pub enum GroundField { Height, Normal, Material, Physics, Hole, Trace }
impl GroundQuery {
    pub fn sample(&self, points: &[WorldPosition], fields: GroundFields, out: &mut [GroundSample]); // batch, no allocation
}
pub struct GroundFields(u8);              // bit set of GroundField

pub fn project_terrain_cell(source: &CellSource<'_>, delta: Option<&CellDelta<'_>>, out: &mut CreationBatch); // pure (R-TV-8)
pub fn nav_geometry(cell: CellKey, query: &GroundQuery, out: &mut NavGeometry) -> Result<(), TerrainError>; // R-TV-13

#[derive(Component, Reflect)] pub struct ContactPusher { pub radius_m: f32, pub height_m: f32, pub strength: f32, pub leaves_trace: bool }

pub enum TerrainError { /* each with its code, terrain.*: overlap, out_of_exact_range, layer_locked, tile_absent, … */ }

// t3dd_terrain — module `terrain_edit` (editor and tools only)
pub struct TerrainLayer { pub name: NameKey, pub strength: f32, pub locked: bool, pub visible: bool, pub mask: LayerMask }
pub enum LayerMask { None, Painted(AssetRef), Altitude { min_m: f64, max_m: f64, fade_m: f32 }, Slope { min_deg: f32, max_deg: f32, fade_deg: f32 } }
pub enum BrushTool { Raise, Lower, Smooth, Flatten, Ramp, Noise, Terrace, Mirror, ErodeThermal, ErodeWater, Paint(u16), Hole(bool) }
pub struct BrushStroke<'a> { pub tool: BrushTool, pub layer: LayerId, pub path: &'a [StrokePoint], pub radius_m: f32,
                             pub strength: f32, pub falloff: Falloff }
pub struct StrokePoint { pub at: WorldPosition, pub pressure: f32 }
pub enum Falloff { Smooth, Linear, Sphere, Tip }
pub struct StrokeReport { pub tiles: u32, pub blocks: u32, pub millis: f32 }
pub fn apply_stroke(source: &mut TerrainSourceEdit, stroke: &BrushStroke<'_>, tasks: &TaskContext) -> Result<StrokeReport, TerrainError>;
pub struct TerrainSpline { /* points (f64), tangents, widths, kind, effects, water flag (§3.35) */ }

// t3dd_terrain_render — modules `terrain_render`, `terrain_contact`, `terrain_horizon`
pub struct TerrainRender { /* per device: tile atlas, tile table, node bounds, history bits per view, settings snapshot */ }
impl TerrainRender {
    pub fn residency_client(&mut self) -> &mut dyn ResidencyClient;   // 017
    pub fn geometry_source(&self) -> GeometrySourceDecl;              // R-TV-1 (type of 014)
    pub fn facts(&self) -> TerrainFacts;                              // terrain_version, contact_version (§3.9)
}
pub struct TerrainFacts { pub terrain_version: u64, pub contact_version: u64 }
// Slang, published: terrain_height_at, terrain_ground_at, terrain_triangle, terrain_previous_triangle,
//                   terrain_surface_key, contact_at, terrain_horizon_visibility,
//                   terrain_drawn_height (base + displacement, §3.25 bis)

// t3dd_vegetation — module `vegetation`
pub struct PlantSpecies { /* §3.37 table */ }
#[repr(C)] pub struct PlantRecord { /* 16 bytes, §3.38 table; generated from shaders/plant_record.slang */ }
pub struct PlacementRule { /* nodes and edges, in data (§3.39) */ }
pub enum Executor { Heavy, Light }
pub fn run_rule(rule: &PlacementRule, cell: CellKey, seed: u64, ground: &GroundQuery, executor: Executor,
                out: &mut RuleOutput) -> Result<RuleReport, VegetationError>;   // out reserved by the caller; deterministic
pub struct RuleOutput { pub plants: Vec<PlantRecord>, pub objects: Vec<ObjectPlacement> }
pub struct ObjectPlacement { pub asset: AssetRef, pub at: PlacementF32 /* relative to the cell */, pub rank: u32, pub seed: u64,
                             pub footprint_m: f32, pub interactive: bool }   // spawned by the cell service of « monde ouvert » (R-TV-20)
pub fn project_vegetation_cell(source: &CellSource<'_>, delta: Option<&CellDelta<'_>>, out: &mut CreationBatch); // pure (R-TV-8)
pub enum DugGroundMode { Follow { threshold_m: f32, beyond: DugBeyond }, Stay }
pub enum DugBeyond { Fall, Vanish }
pub fn bake_impostor(variants: &[MeshData<'_>], params: &ImpostorParams) -> Result<ImpostorAtlas, VegetationError>; // CPU raster, same bytes

// t3dd_vegetation_render — module `vegetation_render`
pub struct VegetationRender { /* per device: registry, cell table, impostor atlas, history bits per view */ }
impl VegetationRender {
    pub fn residency_client(&mut self) -> &mut dyn ResidencyClient;
    pub fn geometry_sources(&self) -> [GeometrySourceDecl; 2];       // plant, impostor
    pub fn shading_class(&self) -> ShadingClassDecl;                  // thin_foliage (015, R-TV-3)
    pub fn facts(&self) -> VegetationFacts;
}
pub struct VegetationFacts { pub vegetation_version: u64, pub foliage_animated: bool }

// t3dd_grass — module `grass`
pub struct GrassSpecies { /* §3.49 table */ }
#[repr(C)] pub struct BladeRecord { /* 24 bytes, §3.48; generated from shaders/blade.slang */ }
pub struct GrassModule { /* per device: lists sized by grass.max_blades, regulator state, timings */ }
impl GrassModule {
    pub fn geometry_source(&self) -> GeometrySourceDecl;             // grass
    pub fn status(&self) -> GrassStatus;                              // path, cap, regulator, last image
}
pub enum GrassPath { Auto, Instances, Indices, Mesh, WorkGraph, Reduced }
```

`CellKey`, `AssetRef`, `Component`, `Reflect`, `CreationBatch` viennent d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; `CellSource`, `CellDelta` de
`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.1 ; `WorldPosition`, `Vec3` de `t3dd_math` ; `NameKey` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; `TaskContext` d'`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` ;
`ResidencyClient` de `017` ; `MeshData` de `014` (`t3dd_geometry`) ; `MaterialId`, `ShadingClassDecl` de `015` ;
`PhysicsMaterialId` de `027` ; `GeometrySourceDecl` est la demande `R-TV-1` à `014`.

**Les sortes d'exécution de `017`** (`RuntimeKind`) : `terrain_tile` (préparation : vérifie la somme de contrôle, défait les
lignes prédites ; installation : atlas), `vegetation_cell` (préparation : lit les fiches cuites, lance la règle légère,
estampe ; installation : registre), `impostor` (installation : atlas d'imposteurs).

**Les sortes de cuisson de `018`** : `terrain_tile` (pas `compose`, `quantize`, `pyramid`, `horizon`, `stamp`),
`vegetation_cell` (pas `heavy_rule`), `impostor` (pas `bake`), `grass_layer` (pas `encode`), `terrain_palette`,
`plant_species`, `placement_rule` (pas `validate`). Chacune est déterministe à l'octet (DEC-328 Q-8).

### 4.1 Événements

Sujets de la grammaire de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3 (`domaine.evenement`). Tous partent au point de service, regroupés, jamais un
par image ; aucun ne coûte quand personne n'écoute (PIL-12).

| Sujet | Données | Quand |
|---|---|---|
| `terrain.created`, `terrain.destroyed` | terrain | création, retrait |
| `terrain.modified` | terrain, cellules, rectangle, origine (`edit`, `op`, `spline`, `import`) | trait fini, opération appliquée au pas, spline changée |
| `terrain.cooked` | terrain, tuiles, octets, ms | fin d'une cuisson |
| `terrain.palette_changed` | terrain, indices | palette modifiée |
| `terrain.tile_rejected` | clé, raison | somme de contrôle ou version refusée |
| `terrain.lod_range_raised` | vue, portée demandée, portée prise | condition de grain fausse |
| `terrain.residency_over_budget` | octets voulus, budget | le budget de la carte ne tient pas les tuiles voulues |
| `vegetation.species_changed` | espèces | table modifiée |
| `vegetation.instances_changed` | cellules, nombre | ajout, retrait, peinture, règle lancée |
| `vegetation.felled` | cellule, rang, entité née | abattage ou sol creusé au-delà du seuil |
| `vegetation.impostor_ready` | espèce | cuisson de l'imposteur finie |
| `vegetation.cap_reached` | vue, plafond | plus de plantes que `vegetation.max_plants_per_image` |
| `grass.species_changed`, `grass.layer_changed` | espèces, cellules | réglage ou peinture |
| `grass.cap_reached` | vue, plafond, brins refusés | plafond de brins atteint (EX-52) |
| `grass.regulating` | facteur courant, budget, temps mesuré | le régulateur agit ou cesse d'agir (EX-51) |

### 4.2 Codes d'erreur

| Code | Sens | Ce qu'il faut corriger |
|---|---|---|
| `terrain.overlap` | deux terrains sur une même cellule | déplacer ou réduire l'étendue |
| `terrain.out_of_exact_range` | une tuile ne se décode pas exactement en `f32` | la cuisson a monté le pas ; relief extrême à vérifier |
| `terrain.layer_locked` | trait sur une couche verrouillée | déverrouiller (`terrain.layer.set`) |
| `terrain.tile_absent` | requête sur une tuile non chargée | attendre `loaded`, ou lire un niveau plus grossier |
| `terrain.palette_full` | plus d'entrées que `terrain.palette.max_entries` | relever le réglage |
| `terrain.import_format` | fichier d'import illisible ou de format inconnu | formats admis : `exr`, `png16`, `raw16` avec description |
| `terrain.op_out_of_range` | écart au-delà de 2³¹ unités ou rayon nul | réduire la profondeur ou le rayon |
| `terrain.needs_streaming` | module `terrain_render` sans module `streaming` | prendre `streaming` |
| `vegetation.needs_terrain` | module `vegetation` sans module `terrain` | prendre `terrain`, ou poser les plantes comme instances de `014` |
| `vegetation.species_unknown` | espèce absente de la table | créer l'espèce |
| `vegetation.size_out_of_envelope` | taille hors de l'enveloppe en mode `refuse` | corriger l'échelle ou l'enveloppe sourcée |
| `vegetation.rule_invalid` | graphe incohérent (nœud sans entrée, type faux) | `vegetation.rule.check` nomme le nœud |
| `grass.path_unsupported` | chemin forcé que le matériel ne porte pas | choisir `auto` ou un chemin porté ; la raison est dite |
| `grass.species_unknown` | espèce absente | créer l'espèce |

## 9 (suite). Réglages et constantes

### 9.1 Réglages

Règle : `docs/regles/10-tout-reglable.md`. Les colonnes « par niveau » suivent les cinq niveaux de DEC-348 (`minimal`,
`bas`, `moyen`, `haut`, `sans plafond`). « À mesurer » : point de départ, fixé par le banc nommé. La portée
« scène » est écrite dans la scène ; « projet » dans le fichier du projet. Prise d'effet : immédiat (I), rechargement (R),
cuisson (C).

**Sol (`terrain.*`)**

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Effet | Valeur par niveau de rendu |
|---|---|---|---|---|---|---|---|
| `terrain.enabled` | bool | vrai si le module est pris | — | — | projet, session | I | — |
| `terrain.tile.samples_per_side` | entier | 129 (pas de 0,5 m) | 33, 65, 129, 257, 513 | — | projet | C | — |
| `terrain.height.min_step_exp` | entier | −12 (0,24 mm ; sous le pas utile d'une tuile de plaine, calcul) | −16 à 0 | puissance de 2 m | projet | C | — |
| `terrain.pyramid.max_levels` | entier | 16 (2 097 km par tuile du sommet, calcul) | 1 à 24 | — | projet | C | — |
| `terrain.palette.max_entries` | entier | 4 096 (table de la carte de 128 Ko) | 1 à 65 535 | — | projet | R | — |
| `terrain.lod.node_quads` | entier | 32 (16 paquets par nœud, §3.21) | 16, 32, 64 | mailles | projet | R | — |
| `terrain.lod.quad_px` | réel | à mesurer (`bench/terrain`) | 0,5 à 16 | px | utilisateur | I | 4 ; 4 ; 3 ; 3 ; 2 |
| `terrain.lod.finest_level` | entier | 0 (le niveau le plus fin cuit) | 0 à 8 | niveau de pyramide | utilisateur | I | 1 ; 1 ; 0 ; 0 ; 0 |
| `terrain.lod.theta_step` | réel | 0,05 (palier de l'angle d'un pixel contre la résolution dynamique, §3.21) | 0,01 à 0,5 | ratio | projet | I | — |
| `terrain.lod.morph_fraction` | réel | 0,3 (CDLOD : 15 à 30 %) | 0,05 à 0,45 | ratio | projet | I | — |
| `terrain.lod.min_range_nodes` | réel | 2 (condition de grain, CDLOD) | 1 à 8 | nœuds | projet | I | — |
| `terrain.lod.view_distance_m` | réel | à mesurer | 500 à 200 000 | m | utilisateur | I | 4 000 ; 8 000 ; 20 000 ; 40 000 ; 100 000 |
| `terrain.lod.shadow_follows_main` | bool | vrai (§3.11) | — | — | projet | I | — |
| `terrain.residency.gpu_budget_mib` | entier | règle lue : min(256, mémoire de la carte allouée / 16) | 16 à 16 384 | Mio | plateforme | I | ÷32 ; ÷24 ; ÷16 ; ÷12 ; ÷8 |
| `terrain.residency.margin` | réel | 0,25 (hystérésis de chargement) | 0 à 2 | ratio | projet | I | — |
| `terrain.residency.cone_deg` | réel | 120 | 30 à 360 | degrés | projet | I | — |
| `terrain.residency.near_m` | réel | 128 (deux cellules) | 0 à 2 000 | m | projet | I | — |
| `terrain.residency.keep_s` | réel | 5 | 0 à 600 | s | projet | I | — |
| `terrain.atlas.max_tiles` | entier | 4 096 (14 bits de place au plus) | 64 à 16 384 | tuiles | plateforme | R | 1 024 ; 2 048 ; 4 096 ; 8 192 ; 16 384 |
| `terrain.material.triplanar_slope_deg` | réel | 40 (à mesurer) | 0 à 90 | degrés | projet | I | — |
| `terrain.material.blend_band` | réel | 0,1 (à mesurer, `prep-terrain-matiere`) | 0,001 à 2 | m | projet | I | — |
| `terrain.material.two_index` | bool | faux | — | — | projet | C | — |
| `terrain.horizon.from_level` | entier | 3 (tuiles de 512 m) | 1 à 12 | — | projet | C | — |
| `terrain.horizon.directions` | entier | 32 (à mesurer) | 8 à 256 | — | projet | C | — |
| `terrain.horizon.max_distance_m` | réel | 20 000 | 1 000 à 200 000 | m | projet | C | — |
| `terrain.horizon.penumbra_deg` | réel | 0,53 (diamètre apparent du soleil) | 0 à 10 | degrés | projet | I | — |
| `terrain.horizon.enabled` | bool | vrai | — | — | utilisateur | I | non ; non ; oui ; oui ; oui |
| `terrain.displacement.enabled` | bool | vrai (une matière sans amplitude ne coûte rien, §3.25 bis) | — | — | utilisateur, plateforme | I | non ; non ; oui ; oui ; oui |
| `terrain.displacement.max_sub_levels` | entier | 3 (mailles de 6,25 cm pour un pas de 0,5 m ; à mesurer, `prep-terrain-deplacement`) | 0 à 5 | niveaux sous le niveau 0 | utilisateur | I | 0 ; 1 ; 2 ; 3 ; 4 |
| `terrain.displacement.error_px` | réel | 1 (à mesurer, `prep-terrain-deplacement`) | 0,25 à 8 | px | utilisateur | I | 2 ; 1,5 ; 1 ; 0,75 ; 0,5 |
| `terrain.displacement.max_amplitude_m` | réel | 2 (plafond de `displacement_m` d'une entrée de palette ; borne les boîtes) | 0 à 16 | m | projet | R | — |
| `terrain.displacement.collision` | choix `off`, `coarse` | `coarse` (moyenne du déplacement par maille ajoutée à la collision) | — | — | projet | R | — |
| `terrain.displacement.rt_sub_levels` | entier | 0 (les rayons voient la base ; `R-TV-21`) | 0 à 5 | niveaux | utilisateur | I | 0 ; 0 ; 0 ; 1 ; 2 |
| `terrain.delta.max_level` | entier | 2 | 0 à 8 | — | projet | R | — |
| `terrain.ops.max_per_cell` | entier | 4 096 | 64 à 1 048 576 | — | projet | I | — |
| `terrain.query.cpu_max_level` | entier | 2 | 0 à 16 | — | projet | R | — |
| `terrain.edit.max_layers` | entier | 64 | 1 à 1 024 | — | projet | I | — |
| `terrain.edit.paint_replace_threshold` | réel | 0,5 | 0 à 1 | ratio | projet | I | — |
| `terrain.brush.spacing` | réel | 0,25 (à mesurer, mire `terrain-edition`) | 0,01 à 2 | ratio du rayon | utilisateur | I | — |
| `terrain.brush.falloff` | choix | `smooth` | `smooth`, `linear`, `sphere`, `tip` | — | utilisateur | I | — |
| `terrain.brush.*` (outils du §3.30) | réels | à mesurer (mire `terrain-edition`) | bornes de chaque outil, déclarées | — | utilisateur | I | — |
| `terrain.spline.segments_per_point` | entier | 32 | 4 à 512 | — | projet | C | — |
| `terrain.contact.extent_m` | réel | 64 | 8 à 512 | m | projet | R | 32 ; 48 ; 64 ; 96 ; 128 |
| `terrain.contact.texel_m` | réel | 0,15 | 0,01 à 1 | m | projet | R | 0,30 ; 0,30 ; 0,15 ; 0,10 ; 0,05 |
| `terrain.contact.relax_s` | réel | 1,5 | 0,05 à 30 | s | projet | I | — |
| `terrain.contact.max_pushers` | entier | 256 | 1 à 65 536 | — | projet | R | — |
| `terrain.debug.view` | choix | `none` | modes du §9 | — | session | I | — |

**Plantes (`vegetation.*`)**

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Effet | Valeur par niveau de rendu |
|---|---|---|---|---|---|---|---|
| `vegetation.enabled` | bool | vrai si le module est pris | — | — | projet, session | I | — |
| `vegetation.species.max` | entier | 4 096 | 1 à 65 535 | — | projet | R | — |
| `vegetation.species.max_variants` | entier | 16 (6 à 12, B-arbres-11) | 1 à 16 | — | projet | C | — |
| `vegetation.density_scale` | réel | 1 | 0 à 1 | ratio | utilisateur | I | 0,5 ; 0,7 ; 1 ; 1 ; 1 |
| `vegetation.range_m` | réel | à mesurer | 100 à 100 000 | m | utilisateur | I | 2 000 ; 4 000 ; 8 000 ; 16 000 ; 40 000 |
| `vegetation.max_plants_per_image` | entier | à mesurer (B-arbres-1) | 10³ à 10⁸ | — | plateforme | R | 10⁵ ; 2·10⁵ ; 5·10⁵ ; 10⁶ ; 10⁷ |
| `vegetation.residency.gpu_budget_mib` | entier | règle lue : mémoire de la carte allouée / 32 | 16 à 16 384 | Mio | plateforme | I | — |
| `vegetation.impostor.views` | entier | 8 | 4 à 32 | par axe | projet | C | — |
| `vegetation.impostor.texels` | entier | 128 | 32 à 1 024 | px | projet | C | — |
| `vegetation.impostor.depth_offset` | bool | faux (§3.41) | — | — | projet | I | — |
| `vegetation.stamp.distance_m` | réel | à mesurer (`prep-vegetation-estampe`) | 20 à 10 000 | m | utilisateur | I | 60 ; 100 ; 150 ; 250 ; 500 |
| `vegetation.stamp.fade_m` | réel | 20 | 0 à 500 | m | projet | I | — |
| `vegetation.wind.stop_error_px` | réel | 0,5 (article PACMCGIT 2026 : erreur bornée, valeur à mesurer) | 0 à 8 | px | utilisateur | I | 1,5 ; 1 ; 0,5 ; 0,5 ; 0,25 |
| `vegetation.wind.stop_distance_m` | réel | à mesurer (`prep-vent-arret`) | 0 à 100 000 | m | utilisateur | I | 100 ; 200 ; 400 ; 800 ; 3 000 |
| `vegetation.shadow.dynamic_m` | réel | 40 | 0 à 5 000 | m | utilisateur | I | 15 ; 25 ; 40 ; 70 ; 150 |
| `vegetation.shadow.static_ring_cells` | entier | 3 | 0 à 64 | anneaux | utilisateur | I | 1 ; 2 ; 3 ; 4 ; 8 |
| `vegetation.season.enabled` | bool | faux | — | — | scène | I | — |
| `vegetation.season.value` | réel | 0,5 (milieu de l'année si aucun ciel) | 0 à 1 | ratio | scène | I | — |
| `vegetation.edit.keep_absolute` | bool | faux (DEC-299 (4)) | — | — | utilisateur | I | — |
| `vegetation.dug_ground.mode` | choix | `follow` (DEC-342, réponse 1) | `follow`, `stay` | — | projet, scène | I | — |
| `vegetation.dug_ground.threshold_m` | réel | 0,5 (à mesurer) | 0 à 50 | m | projet | I | — |
| `vegetation.dug_ground.beyond` | choix | `fall` | `fall`, `vanish` | — | projet | I | — |
| `vegetation.size.guard` | choix | `warn` | `off`, `warn`, `refuse` | — | projet | I | — |
| `vegetation.debug.view` | choix | `none` | modes du §9 | — | session | I | — |

**Herbe (`grass.*`)**

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Effet | Valeur par niveau de rendu |
|---|---|---|---|---|---|---|---|
| `grass.enabled` | bool | vrai si le module est pris | — | — | projet, session | I | — |
| `grass.path` | choix | `auto` (lit le matériel et `RenderPolicy`) | `auto`, `instances`, `indices`, `mesh`, `work_graph`, `reduced` | — | plateforme, session | I | — |
| `grass.density_near` | réel | 80 | 1 à 5 000 | brins/m² | utilisateur | I | 20 ; 40 ; 80 ; 150 ; 400 |
| `grass.full_density_m` | réel | 12 | 1 à 100 | m | utilisateur | I | 6 ; 8 ; 12 ; 15 ; 25 |
| `grass.range_m` | réel | 100 | 10 à 1 000 | m | utilisateur | I | 40 ; 60 ; 100 ; 150 ; 250 |
| `grass.range.ground_fade_m` | réel | 20 | 0 à 200 | m | projet | I | — |
| `grass.tile_m` | réel | 4 | 1 à 32 | m | projet | R | — |
| `grass.lod.segments` | trois entiers | 5/3/1 | 1 à 16 | segments | utilisateur | I | 3/1/1 ; 3/2/1 ; 5/3/1 ; 7/4/2 ; 9/5/3 |
| `grass.lod.jitter` | réel | 0,15 | 0 à 0,5 | ratio | projet | I | — |
| `grass.coverage.min_width_px` | réel | 1,0 | 0,25 à 2 | px | utilisateur | I | — |
| `grass.cull.occlusion` | bool | vrai | — | — | utilisateur | I | — |
| `grass.cull.orientation` | réel | 0,1 | 0 à 1 | ratio | projet | I | — |
| `grass.cull.edge_margin` | réel | 0,05 | 0 à 0,3 | ratio d'écran | projet | I | — |
| `grass.max_blades` | entier | 300 000 (EX-42) | 10⁴ à 10⁸ | — | plateforme | R | 10⁵ ; 1,5·10⁵ ; 3·10⁵ ; 6·10⁵ ; 2·10⁶ |
| `grass.budget_ms` | réel | 1,5 (EX-41) | 0 à 100 | ms | plateforme | I | 0,5 ; 0,8 ; 1,5 ; 2,5 ; 6 |
| `grass.budget.adaptive` | bool | faux (EX-43) | — | — | utilisateur | I | — |
| `grass.budget.step` | réel | 0,05 | 0,001 à 0,5 | ratio | projet | I | — |
| `grass.budget.release_ratio` | réel | 0,85 | 0,5 à 1 | ratio | projet | I | — |
| `grass.light.transmission` | réel | 0,5 | 0 à 1 | ratio | projet | I | — |
| `grass.light.transmission_shadow` | bool | vrai | — | — | projet | I | — |
| `grass.light.root_darken` | réel | 0,35 | 0 à 1 | ratio | projet | I | — |
| `grass.light.ground_tint` | réel | 0,6 | 0 à 1 | ratio | projet | I | — |
| `grass.light.normal_blend_far_m` | réel | 30 | 5 à 200 | m | projet | I | — |
| `grass.shadow.dynamic_m` | réel | 10 | 0 à portée | m | utilisateur | I | 0 ; 0 ; 10 ; 15 ; 40 |
| `grass.shadow.rest_m` | réel | 30 | 0 à portée | m | utilisateur | I | 0 ; 0 ; 30 ; 50 ; 100 |
| `grass.cut.regrow_s` | réel | 120 | 0 à 3 600 | s | scène | I | — |
| `grass.shared_eye_views` | bool | vrai | — | — | projet | I | — |
| `grass.debug.view` | choix | `none` | modes du §9 | — | session | I | — |

Toutes les valeurs « point de départ » se fixent par la mesure : nos valeurs, à prouver par nos bancs. Chaque réglage porte description
et unité dans son schéma (REG-9) et apparaît dans l'éditeur (DEC-315 point 7).

### 9.2 Constantes gardées en dur

| Constante | Valeur | Raison |
|---|---|---|
| `TILE_MAGIC` | `T3HT` | signature du format de la tuile cuite |
| `TILE_FORMAT_VERSION` | 1 | version du format |
| `SOURCE_FORMAT` | `t3dd.terrain_source.v1` | version du format de la source |
| `HEIGHT_BITS` | 16 | largeur de `q` : invariant de structure (DEC-342) |
| `MATERIAL_INDEX_BITS` | 16 | largeur de l'indice (DEC-342) |
| `MATERIAL_NONE` | 0xFFFF | indice réservé « aucune matière » |
| `EXACT_F32_LIMIT` | 2²⁴ | mantisse de `f32` : borne de l'exactitude (§3.14) |
| `DELTA_UNIT` | 2⁻¹⁰ m | unité de l'écart, commune au rendu et à la collision : format |
| `OP_BYTES` | 32 | taille d'une opération : format |
| `PLANT_RECORD_BYTES` | 16 | taille d'une fiche : format |
| `BLADE_RECORD_BYTES` | 24 | taille d'une fiche de brin : format |
| `METERS_PER_256` | 1/256 m | unité du centre d'une opération : format |
| `TERRAIN_PATCH_QUADS` | 8 | côté d'un paquet de sol : 8 × 8 mailles = 128 triangles, borne du format de paquet de `014` |
| `SOURCE_BITS` | 3 | bits de source de la liste visible (`R-TV-1`) : invariant de structure |
| `CONTACT_TEXEL_BYTES` | 8 | format du champ de contact |
| `CONTACT_TIME_TICK` | 1/64 s | unité de l'heure d'écriture du champ : format |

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
| **Aide des outils de paysage et de plantes** | choisir la touche qui peint : seule, avec une touche, ou stylet | seule | personne | oui | tout | spec 030 (issue 331) |

### Éditeur, filtres d'affichage de la vue

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Terrain** | montrer ou cacher le terrain | montré | personne | oui | tout | spec 030 (issue 332) |
| **Plantes** | montrer ou cacher les plantes | montrées | personne | oui | tout | spec 030 (issue 332) |
| **Herbe** | montrer ou cacher l'herbe | montrée | personne | oui | tout | spec 030 (issue 332) |

### Rendu, lumière et image

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Feuillage à détail infini** | employer cette technique pour les plantes | oui | projet | oui | tout | spec 030, 021 (issue 341) |

### Terrain, eau et végétation

**But (issue 350), à prouver par un essai** : La personne sculpte, peint et plante avec des outils réglables. Le jeu choisit la densité selon la machine.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Outil de terrain** | choisir sculpter, lisser, aplatir, pente, érosion, bruit, copie, miroir ou trou | sculpter | personne | oui | tout | spec 030 (issue 350) |
| **Forme du pinceau** | choisir rond, motif, morceau ou repère, et son bord | rond doux | personne | oui | tout | spec 030 (issue 350) |
| **Taille, force et bord du pinceau** | choisir les valeurs et leur maximum | moyens | personne, projet | oui | tout | spec 030 (issue 350) |
| **Vue du terrain** | montrer matière, niveau de détail, couches, densité, relief ou arêtes | matière | personne | oui | tout | spec 030 (issue 350) |
| **Couches montrées en image** | montrer une miniature par couche | oui | personne | oui | tout | spec 030 (issue 350) |
| **Terrain mis à jour pendant le geste** | recalculer pendant le geste, ou à la fin | pendant | personne | oui | tout | spec 030 (issue 350) |
| **Courbes du terrain** | choisir taille et hauteur des repères | 1 | personne | oui | tout | (issue 350) |
| **Matière et couche par défaut** | choisir la matière, la couche et leur mélange | aucune | projet | oui | tout | spec 030 (issue 350) |
| **Taille la plus grande du terrain** | borner morceaux, couches et côté | auto | projet | oui | tout | spec 030 (issue 350) |
| **Détail du terrain chargé à la demande** | charger la finesse selon la distance | oui | projet, plateforme | oui | tout | spec 030 (issue 350) |
| **Morceaux du terrain libre** | créer, étendre, diviser, joindre, coudre ou importer une hauteur | créer | personne | oui | tout | (issue 350) |
| **Sculpture du terrain libre** | choisir hauteur, aplatir, lisser ou éroder | hauteur | personne | oui | tout | (issue 350) |
| **Effets ajoutés au terrain libre** | choisir bruit, courbe, forme jointe, image ou refonte | bruit | personne | oui | tout | (issue 350) |
| **Famille d'outils du terrain libre** | choisir créer, former, sculpter, peindre ou changer | créer | personne | oui | tout | (issue 350) |
| **Panneaux du terrain libre** | choisir place, couleurs, outils favoris et noms | livrés | personne | oui | tout | (issue 350) |
| **Rangement du terrain libre** | choisir dossier, nom et forme de départ | près de la scène | projet | oui | tout | (issue 350) |
| **Outil de plantation** | choisir peindre, lasso, remplir, choisir ou placer un seul | peindre | personne | oui | tout | spec 030 (issue 350) |
| **Pinceau de plantes** | choisir rayon, densité et densité d'effacement | moyens | personne | oui | tout | spec 030 (issue 350) |
| **Où planter** | permettre terrain, objets, plantes ou transparence | terrain et objets | personne | oui | tout | spec 030 (issue 350) |
| **Palette de plantes** | choisir taille, vue, aide et place | livrée | personne | oui | tout | (issue 350) |
| **Plantes posées par règles** | remplir une zone selon des règles et choisir la définition de départ | permis | projet | oui | tout | spec 030 (issue 350) |
| **Fabrique de plantes** | montrer personnage, échelle et mesures | mesures | personne | oui | tout | (issue 350) |
| **Mise à jour des règles sur le terrain** | choisir le délai et l'arrêt pendant la sculpture | 1 s | projet | oui | tout | (issue 350) |
| **Eau par défaut** | choisir matière et formes d'un lac, d'une rivière, d'une mer et d'une île | livrées | projet | oui | tout | spec 030 (issue 350) |
| **Matières des pinceaux d'eau** | choisir les matières qui creusent le terrain | livrées | projet | oui | tout | (issue 350) |
| **Finesse des données d'eau** | choisir la taille de l'image de vitesse et de hauteur | 1024 | projet | oui | tout | spec 030 (issue 350) |
| **Eau mise à jour pendant le geste** | recalculer pendant le geste | non | personne | oui | tout | (issue 350) |
| **Eau peu profonde vivante** | choisir taille, forces et nombre de personnages | éteinte | projet | oui | tout | (issue 350) |
| **Terrain, valeurs avancées** | choisir niveaux, textures, collision et mise à jour | auto | projet, plateforme | oui | tout | spec 030 (issue 350) |
| **Terrain libre, valeurs avancées** | choisir finesse, aperçu, cache et collision | auto | projet, personne | oui | tout | spec 030 (issue 350) |
| **Plantes, valeurs avancées** | choisir densité, distance, vent et création | selon le palier | projet, plateforme | oui | tout | spec 030 (issue 350) |
| **Herbe, valeurs avancées** | choisir densité, distance et budget de création | selon le palier | projet, plateforme | oui | tout | spec 030 (issue 350) |
| **Eau, valeurs avancées** | choisir finesse, vagues, reflets et mousse | selon le palier | projet, scène, plateforme | oui | tout | (issue 350) |
| **Eau peu profonde, valeurs avancées** | choisir pas, portée et particules | livrées | projet, scène, plateforme | oui | tout | (issue 350) |
