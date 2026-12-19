//! Stored forms: plain values with public fields, as components and documents hold them.

use core::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

use crate::aligned::Vec3A;
use crate::double::{self, Double3, difference, dot as double_dot};
use crate::fixed::{AXES, HALF, MAT3_TERMS, MAT4_TERMS, QUAT_PARTS, VEC4_AXES};
use crate::packed::{self, Lane};
use crate::transcendental;

/// A vector of three `f32`, as stored: no SIMD alignment, 12 bytes.
///
/// A direction, an offset or a scale relative to something named (a parent, a camera). An
/// absolute position of the world is a [`WorldPosition`](crate::WorldPosition), never a
/// `Vec3`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    /// The first axis.
    pub x: f32,
    /// The second axis.
    pub y: f32,
    /// The third axis.
    pub z: f32,
}

impl Vec3 {
    /// Fixed (math): all axes zero.
    pub const ZERO: Self = Self::splat(0.0);
    /// Fixed (math): all axes one.
    pub const ONE: Self = Self::splat(1.0);
    /// Fixed (math): the unit vector of the first axis.
    pub const X: Self = Self::new(1.0, 0.0, 0.0);
    /// Fixed (math): the unit vector of the second axis.
    pub const Y: Self = Self::new(0.0, 1.0, 0.0);
    /// Fixed (math): the unit vector of the third axis.
    pub const Z: Self = Self::new(0.0, 0.0, 1.0);

    /// A vector from its three axes.
    #[inline]
    #[must_use]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    /// `value` on every axis.
    #[inline]
    #[must_use]
    pub const fn splat(value: f32) -> Self {
        Self::new(value, value, value)
    }

    /// A vector from `[x, y, z]`.
    #[inline]
    #[must_use]
    pub const fn from_array(v: [f32; AXES]) -> Self {
        Self::new(v[0], v[1], v[2])
    }

    /// `[x, y, z]`.
    #[inline]
    #[must_use]
    pub const fn to_array(self) -> [f32; AXES] {
        [self.x, self.y, self.z]
    }

    /// The operation form of this vector.
    #[inline]
    #[must_use]
    pub fn to_aligned(self) -> Vec3A {
        Vec3A::new(self.x, self.y, self.z)
    }

    /// The dot product, summed in order: `(x·x' + y·y') + z·z'`.
    #[inline]
    #[must_use]
    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    /// The cross product `self × other`.
    #[inline]
    #[must_use]
    pub fn cross(self, other: Self) -> Self {
        Self::from_array(packed::cross(self.to_array(), other.to_array()))
    }

    /// The squared length.
    #[inline]
    #[must_use]
    pub fn length_squared(self) -> f32 {
        self.dot(self)
    }

    /// The length.
    #[inline]
    #[must_use]
    pub fn length(self) -> f32 {
        self.length_squared().sqrt()
    }

    /// This vector at unit length: each axis divided by the length.
    ///
    /// A zero, infinite or NaN vector gives non-finite axes; [`Self::try_normalize`] says so
    /// instead.
    ///
    /// Its domain: the squared length is computed in `f32`. Above a length of about 1.8·10¹⁹
    /// it overflows, and the result is the zero vector (finite, not of unit length). Below
    /// about 2.6·10⁻²³ it vanishes, and the result is not finite; between that and about
    /// 10⁻¹⁹ it is subnormal, and the result is finite but less precise, the gap growing as
    /// the length falls (about 1 % at 10⁻²²).
    #[inline]
    #[must_use]
    pub fn normalize(self) -> Self {
        self / self.length()
    }

    /// This vector at unit length, or `None` when that length cannot be held: the squared
    /// length not finite, or under `f32::MIN_POSITIVE` (zero or subnormal, a length under
    /// about 1.1·10⁻¹⁹, where the result would no longer be of unit length).
    #[inline]
    #[must_use]
    pub fn try_normalize(self) -> Option<Self> {
        let squared = self.length_squared();
        (squared >= f32::MIN_POSITIVE && squared.is_finite()).then(|| self / squared.sqrt())
    }

    /// The straight interpolation `self + (other − self)·t`: `self` at 0, `other` at 1.
    #[inline]
    #[must_use]
    pub fn lerp(self, other: Self, t: f32) -> Self {
        self + (other - self) * t
    }

    /// The smaller value on each axis.
    #[inline]
    #[must_use]
    pub fn min(self, other: Self) -> Self {
        Self::new(
            self.x.min(other.x).positive_zero(),
            self.y.min(other.y).positive_zero(),
            self.z.min(other.z).positive_zero(),
        )
    }

    /// The larger value on each axis.
    #[inline]
    #[must_use]
    pub fn max(self, other: Self) -> Self {
        Self::new(
            self.x.max(other.x).positive_zero(),
            self.y.max(other.y).positive_zero(),
            self.z.max(other.z).positive_zero(),
        )
    }

    /// The absolute value on each axis.
    #[inline]
    #[must_use]
    pub fn abs(self) -> Self {
        Self::new(self.x.abs(), self.y.abs(), self.z.abs())
    }

    /// Whether every axis is finite.
    #[inline]
    #[must_use]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    #[inline(always)]
    pub(crate) fn to_library(self) -> glam::Vec3 {
        glam::Vec3::new(self.x, self.y, self.z)
    }
}

