//! What this crate shares with its shaders, generated from `shaders/manifest.toml` by the
//! command `shader_build.bindings.generate`: never changed by hand.

use bytemuck::{Pod, Zeroable};

// The hash of the manifest and of the sources of the structures, then that of this text,
// its line left out.
// SOURCE_HASH: 2120ededc57c024d193e6a0772b983b79c2a3c3e32b9e5c95a575992142a975d
// GENERATED_HASH: 8633c6e652d30943937f75d4ca825d1fc07f74ab3840362725b4c013a9e05e34

/// Fixed (format): a length the shaders give a field.
const LENGTH_2: usize = 2;

/// Fixed (format): a length the shaders give a field.
const LENGTH_3: usize = 3;

/// Fixed (format): a length the shaders give a field.
const LENGTH_4: usize = 4;

/// `DrawDelta` of `shaders/scene.slang`: 64 bytes, in scalar alignment.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct DrawDelta {
    /// At the byte 0.
    pub entity_index: u32,
    /// At the byte 4.
    pub entity_generation: u32,
    /// At the byte 8.
    pub kind_and_flags: u32,
    /// At the byte 12.
    pub source: [u32; LENGTH_4],
    /// At the byte 28.
    pub materials: [u32; LENGTH_2],
    /// At the byte 36.
    pub layers: u32,
    /// At the byte 40.
    pub lod: u32,
    /// At the byte 44.
    pub distance: u32,
    /// At the byte 48.
    pub tint: [u32; LENGTH_2],
    /// At the byte 56.
    pub object_id: u32,
    /// At the byte 60.
    pub reserved: u32,
}

impl DrawDelta {
    /// Fixed (format): the hash of its fields, their types and their offsets, which a package
    /// of shaders holds too.
    pub const LAYOUT_HASH: [u8; 32] = [
        0x0b, 0x98, 0x05, 0x56, 0x93, 0x48, 0xcc, 0x4d, 0xe0, 0x6e, 0xdc, 0x19, 0x7f, 0x3e, 0x9c,
        0x72, 0x97, 0x2a, 0xd7, 0x0a, 0xf8, 0x99, 0xe8, 0x8d, 0xd6, 0x13, 0xda, 0x77, 0x16, 0x7d,
        0x6a, 0x9b,
    ];
}

/// Fixed (format): the bytes of `DrawDelta` in the shaders.
const _: () = assert!(size_of::<DrawDelta>() == 64);

/// `InstanceRecord` of `shaders/scene.slang`: 32 bytes, in scalar alignment.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct InstanceRecord {
    /// At the byte 0.
    pub mesh: u32,
    /// At the byte 4.
    pub materials: u32,
    /// At the byte 8.
    pub layers: u32,
    /// At the byte 12.
    pub flags_and_lod: u32,
    /// At the byte 16.
    pub distance: u32,
    /// At the byte 20.
    pub tint: u32,
    /// At the byte 24.
    pub object_id: u32,
    /// At the byte 28.
    pub mover: u32,
}

impl InstanceRecord {
    /// Fixed (format): the hash of its fields, their types and their offsets, which a package
    /// of shaders holds too.
    pub const LAYOUT_HASH: [u8; 32] = [
        0x73, 0x19, 0x0d, 0x15, 0x51, 0x9b, 0x87, 0x82, 0xa2, 0x78, 0x92, 0xc0, 0xd1, 0xce, 0xe3,
        0x41, 0xbf, 0x10, 0x5d, 0x0c, 0xa3, 0xcc, 0x11, 0x22, 0xd8, 0xc2, 0x79, 0xab, 0x92, 0x9c,
        0xd2, 0xdf,
    ];
}

/// Fixed (format): the bytes of `InstanceRecord` in the shaders.
const _: () = assert!(size_of::<InstanceRecord>() == 32);

/// `PlacementMove` of `shaders/scene.slang`: 8 bytes, in scalar alignment.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct PlacementMove {
    /// At the byte 0.
    pub from: u32,
    /// At the byte 4.
    pub to: u32,
}

impl PlacementMove {
    /// Fixed (format): the hash of its fields, their types and their offsets, which a package
    /// of shaders holds too.
    pub const LAYOUT_HASH: [u8; 32] = [
        0x84, 0xc0, 0xea, 0xca, 0xd1, 0x0c, 0x55, 0x32, 0x41, 0x3d, 0xb2, 0x4a, 0x99, 0x50, 0x82,
        0xf0, 0xe6, 0x74, 0xd4, 0xa2, 0xdb, 0xc8, 0x20, 0xe2, 0x8d, 0x25, 0x39, 0x19, 0x2e, 0x93,
        0xd9, 0x19,
    ];
}

/// Fixed (format): the bytes of `PlacementMove` in the shaders.
const _: () = assert!(size_of::<PlacementMove>() == 8);

/// `MeshRecord` of `shaders/scene.slang`: 64 bytes, in scalar alignment.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct MeshRecord {
    /// At the byte 0.
    pub sphere_center: [f32; LENGTH_3],
    /// At the byte 12.
    pub sphere_radius: f32,
    /// At the byte 16.
    pub grid_step: f32,
    /// At the byte 20.
    pub meshlet_count: u32,
    /// At the byte 24, the index of a resource.
    pub headers_buffer: u32,
    /// At the byte 28.
    pub headers_word: u32,
    /// At the byte 32, the index of a resource.
    pub vertices_buffer: u32,
    /// At the byte 36.
    pub vertices_word: u32,
    /// At the byte 40, the index of a resource.
    pub triangles_buffer: u32,
    /// At the byte 44.
    pub triangles_word: u32,
    /// At the byte 48.
    pub vertex_words: u32,
    /// At the byte 52.
    pub reserved0: u32,
    /// At the byte 56.
    pub reserved1: u32,
    /// At the byte 60.
    pub reserved2: u32,
}

