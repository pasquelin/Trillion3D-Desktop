//! Operation forms: aligned wrappers whose inside stays private to this crate.

use core::ops::{Add, Mul, Neg, Sub};

use crate::fixed::AFFINE_TERMS;
use crate::packed::{self, Columns, Lane};
use crate::stored::{Mat3, Mat4, Quat, Vec3};

/// A vector of three `f32` in the aligned form the operations want: 16 bytes, aligned on 16.
///
/// Built from a stored [`Vec3`] by [`Vec3::to_aligned`], stored back by [`Self::store`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3A(glam::Vec3A);

impl Vec3A {
    /// Fixed (math): all axes zero.
    pub const ZERO: Self = Self(glam::Vec3A::ZERO);

    /// A vector from its three axes.
    #[inline]
    #[must_use]
    pub fn new(x: f32, y: f32, z: f32) -> Self {
        Self(glam::Vec3A::new(x, y, z))
    }

    /// `value` on every axis.
    #[inline]
    #[must_use]
    pub fn splat(value: f32) -> Self {
        Self(glam::Vec3A::splat(value))
    }

    /// The stored form of this vector.
    #[inline]
    #[must_use]
    pub fn store(self) -> Vec3 {
        Vec3::new(self.0.x, self.0.y, self.0.z)
    }

    /// The dot product, summed in order: `(x·x' + y·y') + z·z'`.
    #[inline]
    #[must_use]
    pub fn dot(self, other: Self) -> f32 {
        // The library sums `(x·x' + y·y') + z·z'` on NEON and on SSE2; another of its paths
        // may sum the four lanes, the fourth at +0, which can turn a −0 into +0: under
        // `deterministic` a zero is brought to +0 whatever the path.
        self.0.dot(other.0).positive_zero()
    }

    /// The cross product `self × other`.
    ///
    /// Under `deterministic`, computed by the crate's scalar code: `x = y·z' − z·y'`,
    /// `y = z·x' − x·z'`, `z = x·y' − y·x'`, each product rounded, then the difference. The
    /// library fuses the second product into the difference on some machines and not on
    /// others. Without the option, the library's form.
    #[inline]
    #[must_use]
    pub fn cross(self, other: Self) -> Self {
        if cfg!(feature = "deterministic") {
            let [x, y, z] = packed::cross(self.0.to_array(), other.0.to_array());
            Self::new(x, y, z)
        } else {
            Self(self.0.cross(other.0))
        }
    }

    /// The length.
    #[inline]
    #[must_use]
    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    /// This vector at unit length. A zero vector gives non-finite axes.
    ///
    /// Its domain: the squared length is computed in `f32`. Above a length of about 1.8·10¹⁹
    /// it overflows, and the result is the zero vector (finite, not of unit length). Below
    /// about 2.6·10⁻²³ it vanishes, and the result is not finite; between that and about
    /// 10⁻¹⁹ it is subnormal, and the result is finite but less precise, the gap growing as
    /// the length falls (about 1 % at 10⁻²²).
    #[inline]
    #[must_use]
    pub fn normalize(self) -> Self {
        let inverse = 1.0 / self.length();
        Self(self.0 * inverse)
    }

    /// The straight interpolation `self + (other − self)·t`.
    #[inline]
    #[must_use]
    pub fn lerp(self, other: Self, t: f32) -> Self {
        Self(self.0 + (other.0 - self.0) * t)
    }

    /// The smaller value on each axis.
    #[inline]
    #[must_use]
    pub fn min(self, other: Self) -> Self {
        Self(self.0.min(other.0)).positive_zero()
    }

    /// The larger value on each axis.
    #[inline]
    #[must_use]
    pub fn max(self, other: Self) -> Self {
        Self(self.0.max(other.0)).positive_zero()
    }

    /// Under `deterministic`, a zero of either sign comes out as +0 on each axis (`min` and
    /// `max` keep −0 on one architecture and +0 on another); without the option, as it is.
    #[inline(always)]
    fn positive_zero(self) -> Self {
        if cfg!(feature = "deterministic") {
            Self(self.0 + glam::Vec3A::ZERO)
        } else {
            self
        }
    }
}

impl Add for Vec3A {
    type Output = Self;
    #[inline]
    fn add(self, rhs: Self) -> Self {
        Self(self.0 + rhs.0)
    }
}

impl Sub for Vec3A {
    type Output = Self;
    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 - rhs.0)
    }
}

impl Neg for Vec3A {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        Self(-self.0)
    }
}

impl Mul<f32> for Vec3A {
    type Output = Self;
    #[inline]
    fn mul(self, rhs: f32) -> Self {
        Self(self.0 * rhs)
    }
}

