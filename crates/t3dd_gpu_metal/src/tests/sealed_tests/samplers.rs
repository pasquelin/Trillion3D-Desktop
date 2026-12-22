//! What a shader reads through a sampler of the layer
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/003-gpu-table-des-chemins-dec-142-dec-14.md` §3.7):
//! a small texture read on the card by a kernel and by a drawing, each value compared with the one
//! computed here from the description of the sampler.

use t3dd_gpu::conformance::{KERNEL_PUSH_BYTES, SealedKernel};
use t3dd_gpu::{
    BufferUsage, QueueRole, ResourceState, SamplerAddress, SamplerDesc, SamplerFilter, TextureDesc,
    TextureId, TextureUsage, ViewDesc, ViewResource,
};

use super::super::draw::{
    AFTER_COMPUTE, BLACK, COLOUR, DrawCard, ONE_TRIANGLE, case_of, cleared, copies_tape,
    kernel_bytes,
};
use super::super::{EXTENT, account, name, paths, run_tapes, served_until};

/// Fixed (test): the texels of a side of the texture read.
const SOURCE: u32 = 2;
/// Fixed (test): the texture read: its first channel lit in the second column, its second in the
/// second row, so that a reading along one axis never hides one along the other.
const TEXELS: [u8; 16] = [
    0, 0, 0, 255, 255, 0, 0, 255, //
    0, 255, 0, 255, 255, 255, 0, 255,
];
/// Fixed (test): the readings along each axis of a dispatch.
const READINGS: u32 = 4;
/// Fixed (test): the readings of a dispatch.
const READINGS_SQUARED: u32 = READINGS * READINGS;
/// Fixed (test): the starts and the steps of the readings, from 0 to 1 across the texture: before
/// its first edge, then up to its second, half a texel apart (magnified); then a texel and a half
/// apart, past its second edge (minified). None falls on the border of two texels.
const WALKS: [(f32, f32, Reading); 3] = [
    (-0.875, 0.25, Reading::Magnified),
    (0.125, 0.25, Reading::Magnified),
    (0.125, 0.75, Reading::Minified),
];
/// Fixed (test): the filters, and what a sampler does past the edge.
const FILTERS: [SamplerFilter; 2] = [SamplerFilter::Nearest, SamplerFilter::Linear];
/// See [`FILTERS`].
const ADDRESSES: [SamplerAddress; 3] = [
    SamplerAddress::Clamp,
    SamplerAddress::Repeat,
    SamplerAddress::Mirror,
];

/// Fixed (format): where the start of the readings is in the block of pushed data, the step after
/// it: past the four words and the case.
const WALK_AT: usize = 20;

/// Which filter of a sampler a reading goes through.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Reading {
    /// Its texels larger than the distance between two readings.
    Magnified,
    /// Its texels smaller.
    Minified,
}

/// The light, 0 or 1, of the texel `at` along an axis, whose second texel alone is lit, past the
/// edge as `address` says.
fn light(at: f32, address: SamplerAddress) -> f32 {
    let side = SOURCE as f32;
    let inside = match address {
        SamplerAddress::Clamp => at.clamp(0.0, side - 1.0),
        SamplerAddress::Repeat => at.rem_euclid(side),
        SamplerAddress::Mirror => {
            let twice = at.rem_euclid(2.0 * side);
            twice.min(2.0 * side - 1.0 - twice)
        }
    };
    if inside >= 1.0 { 1.0 } else { 0.0 }
}

/// What a reading at `at`, from 0 to 1 across the texture, gives along an axis, scaled to 0..255.
fn expected(filter: SamplerFilter, address: SamplerAddress, at: f32) -> u8 {
    let texel = at * SOURCE as f32;
    let read = match filter {
        SamplerFilter::Nearest => light(texel.floor(), address),
        SamplerFilter::Linear => {
            // The centre of a texel is half a texel past its first edge.
            let before = (texel - 0.5).floor();
            let weight = texel - 0.5 - before;
            light(before, address) * (1.0 - weight) + light(before + 1.0, address) * weight
        }
    };
    (read * 255.0).round() as u8
}

/// The block of pushed data of `sample_case`: `words`, the case `target`, the start and the step.
fn walk_bytes(
    words: [u32; 4],
    target: u32,
    start: f32,
    step: f32,
) -> [u8; KERNEL_PUSH_BYTES as usize] {
    let mut bytes = kernel_bytes(words, target);
    bytes[WALK_AT..WALK_AT + 4].copy_from_slice(&start.to_le_bytes());
    bytes[WALK_AT + 4..WALK_AT + 8].copy_from_slice(&step.to_le_bytes());
    bytes
}

/// The texture read, written on the card, and the case of its view.
fn source(draw: &DrawCard) -> (TextureId, u32) {
    let device = draw.device();
    let texture = device
        .create_texture(
            &TextureDesc::one_level(
                [SOURCE, SOURCE],
                COLOUR,
                TextureUsage::SHADER_READ.with(TextureUsage::COPY_DESTINATION),
                account(),
                name(),
            ),
            None,
        )
        .unwrap_or_else(|error| panic!("a texture: {error:?}"));
    let case = case_of(
        device,
        ViewDesc {
            resource: ViewResource::Texture(texture),
            writable: false,
        },
    );
    served_until(
        || device.serve_objects(),
        "the texture becomes resident",
        || device.texture_state(texture) == ResourceState::Ready,
    );
    let lease = draw.lease();
    let tape = copies_tape(device, QueueRole::Main, lease.pass_region(), |pass| {
        assert_eq!(
            pass.upload_texels(&TEXELS, texture, [SOURCE, SOURCE], COLOUR),
            Ok(())
        );
    });
    run_tapes(device, &[&tape], Some(lease));
    (texture, case)
}

/// The case of a sampler of `desc`.
fn sampler(draw: &DrawCard, desc: SamplerDesc) -> u32 {
    draw.device()
        .create_sampler(&desc)
        .unwrap_or_else(|error| panic!("a sampler: {error:?}"))
        .index()
        .0
}

/// `a_reading_follows_the_description_of_its_sampler` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/003-gpu-table-des-chemins-dec-142-dec-14.md` §3.7):
/// a texture of two texels a side read by a kernel through a sampler of every filter and every
/// address across and down, inside it and past its edges, magnified then minified: every value read
/// is the one computed from the description. The filter the reading does not go through is the other
/// one, and the address across and down differ in most, so that two fields exchanged show. On each
/// path. Faults seen failing: the neutral sampler left in the case; the filters of magnification and
/// of minification exchanged; the addresses across and down exchanged.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_reading_follows_the_description_of_its_sampler() {
    for api in paths() {
        let Some(mut draw) = DrawCard::open(api) else {
            continue;
        };
        let (_, texture) = source(&draw);
        let pipeline = draw.kernel(SealedKernel::SampleCase);
        let read = draw
            .card
            .buffer(BufferUsage::SHADER_WRITE.with(BufferUsage::COPY_SOURCE));
        let target = draw.view(read);
        for (start, step, reading) in WALKS {
            for filter in FILTERS {
                let other = match filter {
                    SamplerFilter::Nearest => SamplerFilter::Linear,
                    SamplerFilter::Linear => SamplerFilter::Nearest,
                };
                let (magnify, minify) = match reading {
                    Reading::Magnified => (filter, other),
                    Reading::Minified => (other, filter),
                };
                for address_u in ADDRESSES {
                    for address_v in ADDRESSES {
                        let desc = SamplerDesc {
                            magnify,
                            minify,
                            address_u,
                            address_v,
                            ..SamplerDesc::default()
                        };
                        let words = [READINGS, texture, sampler(&draw, desc), 0];
                        let lease = draw.lease();
                        let tape = draw.compute(lease.pass_region(), |pass| {
                            assert_eq!(pass.set_pipeline(pipeline), Ok(()));
                            let push = walk_bytes(words, target, start, step);
                            assert_eq!(pass.push_data(&push), Ok(()));
                            pass.dispatch([READINGS, READINGS, 1]);
                        });
                        draw.submit(&[&tape], lease);
                        let got = draw.card.buffer_words(
                            AFTER_COMPUTE,
                            read,
                            u64::from(READINGS_SQUARED),
                        );
                        let at = |index: u32| start + step * index as f32;
                        let want: Vec<u32> = (0..READINGS_SQUARED)
                            .map(|index| {
                                let across = expected(filter, address_u, at(index % READINGS));
                                let down = expected(filter, address_v, at(index / READINGS));
                                u32::from(across) | u32::from(down) << 8
                            })
                            .collect();
                        assert_eq!(got, want, "{api:?}: {desc:?}, {reading:?} from {start}");
                    }
                }
            }
        }
    }
}

