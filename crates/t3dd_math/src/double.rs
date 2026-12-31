//! Points and directions of three floats of 64 bits, as arrays: the few operations the engine
//! takes in double precision outside the positions of the world (bounds and codes computed
//! while a mesh is built, the polar decomposition of a matrix), each written once.
//!
//! The sums run in a fixed order, `x` then `y` then `z`, products rounded before they are
//! added: the same bits on every architecture.

use crate::fixed::{AXES, HALF_WIDE};
use crate::packed;

/// A point or a direction of space: three floats of 64 bits.
pub type Double3 = [f64; AXES];

/// The dot product, summed in order.
#[inline]
#[must_use]
pub fn dot(a: Double3, b: Double3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// `a − b`.
#[inline]
#[must_use]
pub fn difference(a: Double3, b: Double3) -> Double3 {
    packed::difference(a, b)
}

/// The cross product `a × b`.
#[inline]
#[must_use]
pub fn cross(a: Double3, b: Double3) -> Double3 {
    packed::cross(a, b)
}

/// `a` scaled by `s`.
#[inline]
#[must_use]
pub fn scaled(a: Double3, s: f64) -> Double3 {
    a.map(|part| part * s)
}

/// The point halfway between `a` and `b`.
#[inline]
#[must_use]
pub fn midpoint(a: Double3, b: Double3) -> Double3 {
    core::array::from_fn(|axis| (a[axis] + b[axis]) * HALF_WIDE)
}

/// The point at `t` of the way from `a` to `b`: `a + (b − a) × t`.
#[inline]
#[must_use]
pub fn lerp(a: Double3, b: Double3, t: f64) -> Double3 {
    core::array::from_fn(|axis| a[axis] + (b[axis] - a[axis]) * t)
}

/// The length of `a`.
#[inline]
#[must_use]
pub fn length(a: Double3) -> f64 {
    dot(a, a).sqrt()
}

/// The distance between two points.
#[inline]
#[must_use]
pub fn distance(a: Double3, b: Double3) -> f64 {
    length(difference(a, b))
}

/// `a` of length one; a vector of length zero gives no direction (its parts are not numbers).
#[inline]
#[must_use]
pub fn normalized(a: Double3) -> Double3 {
    let length = length(a);
    a.map(|part| part / length)
}

#[cfg(test)]
mod tests {
    use super::{cross, distance, dot, length, lerp, midpoint, normalized, scaled};

    /// The operations give their exact values on whole numbers.
    #[test]
    fn double_operations_hold() {
        assert_eq!(dot([1.0, 2.0, 3.0], [4.0, 5.0, 6.0]), 32.0);
        assert_eq!(cross([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]), [0.0, 0.0, 1.0]);
        assert_eq!(length([3.0, 4.0, 12.0]), 13.0);
        assert_eq!(distance([1.0, 1.0, 1.0], [4.0, 5.0, 1.0]), 5.0);
        assert_eq!(normalized([0.0, 0.0, -2.0]), [0.0, 0.0, -1.0]);
        assert!(normalized([0.0; 3]).iter().all(|part| part.is_nan()));
        assert_eq!(scaled([1.0, -2.0, 3.0], 2.0), [2.0, -4.0, 6.0]);
        assert_eq!(midpoint([0.0, 2.0, 4.0], [2.0, 4.0, 8.0]), [1.0, 3.0, 6.0]);
        assert_eq!(
            lerp([0.0, 0.0, 0.0], [4.0, 8.0, -4.0], 0.25),
            [1.0, 2.0, -1.0]
        );
    }
}