impl MeshRecord {
    /// Fixed (format): the hash of its fields, their types and their offsets, which a package
    /// of shaders holds too.
    pub const LAYOUT_HASH: [u8; 32] = [
        0x20, 0x18, 0xff, 0xa0, 0x5f, 0xd4, 0xe4, 0xff, 0xfa, 0xd8, 0xdb, 0x5b, 0x75, 0x12, 0x0d,
        0x84, 0xad, 0x6d, 0xbb, 0x1f, 0x40, 0x62, 0xd2, 0xf4, 0xee, 0xd9, 0x19, 0x49, 0xca, 0x16,
        0x9c, 0xe9,
    ];

    /// Writes the index of the resource `headers_buffer`.
    pub fn set_headers_buffer(&mut self, index: t3dd_gpu::BindIndex) {
        self.headers_buffer = index.0;
    }

    /// Writes the index of the resource `vertices_buffer`.
    pub fn set_vertices_buffer(&mut self, index: t3dd_gpu::BindIndex) {
        self.vertices_buffer = index.0;
    }

    /// Writes the index of the resource `triangles_buffer`.
    pub fn set_triangles_buffer(&mut self, index: t3dd_gpu::BindIndex) {
        self.triangles_buffer = index.0;
    }
}

/// Fixed (format): the bytes of `MeshRecord` in the shaders.
const _: () = assert!(size_of::<MeshRecord>() == 64);

/// `SceneTable` of `shaders/scene.slang`: 32 bytes, in scalar alignment.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct SceneTable {
    /// At the byte 0.
    pub block_slots: u32,
    /// At the byte 4.
    pub block_count: u32,
    /// At the byte 8, the index of a resource.
    pub entities_buffer: u32,
    /// At the byte 12.
    pub entity_count: u32,
    /// At the byte 16, the index of a resource.
    pub waiting_buffer: u32,
    /// At the byte 20.
    pub waiting_count: u32,
    /// At the byte 24, the index of a resource.
    pub meshes_buffer: u32,
    /// At the byte 28.
    pub mesh_count: u32,
}

impl SceneTable {
    /// Fixed (format): the hash of its fields, their types and their offsets, which a package
    /// of shaders holds too.
    pub const LAYOUT_HASH: [u8; 32] = [
        0x34, 0x51, 0x30, 0x04, 0x8f, 0xef, 0x41, 0x76, 0x9a, 0x7c, 0x2f, 0xa1, 0x9b, 0xe6, 0xb5,
        0x27, 0x1f, 0x62, 0x10, 0x7e, 0x0f, 0x61, 0xf7, 0xc4, 0x6a, 0x2f, 0xa5, 0xcd, 0x52, 0x76,
        0xfe, 0x75,
    ];

    /// Writes the index of the resource `entities_buffer`.
    pub fn set_entities_buffer(&mut self, index: t3dd_gpu::BindIndex) {
        self.entities_buffer = index.0;
    }

    /// Writes the index of the resource `waiting_buffer`.
    pub fn set_waiting_buffer(&mut self, index: t3dd_gpu::BindIndex) {
        self.waiting_buffer = index.0;
    }

    /// Writes the index of the resource `meshes_buffer`.
    pub fn set_meshes_buffer(&mut self, index: t3dd_gpu::BindIndex) {
        self.meshes_buffer = index.0;
    }
}

/// Fixed (format): the bytes of `SceneTable` in the shaders.
const _: () = assert!(size_of::<SceneTable>() == 32);

/// `PlainLight` of `shaders/scene.slang`: 64 bytes, in scalar alignment.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct PlainLight {
    /// At the byte 0.
    pub sun_direction: [f32; LENGTH_3],
    /// At the byte 12.
    pub exposure: f32,
    /// At the byte 16.
    pub sun_color: [f32; LENGTH_3],
    /// At the byte 28.
    pub reserved0: u32,
    /// At the byte 32.
    pub sky_color: [f32; LENGTH_3],
    /// At the byte 44.
    pub reserved1: u32,
    /// At the byte 48.
    pub ground_color: [f32; LENGTH_3],
    /// At the byte 60.
    pub reserved2: u32,
}

impl PlainLight {
    /// Fixed (format): the hash of its fields, their types and their offsets, which a package
    /// of shaders holds too.
    pub const LAYOUT_HASH: [u8; 32] = [
        0x0b, 0x22, 0xc8, 0x05, 0x71, 0xf5, 0x40, 0x74, 0xef, 0x9d, 0x6f, 0x4c, 0x00, 0xf9, 0x20,
        0x4d, 0x23, 0x7c, 0x97, 0x4b, 0x56, 0xb5, 0x1d, 0x3b, 0x81, 0x28, 0x20, 0x4e, 0x0b, 0x55,
        0x44, 0x11,
    ];
}

/// Fixed (format): the bytes of `PlainLight` in the shaders.
const _: () = assert!(size_of::<PlainLight>() == 64);

/// `CameraBlock` of `shaders/scene.slang`: 64 bytes, in scalar alignment.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct CameraBlock {
    /// At the byte 0.
    pub position_high: [f32; LENGTH_3],
    /// At the byte 12.
    pub position_low: [f32; LENGTH_3],
    /// At the byte 24.
    pub rotation: [f32; LENGTH_4],
    /// At the byte 40.
    pub half_width: f32,
    /// At the byte 44.
    pub half_height: f32,
    /// At the byte 48.
    pub near_m: f32,
    /// At the byte 52.
    pub depth_m: f32,
    /// At the byte 56.
    pub layers: u32,
    /// At the byte 60.
    pub extent: u32,
}

impl CameraBlock {
    /// Fixed (format): the hash of its fields, their types and their offsets, which a package
    /// of shaders holds too.
    pub const LAYOUT_HASH: [u8; 32] = [
        0xa5, 0xef, 0xc4, 0xed, 0x24, 0xf4, 0xdc, 0x31, 0x8b, 0xef, 0xfa, 0xe1, 0xc1, 0xd0, 0xd0,
        0x37, 0xdd, 0x7c, 0x12, 0x86, 0xdb, 0xd0, 0xc2, 0x1d, 0xa6, 0xe5, 0x80, 0x85, 0x02, 0x77,
        0x27, 0xb5,
    ];
}

