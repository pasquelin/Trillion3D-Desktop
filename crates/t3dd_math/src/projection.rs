//! Projection matrices.
//!
//! The one convention of the engine, for every crate, document and command: the world and
//! the view are right-handed, y up, the camera looking along −z; clip space has its depth in
//! [0, 1], reversed: 1 at the near plane, 0 at infinity, which keeps the precision of a
//! floating-point depth buffer far away, where it runs short. The vertical direction of the
//! screen that each graphics interface expects is settled when presenting, never here.

use crate::fixed::HALF;
use crate::stored::{Mat4, Vec4};
use crate::transcendental;

/// Fixed (math): the fourth coordinate of clip space is minus the depth of view space, the
/// distance in front of a camera that looks along −z (the engine's frame).
const CLIP_W_PER_VIEW_Z: f32 = -1.0;

/// A perspective projection without a far plane, depth reversed.
///
/// `fov_y` is the full vertical field of view in radians, `aspect` the width over the
/// height, `near` the distance of the near plane; all three positive, the field below a half
/// turn. A point at distance `d` in front of the camera gets the depth `near / d`.
///
/// Out of that domain (a value zero, negative, not finite or not a number, a field of a half
/// turn or more), the matrix is all zeros: every point projects to zero, its fourth coordinate
/// included, and no triangle has an area, so the camera shows nothing rather than spreading
/// NaN or infinities through what reads the matrix.
#[inline]
#[must_use]
pub fn perspective_infinite_reverse(fov_y: f32, aspect: f32, near: f32) -> Mat4 {
    let (sine, cosine) = transcendental::sin_cos_f32(fov_y * HALF);
    let focal = cosine / sine;
    let across = focal / aspect;
    // Each test is false for NaN.
    let usable = |value: f32| value > 0.0 && value.is_finite();
    // The field itself is tested: past a whole turn, its sine and its cosine are both negative
    // and their quotient looks like one of the domain.
    let field = usable(fov_y) && fov_y < core::f32::consts::PI;
    if !(field && usable(focal) && usable(across) && usable(aspect) && usable(near)) {
        return Mat4::from_cols(Vec4::ZERO, Vec4::ZERO, Vec4::ZERO, Vec4::ZERO);
    }
    Mat4::from_cols(
        Vec4::new(across, 0.0, 0.0, 0.0),
        Vec4::new(0.0, focal, 0.0, 0.0),
        Vec4::new(0.0, 0.0, 0.0, CLIP_W_PER_VIEW_Z),
        Vec4::new(0.0, 0.0, near, 0.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_projection_out_of_its_domain_is_all_zeros_never_nan() {
        let turn_half = core::f32::consts::PI;
        for (fov_y, aspect, near) in [
            (1.2, 0.0, 0.05),
            (1.2, -1.0, 0.05),
            (1.2, f32::NAN, 0.05),
            (1.2, f32::INFINITY, 0.05),
            (0.0, 1.5, 0.05),
            (-1.2, 1.5, 0.05),
            (f32::NAN, 1.5, 0.05),
            (turn_half, 1.5, 0.05),
            (turn_half * 1.5, 1.5, 0.05),
            (turn_half * 2.5, 1.5, 0.05),
            (turn_half * -1.5, 1.5, 0.05),
            (1.0e-40, 1.5, 0.05),
            (1.2, 1.5, 0.0),
            (1.2, 1.5, -0.05),
            (1.2, 1.5, f32::NAN),
            (1.2, 1.5, f32::INFINITY),
        ] {
            let m = perspective_infinite_reverse(fov_y, aspect, near);
            assert!(
                m.to_cols_array().iter().all(|term| *term == 0.0),
                "{fov_y} {aspect} {near}: {m:?}"
            );
        }
        // In the domain, nothing changes.
        assert!(
            perspective_infinite_reverse(1.2, 16.0 / 9.0, 0.05)
                .to_cols_array()
                .iter()
                .all(|term| term.is_finite())
        );
    }

    /// A point of view space through a projection, divided by its fourth coordinate.
    fn project(m: &Mat4, p: [f32; 3]) -> [f32; 3] {
        let c = m.to_cols_array();
        let row = |r: usize| c[r] * p[0] + c[4 + r] * p[1] + c[8 + r] * p[2] + c[12 + r];
        let w = row(3);
        [row(0) / w, row(1) / w, row(2) / w]
    }

    /// The depth a projection gives a point on the axis of view, at `distance`.
    fn depth_at(m: &Mat4, distance: f32) -> f32 {
        project(m, [0.0, 0.0, -distance])[2]
    }

    #[test]
    fn projection_convention_holds() {
        let near = 0.1;
        let m = perspective_infinite_reverse(1.0, 1.5, near);
        // In front of the camera is −z: the near plane at depth 1, far away towards 0.
        assert_eq!(depth_at(&m, near), 1.0);
        assert!(depth_at(&m, 1.0e7) > 0.0);
        assert!(depth_at(&m, 1.0e7) < 1.0e-7);
        // +y stays up and +x to the right, in front of the camera.
        let up = project(&m, [0.0, 1.0, -5.0]);
        let right = project(&m, [1.0, 0.0, -5.0]);
        assert!(up[1] > 0.0 && up[0] == 0.0);
        assert!(right[0] > 0.0 && right[1] == 0.0);
    }

    #[test]
    fn near_plane_is_one_and_far_away_tends_to_zero() {
        let m = perspective_infinite_reverse(core::f32::consts::FRAC_PI_2, 16.0 / 9.0, 0.1);
        assert_eq!(depth_at(&m, 0.1), 1.0);
        assert!(depth_at(&m, 1.0e6) < 1.0e-6);
        assert!(depth_at(&m, 1.0) > depth_at(&m, 2.0));
    }

    #[test]
    fn a_right_angle_field_of_view_has_a_unit_focal_length() {
        let m = perspective_infinite_reverse(core::f32::consts::FRAC_PI_2, 2.0, 0.1);
        assert!((m.y_axis.y - 1.0).abs() < 1.0e-6);
        assert!((m.x_axis.x - 0.5).abs() < 1.0e-6);
    }
}
