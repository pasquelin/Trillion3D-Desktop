//! Colour transfer curves: from linear light to an encoded signal and back.
//!
//! The name of the curves, [`TransferCurve`], belongs to the foundation types, where the
//! colour spaces that carry it are labelled; this module gives their maths, through
//! [`TransferMath`]. The matrices between colour spaces come with the work package that needs
//! them.
//!
//! What each curve reads and writes:
//!
//! - [`TransferCurve::Srgb`] (IEC 61966-2-1): a straight segment near black, then a power of
//!   1/2.4; mirrored for negative values, as extended sRGB does.
//! - [`TransferCurve::Pq`], the perceptual quantiser (SMPTE ST 2084), for high dynamic range:
//!   linear light in units of 10 000 cd/m², 1.0 being 10 000 cd/m². The standard defines both
//!   the light and the signal on [0, 1]: both directions bound their input to it, so light
//!   above the 10 000 cd/m² peak encodes as the peak and comes back as the peak, and a NaN
//!   is taken as zero.
//! - [`TransferCurve::Hlg`], hybrid log-gamma (ITU-R BT.2100), for high dynamic range: scene
//!   light in [0, 1]; negative values are taken as zero.
//! - [`TransferCurve::Linear`]: the signal is the linear value.

pub use t3dd_base::TransferCurve;

use crate::transcendental;

/// The maths of a transfer curve.
pub trait TransferMath {
    /// The signal that encodes the linear value `linear`.
    #[must_use]
    fn encode(self, linear: f32) -> f32;
    /// The linear value that the signal `encoded` encodes.
    #[must_use]
    fn decode(self, encoded: f32) -> f32;
}

/// Fixed (standard): the linear value under which sRGB is a straight segment
/// (IEC 61966-2-1).
const SRGB_LINEAR_KNEE: f32 = 0.003_130_8;
/// Fixed (standard): the slope of the straight segment of sRGB (IEC 61966-2-1).
const SRGB_SLOPE: f32 = 12.92;
/// Fixed (standard): the offset of the power part of sRGB (IEC 61966-2-1).
const SRGB_OFFSET: f32 = 0.055;
/// Fixed (standard): the exponent of the power part of sRGB (IEC 61966-2-1).
const SRGB_EXPONENT: f32 = 2.4;
/// Fixed (standard): the encoded value under which decoding sRGB is straight
/// (IEC 61966-2-1).
const SRGB_ENCODED_KNEE: f32 = 0.040_45;

/// Fixed (standard): m₁ of the perceptual quantiser, as SMPTE ST 2084 gives it in a fraction.
const PQ_M1: f32 = 2_610.0 / 16_384.0;
/// Fixed (standard): m₂ of the perceptual quantiser, as SMPTE ST 2084 gives it in a fraction.
const PQ_M2: f32 = 2_523.0 / 4_096.0 * 128.0;
/// Fixed (standard): c₁ of the perceptual quantiser, as SMPTE ST 2084 gives it in a fraction.
const PQ_C1: f32 = 3_424.0 / 4_096.0;
/// Fixed (standard): c₂ of the perceptual quantiser, as SMPTE ST 2084 gives it in a fraction.
const PQ_C2: f32 = 2_413.0 / 4_096.0 * 32.0;
/// Fixed (standard): c₃ of the perceptual quantiser, as SMPTE ST 2084 gives it in a fraction.
const PQ_C3: f32 = 2_392.0 / 4_096.0 * 32.0;

/// Fixed (standard): the scene light under which hybrid log-gamma is a square root, 1/12
/// (ITU-R BT.2100).
const HLG_KNEE: f32 = 1.0 / HLG_LOG_SCALE;
/// Fixed (standard): the factor of the scene light under the square root of the lower part of
/// hybrid log-gamma, √(3·E) (ITU-R BT.2100).
const HLG_ROOT_SCALE: f32 = 3.0;
/// Fixed (standard): the factor of the scene light inside the logarithm of the upper part of
/// hybrid log-gamma, ln(12·E − b); its inverse is the knee (ITU-R BT.2100).
const HLG_LOG_SCALE: f32 = 12.0;
/// Fixed (standard): a, the factor of the logarithm of hybrid log-gamma (ITU-R BT.2100).
const HLG_A: f32 = 0.178_832_77;
/// Fixed (standard): b, the offset inside the logarithm of hybrid log-gamma, 1 − 4·a
/// (ITU-R BT.2100).
const HLG_B: f32 = 0.284_668_92;
/// Fixed (standard): c, the offset after the logarithm of hybrid log-gamma, 0.5 − a·ln(4·a)
/// (ITU-R BT.2100 gives 0.55991073; the `f32` nearest to it is written with one digit less).
const HLG_C: f32 = 0.559_910_7;
/// Fixed (standard): the encoded value at the knee of hybrid log-gamma, √(3 · 1/12)
/// (ITU-R BT.2100).
const HLG_ENCODED_KNEE: f32 = 0.5;

impl TransferMath for TransferCurve {
    fn encode(self, linear: f32) -> f32 {
        match self {
            Self::Srgb => mirrored(linear, srgb_encode),
            Self::Pq => {
                let p = transcendental::pow_f32(within_unit(linear), PQ_M1);
                transcendental::pow_f32((PQ_C1 + PQ_C2 * p) / (1.0 + PQ_C3 * p), PQ_M2)
            }
            Self::Hlg => {
                let e = linear.max(0.0);
                if e <= HLG_KNEE {
                    (HLG_ROOT_SCALE * e).sqrt()
                } else {
                    HLG_A * transcendental::ln_f32(HLG_LOG_SCALE * e - HLG_B) + HLG_C
                }
            }
            Self::Linear => linear,
        }
    }

