//! The tests of the final pass that run no shader
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/024-presentation-api-publique.md`
//! PF.20), on the reference device: what it declares, when it records, what it pushes, the pipelines
//! it asks. Each says the fault that turns it red. What the shader writes is held by the sealed tests.

use core::mem::offset_of;
use std::sync::Arc;

use t3dd_base::test_support::{allocations_of, handle_at, name_key};
use t3dd_base::{ColorSpace, HasErrorCode as _};
use t3dd_gpu::conformance::{open_reference_with, unrun_pipeline};
use t3dd_gpu::test_support::watched_device;
use t3dd_gpu::{
    BindIndex, DeviceOptions, EXTENT_AXES, GpuDevice, PipelineId, PipelineState, SamplerDesc,
    TargetShape, TextureDesc, TextureFormat, TextureId, TextureUsage, ViewDesc, ViewResource,
};
use t3dd_platform::WindowId;
use t3dd_present::test_support::set_final;
use t3dd_present::{
    DRAWN_OUTPUT, FinalProfile, OutputCounters, OutputShared, SDR_FORMATS, ToneCurve,
};
use t3dd_render_graph::test_support::{CURRENT, image_by_hand, input_by_hand, play_by_hand};
use t3dd_render_graph::{
    CardObject, ContributionId, Footprint, FootprintSource, ImportedTexture, OutputExtent,
    OutputImage, PassDecision, PassSet, PassSetBuilder, ReadStage, RenderGraphError, ResourceShape,
    SkipReason, Use, VersionCell, compile,
};
use t3dd_shader::{AxisValues, RecipeDecl, ShaderError};
use t3dd_tasks::{Scheduler, SchedulerConfig};
use t3dd_topology::test_support::{TEST_CORES, one_level_machine};

use crate::error::ScreenPassError;
use crate::pass::{FINAL_PASS, ScreenPassPlan, ScreenSource, SourceExtent, SourceSpace, push_of};
use crate::pipelines::{Supply, Unavailable};
use crate::reference::neutral_curve;
use crate::shaders::generated::{
    FinalPassPush, SCREEN_PASS_FINAL_BGRA8, SCREEN_PASS_FINAL_RGBA8, SCREEN_PASS_FINAL_RGBA16F,
};
use crate::shaders::{FLAG_DITHER, FLAG_EXACT_READ, FLAG_NEUTRAL_CURVE};
use crate::state::ScreenPass;

/// Fixed (test): the size of the output of the tests.
const SIZE: [u32; EXTENT_AXES] = [16, 8];
/// Fixed (test): the images the test of the allocations plays.
const IMAGES: u32 = 1_000;
/// Fixed (test): the images it plays first, for the lists of the card to take their room.
const WARM: u32 = 8;
/// Fixed (test): how far two parts of a colour computed two ways may be.
const NEAR: f32 = 1.0e-5;

const RECORDED: Option<PassDecision> = Some(PassDecision::Record);
const UNCHANGED: Option<PassDecision> = Some(PassDecision::Skip(SkipReason::Unchanged));
const NOT_DUE: Option<PassDecision> = Some(PassDecision::Skip(SkipReason::NotDue));

/// No transient: the source and the output are imports.
struct NoRoom;

impl FootprintSource for NoRoom {
    fn footprint(&self, _shape: &ResourceShape) -> Footprint {
        Footprint { bytes: 0, align: 1 }
    }
}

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
            t3dd_base::saturated_u32(size_of::<FinalPassPush>()),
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
        let sampler = self
            .device
            .create_sampler(&SamplerDesc::default())
            .unwrap_or_else(|error| panic!("a sampler: {error}"));
        let mut said = Vec::new();
        let _ = self
            .screen
            .serve_with(given, sampler, &mut |unavailable| said.push(unavailable));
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
    assert_eq!(shown.play(), RECORDED);
    let both = [
        rig.contribution(1, "scene", SourceExtent::Output),
        rig.contribution(2, "film", SourceExtent::Output),
    ];
    match compile(&both, &input_by_hand(&rig.device, SIZE), &NoRoom) {
        Err(refused) => taken(refused),
        Ok(_) => panic!("two writers of one output"),
    }
    rig.version.publish(1);
    assert_eq!(shown.play(), RECORDED, "the form in place goes on");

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
    let pushed = |source| push_of(&space, 0, source, SIZE, (0, 0));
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

/// Nothing new: the pass is skipped, image after image; the source drawn again, it records. Fault to be
/// seen: a stamp that always differs.
#[test]
fn a_still_view_records_no_final_pass() {
    let rig = Rig::new();
    let shown = rig.image();
    assert_eq!(shown.play(), RECORDED);
    for _ in 0..WARM {
        assert_eq!(shown.play(), UNCHANGED);
    }
    rig.version.publish(1);
    assert_eq!(shown.play(), RECORDED);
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

/// The pipeline of each format is ready when the loading ends, before any plan; the closed profiles are
/// never asked; nothing is asked after. Fault to be seen: the pipelines asked at the first plan.
#[test]
fn no_final_pipeline_is_created_after_the_loading() {
    let rig = Rig::unserved();
    let mut given = Given::all(&rig.device);
    let _ = rig.serve(&mut given);
    let sdr = AxisValues(u64::from(t3dd_base::saturated_u32(
        FinalProfile::Sdr.rank(),
    )));
    assert!(given.asked.iter().all(|(_, values)| *values == sdr));
    assert_eq!(given.asked.len(), SDR_FORMATS.len());
    given.loading_done = true;
    for format in SDR_FORMATS {
        rig.give_output(format);
        assert_eq!(rig.plan().format, format);
        assert_eq!(rig.image().play(), RECORDED);
        let _ = rig.serve(&mut given);
    }
    assert_eq!(given.asked.len(), SDR_FORMATS.len());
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
    assert_eq!(given.asked.len(), SDR_FORMATS.len());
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

/// The block of pushed data and the flags are those of the Slang source, in its order; the recipes are
/// those of the manifest, one for each format an output of the standard range may take. Fault to be seen:
/// two fields exchanged on one side alone.
#[test]
fn the_block_follows_its_slang_source() {
    let source = include_str!("../shaders/final_pass.slang");
    let block = source
        .split_once("struct FinalPassPush\n{")
        .and_then(|(_, after)| after.split_once("};"))
        .map(|(block, _)| block)
        .unwrap_or_else(|| panic!("the source declares its block"));
    let declared: Vec<(&str, &str)> = block
        .lines()
        .filter_map(|line| line.trim().strip_suffix(';')?.split_once(' '))
        .collect();
    let mirrored = [
        (
            "float4",
            "to_srgb_red",
            offset_of!(FinalPassPush, to_srgb_red),
        ),
        (
            "float4",
            "to_srgb_green",
            offset_of!(FinalPassPush, to_srgb_green),
        ),
        (
            "float4",
            "to_srgb_blue",
            offset_of!(FinalPassPush, to_srgb_blue),
        ),
        (
            "float2",
            "source_scale",
            offset_of!(FinalPassPush, source_scale),
        ),
        (
            "uint2",
            "source_size",
            offset_of!(FinalPassPush, source_size),
        ),
        ("uint", "source", offset_of!(FinalPassPush, source)),
        ("uint", "sampler", offset_of!(FinalPassPush, sampler)),
        ("uint", "flags", offset_of!(FinalPassPush, flags)),
        (
            "float",
            "paper_white",
            offset_of!(FinalPassPush, paper_white),
        ),
    ];
    assert_eq!(declared, mirrored.map(|(sort, field, _)| (sort, field)));
    let mut end = 0;
    for (sort, field, at) in mirrored {
        assert_eq!(at, end, "{field}");
        let parts = sort.trim_start_matches(char::is_alphabetic);
        end += size_of::<u32>() * parts.parse::<usize>().unwrap_or(1);
    }
    assert_eq!(end, size_of::<FinalPassPush>());
    assert_eq!(end, 80, "the bytes the specification counts");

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

    let manifest = include_str!("../shaders/manifest.toml");
    let recipes = [
        &SCREEN_PASS_FINAL_BGRA8,
        &SCREEN_PASS_FINAL_RGBA8,
        &SCREEN_PASS_FINAL_RGBA16F,
    ];
    for recipe in recipes {
        let format = target_of(recipe).as_str();
        let (_, after) = manifest
            .split_once(&format!("name = \"{}\"", recipe.name))
            .unwrap_or_else(|| panic!("the manifest declares {}", recipe.name));
        let declared = after.split("[[recipe]]").next().unwrap_or_default();
        assert!(
            declared.contains(&format!("targets = {{ colors = [\"{format}\"] }}")),
            "{} writes {format}",
            recipe.name
        );
        assert_eq!(declared.contains("axes = "), !recipe.axes.is_empty());
    }
    for format in SDR_FORMATS {
        assert!(
            recipes
                .iter()
                .any(|recipe| recipe.axes.is_empty() && target_of(recipe) == format),
            "a recipe of the standard range writes {format:?}"
        );
    }
}
