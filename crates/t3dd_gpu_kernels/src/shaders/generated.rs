//! What this crate shares with its shaders, generated from `shaders/manifest.toml` by the
//! command `shader_build.bindings.generate`: never changed by hand.

use bytemuck::{Pod, Zeroable};

// The hash of the manifest and of the sources of the structures, then that of this text,
// its line left out.
// SOURCE_HASH: f6923cda7af2d02d00716c2f318979e5225338dda68d697004bed9a6af668424
// GENERATED_HASH: cdc821d3557e6e0917b202300cd0628346658befe29bafe36fe6db45825520c7

/// `KernelPush` of `shaders/kernels.slang`: 80 bytes, in scalar alignment.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct KernelPush {
    /// At the byte 0, the index of a resource.
    pub source: u32,
    /// At the byte 4, the index of a resource.
    pub target: u32,
    /// At the byte 8, the index of a resource.
    pub spine: u32,
    /// At the byte 12, the index of a resource.
    pub count: u32,
    /// At the byte 16.
    pub count_word: u32,
    /// At the byte 20, the index of a resource.
    pub source_values: u32,
    /// At the byte 24, the index of a resource.
    pub target_values: u32,
    /// At the byte 28, the index of a resource.
    pub heads: u32,
    /// At the byte 32.
    pub capacity: u32,
    /// At the byte 36.
    pub tiles: u32,
    /// At the byte 40.
    pub shift: u32,
    /// At the byte 44.
    pub bound: u32,
    /// At the byte 48, the index of a resource.
    pub written_count: u32,
    /// At the byte 52.
    pub written_count_word: u32,
    /// At the byte 56.
    pub options: u32,
    /// At the byte 60.
    pub grid_x: u32,
    /// At the byte 64.
    pub digit_mask: u32,
    /// At the byte 68.
    pub reserved0: u32,
    /// At the byte 72.
    pub reserved1: u32,
    /// At the byte 76.
    pub reserved2: u32,
}

impl KernelPush {
    /// Fixed (format): the hash of its fields, their types and their offsets, which a package
    /// of shaders holds too.
    pub const LAYOUT_HASH: [u8; 32] = [
        0xc3, 0x48, 0x14, 0xc6, 0x86, 0xb2, 0xd6, 0xd6, 0x94, 0x17, 0x33, 0x0e, 0x7f, 0xc9, 0xad,
        0x6e, 0x5b, 0x16, 0x7d, 0x1d, 0x9c, 0x22, 0xaa, 0x6c, 0xce, 0xfb, 0xb9, 0x9f, 0xf1, 0x7b,
        0x7f, 0x48,
    ];

    /// Writes the index of the resource `source`.
    pub fn set_source(&mut self, index: t3dd_gpu::BindIndex) {
        self.source = index.0;
    }

    /// Writes the index of the resource `target`.
    pub fn set_target(&mut self, index: t3dd_gpu::BindIndex) {
        self.target = index.0;
    }

    /// Writes the index of the resource `spine`.
    pub fn set_spine(&mut self, index: t3dd_gpu::BindIndex) {
        self.spine = index.0;
    }

    /// Writes the index of the resource `count`.
    pub fn set_count(&mut self, index: t3dd_gpu::BindIndex) {
        self.count = index.0;
    }

    /// Writes the index of the resource `source_values`.
    pub fn set_source_values(&mut self, index: t3dd_gpu::BindIndex) {
        self.source_values = index.0;
    }

    /// Writes the index of the resource `target_values`.
    pub fn set_target_values(&mut self, index: t3dd_gpu::BindIndex) {
        self.target_values = index.0;
    }

    /// Writes the index of the resource `heads`.
    pub fn set_heads(&mut self, index: t3dd_gpu::BindIndex) {
        self.heads = index.0;
    }

    /// Writes the index of the resource `written_count`.
    pub fn set_written_count(&mut self, index: t3dd_gpu::BindIndex) {
        self.written_count = index.0;
    }
}

/// Fixed (format): the bytes of `KernelPush` in the shaders.
const _: () = assert!(size_of::<KernelPush>() == 80);

