//! What this crate shares with its shaders, generated from `shaders/manifest.toml` by the
//! command `shader_build.bindings.generate`: never changed by hand.

use bytemuck::{Pod, Zeroable};

// The hash of the manifest and of the sources of the structures, then that of this text,
// its line left out.
// SOURCE_HASH: 8e6333873d9a76b2e1fc05923a73689e359e633ac72ff5d727453ba7453036b3
// GENERATED_HASH: 39dba4dd0ea3bbf50e563d1cee6830c81d8473d840d5634483962c356cb0bd18

/// Fixed (format): a length the shaders give a field.
const LENGTH_3: usize = 3;

/// `MeshletHeader` of `shaders/meshlet.slang`: 64 bytes, in scalar alignment.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct MeshletHeader {
    /// At the byte 0.
    pub sphere_center: [f32; LENGTH_3],
    /// At the byte 12.
    pub sphere_radius: f32,
    /// At the byte 16.
    pub cone_and_flags: u32,
    /// At the byte 20.
    pub first_vertex: u32,
    /// At the byte 24.
    pub first_triangle: u32,
    /// At the byte 28.
    pub counts_and_material: u32,
    /// At the byte 32.
    pub origin: [i32; LENGTH_3],
    /// At the byte 44.
    pub self_error: f32,
    /// At the byte 48.
    pub parent_error: f32,
    /// At the byte 52.
    pub group: u32,
    /// At the byte 56.
    pub page: u32,
    /// At the byte 60.
    pub displacement_bound: u32,
}

impl MeshletHeader {
    /// Fixed (format): the hash of its fields, their types and their offsets, which a package
    /// of shaders holds too.
    pub const LAYOUT_HASH: [u8; 32] = [
        0xfd, 0x01, 0x82, 0x22, 0x21, 0x11, 0x44, 0xd6, 0xe9, 0xd4, 0x31, 0x09, 0x7e, 0x87, 0xf2,
        0x46, 0xda, 0xf2, 0xc4, 0x19, 0x9d, 0x24, 0xe6, 0x1c, 0xa3, 0xfc, 0x3f, 0x68, 0x30, 0x2d,
        0xa7, 0x6e,
    ];
}

/// Fixed (format): the bytes of `MeshletHeader` in the shaders.
const _: () = assert!(size_of::<MeshletHeader>() == 64);
