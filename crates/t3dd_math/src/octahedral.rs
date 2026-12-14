//! The octahedral code of a unit direction: the sphere folded on the octahedron, the octahedron
//! unfolded on the square [-1, 1]², each coordinate of the square on a whole number of bits
//! (Cigolle et al., *A Survey of Efficient Representations for Independent Unit Vectors*,
//! JCGT 3(2), 2014, <https://jcgt.org/published/0003/02/01/>).
//!
//! The encoding is the precise one of that survey: of the four codes around the point of the
//! square, the one whose decoded direction is nearest to the direction given, so that the error
//! is the smallest the code can give, not the error of a rounding.

use crate::double::{dot, normalized};
use crate::fixed::{AXES, HALF, HALF_WIDE, PAIR_PARTS};

/// Fixed (math): the number of the codes around a point of the square, a lower and an upper value
/// on each of its two coordinates.
const NEIGHBOUR_CODES: usize = 4;

/// Fixed (math): the sign of a value below zero.
const NEGATIVE: f64 = -1.0;

/// The bits per coordinate of an octahedral code, held by the type: a coordinate on a byte or on
/// two, the only ones made, so that no code is ever asked on zero bits (a division by zero), on
/// more than sixteen (cut silently to the 16 bits of a coordinate), or on 32 (an overflow).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CodeBits(u32);

impl CodeBits {
    /// Fixed (format): a coordinate on a byte, 8 bits.
    pub const EIGHT: Self = Self(u8::BITS);
    /// Fixed (format): a coordinate on two bytes, 16 bits, the most a coordinate holds.
    pub const SIXTEEN: Self = Self(u16::BITS);
}

/// The octahedral code of the direction `direction` (of any length above zero) on `bits` bits per
/// coordinate, the two coordinates in a pair.
#[must_use]
pub fn encode(direction: [f64; AXES], bits: CodeBits) -> [u16; PAIR_PARTS] {
    let square = fold(direction);
    let top = f64::from(code_top(bits));
    let scaled = square.map(|value| (value + 1.0) * HALF_WIDE * top);
    let lower = scaled.map(|value| value.floor().clamp(0.0, top) as u16);
    let upper = scaled.map(|value| value.ceil().clamp(0.0, top) as u16);
    let unit = normalized(direction);
    let mut best = [lower[0], lower[1]];
    let mut best_dot = f64::NEG_INFINITY;
    for choice in 0..NEIGHBOUR_CODES {
        let code = [
            if choice & 1 == 0 { lower[0] } else { upper[0] },
            if choice & 0b10 == 0 {
                lower[1]
            } else {
                upper[1]
            },
        ];
        // Compared in double precision on the decoded direction made unit again, so that the
        // rounding of its length in single precision does not choose.
        let decoded = normalized(decode(code, bits).map(f64::from));
        let closeness = dot(decoded, unit);
        if closeness > best_dot {
            best_dot = closeness;
            best = code;
        }
    }
    best
}

/// The unit direction of the octahedral code `code` on `bits` bits per coordinate, computed in
/// single precision, as a shader decodes it.
#[must_use]
pub fn decode(code: [u16; PAIR_PARTS], bits: CodeBits) -> [f32; AXES] {
    let top = code_top(bits) as f32;
    let x = (f32::from(code[0]) / top - HALF) / HALF;
    let y = (f32::from(code[1]) / top - HALF) / HALF;
    let z = 1.0 - x.abs() - y.abs();
    // Below the equator, the folded corners come back to the lower half.
    let fold = (-z).max(0.0);
    let x = if x >= 0.0 { x - fold } else { x + fold };
    let y = if y >= 0.0 { y - fold } else { y + fold };
    let length = (x * x + y * y + z * z).sqrt();
    [x / length, y / length, z / length]
}

/// The largest code on `bits` bits.
fn code_top(bits: CodeBits) -> u32 {
    (1 << bits.0) - 1
}

/// The point of the square [-1, 1]² of the direction `direction`.
fn fold(direction: [f64; AXES]) -> [f64; PAIR_PARTS] {
    let [x, y, z] = direction;
    let sum = x.abs() + y.abs() + z.abs();
    let (u, v) = (x / sum, y / sum);
    if z >= 0.0 {
        [u, v]
    } else {
        [(1.0 - v.abs()) * sign(u), (1.0 - u.abs()) * sign(v)]
    }
}

