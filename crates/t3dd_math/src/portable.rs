//! The portable transcendental functions: the same bits on every architecture.
//!
//! They use only what IEEE 754 rounds the same way everywhere: additions, subtractions,
//! products, divisions and square roots, each rounded once (Rust never fuses a product with
//! a sum on its own, and nothing here asks for it), comparisons, and integer and bit
//! operations. Nothing calls the system's mathematical library.
//!
//! The methods are the textbook ones: reduction of the argument by an exact multiple of a
//! period (a constant split into several `f64` and products split exactly, so that the
//! reduction loses nothing), then a Taylor series on a small interval, summed from the
//! smallest term up. The aim is the same bits everywhere and an error of a few units in the
//! last place on the useful ranges; correct rounding is not promised.

use core::f64::consts::{FRAC_2_PI, LN_2, LOG2_E, SQRT_2};

/// π/2 split in three `f64` whose sum carries about 160 bits of it.
const FRAC_PI_2_HI: f64 = f64::from_bits(0x3FF9_21FB_5444_2D18);
const FRAC_PI_2_MID: f64 = f64::from_bits(0x3C91_A626_3314_5C07);
const FRAC_PI_2_LO: f64 = f64::from_bits(0xB91F_1976_B7ED_8FBC);
/// π in two `f64` (twice the first two parts above, exactly).
const PI_HI: f64 = 2.0 * FRAC_PI_2_HI;
const PI_MID: f64 = 2.0 * FRAC_PI_2_MID;

/// ln 2 split in two: a head with its 32 low bits cleared, so that its product by any
/// exponent of an `f64` is exact, and the rest, which carries the part of ln 2 that `LN_2`
/// itself rounds away.
const LN2_HI: f64 = f64::from_bits(LN_2.to_bits() & 0xFFFF_FFFF_0000_0000);
/// ln 2 − `LN_2`, the error of the nearest `f64` to ln 2.
const LN2_ROUNDING: f64 = 2.319_046_813_846_299_6e-17;
const LN2_LO: f64 = (LN_2 - LN2_HI) + LN2_ROUNDING;

/// Beyond this magnitude the reduction of a trigonometric argument would need more bits of
/// π than the three parts above carry: the functions give NaN there. 2⁶² radians: an `f64`
/// that large is a multiple of 1024, its sine has no meaning left.
const TRIGONOMETRIC_LIMIT: f64 = 4_611_686_018_427_387_904.0;

/// Above this, `exp` overflows to infinity (ln of the largest `f64` is about 709.78).
const EXP_OVERFLOW_BOUND: f64 = 710.0;
/// Below this, `exp` underflows to zero (ln of the smallest subnormal is about −744.44).
const EXP_UNDERFLOW_BOUND: f64 = -746.0;

/// 2⁵²: every `f64` of this magnitude or more is an integer.
const TWO_POW_52: f64 = 4_503_599_627_370_496.0;
/// 2⁵⁴: scales a subnormal into the normal range.
const TWO_POW_54: f64 = 18_014_398_509_481_984.0;
/// 2²⁷ + 1: splits an `f64` into two halves of 26 bits each, whose products are exact.
const SPLITTER: f64 = 134_217_729.0;

/// The mantissa bits of an `f64`, and the exponent bits of 1.0.
const MANTISSA_BITS: u64 = 0x000F_FFFF_FFFF_FFFF;
const ONE_EXPONENT_BITS: u64 = 0x3FF0_0000_0000_0000;
/// The exponent bias of an `f64`, and the place of its exponent.
const EXPONENT_BIAS: i64 = 1023;
const EXPONENT_SHIFT: u32 = 52;

