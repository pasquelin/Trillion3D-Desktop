//! The series are the hot loops of the maths: they allocate nothing, since a frame makes no
//! allocation. The
//! allocations of this thread are counted while every series runs once on prepared slices.

use t3dd_base::test_support::allocations_of;
use t3dd_math::{
    Aabb, Affine, Frustum, Plane, Quat, Ray, Sphere, Vec3, WorldAffine, WorldPosition, lanes,
};

/// Enough elements for full packs and a tail in every series.
const COUNT: usize = 37;

#[test]
fn lanes_allocate_nothing() {
    let affine = Affine::from_scale_rotation_translation(
        Vec3::new(1.0, 2.0, 0.5),
        Quat::from_axis_angle(Vec3::Y, 0.4),
        Vec3::new(3.0, -1.0, 2.0),
    );
    let world = WorldAffine::from_parts(
        [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        WorldPosition::from_array([1.0e6, 0.0, -2.0e5]),
    );
    let vectors = [Vec3::new(1.0, -2.0, 3.0); COUNT];
    let rotations = [Quat::from_axis_angle(Vec3::X, 0.3); COUNT];
    let transforms = [affine; COUNT];
    let positions = [WorldPosition::from_array([6.4e6, 1.0, -3.0]); COUNT];
    let boxes = [Aabb::new(Vec3::splat(-1.0), Vec3::splat(1.0)); COUNT];
    let spheres = [Sphere::new(Vec3::new(0.0, 0.0, -5.0), 1.0); COUNT];
    let doubles = [[1.0, 2.0, 2.0]; COUNT];
    let singles = [0.5_f32; COUNT];
    let wide = [0.25_f64; COUNT];
    let frustum = Frustum::from_planes([Plane::new(Vec3::Z, 100.0); 6]);
    let ray = Ray::new(Vec3::new(-5.0, 0.0, 0.0), Vec3::X, f32::INFINITY);
    let camera = WorldPosition::from_array([6.4e6, 0.0, 0.0]);

    let mut out = [Vec3::ZERO; COUNT];
    let mut moved = [WorldPosition::ORIGIN; COUNT];
    let mut moved_boxes = [Aabb::default(); COUNT];
    let mut flags = [false; COUNT];
    let mut unit = [[0.0; 3]; COUNT];
    let mut all_ok = true;
    let mut sums = 0.0;

    let counted = allocations_of!(|| {
        all_ok &= lanes::transform_points(&affine, &vectors, &mut out).is_ok();
        all_ok &= lanes::transform_world_points(&world, &positions, &mut moved).is_ok();
        all_ok &= lanes::rotate_vectors(&rotations, &vectors, &mut out).is_ok();
        all_ok &= lanes::offset_rotated(&positions, &rotations, &vectors, &mut moved).is_ok();
        all_ok &= lanes::transform_boxes(&transforms, &boxes, &mut moved_boxes).is_ok();
        all_ok &= lanes::ray_hits_boxes(&ray, &boxes, &mut flags).is_ok();
        all_ok &= lanes::spheres_in_frustum(&frustum, &spheres, &mut flags).is_ok();
        all_ok &= lanes::normalize(&vectors, &mut out).is_ok();
        all_ok &= lanes::normalize_f64(&doubles, &mut unit).is_ok();
        all_ok &= lanes::relative_to_camera(camera, &positions, &mut out).is_ok();
        sums = f64::from(lanes::sum_f32(&singles)) + lanes::sum_f64(&wide);
    });

    assert!(all_ok, "every series accepts slices of the same length");
    assert!(sums > 0.0);
    assert_eq!(counted, 0, "the series allocated");
}