/// `a_stretched_image_follows_its_sampler` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/003-gpu-table-des-chemins-dec-142-dec-14.md` §3.7):
/// a texture of two texels a side drawn over a target of four, through a nearest sampler, then
/// through a linear one: every texel is the one computed. On each path. Fault seen failing: the
/// neutral sampler left in the case, the linear image nearest.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_stretched_image_follows_its_sampler() {
    for api in paths() {
        let Some(mut draw) = DrawCard::open(api) else {
            continue;
        };
        let (_, texture) = source(&draw);
        let pipeline = draw.pipeline(&draw.shaders.stretch(COLOUR, name(), account()));
        for filter in FILTERS {
            let target = draw.target();
            draw.card.settle();
            let desc = SamplerDesc {
                magnify: filter,
                ..SamplerDesc::default()
            };
            let words = [texture, sampler(&draw, desc), EXTENT[0], EXTENT[1]];
            let lease = draw.lease();
            let colors = [cleared(target, BLACK.0)];
            let tape = draw.render(lease.pass_region(), (&colors, None), |pass| {
                assert_eq!(pass.set_pipeline(pipeline), Ok(()));
                assert_eq!(pass.push_data(&kernel_bytes(words, 0)), Ok(()));
                pass.draw(&ONE_TRIANGLE);
            });
            draw.submit(&[&tape], lease);
            let at = |index: u32, side: u32| (index as f32 + 0.5) / side as f32;
            let want: Vec<u8> = (0..EXTENT[1])
                .flat_map(|row| (0..EXTENT[0]).map(move |column| (row, column)))
                .flat_map(|(row, column)| {
                    let across = expected(filter, SamplerAddress::Clamp, at(column, EXTENT[0]));
                    let down = expected(filter, SamplerAddress::Clamp, at(row, EXTENT[1]));
                    [across, down, 0, u8::MAX]
                })
                .collect();
            assert_eq!(draw.texels(target), want, "{api:?}: {filter:?}");
        }
    }
}
