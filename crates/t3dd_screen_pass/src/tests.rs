//! The tests of the final pass that run no shader
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/024-presentation-api-publique.md`
//! PF.20), on the reference device: what it declares, when it records, what it pushes, the pipelines
//! it asks. Each says the fault that turns it red. What the shader writes is held by the sealed tests.

use std::sync::Arc;

use t3dd_base::test_support::{allocations_of, handle_at, name_key};
use t3dd_base::{ColorSpace, ErrorCode, HasErrorCode as _};
use t3dd_gpu::conformance::{open_reference_with, unrun_pipeline};
use t3dd_gpu::test_support::watched_device;
use t3dd_gpu::{
    BindIndex, DeviceOptions, EXTENT_AXES, GpuDevice, PipelineId, PipelineState, SamplerId,
    SamplerIndex, TargetShape, TextureDesc, TextureFormat, TextureId, TextureUsage, ViewDesc,
    ViewResource,
};
use t3dd_platform::WindowId;
use t3dd_present::test_support::{set_final, set_stretch_filter};
use t3dd_present::{
    Area, DRAWN_OUTPUT, FinalProfile, OutputCounters, OutputShared, PaintedLayer, SDR_FORMATS,
    StretchFilter, ToneCurve, ViewPlace,
};
use t3dd_render_graph::test_support::{CURRENT, compile_by_hand, image_by_hand, play_by_hand};
use t3dd_render_graph::{
    CardObject, ContributionId, DeclaredResource, ImportedTexture, OutputExtent, OutputImage,
    PassContext, PassDecision, PassRecord, PassSet, PassSetBuilder, ReadStage, RecordFault,
    RenderGraphError, SkipReason, Use, VersionCell,
};
use t3dd_shader::{AxisValues, RecipeDecl, ShaderError};
use t3dd_tasks::{Scheduler, SchedulerConfig};
use t3dd_topology::test_support::{TEST_CORES, one_level_machine};

use crate::error::ScreenPassError;
use crate::pass::{
    FINAL_PASS, ScreenPassPlan, ScreenSource, SourceExtent, SourceSpace, cover_push, push_of,
    stamp_of,
};
use crate::pipelines::{Draws, Supply, Unavailable, cover_recipe_for, reason_of, recipe_for};
use crate::reference::{neutral_curve, read, written};
use crate::shaders::generated::{CoverPush, FinalPassPush};
use crate::shaders::{FLAG_DITHER, FLAG_EXACT_READ, FLAG_NEUTRAL_CURVE};
use crate::state::{ScreenPass, Stretched, stretched_samplers};

/// Fixed (test): the size of the output of the tests.
const SIZE: [u32; EXTENT_AXES] = [16, 8];
/// Fixed (test): the images the test of the allocations plays.
const IMAGES: u32 = 1_000;
/// Fixed (test): the images it plays first, for the lists of the card to take their room.
const WARM: u32 = 8;
/// Fixed (test): the pipelines asked while a game loads: a view and its covers in each format.
const ASKED: usize = 2 * SDR_FORMATS.len();
/// Fixed (test): how far two parts of a colour computed two ways may be.
const NEAR: f32 = 1.0e-5;
/// Fixed (test): how far a signal may be from the value a standard publishes, given to four figures.
const PUBLISHED: f32 = 1.0e-4;

const RECORDED: Option<PassDecision> = Some(PassDecision::Record);
/// Drawn again, with the commands it kept: its source has a new content, its commands are the same.
const REUSED: Option<PassDecision> = Some(PassDecision::Reuse);
const UNCHANGED: Option<PassDecision> = Some(PassDecision::Skip(SkipReason::Unchanged));
const NOT_DUE: Option<PassDecision> = Some(PassDecision::Skip(SkipReason::NotDue));

/// What the module `shader` would give: pipelines that run nothing, or one refusal.
struct Given<'a> {
    device: &'a GpuDevice,
    /// What each request is refused with; `None`, a pipeline is made.
    refusal: Option<ShaderError>,
    loading_done: bool,
    /// What was asked: the recipe and the value of its axis.
    asked: Vec<(&'static str, AxisValues)>,
}

impl<'a> Given<'a> {
    /// Every pipeline made, the loading not ended.
    fn all(device: &'a GpuDevice) -> Self {
        Self {
            device,
            refusal: None,
            loading_done: false,
            asked: Vec::new(),
        }
    }
}

impl Supply for Given<'_> {
    fn prepare(
        &mut self,
        recipe: &RecipeDecl,
        values: AxisValues,
    ) -> Result<PipelineId, ShaderError> {
        self.asked.push((recipe.name, values));
        if let Some(refusal) = self.refusal {
            return Err(refusal);
        }
        Ok(unrun_pipeline(
            self.device,
            target_of(recipe),
            pushed_bytes(recipe),
            name(),
            account(),
        ))
    }

    fn state(&self, pipeline: PipelineId) -> PipelineState {
        self.device.pipeline_state(pipeline)
    }

    fn loading_done(&self) -> bool {
        self.loading_done
    }
}

/// The bytes of the block `recipe` takes.
fn pushed_bytes(recipe: &RecipeDecl) -> u32 {
    let covers = recipe
        .structures
        .iter()
        .any(|(name, _)| *name == "CoverPush");
    t3dd_base::saturated_u32(if covers {
        size_of::<CoverPush>()
    } else {
        size_of::<FinalPassPush>()
    })
}

/// The format `recipe` writes.
fn target_of(recipe: &RecipeDecl) -> TextureFormat {
    match recipe.targets {
        TargetShape::Fixed {
            colors: [Some(color), ..],
            ..
        } => color,
        _ => panic!("{} names the format it writes", recipe.name),
    }
}

fn account() -> t3dd_alloc::MemoryAccount {
    t3dd_alloc::declare_account("screen_pass.tests")
        .unwrap_or_else(|error| panic!("an account: {error:?}"))
}

fn name() -> t3dd_collections::NameId {
    t3dd_collections::intern("screen_pass.tests")
        .unwrap_or_else(|error| panic!("a name: {error:?}"))
}

/// A texture of `size` and `format` on `device`.
fn texture(
    device: &GpuDevice,
    size: [u32; EXTENT_AXES],
    format: TextureFormat,
    usage: TextureUsage,
) -> TextureId {
    device
        .create_texture(
            &TextureDesc::one_level(size, format, usage, account(), name()),
            None,
        )
        .unwrap_or_else(|error| panic!("a texture: {error}"))
}

/// A device, an output of a window with its texture in the first format of the standard range, and
/// the final pass with nothing prepared.
struct Rig {
    screen: ScreenPass,
    output: Arc<OutputShared>,
    /// The texture of the source and the index of its view.
    source: (TextureId, BindIndex),
    /// The version of the source, moved when its producer draws it again.
    version: VersionCell,
    device: Arc<GpuDevice>,
    // Dropped last: the watcher of the device runs on it.
    _scheduler: Scheduler,
}

impl Rig {
    /// The rig, no pipeline asked yet.
    fn unserved() -> Self {
        let Ok(Some((scheduler, device))) = watched_device(
            &SchedulerConfig::for_tests(1, 1),
            &one_level_machine(TEST_CORES),
            &|| open_reference_with(&DeviceOptions::default()).map(Some),
        ) else {
            panic!("the device of the reference");
        };
        let source = texture(
            &device,
            SIZE,
            TextureFormat::Rgba16Float,
            TextureUsage::SHADER_READ,
        );
        let view = device
            .create_view(&ViewDesc {
                resource: ViewResource::Texture(source),
                writable: false,
            })
            .unwrap_or_else(|error| panic!("a view: {error}"));
        let rig = Self {
            screen: ScreenPass::new(),
            output: Arc::new(OutputShared::new(WindowId::from_raw(handle_at(0)))),
            source: (source, view.index()),
            version: VersionCell::new(),
            device,
            _scheduler: scheduler,
        };
        rig.give_output(SDR_FORMATS[0]);
        rig
    }

    /// The rig, its pipelines made while the loading runs.
    fn new() -> Self {
        let rig = Self::unserved();
        let said = rig.serve(&mut Given::all(&rig.device));
        assert!(said.is_empty(), "every pipeline is made: {said:?}");
        rig
    }

    /// Gives the output a new texture of `format`, as its thread of presentation does.
    fn give_output(&self, format: TextureFormat) {
        let usage = TextureUsage::RENDER_TARGET
            .with(TextureUsage::COPY_SOURCE)
            .with(TextureUsage::COPY_DESTINATION);
        let made = texture(&self.device, SIZE, format, usage);
        self.output.set_output(Some((made, SIZE, format)));
    }

    /// One point of service of the module, supplied by `given`: what it said.
    fn serve(&self, given: &mut Given<'_>) -> Vec<Unavailable> {
        self.serve_with(given, &mut || stretched_samplers(&self.device))
    }

    /// One point of service of the module, supplied by `given` and `sampler`: what it said.
    fn serve_with(
        &self,
        given: &mut Given<'_>,
        sampler: &mut dyn FnMut() -> Result<Stretched<SamplerId>, ErrorCode>,
    ) -> Vec<Unavailable> {
        let mut said = Vec::new();
        let _ = self
            .screen
            .serve(given, sampler, &mut |unavailable| said.push(unavailable));
        said
    }

    fn plan(&self) -> ScreenPassPlan {
        self.screen
            .plan(&self.output)
            .unwrap_or_else(|error| panic!("a plan: {error}"))
    }

    /// A builder of the contribution `producer`, and its source named `source`, drawn over `extent`.
    fn producer(
        &self,
        producer: u32,
        source: &str,
        extent: SourceExtent,
    ) -> (PassSetBuilder, ScreenSource) {
        let mut set = PassSetBuilder::new(ContributionId(producer), 0);
        let texture = set.import_texture(
            name_key(source),
            ImportedTexture::Fixed {
                texture: self.source.0,
                version: self.version.clone(),
            },
            Use::Sampled(ReadStage::Fragment),
            Use::Sampled(ReadStage::Fragment),
        );
        let source = ScreenSource {
            texture,
            color_space: ColorSpace::AcesCg,
            extent,
        };
        (set, source)
    }

    /// The contribution `producer`, which shows its source named `source` over `extent`.
    fn contribution(&self, producer: u32, source: &str, extent: SourceExtent) -> PassSet {
        let (mut set, source) = self.producer(producer, source, extent);
        self.plan()
            .declare(&mut set, source)
            .unwrap_or_else(|error| panic!("declared: {error}"));
        set.finish()
            .unwrap_or_else(|error| panic!("the contribution: {error}"))
    }

    /// The image of the output, its source drawn over `extent`.
    fn image_over(&self, extent: SourceExtent) -> Shown<'_> {
        let (texture, index) = self.source;
        let (image, _) = image_by_hand(
            &self.device,
            self.contribution(1, "scene", extent),
            &[CardObject::Texture { texture, index }, CURRENT],
            SIZE,
        );
        Shown { rig: self, image }
    }

    /// The image of the output, its source as large as it.
    fn image(&self) -> Shown<'_> {
        self.image_over(SourceExtent::Output)
    }
}

/// The image of an output, whose graph holds the final pass alone.
struct Shown<'a> {
    rig: &'a Rig,
    image: Arc<OutputImage>,
}

impl Shown<'_> {
    /// Plays the first image, then the source drawn again: from there the output has a content. An API
    /// that keeps layouts (Vulkan, Direct3D 12) never keeps the commands of the first image, which leave
    /// from an undefined layout; the second image then records those it keeps.
    fn play_first_entry(&self) {
        assert_eq!(self.play(), RECORDED);
        self.rig.version.publish(1);
        let second = self.play();
        assert!(second == REUSED || second == RECORDED, "{second:?}");
    }

    /// Plays one image: what it decided for the final pass.
    fn play(&self) -> Option<PassDecision> {
        assert!(
            play_by_hand(&self.image, &self.rig.device),
            "the image left"
        );
        let position = self
            .image
            .form()
            .pass_names()
            .position(|name| name == FINAL_PASS)
            .unwrap_or_else(|| panic!("the form holds the final pass"));
        self.image.decision(position)
    }
}

/// Whether each part of `seen` is at most `NEAR` from the same of `wanted`.
fn near(seen: [f32; 3], wanted: [f32; 3]) -> bool {
    seen.iter()
        .zip(wanted)
        .all(|(seen, wanted)| (seen - wanted).abs() <= NEAR)
}

/// A painted colour is moved by the reflection alone, a dark one by less, a highlight softened toward
/// white: the values computed by hand from the published formula. Fault to be seen: a constant of the
/// curve changed.
#[test]
fn the_neutral_curve_keeps_a_painted_colour() {
    assert!(near(neutral_curve([0.0; 3]), [0.0; 3]));
    // 0.04 - 0.04² / 0.16 = 0.03 taken off.
    assert!(near(neutral_curve([0.04; 3]), [0.01; 3]));
    assert!(near(neutral_curve([0.5, 0.25, 0.1]), [0.46, 0.21, 0.06]));
    // Less 0.04: (1.96, 0.96, 0.46); the peak 1 - 0.24² / 1.44 = 0.96; the way to white 1 - 1 / 1.15.
    assert!(near(
        neutral_curve([2.0, 1.0, 0.5]),
        [0.96, 0.534_090, 0.321_136]
    ));
    let bright = neutral_curve([16.0, 8.0, 4.0]);
    assert!(bright.iter().all(|part| *part > 0.0 && *part < 1.0));
}

/// The block of a source in linear sRGB of the size of the output, with `flags` and the light `white` of
/// a white sheet.
fn block(flags: u32, white: f32) -> FinalPassPush {
    let space = SourceSpace::of(ColorSpace::LinearSrgb)
        .unwrap_or_else(|error| panic!("a linear space: {error}"));
    FinalPassPush {
        paper_white: white,
        ..push_of(&space, flags, SIZE, SIZE)
    }
}

/// The reference the card is compared with gives, for each profile, the signals its standard publishes:
/// half the signal of sRGB, 100 and 203 cd/m² under the perceptual quantiser, a twelfth of the light
/// under hybrid log-gamma, the red of sRGB on the primaries of Rec. 2020. Faults to be seen: the light of
/// the quantiser not over its peak; the primaries left as they are.
#[test]
fn the_reference_gives_the_signals_of_the_standards() {
    let cases = [
        (FinalProfile::Sdr, 1.0, [0.214_041; 3], [0.5; 3]),
        (FinalProfile::Sdr, 1.0, [4.0, 1.0, 0.0], [1.0, 1.0, 0.0]),
        (
            FinalProfile::ExtendedLinear,
            2.0,
            [0.5, 0.25, 0.0],
            [1.0, 0.5, 0.0],
        ),
        (FinalProfile::Hdr10Pq, 100.0, [1.0; 3], [0.508_078; 3]),
        (FinalProfile::Hdr10Pq, 203.0, [1.0; 3], [0.580_689; 3]),
        (FinalProfile::Hlg, 1.0, [1.0 / 12.0; 3], [0.5; 3]),
        (
            FinalProfile::Hlg,
            1.0,
            [1.0, 0.0, 0.0],
            [0.914_037, 0.455_293, 0.221_753],
        ),
    ];
    for (profile, white, source, wanted) in cases {
        let seen = written(profile, &block(0, white), source, [0, 0]);
        for (seen, wanted) in seen.iter().zip(wanted) {
            assert!(
                (seen - wanted).abs() <= PUBLISHED,
                "{profile:?}, {source:?}: {seen} for {wanted}"
            );
        }
    }
}

/// In the reference, a value that is no number is black, an infinite one white or black by its sign.
/// Fault to be seen: the cleaning taken out.
#[test]
fn the_reference_cleans_a_value_not_finite() {
    let source = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
    let seen = written(FinalProfile::Sdr, &block(0, 1.0), source, [0, 0]);
    assert!(near(seen, [0.0, 1.0, 0.0]), "{seen:?}");
}

/// The dither of the reference moves a signal by half a step of its profile at most, differs from pixel
/// to pixel, and leaves its mean over a block to a quarter of a step; exact black and exact white stay.
/// Faults to be seen: a step of 8 bits given to the perceptual quantiser; white told by its signal.
#[test]
fn the_dither_of_the_reference_keeps_the_mean_and_the_ends() {
    /// Fixed (test): the side of the block.
    const BLOCK: u32 = 8;
    let profiles = [
        (FinalProfile::Sdr, 255.0),
        (FinalProfile::Hdr10Pq, 1_023.0),
        (FinalProfile::Hlg, 1_023.0),
    ];
    for (profile, steps) in profiles {
        let at = |flags, light, pixel| written(profile, &block(flags, 1.0), [light; 3], pixel)[0];
        let plain = at(0, 0.3, [0, 0]);
        let moves: Vec<f32> = (0..BLOCK * BLOCK)
            .map(|rank| (at(FLAG_DITHER, 0.3, [rank % BLOCK, rank / BLOCK]) - plain) * steps)
            .collect();
        assert!(moves.iter().all(|moved| moved.abs() <= 0.5 + 1.0e-3));
        assert!(moves.iter().any(|moved| moved.abs() > 0.25), "{profile:?}");
        let mean = moves.iter().sum::<f32>() / moves.len() as f32;
        assert!(mean.abs() <= 0.25, "{profile:?}: {mean}");
    }
    for end in [0.0, 1.0] {
        let [plain, dithered] = [0, FLAG_DITHER]
            .map(|flags| written(FinalProfile::Sdr, &block(flags, 1.0), [end; 3], [0, 0]));
        assert_eq!(plain.map(f32::to_bits), dithered.map(f32::to_bits));
    }
}

/// Two producers draw the output of one window: the second is refused as the form is compiled, by the
/// name of the output; so is a second pass in one contribution. The form in place goes on. Fault to be
/// seen: the output imported under a name of its producer.
#[test]
fn two_final_passes_on_one_window_are_refused() {
    let rig = Rig::new();
    let taken = |refused: RenderGraphError| {
        assert_eq!(refused.code(), t3dd_render_graph::codes::NAME_TAKEN);
        assert!(
            matches!(refused, RenderGraphError::NameTaken { name } if name == DRAWN_OUTPUT),
            "{refused}"
        );
    };
    let shown = rig.image();
    shown.play_first_entry();
    let both = [
        rig.contribution(1, "scene", SourceExtent::Output),
        rig.contribution(2, "film", SourceExtent::Output),
    ];
    match compile_by_hand(&rig.device, &both, SIZE) {
        Err(refused) => taken(refused),
        Ok(_) => panic!("two writers of one output"),
    }
    rig.version.publish(2);
    assert_eq!(shown.play(), REUSED, "the form in place goes on");

    let (mut set, source) = rig.producer(1, "scene", SourceExtent::Output);
    for _ in 0..2 {
        rig.plan()
            .declare(&mut set, source.clone())
            .unwrap_or_else(|error| panic!("declared: {error}"));
    }
    match set.finish() {
        Err(refused) => taken(refused),
        Ok(_) => panic!("two final passes in one contribution"),
    }
}

/// Another curve asks no pipeline and keeps the one of the plan. Fault to be seen: the curve an axis
/// that chooses a program.
#[test]
fn a_curve_changed_creates_no_pipeline() {
    let rig = Rig::unserved();
    let mut given = Given::all(&rig.device);
    let _ = rig.serve(&mut given);
    let asked = given.asked.len();
    let before = rig.plan().pipeline;
    let shown = rig.image();
    let _ = shown.play();
    set_final(&rig.output, ToneCurve::None, true);
    assert_eq!(
        shown.play(),
        RECORDED,
        "the same form draws the other curve"
    );
    let _ = rig.serve(&mut given);
    assert_eq!(given.asked.len(), asked);
    assert_eq!(rig.plan().pipeline, before);
}

/// On a view where nothing moves, a curve chosen, then the dither put out, are drawn at once. Fault to
/// be seen: the settings left out of the stamp.
#[test]
fn a_curve_changed_is_drawn_on_a_still_view() {
    let rig = Rig::new();
    let shown = rig.image();
    assert_eq!([shown.play(), shown.play()], [RECORDED, UNCHANGED]);
    set_final(&rig.output, ToneCurve::None, true);
    assert_eq!([shown.play(), shown.play()], [RECORDED, UNCHANGED]);
    set_final(&rig.output, ToneCurve::None, false);
    assert_eq!([shown.play(), shown.play()], [RECORDED, UNCHANGED]);
}

/// An output that takes another format is not drawn by the pipeline of the first: counted, skipped;
/// planned again, the pipeline of its format, made already, draws it. Fault to be seen: the formats
/// not compared.
#[test]
fn a_format_changed_is_deposited_again_never_drawn_wrong() {
    let rig = Rig::new();
    let before = rig.plan().pipeline;
    let shown = rig.image();
    assert_eq!(shown.play(), RECORDED);
    let mismatches = || OutputCounters::read(&rig.output.counters.format_mismatch);
    let counted = mismatches();
    rig.give_output(SDR_FORMATS[1]);
    assert_eq!(shown.play(), NOT_DUE);
    assert_eq!(mismatches(), counted + 1);
    let again = rig.plan();
    assert_ne!(again.pipeline, before, "the pipeline of the other format");
    assert_eq!(again.format, SDR_FORMATS[1]);
    assert_eq!(rig.image().play(), RECORDED);
}

/// The scale pushed brings the first and the last pixel of the output onto the first and the last
/// texel drawn, whatever the size of the source, and a source of the size of the output is read
/// exactly; the part drawn, published smaller, is drawn again. Fault to be seen: a scale of 1.
#[test]
fn a_source_smaller_than_the_window_fills_it() {
    let space = SourceSpace::of(ColorSpace::LinearSrgb)
        .unwrap_or_else(|error| panic!("a linear space: {error}"));
    let pushed = |source| push_of(&space, 0, source, SIZE);
    for source in [[4, 4], [7, 3], [1, 1], [32, 32]] {
        let push = pushed(source);
        assert_eq!(push.flags & FLAG_EXACT_READ, 0);
        for axis in 0..EXTENT_AXES {
            let at = |pixel: u32| (pixel as f32 + 0.5) * push.source_scale[axis];
            let side = source[axis] as f32;
            let half_step = 0.5 * push.source_scale[axis];
            assert!((at(0) - half_step).abs() <= NEAR, "from its first edge");
            let last = at(SIZE[axis] - 1);
            assert!(
                (last + half_step - side).abs() <= NEAR * side,
                "to its last edge"
            );
        }
    }
    assert_eq!(pushed(SIZE).flags & FLAG_EXACT_READ, FLAG_EXACT_READ);

    let rig = Rig::new();
    let drawn = OutputExtent::new(SIZE, Arc::default());
    let shown = rig.image_over(SourceExtent::Published(drawn.clone()));
    assert_eq!([shown.play(), shown.play()], [RECORDED, UNCHANGED]);
    drawn.write([4, 4]);
    assert_eq!([shown.play(), shown.play()], [RECORDED, UNCHANGED]);
}

/// The reading the card is compared with: two texels stretched over four pixels give their mix at the
/// weights of the filter, never past the centres of the edges; as many pixels as texels, each its own.
/// Fault to be seen: the read not kept half a texel inside the source.
#[test]
fn the_reference_mixes_the_texels_of_a_stretched_source() {
    let space = SourceSpace::of(ColorSpace::LinearSrgb)
        .unwrap_or_else(|error| panic!("a linear space: {error}"));
    let texels = [[0.0; 3], [1.0; 3]];
    let source = [2, 1];
    for (output, wanted) in [([4, 1], &[0.0, 0.25, 0.75, 1.0][..]), (source, &[0.0, 1.0])] {
        let push = push_of(&space, 0, source, output);
        for (x, light) in (0..).zip(wanted) {
            assert_eq!(read(&push, (source, &texels), [x, 0]), [*light; 3], "{x}");
        }
    }
}

/// The stamp follows everything the commands name besides the graph, the case of the sampler
/// included: a kept tape never reads a case given to another description. Faults to be seen: the case
/// left out of the stamp; the case added to bits no mix spread.
#[test]
fn the_stamp_follows_the_case_of_the_sampler() {
    let read = |flags, space, size, case| stamp_of(flags, space, size, SamplerIndex(case));
    let kept = read(FLAG_DITHER, 1, SIZE, 0);
    assert_eq!(read(FLAG_DITHER, 1, SIZE, 0), kept);
    for changed in [
        read(FLAG_DITHER, 1, SIZE, 1),
        read(FLAG_DITHER, 1, [SIZE[0], SIZE[1] + 1], 0),
        read(FLAG_DITHER, 2, SIZE, 0),
        read(FLAG_DITHER | FLAG_NEUTRAL_CURVE, 1, SIZE, 0),
    ] {
        assert_ne!(changed, kept);
    }
    // One less in the flags, one more in the case.
    assert_ne!(
        read(FLAG_NEUTRAL_CURVE, 1, SIZE, 0),
        read(0, 1, SIZE, 1),
        "two changes that make up for each other"
    );
}

/// The sampler is that of the filter the setting asks, in the next image: another one draws again, the
/// same one draws nothing. Fault to be seen: the smooth sampler whatever the setting says.
#[test]
fn the_filter_of_a_stretched_image_is_that_of_the_setting() {
    let samplers = Stretched {
        smooth: SamplerIndex(3),
        sharp: SamplerIndex(5),
    };
    assert_eq!(samplers.of(StretchFilter::Smooth), SamplerIndex(3));
    assert_eq!(samplers.of(StretchFilter::Sharp), SamplerIndex(5));
    let rig = Rig::new();
    let shown = rig.image();
    assert_eq!([shown.play(), shown.play()], [RECORDED, UNCHANGED]);
    set_stretch_filter(&rig.output, StretchFilter::Sharp);
    assert_eq!([shown.play(), shown.play()], [RECORDED, UNCHANGED]);
}

/// Nothing new: the pass is skipped, image after image; the source drawn again, it draws with the
/// commands it kept. Faults to be seen: a stamp that always differs; the content in the key of the
/// encoding.
#[test]
fn a_still_view_records_no_final_pass() {
    let rig = Rig::new();
    let shown = rig.image();
    shown.play_first_entry();
    for _ in 0..WARM {
        assert_eq!(shown.play(), UNCHANGED);
    }
    rig.version.publish(2);
    assert_eq!(shown.play(), REUSED);
}

/// A thousand images, the pass recorded at each, allocate nothing. Fault to be seen: the lines of the
/// matrix gathered in a list at each image.
#[test]
fn the_final_pass_allocates_nothing() {
    let rig = Rig::new();
    let shown = rig.image();
    let turn = |image: u32| {
        let curve = if image.is_multiple_of(2) {
            ToneCurve::Neutral
        } else {
            ToneCurve::None
        };
        set_final(&rig.output, curve, true);
    };
    for image in 0..WARM {
        turn(image);
        let _ = shown.play();
    }
    let mut total = 0;
    for image in 0..IMAGES {
        turn(image);
        total += allocations_of!(|| {
            assert_eq!(shown.play(), RECORDED);
        });
    }
    assert_eq!(total, 0);
}

/// A package that never comes is said once per format, once the loading ended, and never again; no
/// plan is given before nor after, each with its reason. Fault to be seen: the event at every point of
/// service.
#[test]
fn a_missing_package_is_said_once() {
    let rig = Rig::unserved();
    let mut given = Given {
        refusal: Some(ShaderError::UnknownRecipe),
        ..Given::all(&rig.device)
    };
    let refused = || rig.screen.plan(&rig.output).map(|_| ());
    assert_eq!(rig.serve(&mut given), [], "the loading runs");
    assert_eq!(refused(), Err(ScreenPassError::NotReady));
    given.loading_done = true;
    let code = ScreenPassError::ShaderAbsent.code();
    let absent = SDR_FORMATS.map(|format| Unavailable { format, code });
    assert_eq!(rig.serve(&mut given), absent);
    for _ in 0..WARM {
        assert_eq!(rig.serve(&mut given), []);
    }
    assert_eq!(refused(), Err(ScreenPassError::ShaderAbsent));
}

/// A card without the sampler of a stretched read draws nothing: each format is refused by the code of
/// the layer, in the status, in the event and to a producer, said once; the sampler made, the same
/// pipelines draw. Fault to be seen: the refusal kept out of the lines, the status `ready` while no
/// plan is given.
#[test]
fn a_sampler_refused_is_said_once_by_each_line() {
    let rig = Rig::unserved();
    let mut given = Given::all(&rig.device);
    let cause = t3dd_gpu::codes::PATH_BLOCKED;
    let refused = ScreenPassError::PipelineRefused { cause };
    let code = refused.code();
    let mut blocked = || Err(cause);
    let said = rig.serve_with(&mut given, &mut blocked);
    assert_eq!(said, SDR_FORMATS.map(|format| Unavailable { format, code }));
    assert_eq!(rig.screen.plan(&rig.output).map(|_| ()), Err(refused));
    let reason = format!("{}: {}", code.as_str(), cause.as_str());
    rig.screen.with_lines(|lines| {
        for line in lines
            .iter()
            .filter(|line| line.profile == FinalProfile::Sdr && line.draws == Draws::View)
        {
            assert_eq!(line.state.name(), "refused");
            assert_eq!(reason_of(line).as_ref(), Some(&reason));
        }
    });
    for _ in 0..WARM {
        assert_eq!(rig.serve_with(&mut given, &mut blocked), []);
    }
    assert_eq!(rig.serve(&mut given), []);
    assert_eq!(rig.image().play(), RECORDED);
}

/// The pipeline of each format is ready when the loading ends, before any plan; the closed profiles are
/// never asked; nothing is asked after. Fault to be seen: the pipelines asked at the first plan.
#[test]
fn no_final_pipeline_is_created_after_the_loading() {
    let rig = Rig::unserved();
    let mut given = Given::all(&rig.device);
    let _ = rig.serve(&mut given);
    let sdr = AxisValues(FinalProfile::Sdr.wide_word());
    assert!(given.asked.iter().all(|(_, values)| *values == sdr));
    assert_eq!(given.asked.len(), ASKED);
    given.loading_done = true;
    for format in SDR_FORMATS {
        rig.give_output(format);
        assert_eq!(rig.plan().format, format);
        assert_eq!(rig.image().play(), RECORDED);
        let _ = rig.serve(&mut given);
    }
    assert_eq!(given.asked.len(), ASKED);
}

/// The device goes: nothing is planned with what it held; on the device that replaces it, each
/// pipeline is asked again and the plan draws with those of that device alone. Fault to be seen: the
/// lines kept as the device goes, a pipeline of the old device planned.
#[test]
fn a_device_lost_has_its_pipelines_asked_again() {
    let rig = Rig::new();
    assert!(rig.screen.forget_device(), "a plan could have been made");
    let refused = rig.screen.plan(&rig.output).map(|_| ());
    assert_eq!(refused, Err(ScreenPassError::NotReady));
    assert!(!rig.screen.forget_device(), "nothing left to forget");

    let other = Rig::unserved();
    let mut given = Given::all(&other.device);
    let _ = rig.serve(&mut given);
    assert_eq!(given.asked.len(), ASKED);
    let after = rig.plan().pipeline;
    // The identifiers are those of each device: only the state says whose pipeline it is.
    assert_eq!(other.device.pipeline_state(after), PipelineState::Ready);
}

/// A source that is not in linear light is refused, and nothing is declared: the contribution holds no
/// pass. Fault to be seen: the transfer of the space not read, a source drawn twice encoded.
#[test]
fn a_source_not_in_linear_light_is_refused() {
    let rig = Rig::new();
    let (mut set, source) = rig.producer(1, "scene", SourceExtent::Output);
    let encoded = ScreenSource {
        color_space: ColorSpace::Srgb,
        ..source.clone()
    };
    assert_eq!(
        rig.plan().declare(&mut set, encoded),
        Err(ScreenPassError::ColorSpaceUnserved {
            color_space: ColorSpace::Srgb
        })
    );
    // The name of the output is still free.
    assert_eq!(rig.plan().declare(&mut set, source), Ok(()));
}

/// The flags and the ranks of the profiles, which the crate writes beside its generated text, are those
/// of the Slang source. Fault to be seen: two bits exchanged on one side alone.
#[test]
fn the_flags_and_the_profiles_follow_their_slang_source() {
    let source = include_str!("../shaders/final_pass.slang");
    let flags = [
        ("FLAG_NEUTRAL_CURVE", FLAG_NEUTRAL_CURVE),
        ("FLAG_EXACT_READ", FLAG_EXACT_READ),
        ("FLAG_DITHER", FLAG_DITHER),
    ];
    for (name, bit) in flags {
        assert!(
            source.contains(&format!("static const uint {name} = {bit};")),
            "{name}"
        );
    }
    let ranks = FinalProfile::ALL.iter().map(|profile| {
        let name = profile.name().to_ascii_uppercase();
        format!("#define PROFILE_{name} {}\n", profile.rank())
    });
    for rank in ranks {
        assert!(source.contains(&rank), "{rank}");
    }
}

/// Each format an output of the standard range may take has the recipe of the manifest that writes it,
/// without a profile to choose. Fault to be seen: the recipes of two formats exchanged.
#[test]
fn each_format_of_the_standard_range_has_its_recipe() {
    for format in SDR_FORMATS {
        let recipe =
            recipe_for(format).unwrap_or_else(|| panic!("a recipe writes {}", format.as_str()));
        assert_eq!(target_of(recipe), format, "{}", recipe.name);
        assert!(recipe.axes.is_empty(), "{}", recipe.name);
        let covers = cover_recipe_for(format).unwrap_or_else(|| panic!("a recipe of the covers"));
        assert_eq!(target_of(covers), format, "{}", covers.name);
    }
}

/// The rectangle of a cover lies on its pixels in the target, whose first one is the corner of the
/// view, the top of the target up; it reads the texels of the window. Fault to be seen: the corner of
/// the view left out of the edges.
#[test]
fn a_cover_lies_on_its_pixels_of_the_view() {
    let view = ViewPlace::new(Area::new(100, 40, 60, 50));
    let part = Area::new(110, 45, 20, 10);
    let target = [80, 60];
    let push = cover_push(&view, part, target);
    let [width, height] = target.map(|side| side as f32);
    let [left, top, right, bottom] = push.edges;
    let pixels = [
        (left + 1.0) / 2.0 * width,
        (1.0 - top) / 2.0 * height,
        (right + 1.0) / 2.0 * width,
        (1.0 - bottom) / 2.0 * height,
    ];
    for (seen, wanted) in pixels.into_iter().zip([10.0, 5.0, 30.0, 15.0]) {
        assert!((seen - wanted).abs() <= NEAR * width, "{pixels:?}");
    }
    assert_eq!(push.corner, [100, 40]);
}

/// A copy to the output of the window that records nothing: what reads the texture of the pass.
struct CopyLeft;

impl PassRecord for CopyLeft {
    fn record(
        &self,
        _ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        Ok(())
    }
}

/// Under a painted interface, the pass writes a texture of the graph, drawn again for what copies it,
/// and leaves the output to the interface alone; without a painter, no plan lays its covers. Fault to
/// be seen: the output imported by the pass.
#[test]
fn the_pass_under_an_interface_leaves_the_output_alone() {
    let rig = Rig::new();
    let (mut set, source) = rig.producer(1, "scene", SourceExtent::Output);
    let alone = rig
        .plan()
        .declare_under_interface(&mut set, source.texture, source.color_space);
    assert_eq!(alone.map(|_| ()), Err(ScreenPassError::NotReady));
    let _painter = PaintedLayer::open(&rig.output, Box::new(|| {}))
        .unwrap_or_else(|| panic!("the painter of the output"));
    let drawn = rig
        .plan()
        .declare_under_interface(&mut set, source.texture, source.color_space)
        .unwrap_or_else(|error| panic!("declared: {error}"));
    // The name is free: the interface imports the output itself.
    let output = set.import_texture(
        DRAWN_OUTPUT,
        ImportedTexture::Current(rig.output.output_cell().clone()),
        Use::CopySource,
        Use::CopySource,
    );
    let mut pass = set.pass(name_key("copied"));
    let _ = pass.copy_from(DeclaredResource::Texture(drawn));
    let _ = pass.copy_to(DeclaredResource::Texture(output));
    pass.record(Box::new(CopyLeft));
    let set = set
        .finish()
        .unwrap_or_else(|error| panic!("the contribution: {error}"));
    let (texture, index) = rig.source;
    let made = |usage| self::texture(&rig.device, SIZE, SDR_FORMATS[0], usage);
    let under = made(TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_SOURCE));
    let covers = made(TextureUsage::SHADER_READ.with(TextureUsage::COPY_DESTINATION));
    let (image, _) = image_by_hand(
        &rig.device,
        set,
        &[
            CardObject::Texture { texture, index },
            // By hand, the textures of the graph are some of the card too.
            CardObject::Texture {
                texture: covers,
                index,
            },
            CardObject::Texture {
                texture: under,
                index,
            },
            CURRENT,
        ],
        SIZE,
    );
    let shown = Shown { rig: &rig, image };
    assert_eq!(shown.play(), RECORDED);
    assert!(matches!(shown.play(), RECORDED | REUSED));
}
