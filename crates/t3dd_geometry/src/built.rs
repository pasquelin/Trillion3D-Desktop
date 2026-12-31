//! What a build gives: a built mesh, its arrays ready to upload as they are, its levels, its
//! bounds, and the report of its build.

use bytemuck::{Pod, Zeroable};
use t3dd_base::ErrorCode;
use t3dd_math::{Aabb, Sphere};

use crate::format::AttributeSet;
use crate::grid::CoarseningCause;
use crate::shaders::generated::MeshletHeader;

/// The range of a set of texture coordinates over one meshlet, for a set stored on it: a
/// coordinate is `min + code × scale`, the code an unsigned 16-bit value of the vertex record.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct UvRange {
    /// The least value of each coordinate over the meshlet.
    pub min: [f32; t3dd_math::PAIR_PARTS],
    /// The value of one code of each coordinate.
    pub scale: [f32; t3dd_math::PAIR_PARTS],
}

/// A level of detail of a built mesh: a range of its meshlets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshLevel {
    /// The first meshlet of the level.
    pub first_meshlet: u32,
    /// The count of its meshlets.
    pub meshlet_count: u32,
    /// The count of its triangles.
    pub triangle_count: u32,
    /// Its geometric error, in metres: zero at the finest level.
    pub error_m: f32,
}

/// A grid made coarser than the precision asked (`geometry.precision_lowered`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrecisionLowered {
    /// The step asked, the largest power of two under the precision asked, in metres.
    pub asked_step_m: f64,
    /// The step obtained, in metres: a position comes back within half of it.
    pub obtained_step_m: f64,
    /// Why.
    pub cause: CoarseningCause,
}

impl PrecisionLowered {
    /// The code of this note, `geometry.precision_lowered`.
    pub fn code(&self) -> ErrorCode {
        crate::codes::PRECISION_LOWERED
    }
}

/// What the build of a mesh tells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BuildReport {
    /// The triangles left out because two of their corners are the same vertex.
    pub degenerate_triangles: u32,
    /// The mean fill of the meshlets: their triangles over the most they could hold, from zero to
    /// one.
    pub mean_fill: f32,
    /// The meshlets closed by the 16-bit span of their positions.
    pub split_meshlets: u32,
    /// The grid made coarser than asked, if it was.
    pub precision_lowered: Option<PrecisionLowered>,
}

/// A built mesh: its meshlets, their vertex records and triangles, each array a slice of plain
/// values that goes to the card as it is ([`bytemuck::cast_slice`]).
#[derive(Clone, Debug, PartialEq)]
pub struct BuiltMesh {
    pub(crate) attributes: AttributeSet,
    pub(crate) grid_exponent: i32,
    pub(crate) levels: Vec<MeshLevel>,
    pub(crate) headers: Vec<MeshletHeader>,
    pub(crate) vertices: Vec<u32>,
    pub(crate) triangles: Vec<u32>,
    pub(crate) uv_ranges: Vec<UvRange>,
    pub(crate) bounding_box: Aabb,
    pub(crate) bounding_sphere: Sphere,
    pub(crate) report: BuildReport,
}

impl BuiltMesh {
    /// The attributes of a vertex record, and how its texture coordinates are stored.
    pub fn attributes(&self) -> AttributeSet {
        self.attributes
    }

    /// The step of the grid of the positions is 2 to this power, in metres.
    pub fn grid_exponent(&self) -> i32 {
        self.grid_exponent
    }

    /// The levels of detail, the finest first.
    pub fn levels(&self) -> &[MeshLevel] {
        &self.levels
    }

    /// The headers of the meshlets, level after level.
    pub fn headers(&self) -> &[MeshletHeader] {
        &self.headers
    }

    /// The vertex records, meshlet after meshlet, [`crate::VertexLayout::words`] words each.
    pub fn vertices(&self) -> &[u32] {
        &self.vertices
    }

    /// The triangles, three local indices of 8 bits each, packed little-endian in words, meshlet
    /// after meshlet; the last word filled with zeros.
    pub fn triangles(&self) -> &[u32] {
        &self.triangles
    }

    /// The ranges of the sets of texture coordinates stored on their meshlet: for each meshlet,
    /// one per such set, in the order of the sets.
    pub fn uv_ranges(&self) -> &[UvRange] {
        &self.uv_ranges
    }

    /// The box of the positions, in the space of the mesh.
    pub fn bounding_box(&self) -> Aabb {
        self.bounding_box
    }

    /// A sphere that holds the positions, in the space of the mesh.
    pub fn bounding_sphere(&self) -> Sphere {
        self.bounding_sphere
    }

    /// The report of the build.
    pub fn report(&self) -> &BuildReport {
        &self.report
    }
}