    fn decode(self, encoded: f32) -> f32 {
        match self {
            Self::Srgb => mirrored(encoded, srgb_decode),
            Self::Pq => {
                // Beyond about 1.992 the denominator below would turn negative.
                let e = transcendental::pow_f32(within_unit(encoded), 1.0 / PQ_M2);
                let numerator = (e - PQ_C1).max(0.0);
                transcendental::pow_f32(numerator / (PQ_C2 - PQ_C3 * e), 1.0 / PQ_M1)
            }
            Self::Hlg => {
                let e = encoded.max(0.0);
                if e <= HLG_ENCODED_KNEE {
                    e * e / HLG_ROOT_SCALE
                } else {
                    (transcendental::exp_f32((e - HLG_C) / HLG_A) + HLG_B) / HLG_LOG_SCALE
                }
            }
            Self::Linear => encoded,
        }
    }
}

/// `value` bounded to [0, 1], the range of SMPTE ST 2084 for the light and for the signal;
/// a NaN gives 0, as HLG takes it (`clamp` would keep the NaN).
#[inline]
fn within_unit(value: f32) -> f32 {
    if value >= 0.0 { value.min(1.0) } else { 0.0 }
}

/// `curve` applied to the magnitude of `value`, its sign kept.
#[inline]
fn mirrored(value: f32, curve: fn(f32) -> f32) -> f32 {
    curve(value.abs()).copysign(value)
}

fn srgb_encode(linear: f32) -> f32 {
    if linear <= SRGB_LINEAR_KNEE {
        linear * SRGB_SLOPE
    } else {
        (1.0 + SRGB_OFFSET) * transcendental::pow_f32(linear, 1.0 / SRGB_EXPONENT) - SRGB_OFFSET
    }
}

fn srgb_decode(encoded: f32) -> f32 {
    if encoded <= SRGB_ENCODED_KNEE {
        encoded / SRGB_SLOPE
    } else {
        transcendental::pow_f32((encoded + SRGB_OFFSET) / (1.0 + SRGB_OFFSET), SRGB_EXPONENT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CURVES: [TransferCurve; 4] = [
        TransferCurve::Srgb,
        TransferCurve::Pq,
        TransferCurve::Hlg,
        TransferCurve::Linear,
    ];

    #[test]
    fn decode_undoes_encode() {
        for curve in CURVES {
            for i in 0..=1_000_u16 {
                let linear = f32::from(i) / 1_000.0;
                let back = curve.decode(curve.encode(linear));
                assert!(
                    (back - linear).abs() <= 1.0e-5 + linear * 1.0e-4,
                    "{curve:?}: {linear} comes back as {back}"
                );
            }
        }
    }

    #[test]
    fn published_points() {
        // sRGB: mid grey of the signal; PQ: 100 cd/m² encodes to about 0.508; HLG: the knee
        // and the top.
        assert!((TransferCurve::Srgb.decode(0.5) - 0.214_041_14).abs() < 1.0e-6);
        assert!((TransferCurve::Pq.encode(0.01) - 0.508_078).abs() < 1.0e-4);
        assert!((TransferCurve::Hlg.encode(1.0 / 12.0) - 0.5).abs() < 1.0e-6);
        assert!((TransferCurve::Hlg.encode(1.0) - 1.0).abs() < 1.0e-5);
        assert_eq!(
            TransferCurve::Pq.encode(0.0),
            transcendental::pow_f32(PQ_C1, PQ_M2)
        );
    }

    #[test]
    fn pq_decodes_only_its_signal_range() {
        let top = TransferCurve::Pq.decode(1.0);
        assert!((top - 1.0).abs() < 1.0e-5);
        for beyond in [1.5, 1.992, 2.0, 10.0, f32::INFINITY] {
            assert_eq!(TransferCurve::Pq.decode(beyond), top, "signal {beyond}");
        }
        assert_eq!(
            TransferCurve::Pq.decode(-1.0),
            TransferCurve::Pq.decode(0.0)
        );
        assert_eq!(
            TransferCurve::Pq.decode(f32::NAN),
            TransferCurve::Pq.decode(0.0)
        );
    }

    #[test]
    fn pq_encodes_only_its_light_range() {
        let peak = TransferCurve::Pq.encode(1.0);
        for beyond in [1.5, 2.0, 100.0, f32::INFINITY] {
            assert_eq!(TransferCurve::Pq.encode(beyond), peak, "light {beyond}");
        }
        assert_eq!(
            TransferCurve::Pq.encode(f32::NAN),
            TransferCurve::Pq.encode(0.0)
        );
        // Above the peak, the round trip gives the peak back: written in the module's doc.
        let back = TransferCurve::Pq.decode(TransferCurve::Pq.encode(4.0));
        assert_eq!(back, TransferCurve::Pq.decode(peak));
    }

    #[test]
    fn srgb_keeps_the_sign() {
        assert_eq!(
            TransferCurve::Srgb.encode(-0.5),
            -TransferCurve::Srgb.encode(0.5)
        );
    }
}