impl Add for Vec3 {
    type Output = Self;
    #[inline]
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl AddAssign for Vec3 {
    #[inline]
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

impl Sub for Vec3 {
    type Output = Self;
    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

impl SubAssign for Vec3 {
    #[inline]
    fn sub_assign(&mut self, rhs: Self) {
        *self = *self - rhs;
    }
}

impl Neg for Vec3 {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

impl Mul<f32> for Vec3 {
    type Output = Self;
    #[inline]
    fn mul(self, rhs: f32) -> Self {
        Self::new(self.x * rhs, self.y * rhs, self.z * rhs)
    }
}

impl Mul<Vec3> for Vec3 {
    type Output = Self;
    #[inline]
    fn mul(self, rhs: Vec3) -> Self {
        Self::new(self.x * rhs.x, self.y * rhs.y, self.z * rhs.z)
    }
}

impl Div<f32> for Vec3 {
    type Output = Self;
    #[inline]
    fn div(self, rhs: f32) -> Self {
        Self::new(self.x / rhs, self.y / rhs, self.z / rhs)
    }
}

/// A vector of four `f32`, as stored: no SIMD alignment, 16 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec4 {
    /// The first axis.
    pub x: f32,
    /// The second axis.
    pub y: f32,
    /// The third axis.
    pub z: f32,
    /// The fourth axis.
    pub w: f32,
}

impl Vec4 {
    /// Fixed (math): all axes zero.
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0, 0.0);

    /// A vector from its four axes.
    #[inline]
    #[must_use]
    pub const fn new(x: f32, y: f32, z: f32, w: f32) -> Self {
        Self { x, y, z, w }
    }

    /// A vector from `[x, y, z, w]`.
    #[inline]
    #[must_use]
    pub const fn from_array(v: [f32; VEC4_AXES]) -> Self {
        Self::new(v[0], v[1], v[2], v[3])
    }

    /// `[x, y, z, w]`.
    #[inline]
    #[must_use]
    pub const fn to_array(self) -> [f32; VEC4_AXES] {
        [self.x, self.y, self.z, self.w]
    }
}

/// A rotation as a unit quaternion of four `f32`, as stored: `(x, y, z)` is the vector part,
/// `w` the scalar part. No SIMD alignment, 16 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    /// The first axis of the vector part.
    pub x: f32,
    /// The second axis of the vector part.
    pub y: f32,
    /// The third axis of the vector part.
    pub z: f32,
    /// The scalar part.
    pub w: f32,
}

impl Default for Quat {
    #[inline]
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Quat {
    /// Fixed (math): no rotation.
    pub const IDENTITY: Self = Self::from_xyzw(0.0, 0.0, 0.0, 1.0);

    /// A quaternion from its four parts, not normalised.
    #[inline]
    #[must_use]
    pub const fn from_xyzw(x: f32, y: f32, z: f32, w: f32) -> Self {
        Self { x, y, z, w }
    }

    /// A quaternion from `[x, y, z, w]`, not normalised.
    #[inline]
    #[must_use]
    pub const fn from_array(v: [f32; QUAT_PARTS]) -> Self {
        Self::from_xyzw(v[0], v[1], v[2], v[3])
    }

    /// `[x, y, z, w]`.
    #[inline]
    #[must_use]
    pub const fn to_array(self) -> [f32; QUAT_PARTS] {
        [self.x, self.y, self.z, self.w]
    }

    /// The rotation of `angle` radians about the unit vector `axis`, right-handed.
    #[inline]
    #[must_use]
    pub fn from_axis_angle(axis: Vec3, angle: f32) -> Self {
        let (sine, cosine) = transcendental::sin_cos_f32(angle * HALF);
        Self::from_xyzw(axis.x * sine, axis.y * sine, axis.z * sine, cosine)
    }

    /// The four-dimensional dot product, summed in order.
    #[inline]
    #[must_use]
    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z + self.w * other.w
    }

    /// The length.
    #[inline]
    #[must_use]
    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    /// This quaternion at unit length: each part divided by the length. A zero quaternion
    /// gives non-finite parts.
    ///
    /// Its domain: the squared length is computed in `f32`. Above a length of about 1.8·10¹⁹
    /// it overflows, and the result is the zero quaternion (finite, not of unit length). Below
    /// about 2.6·10⁻²³ it vanishes, and the result is not finite; between that and about
    /// 10⁻¹⁹ it is subnormal, and the result is finite but less precise, the gap growing as
    /// the length falls (about 1 % at 10⁻²²).
    #[inline]
    #[must_use]
    pub fn normalize(self) -> Self {
        let length = self.length();
        Self::from_xyzw(
            self.x / length,
            self.y / length,
            self.z / length,
            self.w / length,
        )
    }

    /// The conjugate: the inverse rotation of a unit quaternion.
    #[inline]
    #[must_use]
    pub fn conjugate(self) -> Self {
        Self::from_xyzw(-self.x, -self.y, -self.z, self.w)
    }

    /// `v` turned by this unit quaternion, in `f32`.
    ///
    /// Computed without building a matrix: the vector part `u` of the quaternion crossed with
    /// `v`, doubled, gives `t`; the result adds to `v` the vector `t` scaled by the scalar
    /// part `w` and the cross product `u × t`. Scalar code, sums in a fixed order. The series
    /// form is [`lanes::rotate_vectors`](crate::lanes::rotate_vectors), which gives the same
    /// bits.
    #[inline]
    #[must_use]
    pub fn rotate(self, v: Vec3) -> Vec3 {
        Vec3::from_array(packed::rotate(self.to_array(), v.to_array()))
    }

    /// The product `self · rhs`: the rotation `rhs`, then `self`.
    #[inline]
    #[must_use]
    pub fn mul_quat(self, rhs: Self) -> Self {
        if cfg!(feature = "deterministic") {
            self.product_in_order(rhs)
        } else {
            Self::from_library(self.to_library() * rhs.to_library())
        }
    }

    /// The spherical interpolation from `self` (at 0) to `end` (at 1), along the shorter arc.
    /// Both must be unit quaternions.
    #[inline]
    #[must_use]
    pub fn slerp(self, end: Self, t: f32) -> Self {
        if cfg!(feature = "deterministic") {
            self.slerp_in_order(end, t)
        } else {
            Self::from_library(self.to_library().slerp(end.to_library(), t))
        }
    }

    /// The normalised straight interpolation from `self` (at 0) to `end` (at 1), along the
    /// shorter arc: cheaper than [`Self::slerp`], with a speed that is not constant.
    #[inline]
    #[must_use]
    pub fn nlerp(self, end: Self, t: f32) -> Self {
        let end = if self.dot(end) < 0.0 { -end } else { end };
        Self::from_xyzw(
            self.x + (end.x - self.x) * t,
            self.y + (end.y - self.y) * t,
            self.z + (end.z - self.z) * t,
            self.w + (end.w - self.w) * t,
        )
        .normalize()
    }

    /// The Hamilton product, each part summed in a fixed order.
    #[inline]
    fn product_in_order(self, r: Self) -> Self {
        Self::from_xyzw(
            self.w * r.x + self.x * r.w + self.y * r.z - self.z * r.y,
            self.w * r.y - self.x * r.z + self.y * r.w + self.z * r.x,
            self.w * r.z + self.x * r.y - self.y * r.x + self.z * r.w,
            self.w * r.w - self.x * r.x - self.y * r.y - self.z * r.z,
        )
    }

