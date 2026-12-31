//! Meshlet building, quantization, level-of-detail chains and offline cluster hierarchy, ours.
//!
//! Work package P3. Design: `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/003-architecture.md` (§3.7, §4).
//!
//! A library without a module, state, command or setting: whoever calls it (the renderer, the
//! cooking of P4, the benches) gives its parameters, read from its own settings. It runs off the
//! image, on the thread of its caller; two threads build two meshes, or the same one, with the
//! same bytes.
//!
//! [`build_mesh`] takes an indexed mesh ([`MeshData`]) and gives a [`BuiltMesh`]: meshlets of at
//! most [`MeshletLimits`] vertices and triangles, grown by adjacency then by proximity; positions
//! on a grid of the whole mesh, so that no crack opens between two meshlets; normals and tangents
//! on octahedral codes; a header of 64 bytes per meshlet ([`MeshletHeader`], whose layout is
//! written in Slang, `shaders/meshlet.slang`) with its bounding sphere and its back-facing cone.
//! Every array is a slice of plain values, ready to upload as it is. [`build_shape`] makes one of
//! the seven basic shapes ([`ShapeDesc`]) and builds it the same way.

mod bounds;
mod build;
mod built;
mod cluster;
pub mod codes;
mod error;
mod format;
mod grid;
mod input;
mod proximity;
mod shapes;

/// The structures shared with the shaders, mirrors of their Slang sources.
mod shaders {
    pub mod generated;
}

pub use build::build_mesh;
pub use built::{BuildReport, BuiltMesh, MeshLevel, PrecisionLowered, UvRange};
pub use error::{Attribute, GeometryError};
pub use format::{
    AttributeSet, COLOR_WORDS, MAX_MESHLET_TRIANGLES, MAX_MESHLET_VERTICES, MAX_UV_SETS,
    MESHLET_FLAG_SPLIT, MESHLET_FORMAT_VERSION, MESHLET_HEADER_BYTES, POSITION_WORDS,
    TRIANGLE_CORNERS, VERTEX_BIT_TANGENT_NEGATIVE, VertexLayout,
};
pub use grid::CoarseningCause;
pub use input::{BuildParams, MeshData, MeshPart, MeshletLimits};
pub use shaders::generated::MeshletHeader;
pub use shapes::{ShapeDesc, build_shape, check_shape};
