//! The errors of the building of a mesh, each with its code of the domain `geometry`.

use core::fmt;

use t3dd_base::{ErrorCode, HasErrorCode};

use crate::codes;

/// The attribute of a vertex an error names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attribute {
    /// The positions.
    Position,
    /// The normals.
    Normal,
    /// The tangents.
    Tangent,
    /// The set of texture coordinates of this rank.
    Uv(u8),
    /// The colours.
    Color,
}

/// Why a mesh, or a basic shape, was not built.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GeometryError {
    /// The mesh holds no vertex, no triangle, or no part.
    Empty,
    /// The count of the indices of the mesh, or of the part of this rank, is not a multiple of
    /// three.
    IndicesNotTriangles {
        /// The part, or none for the indices of the mesh.
        part: Option<u32>,
    },
    /// An index names a vertex past the last one.
    IndexOutOfRange {
        /// The index.
        index: u32,
        /// The count of the vertices.
        vertices: u32,
    },
    /// An attribute does not have one value per vertex.
    AttributeLengthMismatch {
        /// The attribute.
        attribute: Attribute,
        /// The count of its values.
        values: usize,
        /// The count of the vertices.
        vertices: usize,
    },
    /// More sets of texture coordinates than a vertex holds.
    TooManyUvSets {
        /// The count given.
        sets: usize,
    },
    /// The part of this rank reaches past the indices, or shares indices with another.
    PartOutOfRange {
        /// The rank of the part.
        part: u32,
    },
    /// A value of an attribute is not a finite number.
    NotFinite {
        /// The attribute.
        attribute: Attribute,
        /// The vertex.
        vertex: u32,
    },
    /// A normal or a tangent of length zero.
    DirectionZero {
        /// The attribute.
        attribute: Attribute,
        /// The vertex.
        vertex: u32,
    },
    /// The limits of a meshlet are outside what the format holds.
    LimitsOutOfRange {
        /// The most vertices asked.
        max_vertices: u16,
        /// The most triangles asked.
        max_triangles: u16,
    },
    /// The precision of the positions is not a finite number above zero.
    PrecisionOutOfRange {
        /// The precision asked, in metres.
        precision_m: f32,
    },
    /// The weight of the spread of the normals is not a number from 0 to 1.
    ConeWeightOutOfRange {
        /// The weight given.
        cone_weight: f32,
    },
    /// The most triangles of a basic shape is under twelve, the triangles of a box.
    MaxShapeTrianglesOutOfRange {
        /// The bound given.
        max_shape_triangles: u32,
    },
    /// A basic shape with a dimension that is not a finite number above zero, with fewer
    /// subdivisions than it needs, or with more triangles than the build allows.
    ShapeInvalid,
    /// More vertex records, triangles or meshlets than a 32-bit start addresses.
    TooLarge,
}

impl HasErrorCode for GeometryError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Empty => codes::EMPTY,
            Self::IndicesNotTriangles { .. } => codes::INDICES_NOT_TRIANGLES,
            Self::IndexOutOfRange { .. } => codes::INDEX_OUT_OF_RANGE,
            Self::AttributeLengthMismatch { .. } => codes::ATTRIBUTE_LENGTH_MISMATCH,
            Self::TooManyUvSets { .. } => codes::TOO_MANY_UV_SETS,
            Self::PartOutOfRange { .. } => codes::PART_OUT_OF_RANGE,
            Self::NotFinite { .. } => codes::NOT_FINITE,
            Self::DirectionZero { .. } => codes::DIRECTION_ZERO,
            Self::LimitsOutOfRange { .. } => codes::LIMITS_OUT_OF_RANGE,
            Self::PrecisionOutOfRange { .. } => codes::PRECISION_OUT_OF_RANGE,
            Self::ConeWeightOutOfRange { .. } => codes::CONE_WEIGHT_OUT_OF_RANGE,
            Self::MaxShapeTrianglesOutOfRange { .. } => codes::MAX_SHAPE_TRIANGLES_OUT_OF_RANGE,
            Self::ShapeInvalid => codes::SHAPE_INVALID,
            Self::TooLarge => codes::TOO_LARGE,
        }
    }
}

impl fmt::Display for GeometryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code().as_str())?;
        f.write_str(t3dd_base::CODE_SEPARATOR)?;
        match self {
            Self::Empty => f.write_str("the mesh holds no vertex, no triangle or no part"),
            Self::IndicesNotTriangles { part: None } => {
                f.write_str("the count of the indices is not a multiple of three")
            }
            Self::IndicesNotTriangles { part: Some(part) } => {
                write!(
                    f,
                    "the count of the indices of part {part} is not a multiple of three"
                )
            }
            Self::IndexOutOfRange { index, vertices } => {
                write!(f, "index {index} names no vertex of the {vertices}")
            }
            Self::AttributeLengthMismatch {
                attribute,
                values,
                vertices,
            } => write!(
                f,
                "{attribute:?} has {values} values for {vertices} vertices"
            ),
            Self::TooManyUvSets { sets } => write!(
                f,
                "{sets} sets of texture coordinates, {} at most",
                crate::MAX_UV_SETS
            ),
            Self::PartOutOfRange { part } => write!(
                f,
                "part {part} reaches past the indices or shares indices with another"
            ),
            Self::NotFinite { attribute, vertex } => {
                write!(f, "{attribute:?} of vertex {vertex} is not a finite number")
            }
            Self::DirectionZero { attribute, vertex } => {
                write!(f, "{attribute:?} of vertex {vertex} has a length of zero")
            }
            Self::LimitsOutOfRange {
                max_vertices,
                max_triangles,
            } => write!(
                f,
                "{max_vertices} vertices and {max_triangles} triangles per meshlet: from {} to {} \
                 vertices and from 1 to {} triangles",
                crate::TRIANGLE_CORNERS,
                crate::MAX_MESHLET_VERTICES,
                crate::MAX_MESHLET_TRIANGLES
            ),
            Self::PrecisionOutOfRange { precision_m } => write!(
                f,
                "a precision of {precision_m} m: a finite number above zero is needed"
            ),
            Self::ConeWeightOutOfRange { cone_weight } => write!(
                f,
                "a weight of the spread of the normals of {cone_weight}: from 0 to 1"
            ),
            Self::MaxShapeTrianglesOutOfRange {
                max_shape_triangles,
            } => write!(
                f,
                "at most {max_shape_triangles} triangles per shape: a box has {}",
                crate::shapes::BOX_TRIANGLES
            ),
            Self::ShapeInvalid => f.write_str(
                "a dimension of the shape is not a finite number above zero, it has too few \
                 subdivisions, or more triangles than the build allows",
            ),
            Self::TooLarge => f.write_str(
                "the mesh holds more vertex records, triangles or meshlets than 32 bits address",
            ),
        }
    }
}

impl std::error::Error for GeometryError {}