/// The terms of the series of sin r beyond r: (−1)ⁿ / (2n+1)!, n = 1 to 8.
const SINE_TERMS: [f64; 8] = [
    -1.0 / 6.0,
    1.0 / 120.0,
    -1.0 / 5_040.0,
    1.0 / 362_880.0,
    -1.0 / 39_916_800.0,
    1.0 / 6_227_020_800.0,
    -1.0 / 1_307_674_368_000.0,
    1.0 / 355_687_428_096_000.0,
];
/// The terms of the series of cos r beyond 1 − r²/2: (−1)ⁿ / (2n)!, n = 2 to 9.
const COSINE_TERMS: [f64; 8] = [
    1.0 / 24.0,
    -1.0 / 720.0,
    1.0 / 40_320.0,
    -1.0 / 3_628_800.0,
    1.0 / 479_001_600.0,
    -1.0 / 87_178_291_200.0,
    1.0 / 20_922_789_888_000.0,
    -1.0 / 6_402_373_705_728_000.0,
];
/// The terms of the series of eʳ beyond 1 + r: 1 / n!, n = 2 to 13.
const EXP_TERMS: [f64; 12] = [
    1.0 / 2.0,
    1.0 / 6.0,
    1.0 / 24.0,
    1.0 / 120.0,
    1.0 / 720.0,
    1.0 / 5_040.0,
    1.0 / 40_320.0,
    1.0 / 362_880.0,
    1.0 / 3_628_800.0,
    1.0 / 39_916_800.0,
    1.0 / 479_001_600.0,
    1.0 / 6_227_020_800.0,
];
/// The terms of the series of atanh s / s beyond 1: 1 / (2n+1), n = 1 to 11.
const ATANH_TERMS: [f64; 11] = [
    1.0 / 3.0,
    1.0 / 5.0,
    1.0 / 7.0,
    1.0 / 9.0,
    1.0 / 11.0,
    1.0 / 13.0,
    1.0 / 15.0,
    1.0 / 17.0,
    1.0 / 19.0,
    1.0 / 21.0,
    1.0 / 23.0,
];
/// The terms of the series of atan t / t beyond 1: (−1)ⁿ / (2n+1), n = 1 to 22.
const ATAN_TERMS: [f64; 22] = [
    -1.0 / 3.0,
    1.0 / 5.0,
    -1.0 / 7.0,
    1.0 / 9.0,
    -1.0 / 11.0,
    1.0 / 13.0,
    -1.0 / 15.0,
    1.0 / 17.0,
    -1.0 / 19.0,
    1.0 / 21.0,
    -1.0 / 23.0,
    1.0 / 25.0,
    -1.0 / 27.0,
    1.0 / 29.0,
    -1.0 / 31.0,
    1.0 / 33.0,
    -1.0 / 35.0,
    1.0 / 37.0,
    -1.0 / 39.0,
    1.0 / 41.0,
    -1.0 / 43.0,
    1.0 / 45.0,
];

/// The polynomial `terms[0] + z·(terms[1] + z·(…))`, from the last term back.
#[inline(always)]
fn polynomial(z: f64, terms: &[f64]) -> f64 {
    let mut sum = 0.0;
    for term in terms.iter().rev() {
        sum = sum * z + term;
    }
    sum
}

/// `a + b` as a rounded sum and its exact error.
#[inline(always)]
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let sum = a + b;
    let b_part = sum - a;
    let a_part = sum - b_part;
    (sum, (a - a_part) + (b - b_part))
}

/// `a` split into two halves whose products with the halves of another value are exact.
#[inline(always)]
fn split(a: f64) -> (f64, f64) {
    let scaled = SPLITTER * a;
    let high = scaled - (scaled - a);
    (high, a - high)
}

/// `a · b` as a rounded product and its exact error, without a fused instruction.
#[inline(always)]
fn two_product(a: f64, b: f64) -> (f64, f64) {
    let product = a * b;
    let (a_high, a_low) = split(a);
    let (b_high, b_low) = split(b);
    let error = ((a_high * b_high - product) + a_high * b_low + a_low * b_high) + a_low * b_low;
    (product, error)
}

/// The integer part of `v` toward zero, exact for `v` under 2⁶³ in magnitude: the conversion
/// to a 64-bit integer drops the fraction, and the integer goes back unchanged.
#[inline(always)]
fn whole_part(v: f64) -> f64 {
    (v as i64) as f64
}

/// The integer nearest to `v`, halves away from zero; `v` itself when it is already
/// an integer by its magnitude.
#[inline(always)]
fn nearest_integer(v: f64) -> f64 {
    if v.abs() >= TWO_POW_52 {
        return v;
    }
    let whole = whole_part(v);
    let rest = v - whole;
    if rest >= 0.5 {
        whole + 1.0
    } else if rest <= -0.5 {
        whole - 1.0
    } else {
        whole
    }
}

/// 2ⁿ for `n` from −1022 to 1023, built from its bits.
#[inline(always)]
fn power_of_two(n: i64) -> f64 {
    f64::from_bits(((n + EXPONENT_BIAS) as u64) << EXPONENT_SHIFT)
}

