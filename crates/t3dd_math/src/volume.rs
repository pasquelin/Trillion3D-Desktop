//! Bounding volumes, planes, frustums and rays, with their intersection tests.

use wide::f32x4;

use crate::aligned::Affine;
use crate::fixed::{AXES, FRUSTUM_PLANES, HALF, SPHERE_TERMS};
use crate::packed::{self, PlaneRow};
use crate::stored::Vec3;

/// A box aligned on the axes, by its two corners. 24 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Aabb {
    /// The corner with the smallest value on each axis.
    pub min: Vec3,
    /// The corner with the largest value on each axis.
    pub max: Vec3,
}

impl Aabb {
    /// A box from its two corners.
    #[inline]
    #[must_use]
    pub const fn new(min: Vec3, max: Vec3) -> Self {
        Self { min, max }
    }

    /// A box from its centre and its half extent on each axis.
    #[inline]
    #[must_use]
    pub fn from_center_half_extent(center: Vec3, half_extent: Vec3) -> Self {
        Self::new(center - half_extent, center + half_extent)
    }

    /// The centre.
    #[inline]
    #[must_use]
    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * HALF
    }

    /// The half extent on each axis.
    #[inline]
    #[must_use]
    pub fn half_extent(&self) -> Vec3 {
        (self.max - self.min) * HALF
    }

    /// Whether `point` is inside the box or on its boundary.
    #[inline]
    #[must_use]
    pub fn contains_point(&self, point: Vec3) -> bool {
        (self.min.x..=self.max.x).contains(&point.x)
            && (self.min.y..=self.max.y).contains(&point.y)
            && (self.min.z..=self.max.z).contains(&point.z)
    }

    /// Whether the two boxes share at least one point.
    #[inline]
    #[must_use]
    pub fn intersects(&self, other: &Aabb) -> bool {
        self.min.x <= other.max.x
            && self.max.x >= other.min.x
            && self.min.y <= other.max.y
            && self.max.y >= other.min.y
            && self.min.z <= other.max.z
            && self.max.z >= other.min.z
    }

    /// The smallest box that holds both.
    #[inline]
    #[must_use]
    pub fn union(&self, other: &Aabb) -> Aabb {
        Aabb::new(self.min.min(other.min), self.max.max(other.max))
    }

    /// A box aligned on the axes that holds this box moved by `transform`, computed from its
    /// corners: on each axis, each column of the transform contributes the smaller (low
    /// corner) or the larger (high corner) of its products with the two bounds, added in the
    /// order of [`Affine::transform_point`]. Rounding keeps order, so the box returned holds
    /// every corner of this box as the transform moves it, and a culling test never drops an
    /// object that touches its edge.
    ///
    /// The bounds must be finite (a zero of the transform times an infinite bound has no
    /// value); for finite bounds the identity gives this box back. An empty box (a low bound
    /// above the high one on some axis, like the seed `+MAX`/`−MAX` of a union) stays empty:
    /// it is returned as it is.
    ///
    /// The three axes of the result go in the lanes of one pack, column after column. The
    /// series form is [`lanes::transform_boxes`](crate::lanes::transform_boxes), which gives
    /// the same bits.
    #[inline]
    #[must_use]
    pub fn transformed(&self, transform: &Affine) -> Aabb {
        if self.is_empty() {
            return *self;
        }
        let m = transform.columns(|v| v);
        let rows = |c: [f32; AXES]| f32x4::new([c[0], c[1], c[2], 0.0]);
        let (low, high) = packed::box_axis(
            [rows(m[0]), rows(m[1]), rows(m[2])],
            rows(m[3]),
            self.min.to_array().map(f32x4::splat),
            self.max.to_array().map(f32x4::splat),
        );
        let (low, high) = (low.to_array(), high.to_array());
        Aabb::new(
            Vec3::new(low[0], low[1], low[2]),
            Vec3::new(high[0], high[1], high[2]),
        )
    }

    /// Whether the box is empty: its low bound above its high one on some axis.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.min.x > self.max.x || self.min.y > self.max.y || self.min.z > self.max.z
    }
}

