//! What this crate shares with its shaders, generated from `shaders/manifest.toml` by the
//! command `shader_build.bindings.generate`: never changed by hand.

use bytemuck::{Pod, Zeroable};

// The hash of the manifest and of the sources of the structures, then that of this text,
// its line left out.
// SOURCE_HASH: 699ebcb70a0ff65ff831304d9bb41bc3d55eb616032c8ff7f6f4aab67ca4bcf0
// GENERATED_HASH: 77c9cf08585aef4dc01225ae0aa5c88aa94e8fb92d423ee19c39571fae23d863

/// Fixed (format): a length the shaders give a field.
const LENGTH_2: usize = 2;

/// Fixed (format): a length the shaders give a field.
const LENGTH_4: usize = 4;

/// `FinalPassPush` of `shaders/final_pass.slang`: 80 bytes, in scalar alignment.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct FinalPassPush {
    /// At the byte 0.
    pub to_srgb_red: [f32; LENGTH_4],
    /// At the byte 16.
    pub to_srgb_green: [f32; LENGTH_4],
    /// At the byte 32.
    pub to_srgb_blue: [f32; LENGTH_4],
    /// At the byte 48.
    pub source_scale: [f32; LENGTH_2],
    /// At the byte 56.
    pub source_size: [u32; LENGTH_2],
    /// At the byte 64, the index of a resource.
    pub source: u32,
    /// At the byte 68, the index of a sampler.
    pub sampler: u32,
    /// At the byte 72.
    pub flags: u32,
    /// At the byte 76.
    pub paper_white: f32,
}

impl FinalPassPush {
    /// Fixed (format): the hash of its fields, their types and their offsets, which a package
    /// of shaders holds too.
    pub const LAYOUT_HASH: [u8; 32] = [
        0xef, 0x0d, 0xa1, 0xf1, 0xb7, 0xf4, 0xdb, 0xd0, 0xaa, 0x2a, 0x75, 0x9c, 0xde, 0x14, 0x25,
        0x7a, 0xe9, 0xdb, 0xab, 0x16, 0xe7, 0xc3, 0xfa, 0x45, 0xb9, 0x45, 0x69, 0x2d, 0x55, 0xdf,
        0x00, 0x05,
    ];

    /// Writes the index of the resource `source`.
    pub fn set_source(&mut self, index: t3dd_gpu::BindIndex) {
        self.source = index.0;
    }

    /// Writes the index of the sampler `sampler`.
    pub fn set_sampler(&mut self, index: t3dd_gpu::SamplerIndex) {
        self.sampler = index.0;
    }
}

/// Fixed (format): the bytes of `FinalPassPush` in the shaders.
const _: () = assert!(size_of::<FinalPassPush>() == 80);

/// `CoverPush` of `shaders/covers.slang`: 32 bytes, in scalar alignment.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct CoverPush {
    /// At the byte 0.
    pub edges: [f32; LENGTH_4],
    /// At the byte 16.
    pub corner: [u32; LENGTH_2],
    /// At the byte 24, the index of a resource.
    pub painted: u32,
    /// At the byte 28.
    pub filling: u32,
}

impl CoverPush {
    /// Fixed (format): the hash of its fields, their types and their offsets, which a package
    /// of shaders holds too.
    pub const LAYOUT_HASH: [u8; 32] = [
        0xa0, 0xd7, 0xd8, 0xac, 0xb7, 0xc5, 0x26, 0x79, 0xf2, 0x54, 0x8c, 0x76, 0xf4, 0xeb, 0x5a,
        0xce, 0x24, 0x60, 0x00, 0x55, 0x1a, 0xbe, 0xa2, 0x1d, 0x37, 0x88, 0xcb, 0x7b, 0x09, 0xc4,
        0xc0, 0x9b,
    ];

    /// Writes the index of the resource `painted`.
    pub fn set_painted(&mut self, index: t3dd_gpu::BindIndex) {
        self.painted = index.0;
    }
}

/// Fixed (format): the bytes of `CoverPush` in the shaders.
const _: () = assert!(size_of::<CoverPush>() == 32);

