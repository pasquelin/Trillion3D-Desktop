//! The structures this crate shares with the shaders, each the mirror of its Slang source
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` §3.7): `MeshletHeader` of `shaders/meshlet.slang`.
//!
//! The preparation of the shaders will write this file from the sources (the command
//! `shader_build.bindings.generate` of the lot `shader-build-L1`), with the constant
//! `LAYOUT_HASH` of each layout, and `shader_build.check` will refuse it out of date. Until that
//! lot, the file is written by hand, field for field, without `LAYOUT_HASH`, and the test
//! `meshlet_header_follows_its_slang_source` compares the names, the order and the offsets of the
//! fields with the source, their sizes in scalar alignment.

use bytemuck::{Pod, Zeroable};

/// The header of a meshlet: 64 bytes, one per meshlet of a built mesh. The packed words are
/// described in `shaders/meshlet.slang`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct MeshletHeader {
    /// The centre of the bounding sphere, relative to the mesh, in metres.
    pub sphere_center: [f32; t3dd_math::AXES],
    /// The radius of the bounding sphere, in metres.
    pub sphere_radius: f32,
    /// The back-facing cone (axis and sine bound) and the flags of the meshlet.
    pub cone_and_flags: u32,
    /// The first vertex record of the meshlet, in the records of the mesh.
    pub first_vertex: u32,
    /// The first triangle of the meshlet, in the packed triangles of the mesh.
    pub first_triangle: u32,
    /// The counts of the vertices and of the triangles, each minus one, and the material slot.
    pub counts_and_material: u32,
    /// The origin of the meshlet, in steps of the grid of the mesh.
    pub origin: [i32; t3dd_math::AXES],
    /// The error of this meshlet, in metres: zero at the finest level.
    pub self_error: f32,
    /// The error of the coarser level, cumulated towards the root; infinite when there is none.
    pub parent_error: f32,
    /// Reserved for the hierarchy of meshlets: zero.
    pub group: u32,
    /// Reserved for the paging of the hierarchy: zero.
    pub page: u32,
    /// The bound of a displacement after the build, a 16-bit float in the low half; the high
    /// half reserved, zero.
    pub displacement_bound: u32,
}
