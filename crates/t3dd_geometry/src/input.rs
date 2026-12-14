//! What a build takes: an indexed mesh, its parts, the limits of a meshlet and the precision of
//! the positions; and the checks a mesh passes before anything is built.

use crate::error::{Attribute, GeometryError};
use crate::format::{MAX_MESHLET_TRIANGLES, MAX_MESHLET_VERTICES, MAX_UV_SETS, TRIANGLE_CORNERS};
use crate::shapes::BOX_TRIANGLES;

/// An indexed mesh, borrowed: positions in metres in the space of the mesh, and the attributes
/// of its vertices, each with one value per position. A triangle is three indices; its front
/// face is the one from which its corners turn counter-clockwise, its normal
/// `(b − a) × (c − a)`.
#[derive(Clone, Copy, Debug)]
pub struct MeshData<'a> {
    /// The positions, in metres.
    pub positions: &'a [[f32; t3dd_math::AXES]],
    /// The normals, of any length above zero.
    pub normals: Option<&'a [[f32; t3dd_math::AXES]]>,
    /// The tangents, of any length above zero, the fourth value the sign of the bitangent
    /// (negative: the bitangent is the negated cross product of the normal and the tangent).
    pub tangents: Option<&'a [[f32; t3dd_math::VEC4_AXES]]>,
    /// The sets of texture coordinates, [`MAX_UV_SETS`] at most.
    pub uvs: &'a [&'a [[f32; t3dd_math::PAIR_PARTS]]],
    /// The linear colours: red, green, blue, alpha.
    pub colors: Option<&'a [[f32; t3dd_math::VEC4_AXES]]>,
    /// The indices, three per triangle.
    pub indices: &'a [u32],
    /// The parts, each a range of triangles with its material slot; they do not share indices.
    pub parts: &'a [MeshPart],
}

/// A part of a mesh: a range of its indices drawn with one material slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeshPart {
    /// The first index of the part, a multiple of three.
    pub first_index: u32,
    /// The count of its indices, a multiple of three.
    pub index_count: u32,
    /// The material slot its meshlets carry.
    pub material_slot: u16,
}

/// The most vertices and triangles of a meshlet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeshletLimits {
    /// The most vertices, from three to [`MAX_MESHLET_VERTICES`].
    pub max_vertices: u16,
    /// The most triangles, from one to [`MAX_MESHLET_TRIANGLES`].
    pub max_triangles: u16,
}

/// What a build is asked: the caller reads each value from its settings
/// (`render.meshlet.max_vertices`, `render.meshlet.max_triangles`,
/// `render.mesh.position_precision_m`, `render.meshlet.cone_weight`,
/// `render.mesh.max_shape_triangles`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BuildParams {
    /// The limits of a meshlet.
    pub limits: MeshletLimits,
    /// The largest step of the grid of the positions, in metres: a position comes back within
    /// half of it, unless the report says the grid was made coarser.
    pub position_precision_m: f32,
    /// How much the growth of a meshlet weighs the spread of the normals of its triangles against
    /// their distance, from 0 (distance alone) to 1 (spread alone): above zero, the cones are
    /// narrower and cull more.
    pub cone_weight: f32,
    /// The most triangles a basic shape is made of, twelve (a box) at least: a shape whose
    /// subdivisions would make more is refused before anything is allocated.
    pub max_shape_triangles: u32,
}

/// The triangles of one part that a mesh keeps: those whose three corners differ.
pub(crate) struct CheckedPart {
    /// The rank of the first triangle of the part in [`CheckedMesh::triangles`].
    pub first: usize,
    /// The count of its triangles.
    pub count: usize,
    /// Its material slot.
    pub material_slot: u16,
}

/// A mesh that passed its checks.
pub(crate) struct CheckedMesh {
    /// The triangles kept, part after part.
    pub triangles: Vec<[u32; TRIANGLE_CORNERS]>,
    /// The parts, in the order given.
    pub parts: Vec<CheckedPart>,
    /// Whether each vertex is a corner of a triangle kept.
    pub referenced: Vec<bool>,
    /// The triangles left out because two of their corners are the same vertex.
    pub degenerate: u32,
}

