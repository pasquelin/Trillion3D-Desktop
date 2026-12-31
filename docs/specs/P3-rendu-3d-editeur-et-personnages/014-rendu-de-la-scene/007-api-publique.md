# Rendu de la scène — 4. API publique
Index : [Sommaire et validation](001-renderer-sommaire-et-validation.md)

## 4. API publique

Esquisses, en anglais comme le code. Aucun générique public entre crates : types concrets, et un
trait objet pour les crochets de section, appelé hors de l'image.

```rust
// t3dd_geometry — library (no module, no state)
pub struct MeshData<'a> { pub positions: &'a [[f32; 3]], pub normals: Option<&'a [[f32; 3]]>, pub tangents: Option<&'a [[f32; 4]]>,
                          pub uvs: &'a [&'a [[f32; 2]]], pub colors: Option<&'a [[f32; 4]]>, pub indices: &'a [u32], pub parts: &'a [MeshPart] }
pub struct MeshPart { pub first_index: u32, pub index_count: u32, pub material_slot: u16 }
pub struct MeshletLimits { pub max_vertices: u16, pub max_triangles: u16 }          // checked: vertices ≤ 256, triangles ≤ 128
pub struct BuildParams { pub limits: MeshletLimits, pub position_precision_m: f32, pub lod: Option<LodParams> }
pub struct LodParams { pub max_levels: u8, pub reduction_permille: u16, pub thin_part_weight: f32 }   // lot geometrie-niveaux
pub struct BuiltMesh { /* levels, MeshletHeader array, packed vertices, packed triangles, bounds, attribute set; bytemuck::Pod arrays */ }
#[repr(C)] pub struct MeshletHeader { /* 64 bytes, generated from shaders/meshlet.slang (§3.7) */ }
pub enum ShapeDesc { Box { half: [f32; 3] }, Sphere { radius: f32, segments: u16 }, Plane { half: [f32; 2], cells: u16 },
                     Cylinder { radius: f32, half_height: f32, segments: u16 }, Cone { radius: f32, height: f32, segments: u16 },
                     Capsule { radius: f32, half_height: f32, segments: u16 }, Torus { major: f32, minor: f32, segments: u16 } }
pub fn build_mesh(data: &MeshData<'_>, params: &BuildParams) -> Result<BuiltMesh, GeometryError>;   // geometry.* codes
pub fn build_shape(shape: &ShapeDesc, params: &BuildParams) -> Result<BuiltMesh, GeometryError>;
// the dense geometry (replaces the offline-only hierarchy)
// t3dd_geometry — lots geometrie-hierarchie and geometrie-compacte
pub const NO_GROUP: u32 = u32::MAX;
pub struct HierarchyParams { pub group_target: u16, pub reduction_permille: u16, pub stall_permille: u16,
                             pub roots_max_permille: u16, pub normal_error_weight: f32, pub tree_arity: u8,
                             pub build_budget_bytes: u64, pub compact: CompactParams }
pub struct CompactParams { pub normal_bits: u8, pub tangent_angle_bits: u8, pub keep_tangents: bool, pub uv_bits: u8 }
pub struct MeshletHierarchy { /* groups: [MeshletGroup], origins: [u32], nodes: [TreeNode], level_roots, depth, report; Pod arrays */ }
#[repr(C)] pub struct MeshletGroup { /* 32 bytes, generated from shaders/hierarchy.slang */ }
#[repr(C)] pub struct TreeNode { /* 48 bytes, generated from shaders/hierarchy.slang */ }
pub fn build_meshlet_hierarchy(data: &MeshData<'_>, mesh: &BuiltMesh, params: &HierarchyParams)
    -> Result<MeshletHierarchy, GeometryError>;

pub enum GeometryError { /* each with its code: geometry.empty, geometry.limits_out_of_range, geometry.error_not_monotone, … */ }

// t3dd_renderer — components (module `render`)
#[derive(Component, Reflect)] pub struct RenderedMesh { pub mesh: MeshSource, pub materials: MaterialSetRef, pub tint: LinearRgb,
    pub layers: u32, pub flags: DrawFlags, pub motion: MotionHint, pub lod: LodChoice, pub draw_distance: DistanceRange }
pub enum MeshSource { Asset(AssetRef), Shape(ShapeDesc), Named(NameKey) }
pub enum MotionHint { Observe, Still, Moving }   // where the cull keeps the instance: observed, always in a block, always in the movers' list
pub struct LodChoice { pub bias_eighths: i8, pub forced: Option<u8> }
pub struct DrawFlags(u16);     // VISIBLE, CASTS_SHADOW, TWO_SIDED, OCCLUDER, OCCLUDEE, and the two bits of MotionHint
#[repr(C)] pub struct DrawDelta { /* 64 bytes (§3.4); generated from shaders/scene.slang so the layout is one source */ }
// the module's two channels: PublishChannel<DrawDelta> (with a per-step header: complete flag, count of render rows moved)
// and PublishChannel<AddedPlacement>, AddedPlacement having the exact layout of 002-boucle-d-image/001-frame-sommaire-et-validation.md's TransformRecord

// t3dd_renderer — module state (off the image)
pub struct RenderModule { /* per device: DeviceScene, mesh store, RenderPolicy; views; settings snapshot */ }
pub struct DeviceScene { /* last applied step, slot allocator and quarantine, entity → slot table, RangeBuffers, mover pool,
                             blocks, waiting places, the processor facts (scene_version, last_render_move_step) */ }
pub struct InstanceSlot(u32);  // stable for the life of the instance; u32::MAX = none
define_handle! { pub struct MeshId; }
pub enum MeshKey { Asset(AssetHandle), Shape(ShapeKey), Named(NameKey) }   // what DrawDelta carries; SceneIntake maps it to a MeshId
#[repr(C)] pub struct InstanceRecord { /* 32 bytes (§3.5), generated from shaders/scene.slang */ }
pub struct ViewOutputId(u32);  // with a generation; stale ids refused (render.unknown_view)
pub struct ViewDesc { pub name: NameKey, pub output: RenderOutputId, pub kind: ViewKind, pub projection: Projection,
                      pub camera: CameraSource, pub extent: Extent2d, pub layers: u32, pub rules: ViewRules }
pub enum ViewKind { Main, Editor, Capture, Eye { pair: u32, eye: u8 }, Wall { wall: u32 }, Shadow }
pub enum Projection { Perspective { vertical_fov_rad: f32, near_m: f32 }, OffAxis { left: f32, right: f32, bottom: f32, top: f32, near_m: f32 },
                      Orthographic { half_height_m: f32, depth_m: f32 }, Physical { focal_mm: f32, sensor_mm: [f32; 2], shift_mm: [f32; 2], near_m: f32 } }
pub enum CameraSource { Entity(EntityRef), Block(ImageBlockId), Held }   // an entity's published placement, the late-latched camera of present, or the hand of who asked the view
pub struct ViewRules { pub occlusion: bool, pub lod_error_px: Option<f32>, pub lod_bias_eighths: i8, pub forced_lod: Option<u8>, pub picking: bool }
pub struct ViewImage { pub bind: BindIndex, pub timeline: u64 }
// an output its own module opened, for a capture, a bench or a machine without a screen; no final pass is declared for it
pub struct OffscreenOutput { pub graph: RenderOutputId, pub stage: Option<(OutputId, u32)> }   // no stage yet: its graph is made of the passes of its views
pub struct RenderViews { /* Send + Sync view of the module's view table, cloned by the editor and the ui */ }
impl RenderViews {
    pub fn open_view(&self, desc: ViewDesc) -> Result<ViewOutputId, RenderError>;    // deposits the view's contribution; off the image
    pub fn close_view(&self, view: ViewOutputId) -> Result<(), RenderError>;
    pub fn set_view(&self, view: ViewOutputId, change: ViewChange) -> Result<(), RenderError>;   // extent within capacity: no recompile
    pub fn image(&self, view: ViewOutputId) -> Option<ViewImage>;                       // None before its first image
    pub fn drawn_extent(&self, view: ViewOutputId) -> Option<[u32; 2]>;                 // the part of its textures it is drawn in
    pub fn set_offscreen(&self, output: OffscreenOutput);                               // an output no window shows, then again once its stage is added
    pub fn remove_offscreen(&self, graph: RenderOutputId);                              // its views are closed at the next point of service
    pub fn pick(&self, view: ViewOutputId, at: [u32; 2]) -> Result<PickTicket, RenderError>;      // answered later by the event render.picked; never waited
    pub fn pick_rect(&self, view: ViewOutputId, rect: RectU32) -> Result<PickTicket, RenderError>;
}

// the sections of an output's contribution (§3.9): the scene once, then each view's; other render modules add their passes
pub enum ViewSection { Scene, Setup, Geometry, AfterGeometry, Lighting, Shadows, Atmosphere, Translucent, Resolve, Helpers, Export }
pub struct ViewResources { /* DeclaredTexture/DeclaredBuffer/DeclaredHistory handles of the view: visibility (two planes), depth,
                              visible meshlet list, visible instances and their placements at the view's τ, velocity and masks,
                              view colour, view constants, the view's histories (visibility bits, retained levels, previous τ and matrices),
                              scene imports */ }
pub trait SectionHook: Send + Sync + 'static {
    fn section(&self) -> ViewSection;
    /// Declares the hook's passes for one view, off the image, in the output's own PassSetBuilder; its passes are optional
    /// and take the view's switch (§3.17) unless they say otherwise.
    fn declare(&self, view: &ViewFacts, resources: &ViewResources, set: &mut PassSetBuilder) -> Result<(), RenderError>;
}
impl RenderModule { pub fn add_section_hook(&mut self, hook: Box<dyn SectionHook>) -> Result<HookId, RenderError>;
                    pub fn remove_section_hook(&mut self, hook: HookId) -> Result<(), RenderError>; }   // the contributions are rebuilt off the image

// helper draws (§3.18)
pub enum HelperKind { Lines, Boxes, Spheres, Arrows, Handles, Grid }
pub enum HelperDepth { Tested, OnTop }
pub struct HelperItem { pub from: Vec3, pub to: Vec3, pub color: [u8; 4], pub widths: [f32; 2] }   // relative to the origin of the batch
pub struct HelperBatch { pub kind: HelperKind, pub depth: HelperDepth, pub origin: WorldPosition, pub items: Vec<HelperItem>, pub grid: GridLines }   // the render keeps the range, the count and the version
// a camera held by hand, and a view shown in a pane of an interface (§3.20)
impl RenderViews {
    pub fn hold_camera(&self, view: ViewOutputId) -> Result<HeldCamera, RenderError>;
    pub fn is_open(&self, view: ViewOutputId) -> bool;
}
impl RenderModule {   // for who shows the views, woken by RenderViews::follow_images
    pub fn holds_scene(&self, world: TrackId, instances: usize) -> bool;            // no mesh still on its way to the card
    pub fn undrawn(&self, output: RenderOutputId) -> Option<(&'static str, Option<ErrorCode>)>;   // the step, and its refusal; none when no package gives it
}
impl HeldCamera { pub fn place(&mut self, place: CameraPlace) -> bool; pub fn view(&self) -> ViewOutputId; }   // no lock, no allocation
pub struct Pane { pub output: RenderOutputId, pub extent: Extent2d, pub projection: Projection }
pub struct PaneImage { pub image: ViewImage, pub extent: Extent2d }
impl PaneView {
    pub const fn new(name: NameKey) -> Self;
    pub fn follow(&mut self, views: &RenderViews, pane: Option<&Pane>, place: CameraPlace) -> Result<(), RenderError>;
    pub fn image(&self, views: &RenderViews) -> Option<PaneImage>;
    pub fn close(&mut self, views: &RenderViews);
}
impl RenderViews { pub fn set_helpers(&self, view: ViewOutputId, batches: &[HelperBatch]) -> Result<(), RenderError>; }

// the slot consumer of the module (002-boucle-d-image/001-frame-sommaire-et-validation.md and 011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md F-R3), called from present's head before PlanImageTask
pub struct SceneIntake { /* per device: takes its channels and the placement lanes of the steps not yet applied by swap
                            (idempotent by step number), allocates slots by ranges, quarantine, MeshKey → MeshId, late placements
                            into the image block; raises the processor facts; lists the image's changes */ }
// the view's switch: the processor facts compared to the view's last image (§3.17); every view pass is optional and takes it
pub struct ViewFacts { /* view kind, extent, τ and previous τ, camera_version, late_version, settings_version, last shown scene_version */ }
// scene_upload: a splittable copy pass (one unit per block of slots) that writes the fixed records and the entity → slot table
// into the RangeBuffers' processor copies and sends their marked zones; no extra node in the image graph

// the measured policy of the renderer (per device; same shape as render_graph's MeasuredPolicy)
pub enum RasterPath { Instances, Indices, Mesh }
pub enum VisibilityStorage { TwoPlanes, Packed64 }
pub enum OcclusionShape { TwoPhase, Single }
pub enum TriangleCull { Off, On }   // off by default on tile-based cards (§3.13)
pub struct RenderPolicy { /* per device: raster path, triangle cull, visibility storage, occlusion shape; each a PolicyChoice and its date */ }

pub enum RenderError { /* each with its code, render.* */ }
```

`NameKey`, `define_handle!`, `ErrorCode` viennent de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; `AssetRef`, `EntityRef`, `Component`,
`Reflect`, `AssetHandle` d'`004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; `PassSetBuilder`, `RenderOutputId`, `ImageBlockId`,
`PolicyChoice`, `DeclaredTexture`, `DeclaredHistory` de `012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` ; `BindIndex`, `RangeId`, `Extent2d` de `010-carte-graphique/001-gpu-sommaire-et-validation.md` ;
`PublishChannel`, `TransformRecord`, `DisplayInstant` de `002-boucle-d-image/001-frame-sommaire-et-validation.md` ; `LinearRgb` de `t3dd_math`.
Les structures partagées entre Rust et shaders (`MeshletHeader`, `DrawDelta`, `InstanceRecord`, les
constantes de vue, les arguments des passes) sont **écrites en Slang et générées** en Rust
(`013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` §3.7), leur empreinte vérifiée au chargement ; la forme de
`TransformRecord`, écrite en Rust dans `t3dd_frame`, a son miroir Slang ici, comparé par l'essai
`transform_record_layout_matches_its_shader_mirror`.

