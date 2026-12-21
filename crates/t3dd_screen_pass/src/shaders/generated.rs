//! What the final pass shares with its shaders: its block of pushed data and its recipes
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/002-architecture.md`
//! §3.5, §3.7), mirrors of `shaders/final_pass.slang` and `shaders/manifest.toml`.
//!
//! The command `shader_build.bindings.generate` writes this file from the sources, with the hash of
//! the layout of the block, which each recipe then names among its structures. Until that command is
//! there (`shader-build-L1`) the file is written by hand, field for field, under the names the command
//! gives; the test `the_block_follows_its_slang_source` compares it with the sources.

use bytemuck::{Pod, Zeroable};
use t3dd_gpu::{
    CullMode, DepthBias, EXTENT_AXES, FillMode, FixedState, FrontFace, PrimitiveKind, RasterState,
    TARGET_SHAPE_COLORS, TargetBlend, TargetShape, TextureFormat, WRITE_ALL,
};
use t3dd_math::VEC4_AXES;
use t3dd_shader::RecipeDecl;
use t3dd_shader_package::format::Stage;

/// The block of pushed data of the final pass: 80 bytes, in the closed form of §3.7.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub(crate) struct FinalPassPush {
    /// The line of the red of the matrix from the space of the source to linear sRGB; its fourth part
    /// is zero.
    pub to_srgb_red: [f32; VEC4_AXES],
    /// Its line of the green.
    pub to_srgb_green: [f32; VEC4_AXES],
    /// Its line of the blue.
    pub to_srgb_blue: [f32; VEC4_AXES],
    /// The texels of the source per pixel of the output, across and down.
    pub source_scale: [f32; EXTENT_AXES],
    /// The part of the source drawn, in texels.
    pub source_size: [u32; EXTENT_AXES],
    /// The index of the texture of the source.
    pub source: u32,
    /// The index of the sampler of a stretched read.
    pub sampler: u32,
    /// The bits `FLAG_*`.
    pub flags: u32,
    /// The light of a white sheet: 1 in the standard range.
    pub paper_white: f32,
}

/// Fixed (format): the state every recipe of the pass fixes: one triangle, no depth, no blending.
const FIXED: FixedState = FixedState {
    raster: RasterState {
        cull: CullMode::None,
        front: FrontFace::CounterClockwise,
        fill: FillMode::Solid,
        bias: DepthBias {
            constant: 0,
            slope: 0.0,
            clamp: 0.0,
        },
        depth_clamp: false,
    },
    depth: None,
    stencil: None,
    blend: {
        let mut blend = [TargetBlend {
            blend: None,
            write_mask: 0,
        }; TARGET_SHAPE_COLORS];
        blend[0].write_mask = WRITE_ALL;
        blend
    },
    topology: PrimitiveKind::Triangles,
    samples: 1,
    alpha_to_coverage: false,
};

/// The recipe `name` of the pass, for one target of `format`, varying by `axes`.
const fn recipe(
    name: &'static str,
    format: TextureFormat,
    axes: &'static [&'static str],
) -> RecipeDecl {
    let mut colors = [None; TARGET_SHAPE_COLORS];
    colors[0] = Some(format);
    RecipeDecl {
        name,
        entries: &[
            (Stage::Vertex, "final_vertex"),
            (Stage::Fragment, "final_fragment"),
        ],
        axes,
        fixed: FIXED,
        targets: TargetShape::Fixed {
            colors,
            depth: None,
        },
        structures: &[],
    }
}

/// The recipe that writes an output of 8 bits in the order BGRA, in the standard range.
pub(crate) static SCREEN_PASS_FINAL_BGRA8: RecipeDecl =
    recipe("screen_pass.final_bgra8", TextureFormat::Bgra8Unorm, &[]);
/// The recipe that writes an output of 8 bits in the order RGBA, in the standard range.
pub(crate) static SCREEN_PASS_FINAL_RGBA8: RecipeDecl =
    recipe("screen_pass.final_rgba8", TextureFormat::Rgba8Unorm, &[]);
/// The recipe that writes a target of half floats. Its axis `profile` chooses the program, by the rank
/// of `FinalProfile`: the profiles of a high range are tried in it, off screen.
pub(crate) static SCREEN_PASS_FINAL_RGBA16F: RecipeDecl = recipe(
    "screen_pass.final_rgba16f",
    TextureFormat::Rgba16Float,
    &["profile"],
);
