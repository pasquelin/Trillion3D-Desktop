//! Floats of 16 bits (IEEE 754 binary16), the one writing of their conversion: the texels of a
//! texture of half floats, the texture coordinates and the colours of a vertex, the bound of a
//! displacement are stored in them.

/// Fixed (standard): the bits of the mantissa of a float of 32 bits.
const F32_MANTISSA_BITS: u32 = f32::MANTISSA_DIGITS - 1;
/// Fixed (standard): the bits of the mantissa of a float of 16 bits.
const F16_MANTISSA_BITS: u32 = 10;
/// Fixed (standard): the bias of the exponent of a float of 32 bits.
const F32_EXPONENT_BIAS: i32 = f32::MAX_EXP - 1;
/// Fixed (standard): the bias of the exponent of a float of 16 bits.
const F16_EXPONENT_BIAS: i32 = 15;
/// Fixed (standard): the exponent field of a float of 32 bits, all ones (infinity, NaN).
const F32_EXPONENT_FULL: u32 = 0xff;
/// Fixed (standard): the exponent field of a float of 16 bits, all ones (infinity, NaN).
const F16_EXPONENT_FULL: u32 = 0x1f;
/// Fixed (standard): the value of the lowest bit of a subnormal float of 16 bits, 2^-24.
const F16_SUBNORMAL_UNIT: f32 = 5.960_464_5e-8;
/// Fixed (standard): the largest finite float of 16 bits.
pub const F16_MAX: f32 = 65_504.0;

/// The bits of `value` as a float of 16 bits, rounded to the nearest, to even at a tie, as a
/// graphics card converts; past the largest finite value, the infinity of its sign; a NaN stays a
/// NaN.
#[must_use]
pub fn to_half(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = (bits >> (u32::BITS - u16::BITS)) & (1 << (u16::BITS - 1));
    let exponent_field = (bits >> F32_MANTISSA_BITS) & F32_EXPONENT_FULL;
    let mantissa = bits & ((1 << F32_MANTISSA_BITS) - 1);
    let full = F16_EXPONENT_FULL << F16_MANTISSA_BITS;
    if exponent_field == F32_EXPONENT_FULL {
        // Infinity keeps a zero mantissa; a NaN keeps its quiet bit.
        let nan = if mantissa == 0 {
            0
        } else {
            1 << (F16_MANTISSA_BITS - 1)
        };
        return narrow(sign | full | nan);
    }
    let exponent = exponent_field as i32 - F32_EXPONENT_BIAS + F16_EXPONENT_BIAS;
    if exponent >= F16_EXPONENT_FULL as i32 {
        return narrow(sign | full);
    }
    // The bits of the mantissa a float of 16 bits drops.
    let dropped = F32_MANTISSA_BITS - F16_MANTISSA_BITS;
    if exponent <= 0 {
        // Too small for a normal number: a subnormal, its implicit bit shifted in, or zero; a
        // carry gives the smallest normal number, which the bits already say.
        let shift = (dropped as i32 + 1 - exponent).min(u32::BITS as i32 - 1) as u32;
        let implicit = if exponent_field == 0 {
            0
        } else {
            1 << F32_MANTISSA_BITS
        };
        return narrow(sign | shifted_to_nearest(mantissa | implicit, shift));
    }
    // The exponent and the mantissa rounded together: a carry moves the exponent, and past the
    // largest number gives the infinity.
    let rounded = shifted_to_nearest(((exponent as u32) << F32_MANTISSA_BITS) | mantissa, dropped);
    narrow(sign | rounded)
}

/// The value of the float of 16 bits `bits`, exactly.
#[must_use]
pub fn from_half(bits: u16) -> f32 {
    let bits = u32::from(bits);
    let sign = (bits >> (u16::BITS - 1)) << (u32::BITS - 1);
    let exponent = (bits >> F16_MANTISSA_BITS) & F16_EXPONENT_FULL;
    let mantissa = bits & ((1 << F16_MANTISSA_BITS) - 1);
    let widened = mantissa << (F32_MANTISSA_BITS - F16_MANTISSA_BITS);
    if exponent == 0 {
        let magnitude = mantissa as f32 * F16_SUBNORMAL_UNIT;
        return f32::from_bits(sign | magnitude.to_bits());
    }
    if exponent == F16_EXPONENT_FULL {
        return f32::from_bits(sign | (F32_EXPONENT_FULL << F32_MANTISSA_BITS) | widened);
    }
    let rebased = (exponent as i32 - F16_EXPONENT_BIAS + F32_EXPONENT_BIAS) as u32;
    f32::from_bits(sign | (rebased << F32_MANTISSA_BITS) | widened)
}

/// `value` shifted right by `shift` bits (1 to 31), rounded to the nearest, to even at a tie.
fn shifted_to_nearest(value: u32, shift: u32) -> u32 {
    let kept = value >> shift;
    let rest = value & ((1 << shift) - 1);
    let tie = 1 << (shift - 1);
    if rest > tie || (rest == tie && kept & 1 != 0) {
        kept + 1
    } else {
        kept
    }
}

/// The low 16 bits of `bits`, which hold a float of 16 bits.
fn narrow(bits: u32) -> u16 {
    (bits & u32::from(u16::MAX)) as u16
}

#[cfg(test)]
mod tests {
    use super::{F16_MAX, from_half, to_half};

    /// Every float of 16 bits but the NaNs goes through the widening and back unchanged.
    #[test]
    fn every_half_round_trips() {
        for bits in 0..=u16::MAX {
            let value = from_half(bits);
            if value.is_nan() {
                assert!(from_half(to_half(value)).is_nan());
                continue;
            }
            assert_eq!(to_half(value), bits, "{bits:#06x}");
        }
    }

    /// The conversion rounds to the nearest, to even at a tie, gives a subnormal below the normal
    /// numbers, overflows to the infinity of its sign, and keeps a NaN.
    #[test]
    fn conversion_rounds_to_nearest_even() {
        // 1 + 2^-11 lies halfway between 1 and 1 + 2^-10: to even, 1.
        assert_eq!(to_half(1.0 + 2.0_f32.powi(-11)), 0x3C00);
        // 1 + 3 × 2^-11 lies halfway between 1 + 2^-10 and 1 + 2^-9: to even, the latter.
        assert_eq!(to_half(1.0 + 3.0 * 2.0_f32.powi(-11)), 0x3C02);
        assert_eq!(to_half(0.7), 0x399A);
        assert_eq!(from_half(to_half(F16_MAX)), F16_MAX);
        assert_eq!(to_half(65_519.0), 0x7BFF);
        assert_eq!(to_half(65_520.0), 0x7C00);
        assert_eq!(to_half(1.0e6), 0x7C00);
        assert_eq!(to_half(-1.0e6), 0xFC00);
        assert_eq!(to_half(2.0_f32.powi(-20)), 0x0010);
        assert_eq!(to_half(1.5 * 2.0_f32.powi(-24)), 0x0002);
        assert_eq!(to_half(2.0_f32.powi(-25)), 0);
        assert_eq!(from_half(to_half(-1.0e-9)), -0.0);
        assert_eq!(from_half(to_half(f32::MIN_POSITIVE)), 0.0);
        assert_eq!(to_half(f32::NAN) & 0x7E00, 0x7E00);
    }
}
