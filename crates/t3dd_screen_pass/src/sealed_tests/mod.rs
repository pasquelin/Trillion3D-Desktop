//! The final pass on the card, each image compared with the calculation of the processor
//! (`reference`): the package of the sealed test shaders the tooling makes
//! (`dev.test_shaders.generate`), which compiles the programs from `tests/shaders/`, verified for
//! real under the key of the build. Each test is ignored by default and run by the step `sealed-draw`
//! of `tools/check.sh`; without the package or without an adapter at the floor it says it is skipped,
//! never fails; a package asked for whose files cannot be read fails it.
//!
//! No test reads the clock: a wait is bounded by `TEST_WAIT_LIMIT`, which only a hang reaches.

mod covers;
mod final_pass;

use t3dd_base::ColorSpace;
use t3dd_base::test_support::TEST_WAIT_LIMIT;
use t3dd_collections::{NameId, intern};
use t3dd_gpu::conformance::{SealedPackage, ServedCard};
use t3dd_gpu::{
    ColorAttachment, EXTENT_AXES, FixedState, LoadAction, PassHeader, PieceUse, PipelineDesc,
    PipelineFallbacks, PipelineId, PipelineKind, PipelineReads, RenderPassDesc, SealedArtifact,
    StageEntry, StoreAction, TARGET_SHAPE_COLORS, TargetShape, TextureFormat, TextureId,
    TextureRegion, TextureUsage, ViewDesc, ViewResource,
};
use t3dd_math::half::{from_half, to_half};
use t3dd_math::{AXES, VEC4_AXES};
use t3dd_present::{FinalProfile, StretchFilter};

use crate::pass::{SourceSpace, TRIANGLE, push_of};
use crate::shaders::FLAG_EXACT_READ;
use crate::shaders::generated::{FinalPassPush, SCREEN_PASS_FINAL_BGRA8};
use crate::state::stretched_samplers;

/// Fixed (test): the bytes of one upload or one reading back: the largest image of the tests.
const IMAGE_BYTES: u32 = 1 << 18;

/// An image of the tests: its colours by rows, and its size.
#[derive(Clone, Debug)]
struct Picture {
    size: [u32; EXTENT_AXES],
    colors: Vec<[f32; AXES]>,
}

impl Picture {
    /// The image of `size` whose pixel at each place is `color` of that place.
    fn of(size: [u32; EXTENT_AXES], color: impl Fn([u32; 2]) -> [f32; AXES]) -> Self {
        let [width, height] = size;
        let colors = (0..height)
            .flat_map(|y| (0..width).map(move |x| [x, y]))
            .map(color)
            .collect();
        Self { size, colors }
    }

    /// Its pixels, each with its place.
    fn pixels(&self) -> impl Iterator<Item = ([u32; 2], [f32; AXES])> + '_ {
        let [width, height] = self.size;
        (0..height)
            .flat_map(move |y| (0..width).map(move |x| [x, y]))
            .zip(self.colors.iter().copied())
    }
}

fn named(text: &str) -> NameId {
    intern(text).unwrap_or_else(|error| panic!("the name {text}: {error:?}"))
}

/// The block pushed for a source of the size of the output, in `space`, with `flags`.
fn pushed(space: ColorSpace, flags: u32, size: [u32; EXTENT_AXES]) -> FinalPassPush {
    let space = SourceSpace::of(space).unwrap_or_else(|error| panic!("a linear space: {error}"));
    push_of(&space, flags, size, size)
}

/// A device of Metal and the package of the programs.
struct Card {
    package: SealedPackage,
    card: ServedCard,
}

impl Card {
    /// `None`, said "skipped", without an adapter at the floor or without the package.
    fn open() -> Option<Self> {
        let card = ServedCard::for_a_test(
            &t3dd_gpu_metal::REALIZATION,
            "test.screen_pass.sealed",
            IMAGE_BYTES,
            TEST_WAIT_LIMIT,
        )?;
        let package = SealedPackage::for_a_test()?;
        Some(Self { package, card })
    }

    /// The pipeline of `profile` into `format`, with the state of the recipes of the pass.
    fn pipeline(&self, profile: FinalProfile, format: TextureFormat) -> PipelineId {
        self.pipeline_of(
            &format!("final_{}", profile.name()),
            ["final_vertex", "final_fragment"],
            (&SCREEN_PASS_FINAL_BGRA8.fixed, size_of::<FinalPassPush>()),
            format,
        )
    }

    /// The pipeline of the entries `entries` of the source `source` of `tests/shaders/`, of the state
    /// and the bytes pushed `state`, into `format`.
    fn pipeline_of(
        &self,
        source: &str,
        entries: [&str; 2],
        (fixed, push_bytes): (&FixedState, usize),
        format: TextureFormat,
    ) -> PipelineId {
        let (bytes, index) = self
            .package
            .artifact(source)
            .unwrap_or_else(|fault| panic!("{fault}"));
        let package = self
            .package
            .verified(self.card.device())
            .unwrap_or_else(|error| panic!("the package verifies: {error:?}"));
        let artifact = SealedArtifact {
            bytes: &bytes,
            package: &package,
            index,
        };
        let mut colors = [None; TARGET_SHAPE_COLORS];
        colors[0] = Some(format);
        let entry = |name| StageEntry {
            artifact,
            entry: named(name),
        };
        self.card
            .pipeline(&PipelineDesc {
                name: named("test.screen_pass.sealed"),
                kind: PipelineKind::Render {
                    vertex: entry(entries[0]),
                    fragment: Some(entry(entries[1])),
                },
                constants: &[],
                fixed: *fixed,
                targets: TargetShape::Fixed {
                    colors,
                    depth: None,
                },
                push_bytes: t3dd_base::saturated_u32(push_bytes),
                reads: PipelineReads::default(),
                pieces: PieceUse::Whole,
                fallbacks: PipelineFallbacks::default(),
                account: self.card.account(),
            })
            .unwrap_or_else(|error| panic!("{source}: {error}"))
    }