/// Fixed (format): the recipe `screen_pass.final_bgra8`, as its manifest declares it.
#[rustfmt::skip]
pub const SCREEN_PASS_FINAL_BGRA8: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "screen_pass.final_bgra8",
    entries: &[
        (t3dd_shader_package::format::Stage::Vertex, "final_vertex"),
        (t3dd_shader_package::format::Stage::Fragment, "final_fragment"),
    ],
    axes: &[],
    fixed: t3dd_gpu::FixedState {
        raster: t3dd_gpu::RasterState {
            cull: t3dd_gpu::CullMode::None,
            front: t3dd_gpu::FrontFace::CounterClockwise,
            fill: t3dd_gpu::FillMode::Solid,
            bias: t3dd_gpu::DepthBias { constant: 0, slope: 0.0, clamp: 0.0 },
            depth_clamp: false,
        },
        depth: None,
        stencil: None,
        blend: [
            t3dd_gpu::TargetBlend { blend: None, write_mask: 15 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
        ],
        topology: t3dd_gpu::PrimitiveKind::Triangles,
        samples: 1,
        alpha_to_coverage: false,
    },
    targets: t3dd_gpu::TargetShape::Fixed {
        colors: [Some(t3dd_gpu::TextureFormat::Bgra8Unorm), None, None, None, None, None, None, None],
        depth: None,
    },
    structures: &[
        ("FinalPassPush", t3dd_collections::ContentHash(FinalPassPush::LAYOUT_HASH)),
    ],
};

/// Fixed (format): the recipe `screen_pass.final_rgba8`, as its manifest declares it.
#[rustfmt::skip]
pub const SCREEN_PASS_FINAL_RGBA8: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "screen_pass.final_rgba8",
    entries: &[
        (t3dd_shader_package::format::Stage::Vertex, "final_vertex"),
        (t3dd_shader_package::format::Stage::Fragment, "final_fragment"),
    ],
    axes: &[],
    fixed: t3dd_gpu::FixedState {
        raster: t3dd_gpu::RasterState {
            cull: t3dd_gpu::CullMode::None,
            front: t3dd_gpu::FrontFace::CounterClockwise,
            fill: t3dd_gpu::FillMode::Solid,
            bias: t3dd_gpu::DepthBias { constant: 0, slope: 0.0, clamp: 0.0 },
            depth_clamp: false,
        },
        depth: None,
        stencil: None,
        blend: [
            t3dd_gpu::TargetBlend { blend: None, write_mask: 15 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
        ],
        topology: t3dd_gpu::PrimitiveKind::Triangles,
        samples: 1,
        alpha_to_coverage: false,
    },
    targets: t3dd_gpu::TargetShape::Fixed {
        colors: [Some(t3dd_gpu::TextureFormat::Rgba8Unorm), None, None, None, None, None, None, None],
        depth: None,
    },
    structures: &[
        ("FinalPassPush", t3dd_collections::ContentHash(FinalPassPush::LAYOUT_HASH)),
    ],
};

/// Fixed (format): the recipe `screen_pass.final_rgba16f`, as its manifest declares it.
#[rustfmt::skip]
pub const SCREEN_PASS_FINAL_RGBA16F: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "screen_pass.final_rgba16f",
    entries: &[
        (t3dd_shader_package::format::Stage::Vertex, "final_vertex"),
        (t3dd_shader_package::format::Stage::Fragment, "final_fragment"),
    ],
    axes: &["profile"],
    fixed: t3dd_gpu::FixedState {
        raster: t3dd_gpu::RasterState {
            cull: t3dd_gpu::CullMode::None,
            front: t3dd_gpu::FrontFace::CounterClockwise,
            fill: t3dd_gpu::FillMode::Solid,
            bias: t3dd_gpu::DepthBias { constant: 0, slope: 0.0, clamp: 0.0 },
            depth_clamp: false,
        },
        depth: None,
        stencil: None,
        blend: [
            t3dd_gpu::TargetBlend { blend: None, write_mask: 15 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
        ],
        topology: t3dd_gpu::PrimitiveKind::Triangles,
        samples: 1,
        alpha_to_coverage: false,
    },
    targets: t3dd_gpu::TargetShape::Fixed {
        colors: [Some(t3dd_gpu::TextureFormat::Rgba16Float), None, None, None, None, None, None, None],
        depth: None,
    },
    structures: &[
        ("FinalPassPush", t3dd_collections::ContentHash(FinalPassPush::LAYOUT_HASH)),
    ],
};

