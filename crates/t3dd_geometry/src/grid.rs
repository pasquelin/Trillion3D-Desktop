//! The grid of the positions of a mesh: one step, a power of two in metres, for the whole mesh,
//! so that a vertex two meshlets share has the same coordinates in both, and no crack opens.
//!
//! The step is the largest power of two under the precision asked. It is made coarser, one power
//! at a time, only when a triangle spans more than the 16 bits of an offset in a meshlet, or a
//! position lies further from the origin of the mesh than the 32 bits of an origin: never is a
//! coordinate cut, and the report says the step obtained.

use crate::format::TRIANGLE_CORNERS;

/// Fixed (standard): the bits of the mantissa of a float of 64 bits, past which its exponent sits.
const F64_MANTISSA_BITS: u32 = f64::MANTISSA_DIGITS - 1;
/// Fixed (standard): the bias of the exponent of a float of 64 bits.
const F64_EXPONENT_BIAS: i32 = f64::MAX_EXP - 1;
/// Fixed (standard): the exponent field of a float of 64 bits.
const F64_EXPONENT_MASK: u64 = 0x7ff;

/// Why the grid of a mesh is coarser than the precision asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoarseningCause {
    /// A triangle spans more than 65 535 steps on an axis: a meshlet that holds it could not
    /// write its offsets on 16 bits.
    TriangleTooLarge,
    /// A position lies more than 2³¹ − 1 steps from the origin of the mesh: the origin of its
    /// meshlet could not be written on 32 bits.
    MeshTooFar,
}

/// The grid of a mesh and the coordinates of its vertices in it.
pub(crate) struct Grid {
    /// The step is 2 to this power, in metres.
    pub exponent: i32,
    /// The coordinates of each vertex, in steps; zero for a vertex no triangle names.
    pub coordinates: Vec<[i32; t3dd_math::AXES]>,
    /// Why the step is coarser than the one asked, if it is.
    pub coarsened: Option<CoarseningCause>,
    /// The exponent the precision asked gives.
    pub asked_exponent: i32,
}

impl Grid {
    /// The grid of the positions `positions`, of which only those `referenced` count, for the
    /// triangles `triangles`, at a step no larger than `precision_m` unless it cannot hold them.
    pub(crate) fn new(
        positions: &[[f32; t3dd_math::AXES]],
        referenced: &[bool],
        triangles: &[[u32; TRIANGLE_CORNERS]],
        precision_m: f32,
    ) -> Self {
        let asked_exponent = floor_log2(f64::from(precision_m));
        // The smallest exponent each bound allows, first from the spans in metres; the check on
        // the coordinates themselves then settles the rounding.
        let mut farthest = 0.0_f64;
        for (position, _) in positions.iter().zip(referenced).filter(|(_, kept)| **kept) {
            for value in position {
                farthest = farthest.max(f64::from(*value).abs());
            }
        }
        let mut widest = 0.0_f64;
        for triangle in triangles {
            let corners = triangle.map(|corner| positions[corner as usize]);
            for axis in 0..t3dd_math::AXES {
                let values = corners.map(|corner| f64::from(corner[axis]));
                let low = values.iter().copied().fold(f64::INFINITY, f64::min);
                let high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                widest = widest.max(high - low);
            }
        }
        let far_exponent = least_exponent_for(farthest, f64::from(i32::MAX));
        let wide_exponent = least_exponent_for(widest, f64::from(u16::MAX));
        let mut exponent = asked_exponent.max(far_exponent).max(wide_exponent);
        let mut cause = if far_exponent > wide_exponent {
            CoarseningCause::MeshTooFar
        } else {
            CoarseningCause::TriangleTooLarge
        };
        let mut coordinates = vec![[0; t3dd_math::AXES]; positions.len()];
        // The spans in metres put the step within one power of the one that fits: the rounding
        // of the coordinates says the last word.
        while let Some(failed) = place(positions, referenced, triangles, exponent, &mut coordinates)
        {
            cause = failed;
            exponent += 1;
        }
        let coarsened = (exponent > asked_exponent).then_some(cause);
        Self {
            exponent,
            coordinates,
            coarsened,
            asked_exponent,
        }
    }

    /// The step of the grid, in metres.
    pub(crate) fn step(&self) -> f64 {
        power_of_two(self.exponent)
    }
}

/// Places the positions on the grid of step 2^`exponent`: none if each fits, or why one does not.
fn place(
    positions: &[[f32; t3dd_math::AXES]],
    referenced: &[bool],
    triangles: &[[u32; TRIANGLE_CORNERS]],
    exponent: i32,
    coordinates: &mut [[i32; t3dd_math::AXES]],
) -> Option<CoarseningCause> {
    let step = power_of_two(exponent);
    for ((position, kept), placed) in positions.iter().zip(referenced).zip(coordinates.iter_mut()) {
        if !*kept {
            continue;
        }
        for axis in 0..t3dd_math::AXES {
            // Exact: the step is a power of two, and the rounding is the only one.
            let steps = (f64::from(position[axis]) / step).round();
            if steps.abs() > f64::from(i32::MAX) {
                return Some(CoarseningCause::MeshTooFar);
            }
            placed[axis] = steps as i32;
        }
    }
    for triangle in triangles {
        let corners = triangle.map(|corner| coordinates[corner as usize]);
        for axis in 0..t3dd_math::AXES {
            let values = corners.map(|corner| i64::from(corner[axis]));
            let span = values.iter().max().copied().unwrap_or_default()
                - values.iter().min().copied().unwrap_or_default();
            if span > i64::from(u16::MAX) {
                return Some(CoarseningCause::TriangleTooLarge);
            }
        }
    }
    None
}

/// The least exponent whose step puts `length` (metres, or any unit) within `steps` steps, with
/// one step of rounding to spare.
pub(crate) fn least_exponent_for(length: f64, steps: f64) -> i32 {
    if length <= 0.0 {
        return i32::MIN;
    }
    let exponent = floor_log2(length / (steps - 1.0));
    if power_of_two(exponent) * (steps - 1.0) >= length {
        exponent
    } else {
        exponent + 1
    }
}

/// The largest whole `e` with 2^e ≤ `value`, for a finite value above zero and normal: every
/// value this module gives it, a precision or a length of a single float over a count of steps.
fn floor_log2(value: f64) -> i32 {
    let field = (value.to_bits() >> F64_MANTISSA_BITS) & F64_EXPONENT_MASK;
    field as i32 - F64_EXPONENT_BIAS
}

/// 2 to the power `exponent`, exactly, within the normal range of a float of 64 bits.
pub(crate) fn power_of_two(exponent: i32) -> f64 {
    let field = (exponent + F64_EXPONENT_BIAS) as u64;
    f64::from_bits(field << F64_MANTISSA_BITS)
}
