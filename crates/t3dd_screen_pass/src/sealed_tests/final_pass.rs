//! What the programs of the final pass write (PF.7, PF.8, PF.20), against the calculation of the
//! processor. Each test says the fault that turns it red.

use t3dd_base::ColorSpace;
use t3dd_base::TransferCurve;
use t3dd_gpu::TextureFormat;
use t3dd_math::AXES;
use t3dd_math::color::TransferMath as _;
use t3dd_present::{FinalProfile, StretchFilter};

use super::{Card, Picture, colors_of_bgra8, colors_of_half, pushed};
use crate::pass::{SourceSpace, push_of};
use crate::reference::{read, written};
use crate::shaders::generated::FinalPassPush;
use crate::shaders::{FLAG_DITHER, FLAG_EXACT_READ, FLAG_NEUTRAL_CURVE};

/// Fixed (standard): one step of an output of 8 bits.
const STEP: f32 = 1.0 / 255.0;
/// Fixed (test): what the arithmetic of the card and of the processor may differ by, past a step.
const ROUNDING: f32 = 1.0e-4;
/// Fixed (test): the light of the brightest pixel of the ramps.
const BRIGHTEST: f32 = 16.0;
/// Fixed (test): the light of a white sheet on a screen of the perceptual quantiser, in cd/m² (ITU-R
/// BT.2408).
const PQ_PAPER_WHITE: f32 = 203.0;

/// A ramp of a painted colour, from black to `BRIGHTEST`.
fn ramp() -> Picture {
    let size = [256, 4];
    Picture::of(size, |[x, y]| {
        let light = BRIGHTEST * x as f32 / (size[0] - 1) as f32;
        // The hue turns from one row to the next.
        let mut color = [light, light * 0.5, light * 0.2];
        color.rotate_right(usize::try_from(y).unwrap_or(0) % AXES);
        color
    })
}

/// Fails unless each pixel of `seen` is, at most `far` apart, what the processor computes of `picture`
/// for `profile`.
#[track_caller]
fn same_as_the_processor(
    profile: FinalProfile,
    push: &FinalPassPush,
    picture: &Picture,
    seen: &[[f32; AXES]],
    far: f32,
) {
    assert_eq!(seen.len(), picture.colors.len());
    for ((pixel, source), seen) in picture.pixels().zip(seen) {
        let wanted = written(profile, push, source, pixel);
        for (seen, wanted) in seen.iter().zip(wanted) {
            assert!(
                seen.is_finite() && (seen - wanted).abs() <= far * wanted.abs().max(1.0),
                "{profile:?} at {pixel:?}, of {source:?}: {seen}, the processor says {wanted}"
            );
        }
    }
}

/// `final_pass_on_copy_writes_the_final_image`: a ramp from black to sixteen times white, in ACEScg,
/// with the neutral curve and the dither: the output of 8 bits is the one the processor computes, to one
/// step. Fault to be seen: the encoding of sRGB taken out.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn final_pass_on_copy_writes_the_final_image() {
    let Some(card) = Card::open() else {
        return;
    };
    let picture = ramp();
    let push = pushed(
        ColorSpace::AcesCg,
        FLAG_NEUTRAL_CURVE | FLAG_DITHER,
        picture.size,
    );
    let bytes = card.drawn(
        (FinalProfile::Sdr, TextureFormat::Bgra8Unorm),
        push,
        &picture,
        picture.size,
    );
    let seen = colors_of_bgra8(&bytes);
    same_as_the_processor(FinalProfile::Sdr, &push, &picture, &seen, STEP + ROUNDING);
}