/// `y · 2ᵏ` with one rounding at most, for `y` between ½ and 2 and `k` from −1076 to 1025.
#[inline(always)]
fn times_power_of_two(y: f64, k: i64) -> f64 {
    if k > EXPONENT_BIAS {
        y * power_of_two(k - 2) * 4.0
    } else if k < 1 - EXPONENT_BIAS {
        // Exact while still in the normal range, then one rounding into the subnormals.
        y * power_of_two(k + SUBNORMAL_STEP) * (1.0 / power_of_two(SUBNORMAL_STEP))
    } else {
        y * power_of_two(k)
    }
}

/// The steps of 2 kept apart when a result falls among the subnormals: the first product
/// stays normal, the second rounds once.
const SUBNORMAL_STEP: i64 = 64;

/// `(head + tail) − k·π/2`, as a rounded value and its error: the products by the parts of
/// π/2 are split exactly and every sum keeps its error, so nothing is lost for any integer
/// `k` under 2⁶².
#[inline(always)]
fn minus_quarter_turns(head: f64, tail: f64, k: f64) -> (f64, f64) {
    let (head_product, head_error) = two_product(k, FRAC_PI_2_HI);
    let (mid_product, mid_error) = two_product(k, FRAC_PI_2_MID);
    let (a, a_error) = two_sum(head, -head_product);
    let (b, b_error) = two_sum(a, -head_error);
    let (c, c_error) = two_sum(b, -mid_product);
    let rest = ((((a_error + b_error) + c_error) - mid_error) + tail) - k * FRAC_PI_2_LO;
    two_sum(c, rest)
}

/// The integer `k` modulo 4, `k` under 2⁶³ in magnitude: exact as a 64-bit integer, whose
/// two low bits are its remainder by 4, negative values included.
#[inline(always)]
fn quarter_of(k: f64) -> i64 {
    (k as i64) & 3
}

/// `x` reduced by a multiple of π/2: `x = k·π/2 + r`, `r` as a head and a tail, `|r|` at most
/// a little over π/4, with the quarter turn `k` modulo 4.
///
/// For a large `x`, the product `x · 2/π` is rounded far enough for the first `k` to miss by
/// a few hundred; the reduction itself stays exact, and a second pass on the small remainder
/// finishes it.
fn reduce_quarter_turns(x: f64) -> (f64, f64, i64) {
    let k = nearest_integer(x * FRAC_2_PI);
    let (mut r, mut r_tail) = minus_quarter_turns(x, 0.0, k);
    let mut quarter = quarter_of(k);
    if r.abs() > core::f64::consts::FRAC_PI_4 {
        let again = nearest_integer(r * FRAC_2_PI);
        (r, r_tail) = minus_quarter_turns(r, r_tail, again);
        quarter = (quarter + quarter_of(again)) & 3;
    }
    (r, r_tail, quarter)
}

/// sin and cos of a reduced argument `r + r_tail`.
#[inline(always)]
fn sin_cos_reduced(r: f64, r_tail: f64) -> (f64, f64) {
    let z = r * r;
    let half_z = 0.5 * z;
    let sine = r + ((r * z) * polynomial(z, &SINE_TERMS) + r_tail * (1.0 - half_z));
    let head = 1.0 - half_z;
    let head_error = (1.0 - head) - half_z;
    let cosine = head + (head_error + ((z * z) * polynomial(z, &COSINE_TERMS) - r * r_tail));
    (sine, cosine)
}

