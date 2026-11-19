//! Projection matrices.
//!
//! Convention: a right-handed view space, the camera looking along −z with y up; clip space
//! with depth in [0, 1], reversed: 1 at the near plane, 0 at infinity. A reversed depth
//! spreads the precision of a floating-point depth buffer evenly over distance.

use crate::stored::{Mat4, Vec4};
use crate::transcendental;

/// A perspective projection without a far plane, depth reversed.
///
/// `fov_y` is the full vertical field of view in radians, `aspect` the width over the
/// height, `near` the distance of the near plane; all three positive. A point at distance
/// `d` in front of the camera gets the depth `near / d`.
#[inline]
#[must_use]
pub fn perspective_infinite_reverse(fov_y: f32, aspect: f32, near: f32) -> Mat4 {
    let (sine, cosine) = transcendental::sin_cos_f32(fov_y * 0.5);
    let focal = cosine / sine;
    Mat4::from_cols(
        Vec4::new(focal / aspect, 0.0, 0.0, 0.0),
        Vec4::new(0.0, focal, 0.0, 0.0),
        Vec4::new(0.0, 0.0, 0.0, -1.0),
        Vec4::new(0.0, 0.0, near, 0.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The depth a projection gives a point on the axis of view, at `distance`.
    fn depth_at(m: &Mat4, distance: f32) -> f32 {
        let z = -distance;
        let clip_z = m.z_axis.z * z + m.w_axis.z;
        let clip_w = m.z_axis.w * z + m.w_axis.w;
        clip_z / clip_w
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