/// Fixed (format): the bytes of `CameraBlock` in the shaders.
const _: () = assert!(size_of::<CameraBlock>() == 64);

/// `CullCounts` of `shaders/scene.slang`: 64 bytes, in scalar alignment.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct CullCounts {
    /// At the byte 0.
    pub instances_tested: u32,
    /// At the byte 4.
    pub instances_kept: u32,
    /// At the byte 8.
    pub instances_hidden: u32,
    /// At the byte 12.
    pub instances_by_distance: u32,
    /// At the byte 16.
    pub instances_by_frustum: u32,
    /// At the byte 20.
    pub meshlets_tested: u32,
    /// At the byte 24.
    pub meshlets_kept: u32,
    /// At the byte 28.
    pub meshlets_by_frustum: u32,
    /// At the byte 32.
    pub meshlets_overflow: u32,
    /// At the byte 36.
    pub triangles: u32,
    /// At the byte 40.
    pub draws: u32,
    /// At the byte 44.
    pub mesh_pending: u32,
    /// At the byte 48.
    pub meshlets_by_cone: u32,
    /// At the byte 52.
    pub meshlets_by_size: u32,
    /// At the byte 56.
    pub rests: u32,
    /// At the byte 60.
    pub reserved: u32,
}

impl CullCounts {
    /// Fixed (format): the hash of its fields, their types and their offsets, which a package
    /// of shaders holds too.
    pub const LAYOUT_HASH: [u8; 32] = [
        0x0b, 0xf7, 0xa3, 0x12, 0x2c, 0xc3, 0xdb, 0x4b, 0xc3, 0x5d, 0xad, 0xc5, 0xcc, 0x53, 0x44,
        0xc4, 0x7f, 0x43, 0x4c, 0xe9, 0x54, 0x97, 0xe0, 0x66, 0x9d, 0xa9, 0x7c, 0xf0, 0x19, 0x94,
        0xa2, 0x82,
    ];
}

/// Fixed (format): the bytes of `CullCounts` in the shaders.
const _: () = assert!(size_of::<CullCounts>() == 64);

/// `SceneApplyPush` of `shaders/scene_apply.slang`: 32 bytes, in scalar alignment.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct SceneApplyPush {
    /// At the byte 0, the index of a resource.
    pub scene: u32,
    /// At the byte 4, the index of a resource.
    pub records: u32,
    /// At the byte 8.
    pub records_word: u32,
    /// At the byte 12.
    pub count: u32,
    /// At the byte 16.
    pub grid_width: u32,
    /// At the byte 20.
    pub reserved0: u32,
    /// At the byte 24.
    pub reserved1: u32,
    /// At the byte 28.
    pub reserved2: u32,
}

impl SceneApplyPush {
    /// Fixed (format): the hash of its fields, their types and their offsets, which a package
    /// of shaders holds too.
    pub const LAYOUT_HASH: [u8; 32] = [
        0xb6, 0x86, 0x11, 0xc3, 0x0b, 0xd3, 0xe2, 0x72, 0x24, 0x52, 0x91, 0x2c, 0xbb, 0x23, 0xea,
        0x19, 0xed, 0xe8, 0x6f, 0x53, 0xb6, 0x77, 0xac, 0xe8, 0xf6, 0x09, 0x8f, 0x56, 0x31, 0xe9,
        0xd1, 0x7b,
    ];

    /// Writes the index of the resource `scene`.
    pub fn set_scene(&mut self, index: t3dd_gpu::BindIndex) {
        self.scene = index.0;
    }

    /// Writes the index of the resource `records`.
    pub fn set_records(&mut self, index: t3dd_gpu::BindIndex) {
        self.records = index.0;
    }
}

/// Fixed (format): the bytes of `SceneApplyPush` in the shaders.
const _: () = assert!(size_of::<SceneApplyPush>() == 32);

/// `ViewSetupPush` of `shaders/view_setup.slang`: 32 bytes, in scalar alignment.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct ViewSetupPush {
    /// At the byte 0, the index of a resource.
    pub cameras: u32,
    /// At the byte 4.
    pub cameras_at: u32,
    /// At the byte 8, the index of a resource.
    pub views: u32,
    /// At the byte 12, the index of a resource.
    pub counts: u32,
    /// At the byte 16, the index of a resource.
    pub heads: u32,
    /// At the byte 20.
    pub reserved0: u32,
    /// At the byte 24.
    pub reserved1: u32,
    /// At the byte 28.
    pub reserved2: u32,
}

impl ViewSetupPush {
    /// Fixed (format): the hash of its fields, their types and their offsets, which a package
    /// of shaders holds too.
    pub const LAYOUT_HASH: [u8; 32] = [
        0x13, 0x2d, 0x5e, 0x4c, 0x27, 0x37, 0xa9, 0x8b, 0x88, 0x61, 0x2a, 0x72, 0x43, 0xde, 0x8a,
        0x30, 0x61, 0xc3, 0x0f, 0x1b, 0x6c, 0xaf, 0x17, 0x10, 0x7b, 0xc3, 0xe3, 0xa5, 0x02, 0xa7,
        0x08, 0xb6,
    ];

    /// Writes the index of the resource `cameras`.
    pub fn set_cameras(&mut self, index: t3dd_gpu::BindIndex) {
        self.cameras = index.0;
    }

    /// Writes the index of the resource `views`.
    pub fn set_views(&mut self, index: t3dd_gpu::BindIndex) {
        self.views = index.0;
    }

    /// Writes the index of the resource `counts`.
    pub fn set_counts(&mut self, index: t3dd_gpu::BindIndex) {
        self.counts = index.0;
    }