    /// A texture of `size` and `format`, resident.
    fn texture(
        &self,
        size: [u32; EXTENT_AXES],
        format: TextureFormat,
        usage: TextureUsage,
    ) -> TextureId {
        self.card
            .texture(size, format, usage)
            .unwrap_or_else(|error| panic!("a texture: {error}"))
    }

    /// A texture that holds `picture`: in whole floats for an `exact` read, so that the card reads the
    /// very numbers the processor does; else in half floats, which every card filters.
    fn source(&self, picture: &Picture, exact: bool) -> TextureId {
        let usage = TextureUsage::SHADER_READ.with(TextureUsage::COPY_DESTINATION);
        let texels = picture
            .colors
            .iter()
            .map(|[red, green, blue]| [*red, *green, *blue, 1.0]);
        let (format, bytes): (_, Vec<u8>) = if exact {
            let whole = texels.flat_map(|texel: [f32; VEC4_AXES]| texel.map(f32::to_le_bytes));
            (TextureFormat::Rgba32Float, whole.flatten().collect())
        } else {
            let halves = texels.flat_map(|texel| texel.map(|part| to_half(part).to_le_bytes()));
            (TextureFormat::Rgba16Float, halves.flatten().collect())
        };
        let texture = self.texture(picture.size, format, usage);
        self.card
            .write_texture(texture, picture.size, &bytes)
            .unwrap_or_else(|error| panic!("the source is written: {error}"));
        texture
    }

    /// The bytes the program `profile` writes into an output of `size` and `format`, of the source
    /// `picture`, `push` completed by the index of the source and, for a stretched read, by that of
    /// the smooth sampler the module makes; by rows, packed.
    fn drawn(
        &self,
        written: (FinalProfile, TextureFormat),
        push: FinalPassPush,
        picture: &Picture,
        size: [u32; EXTENT_AXES],
    ) -> Vec<u8> {
        self.drawn_by(StretchFilter::Smooth, written, push, picture, size)
    }

    /// Those of [`Self::drawn`], a stretched read by the sampler of `filter`.
    fn drawn_by(
        &self,
        filter: StretchFilter,
        (profile, format): (FinalProfile, TextureFormat),
        mut push: FinalPassPush,
        picture: &Picture,
        size: [u32; EXTENT_AXES],
    ) -> Vec<u8> {
        let pipeline = self.pipeline(profile, format);
        let exact = push.flags & FLAG_EXACT_READ != 0;
        let source = self
            .card
            .view(&ViewDesc {
                resource: ViewResource::Texture(self.source(picture, exact)),
                writable: false,
            })
            .unwrap_or_else(|error| panic!("the view of the source: {error}"));
        push.set_source(source);
        if !exact {
            let samplers = stretched_samplers(self.card.device())
                .unwrap_or_else(|code| panic!("the samplers of a stretched read: {code:?}"));
            push.set_sampler(samplers.of(filter).index());
        }
        let usage = TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_SOURCE);
        let output = self.texture(size, format, usage);
        self.card
            .submit(&mut |region| {
                let mut pass = self.card.device().begin_render(
                    &RenderPassDesc {
                        colors: &[ColorAttachment {
                            target: TextureRegion::corner(output),
                            load: LoadAction::DontCare,
                            store: StoreAction::Store,
                        }],
                        depth: None,
                        resumes: false,
                        suspends: false,
                    },
                    &PassHeader::main(1, region),
                )?;
                pass.set_pipeline(pipeline)?;
                pass.push_data(bytemuck::bytes_of(&push))?;
                pass.draw(&TRIANGLE);
                pass.finish()
            })
            .unwrap_or_else(|error| panic!("the pass is drawn: {error}"));
        self.card
            .read_texture(output, size, format)
            .unwrap_or_else(|error| panic!("the output is read back: {error}"))
    }
}

/// The colours of `bytes`, texels of `Bgra8Unorm`.
fn colors_of_bgra8(bytes: &[u8]) -> Vec<[f32; AXES]> {
    let part = |byte: u8| f32::from(byte) / f32::from(u8::MAX);
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|[blue, green, red, _]| [part(*red), part(*green), part(*blue)])
        .collect()
}

/// The colours of `bytes`, texels of `Rgba16Float`.
fn colors_of_half(bytes: &[u8]) -> Vec<[f32; AXES]> {
    let halves: Vec<f32> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|half| from_half(u16::from_le_bytes(*half)))
        .collect();
    halves
        .as_chunks::<VEC4_AXES>()
        .0
        .iter()
        .map(|[red, green, blue, _]| [*red, *green, *blue])
        .collect()
}
