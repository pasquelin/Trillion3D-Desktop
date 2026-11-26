//! Stored forms: plain values with public fields, as components and documents hold them.

use core::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

use crate::aligned::Vec3A;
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

    #[inline(always)]
    pub(crate) fn to_library(self) -> glam::Mat3 {
        glam::Mat3::from_cols_array(&self.to_cols_array())
    }

    #[inline(always)]
    pub(crate) fn from_library(m: glam::Mat3) -> Self {
        Self::from_cols_array(m.to_cols_array())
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
}