    /// The spherical interpolation in a fixed order, through [`transcendental`] in `f64`,
    /// rounded once to `f32` at the end.
    fn slerp_in_order(self, end: Self, t: f32) -> Self {
        let a = self.to_array().map(f64::from);
        let mut b = end.to_array().map(f64::from);
        let mut cosine = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
        if cosine < 0.0 {
            b = b.map(|part| -part);
            cosine = -cosine;
        }
        let t = f64::from(t);
        let (weight_a, weight_b) = if cosine >= 1.0 {
            // The same rotation: the arc has no length, the straight line is exact.
            (1.0 - t, t)
        } else {
            let angle = transcendental::acos(cosine);
            let sine = transcendental::sin(angle);
            (
                transcendental::sin((1.0 - t) * angle) / sine,
                transcendental::sin(t * angle) / sine,
            )
        };
        let part = |i: usize| (a[i] * weight_a + b[i] * weight_b) as f32;
        Self::from_array(core::array::from_fn(part))
    }

    #[inline(always)]
    pub(crate) fn to_library(self) -> glam::Quat {
        glam::Quat::from_xyzw(self.x, self.y, self.z, self.w)
    }

    #[inline(always)]
    fn from_library(q: glam::Quat) -> Self {
        Self::from_xyzw(q.x, q.y, q.z, q.w)
    }
}

impl Neg for Quat {
    type Output = Self;
    /// The same rotation, every part negated.
    #[inline]
    fn neg(self) -> Self {
        Self::from_xyzw(-self.x, -self.y, -self.z, -self.w)
    }
}

/// A 3×3 matrix of `f32`, by columns, as stored: rotation, scale and shear. 36 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat3 {
    /// The first column: the image of the first axis.
    pub x_axis: Vec3,
    /// The second column: the image of the second axis.
    pub y_axis: Vec3,
    /// The third column: the image of the third axis.
    pub z_axis: Vec3,
}

impl Default for Mat3 {
    #[inline]
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Mat3 {
    /// Fixed (math): the identity.
    pub const IDENTITY: Self = Self::from_cols(Vec3::X, Vec3::Y, Vec3::Z);

    /// A matrix from its three columns.
    #[inline]
    #[must_use]
    pub const fn from_cols(x_axis: Vec3, y_axis: Vec3, z_axis: Vec3) -> Self {
        Self {
            x_axis,
            y_axis,
            z_axis,
        }
    }

    /// A matrix from its nine values, column after column.
    #[inline]
    #[must_use]
    pub const fn from_cols_array(m: [f32; MAT3_TERMS]) -> Self {
        Self::from_cols(
            Vec3::new(m[0], m[1], m[2]),
            Vec3::new(m[3], m[4], m[5]),
            Vec3::new(m[6], m[7], m[8]),
        )
    }

    /// The nine values, column after column.
    #[inline]
    #[must_use]
    pub const fn to_cols_array(self) -> [f32; MAT3_TERMS] {
        [
            self.x_axis.x,
            self.x_axis.y,
            self.x_axis.z,
            self.y_axis.x,
            self.y_axis.y,
            self.y_axis.z,
            self.z_axis.x,
            self.z_axis.y,
            self.z_axis.z,
        ]
    }

    /// The rotation of a unit quaternion.
    #[inline]
    #[must_use]
    pub fn from_quat(rotation: Quat) -> Self {
        Self::from_library(glam::Mat3::from_quat(rotation.to_library()))
    }

    /// The scale on each axis, then the rotation: `R · S`.
    #[inline]
    #[must_use]
    pub fn from_scale_rotation(scale: Vec3, rotation: Quat) -> Self {
        let r = Self::from_quat(rotation);
        Self::from_cols(r.x_axis * scale.x, r.y_axis * scale.y, r.z_axis * scale.z)
    }

    /// The product `self · rhs`: `rhs` applied first.
    #[inline]
    #[must_use]
    pub fn mul_mat3(self, rhs: Self) -> Self {
        Self::from_library(self.to_library() * rhs.to_library())
    }

    /// `v` through this matrix: `((x_axis·x + y_axis·y) + z_axis·z)`.
    #[inline]
    #[must_use]
    pub fn mul_vec3(self, v: Vec3) -> Vec3 {
        self.x_axis * v.x + self.y_axis * v.y + self.z_axis * v.z
    }

    /// How far the axes are from orthogonal: the largest dot product, in magnitude, of two of
    /// its axes at unit length; 0 for orthogonal axes. An axis whose length cannot be held (its
    /// squared length zero, subnormal or not finite) counts for 0: it is orthogonal to every
    /// other. Never NaN.
    #[inline]
    #[must_use]
    pub fn shear(self) -> f32 {
        let axis = |axis: Vec3| {
            let squared = axis.length_squared();
            if length_held(squared) {
                at_unit_length(axis, squared)
            } else {
                Vec3::ZERO
            }
        };
        shear_of(axis(self.x_axis), axis(self.y_axis), axis(self.z_axis))
    }

    /// The scale on each axis and the rotation of this matrix, and whether it is sheared past
    /// `shear_tolerance` ([`Self::shear`]).
    ///
    /// - **Not sheared** (the common case): exact. The scale is the length of each axis, the
    ///   rotation that of the axes at unit length, and [`Self::from_scale_rotation`] gives the
    ///   matrix back to the roundings. A mirror (a negative determinant) is carried by the sign
    ///   of the first axis of the scale. Three lengths, three dot products, the sign of the
    ///   determinant and a conversion to a quaternion, with no call nor branch that depends on
    ///   the values.
    /// - **Sheared**, or an axis whose length cannot be held in `f32`: the polar decomposition
    ///   `M = R·S`, out of the common path. The rotation is `R`, the rotation nearest the
    ///   matrix, and the scale the diagonal of `S`; `sheared` says whether the shear passed the
    ///   tolerance. An axis of zero length gives a zero scale on that axis and a rotation
    ///   completed by the other axes, the identity when none is left.
    ///
    /// Only the four operations and the square root, in a fixed order: the same bits on every
    /// machine. Never NaN; an axis not finite counts as an axis of zero length. A tolerance
    /// below zero, or not a number, counts as zero: no shear passes unseen. The rotation is a unit
    /// quaternion whatever the tolerance.
    #[inline]
    #[must_use]
    pub fn to_scale_rotation(self, shear_tolerance: f64) -> ScaleRotation {
        // `max` gives zero for NaN.
        let shear_tolerance = shear_tolerance.max(0.0);
        let squared = [
            self.x_axis.length_squared(),
            self.y_axis.length_squared(),
            self.z_axis.length_squared(),
        ];
        let [x, y, z] = [
            at_unit_length(self.x_axis, squared[0]),
            at_unit_length(self.y_axis, squared[1]),
            at_unit_length(self.z_axis, squared[2]),
        ];
        // Not short-circuited: one test of the whole, the only branch of the common path.
        let held = length_held(squared[0]) & length_held(squared[1]) & length_held(squared[2]);
        if !held | (f64::from(shear_of(x, y, z)) > shear_tolerance) {
            return polar_scale_rotation(self, shear_tolerance);
        }
        let mirror = 1.0_f32.copysign(x.dot(y.cross(z)));
        ScaleRotation {
            scale: Vec3::new(
                squared[0].sqrt() * mirror,
                squared[1].sqrt(),
                squared[2].sqrt(),
            ),
            rotation: quat_of_rotation(x * mirror, y, z),
            sheared: false,
        }
    }

    #[inline(always)]
    pub(crate) fn to_library(self) -> glam::Mat3 {
        glam::Mat3::from_cols_array(&self.to_cols_array())
    }

    #[inline(always)]
    pub(crate) fn from_library(m: glam::Mat3) -> Self {
        Self::from_cols_array(m.to_cols_array())
    }
}

/// The scale on each axis and the rotation of a 3×3 matrix ([`Mat3::to_scale_rotation`]), and
/// whether the matrix was sheared past the tolerance asked: then the couple is that of its
/// polar decomposition.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScaleRotation {
    /// The scale on each axis; a mirror is carried by the sign of the first.
    pub scale: Vec3,
    /// The rotation, a unit quaternion.
    pub rotation: Quat,
    /// Whether the matrix was sheared past the tolerance.
    pub sheared: bool,
}

