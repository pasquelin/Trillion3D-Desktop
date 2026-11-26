//! Positions and transforms of the world, in double, and the one way out to `f32`.

use crate::aligned::Affine;
use crate::fixed::{AXES, MAT3_TERMS};
use crate::packed;
use crate::stored::{Mat3, Quat, Vec3};

/// An absolute position of the world: three `f64`, no moving origin. 24 bytes.
///
/// Its fields are private: the only ways out to `f32` are relative to a camera,
/// [`Self::relative_to`] and [`camera_relative`], and their series in
/// [`lanes`](crate::lanes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorldPosition([f64; AXES]);

impl WorldPosition {
    /// Fixed (math): the origin of the world.
    pub const ORIGIN: Self = Self([0.0; AXES]);

    /// A position from `[x, y, z]`, in metres.
    #[inline]
    #[must_use]
    pub const fn from_array(xyz: [f64; AXES]) -> Self {
        Self(xyz)
    }

    /// `[x, y, z]`, in metres.
    #[inline]
    #[must_use]
    pub const fn to_array(self) -> [f64; AXES] {
        self.0
    }

    /// This position relative to `origin` (a camera), in `f32`: the difference in `f64`,
    /// then each axis rounded once to `f32`.
    #[inline]
    #[must_use]
    pub fn relative_to(self, origin: WorldPosition) -> Vec3 {
        let d = glam::DVec3::from_array(self.0) - glam::DVec3::from_array(origin.0);
        Vec3::from_array(d.as_vec3().to_array())
    }

    /// This position moved by `local` turned by `rotation`, in `f64`: the rotation of
    /// [`Quat::rotate`], computed in double, then added to the position.
    ///
    /// The series form is [`lanes::offset_rotated`](crate::lanes::offset_rotated), which
    /// gives the same bits.
    #[inline]
    #[must_use]
    pub fn offset_rotated(self, rotation: Quat, local: Vec3) -> WorldPosition {
        let turned = packed::rotate(
            rotation.to_array().map(f64::from),
            local.to_array().map(f64::from),
        );
        Self(packed::sum(self.0, turned))
    }

    /// This position moved by `local` through `linear` (rotation, scale and shear), in
    /// `f64`: the matrix widened to double, nine products, then added to the position.
    #[inline]
    #[must_use]
    pub fn offset_linear(self, linear: Mat3, local: Vec3) -> WorldPosition {
        let column = |c: Vec3| c.to_array().map(f64::from);
        let columns = [
            column(linear.x_axis),
            column(linear.y_axis),
            column(linear.z_axis),
            self.0,
        ];
        Self(packed::affine_point(&columns, column(local)))
    }
}

/// An affine transform of the world, in double: a 3×3 linear part in `f64` and an origin
/// that is a [`WorldPosition`]. It composes in `f64`; it reaches `f32` only through
/// [`camera_relative`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldAffine {
    linear: glam::DMat3,
    origin: WorldPosition,
}

impl Default for WorldAffine {
    #[inline]
    fn default() -> Self {
        Self {
            linear: glam::DMat3::IDENTITY,
            origin: WorldPosition::ORIGIN,
        }
    }
}

impl WorldAffine {
    /// A transform from its linear part (nine values, column after column) and its origin,
    /// the image of the zero point.
    #[inline]
    #[must_use]
    pub fn from_parts(linear: [f64; MAT3_TERMS], origin: WorldPosition) -> Self {
        Self {
            linear: glam::DMat3::from_cols_array(&linear),
            origin,
        }
    }

    /// The linear part: nine values, column after column.
    #[inline]
    #[must_use]
    pub fn linear(&self) -> [f64; MAT3_TERMS] {
        self.linear.to_cols_array()
    }

    /// The origin: the image of the zero point.
    #[inline]
    #[must_use]
    pub fn origin(&self) -> WorldPosition {
        self.origin
    }

    /// The transform that applies `self`, then `next`: `next ∘ self`, in `f64`.
    ///
    /// The linear part is `next.linear · self.linear`; the origin is `self`'s origin through
    /// `next`. For a child placed under a parent: `child_local.then(&parent_world)`.
    #[inline]
    #[must_use]
    pub fn then(&self, next: &WorldAffine) -> WorldAffine {
        WorldAffine {
            linear: next.linear * self.linear,
            origin: next.transform_point(self.origin),
        }
    }