/// A sphere by its centre and its radius. 16 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sphere {
    /// The centre.
    pub center: Vec3,
    /// The radius, not negative.
    pub radius: f32,
}

impl Sphere {
    /// A sphere from its centre and its radius.
    #[inline]
    #[must_use]
    pub const fn new(center: Vec3, radius: f32) -> Self {
        Self { center, radius }
    }

    #[inline(always)]
    pub(crate) fn row(&self) -> [f32; SPHERE_TERMS] {
        [self.center.x, self.center.y, self.center.z, self.radius]
    }
}

/// A plane by its unit normal and its offset: a point `p` lies on the plane when
/// `normal · p + offset` is zero, and on its inner side when that value is positive.
/// 16 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Plane {
    /// The unit normal, pointing to the inner side.
    pub normal: Vec3,
    /// The signed distance of the origin to the plane.
    pub offset: f32,
}

impl Plane {
    /// A plane from its unit normal and its offset.
    #[inline]
    #[must_use]
    pub const fn new(normal: Vec3, offset: f32) -> Self {
        Self { normal, offset }
    }

    /// The signed distance of `point` to the plane: positive on the inner side.
    #[inline]
    #[must_use]
    pub fn signed_distance(&self, point: Vec3) -> f32 {
        self.normal.dot(point) + self.offset
    }

    #[inline(always)]
    pub(crate) fn row(&self) -> PlaneRow<f32> {
        [self.normal.x, self.normal.y, self.normal.z, self.offset]
    }
}

/// A view volume by its six planes, their normals pointing inwards. 96 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frustum {
    /// The six planes, normals inwards. Their order does not change a test's result.
    pub planes: [Plane; FRUSTUM_PLANES],
}

impl Frustum {
    /// A frustum from its six planes, normals inwards.
    #[inline]
    #[must_use]
    pub const fn from_planes(planes: [Plane; FRUSTUM_PLANES]) -> Self {
        Self { planes }
    }

    /// The least signed distance of the sphere's surface to the six planes: for each plane,
    /// `((nx·cx + ny·cy) + nz·cz) + offset + radius`, summed in that order, in scalar code;
    /// then the least of the six. Not negative when the sphere reaches the inner side of
    /// every plane.
    ///
    /// The series form is [`lanes::spheres_in_frustum`](crate::lanes::spheres_in_frustum),
    /// which takes the same decisions.
    #[inline]
    #[must_use]
    pub fn sphere_margin(&self, sphere: &Sphere) -> f32 {
        packed::sphere_margin(&self.rows(), sphere.row())
    }

    /// Whether the sphere reaches the inside of the frustum: its margin is not negative.
    /// A sphere outside near a corner may still pass; the test never rejects a visible one.
    #[inline]
    #[must_use]
    pub fn contains_sphere(&self, sphere: &Sphere) -> bool {
        self.sphere_margin(sphere) >= 0.0
    }

    #[inline(always)]
    pub(crate) fn rows(&self) -> [PlaneRow<f32>; FRUSTUM_PLANES] {
        self.planes.map(|plane| plane.row())
    }
}

/// A ray: an origin, a direction and a length, with the inverse of its direction kept for
/// the slab tests. 40 bytes.
///
/// The points of the ray are `origin + direction·t` for `t` from 0 to `length`; the
/// direction need not be of unit length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    origin: Vec3,
    direction: Vec3,
    inverse_direction: Vec3,
    length: f32,
}

