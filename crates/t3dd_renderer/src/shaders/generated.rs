//! What this crate shares with its shaders: the structures and the recipes of `shaders/manifest.toml`
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/002-architecture.md`
//! §3.5, §3.7).
//!
//! The command `shader_build.bindings.generate` writes this file from the sources, with the hash of
//! each layout, which each recipe then names. Until that command has run here, the file is written by
//! hand, field for field, under the names the command gives: `shared_structs_match_their_slang_source`
//! and `the_recipes_are_those_of_the_manifest` compare it with the sources.

use bytemuck::{Pod, Zeroable};
use t3dd_gpu::{
    CompareOp, CullMode, DepthBias, DepthState, FillMode, FixedState, FrontFace, PrimitiveKind,
    RasterState, TARGET_SHAPE_COLORS, TargetBlend, TargetShape, TextureFormat, WRITE_ALL,
};
use t3dd_shader::RecipeDecl;
use t3dd_shader_package::format::Stage;

/// What the extraction says of one entity, or of a step: the value of the channel of the
/// changes. 64 bytes; the packed words are described in the source.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct DrawDelta {
    /// The index of the entity.
    pub entity_index: u32,
    /// Its generation.
    pub entity_generation: u32,
    /// The kind of the value, the kind of the source of the mesh, the flags.
    pub kind_and_flags: u32,
    /// The source of the mesh, packed.
    pub source: [u32; t3dd_math::VEC4_AXES],
    /// The handle of the set of materials, zero for none.
    pub materials: [u32; t3dd_math::PAIR_PARTS],
    /// The layers.
    pub layers: u32,
    /// The bias of the level and the forced level.
    pub lod: u32,
    /// The least and most distances.
    pub distance: u32,
    /// The colour.
    pub tint: [u32; t3dd_math::PAIR_PARTS],
    /// The stable number of the object, zero for none.
    pub object_id: u32,
    /// Zero.
    pub reserved: u32,
}

/// What the card keeps of one instance besides its placement. 32 bytes; the packed
/// words are described in the source.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct InstanceRecord {
    /// The place of the mesh in the table of the meshes.
    pub mesh: u32,
    /// The place of the set of materials, zero for none.
    pub materials: u32,
    /// The layers.
    pub layers: u32,
    /// The flags, the bias of the level, the forced level.
    pub flags_and_lod: u32,
    /// The least and most distances.
    pub distance: u32,
    /// The colour.
    pub tint: u32,
    /// The stable number of the object, zero for none.
    pub object_id: u32,
    /// The place of the past states.
    pub mover: u32,
}

/// The placement a place takes before the steps of an image are applied: that of another place,
/// or none yet. 8 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct PlacementMove {
    /// The place it comes from, a word of the table of the entities; `NONE`: no placement yet.
    pub from: u32,
    /// The place it goes to, a word of the table.
    pub to: u32,
}

/// A mesh the card holds; one without a meshlet draws nothing. 64 bytes; the packed
/// words are described in the source.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct MeshRecord {
    /// The centre of the bounding sphere, relative to the mesh, in metres.
    pub sphere_center: [f32; t3dd_math::AXES],
    /// The radius of the bounding sphere, in metres.
    pub sphere_radius: f32,
    /// The step of the grid of the positions, in metres.
    pub grid_step: f32,
    /// The count of the meshlets; zero while the mesh is built.
    pub meshlet_count: u32,
    /// The place in the table of the resources of the buffer of the headers.
    pub headers_buffer: u32,
    /// The first word of the headers there.
    pub headers_word: u32,
    /// The place of the buffer of the vertex records.
    pub vertices_buffer: u32,
    /// The first word of the vertex records there.
    pub vertices_word: u32,
    /// The place of the buffer of the triangles.
    pub triangles_buffer: u32,
    /// The first word of the triangles there.
    pub triangles_word: u32,
    /// The words of a vertex record.
    pub vertex_words: u32,
    /// Zero.
    pub reserved0: u32,
    /// Zero.
    pub reserved1: u32,
    /// Zero.
    pub reserved2: u32,
}

/// The head of the table of the scene, one word per block after it. 32 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct SceneTable {
    /// The slots of a block.
    pub block_slots: u32,
    /// The blocks.
    pub block_count: u32,
    /// The place in the table of the resources of the table of the entities.
    pub entities_buffer: u32,
    /// The entities it holds.
    pub entity_count: u32,
    /// The place of the buffer of the waiting places.
    pub waiting_buffer: u32,
    /// The waiting places.
    pub waiting_count: u32,
    /// The place of the buffer of the meshes.
    pub meshes_buffer: u32,
    /// The meshes it holds.
    pub mesh_count: u32,
}

/// The plain light, written for each image. 64 bytes; the colours are linear irradiances.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct PlainLight {
    /// Towards the sun, unit.
    pub sun_direction: [f32; t3dd_math::AXES],
    /// The factor of the exposure.
    pub exposure: f32,
    /// The sun.
    pub sun_color: [f32; t3dd_math::AXES],
    /// Zero.
    pub reserved0: u32,
    /// The sky.
    pub sky_color: [f32; t3dd_math::AXES],
    /// Zero.
    pub reserved1: u32,
    /// The ground.
    pub ground_color: [f32; t3dd_math::AXES],
    /// Zero.
    pub reserved2: u32,
}

/// The camera of a view, written for each image. 64 bytes; the packed
/// words are described in the source.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct CameraBlock {
    /// The position, its high part.
    pub position_high: [f32; t3dd_math::AXES],
    /// The position, what its high part leaves.
    pub position_low: [f32; t3dd_math::AXES],
    /// The rotation from the camera to the world.
    pub rotation: [f32; t3dd_math::VEC4_AXES],
    /// Half the width of the image, at one metre or in metres.
    pub half_width: f32,
    /// Half the height of the image, at one metre or in metres.
    pub half_height: f32,
    /// The near plane, in metres.
    pub near_m: f32,
    /// The depth of an orthographic view, zero in perspective.
    pub depth_m: f32,
    /// The layers the view shows.
    pub layers: u32,
    /// Zero.
    pub reserved: u32,
}

/// What the culling of a view counts. 64 bytes; the packed
/// words are described in the source.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct CullCounts {
    /// The instances tested.
    pub instances_tested: u32,
    /// The instances kept.
    pub instances_kept: u32,
    /// Those not visible, without a layer in common, a mesh or a placement.
    pub instances_hidden: u32,
    /// Those left out by their distance.
    pub instances_by_distance: u32,
    /// Those out of the field of view.
    pub instances_by_frustum: u32,
    /// The meshlets tested.
    pub meshlets_tested: u32,
    /// The meshlets the view asks, past the capacity included.
    pub meshlets_kept: u32,
    /// Those out of the field of view.
    pub meshlets_by_frustum: u32,
    /// Those the list had no place for: not drawn.
    pub meshlets_overflow: u32,
    /// The triangles drawn.
    pub triangles: u32,
    /// The instances with two sides drawn with one.
    pub double_sided_as_one: u32,
    /// The instances whose mesh is not there yet.
    pub mesh_pending: u32,
    /// Zero.
    pub reserved: [u32; t3dd_math::VEC4_AXES],
}

/// The pushed data of `shaders/scene_apply.slang`: the scene, the records of one unit.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct SceneApplyPush {
    /// The place of the table of the scene.
    pub scene: u32,
    /// The place of the buffer of the records.
    pub records: u32,
    /// The first word of the records there.
    pub records_word: u32,
    /// The records.
    pub count: u32,
    /// The groups on the first axis.
    pub grid_width: u32,
    /// Zero.
    pub reserved0: u32,
    /// Zero.
    pub reserved1: u32,
    /// Zero.
    pub reserved2: u32,
}

/// The pushed data of `shaders/view_setup.slang`: the cameras, where its pass writes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct ViewSetupPush {
    /// The place of the region of the upload ring that holds the cameras.
    pub cameras: u32,
    /// Where they start there, in bytes.
    pub cameras_at: u32,
    /// The place of the constants of the views.
    pub views: u32,
    /// The place of their counts.
    pub counts: u32,
}

/// The pushed data of `shaders/cull_instances.slang`: the scene, the views, their lists.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct CullInstancesPush {
    /// The place of the table of the scene.
    pub scene: u32,
    /// The place of the constants of the views.
    pub views: u32,
    /// The place of their counts.
    pub counts: u32,
    /// The place of the list of the visible instances.
    pub list: u32,
    /// The place of the arguments of the dispatch of the meshlets.
    pub arguments: u32,
    /// The slots to walk.
    pub slots: u32,
    /// The groups on the first axis.
    pub grid_width: u32,
    /// The instances the list holds for each view.
    pub instance_capacity: u32,
    /// The views eliminated together.
    pub view_count: u32,
    /// Zero.
    pub reserved0: u32,
    /// Zero.
    pub reserved1: u32,
    /// Zero.
    pub reserved2: u32,
}

/// The pushed data of `shaders/cull_meshlets.slang`: the scene, the views, their lists.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct CullMeshletsPush {
    /// The place of the table of the scene.
    pub scene: u32,
    /// The place of the constants of the views.
    pub views: u32,
    /// The place of their counts.
    pub counts: u32,
    /// The place of the list of the visible instances.
    pub instances: u32,
    /// The place of the list of the visible meshlets.
    pub list: u32,
    /// The place of the arguments of the draws.
    pub arguments: u32,
    /// The meshlets the list holds for each view.
    pub meshlet_capacity: u32,
    /// The instances their list holds for each view.
    pub instance_capacity: u32,
    /// The triangles of the largest meshlet.
    pub max_triangles: u32,
    /// Zero.
    pub reserved0: u32,
    /// Zero.
    pub reserved1: u32,
    /// Zero.
    pub reserved2: u32,
}

/// The pushed data of `shaders/raster_instances.slang`: what a vertex is read from.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct RasterPush {
    /// The place of the table of the scene.
    pub scene: u32,
    /// The place of the constants of the views.
    pub views: u32,
    /// The place of the list of the visible instances.
    pub instances: u32,
    /// The place of the list of the visible meshlets.
    pub list: u32,
    /// The rank of the view.
    pub view: u32,
    /// The first of its visible instances.
    pub first_instance: u32,
    /// The first of its visible meshlets.
    pub first_meshlet: u32,
    /// Zero.
    pub reserved: u32,
    /// The part of the target the view covers from its first corner, on each axis: one when it
    /// covers it whole.
    pub covered: [f32; t3dd_math::PAIR_PARTS],
    /// Zero.
    pub reserved1: u32,
    /// Zero.
    pub reserved2: u32,
}

/// The pushed data of `shaders/shade_plain.slang`: the light, the buffers of the view, its colour.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct ShadePush {
    /// The place of the region of the upload ring that holds the light.
    pub light: u32,
    /// Where it starts there, in bytes.
    pub light_at: u32,
    /// The pixels of the image.
    pub extent: [u32; t3dd_math::PAIR_PARTS],
    /// The place of the table of the scene.
    pub scene: u32,
    /// The place of the constants of the views.
    pub views: u32,
    /// The place of the list of the visible instances.
    pub instances: u32,
    /// The place of the list of the visible meshlets.
    pub list: u32,
    /// The rank of the view.
    pub view: u32,
    /// The first of its visible instances.
    pub first_instance: u32,
    /// The first of its visible meshlets.
    pub first_meshlet: u32,
    /// The place of the visibility buffer.
    pub visibility: u32,
    /// The place of the depth.
    pub depth: u32,
    /// The place of the colour of the view.
    pub color: u32,
    /// Zero.
    pub reserved0: u32,
    /// Zero.
    pub reserved1: u32,
}

/// The state of a recipe that draws into `targets` targets of colour, without a blending.
const fn fixed(cull: CullMode, depth: Option<DepthState>, targets: usize) -> FixedState {
    let mut blend = [TargetBlend {
        blend: None,
        write_mask: 0,
    }; TARGET_SHAPE_COLORS];
    let mut rank = 0;
    while rank < targets {
        blend[rank].write_mask = WRITE_ALL;
        rank += 1;
    }
    FixedState {
        raster: RasterState {
            cull,
            front: FrontFace::CounterClockwise,
            fill: FillMode::Solid,
            bias: DepthBias {
                constant: 0,
                slope: 0.0,
                clamp: 0.0,
            },
            depth_clamp: false,
        },
        depth,
        stencil: None,
        blend,
        topology: PrimitiveKind::Triangles,
        samples: 1,
        alpha_to_coverage: false,
    }
}

/// A recipe of a computation.
const fn compute(name: &'static str, entries: &'static [(Stage, &'static str)]) -> RecipeDecl {
    RecipeDecl {
        name,
        entries,
        axes: &[],
        fixed: fixed(CullMode::None, None, 0),
        targets: TargetShape::Fixed {
            colors: [None; TARGET_SHAPE_COLORS],
            depth: None,
        },
        structures: &[],
    }
}

/// The recipe `render.apply_moves`.
pub const RENDER_APPLY_MOVES: RecipeDecl =
    compute("render.apply_moves", &[(Stage::Compute, "apply_moves")]);

/// The recipe `render.apply_steps`.
pub const RENDER_APPLY_STEPS: RecipeDecl =
    compute("render.apply_steps", &[(Stage::Compute, "apply_steps")]);

/// The recipe `render.view_setup`.
pub const RENDER_VIEW_SETUP: RecipeDecl =
    compute("render.view_setup", &[(Stage::Compute, "view_setup")]);

/// The recipe `render.cull_instances`.
pub const RENDER_CULL_INSTANCES: RecipeDecl = compute(
    "render.cull_instances",
    &[(Stage::Compute, "cull_instances")],
);

/// The recipe `render.write_meshlet_dispatch`.
pub const RENDER_WRITE_MESHLET_DISPATCH: RecipeDecl = compute(
    "render.write_meshlet_dispatch",
    &[(Stage::Compute, "write_meshlet_dispatch")],
);

/// The recipe `render.cull_meshlets`.
pub const RENDER_CULL_MESHLETS: RecipeDecl =
    compute("render.cull_meshlets", &[(Stage::Compute, "cull_meshlets")]);

/// The recipe `render.write_draw`.
pub const RENDER_WRITE_DRAW: RecipeDecl =
    compute("render.write_draw", &[(Stage::Compute, "write_draw")]);

/// The recipe `render.shade_plain`.
pub const RENDER_SHADE_PLAIN: RecipeDecl =
    compute("render.shade_plain", &[(Stage::Compute, "shade_plain")]);

/// The recipe `render.raster_instances`.
pub const RENDER_RASTER_INSTANCES: RecipeDecl = RecipeDecl {
    name: "render.raster_instances",
    entries: &[
        (Stage::Vertex, "raster_vertex"),
        (Stage::Fragment, "raster_fragment"),
    ],
    axes: &[],
    fixed: fixed(
        CullMode::Back,
        Some(DepthState {
            compare: CompareOp::Greater,
            write: true,
        }),
        1,
    ),
    targets: TargetShape::Fixed {
        colors: {
            let mut colors = [None; TARGET_SHAPE_COLORS];
            colors[0] = Some(TextureFormat::R32Uint);
            colors
        },
        depth: Some(TextureFormat::Depth32Float),
    },
    structures: &[],
};