    /// A point through this transform, in `f64`: `((c₀·x + c₁·y) + c₂·z) + origin`.
    #[inline]
    #[must_use]
    pub fn transform_point(&self, point: WorldPosition) -> WorldPosition {
        let moved = self.linear * glam::DVec3::from_array(point.0);
        WorldPosition(packed::sum(moved.to_array(), self.origin.0))
    }

    /// The four columns: the input of a series kernel.
    #[inline(always)]
    pub(crate) fn columns<R: Copy>(&self, pack: impl Fn(f64) -> R) -> packed::Columns<R> {
        let column = |c: glam::DVec3| [pack(c.x), pack(c.y), pack(c.z)];
        [
            column(self.linear.x_axis),
            column(self.linear.y_axis),
            column(self.linear.z_axis),
            self.origin.0.map(&pack),
        ]
    }
}

/// The one way out from the transforms of the world to `f32`: `world` relative to
/// `camera`.
///
/// The linear part is rounded once to `f32`; the translation is the origin minus the camera
/// in `f64`, then rounded once to `f32`. The error of the translation is half a unit in the
/// last place of an `f32` of the distance to the camera, plus the rounding of one `f64`
/// subtraction, wherever the camera is in the world.
#[inline]
#[must_use]
pub fn camera_relative(world: &WorldAffine, camera: WorldPosition) -> Affine {
    let translation = world.origin.relative_to(camera);
    Affine::from_library(glam::Affine3A::from_mat3_translation(
        world.linear.as_mat3(),
        translation.to_library(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_values::{TestValues, near};

    fn position(values: &mut TestValues, reach: f64) -> WorldPosition {
        WorldPosition::from_array([
            values.f64_in(-reach, reach),
            values.f64_in(-reach, reach),
            values.f64_in(-reach, reach),
        ])
    }

    #[test]
    fn relative_position_is_the_difference_rounded_once() {
        let camera = WorldPosition::from_array([6.4e6, -1.0e5, 3.0e3]);
        let p = WorldPosition::from_array([6.4e6 + 1.25, -1.0e5 - 0.5, 3.0e3 + 2.0]);
        assert_eq!(p.relative_to(camera), Vec3::new(1.25, -0.5, 2.0));
        assert_eq!(p.relative_to(p), Vec3::ZERO);
    }

    #[test]
    fn offsets_in_double_follow_the_single_precision_methods() {
        let mut values = TestValues::new(20);
        for _ in 0..1_000 {
            let start = position(&mut values, 1.0e7);
            let (q, local) = (values.rotation(), values.vec3_in(-100.0, 100.0));
            let moved = start.offset_rotated(q, local).relative_to(start);
            assert!(near(moved, q.rotate(local), 1.0e-4));
            let linear = Mat3::from_scale_rotation(values.vec3_in(0.5, 2.0), q);
            let placed = start.offset_linear(linear, local).relative_to(start);
            assert!(near(placed, linear.mul_vec3(local), 1.0e-3));
        }
    }

    #[test]
    fn then_applies_self_first() {
        let mut values = TestValues::new(21);
        for _ in 0..1_000 {
            let linear = |values: &mut TestValues| -> [f64; 9] {
                let m = Mat3::from_scale_rotation(values.vec3_in(0.5, 2.0), values.rotation());
                m.to_cols_array().map(f64::from)
            };
            let a = WorldAffine::from_parts(linear(&mut values), position(&mut values, 1.0e3));
            let b = WorldAffine::from_parts(linear(&mut values), position(&mut values, 1.0e6));
            let p = position(&mut values, 10.0);
            let both = a.then(&b).transform_point(p).to_array();
            let one_by_one = b.transform_point(a.transform_point(p)).to_array();
            for (x, y) in both.into_iter().zip(one_by_one) {
                assert!((x - y).abs() <= 1.0e-8 * y.abs().max(1.0));
            }
        }
        let identity = WorldAffine::default();
        assert_eq!(identity.origin(), WorldPosition::ORIGIN);
        assert_eq!(
            identity.linear(),
            [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]
        );
    }
}