    /// Writes the index of the resource `heads`.
    pub fn set_heads(&mut self, index: t3dd_gpu::BindIndex) {
        self.heads = index.0;
    }
}

/// Fixed (format): the bytes of `ViewSetupPush` in the shaders.
const _: () = assert!(size_of::<ViewSetupPush>() == 32);

/// `CullInstancesPush` of `shaders/cull_instances.slang`: 48 bytes, in scalar alignment.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct CullInstancesPush {
    /// At the byte 0, the index of a resource.
    pub scene: u32,
    /// At the byte 4, the index of a resource.
    pub views: u32,
    /// At the byte 8, the index of a resource.
    pub counts: u32,
    /// At the byte 12, the index of a resource.
    pub list: u32,
    /// At the byte 16, the index of a resource.
    pub starts: u32,
    /// At the byte 20, the index of a resource.
    pub owners: u32,
    /// At the byte 24, the index of a resource.
    pub heads: u32,
    /// At the byte 28, the index of a resource.
    pub arguments: u32,
    /// At the byte 32.
    pub slots: u32,
    /// At the byte 36.
    pub grid_width: u32,
    /// At the byte 40.
    pub instance_capacity: u32,
    /// At the byte 44.
    pub total_word: u32,
}

impl CullInstancesPush {
    /// Fixed (format): the hash of its fields, their types and their offsets, which a package
    /// of shaders holds too.
    pub const LAYOUT_HASH: [u8; 32] = [
        0xf5, 0x48, 0x94, 0x02, 0x23, 0xfb, 0xa3, 0x2d, 0xa4, 0xc8, 0xd0, 0x42, 0xdb, 0xd5, 0xd9,
        0x09, 0x5b, 0x9d, 0x5e, 0x45, 0xfb, 0x39, 0xe6, 0xf5, 0xf3, 0x36, 0x44, 0x68, 0x8d, 0xad,
        0x1f, 0x34,
    ];

    /// Writes the index of the resource `scene`.
    pub fn set_scene(&mut self, index: t3dd_gpu::BindIndex) {
        self.scene = index.0;
    }

    /// Writes the index of the resource `views`.
    pub fn set_views(&mut self, index: t3dd_gpu::BindIndex) {
        self.views = index.0;
    }

    /// Writes the index of the resource `counts`.
    pub fn set_counts(&mut self, index: t3dd_gpu::BindIndex) {
        self.counts = index.0;
    }

    /// Writes the index of the resource `list`.
    pub fn set_list(&mut self, index: t3dd_gpu::BindIndex) {
        self.list = index.0;
    }

    /// Writes the index of the resource `starts`.
    pub fn set_starts(&mut self, index: t3dd_gpu::BindIndex) {
        self.starts = index.0;
    }

    /// Writes the index of the resource `owners`.
    pub fn set_owners(&mut self, index: t3dd_gpu::BindIndex) {
        self.owners = index.0;
    }

    /// Writes the index of the resource `heads`.
    pub fn set_heads(&mut self, index: t3dd_gpu::BindIndex) {
        self.heads = index.0;
    }

    /// Writes the index of the resource `arguments`.
    pub fn set_arguments(&mut self, index: t3dd_gpu::BindIndex) {
        self.arguments = index.0;
    }
}

/// Fixed (format): the bytes of `CullInstancesPush` in the shaders.
const _: () = assert!(size_of::<CullInstancesPush>() == 48);

/// `CullMeshletsPush` of `shaders/cull_meshlets.slang`: 64 bytes, in scalar alignment.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct CullMeshletsPush {
    /// At the byte 0, the index of a resource.
    pub scene: u32,
    /// At the byte 4, the index of a resource.
    pub views: u32,
    /// At the byte 8, the index of a resource.
    pub counts: u32,
    /// At the byte 12, the index of a resource.
    pub instances: u32,
    /// At the byte 16, the index of a resource.
    pub starts: u32,
    /// At the byte 20, the index of a resource.
    pub owners: u32,
    /// At the byte 24, the index of a resource.
    pub heads: u32,
    /// At the byte 28, the index of a resource.
    pub spine: u32,
    /// At the byte 32, the index of a resource.
    pub list: u32,
    /// At the byte 36.
    pub total_word: u32,
    /// At the byte 40.
    pub instance_capacity: u32,
    /// At the byte 44.
    pub tests: u32,
    /// At the byte 48.
    pub reserved0: u32,
    /// At the byte 52.
    pub reserved1: u32,
    /// At the byte 56.
    pub reserved2: u32,
    /// At the byte 60.
    pub reserved3: u32,
}

impl CullMeshletsPush {
    /// Fixed (format): the hash of its fields, their types and their offsets, which a package
    /// of shaders holds too.
    pub const LAYOUT_HASH: [u8; 32] = [
        0x70, 0x6b, 0x6d, 0x94, 0x93, 0x29, 0xc3, 0xa2, 0x75, 0xb1, 0x4f, 0x84, 0x60, 0x4a, 0x77,
        0x40, 0xa7, 0x0f, 0x99, 0xab, 0x59, 0xc6, 0x46, 0x71, 0xdb, 0xc7, 0x34, 0x0a, 0x4f, 0x44,
        0x6e, 0x0f,
    ];

    /// Writes the index of the resource `scene`.
    pub fn set_scene(&mut self, index: t3dd_gpu::BindIndex) {
        self.scene = index.0;
    }

    /// Writes the index of the resource `views`.
    pub fn set_views(&mut self, index: t3dd_gpu::BindIndex) {
        self.views = index.0;
    }

    /// Writes the index of the resource `counts`.
    pub fn set_counts(&mut self, index: t3dd_gpu::BindIndex) {
        self.counts = index.0;
    }

    /// Writes the index of the resource `instances`.
    pub fn set_instances(&mut self, index: t3dd_gpu::BindIndex) {
        self.instances = index.0;
    }