/// Whether a squared length can be held: at least the smallest normal `f32`, and finite. NaN
/// is neither.
#[inline(always)]
fn length_held(squared: f32) -> bool {
    (f32::MIN_POSITIVE..=f32::MAX).contains(&squared)
}

/// `axis` at unit length, its squared length `squared`: one square root, one division, three
/// products.
#[inline(always)]
fn at_unit_length(axis: Vec3, squared: f32) -> Vec3 {
    axis * (1.0 / squared.sqrt())
}

/// The largest dot product, in magnitude, of two of three axes at unit length.
#[inline(always)]
fn shear_of(x: Vec3, y: Vec3, z: Vec3) -> f32 {
    x.dot(y).abs().max(x.dot(z).abs()).max(y.dot(z).abs())
}

/// `a` when `take_a`, `b` otherwise, part by part, by a mask of the bits: no branch.
#[inline(always)]
fn select(take_a: bool, a: [f32; QUAT_PARTS], b: [f32; QUAT_PARTS]) -> [f32; QUAT_PARTS] {
    let mask = u32::from(take_a).wrapping_neg();
    core::array::from_fn(|part| {
        f32::from_bits((a[part].to_bits() & mask) | (b[part].to_bits() & !mask))
    })
}

/// The unit quaternion of the rotation whose columns are `x`, `y` and `z`, of unit length and of
/// determinant +1, orthogonal but for the shear a caller tolerates. It is the row of `4·q·qᵀ` (sums and
/// differences of the terms) whose diagonal is the largest, brought to unit length (Markley,
/// « Unit Quaternion from Rotation Matrix », 2008): the four diagonals add up to 4, so the row is
/// at least 1 long, and the quaternion is a unit one whatever the shear. One square root, one
/// division, never a part found from a small one. The row is chosen by masks, without a branch.
#[inline(always)]
fn quat_of_rotation(x: Vec3, y: Vec3, z: Vec3) -> Quat {
    // The term of row r and column c is `m_rc`; the columns are the axes.
    let (m00, m10, m20) = (x.x, x.y, x.z);
    let (m01, m11, m21) = (y.x, y.y, y.z);
    let (m02, m12, m22) = (z.x, z.y, z.z);
    let dx = 1.0 + m00 - m11 - m22;
    let dy = 1.0 - m00 + m11 - m22;
    let dz = 1.0 - m00 - m11 + m22;
    let dw = 1.0 + m00 + m11 + m22;
    let (xy, xz, yz) = (m10 + m01, m02 + m20, m21 + m12);
    let (wx, wy, wz) = (m21 - m12, m02 - m20, m10 - m01);
    let rx = [dx, xy, xz, wx];
    let ry = [xy, dy, yz, wy];
    let rz = [xz, yz, dz, wz];
    let rw = [wx, wy, wz, dw];
    let x_first = dx >= dy;
    let z_first = dz >= dw;
    let (d_xy, r_xy) = (dx.max(dy), select(x_first, rx, ry));
    let (d_zw, r_zw) = (dz.max(dw), select(z_first, rz, rw));
    let xy_first = d_xy >= d_zw;
    let row = select(xy_first, r_xy, r_zw);
    let squared = row[0] * row[0] + row[1] * row[1] + row[2] * row[2] + row[3] * row[3];
    let factor = 1.0 / squared.sqrt();
    Quat::from_array(row.map(|part| part * factor))
}

/// Fixed (math): the sweeps of the cyclic Jacobi method that diagonalises `MᵀM` in the
/// polar decomposition. Its convergence is quadratic on a 3×3 matrix: on the 5 000 sheared
/// matrices of `a_sheared_matrix_gives_its_nearest_rotation` (axes scaled up to a thousand
/// apart), two sweeps miss, three reach the rounding of the `f32` result, the fourth is a
/// margin. The error reached: each term of the rotation within 6·10⁻⁷ of the nearest rotation,
/// the test holds it under 2·10⁻⁶.
const POLAR_SWEEPS: usize = 4;

/// Fixed (math): the pairs of axes a sweep of Jacobi rotates, in their order.
const JACOBI_PAIRS: [(usize, usize); AXES] = [(0, 1), (0, 2), (1, 2)];

/// Fixed (math): the share of the largest singular value under which a direction is the
/// rounding of the `f32` input, and not a direction of the matrix: the epsilon of an `f32`.
const DIRECTION_FLOOR: f64 = f32::EPSILON as f64;

