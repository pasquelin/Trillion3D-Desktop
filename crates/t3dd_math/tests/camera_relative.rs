//! The one way out to `f32` keeps its precision wherever the camera is in the world
//! (`core.md` §3.16, point 1, T-MON-2).

use t3dd_math::{Mat3, Quat, Vec3, WorldAffine, WorldPosition, camera_relative};

/// One unit in the last place of an `f32` at `distance`.
fn ulp_at(distance: f64) -> f64 {
    let single = distance as f32;
    f64::from(single.next_up() - single)
}

/// A linear part in `f64`, from a scale and a rotation.
fn linear(scale: Vec3, rotation: Quat) -> [f64; 9] {
    Mat3::from_scale_rotation(scale, rotation)
        .to_cols_array()
        .map(f64::from)
}

fn length(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

#[test]
fn camera_relative_error_bounded() {
    // A direction away from the origin that falls on no axis: 0.6² + 0.48² + 0.64² = 1.
    let direction = [0.6, 0.48, 0.64];
    let offsets: [[f64; 3]; 4] = [
        [1.25, 2.5, -3.0],
        [150.375, -40.125, 75.5],
        [-9_000.25, 1_200.5, 4_000.75],
        [0.001, -0.002, 0.003],
    ];
    for kilometres in [10.0, 100.0, 1_000.0, 6_400.0] {
        let from_origin = kilometres * 1_000.0;
        let camera = WorldPosition::from_array(direction.map(|d| d * from_origin));
        for offset in offsets {
            let at = camera.to_array();
            let parent_origin = WorldPosition::from_array([
                at[0] + offset[0],
                at[1] + offset[1],
                at[2] + offset[2],
            ]);
            let parent = WorldAffine::from_parts(
                linear(
                    Vec3::new(1.5, 1.0, 0.75),
                    Quat::from_axis_angle(Vec3::Y, 0.7),
                ),
                parent_origin,
            );
            let child = WorldAffine::from_parts(
                linear(Vec3::ONE, Quat::from_axis_angle(Vec3::X, -0.3)),
                WorldPosition::from_array([0.25, -1.5, 2.0]),
            );
            let world = child.then(&parent);
            let reduced = camera_relative(&world, camera);

            let origin = world.origin().to_array();
            let exact = [origin[0] - at[0], origin[1] - at[1], origin[2] - at[2]];
            let tolerance = ulp_at(length(exact));
            let translation = reduced.translation().to_array();
            for (axis, (single, double)) in translation.into_iter().zip(exact).enumerate() {
                let error = (f64::from(single) - double).abs();
                assert!(
                    error <= tolerance,
                    "{kilometres} km, offset {offset:?}, axis {axis}: \
                     error {error:e} over {tolerance:e}"
                );
            }

            let reduced_linear = reduced.linear().to_cols_array();
            for (single, double) in reduced_linear.iter().zip(world.linear()) {
                assert_eq!(*single, double as f32, "the linear part is rounded once");
            }

            // A point of the object: the error is that of the translation plus that of the
            // local product in `f32`, which does not grow with the distance to the origin.
            let local = [0.5, -0.25, 1.0];
            let point = reduced
                .transform_point(Vec3::from_array(local.map(|v| v as f32)).to_aligned())
                .store()
                .to_array();
            let exact_point = world
                .transform_point(WorldPosition::from_array(local))
                .to_array();
            let exact_point = [
                exact_point[0] - at[0],
                exact_point[1] - at[1],
                exact_point[2] - at[2],
            ];
            let local_reach = 4.0 * f64::from(f32::EPSILON) * 4.0;
            let point_tolerance = ulp_at(length(exact_point)) + local_reach;
            for (axis, (single, double)) in point.into_iter().zip(exact_point).enumerate() {
                let error = (f64::from(single) - double).abs();
                assert!(
                    error <= point_tolerance,
                    "{kilometres} km, offset {offset:?}, point axis {axis}: error {error:e}"
                );
            }
        }
    }
}