/// `a_stretched_source_fills_the_output_on_the_card`: a source smaller than the output, then larger,
/// then the part drawn of a texture whose rest holds a light no pixel may show, each read by the
/// sampler of the module: every pixel is, to one step, the mix of texels the processor computes.
/// Faults to be seen: the sampler left at the nearest texel; the scale fixed at 1; the read not kept
/// half a texel inside the part drawn.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_stretched_source_fills_the_output_on_the_card() {
    /// Fixed (test): the light around the part drawn.
    const NOT_DRAWN: f32 = 64.0;
    let Some(card) = Card::open() else {
        return;
    };
    let space = SourceSpace::of(ColorSpace::LinearSrgb)
        .unwrap_or_else(|error| panic!("a linear space: {error}"));
    // The size of the texture, the part drawn, the output: each stretch a power of two, so that the
    // weights of the filter are exact on a card that rounds them.
    for (texture, part, output) in [
        ([8, 4], [8, 4], [64, 32]),
        ([32, 16], [32, 16], [16, 8]),
        ([8, 8], [6, 5], [48, 40]),
    ] {
        let picture = Picture::of(texture, |[x, y]| {
            if x < part[0] && y < part[1] {
                // Neighbours far apart, in numbers a half float holds.
                [(x * 5 + y * 3) % 8, (x * 3 + y * 7) % 8, (x + y) % 2 * 8]
                    .map(|light| light as f32 / 8.0)
            } else {
                [NOT_DRAWN; AXES]
            }
        });
        let push = push_of(&space, FLAG_NEUTRAL_CURVE | FLAG_DITHER, part, output);
        assert_eq!(push.flags & FLAG_EXACT_READ, 0, "a stretched read");
        let drawn = (FinalProfile::Sdr, TextureFormat::Bgra8Unorm);
        let seen = colors_of_bgra8(&card.drawn(drawn, push, &picture, output));
        // The stretch the picture must have, not the one the pass gave the card.
        let stretched = FinalPassPush {
            source_scale: core::array::from_fn(|axis| part[axis] as f32 / output[axis] as f32),
            ..push
        };
        let wanted = Picture::of(output, |pixel| {
            read(&stretched, (picture.size, &picture.colors), pixel)
        });
        same_as_the_processor(FinalProfile::Sdr, &push, &wanted, &seen, STEP + ROUNDING);
    }
}

/// `a_sharp_stretch_keeps_each_texel_a_square_on_the_card`: a source eight times smaller than the
/// output, read by the sharp sampler of the module: every pixel is that of the texel it lies in, none a
/// mix. Fault to be seen: the smooth sampler for both filters.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_sharp_stretch_keeps_each_texel_a_square_on_the_card() {
    /// Fixed (test): the pixels a texel covers along a side.
    const SQUARE: u32 = 8;
    let Some(card) = Card::open() else {
        return;
    };
    let space = SourceSpace::of(ColorSpace::LinearSrgb)
        .unwrap_or_else(|error| panic!("a linear space: {error}"));
    let light = |[x, y]: [u32; 2]| [((x + y) % 2) as f32; AXES];
    let size = [8, 4];
    let output = size.map(|side| side * SQUARE);
    let picture = Picture::of(size, light);
    let push = push_of(&space, 0, size, output);
    let drawn = (FinalProfile::Sdr, TextureFormat::Bgra8Unorm);
    let bytes = card.drawn_by(StretchFilter::Sharp, drawn, push, &picture, output);
    let wanted = Picture::of(output, |pixel| light(pixel.map(|at| at / SQUARE)));
    let seen = colors_of_bgra8(&bytes);
    same_as_the_processor(FinalProfile::Sdr, &push, &wanted, &seen, STEP + ROUNDING);
}

/// `every_transfer_matches_the_curves_of_the_engine`: the four programs, off screen in half floats, each
/// against the curves of the engine (`TransferCurve`), with no dither. Fault to be seen: the perceptual
/// quantiser given its light in cd/m², not over its peak.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn every_transfer_matches_the_curves_of_the_engine() {
    /// Fixed (test): what a half float under 1 and the powers of the card lose.
    const HALF_FLOAT: f32 = 2.0e-3;
    let Some(card) = Card::open() else {
        return;
    };
    let picture = ramp();
    for profile in FinalProfile::ALL.iter() {
        let mut push = pushed(ColorSpace::Rec2020Linear, 0, picture.size);
        if *profile == FinalProfile::Hdr10Pq {
            push.paper_white = PQ_PAPER_WHITE;
        }
        let bytes = card.drawn(
            (*profile, TextureFormat::Rgba16Float),
            push,
            &picture,
            picture.size,
        );
        same_as_the_processor(
            *profile,
            &push,
            &picture,
            &colors_of_half(&bytes),
            HALF_FLOAT,
        );
    }
}