/// Fixed (math): the identity, by columns, in `f64`.
const DOUBLE_IDENTITY: [Double3; AXES] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// A unit vector orthogonal to the unit vector `u`: its cross product with the axis of the
/// smallest part of `u`.
fn orthogonal_to(u: Double3) -> Double3 {
    let magnitudes = u.map(f64::abs);
    let axis = if magnitudes[0] <= magnitudes[1] && magnitudes[0] <= magnitudes[2] {
        DOUBLE_IDENTITY[0]
    } else if magnitudes[1] <= magnitudes[2] {
        DOUBLE_IDENTITY[1]
    } else {
        DOUBLE_IDENTITY[2]
    };
    packed::unit_by_reciprocal(packed::cross(u, axis))
}

/// The cold path of [`Mat3::to_scale_rotation`]: the polar decomposition `M = R·S`, in `f64`.
/// `MᵀM` is diagonalised by `POLAR_SWEEPS` sweeps of Jacobi rotations; with its eigenvectors
/// `v₁, v₂, v₃` in decreasing order, `u₁` and `u₂` are `M·v₁` and `M·v₂` made orthonormal, and
/// `u₃ = u₁ × u₂`, so that `R = U·Vᵀ` is a rotation even when the matrix is singular; a
/// direction under `DIRECTION_FLOOR` of the largest is completed by an orthogonal one. A
/// negative determinant is carried by the first axis, turned before and given back on the
/// scale.
#[cold]
#[inline(never)]
fn polar_scale_rotation(m: Mat3, shear_tolerance: f64) -> ScaleRotation {
    let wide = |axis: Vec3| {
        let a = axis.to_array().map(f64::from);
        if double_dot(a, a).is_finite() {
            a
        } else {
            [0.0; AXES]
        }
    };
    let mut axes = [wide(m.x_axis), wide(m.y_axis), wide(m.z_axis)];
    let mirrored = double_dot(axes[0], packed::cross(axes[1], axes[2])) < 0.0;
    if mirrored {
        axes[0] = axes[0].map(|part| -part);
    }
    // `a = MᵀM`, by rows; `v`, its eigenvectors by columns.
    let mut a: [Double3; AXES] =
        core::array::from_fn(|i| core::array::from_fn(|j| double_dot(axes[i], axes[j])));
    let mut v = DOUBLE_IDENTITY;
    for _ in 0..POLAR_SWEEPS {
        for (p, q) in JACOBI_PAIRS {
            let apq = a[p][q];
            if apq == 0.0 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (apq + apq);
            let t = 1.0_f64.copysign(theta) / (theta.abs() + (theta * theta + 1.0).sqrt());
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            a[p][p] -= t * apq;
            a[q][q] += t * apq;
            a[p][q] = 0.0;
            a[q][p] = 0.0;
            for r in 0..AXES {
                if r != p && r != q {
                    let (arp, arq) = (a[r][p], a[r][q]);
                    a[r][p] = c * arp - s * arq;
                    a[p][r] = a[r][p];
                    a[r][q] = s * arp + c * arq;
                    a[q][r] = a[r][q];
                }
                let (vrp, vrq) = (v[r][p], v[r][q]);
                v[r][p] = c * vrp - s * vrq;
                v[r][q] = s * vrp + c * vrq;
            }
        }
    }
    // The eigenvectors, largest eigenvalue first; ties keep their order.
    let mut order: [usize; AXES] = core::array::from_fn(|axis| axis);
    order.sort_by(|&i, &j| a[j][j].total_cmp(&a[i][i]));
    let column = |k: usize| [v[0][k], v[1][k], v[2][k]];
    let image = |e: Double3| -> Double3 {
        core::array::from_fn(|r| axes[0][r] * e[0] + axes[1][r] * e[1] + axes[2][r] * e[2])
    };
    let (v1, v2) = (column(order[0]), column(order[1]));
    let b1 = image(v1);
    let n1 = double_dot(b1, b1);
    let rotation_columns: [Double3; AXES] = if n1 > 0.0 {
        let u1 = double::scaled(b1, 1.0 / n1.sqrt());
        let b2 = image(v2);
        let along = double_dot(u1, b2);
        let w = difference(b2, double::scaled(u1, along));
        let n2 = double_dot(w, w);
        let u2 = if n2 > DIRECTION_FLOOR * DIRECTION_FLOOR * n1 {
            double::scaled(w, 1.0 / n2.sqrt())
        } else {
            orthogonal_to(u1)
        };
        let u3 = packed::cross(u1, u2);
        // `v₃` follows from the other two, so that `V` is a rotation.
        let v3 = packed::cross(v1, v2);
        // `R = U·Vᵀ`: its column j is `Σ uₖ·(vₖ)ⱼ`.
        core::array::from_fn(|j| {
            core::array::from_fn(|r| u1[r] * v1[j] + u2[r] * v2[j] + u3[r] * v3[j])
        })
    } else {
        DOUBLE_IDENTITY
    };
    // The narrowing is the point: each value of the rotation and of the scale, rounded once
    // to the nearest `f32`.
    let narrow = |c: Double3| Vec3::from_array(c.map(|part| part as f32));
    let scale: [f32; AXES] =
        core::array::from_fn(|j| double_dot(rotation_columns[j], axes[j]) as f32);
    let first = if mirrored { -scale[0] } else { scale[0] };
    ScaleRotation {
        scale: Vec3::new(first, scale[1], scale[2]),
        rotation: quat_of_rotation(
            narrow(rotation_columns[0]),
            narrow(rotation_columns[1]),
            narrow(rotation_columns[2]),
        ),
        sheared: f64::from(m.shear()) > shear_tolerance,
    }
}

/// A 4×4 matrix of `f32`, by columns, as stored: a projection, or a transform sent to the
/// graphics card. 64 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat4 {
    /// The first column.
    pub x_axis: Vec4,
    /// The second column.
    pub y_axis: Vec4,
    /// The third column.
    pub z_axis: Vec4,
    /// The fourth column.
    pub w_axis: Vec4,
}