    /// Writes the index of the resource `starts`.
    pub fn set_starts(&mut self, index: t3dd_gpu::BindIndex) {
        self.starts = index.0;
    }

    /// Writes the index of the resource `owners`.
    pub fn set_owners(&mut self, index: t3dd_gpu::BindIndex) {
        self.owners = index.0;
    }

    /// Writes the index of the resource `heads`.
    pub fn set_heads(&mut self, index: t3dd_gpu::BindIndex) {
        self.heads = index.0;
    }

    /// Writes the index of the resource `spine`.
    pub fn set_spine(&mut self, index: t3dd_gpu::BindIndex) {
        self.spine = index.0;
    }

    /// Writes the index of the resource `list`.
    pub fn set_list(&mut self, index: t3dd_gpu::BindIndex) {
        self.list = index.0;
    }
}

/// Fixed (format): the bytes of `CullMeshletsPush` in the shaders.
const _: () = assert!(size_of::<CullMeshletsPush>() == 64);

/// `SortGroupsPush` of `shaders/sort_groups.slang`: 48 bytes, in scalar alignment.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct SortGroupsPush {
    /// At the byte 0, the index of a resource.
    pub counts: u32,
    /// At the byte 4, the index of a resource.
    pub heads: u32,
    /// At the byte 8, the index of a resource.
    pub list: u32,
    /// At the byte 12, the index of a resource.
    pub target: u32,
    /// At the byte 16, the index of a resource.
    pub records: u32,
    /// At the byte 20, the index of a resource.
    pub arguments: u32,
    /// At the byte 24.
    pub max_triangles: u32,
    /// At the byte 28.
    pub view_count: u32,
    /// At the byte 32.
    pub reserved0: u32,
    /// At the byte 36.
    pub reserved1: u32,
    /// At the byte 40.
    pub reserved2: u32,
    /// At the byte 44.
    pub reserved3: u32,
}

impl SortGroupsPush {
    /// Fixed (format): the hash of its fields, their types and their offsets, which a package
    /// of shaders holds too.
    pub const LAYOUT_HASH: [u8; 32] = [
        0x27, 0xca, 0xa2, 0x38, 0x71, 0xa0, 0xd8, 0x6d, 0xed, 0x25, 0x66, 0xf1, 0x74, 0xbb, 0xc6,
        0x62, 0x21, 0xa2, 0xcc, 0x7a, 0xa3, 0xdc, 0x3a, 0x3c, 0x7c, 0x21, 0x15, 0x70, 0x8a, 0xa1,
        0xd3, 0xe9,
    ];

    /// Writes the index of the resource `counts`.
    pub fn set_counts(&mut self, index: t3dd_gpu::BindIndex) {
        self.counts = index.0;
    }

    /// Writes the index of the resource `heads`.
    pub fn set_heads(&mut self, index: t3dd_gpu::BindIndex) {
        self.heads = index.0;
    }

    /// Writes the index of the resource `list`.
    pub fn set_list(&mut self, index: t3dd_gpu::BindIndex) {
        self.list = index.0;
    }

    /// Writes the index of the resource `target`.
    pub fn set_target(&mut self, index: t3dd_gpu::BindIndex) {
        self.target = index.0;
    }

    /// Writes the index of the resource `records`.
    pub fn set_records(&mut self, index: t3dd_gpu::BindIndex) {
        self.records = index.0;
    }

    /// Writes the index of the resource `arguments`.
    pub fn set_arguments(&mut self, index: t3dd_gpu::BindIndex) {
        self.arguments = index.0;
    }
}

/// Fixed (format): the bytes of `SortGroupsPush` in the shaders.
const _: () = assert!(size_of::<SortGroupsPush>() == 48);

/// `RasterPush` of `shaders/raster_instances.slang`: 48 bytes, in scalar alignment.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct RasterPush {
    /// At the byte 0, the index of a resource.
    pub scene: u32,
    /// At the byte 4, the index of a resource.
    pub views: u32,
    /// At the byte 8, the index of a resource.
    pub instances: u32,
    /// At the byte 12, the index of a resource.
    pub list: u32,
    /// At the byte 16.
    pub view: u32,
    /// At the byte 20.
    pub first_instance: u32,
    /// At the byte 24.
    pub first_meshlet: u32,
    /// At the byte 28, the index of a resource.
    pub heads: u32,
    /// At the byte 32.
    pub covered: [f32; LENGTH_2],
    /// At the byte 40.
    pub material_group: u32,
    /// At the byte 44.
    pub reserved: u32,
}

impl RasterPush {
    /// Fixed (format): the hash of its fields, their types and their offsets, which a package
    /// of shaders holds too.
    pub const LAYOUT_HASH: [u8; 32] = [
        0x24, 0x69, 0x81, 0x3d, 0x19, 0x85, 0xd7, 0xdb, 0x66, 0xbb, 0xb5, 0x3a, 0x4e, 0xe1, 0x44,
        0xf0, 0x7d, 0x71, 0x20, 0x50, 0x3a, 0x68, 0x56, 0x0d, 0x79, 0x38, 0x6f, 0xa9, 0xec, 0xce,
        0xb6, 0x66,
    ];

    /// Writes the index of the resource `scene`.
    pub fn set_scene(&mut self, index: t3dd_gpu::BindIndex) {
        self.scene = index.0;
    }

    /// Writes the index of the resource `views`.
    pub fn set_views(&mut self, index: t3dd_gpu::BindIndex) {
        self.views = index.0;
    }

    /// Writes the index of the resource `instances`.
    pub fn set_instances(&mut self, index: t3dd_gpu::BindIndex) {
        self.instances = index.0;
    }

    /// Writes the index of the resource `list`.
    pub fn set_list(&mut self, index: t3dd_gpu::BindIndex) {
        self.list = index.0;
    }