/// An affine transform of `f32` in the aligned form the operations want: a 3×3 linear part
/// (rotation, scale, shear) and a translation. 64 bytes, aligned on 16.
///
/// The transforms of the world are in double ([`WorldAffine`](crate::WorldAffine)); an
/// `Affine` is either local, or relative to a camera
/// ([`camera_relative`](crate::camera_relative)).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine(glam::Affine3A);

impl Default for Affine {
    #[inline]
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Affine {
    /// Fixed (math): the identity.
    pub const IDENTITY: Self = Self(glam::Affine3A::IDENTITY);

    /// The scale on each axis, then the rotation, then the translation.
    #[inline]
    #[must_use]
    pub fn from_scale_rotation_translation(scale: Vec3, rotation: Quat, translation: Vec3) -> Self {
        Self(glam::Affine3A::from_scale_rotation_translation(
            scale.to_library(),
            rotation.to_library(),
            translation.to_library(),
        ))
    }

    /// A linear part, then a translation.
    #[inline]
    #[must_use]
    pub fn from_mat3_translation(linear: Mat3, translation: Vec3) -> Self {
        Self(glam::Affine3A::from_mat3_translation(
            linear.to_library(),
            translation.to_library(),
        ))
    }

    /// A transform from its twelve values: the three columns of the linear part, then the
    /// translation.
    #[inline]
    #[must_use]
    pub fn from_cols_array(m: [f32; AFFINE_TERMS]) -> Self {
        Self(glam::Affine3A::from_cols_array(&m))
    }

    /// The twelve values: the three columns of the linear part, then the translation.
    #[inline]
    #[must_use]
    pub fn to_cols_array(self) -> [f32; AFFINE_TERMS] {
        self.0.to_cols_array()
    }

    /// The linear part, as stored.
    #[inline]
    #[must_use]
    pub fn linear(&self) -> Mat3 {
        Mat3::from_library(glam::Mat3::from(self.0.matrix3))
    }

    /// The translation, as stored.
    #[inline]
    #[must_use]
    pub fn translation(&self) -> Vec3 {
        Vec3A(self.0.translation).store()
    }

    /// A point through this transform: `((c₀·x + c₁·y) + c₂·z) + t`.
    #[inline]
    #[must_use]
    pub fn transform_point(&self, point: Vec3A) -> Vec3A {
        Vec3A(self.0.transform_point3a(point.0))
    }

    /// A vector through the linear part only.
    #[inline]
    #[must_use]
    pub fn transform_vector(&self, vector: Vec3A) -> Vec3A {
        Vec3A(self.0.transform_vector3a(vector.0))
    }

    /// The composition `self ∘ rhs`: `rhs` applied first, then `self`.
    #[inline]
    #[must_use]
    pub fn mul_affine(&self, rhs: &Self) -> Self {
        Self(self.0 * rhs.0)
    }

    /// The inverse transform. A transform whose linear part cannot be inverted gives
    /// non-finite values; [`Self::try_inverse`] says so instead.
    ///
    /// Under `deterministic`, computed by the crate's scalar code, each product rounded, then
    /// the sum: the rows of the inverse linear part are the cross products of the columns
    /// `y × z`, `z × x`, `x × y` (as [`Vec3A::cross`]), each scaled by `1 / d`, where
    /// `d = (x₀·r₀ + x₁·r₁) + x₂·r₂` and `r = y × z`; the translation is
    /// `−((c₀·t₀ + c₁·t₁) + c₂·t₂)`, `c` the new columns and `t` the old translation. The
    /// library fuses inside its cross products on some machines and not on others. Without
    /// the option, the library's form.
    #[inline]
    #[must_use]
    pub fn inverse(&self) -> Self {
        if cfg!(feature = "deterministic") {
            self.inverse_in_order()
        } else {
            Self(self.0.inverse())
        }
    }

    /// The inverse in the fixed order of [`Self::inverse`].
    #[inline]
    fn inverse_in_order(&self) -> Self {
        let linear = &self.0.matrix3;
        let x = linear.x_axis.to_array();
        let y = linear.y_axis.to_array();
        let z = linear.z_axis.to_array();
        let rows = [
            packed::cross(y, z),
            packed::cross(z, x),
            packed::cross(x, y),
        ];
        let scale = 1.0 / (x[0] * rows[0][0] + x[1] * rows[0][1] + x[2] * rows[0][2]);
        let rows = rows.map(|row| row.map(|value| value * scale));
        let t = self.0.translation.to_array();
        let moved = rows.map(|row| -(row[0] * t[0] + row[1] * t[1] + row[2] * t[2]));
        let [x_axis, y_axis, z_axis] =
            core::array::from_fn(|c| glam::Vec3A::new(rows[0][c], rows[1][c], rows[2][c]));
        Self(glam::Affine3A {
            matrix3: glam::Mat3A::from_cols(x_axis, y_axis, z_axis),
            translation: glam::Vec3A::from_array(moved),
        })
    }

    /// The inverse transform, or `None` when it is not finite.
    #[inline]
    #[must_use]
    pub fn try_inverse(&self) -> Option<Self> {
        let inverse = self.inverse();
        inverse.0.is_finite().then_some(inverse)
    }

    /// This transform as a 4×4 matrix, its last row `(0, 0, 0, 1)`.
    #[inline]
    #[must_use]
    pub fn to_mat4(self) -> Mat4 {
        Mat4::from_library(glam::Mat4::from(self.0))
    }

    /// The four columns, each splatted by `pack`: the input of a series kernel.
    #[inline(always)]
    pub(crate) fn columns<R: Copy>(&self, pack: impl Fn(f32) -> R) -> Columns<R> {
        let m = &self.0;
        let column = |c: glam::Vec3A| [pack(c.x), pack(c.y), pack(c.z)];
        [
            column(m.matrix3.x_axis),
            column(m.matrix3.y_axis),
            column(m.matrix3.z_axis),
            column(m.translation),
        ]
    }

    /// The transform from its parts, already in the library's form.
    #[inline(always)]
    pub(crate) fn from_library(m: glam::Affine3A) -> Self {
        Self(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_values::{TestValues, near};

    #[test]
    fn scale_rotation_translation_in_that_order() {
        let mut values = TestValues::new(10);
        for _ in 0..1_000 {
            let (s, q) = (values.vec3_in(0.1, 4.0), values.rotation());
            let t = values.vec3_in(-50.0, 50.0);
            let p = values.vec3_in(-10.0, 10.0);
            let m = Affine::from_scale_rotation_translation(s, q, t);
            let want = q.rotate(s * p) + t;
            assert!(near(
                m.transform_point(p.to_aligned()).store(),
                want,
                1.0e-3
            ));
            assert!(near(
                m.transform_vector(p.to_aligned()).store(),
                q.rotate(s * p),
                1.0e-3
            ));
            assert_eq!(m.translation(), t);
            let same = Affine::from_mat3_translation(m.linear(), m.translation());
            assert_eq!(same, m);
        }
    }

    #[test]
    fn inverse_undoes_and_composition_orders() {
        let mut values = TestValues::new(11);
        for _ in 0..1_000 {
            let a = Affine::from_scale_rotation_translation(
                values.vec3_in(0.5, 2.0),
                values.rotation(),
                values.vec3_in(-5.0, 5.0),
            );
            let b = Affine::from_scale_rotation_translation(
                values.vec3_in(0.5, 2.0),
                values.rotation(),
                values.vec3_in(-5.0, 5.0),
            );
            let p = values.vec3_in(-3.0, 3.0).to_aligned();
            let back = a.inverse().transform_point(a.transform_point(p));
            assert!(near(back.store(), p.store(), 1.0e-4));
            let both = a.mul_affine(&b).transform_point(p);
            assert!(near(
                both.store(),
                a.transform_point(b.transform_point(p)).store(),
                1.0e-3
            ));
            assert!(a.try_inverse().is_some());
        }
        let flat = Affine::from_mat3_translation(
            Mat3::from_cols(Vec3::X, Vec3::Y, Vec3::ZERO),
            Vec3::ZERO,
        );
        assert_eq!(flat.try_inverse(), None);
    }

    #[test]
    fn as_a_four_by_four_matrix() {
        let m = Affine::from_cols_array([
            1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0,
        ]);
        assert_eq!(m.to_cols_array()[9..], [10.0, 11.0, 12.0]);
        let m4 = m.to_mat4();
        assert_eq!(m4.w_axis.to_array(), [10.0, 11.0, 12.0, 1.0]);
        assert_eq!(m4.x_axis.w, 0.0);
    }

    #[test]
    fn aligned_vector_operations() {
        let a = Vec3A::new(1.0, 2.0, 3.0);
        let b = Vec3A::splat(2.0);
        assert_eq!(a.dot(b), 12.0);
        assert_eq!((a + b - b).store(), a.store());
        assert_eq!((-a * 2.0).store(), Vec3::new(-2.0, -4.0, -6.0));
        assert_eq!(a.cross(a).store(), Vec3::ZERO);
        assert!((a.normalize().length() - 1.0).abs() < 1.0e-6);
        assert_eq!(a.lerp(b, 0.0).store(), a.store());
        assert_eq!(a.min(b).store(), Vec3::new(1.0, 2.0, 2.0));
        assert_eq!(a.max(b).store(), Vec3::new(2.0, 2.0, 3.0));
        assert_eq!(Vec3A::ZERO.store(), Vec3::ZERO);
    }
}