/// The sine and the cosine.
pub(crate) fn sin_cos(x: f64) -> (f64, f64) {
    if x == 0.0 {
        return (x, 1.0);
    }
    if x.is_nan() || x.abs() >= TRIGONOMETRIC_LIMIT {
        return (f64::NAN, f64::NAN);
    }
    let (r, r_tail, quarter) = reduce_quarter_turns(x);
    let (s, c) = sin_cos_reduced(r, r_tail);
    match quarter {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

/// The sine.
pub(crate) fn sin(x: f64) -> f64 {
    sin_cos(x).0
}

/// The cosine.
pub(crate) fn cos(x: f64) -> f64 {
    sin_cos(x).1
}

/// The tangent.
pub(crate) fn tan(x: f64) -> f64 {
    let (s, c) = sin_cos(x);
    s / c
}

/// The exponential.
pub(crate) fn exp(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    if x > EXP_OVERFLOW_BOUND {
        return f64::INFINITY;
    }
    if x < EXP_UNDERFLOW_BOUND {
        return 0.0;
    }
    let k = nearest_integer(x * LOG2_E);
    // `k · LN2_HI` is exact: `k` has at most 11 bits, `LN2_HI` at most 21.
    let r_head = x - k * LN2_HI;
    let r_tail = k * LN2_LO;
    let r = r_head - r_tail;
    let rest = (r * r) * polynomial(r, &EXP_TERMS);
    let y = 1.0 + (r + rest);
    // `k` lies within −1076 and 1025 here: exact as a 64-bit integer.
    times_power_of_two(y, k as i64)
}

/// The natural logarithm.
pub(crate) fn ln(x: f64) -> f64 {
    if x.is_nan() || x < 0.0 {
        return f64::NAN;
    }
    if x == 0.0 {
        return f64::NEG_INFINITY;
    }
    if x == f64::INFINITY {
        return x;
    }
    let (x, exponent_shift) = if x < f64::MIN_POSITIVE {
        (x * TWO_POW_54, -54)
    } else {
        (x, 0)
    };
    let bits = x.to_bits();
    let mut exponent = ((bits >> EXPONENT_SHIFT) as i64) - EXPONENT_BIAS + exponent_shift;
    let mut m = f64::from_bits((bits & MANTISSA_BITS) | ONE_EXPONENT_BITS);
    if m > SQRT_2 {
        m *= 0.5;
        exponent += 1;
    }
    // m in [√½, √2]: ln m = 2 atanh s with s = (m − 1) / (m + 1), |s| ≤ 0.172.
    let f = m - 1.0;
    let s = f / (2.0 + f);
    let z = s * s;
    let two_s = s + s;
    let ln_m = two_s + two_s * (z * polynomial(z, &ATANH_TERMS));
    let e = exponent as f64;
    e * LN2_HI + (e * LN2_LO + ln_m)
}

/// The arc tangent, in [−π/2, π/2].
pub(crate) fn atan(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    let a = x.abs();
    let inverted = a > 1.0;
    let t = if inverted { 1.0 / a } else { a };
    // One halving of the angle, atan t = 2 atan(t / (1 + √(1 + t²))): t ≤ tan(π/8).
    let t = t / (1.0 + (1.0 + t * t).sqrt());
    let z = t * t;
    let angle = 2.0 * (t + t * (z * polynomial(z, &ATAN_TERMS)));
    let magnitude = if inverted {
        (FRAC_PI_2_HI - angle) + FRAC_PI_2_MID
    } else {
        angle
    };
    if x.is_sign_negative() {
        -magnitude
    } else {
        magnitude
    }
}

/// The angle of the point `(x, y)`, in [−π, π].
pub(crate) fn atan2(y: f64, x: f64) -> f64 {
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    let negative = y.is_sign_negative();
    let signed = |v: f64| if negative { -v } else { v };
    let half_turn = || PI_HI + PI_MID;
    let quarter_turn = || FRAC_PI_2_HI + FRAC_PI_2_MID;
    if y == 0.0 {
        return if x.is_sign_negative() {
            signed(half_turn())
        } else {
            y
        };
    }
    if x == 0.0 {
        return signed(quarter_turn());
    }
    if x.is_infinite() {
        return match (y.is_infinite(), x > 0.0) {
            (true, true) => signed(quarter_turn() * 0.5),
            (true, false) => signed(quarter_turn() * 1.5),
            (false, true) => signed(0.0),
            (false, false) => signed(half_turn()),
        };
    }
    if y.is_infinite() {
        return signed(quarter_turn());
    }
    let a = atan((y / x).abs());
    if x > 0.0 {
        signed(a)
    } else {
        signed((PI_HI - a) + PI_MID)
    }
}

/// The arc sine, in [−π/2, π/2]; NaN outside [−1, 1].
pub(crate) fn asin(x: f64) -> f64 {
    if x.is_nan() || x.abs() > 1.0 {
        return f64::NAN;
    }
    atan2(x, ((1.0 - x) * (1.0 + x)).sqrt())
}

/// The arc cosine, in [0, π]; NaN outside [−1, 1].
pub(crate) fn acos(x: f64) -> f64 {
    if x.is_nan() || x.abs() > 1.0 {
        return f64::NAN;
    }
    atan2(((1.0 - x) * (1.0 + x)).sqrt(), x)
}

/// Whether `y` is an odd integer.
#[inline(always)]
fn is_odd_integer(y: f64) -> bool {
    // Every `f64` of magnitude 2⁵³ or more is even.
    y.abs() < 2.0 * TWO_POW_52 && whole_part(y) == y && ((y as i64) & 1) == 1
}

/// Whether `y` is an integer.
#[inline(always)]
fn is_integer(y: f64) -> bool {
    y.abs() >= TWO_POW_52 || whole_part(y) == y
}

/// `x` to the power `y`, with the special values of IEEE 754.
///
/// For a positive `x`, `exp(y · ln x)`: the relative error grows with `|y · ln x|`, about
/// that many units of 2⁻⁵² on top of those of `exp` and `ln`.
pub(crate) fn pow(x: f64, y: f64) -> f64 {
    if y == 0.0 || x == 1.0 {
        return 1.0;
    }
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    if y.is_infinite() {
        let a = x.abs();
        return if a == 1.0 {
            1.0
        } else if (a < 1.0) == (y > 0.0) {
            0.0
        } else {
            f64::INFINITY
        };
    }
    let odd = is_odd_integer(y);
    if x == 0.0 || x.is_infinite() {
        // 0 and ∞ are inverse of each other here: 0^y is ∞^(−y).
        let grows = (x == 0.0) == (y < 0.0);
        let magnitude = if grows { f64::INFINITY } else { 0.0 };
        return if odd && x.is_sign_negative() {
            -magnitude
        } else {
            magnitude
        };
    }
    if x < 0.0 {
        if !is_integer(y) {
            return f64::NAN;
        }
        let magnitude = exp(y * ln(-x));
        return if odd { -magnitude } else { magnitude };
    }
    exp(y * ln(x))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many `f64` lie between `a` and `b`; 0 when both are NaN.
    fn ulps_apart(a: f64, b: f64) -> u64 {
        if a.is_nan() && b.is_nan() {
            return 0;
        }
        if a.is_nan() || b.is_nan() {
            return u64::MAX;
        }
        let ordered = |v: f64| {
            let bits = v.to_bits() as i64;
            if bits < 0 { i64::MIN - bits } else { bits }
        };
        ordered(a).abs_diff(ordered(b))
    }

    /// A deterministic spread of values over `[low, high]`.
    fn spread(low: f64, high: f64, count: u32) -> impl Iterator<Item = f64> {
        (0..count).map(move |i| {
            let unit = crate::draw::unit_f64(crate::draw::word(0x5EED, 0, u64::from(i)));
            low + (high - low) * unit
        })
    }

    fn assert_close(name: &str, x: f64, got: f64, want: f64, ulps: u64) {
        let apart = ulps_apart(got, want);
        assert!(
            apart <= ulps,
            "{name}({x:e}) = {got:e}, the library gives {want:e}: {apart} units apart"
        );
    }

    #[test]
    fn constants_are_the_split_values() {
        assert_eq!(PI_HI, core::f64::consts::PI);
        assert_eq!(FRAC_PI_2_HI, core::f64::consts::FRAC_PI_2);
        assert_eq!(LN2_HI + (LN_2 - LN2_HI), LN_2);
        assert_eq!(LN2_HI.to_bits() & 0xFFFF_FFFF, 0);
    }

    #[test]
    fn sine_and_cosine_match_the_library() {
        for x in spread(-1.0e6, 1.0e6, 20_000).chain(spread(-8.0, 8.0, 20_000)) {
            let (s, c) = sin_cos(x);
            assert_close("sin", x, s, x.sin(), 2);
            assert_close("cos", x, c, x.cos(), 2);
        }
    }

    #[test]
    fn sine_of_large_arguments_matches_the_library() {
        for x in [1.0e9, 1.0e12, 1.0e15, 3.0e17, 1.0e18, 4.0e18] {
            assert_close("sin", x, sin(x), x.sin(), 2);
            assert_close("cos", x, cos(x), x.cos(), 2);
        }
    }

    #[test]
    fn trigonometric_special_values() {
        assert_eq!(sin(0.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(sin(-0.0).to_bits(), (-0.0_f64).to_bits());
        assert_eq!(cos(0.0), 1.0);
        assert!(sin(f64::INFINITY).is_nan());
        assert!(cos(f64::NAN).is_nan());
        assert!(sin(1.0e19).is_nan());
    }

    #[test]
    fn tangent_matches_the_library() {
        for x in spread(-1.5, 1.5, 20_000) {
            assert_close("tan", x, tan(x), x.tan(), 4);
        }
    }

    #[test]
    fn exponential_matches_the_library() {
        for x in spread(-745.0, 709.7, 40_000).chain(spread(-1.0, 1.0, 20_000)) {
            assert_close("exp", x, exp(x), x.exp(), 2);
        }
        assert_eq!(exp(0.0), 1.0);
        assert_eq!(exp(800.0), f64::INFINITY);
        assert_eq!(exp(-800.0), 0.0);
        assert!(exp(f64::NAN).is_nan());
    }

    #[test]
    fn logarithm_matches_the_library() {
        let every_magnitude = spread(-1070.0, 1020.0, 20_000).map(|e| 2.0_f64.powf(e));
        for x in every_magnitude
            .chain(spread(0.5, 2.0, 20_000))
            .chain(spread(0.0, 1.0e-310, 2_000))
        {
            assert_close("ln", x, ln(x), x.ln(), 3);
        }
        assert_eq!(ln(1.0), 0.0);
        assert_eq!(ln(0.0), f64::NEG_INFINITY);
        assert_eq!(ln(f64::INFINITY), f64::INFINITY);
        assert!(ln(-1.0).is_nan());
    }

    #[test]
    fn arc_functions_match_the_library() {
        for x in spread(-1.0e3, 1.0e3, 20_000).chain(spread(-2.0, 2.0, 20_000)) {
            assert_close("atan", x, atan(x), x.atan(), 4);
        }
        for x in spread(-1.0, 1.0, 20_000) {
            assert_close("asin", x, asin(x), x.asin(), 4);
            assert_close("acos", x, acos(x), x.acos(), 4);
        }
        for (y, x) in spread(-5.0, 5.0, 5_000).zip(spread(-5.0, 5.0, 5_000).skip(1)) {
            assert_close("atan2", y, atan2(y, x), y.atan2(x), 4);
        }
    }

    #[test]
    fn arc_tangent_of_the_axes_and_infinities() {
        let cases = [
            (0.0, 1.0),
            (-0.0, 1.0),
            (0.0, -1.0),
            (-0.0, -1.0),
            (0.0, -0.0),
            (1.0, 0.0),
            (-1.0, 0.0),
            (f64::INFINITY, f64::INFINITY),
            (f64::INFINITY, f64::NEG_INFINITY),
            (-1.0, f64::INFINITY),
            (1.0, f64::NEG_INFINITY),
            (f64::NEG_INFINITY, 3.0),
        ];
        for (y, x) in cases {
            assert_close("atan2", y, atan2(y, x), y.atan2(x), 1);
            assert_eq!(atan2(y, x).is_sign_negative(), y.atan2(x).is_sign_negative());
        }
    }

    #[test]
    fn power_matches_the_library() {
        for (x, y) in spread(0.0, 4.0, 10_000).zip(spread(-8.0, 8.0, 10_000).skip(3)) {
            let want = x.powf(y);
            let got = pow(x, y);
            let relative = ((got - want) / want).abs();
            // The error grows with |y · ln x| (see `pow`), plus a few units for exp and ln.
            let bound = ((y * x.ln()).abs() + 4.0) * 4.0 * f64::EPSILON;
            assert!(
                relative <= bound || ulps_apart(got, want) <= 4,
                "pow({x:e}, {y:e}) = {got:e}, the library gives {want:e}"
            );
        }
    }

    #[test]
    fn power_special_values() {
        let cases = [
            (0.0, -1.0),
            (-0.0, -1.0),
            (-0.0, -2.0),
            (0.0, 3.0),
            (-0.0, 3.0),
            (-2.0, 3.0),
            (-2.0, 2.0),
            (-2.0, 0.5),
            (-1.0, f64::INFINITY),
            (0.5, f64::INFINITY),
            (2.0, f64::NEG_INFINITY),
            (f64::INFINITY, -1.0),
            (f64::NEG_INFINITY, 3.0),
            (f64::NEG_INFINITY, -3.0),
            (f64::NAN, 0.0),
            (1.0, f64::NAN),
        ];
        for (x, y) in cases {
            let (got, want) = (pow(x, y), x.powf(y));
            assert!(
                (got.is_nan() && want.is_nan()) || got.to_bits() == want.to_bits(),
                "pow({x:e}, {y:e}) = {got:e}, the library gives {want:e}"
            );
        }
    }
}