    /// Writes the index of the resource `heads`.
    pub fn set_heads(&mut self, index: t3dd_gpu::BindIndex) {
        self.heads = index.0;
    }
}

/// Fixed (format): the bytes of `RasterPush` in the shaders.
const _: () = assert!(size_of::<RasterPush>() == 48);

/// `ShadePush` of `shaders/shade_plain.slang`: 64 bytes, in scalar alignment.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct ShadePush {
    /// At the byte 0, the index of a resource.
    pub light: u32,
    /// At the byte 4.
    pub light_at: u32,
    /// At the byte 8.
    pub extent: [u32; LENGTH_2],
    /// At the byte 16, the index of a resource.
    pub scene: u32,
    /// At the byte 20, the index of a resource.
    pub views: u32,
    /// At the byte 24, the index of a resource.
    pub instances: u32,
    /// At the byte 28, the index of a resource.
    pub list: u32,
    /// At the byte 32.
    pub view: u32,
    /// At the byte 36.
    pub first_instance: u32,
    /// At the byte 40.
    pub first_meshlet: u32,
    /// At the byte 44, the index of a resource.
    pub visibility: u32,
    /// At the byte 48, the index of a resource.
    pub depth: u32,
    /// At the byte 52, the index of a resource.
    pub color: u32,
    /// At the byte 56.
    pub reserved0: u32,
    /// At the byte 60.
    pub reserved1: u32,
}

impl ShadePush {
    /// Fixed (format): the hash of its fields, their types and their offsets, which a package
    /// of shaders holds too.
    pub const LAYOUT_HASH: [u8; 32] = [
        0x11, 0x6a, 0x73, 0x2a, 0x1e, 0x97, 0x29, 0x2e, 0x49, 0x15, 0xfe, 0x74, 0xe1, 0xff, 0x2b,
        0x52, 0x79, 0xb6, 0x9b, 0xbe, 0xe5, 0x6e, 0x4c, 0x39, 0x73, 0xd6, 0xe1, 0xb3, 0x78, 0x4c,
        0x80, 0xc0,
    ];

    /// Writes the index of the resource `light`.
    pub fn set_light(&mut self, index: t3dd_gpu::BindIndex) {
        self.light = index.0;
    }

    /// Writes the index of the resource `scene`.
    pub fn set_scene(&mut self, index: t3dd_gpu::BindIndex) {
        self.scene = index.0;
    }

    /// Writes the index of the resource `views`.
    pub fn set_views(&mut self, index: t3dd_gpu::BindIndex) {
        self.views = index.0;
    }

    /// Writes the index of the resource `instances`.
    pub fn set_instances(&mut self, index: t3dd_gpu::BindIndex) {
        self.instances = index.0;
    }

    /// Writes the index of the resource `list`.
    pub fn set_list(&mut self, index: t3dd_gpu::BindIndex) {
        self.list = index.0;
    }

    /// Writes the index of the resource `visibility`.
    pub fn set_visibility(&mut self, index: t3dd_gpu::BindIndex) {
        self.visibility = index.0;
    }

    /// Writes the index of the resource `depth`.
    pub fn set_depth(&mut self, index: t3dd_gpu::BindIndex) {
        self.depth = index.0;
    }

    /// Writes the index of the resource `color`.
    pub fn set_color(&mut self, index: t3dd_gpu::BindIndex) {
        self.color = index.0;
    }
}

/// Fixed (format): the bytes of `ShadePush` in the shaders.
const _: () = assert!(size_of::<ShadePush>() == 64);

/// `HelperPush` of `shaders/helpers.slang`: 64 bytes, in scalar alignment.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct HelperPush {
    /// At the byte 0, the index of a resource.
    pub items: u32,
    /// At the byte 4, the index of a resource.
    pub views: u32,
    /// At the byte 8, the index of a resource.
    pub depth: u32,
    /// At the byte 12.
    pub view: u32,
    /// At the byte 16.
    pub first: u32,
    /// At the byte 20.
    pub kind: u32,
    /// At the byte 24.
    pub on_top: u32,
    /// At the byte 28.
    pub circle_segments: u32,
    /// At the byte 32.
    pub extent: [u32; LENGTH_2],
    /// At the byte 40.
    pub capacity: [u32; LENGTH_2],
    /// At the byte 48.
    pub arrow_shaft: f32,
    /// At the byte 52.
    pub arrow_head: f32,
    /// At the byte 56.
    pub softness: f32,
    /// At the byte 60.
    pub depth_slack: f32,
}

impl HelperPush {
    /// Fixed (format): the hash of its fields, their types and their offsets, which a package
    /// of shaders holds too.
    pub const LAYOUT_HASH: [u8; 32] = [
        0xb4, 0x04, 0xd3, 0x57, 0xda, 0x5a, 0xff, 0x56, 0x2f, 0x6f, 0x3f, 0x4b, 0xb6, 0xb8, 0xb7,
        0x02, 0x59, 0x00, 0xed, 0xea, 0x21, 0x19, 0x63, 0x37, 0x3d, 0xe8, 0xbf, 0xa8, 0x1e, 0xb6,
        0x1e, 0x5d,
    ];

    /// Writes the index of the resource `items`.
    pub fn set_items(&mut self, index: t3dd_gpu::BindIndex) {
        self.items = index.0;
    }

    /// Writes the index of the resource `views`.
    pub fn set_views(&mut self, index: t3dd_gpu::BindIndex) {
        self.views = index.0;
    }

    /// Writes the index of the resource `depth`.
    pub fn set_depth(&mut self, index: t3dd_gpu::BindIndex) {
        self.depth = index.0;
    }
}

/// Fixed (format): the bytes of `HelperPush` in the shaders.
const _: () = assert!(size_of::<HelperPush>() == 64);

/// `HelperOrigin` of `shaders/helpers.slang`: 32 bytes, in scalar alignment.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct HelperOrigin {
    /// At the byte 0.
    pub high: [f32; LENGTH_3],
    /// At the byte 12.
    pub low: [f32; LENGTH_3],
    /// At the byte 24.
    pub reserved0: u32,
    /// At the byte 28.
    pub reserved1: u32,
}

