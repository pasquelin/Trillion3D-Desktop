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
use crate::shaders::{FLAG_DITHER, FLAG_EXACT_READ, FLAG_NEUTRAL_CURVE};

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

/// The colour the pass reads under `pixel`, before it cleans it, in a texture of `size` whose texels
/// are `colors` by rows: the texel of that place, or, stretched, the four around it, each by its
/// nearness, none past half a texel inside the part drawn.
pub(crate) fn read(
    push: &FinalPassPush,
    (size, colors): ([u32; 2], &[[f32; AXES]]),
    pixel: [u32; 2],
) -> [f32; AXES] {
    let texel =
        |[x, y]: [u32; 2]| colors[(y.min(size[1] - 1) * size[0] + x.min(size[0] - 1)) as usize];
    if push.flags & FLAG_EXACT_READ != 0 {
        return texel(pixel);
    }
    // Along each axis: the first texel of the two, and the part of the second.
    let [across, down] = core::array::from_fn(|axis| {
        let at = (pixel[axis] as f32 + 0.5) * push.source_scale[axis];
        let from_center = at.clamp(0.5, push.source_size[axis] as f32 - 0.5) - 0.5;
        (from_center.floor() as u32, from_center.fract())
    });
    let row = |y: u32| {
        let (left, right) = (texel([across.0, y]), texel([across.0 + 1, y]));
        core::array::from_fn(|part| left[part] + (right[part] - left[part]) * across.1)
    };
    let (above, below): ([f32; AXES], [f32; AXES]) = (row(down.0), row(down.0 + 1));
    core::array::from_fn(|part| above[part] + (below[part] - above[part]) * down.1)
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
    // The light the curve encodes, 1 its white or its peak.
    let (light, curve, steps) = match profile {
        FinalProfile::ExtendedLinear => return light,
        FinalProfile::Sdr => (light, TransferCurve::Srgb, STEPS_8_BITS),
        FinalProfile::Hdr10Pq => (
            wide(light).map(|part| part / PQ_PEAK),
            TransferCurve::Pq,
            STEPS_10_BITS,
        ),
        FinalProfile::Hlg => (wide(light), TransferCurve::Hlg, STEPS_10_BITS),
    };
    let shift = if push.flags & FLAG_DITHER == 0 {
        0.0
    } else {
        (pattern(pixel) - 0.5) / steps
    };
    light.map(|part| {
        let signal = curve.encode(part);
        // Exact black and exact white stay, told by the light: the signal of white comes a rounding
        // under 1.
        if part > 0.0 && part < 1.0 {
            signal + shift
        } else {
            signal
        }
    })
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
