//! Points and directions of three floats of 64 bits, as arrays: the few operations the engine
//! takes in double precision outside the positions of the world (bounds and codes computed
//! while a mesh is built, the polar decomposition of a matrix), each written once.
//!
//! The sums run in a fixed order, `x` then `y` then `z`, products rounded before they are
//! added: the same bits on every architecture.

use crate::fixed::AXES;
use crate::packed;

/// A point or a direction of space, in double precision.
pub type Wide = [f64; AXES];

/// The dot product, summed in order.
#[inline]
#[must_use]
pub fn dot(a: Wide, b: Wide) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// `a − b`.
#[inline]
#[must_use]
pub fn difference(a: Wide, b: Wide) -> Wide {
    packed::difference(a, b)
}

/// The cross product `a × b`.
#[inline]
#[must_use]
pub fn cross(a: Wide, b: Wide) -> Wide {
    packed::cross(a, b)
}

/// The length of `a`.
#[inline]
#[must_use]
pub fn length(a: Wide) -> f64 {
    dot(a, a).sqrt()
}

/// The distance between two points.
#[inline]
#[must_use]
pub fn distance(a: Wide, b: Wide) -> f64 {
    length(difference(a, b))
}

/// `a` of length one; a vector of length zero gives no direction (its parts are not numbers).
#[inline]
#[must_use]
pub fn normalized(a: Wide) -> Wide {
    let length = length(a);
    a.map(|part| part / length)
}

#[cfg(test)]
mod tests {
    use super::{cross, distance, dot, length, normalized};

    /// The operations give their exact values on whole numbers.
    #[test]
    fn wide_operations_hold() {
        assert_eq!(dot([1.0, 2.0, 3.0], [4.0, 5.0, 6.0]), 32.0);
        assert_eq!(cross([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]), [0.0, 0.0, 1.0]);
        assert_eq!(length([3.0, 4.0, 12.0]), 13.0);
        assert_eq!(distance([1.0, 1.0, 1.0], [4.0, 5.0, 1.0]), 5.0);
        assert_eq!(normalized([0.0, 0.0, -2.0]), [0.0, 0.0, -1.0]);
        assert!(normalized([0.0; 3]).iter().all(|part| part.is_nan()));
    }
}