impl Ray {
    /// A ray from its origin, its direction and its length, in units of `direction`;
    /// `f32::INFINITY` for a ray without end. The direction must be finite; a zero axis is
    /// allowed and means the ray runs parallel to that axis.
    ///
    /// A ray that cannot be followed (an origin or a length not a number, a direction not
    /// finite) holds no point: its length is `f32::NEG_INFINITY`, and it meets no box.
    #[inline]
    #[must_use]
    pub fn new(origin: Vec3, direction: Vec3, length: f32) -> Self {
        let followed = !origin.to_array().iter().any(|axis| axis.is_nan())
            && direction.is_finite()
            && !length.is_nan();
        Self {
            origin,
            direction,
            inverse_direction: Vec3::new(1.0 / direction.x, 1.0 / direction.y, 1.0 / direction.z),
            length: if followed { length } else { f32::NEG_INFINITY },
        }
    }

    /// The origin.
    #[inline]
    #[must_use]
    pub fn origin(&self) -> Vec3 {
        self.origin
    }

    /// The direction.
    #[inline]
    #[must_use]
    pub fn direction(&self) -> Vec3 {
        self.direction
    }

    /// The length, in units of the direction.
    #[inline]
    #[must_use]
    pub fn length(&self) -> f32 {
        self.length
    }

    /// The inverse of the direction, axis by axis.
    #[inline(always)]
    pub(crate) fn inverse_direction(&self) -> Vec3 {
        self.inverse_direction
    }

    /// Whether the ray meets the box, boundary included, by the slab method in scalar code,
    /// one axis after the other: on each axis, the distances to the two faces through the
    /// inverse of the direction; the ray enters the box at the latest of the smaller of each
    /// pair (not before 0) and leaves it at the earliest of the larger (not after its length);
    /// it meets the box when it enters no later than it leaves.
    ///
    /// An axis the ray runs parallel to (an infinite inverse) is tested apart: the ray meets
    /// the box only if its origin lies within the box's extent on that axis.
    ///
    /// The box must be ordered, `min ≤ max` on each axis; an inverted box gives no meaningful
    /// answer.
    ///
    /// The series form is [`lanes::ray_hits_boxes`](crate::lanes::ray_hits_boxes), which
    /// takes the same decisions.
    #[inline]
    #[must_use]
    pub fn hits_aabb(&self, aabb: &Aabb) -> bool {
        self.enters_aabb(aabb).is_some()
    }