/// One with the sign of `value`, zero counted positive.
fn sign(value: f64) -> f64 {
    if value >= 0.0 { 1.0 } else { NEGATIVE }
}

#[cfg(test)]
mod tests {
    use super::{CodeBits, code_top, decode, encode};

    /// The angle, in radians, between `a` and `b`, well conditioned near zero.
    fn angle(a: [f64; 3], b: [f32; 3]) -> f64 {
        let b = b.map(f64::from);
        let cross = [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ];
        let sine = cross.iter().map(|v| v * v).sum::<f64>().sqrt();
        let cosine: f64 = (0..3).map(|i| a[i] * b[i]).sum();
        sine.atan2(cosine)
    }

    /// Directions spread over the sphere, the axes and their diagonals included.
    fn directions() -> Vec<[f64; 3]> {
        let mut all = vec![
            [1.0, 0.0, 0.0],
            [-1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -1.0],
            [1.0, 1.0, -1.0],
            [-1.0, -1.0, -1.0],
        ];
        let count = 2_000;
        let golden = std::f64::consts::PI * (3.0 - 5.0_f64.sqrt());
        for i in 0..count {
            let y = 1.0 - 2.0 * (f64::from(i) + 0.5) / f64::from(count);
            let r = (1.0 - y * y).sqrt();
            let a = golden * f64::from(i);
            all.push([r * a.cos(), y, r * a.sin()]);
        }
        all
    }

    /// On 16 bits per coordinate, every direction comes back within 5 × 10⁻⁵ radian; on 8 bits,
    /// within 2 × 10⁻² radian (the bounds of the precise variant in the survey, with margin).
    #[test]
    fn octahedral_code_holds_its_precision() {
        for direction in directions() {
            let fine = angle(
                direction,
                decode(encode(direction, CodeBits::SIXTEEN), CodeBits::SIXTEEN),
            );
            assert!(fine < 5.0e-5, "{direction:?}: {fine}");
            let coarse = angle(
                direction,
                decode(encode(direction, CodeBits::EIGHT), CodeBits::EIGHT),
            );
            assert!(coarse < 2.0e-2, "{direction:?}: {coarse}");
        }
    }

    /// The precise code is never worse than the rounded one.
    #[test]
    fn precise_code_beats_rounding() {
        for direction in directions() {
            let code = encode(direction, CodeBits::EIGHT);
            let chosen = angle(direction, decode(code, CodeBits::EIGHT));
            let [x, y, z] = direction;
            let sum = x.abs() + y.abs() + z.abs();
            let (mut u, mut v) = (x / sum, y / sum);
            if z < 0.0 {
                let (fu, fv) = (u, v);
                u = (1.0 - fv.abs()) * if fu >= 0.0 { 1.0 } else { -1.0 };
                v = (1.0 - fu.abs()) * if fv >= 0.0 { 1.0 } else { -1.0 };
            }
            let rounded = [
                ((u + 1.0) * 0.5 * 255.0).round() as u16,
                ((v + 1.0) * 0.5 * 255.0).round() as u16,
            ];
            assert!(chosen <= angle(direction, decode(rounded, CodeBits::EIGHT)) + 1.0e-12);
        }
    }

    /// The two widths made fill a byte and two bytes exactly: every code fits its coordinate, and
    /// the corners of the square decode to the poles of the octahedron.
    #[test]
    fn code_bits_fill_their_coordinate() {
        assert_eq!(code_top(CodeBits::EIGHT), u32::from(u8::MAX));
        assert_eq!(code_top(CodeBits::SIXTEEN), u32::from(u16::MAX));
        for bits in [CodeBits::EIGHT, CodeBits::SIXTEEN] {
            let top = code_top(bits) as u16;
            assert_eq!(decode([top, top], bits), [0.0, 0.0, -1.0]);
            assert!(decode(encode([0.0, 0.0, 1.0], bits), bits)[2] > 0.9999);
        }
    }
}
