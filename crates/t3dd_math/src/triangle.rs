//! The normal and the area of a triangle, by its corners `a`, `b`, `c`: its normal is
//! `(b − a) × (c − a)`, the front face the one from which the corners turn counter-clockwise.

use crate::double::{self, Double3};
use crate::fixed::{HALF, TRIANGLE_CORNERS};
use crate::stored::Vec3;

/// The unit normal of a triangle and its area, in single precision; a triangle of no area (or one
/// whose cross product passes the floats) has the zero vector for normal.
#[inline]
#[must_use]
pub fn unit_normal_and_area(corners: [Vec3; TRIANGLE_CORNERS]) -> (Vec3, f32) {
    let [a, b, c] = corners;
    let normal = (b - a).cross(c - a);
    let length = normal.length();
    // A normalisation that refuses a length of zero or past the floats, its root taken once.
    let inverse = length.recip();
    let unit = if inverse.is_finite() && inverse > 0.0 {
        normal * inverse
    } else {
        Vec3::default()
    };
    (unit, length * HALF)
}

/// The unit normal of a triangle in double precision, if it has an area.
#[inline]
#[must_use]
pub fn unit_normal_double(corners: [Double3; TRIANGLE_CORNERS]) -> Option<Double3> {
    let [a, b, c] = corners;
    let normal = double::cross(double::difference(b, a), double::difference(c, a));
    let length = double::length(normal);
    (length > 0.0).then(|| normal.map(|part| part / length))
}

#[cfg(test)]
mod tests {
    use super::{unit_normal_and_area, unit_normal_double};
    use crate::Vec3;

    /// A counter-clockwise triangle in the plane `z = 0` faces `+z`; one of no area has none.
    #[test]
    fn triangle_normal_and_area_hold() {
        let corners = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(0.0, 3.0, 0.0),
        ];
        let (normal, area) = unit_normal_and_area(corners);
        assert_eq!((normal, area), (Vec3::new(0.0, 0.0, 1.0), 3.0));
        let flat = [Vec3::new(1.0, 1.0, 1.0); 3];
        assert_eq!(unit_normal_and_area(flat), (Vec3::default(), 0.0));
        let corners_double = [[0.0, 0.0, 0.0], [0.0, 2.0, 0.0], [2.0, 0.0, 0.0]];
        assert_eq!(unit_normal_double(corners_double), Some([0.0, 0.0, -1.0]));
        assert_eq!(unit_normal_double([[1.0; 3]; 3]), None);
    }
}