/// Fixed (format): the recipe `screen_pass.cover_bgra8`, as its manifest declares it.
#[rustfmt::skip]
pub const SCREEN_PASS_COVER_BGRA8: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "screen_pass.cover_bgra8",
    entries: &[
        (t3dd_shader_package::format::Stage::Vertex, "cover_vertex"),
        (t3dd_shader_package::format::Stage::Fragment, "cover_fragment"),
    ],
    axes: &[],
    fixed: t3dd_gpu::FixedState {
        raster: t3dd_gpu::RasterState {
            cull: t3dd_gpu::CullMode::None,
            front: t3dd_gpu::FrontFace::CounterClockwise,
            fill: t3dd_gpu::FillMode::Solid,
            bias: t3dd_gpu::DepthBias { constant: 0, slope: 0.0, clamp: 0.0 },
            depth_clamp: false,
        },
        depth: None,
        stencil: None,
        blend: [
            t3dd_gpu::TargetBlend { blend: Some(t3dd_gpu::BlendState { color: t3dd_gpu::BlendTerm { source: t3dd_gpu::BlendFactor::One, destination: t3dd_gpu::BlendFactor::OneMinusSourceAlpha, op: t3dd_gpu::BlendOp::Add }, alpha: t3dd_gpu::BlendTerm { source: t3dd_gpu::BlendFactor::One, destination: t3dd_gpu::BlendFactor::OneMinusSourceAlpha, op: t3dd_gpu::BlendOp::Add } }), write_mask: 15 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
        ],
        topology: t3dd_gpu::PrimitiveKind::Triangles,
        samples: 1,
        alpha_to_coverage: false,
    },
    targets: t3dd_gpu::TargetShape::Fixed {
        colors: [Some(t3dd_gpu::TextureFormat::Bgra8Unorm), None, None, None, None, None, None, None],
        depth: None,
    },
    structures: &[
        ("CoverPush", t3dd_collections::ContentHash(CoverPush::LAYOUT_HASH)),
    ],
};

/// Fixed (format): the recipe `screen_pass.cover_rgba8`, as its manifest declares it.
#[rustfmt::skip]
pub const SCREEN_PASS_COVER_RGBA8: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "screen_pass.cover_rgba8",
    entries: &[
        (t3dd_shader_package::format::Stage::Vertex, "cover_vertex"),
        (t3dd_shader_package::format::Stage::Fragment, "cover_fragment"),
    ],
    axes: &[],
    fixed: t3dd_gpu::FixedState {
        raster: t3dd_gpu::RasterState {
            cull: t3dd_gpu::CullMode::None,
            front: t3dd_gpu::FrontFace::CounterClockwise,
            fill: t3dd_gpu::FillMode::Solid,
            bias: t3dd_gpu::DepthBias { constant: 0, slope: 0.0, clamp: 0.0 },
            depth_clamp: false,
        },
        depth: None,
        stencil: None,
        blend: [
            t3dd_gpu::TargetBlend { blend: Some(t3dd_gpu::BlendState { color: t3dd_gpu::BlendTerm { source: t3dd_gpu::BlendFactor::One, destination: t3dd_gpu::BlendFactor::OneMinusSourceAlpha, op: t3dd_gpu::BlendOp::Add }, alpha: t3dd_gpu::BlendTerm { source: t3dd_gpu::BlendFactor::One, destination: t3dd_gpu::BlendFactor::OneMinusSourceAlpha, op: t3dd_gpu::BlendOp::Add } }), write_mask: 15 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
        ],
        topology: t3dd_gpu::PrimitiveKind::Triangles,
        samples: 1,
        alpha_to_coverage: false,
    },
    targets: t3dd_gpu::TargetShape::Fixed {
        colors: [Some(t3dd_gpu::TextureFormat::Rgba8Unorm), None, None, None, None, None, None, None],
        depth: None,
    },
    structures: &[
        ("CoverPush", t3dd_collections::ContentHash(CoverPush::LAYOUT_HASH)),
    ],
};