/// `a_slow_gradient_shows_no_band`: a gradient of five steps over 1 024 pixels: the mean of each block
/// follows the exact value to a quarter of a step, where a gradient cut into steps misses it by a half;
/// two images are the same to the bit; exact black and exact white stay. Faults to be seen: the dither
/// taken out; the pattern moved by the number of the image; white told by its signal, not its light.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_slow_gradient_shows_no_band() {
    /// Fixed (test): the sides of a block.
    const BLOCK: u32 = 8;
    /// Fixed (test): the first signal of the gradient, and how far it goes.
    const SIGNALS: [f32; 2] = [0.2, 0.02];
    let Some(card) = Card::open() else {
        return;
    };
    let size = [1_024, BLOCK];
    let signal = |x: u32| SIGNALS[0] + SIGNALS[1] * x as f32 / (size[0] - 1) as f32;
    let gradient = Picture::of(size, |[x, _]| [TransferCurve::Srgb.decode(signal(x)); AXES]);
    let push = pushed(ColorSpace::LinearSrgb, FLAG_DITHER, size);
    let output = (FinalProfile::Sdr, TextureFormat::Bgra8Unorm);
    let bytes = card.drawn(output, push, &gradient, size);
    let seen = colors_of_bgra8(&bytes);
    for block in (0..size[0]).step_by(BLOCK as usize) {
        let (mut mean, mut exact) = (0.0, 0.0);
        for (([x, _], _), seen) in gradient.pixels().zip(&seen) {
            if (block..block + BLOCK).contains(&x) {
                mean += seen[0];
                exact += signal(x);
            }
        }
        let pixels = (BLOCK * BLOCK) as f32;
        assert!(
            ((mean - exact) / pixels).abs() <= 0.25 * STEP,
            "the block at {block}: {} for {}",
            mean / pixels,
            exact / pixels
        );
    }
    assert!(
        card.drawn(output, push, &gradient, size) == bytes,
        "a still view stays still"
    );
    // White where the pattern is lowest, the first pixel: a signal a rounding under 1 would move there.
    let ends = Picture::of(size, |[x, _]| [((x + 1) % 2) as f32; AXES]);
    let seen = colors_of_bgra8(&card.drawn(output, push, &ends, size));
    assert!(seen == ends.colors, "exact black and exact white");
}

/// `a_value_not_finite_never_reaches_the_screen`: a value that is no number, infinite ones and negative
/// ones, alone and beside others, in a space whose matrix subtracts: every pixel is finite and is what
/// the processor computes. Fault to be seen: the cleaning taken out, an infinite light turned black by
/// the matrix.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_value_not_finite_never_reaches_the_screen() {
    let Some(card) = Card::open() else {
        return;
    };
    let parts = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        -1.0,
        0.0,
        0.5,
        2.0,
    ];
    let part = |rank: u32| parts[usize::try_from(rank).unwrap_or(0) % parts.len()];
    let count = t3dd_base::saturated_u32(parts.len());
    // Every pair of them, the third part following the first.
    let picture = Picture::of([count, count], |[x, y]| [part(x), part(y), part(x + 1)]);
    for flags in [FLAG_NEUTRAL_CURVE, 0] {
        let push = pushed(ColorSpace::AcesCg, flags, picture.size);
        // Half floats, which would show a value that is not finite, as an output of 8 bits hides it.
        let bytes = card.drawn(
            (FinalProfile::Sdr, TextureFormat::Rgba16Float),
            push,
            &picture,
            picture.size,
        );
        let seen = colors_of_half(&bytes);
        same_as_the_processor(FinalProfile::Sdr, &push, &picture, &seen, 2.0 * STEP);
    }
}
