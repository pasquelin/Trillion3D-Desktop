//! The bounds of a meshlet, computed on the positions as the card reads them (back from the
//! grid): a sphere that holds each of them, and a cone that holds the normal of each of its
//! triangles, both rounded outward when they are written.

use crate::format::{CONE_AXIS_CODE_BITS, CONE_SINE_CODE_TOP, TRIANGLE_CORNERS};
use crate::octahedral;

/// A point of space, in metres, in double precision.
pub(crate) type Point64 = [f64; t3dd_math::AXES];

/// A bounding sphere, as a header writes it.
pub(crate) struct WrittenSphere {
    /// Its centre.
    pub center: [f32; t3dd_math::AXES],
    /// Its radius, rounded up.
    pub radius: f32,
}

/// The smaller of two spheres that hold `points`, whose box is `extent`: the one centred on that
/// box, and the one Ritter's pass grows from their two farthest points; its centre rounded to
/// single precision, and its radius measured from that centre and rounded up, so that every point
/// stays inside.
pub(crate) fn sphere(points: &[Point64], extent: (Point64, Point64)) -> WrittenSphere {
    let (low, high) = extent;
    let boxed: Point64 =
        core::array::from_fn(|axis| (low[axis] + high[axis]) * t3dd_math::HALF_WIDE);
    let grown = grown_centre(points);
    let candidates = [boxed, grown].map(|centre| {
        let center = centre.map(|value| value as f32);
        let reach = farthest(points, center.map(f64::from));
        (reach, center)
    });
    let (reach, center) = if candidates[1].0 < candidates[0].0 {
        candidates[1]
    } else {
        candidates[0]
    };
    WrittenSphere {
        center,
        radius: rounded_up(reach),
    }
}

/// The lowest and the highest corner of the box of `points`.
pub(crate) fn extent(points: &[Point64]) -> (Point64, Point64) {
    let mut low = [f64::INFINITY; t3dd_math::AXES];
    let mut high = [f64::NEG_INFINITY; t3dd_math::AXES];
    for point in points {
        for axis in 0..t3dd_math::AXES {
            low[axis] = low[axis].min(point[axis]);
            high[axis] = high[axis].max(point[axis]);
        }
    }
    (low, high)
}

/// The centre of the sphere Ritter's pass grows: from the point farthest from the first point and
/// the point farthest from that one, then grown to each point left outside.
fn grown_centre(points: &[Point64]) -> Point64 {
    let Some(&first) = points.first() else {
        return [0.0; t3dd_math::AXES];
    };
    let one = farthest_point(points, first);
    let other = farthest_point(points, one);
    let mut centre: Point64 =
        core::array::from_fn(|axis| (one[axis] + other[axis]) * t3dd_math::HALF_WIDE);
    let mut radius = distance(one, other) * t3dd_math::HALF_WIDE;
    for &point in points {
        let reach = distance(point, centre);
        if reach > radius {
            let grown = (radius + reach) * t3dd_math::HALF_WIDE;
            let shift = (grown - radius) / reach;
            centre =
                core::array::from_fn(|axis| centre[axis] + (point[axis] - centre[axis]) * shift);
            radius = grown;
        }
    }
    centre
}

/// The point of `points` farthest from `from`; the first of them at a tie.
fn farthest_point(points: &[Point64], from: Point64) -> Point64 {
    let mut best = from;
    let mut reach = f64::NEG_INFINITY;
    for &point in points {
        let distance = distance(point, from);
        if distance > reach {
            reach = distance;
            best = point;
        }
    }
    best
}

/// The largest distance from `centre` to a point of `points`.
fn farthest(points: &[Point64], centre: Point64) -> f64 {
    points
        .iter()
        .map(|&point| distance(point, centre))
        .fold(0.0, f64::max)
}

/// The distance between two points.
pub(crate) fn distance(a: Point64, b: Point64) -> f64 {
    (0..t3dd_math::AXES)
        .map(|axis| (a[axis] - b[axis]) * (a[axis] - b[axis]))
        .sum::<f64>()
        .sqrt()
}

/// `value` in single precision, never below it.
pub(crate) fn rounded_up(value: f64) -> f32 {
    let single = value as f32;
    if f64::from(single) < value {
        single.next_up()
    } else {
        single
    }
}

/// `value` in single precision, never above it.
pub(crate) fn rounded_down(value: f64) -> f32 {
    let single = value as f32;
    if f64::from(single) > value {
        single.next_down()
    } else {
        single
    }
}

/// The back-facing cone of a meshlet, as a header writes it.
pub(crate) struct WrittenCone {
    /// The octahedral code of its axis on 2 × 8 bits.
    pub axis: [u16; t3dd_math::PAIR_PARTS],
    /// The code of its sine bound: the bound is this over [`CONE_SINE_CODE_TOP`], rounded up.
    pub sine: u8,
}

/// The cone of the normals of `triangles` (corners into `points`): its axis the mean of their unit
/// normals, written on 8 bits per coordinate; its sine bound measured from the axis as the card
/// decodes it, and rounded up. A triangle of no area has no normal and is never seen: it does not
/// count. Without a normal, or when the normals span a half space, the bound is one: the meshlet is
/// never back-facing as a whole.
///
/// `normals` is a table the caller lends, reused from one meshlet to the next.
pub(crate) fn cone(
    points: &[Point64],
    triangles: &[[u8; TRIANGLE_CORNERS]],
    normals: &mut Vec<Point64>,
) -> WrittenCone {
    normals.clear();
    normals.extend(
        triangles
            .iter()
            .filter_map(|triangle| unit_normal(triangle.map(|corner| points[corner as usize]))),
    );
    let sum: Point64 = core::array::from_fn(|axis| normals.iter().map(|normal| normal[axis]).sum());
    let never = WrittenCone {
        axis: [0, 0],
        sine: CONE_SINE_CODE_TOP,
    };
    if normals.is_empty() || sum.iter().all(|&value| value == 0.0) {
        return never;
    }
    let axis = octahedral::encode(sum, CONE_AXIS_CODE_BITS);
    let decoded = octahedral::decode(axis, CONE_AXIS_CODE_BITS).map(f64::from);
    let least = normals
        .iter()
        .map(|normal| dot(*normal, decoded))
        .fold(f64::INFINITY, f64::min);
    if least <= 0.0 {
        return WrittenCone { axis, ..never };
    }
    let sine = (1.0 - least * least).max(0.0).sqrt();
    let top = f64::from(CONE_SINE_CODE_TOP);
    let code = (sine * top).ceil().min(top);
    WrittenCone {
        axis,
        sine: code as u8,
    }
}

/// The unit normal of the triangle `corners`, `(b − a) × (c − a)`, if it has an area.
pub(crate) fn unit_normal(corners: [Point64; TRIANGLE_CORNERS]) -> Option<Point64> {
    let [a, b, c] = corners;
    let u: Point64 = core::array::from_fn(|axis| b[axis] - a[axis]);
    let v: Point64 = core::array::from_fn(|axis| c[axis] - a[axis]);
    let normal = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let length = dot(normal, normal).sqrt();
    (length > 0.0).then(|| normal.map(|value| value / length))
}

/// The dot product of two vectors.
fn dot(a: Point64, b: Point64) -> f64 {
    (0..t3dd_math::AXES).map(|axis| a[axis] * b[axis]).sum()
}