    /// Where the ray enters `aabb`, in units of its direction from its origin (0 when it starts
    /// inside): none when it does not meet it, as [`Self::hits_aabb`] decides.
    #[inline]
    #[must_use]
    pub fn enters_aabb(&self, aabb: &Aabb) -> Option<f32> {
        let axes = self
            .origin
            .to_array()
            .into_iter()
            .zip(self.inverse_direction.to_array())
            .zip(aabb.min.to_array())
            .zip(aabb.max.to_array());
        let mut t_enter = 0.0_f32;
        let mut t_leave = self.length;
        for (((o, inv), low), high) in axes {
            if inv.is_infinite() {
                if !(low..=high).contains(&o) {
                    return None;
                }
            } else {
                let t_low_face = (low - o) * inv;
                let t_high_face = (high - o) * inv;
                t_enter = t_enter.max(t_low_face.min(t_high_face));
                t_leave = t_leave.min(t_low_face.max(t_high_face));
            }
        }
        (t_enter <= t_leave).then_some(t_enter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stored::Quat;
    use crate::test_values::{TestValues, near};

    const UNIT_BOX: Aabb = Aabb::new(Vec3::splat(-1.0), Vec3::splat(1.0));

    /// The cube from −`half` to `half` on each axis, as a frustum.
    fn cube(half: f32) -> Frustum {
        Frustum::from_planes([
            Plane::new(Vec3::X, half),
            Plane::new(-Vec3::X, half),
            Plane::new(Vec3::Y, half),
            Plane::new(-Vec3::Y, half),
            Plane::new(Vec3::Z, half),
            Plane::new(-Vec3::Z, half),
        ])
    }

    #[test]
    fn a_ray_that_cannot_be_followed_meets_no_box() -> Result<(), crate::lanes::SeriesLengthError> {
        let boxes = [
            UNIT_BOX,
            Aabb::new(Vec3::splat(-1.0e30), Vec3::splat(1.0e30)),
        ];
        let nan = f32::NAN;
        for ray in [
            Ray::new(Vec3::new(nan, 0.0, 0.0), Vec3::X, f32::INFINITY),
            Ray::new(Vec3::ZERO, Vec3::new(nan, 1.0, 0.0), f32::INFINITY),
            Ray::new(
                Vec3::ZERO,
                Vec3::new(f32::INFINITY, 0.0, 0.0),
                f32::INFINITY,
            ),
            Ray::new(Vec3::ZERO, Vec3::X, nan),
        ] {
            assert!(boxes.iter().all(|aabb| !ray.hits_aabb(aabb)), "{ray:?}");
            let mut hits = [true; 2];
            crate::lanes::ray_hits_boxes(&ray, &boxes, &mut hits)?;
            assert_eq!(hits, [false; 2], "{ray:?}");
        }
        Ok(())
    }

    #[test]
    fn rays_through_misses_and_short() {
        let towards = Ray::new(Vec3::new(-5.0, 0.2, 0.3), Vec3::X, f32::INFINITY);
        assert!(towards.hits_aabb(&UNIT_BOX));
        let away = Ray::new(Vec3::new(-5.0, 0.2, 0.3), -Vec3::X, f32::INFINITY);
        assert!(!away.hits_aabb(&UNIT_BOX));
        let short = Ray::new(Vec3::new(-5.0, 0.2, 0.3), Vec3::X, 3.0);
        assert!(!short.hits_aabb(&UNIT_BOX));
        let inside = Ray::new(Vec3::ZERO, Vec3::new(0.3, -0.4, 0.5), 0.1);
        assert!(inside.hits_aabb(&UNIT_BOX));
    }

    #[test]
    fn a_ray_parallel_to_an_axis_is_tested_on_that_axis_apart() {
        // On the boundary of the box on y, parallel to it: 0 × ∞ must not turn into a miss.
        let grazing = Ray::new(Vec3::new(-5.0, 1.0, 0.0), Vec3::X, f32::INFINITY);
        assert!(grazing.hits_aabb(&UNIT_BOX));
        let beside = Ray::new(Vec3::new(-5.0, 1.5, 0.0), Vec3::X, f32::INFINITY);
        assert!(!beside.hits_aabb(&UNIT_BOX));
        let negative_zero = Ray::new(Vec3::new(-5.0, -1.0, 0.0), Vec3::new(1.0, -0.0, 0.0), 10.0);
        assert!(negative_zero.hits_aabb(&UNIT_BOX));
        assert_eq!(grazing.direction(), Vec3::X);
        assert_eq!(grazing.origin(), Vec3::new(-5.0, 1.0, 0.0));
        assert_eq!(grazing.length(), f32::INFINITY);
    }

    #[test]
    fn spheres_against_a_cube() {
        let frustum = cube(10.0);
        assert!(frustum.contains_sphere(&Sphere::new(Vec3::ZERO, 1.0)));
        assert!(frustum.contains_sphere(&Sphere::new(Vec3::new(10.5, 0.0, 0.0), 1.0)));
        assert!(!frustum.contains_sphere(&Sphere::new(Vec3::new(12.0, 0.0, 0.0), 1.0)));
        assert_eq!(frustum.sphere_margin(&Sphere::new(Vec3::ZERO, 1.0)), 11.0);
        assert_eq!(
            Plane::new(Vec3::X, 10.0).signed_distance(Vec3::new(-4.0, 7.0, 7.0)),
            6.0
        );
    }

    #[test]
    fn a_box_turned_by_an_eighth_grows_by_root_two() {
        let turn = Quat::from_axis_angle(Vec3::Z, core::f32::consts::FRAC_PI_4);
        let m = Affine::from_scale_rotation_translation(Vec3::ONE, turn, Vec3::new(5.0, 0.0, 0.0));
        let moved = UNIT_BOX.transformed(&m);
        let r = core::f32::consts::SQRT_2;
        assert!(near(moved.min, Vec3::new(5.0 - r, -r, -1.0), 1.0e-5));
        assert!(near(moved.max, Vec3::new(5.0 + r, r, 1.0), 1.0e-5));
    }

    /// The eight corners of a box.
    fn corners(b: &Aabb) -> [Vec3; 8] {
        core::array::from_fn(|i| {
            let pick = |bit: usize, low: f32, high: f32| if (i & bit) == 0 { low } else { high };
            Vec3::new(
                pick(1, b.min.x, b.max.x),
                pick(2, b.min.y, b.max.y),
                pick(4, b.min.z, b.max.z),
            )
        })
    }

    #[test]
    fn a_transformed_box_holds_every_moved_corner() {
        // Through the identity the box comes back whole: with a centre and a half extent
        // rounded apart, this one came back with its low corner above the original.
        let tight = Aabb::new(
            Vec3::splat(1.0 + f32::EPSILON),
            Vec3::splat(1.0 + 2.0 * f32::EPSILON),
        );
        assert_eq!(tight.transformed(&Affine::IDENTITY), tight);

        let mut values = TestValues::new(40);
        for _ in 0..10_000 {
            let transform = Affine::from_scale_rotation_translation(
                values.vec3_in(0.01, 100.0),
                values.rotation(),
                values.vec3_in(-1.0e4, 1.0e4),
            );
            let centre = values.vec3_in(-1.0e3, 1.0e3);
            let b = Aabb::from_center_half_extent(centre, values.vec3_in(0.0, 10.0));
            let moved = b.transformed(&transform);
            for corner in corners(&b) {
                let point = transform.transform_point(corner.to_aligned()).store();
                assert!(moved.contains_point(point), "{point:?} outside {moved:?}");
            }
        }
    }

    #[test]
    fn an_empty_box_stays_empty() {
        let seed = Aabb::new(Vec3::splat(f32::MAX), Vec3::splat(-f32::MAX));
        let turn = Affine::from_scale_rotation_translation(
            Vec3::ONE,
            Quat::from_axis_angle(Vec3::new(0.6, 0.0, 0.8), 0.9),
            Vec3::new(3.0, -2.0, 1.0),
        );
        assert!(seed.is_empty());
        assert_eq!(seed.transformed(&turn), seed);
        let inverted = Aabb::new(Vec3::ONE, Vec3::ZERO);
        assert_eq!(inverted.transformed(&Affine::IDENTITY), inverted);
        // One axis inverted is enough.
        let flat = Aabb::new(Vec3::new(0.0, 1.0, 0.0), Vec3::new(1.0, 0.0, 1.0));
        assert!(flat.transformed(&turn).is_empty());
        assert!(!UNIT_BOX.is_empty());
    }

    #[test]
    fn box_relations() {
        let b = Aabb::from_center_half_extent(Vec3::new(2.0, 0.0, 0.0), Vec3::ONE);
        assert_eq!(b.center(), Vec3::new(2.0, 0.0, 0.0));
        assert_eq!(b.half_extent(), Vec3::ONE);
        assert!(b.contains_point(Vec3::new(1.0, 1.0, -1.0)));
        assert!(!b.contains_point(Vec3::ZERO));
        assert!(b.intersects(&UNIT_BOX));
        assert!(!b.intersects(&Aabb::new(Vec3::splat(5.0), Vec3::splat(6.0))));
        assert_eq!(
            b.union(&UNIT_BOX),
            Aabb::new(Vec3::splat(-1.0), Vec3::new(3.0, 1.0, 1.0))
        );
    }
}
