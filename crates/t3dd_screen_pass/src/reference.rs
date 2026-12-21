//! The final pass computed by the processor, for the tests only: what the shader must give, from the
//! maths of the engine (`t3dd_math`) and the published formula of the curve.
//!
//! Never a fallback: without its shader, a window keeps its copy (PF.17 (e)).

use t3dd_base::TransferCurve;
use t3dd_math::color::TransferMath as _;
use t3dd_math::color_space::linear_matrix;
use t3dd_math::half::F16_MAX;
use t3dd_math::{AXES, Vec3};
use t3dd_present::FinalProfile;

use crate::shaders::generated::FinalPassPush;
use crate::shaders::{FLAG_DITHER, FLAG_NEUTRAL_CURVE};

/// Fixed (standard): the reflection at normal incidence of a common matter, which the neutral curve
/// takes off, and the darkest colour it takes it whole from (Khronos PBR Neutral).
const REFLECTION: f32 = 0.04;
/// Fixed (standard): where the neutral curve starts to soften, 0.8 less the reflection.
const SOFTENS_FROM: f32 = 0.8 - REFLECTION;
/// Fixed (standard): how fast the neutral curve turns a highlight to white.
const TO_WHITE: f32 = 0.15;

/// Fixed (standard): the light of the signal 1 of the perceptual quantiser, in cd/m² (SMPTE ST 2084).
const PQ_PEAK: f32 = 10_000.0;

/// Fixed (standard): the steps of a signal of 8 bits.
const STEPS_8_BITS: f32 = 255.0;
/// Fixed (standard): the steps of a signal of 10 bits.
const STEPS_10_BITS: f32 = 1_023.0;

/// The neutral curve of Khronos, on a colour in linear Rec. 709 with no negative part.
pub(crate) fn neutral_curve(color: [f32; AXES]) -> [f32; AXES] {
    let [red, green, blue] = color;
    let least = red.min(green).min(blue);
    let taken = if least < 2.0 * REFLECTION {
        least - least * least / (4.0 * REFLECTION)
    } else {
        REFLECTION
    };
    let color = color.map(|part| part - taken);
    let peak = color[0].max(color[1]).max(color[2]);
    if peak < SOFTENS_FROM {
        return color;
    }
    let room = 1.0 - SOFTENS_FROM;
    let softened = 1.0 - room * room / (peak + room - SOFTENS_FROM);
    let to_white = 1.0 - 1.0 / (TO_WHITE * (peak - softened) + 1.0);
    color.map(|part| {
        let scaled = part * softened / peak;
        scaled + (softened - scaled) * to_white
    })
}

/// The fixed pattern of the dither at `pixel`, in [0, 1): interleaved gradient noise, whose mean over
/// a small block is one half.
pub(crate) fn pattern([x, y]: [u32; 2]) -> f32 {
    let line = 0.067_110_56 * x as f32 + 0.005_837_15 * y as f32;
    (52.982_918 * line.fract()).fract()
}

/// A part of a colour with no value that is not finite, and none past the largest half float.
fn cleaned(part: f32) -> f32 {
    if part.is_nan() {
        0.0
    } else {
        part.clamp(-F16_MAX, F16_MAX)
    }
}

/// The colour the pass writes at `pixel` for the colour `source` it reads there.
pub(crate) fn written(
    profile: FinalProfile,
    push: &FinalPassPush,
    source: [f32; AXES],
    pixel: [u32; 2],
) -> [f32; AXES] {
    let source = source.map(cleaned);
    let lines = [push.to_srgb_red, push.to_srgb_green, push.to_srgb_blue];
    let linear = lines
        .map(|line| (line[0] * source[0] + line[1] * source[1] + line[2] * source[2]).max(0.0));
    let toned = if push.flags & FLAG_NEUTRAL_CURVE == 0 {
        linear.map(|part| part.min(1.0))
    } else {
        neutral_curve(linear)
    };
    let light = toned.map(|part| part * push.paper_white);
    let (signal, steps) = match profile {
        FinalProfile::Sdr => (
            light.map(|part| TransferCurve::Srgb.encode(part)),
            Some(STEPS_8_BITS),
        ),
        FinalProfile::ExtendedLinear => (light, None),
        FinalProfile::Hdr10Pq => (
            wide(light).map(|part| TransferCurve::Pq.encode(part / PQ_PEAK)),
            Some(STEPS_10_BITS),
        ),
        FinalProfile::Hlg => (
            wide(light).map(|part| TransferCurve::Hlg.encode(part)),
            Some(STEPS_10_BITS),
        ),
    };
    match steps {
        Some(steps) if push.flags & FLAG_DITHER != 0 => {
            let shift = (pattern(pixel) - 0.5) / steps;
            signal.map(|part| {
                if part > 0.0 && part < 1.0 {
                    part + shift
                } else {
                    part
                }
            })
        }
        _ => signal,
    }
}

/// `color`, linear sRGB, on the primaries of Rec. 2020.
fn wide(color: [f32; AXES]) -> [f32; AXES] {
    linear_matrix(
        t3dd_base::ColorSpace::LinearSrgb,
        t3dd_base::ColorSpace::Rec2020Linear,
    )
    .unwrap_or_else(|| panic!("two spaces the engine knows"))
    .mul_vec3(Vec3::from_array(color))
    .to_array()
    .map(|part| part.max(0.0))
}