impl BuildParams {
    /// Refuses limits or a precision the format does not hold.
    pub(crate) fn check(&self) -> Result<(), GeometryError> {
        let limits = self.limits;
        let vertices_held =
            (TRIANGLE_CORNERS as u16..=MAX_MESHLET_VERTICES).contains(&limits.max_vertices);
        let triangles_held = (1..=MAX_MESHLET_TRIANGLES).contains(&limits.max_triangles);
        if !vertices_held || !triangles_held {
            return Err(GeometryError::LimitsOutOfRange {
                max_vertices: limits.max_vertices,
                max_triangles: limits.max_triangles,
            });
        }
        let precision = self.position_precision_m;
        if !precision.is_finite() || precision <= 0.0 {
            return Err(GeometryError::PrecisionOutOfRange {
                precision_m: precision,
            });
        }
        if !(0.0..=1.0).contains(&self.cone_weight) {
            return Err(GeometryError::ConeWeightOutOfRange {
                cone_weight: self.cone_weight,
            });
        }
        if self.max_shape_triangles < BOX_TRIANGLES {
            return Err(GeometryError::MaxShapeTrianglesOutOfRange {
                max_shape_triangles: self.max_shape_triangles,
            });
        }
        Ok(())
    }
}

impl MeshData<'_> {
    /// Checks the mesh and gathers the triangles it keeps.
    pub(crate) fn check(&self) -> Result<CheckedMesh, GeometryError> {
        let vertices = self.positions.len();
        if vertices == 0 || self.indices.is_empty() || self.parts.is_empty() {
            return Err(GeometryError::Empty);
        }
        if !self.indices.len().is_multiple_of(TRIANGLE_CORNERS) {
            return Err(GeometryError::IndicesNotTriangles { part: None });
        }
        let vertex_count = u32::try_from(vertices).map_err(|_| GeometryError::TooLarge)?;
        // The indices within 32 bits: every count the builder keeps in 32 bits (the triangles of a
        // part, their places in the lists of adjacency, the vertices of the meshlets, at most one
        // per index) is then within them too.
        u32::try_from(self.indices.len()).map_err(|_| GeometryError::TooLarge)?;
        self.check_attributes(vertices)?;
        self.check_parts()?;
        let mut referenced = vec![false; vertices];
        let mut triangles = Vec::with_capacity(self.indices.len() / TRIANGLE_CORNERS);
        let mut parts = Vec::with_capacity(self.parts.len());
        let mut degenerate = 0;
        for part in self.parts {
            let first = triangles.len();
            let start = part.first_index as usize;
            let end = start + part.index_count as usize;
            for &triangle in self.indices[start..end].as_chunks::<TRIANGLE_CORNERS>().0 {
                if let Some(&index) = triangle.iter().find(|&&index| index >= vertex_count) {
                    return Err(GeometryError::IndexOutOfRange {
                        index,
                        vertices: vertex_count,
                    });
                }
                let [a, b, c] = triangle;
                if a == b || b == c || a == c {
                    degenerate += 1;
                    continue;
                }
                for index in triangle {
                    referenced[index as usize] = true;
                }
                triangles.push(triangle);
            }
            let count = triangles.len() - first;
            if count > 0 {
                parts.push(CheckedPart {
                    first,
                    count,
                    material_slot: part.material_slot,
                });
            }
        }
        if triangles.is_empty() {
            return Err(GeometryError::Empty);
        }
        self.check_values(&referenced)?;
        Ok(CheckedMesh {
            triangles,
            parts,
            referenced,
            degenerate,
        })
    }

    /// Each attribute has one value per vertex, and the sets of texture coordinates fit.
    fn check_attributes(&self, vertices: usize) -> Result<(), GeometryError> {
        if self.uvs.len() > MAX_UV_SETS {
            return Err(GeometryError::TooManyUvSets {
                sets: self.uvs.len(),
            });
        }
        let lengths = [
            (Attribute::Normal, self.normals.map(<[_]>::len)),
            (Attribute::Tangent, self.tangents.map(<[_]>::len)),
            (Attribute::Color, self.colors.map(<[_]>::len)),
        ]
        .into_iter()
        .chain(
            self.uvs
                .iter()
                .enumerate()
                .map(|(set, values)| (Attribute::Uv(set as u8), Some(values.len()))),
        );
        for (attribute, values) in lengths {
            if let Some(values) = values.filter(|&values| values != vertices) {
                return Err(GeometryError::AttributeLengthMismatch {
                    attribute,
                    values,
                    vertices,
                });
            }
        }
        Ok(())
    }

    /// Each part holds whole triangles inside the indices, and no two share an index.
    fn check_parts(&self) -> Result<(), GeometryError> {
        let mut ranges = Vec::with_capacity(self.parts.len());
        for (rank, part) in self.parts.iter().enumerate() {
            let rank = rank as u32;
            if !(part.first_index as usize).is_multiple_of(TRIANGLE_CORNERS)
                || !(part.index_count as usize).is_multiple_of(TRIANGLE_CORNERS)
            {
                return Err(GeometryError::IndicesNotTriangles { part: Some(rank) });
            }
            let start = part.first_index as usize;
            let end = start + part.index_count as usize;
            if end > self.indices.len() {
                return Err(GeometryError::PartOutOfRange { part: rank });
            }
            ranges.push((start, end, rank));
        }
        ranges.sort_unstable();
        // The furthest end of the parts that start before: a non-empty part that starts under
        // it shares indices with one of them.
        let mut reached = 0;
        for (start, end, rank) in ranges {
            if start < end && start < reached {
                return Err(GeometryError::PartOutOfRange { part: rank });
            }
            reached = reached.max(end);
        }
        Ok(())
    }

    /// The values of the vertices kept are finite, and their directions above zero.
    fn check_values(&self, referenced: &[bool]) -> Result<(), GeometryError> {
        let kept = referenced
            .iter()
            .enumerate()
            .filter(|&(_, &kept)| kept)
            .map(|(vertex, _)| vertex);
        for vertex in kept {
            let at = vertex as u32;
            let not_finite = |attribute| GeometryError::NotFinite {
                attribute,
                vertex: at,
            };
            let zero = |attribute| GeometryError::DirectionZero {
                attribute,
                vertex: at,
            };
            if !self.positions[vertex].iter().all(|v| v.is_finite()) {
                return Err(not_finite(Attribute::Position));
            }
            if let Some(normals) = self.normals {
                check_direction(&normals[vertex], Attribute::Normal, not_finite, zero)?;
            }
            if let Some(tangents) = self.tangents {
                let tangent = &tangents[vertex];
                if !tangent[3].is_finite() {
                    return Err(not_finite(Attribute::Tangent));
                }
                check_direction(
                    &tangent[..t3dd_math::AXES],
                    Attribute::Tangent,
                    not_finite,
                    zero,
                )?;
            }
            for (set, values) in self.uvs.iter().enumerate() {
                if !values[vertex].iter().all(|v| v.is_finite()) {
                    return Err(not_finite(Attribute::Uv(set as u8)));
                }
            }
            if let Some(colors) = self.colors
                && !colors[vertex].iter().all(|v| v.is_finite())
            {
                return Err(not_finite(Attribute::Color));
            }
        }
        Ok(())
    }
}

/// A direction is finite and of a length above zero.
fn check_direction(
    direction: &[f32],
    attribute: Attribute,
    not_finite: impl Fn(Attribute) -> GeometryError,
    zero: impl Fn(Attribute) -> GeometryError,
) -> Result<(), GeometryError> {
    if !direction.iter().all(|v| v.is_finite()) {
        return Err(not_finite(attribute));
    }
    if direction.iter().all(|&v| v == 0.0) {
        return Err(zero(attribute));
    }
    Ok(())
}
