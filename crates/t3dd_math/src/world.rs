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

    /// The straight mix `self + (other − self)·t`, axis by axis, in `f64` from end to end:
    /// `self` at 0, `other` at 1 (to the rounding of the difference), and as exact far from the
    /// origin as near it.
    #[inline]
    #[must_use]
    pub fn lerp(self, other: WorldPosition, t: f64) -> WorldPosition {
        let [a, b, c] = self.0;
        let [x, y, z] = other.0;
        Self([a + (x - a) * t, b + (y - b) * t, c + (z - c) * t])
    }

    /// The square of the distance to `other`, in square metres, in `f64`: the differences first,
    /// then their squares summed in order, `(dx² + dy²) + dz²`.
    #[inline]
    #[must_use]
    pub fn distance_squared(self, other: WorldPosition) -> f64 {
        let [dx, dy, dz] = [
            self.0[0] - other.0[0],
            self.0[1] - other.0[1],
            self.0[2] - other.0[2],
        ];
        dx * dx + dy * dy + dz * dz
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
    fn world_lerp_keeps_far_positions_exact() {
        // Ten thousand kilometres out, steps of a quarter of a millimetre: every value below
        // is held exactly by an `f64`, so the mix must give it to the bit.
        let far = 1.0e7;
        let from = WorldPosition::from_array([far + 0.25, -far, 3.0 * far]);
        let to = WorldPosition::from_array([far + 1.75, -far + 0.5, 3.0 * far - 1.0]);
        assert_eq!(from.lerp(to, 0.0), from);
        assert_eq!(from.lerp(to, 1.0), to);
        assert_eq!(
            from.lerp(to, 0.5).to_array(),
            [far + 1.0, -far + 0.25, 3.0 * far - 0.5]
        );
        assert_eq!(
            from.lerp(to, 0.25).to_array(),
            [far + 0.625, -far + 0.125, 3.0 * far - 0.25]
        );
        // Past the ends, the same line.
        assert_eq!(from.lerp(to, 2.0).to_array()[0], far + 3.25);
    }

    #[test]
    fn world_distance_squared_is_exact_far_from_the_origin() {
        let far = 1.0e7;
        // Differences of 2.5, 6 and 0 metres from positions an `f32` cannot hold (its step is
        // a metre out there): 42.25 square metres, exactly.
        let a = WorldPosition::from_array([far + 0.25, -far, far * 0.5 + 0.125]);
        let b = WorldPosition::from_array([far + 2.75, -far + 6.0, far * 0.5 + 0.125]);
        assert_eq!(a.distance_squared(b), 42.25);
        assert_eq!(b.distance_squared(a), 42.25);
        assert_eq!(a.distance_squared(a), 0.0);
        // A quarter of a millimetre is seen, ten thousand kilometres out.
        let near = WorldPosition::from_array([far + 0.250_25, -far, far * 0.5 + 0.125]);
        assert!(a.distance_squared(near) > 0.0);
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