/// Fixed (format): the recipe `gpu_kernels.scan_reduce`, as its manifest declares it.
#[rustfmt::skip]
pub const GPU_KERNELS_SCAN_REDUCE: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "gpu_kernels.scan_reduce",
    entries: &[
        (t3dd_shader_package::format::Stage::Compute, "scan_reduce"),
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
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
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
        colors: [None, None, None, None, None, None, None, None],
        depth: None,
    },
    structures: &[
        ("KernelPush", t3dd_collections::ContentHash(KernelPush::LAYOUT_HASH)),
    ],
};

/// Fixed (format): the recipe `gpu_kernels.scan_spine`, as its manifest declares it.
#[rustfmt::skip]
pub const GPU_KERNELS_SCAN_SPINE: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "gpu_kernels.scan_spine",
    entries: &[
        (t3dd_shader_package::format::Stage::Compute, "scan_spine"),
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
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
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
        colors: [None, None, None, None, None, None, None, None],
        depth: None,
    },
    structures: &[
        ("KernelPush", t3dd_collections::ContentHash(KernelPush::LAYOUT_HASH)),
    ],
};

/// Fixed (format): the recipe `gpu_kernels.scan_downsweep`, as its manifest declares it.
#[rustfmt::skip]
pub const GPU_KERNELS_SCAN_DOWNSWEEP: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "gpu_kernels.scan_downsweep",
    entries: &[
        (t3dd_shader_package::format::Stage::Compute, "scan_downsweep"),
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
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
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
        colors: [None, None, None, None, None, None, None, None],
        depth: None,
    },
    structures: &[
        ("KernelPush", t3dd_collections::ContentHash(KernelPush::LAYOUT_HASH)),
    ],
};

/// Fixed (format): the recipe `gpu_kernels.sort_count`, as its manifest declares it.
#[rustfmt::skip]
pub const GPU_KERNELS_SORT_COUNT: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "gpu_kernels.sort_count",
    entries: &[
        (t3dd_shader_package::format::Stage::Compute, "sort_count"),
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
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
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
        colors: [None, None, None, None, None, None, None, None],
        depth: None,
    },
    structures: &[
        ("KernelPush", t3dd_collections::ContentHash(KernelPush::LAYOUT_HASH)),
    ],
};

/// Fixed (format): the recipe `gpu_kernels.sort_scatter`, as its manifest declares it.
#[rustfmt::skip]
pub const GPU_KERNELS_SORT_SCATTER: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "gpu_kernels.sort_scatter",
    entries: &[
        (t3dd_shader_package::format::Stage::Compute, "sort_scatter"),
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
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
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
        colors: [None, None, None, None, None, None, None, None],
        depth: None,
    },
    structures: &[
        ("KernelPush", t3dd_collections::ContentHash(KernelPush::LAYOUT_HASH)),
    ],
};

/// Fixed (format): the recipe `gpu_kernels.args_mark`, as its manifest declares it.
#[rustfmt::skip]
pub const GPU_KERNELS_ARGS_MARK: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "gpu_kernels.args_mark",
    entries: &[
        (t3dd_shader_package::format::Stage::Compute, "args_mark"),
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
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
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
        colors: [None, None, None, None, None, None, None, None],
        depth: None,
    },
    structures: &[
        ("KernelPush", t3dd_collections::ContentHash(KernelPush::LAYOUT_HASH)),
    ],
};

/// Fixed (format): the recipe `gpu_kernels.args_scatter`, as its manifest declares it.
#[rustfmt::skip]
pub const GPU_KERNELS_ARGS_SCATTER: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "gpu_kernels.args_scatter",
    entries: &[
        (t3dd_shader_package::format::Stage::Compute, "args_scatter"),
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
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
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
        colors: [None, None, None, None, None, None, None, None],
        depth: None,
    },
    structures: &[
        ("KernelPush", t3dd_collections::ContentHash(KernelPush::LAYOUT_HASH)),
    ],
};

/// Fixed (format): the recipe `gpu_kernels.args_encode`, as its manifest declares it.
#[rustfmt::skip]
pub const GPU_KERNELS_ARGS_ENCODE: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "gpu_kernels.args_encode",
    entries: &[
        (t3dd_shader_package::format::Stage::Compute, "args_encode"),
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
            t3dd_gpu::TargetBlend { blend: None, write_mask: 0 },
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
        colors: [None, None, None, None, None, None, None, None],
        depth: None,
    },
    structures: &[
        ("KernelPush", t3dd_collections::ContentHash(KernelPush::LAYOUT_HASH)),
    ],
};