impl Default for Mat4 {
    #[inline]
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Mat4 {
    /// Fixed (math): the identity.
    pub const IDENTITY: Self = Self::from_cols(
        Vec4::new(1.0, 0.0, 0.0, 0.0),
        Vec4::new(0.0, 1.0, 0.0, 0.0),
        Vec4::new(0.0, 0.0, 1.0, 0.0),
        Vec4::new(0.0, 0.0, 0.0, 1.0),
    );

    /// A matrix from its four columns.
    #[inline]
    #[must_use]
    pub const fn from_cols(x_axis: Vec4, y_axis: Vec4, z_axis: Vec4, w_axis: Vec4) -> Self {
        Self {
            x_axis,
            y_axis,
            z_axis,
            w_axis,
        }
    }

    /// A matrix from its sixteen values, column after column.
    #[inline]
    #[must_use]
    pub const fn from_cols_array(m: [f32; MAT4_TERMS]) -> Self {
        Self::from_cols(
            Vec4::new(m[0], m[1], m[2], m[3]),
            Vec4::new(m[4], m[5], m[6], m[7]),
            Vec4::new(m[8], m[9], m[10], m[11]),
            Vec4::new(m[12], m[13], m[14], m[15]),
        )
    }

    /// The sixteen values, column after column.
    #[inline]
    #[must_use]
    pub const fn to_cols_array(self) -> [f32; MAT4_TERMS] {
        let (x, y, z, w) = (self.x_axis, self.y_axis, self.z_axis, self.w_axis);
        [
            x.x, x.y, x.z, x.w, y.x, y.y, y.z, y.w, z.x, z.y, z.z, z.w, w.x, w.y, w.z, w.w,
        ]
    }

    /// The product `self · rhs`: `rhs` applied first. Each column is summed in a fixed order,
    /// lane by lane.
    #[inline]
    #[must_use]
    pub fn mul_mat4(self, rhs: Self) -> Self {
        Self::from_library(self.to_library() * rhs.to_library())
    }

    #[inline(always)]
    pub(crate) fn to_library(self) -> glam::Mat4 {
        glam::Mat4::from_cols_array(&self.to_cols_array())
    }

    #[inline(always)]
    pub(crate) fn from_library(m: glam::Mat4) -> Self {
        Self::from_cols_array(m.to_cols_array())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_values::{TestValues, near};

    /// `v` turned by `q` through the rotation matrix, in `f64`.
    fn rotated_in_double(q: Quat, v: Vec3) -> Vec3 {
        let [x, y, z, w] = q.to_array().map(f64::from);
        let [a, b, c] = v.to_array().map(f64::from);
        let row = |r: [f64; 3]| (r[0] * a + r[1] * b + r[2] * c) as f32;
        Vec3::new(
            row([
                1.0 - 2.0 * (y * y + z * z),
                2.0 * (x * y - w * z),
                2.0 * (x * z + w * y),
            ]),
            row([
                2.0 * (x * y + w * z),
                1.0 - 2.0 * (x * x + z * z),
                2.0 * (y * z - w * x),
            ]),
            row([
                2.0 * (x * z - w * y),
                2.0 * (y * z + w * x),
                1.0 - 2.0 * (x * x + y * y),
            ]),
        )
    }

    #[test]
    fn rotation_matches_the_matrix_in_double() {
        let mut values = TestValues::new(1);
        for _ in 0..10_000 {
            let (q, v) = (values.rotation(), values.vec3_in(-100.0, 100.0));
            assert!(near(q.rotate(v), rotated_in_double(q, v), 1.0e-4));
        }
        let v = Vec3::new(1.5, -2.0, 3.25);
        assert_eq!(Quat::IDENTITY.rotate(v), v);
    }

    #[test]
    fn a_quarter_turn_about_z_takes_x_to_y() {
        let q = Quat::from_axis_angle(Vec3::Z, core::f32::consts::FRAC_PI_2);
        assert!(near(q.rotate(Vec3::X), Vec3::Y, 1.0e-6));
    }

    #[test]
    fn product_applies_the_right_rotation_first() {
        let mut values = TestValues::new(2);
        for _ in 0..1_000 {
            let (a, b, v) = (
                values.rotation(),
                values.rotation(),
                values.vec3_in(-10.0, 10.0),
            );
            assert!(near(a.mul_quat(b).rotate(v), a.rotate(b.rotate(v)), 1.0e-4));
        }
    }

    #[test]
    fn slerp_ends_and_middle() {
        let a = Quat::IDENTITY;
        let b = Quat::from_axis_angle(Vec3::Z, 1.0);
        let middle = Quat::from_axis_angle(Vec3::Z, 0.5);
        let close = |p: Quat, q: Quat| (p.dot(q).abs() - 1.0).abs() < 1.0e-6;
        assert!(close(a.slerp(b, 0.0), a));
        assert!(close(a.slerp(b, 1.0), b));
        assert!(close(a.slerp(b, 0.5), middle));
        assert!(close(a.slerp(-b, 0.5), middle));
        assert!(close(a.slerp(a, 0.3), a));
        assert!(close(a.nlerp(b, 0.5), middle));
    }

    #[test]
    fn normalising_gives_unit_length_or_says_it_cannot() {
        let mut values = TestValues::new(3);
        for _ in 0..1_000 {
            let v = values.vec3_in(-1.0e3, 1.0e3);
            assert!((v.normalize().length() - 1.0).abs() < 1.0e-6);
        }
        assert_eq!(Vec3::ZERO.try_normalize(), None);
        assert_eq!(Vec3::new(f32::INFINITY, 0.0, 0.0).try_normalize(), None);
        assert_eq!(Vec3::new(0.0, 2.0, 0.0).try_normalize(), Some(Vec3::Y));
        // A squared length among the subnormals: the unit length is no longer held.
        assert_eq!(Vec3::new(1.0e-22, 0.0, 0.0).try_normalize(), None);
        assert_eq!(Vec3::new(f32::NAN, 0.0, 0.0).try_normalize(), None);
        let smallest = Vec3::new(1.2e-19, 0.0, 0.0).try_normalize();
        assert!(smallest.is_some_and(|v| (v.length() - 1.0).abs() < 1.0e-6));
        // The edges of the domain, as the documentation of `normalize` gives them.
        assert_eq!(Vec3::new(1.0e20, 0.0, 0.0).normalize(), Vec3::ZERO);
        assert!(!Vec3::new(1.0e-23, 0.0, 0.0).normalize().is_finite());
        let small = Vec3::new(1.0e-22, 0.0, 0.0).normalize();
        assert!(small.is_finite() && (small.length() - 1.0).abs() > 1.0e-3);
    }

    #[test]
    fn scale_then_rotation_matrix() {
        let mut values = TestValues::new(4);
        for _ in 0..1_000 {
            let (q, s, v) = (
                values.rotation(),
                values.vec3_in(0.1, 4.0),
                values.vec3_in(-5.0, 5.0),
            );
            let m = Mat3::from_scale_rotation(s, q);
            assert!(near(m.mul_vec3(v), q.rotate(s * v), 1.0e-4));
            let twice = m.mul_mat3(m);
            assert!(near(twice.mul_vec3(v), m.mul_vec3(m.mul_vec3(v)), 1.0e-3));
        }
    }

    #[test]
    fn arrays_round_trip() {
        let m = Mat3::from_cols_array([1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0]);
        assert_eq!(m.y_axis, Vec3::new(4.0, 5.0, 6.0));
        assert_eq!(Mat3::from_cols_array(m.to_cols_array()), m);
        let values: [f32; 16] = core::array::from_fn(|i| (i as f32) + 1.0);
        let m4 = Mat4::from_cols_array(values);
        assert_eq!(m4.to_cols_array(), values);
        assert_eq!(m4.mul_mat4(Mat4::IDENTITY), m4);
        assert_eq!(Quat::from_array([1.0, 2.0, 3.0, 4.0]).w, 4.0);
        assert_eq!(
            Vec4::from_array([1.0, 2.0, 3.0, 4.0]).to_array(),
            [1.0, 2.0, 3.0, 4.0]
        );
    }

    /// The largest difference between two matrices, term by term.
    fn matrix_gap(a: Mat3, b: Mat3) -> f32 {
        a.to_cols_array()
            .into_iter()
            .zip(b.to_cols_array())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max)
    }

    /// The columns of `m`, in `f64`.
    fn columns_double(m: Mat3) -> [Double3; AXES] {
        [m.x_axis, m.y_axis, m.z_axis].map(|c| c.to_array().map(f64::from))
    }

    /// The rotation nearest a matrix of positive determinant, by the iteration of Newton
    /// `X ← (X + X⁻ᵀ)/2`, run far past its convergence: the reference of the polar factor.
    fn nearest_rotation_by_newton(columns: [Double3; AXES]) -> [Double3; AXES] {
        let mut x = columns;
        for _ in 0..100 {
            let det = double_dot(x[0], packed::cross(x[1], x[2]));
            let inverse_transposed = [
                packed::cross(x[1], x[2]),
                packed::cross(x[2], x[0]),
                packed::cross(x[0], x[1]),
            ]
            .map(|c| double::scaled(c, 1.0 / det));
            x = core::array::from_fn(|j| {
                core::array::from_fn(|r| (x[j][r] + inverse_transposed[j][r]) * 0.5)
            });
        }
        x
    }

    #[test]
    fn scale_rotation_of_an_unsheared_matrix_is_exact() {
        let mut values = TestValues::new(30);
        for _ in 0..10_000 {
            let q = values.rotation();
            let scale = values.vec3_in(0.01, 50.0);
            let m = Mat3::from_scale_rotation(scale, q);
            let found = m.to_scale_rotation(1.0e-5);
            assert!(!found.sheared);
            assert!(m.shear() <= 1.0e-5);
            // The scale is the length of each axis; the rotation that of the axes at unit
            // length, the same one up to its sign.
            for (found, given) in found.scale.to_array().into_iter().zip(scale.to_array()) {
                assert!(
                    (found - given).abs() <= given * 2.0e-6,
                    "{found} against {given}"
                );
            }
            assert!(found.rotation.dot(q).abs() >= 1.0 - 1.0e-6);
            assert!((found.rotation.length() - 1.0).abs() <= 1.0e-6);
            // And the matrix comes back, to the roundings.
            let back = Mat3::from_scale_rotation(found.scale, found.rotation);
            assert!(matrix_gap(back, m) <= 50.0 * 4.0e-6);
        }
        assert_eq!(Mat3::IDENTITY.shear(), 0.0);
        let identity = Mat3::IDENTITY.to_scale_rotation(0.0);
        assert_eq!(identity.scale, Vec3::ONE);
        assert_eq!(identity.rotation, Quat::IDENTITY);
    }

    #[test]
    fn a_sheared_matrix_gives_its_nearest_rotation() {
        let mut values = TestValues::new(31);
        let mut worst = 0.0_f64;
        let mut seen = 0;
        while seen < 5_000 {
            // A rotation, a shear and a scale of up to a thousand between the axes.
            let q = values.rotation();
            let s = values.vec3_in(0.001, 1.0);
            let shear = Mat3::from_cols(
                Vec3::X,
                Vec3::new(values.f32_in(-2.0, 2.0), 1.0, 0.0),
                Vec3::new(values.f32_in(-2.0, 2.0), values.f32_in(-2.0, 2.0), 1.0),
            );
            let m = Mat3::from_quat(q)
                .mul_mat3(shear)
                .mul_mat3(Mat3::from_scale_rotation(s, Quat::IDENTITY));
            if m.shear() <= 1.0e-3 {
                continue;
            }
            seen += 1;
            let found = m.to_scale_rotation(1.0e-5);
            assert!(found.sheared);
            // The reference: Newton's iteration on the matrix, its first axis turned for a
            // negative determinant, as the decomposition does.
            let mut columns = columns_double(m);
            let mirrored = double_dot(columns[0], packed::cross(columns[1], columns[2])) < 0.0;
            if mirrored {
                columns[0] = double::scaled(columns[0], -1.0);
            }
            let reference = nearest_rotation_by_newton(columns);
            let shown = columns_double(Mat3::from_quat(found.rotation));
            for j in 0..AXES {
                for r in 0..AXES {
                    worst = worst.max((shown[j][r] - reference[j][r]).abs());
                }
            }
            // The scale is the diagonal of `S = Rᵀ·M`, and carries the mirror on its first
            // axis.
            for j in 0..AXES {
                let mut diagonal = double_dot(reference[j], columns[j]);
                if mirrored && j == 0 {
                    diagonal = -diagonal;
                }
                let given = f64::from(found.scale.to_array()[j]);
                assert!((given - diagonal).abs() <= 1.0e-5 * (1.0 + diagonal.abs()));
            }
        }
        assert!(
            worst <= 2.0e-6,
            "the worst gap to the nearest rotation: {worst}"
        );
    }

    #[test]
    fn a_mirror_is_carried_by_the_first_axis() {
        let q = Quat::from_axis_angle(Vec3::new(0.6, 0.0, 0.8), 0.7);
        for scale in [
            Vec3::new(-2.0, 3.0, 4.0),
            Vec3::new(2.0, -3.0, 4.0),
            Vec3::new(2.0, 3.0, -4.0),
            Vec3::new(-2.0, -3.0, -4.0),
        ] {
            let m = Mat3::from_scale_rotation(scale, q);
            let found = m.to_scale_rotation(1.0e-5);
            assert!(!found.sheared);
            assert!(found.scale.x < 0.0, "{scale:?}: {:?}", found.scale);
            assert!(found.scale.y > 0.0 && found.scale.z > 0.0);
            let back = Mat3::from_scale_rotation(found.scale, found.rotation);
            assert!(matrix_gap(back, m) <= 1.0e-5, "{scale:?}");
        }
        // A sheared mirror too, through the polar decomposition.
        let sheared = Mat3::from_cols(Vec3::new(-1.0, 0.0, 0.0), Vec3::new(0.5, 1.0, 0.0), Vec3::Z);
        let found = sheared.to_scale_rotation(1.0e-5);
        assert!(found.sheared);
        assert!(found.scale.x < 0.0);
        // A tolerance not a number, or below zero, lets no shear pass: the rotation stays a
        // unit quaternion.
        for tolerance in [f64::NAN, -1.0] {
            let found = sheared.to_scale_rotation(tolerance);
            assert!(found.sheared, "{tolerance}");
            assert!(
                (found.rotation.length() - 1.0).abs() <= 1.0e-5,
                "{tolerance}"
            );
        }
        assert!(!Mat3::IDENTITY.to_scale_rotation(-1.0).sheared);
    }

    #[test]
    fn a_shear_tolerated_gives_a_unit_rotation() {
        let mut values = TestValues::new(32);
        for _ in 0..5_000 {
            // Axes turned and sheared at will, the most two axes can be included.
            let m = Mat3::from_cols(
                values.vec3_in(-1.0, 1.0),
                values.vec3_in(-1.0, 1.0),
                values.vec3_in(-1.0, 1.0),
            );
            for tolerance in [0.01, 1.0, f64::INFINITY] {
                let found = m.to_scale_rotation(tolerance);
                assert!(
                    (found.rotation.length() - 1.0).abs() <= 1.0e-6,
                    "{m:?} under {tolerance}: {found:?}"
                );
            }
        }
        // Two axes on one line, all the shear there is.
        let flat = Mat3::from_cols(Vec3::X, Vec3::X, Vec3::Z).to_scale_rotation(1.0);
        assert!(!flat.sheared);
        assert!((flat.rotation.length() - 1.0).abs() <= 1.0e-6);
    }

    #[test]
    fn a_zero_axis_gives_no_nan() {
        let q = Quat::from_axis_angle(Vec3::Z, 0.4);
        let r = Mat3::from_quat(q);
        let cases = [
            // One axis of zero length: the rotation completed by the other two.
            Mat3::from_cols(Vec3::ZERO, r.y_axis * 2.0, r.z_axis * 3.0),
            Mat3::from_cols(r.x_axis * 2.0, Vec3::ZERO, r.z_axis * 3.0),
            // Two: completed from the one left.
            Mat3::from_cols(r.x_axis * 2.0, Vec3::ZERO, Vec3::ZERO),
            // None left: the identity.
            Mat3::from_cols(Vec3::ZERO, Vec3::ZERO, Vec3::ZERO),
            // Two axes along one line, a subnormal axis, axes not finite.
            Mat3::from_cols(Vec3::X, Vec3::X * 2.0, Vec3::Z),
            Mat3::from_cols(Vec3::new(1.0e-30, 0.0, 0.0), Vec3::Y, Vec3::Z),
            Mat3::from_cols(Vec3::new(f32::NAN, 0.0, 0.0), Vec3::Y, Vec3::Z),
            Mat3::from_cols(Vec3::new(f32::INFINITY, 0.0, 0.0), Vec3::Y, Vec3::Z),
        ];
        for m in cases {
            let found = m.to_scale_rotation(1.0e-5);
            assert!(found.scale.is_finite(), "{m:?}: {found:?}");
            let parts = found.rotation.to_array();
            assert!(parts.iter().all(|part| part.is_finite()), "{m:?}");
            assert!((found.rotation.length() - 1.0).abs() <= 1.0e-6, "{m:?}");
            assert!(!m.shear().is_nan());
        }
        // One axis of zero length: zero on it, the others exact, the rotation the same.
        let found = cases[0].to_scale_rotation(1.0e-5);
        assert!(!found.sheared);
        assert_eq!(found.scale.x, 0.0);
        assert!((found.scale.y - 2.0).abs() <= 1.0e-6);
        assert!((found.scale.z - 3.0).abs() <= 1.0e-6);
        assert!(found.rotation.dot(q).abs() >= 1.0 - 1.0e-6);
        let none = cases[3].to_scale_rotation(1.0e-5);
        assert_eq!(none.scale, Vec3::ZERO);
        assert_eq!(none.rotation, Quat::IDENTITY);
    }

    /// The bits of a result: its scale, its rotation, whether sheared.
    fn bits_of(found: ScaleRotation) -> ([u32; AXES], [u32; QUAT_PARTS], bool) {
        (
            found.scale.to_array().map(f32::to_bits),
            found.rotation.to_array().map(f32::to_bits),
            found.sheared,
        )
    }

    #[test]
    fn scale_rotation_gives_the_written_bits() {
        // Four operations and the square root, in a fixed order: the same bits on every
        // machine. One matrix of the common path, one through the polar decomposition, one
        // mirrored.
        let common = Mat3::from_cols(
            Vec3::new(0.6, 0.8, 0.0),
            Vec3::new(-1.6, 1.2, 0.0),
            Vec3::new(0.0, 0.0, 3.0),
        );
        let sheared = Mat3::from_cols(
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.75, 1.0, 0.0),
            Vec3::new(0.0, 0.25, 2.0),
        );
        let mirrored = Mat3::from_cols(
            Vec3::new(0.0, 1.5, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 0.5),
        );
        assert_eq!(
            bits_of(common.to_scale_rotation(1.0e-5)),
            (
                [0x3f80_0000, 0x4000_0000, 0x4040_0000],
                [0, 0, 0x3ee4_f92d, 0x3f64_f92d],
                false
            )
        );
        assert_eq!(
            bits_of(sheared.to_scale_rotation(1.0e-5)),
            (
                [0x3f6f_9a7e, 0x3f99_3146, 0x4000_e557],
                [0xbd29_ea51, 0xbc49_e517, 0xbe36_d04b, 0x3f7b_a4bf],
                true
            )
        );
        assert_eq!(
            bits_of(mirrored.to_scale_rotation(1.0e-5)),
            (
                [0xbfc0_0000, 0x3f80_0000, 0x3f00_0000],
                [0, 0, 0x3f35_04f3, 0xbf35_04f3],
                false
            )
        );
    }
}
