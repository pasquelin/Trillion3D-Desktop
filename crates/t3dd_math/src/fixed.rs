//! The fixed numbers of the crate's types, each written once: the dimension of each type,
//! which every array of that type takes for its length, and the half of a formula.
//!
//! The dimensions are public, re-exported at the root: another crate that writes one of these
//! forms as an array reads the constant (`[f64; t3dd_math::AXES]`), never the number. The half
//! stays inside the crate.
//!
//! None of them is a choice: changing a dimension changes what the type is, and the half is
//! that of the formulas.

/// Fixed (math): the three axes of space, the length of a vector, a position, a column of a
/// linear part, and of their packs.
pub const AXES: usize = 3;

/// Fixed (math): the four axes of a homogeneous vector, the three of space and one more.
pub const VEC4_AXES: usize = AXES + 1;

/// Fixed (math): the four parts of a quaternion, the three of its vector part and the scalar.
pub const QUAT_PARTS: usize = AXES + 1;

/// Fixed (math): the nine terms of a 3×3 matrix, column after column.
pub const MAT3_TERMS: usize = AXES * AXES;

/// Fixed (math): the sixteen terms of a 4×4 matrix, column after column.
pub const MAT4_TERMS: usize = VEC4_AXES * VEC4_AXES;

/// Fixed (math): the four columns of an affine transform, the three of its linear part and
/// the translation.
pub const AFFINE_COLUMNS: usize = AXES + 1;

/// Fixed (math): the twelve terms of an affine transform, its four columns of three.
pub const AFFINE_TERMS: usize = AXES * AFFINE_COLUMNS;

/// Fixed (math): the four terms of a plane, the three of its normal and its offset.
pub const PLANE_TERMS: usize = AXES + 1;

/// Fixed (math): the four terms of a sphere, the three of its centre and its radius.
pub const SPHERE_TERMS: usize = AXES + 1;

/// Fixed (math): the six planes that bound a frustum: four sides, the near plane and the far
/// one.
pub const FRUSTUM_PLANES: usize = 6;

/// Fixed (format): the four parts of a rectangle of the plane ([`crate::Rect::parts`]): left, top,
/// width, height.
pub const RECT_PARTS: usize = 4;

/// Fixed (format): the two parts of a point of the plane (left, top) or of a size (width,
/// height).
pub const PAIR_PARTS: usize = 2;
/// Fixed (math): the three corners of a triangle.
pub const TRIANGLE_CORNERS: usize = 3;

/// Fixed (math): one half, in double: the centre of a rectangle of the plane, a length centred
/// in another by half the room left.
pub const HALF_WIDE: f64 = 0.5;

/// Fixed (math): one half, in single precision: of an angle (a quaternion, a field of view), of a
/// sum and a difference (the centre and the half extent of a box), of a length of pixels (half a
/// pixel from its corner to its middle, half a size). The one writing of it.
pub const HALF: f32 = 0.5;
