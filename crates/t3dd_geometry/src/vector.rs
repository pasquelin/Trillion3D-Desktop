//! The few operations on points and directions of 64-bit floats the build takes its bounds and
//! its codes with, each written once in the crate. The maths crate has no vector of 64-bit
//! floats yet: `renderer.md` amendment 1 asks `core.md` for one, and these move there with it.

/// A point or a direction of space, in double precision.
pub(crate) type Point64 = [f64; t3dd_math::AXES];

/// The dot product of two vectors.
pub(crate) fn dot(a: Point64, b: Point64) -> f64 {
    (0..t3dd_math::AXES).map(|axis| a[axis] * b[axis]).sum()
}

/// `a − b`.
pub(crate) fn sub(a: Point64, b: Point64) -> Point64 {
    core::array::from_fn(|axis| a[axis] - b[axis])
}

/// The cross product `a × b`.
pub(crate) fn cross(a: Point64, b: Point64) -> Point64 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The length of a vector.
pub(crate) fn length(a: Point64) -> f64 {
    dot(a, a).sqrt()
}

/// The distance between two points.
pub(crate) fn distance(a: Point64, b: Point64) -> f64 {
    length(sub(a, b))
}

/// `a` of length one; a vector of length zero gives no direction (its values are not numbers).
pub(crate) fn normalized(a: Point64) -> Point64 {
    let length = length(a);
    a.map(|value| value / length)
}