impl HelperOrigin {
    /// Fixed (format): the hash of its fields, their types and their offsets, which a package
    /// of shaders holds too.
    pub const LAYOUT_HASH: [u8; 32] = [
        0xf4, 0x48, 0x8a, 0xbd, 0xd4, 0x83, 0x0d, 0x76, 0x20, 0x8e, 0x0d, 0xcb, 0x56, 0x9e, 0xe8,
        0xae, 0x1c, 0x25, 0xb6, 0x90, 0xdf, 0xae, 0x2c, 0x5b, 0x4f, 0x98, 0x21, 0x48, 0x72, 0xa7,
        0x55, 0xad,
    ];
}

/// Fixed (format): the bytes of `HelperOrigin` in the shaders.
const _: () = assert!(size_of::<HelperOrigin>() == 32);

/// `HelperRecord` of `shaders/helpers.slang`: 32 bytes, in scalar alignment.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct HelperRecord {
    /// At the byte 0.
    pub from: [f32; LENGTH_3],
    /// At the byte 12.
    pub to: [f32; LENGTH_3],
    /// At the byte 24.
    pub color: u32,
    /// At the byte 28.
    pub widths: u32,
}

impl HelperRecord {
    /// Fixed (format): the hash of its fields, their types and their offsets, which a package
    /// of shaders holds too.
    pub const LAYOUT_HASH: [u8; 32] = [
        0x62, 0x0a, 0x9b, 0x8e, 0xc8, 0xb2, 0xdf, 0xe9, 0x73, 0xba, 0x12, 0xe2, 0x7f, 0x65, 0x5e,
        0xf4, 0xd4, 0xa7, 0x3b, 0x0f, 0xa6, 0x92, 0x8a, 0x7a, 0x3e, 0xa3, 0xf1, 0xfd, 0x60, 0xdf,
        0x82, 0xc0,
    ];
}

/// Fixed (format): the bytes of `HelperRecord` in the shaders.
const _: () = assert!(size_of::<HelperRecord>() == 32);

/// `GridRecord` of `shaders/grid.slang`: 96 bytes, in scalar alignment.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct GridRecord {
    /// At the byte 0.
    pub step: f32,
    /// At the byte 4.
    pub sizes: u32,
    /// At the byte 8.
    pub major: f32,
    /// At the byte 12.
    pub ink_share: f32,
    /// At the byte 16.
    pub axis_share: f32,
    /// At the byte 20.
    pub line_px: f32,
    /// At the byte 24.
    pub axis_px: f32,
    /// At the byte 28.
    pub softness: f32,
    /// At the byte 32.
    pub fade_whole: f32,
    /// At the byte 36.
    pub fade_gone: f32,
    /// At the byte 40.
    pub faintest: f32,
    /// At the byte 44.
    pub haze_start: f32,
    /// At the byte 48.
    pub haze_end: f32,
    /// At the byte 52.
    pub haze_least: f32,
    /// At the byte 56.
    pub ink_line: u32,
    /// At the byte 60.
    pub ink_major: u32,
    /// At the byte 64.
    pub ink_axis_x: u32,
    /// At the byte 68.
    pub ink_axis_z: u32,
    /// At the byte 72.
    pub tinted: u32,
    /// At the byte 76.
    pub reserved0: u32,
    /// At the byte 80.
    pub reserved1: u32,
    /// At the byte 84.
    pub reserved2: u32,
    /// At the byte 88.
    pub reserved3: u32,
    /// At the byte 92.
    pub reserved4: u32,
}

impl GridRecord {
    /// Fixed (format): the hash of its fields, their types and their offsets, which a package
    /// of shaders holds too.
    pub const LAYOUT_HASH: [u8; 32] = [
        0x28, 0xd7, 0x01, 0x0a, 0x94, 0xcf, 0x1a, 0x75, 0xd6, 0x5a, 0x37, 0xde, 0x80, 0xe9, 0x46,
        0xd6, 0x9d, 0xaf, 0x59, 0xfd, 0x8c, 0xd4, 0x51, 0x07, 0x2e, 0xb8, 0x8b, 0x06, 0xdd, 0xa7,
        0xad, 0xb2,
    ];
}

/// Fixed (format): the bytes of `GridRecord` in the shaders.
const _: () = assert!(size_of::<GridRecord>() == 96);

/// Fixed (format): the recipe `render.apply_moves`, as its manifest declares it.
#[rustfmt::skip]
pub const RENDER_APPLY_MOVES: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "render.apply_moves",
    entries: &[
        (t3dd_shader_package::format::Stage::Compute, "apply_moves"),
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
        ("SceneApplyPush", t3dd_collections::ContentHash(SceneApplyPush::LAYOUT_HASH)),
    ],
};

/// Fixed (format): the recipe `render.apply_steps`, as its manifest declares it.
#[rustfmt::skip]
pub const RENDER_APPLY_STEPS: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "render.apply_steps",
    entries: &[
        (t3dd_shader_package::format::Stage::Compute, "apply_steps"),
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
        ("SceneApplyPush", t3dd_collections::ContentHash(SceneApplyPush::LAYOUT_HASH)),
    ],
};

/// Fixed (format): the recipe `render.view_setup`, as its manifest declares it.
#[rustfmt::skip]
pub const RENDER_VIEW_SETUP: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "render.view_setup",
    entries: &[
        (t3dd_shader_package::format::Stage::Compute, "view_setup"),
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
        ("ViewSetupPush", t3dd_collections::ContentHash(ViewSetupPush::LAYOUT_HASH)),
    ],
};

/// Fixed (format): the recipe `render.cull_instances`, as its manifest declares it.
#[rustfmt::skip]
pub const RENDER_CULL_INSTANCES: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "render.cull_instances",
    entries: &[
        (t3dd_shader_package::format::Stage::Compute, "cull_instances"),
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
        ("CullInstancesPush", t3dd_collections::ContentHash(CullInstancesPush::LAYOUT_HASH)),
    ],
};

/// Fixed (format): the recipe `render.write_meshlet_dispatch`, as its manifest declares it.
#[rustfmt::skip]
pub const RENDER_WRITE_MESHLET_DISPATCH: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "render.write_meshlet_dispatch",
    entries: &[
        (t3dd_shader_package::format::Stage::Compute, "write_meshlet_dispatch"),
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
        ("CullInstancesPush", t3dd_collections::ContentHash(CullInstancesPush::LAYOUT_HASH)),
    ],
};

/// Fixed (format): the recipe `render.cull_meshlets`, as its manifest declares it.
#[rustfmt::skip]
pub const RENDER_CULL_MESHLETS: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "render.cull_meshlets",
    entries: &[
        (t3dd_shader_package::format::Stage::Compute, "cull_meshlets"),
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
        ("CullMeshletsPush", t3dd_collections::ContentHash(CullMeshletsPush::LAYOUT_HASH)),
    ],
};

/// Fixed (format): the recipe `render.write_groups`, as its manifest declares it.
#[rustfmt::skip]
pub const RENDER_WRITE_GROUPS: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "render.write_groups",
    entries: &[
        (t3dd_shader_package::format::Stage::Compute, "write_groups"),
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
        ("SortGroupsPush", t3dd_collections::ContentHash(SortGroupsPush::LAYOUT_HASH)),
    ],
};

/// Fixed (format): the recipe `render.sort_groups`, as its manifest declares it.
#[rustfmt::skip]
pub const RENDER_SORT_GROUPS: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "render.sort_groups",
    entries: &[
        (t3dd_shader_package::format::Stage::Compute, "sort_groups"),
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
        ("SortGroupsPush", t3dd_collections::ContentHash(SortGroupsPush::LAYOUT_HASH)),
    ],
};

/// Fixed (format): the recipe `render.raster_instances`, as its manifest declares it.
#[rustfmt::skip]
pub const RENDER_RASTER_INSTANCES: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "render.raster_instances",
    entries: &[
        (t3dd_shader_package::format::Stage::Vertex, "raster_vertex"),
        (t3dd_shader_package::format::Stage::Fragment, "raster_fragment"),
    ],
    axes: &[],
    fixed: t3dd_gpu::FixedState {
        raster: t3dd_gpu::RasterState {
            cull: t3dd_gpu::CullMode::Back,
            front: t3dd_gpu::FrontFace::CounterClockwise,
            fill: t3dd_gpu::FillMode::Solid,
            bias: t3dd_gpu::DepthBias { constant: 0, slope: 0.0, clamp: 0.0 },
            depth_clamp: false,
        },
        depth: Some(t3dd_gpu::DepthState { compare: t3dd_gpu::CompareOp::Greater, write: true }),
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
        colors: [Some(t3dd_gpu::TextureFormat::R32Uint), None, None, None, None, None, None, None],
        depth: Some(t3dd_gpu::TextureFormat::Depth32Float),
    },
    structures: &[
        ("RasterPush", t3dd_collections::ContentHash(RasterPush::LAYOUT_HASH)),
    ],
};

/// Fixed (format): the recipe `render.raster_two_sided`, as its manifest declares it.
#[rustfmt::skip]
pub const RENDER_RASTER_TWO_SIDED: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "render.raster_two_sided",
    entries: &[
        (t3dd_shader_package::format::Stage::Vertex, "raster_vertex"),
        (t3dd_shader_package::format::Stage::Fragment, "raster_fragment"),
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
        depth: Some(t3dd_gpu::DepthState { compare: t3dd_gpu::CompareOp::Greater, write: true }),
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
        colors: [Some(t3dd_gpu::TextureFormat::R32Uint), None, None, None, None, None, None, None],
        depth: Some(t3dd_gpu::TextureFormat::Depth32Float),
    },
    structures: &[
        ("RasterPush", t3dd_collections::ContentHash(RasterPush::LAYOUT_HASH)),
    ],
};

/// Fixed (format): the recipe `render.shade_plain`, as its manifest declares it.
#[rustfmt::skip]
pub const RENDER_SHADE_PLAIN: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "render.shade_plain",
    entries: &[
        (t3dd_shader_package::format::Stage::Compute, "shade_plain"),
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
        ("ShadePush", t3dd_collections::ContentHash(ShadePush::LAYOUT_HASH)),
    ],
};

/// Fixed (format): the recipe `render.helpers`, as its manifest declares it.
#[rustfmt::skip]
pub const RENDER_HELPERS: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "render.helpers",
    entries: &[
        (t3dd_shader_package::format::Stage::Vertex, "helper_vertex"),
        (t3dd_shader_package::format::Stage::Fragment, "helper_fragment"),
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
        colors: [Some(t3dd_gpu::TextureFormat::Rgba16Float), None, None, None, None, None, None, None],
        depth: None,
    },
    structures: &[
        ("HelperPush", t3dd_collections::ContentHash(HelperPush::LAYOUT_HASH)),
    ],
};

/// Fixed (format): the recipe `render.grid`, as its manifest declares it.
#[rustfmt::skip]
pub const RENDER_GRID: t3dd_shader::RecipeDecl = t3dd_shader::RecipeDecl {
    name: "render.grid",
    entries: &[
        (t3dd_shader_package::format::Stage::Vertex, "grid_vertex"),
        (t3dd_shader_package::format::Stage::Fragment, "grid_fragment"),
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
        colors: [Some(t3dd_gpu::TextureFormat::Rgba16Float), None, None, None, None, None, None, None],
        depth: None,
    },
    structures: &[
        ("HelperPush", t3dd_collections::ContentHash(HelperPush::LAYOUT_HASH)),
    ],
};
