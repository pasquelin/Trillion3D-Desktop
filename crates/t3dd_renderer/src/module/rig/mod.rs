//! What the tests of the images draw with: the scenes, the outputs and the contributions of the
//! module, on the real graph of the images, without a host nor a conductor. A test says where the
//! objects are; the rig publishes them as the frame loop does, serves as the module does, and reads
//! back what a view shows by a hook of its own.
//!
//! The reference device runs no shader but makes every copy, so that what the processor sends is
//! read; a card runs the shaders of the package a test gives.

mod owner;
pub(super) mod probe;

use core::num::NonZeroUsize;
use core::time::Duration;
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use t3dd_alloc::{MemoryAccount, declare_account};
use t3dd_base::test_support::{TEST_WAIT_LIMIT, allocations_of, handle_at, name_key, until_within};
use t3dd_base::{
    EngineError, FrameIndex, ModuleName, MonotonicClock, NanoDuration, Nanos, RawHandle, TrackId,
};
use t3dd_collections::{NameId, intern};
use t3dd_ecs::EntityHandle;
use t3dd_frame::conductor::{ImageInput, OutputId};
use t3dd_frame::publish::{TransformRecord, flags};
use t3dd_frame::test_support::image_input;
use t3dd_geometry::{BuildParams, BuiltMesh, GeometryError, ShapeDesc, build_shape};
use t3dd_gpu::conformance::{open_reference_with, service_point, unrun_kernel, unrun_pipeline};
use t3dd_gpu::test_support::{serve_times, watched_device};
use t3dd_gpu::{
    DeviceOptions, EXTENT_AXES, GpuDevice, GpuError, NumberedImage, PipelineId, RegionOutcome,
    TextureFormat,
};
use t3dd_gpu_kernels::ScanPipelines;
use t3dd_math::{Quat, Vec3, WorldPosition};
use t3dd_module::{BackgroundTicket, JobTraits, ServiceRequester};
use t3dd_platform::WindowId;
use t3dd_present::OutputShared;
use t3dd_render_graph::graphs::{GraphBefore, TrialState};
use t3dd_render_graph::test_support::{compiled_by_hand, play_by_hand};
use t3dd_render_graph::{
    CompilePoster, CompileWork, Footprint, FootprintSource, GraphSettings, ImageEnd, OrderMode,
    OutputDesc, OutputHooks, OutputImage, PassDecision, PlanSwitches, RenderGraphError,
    RenderGraphs, RenderOutputId, ResourceShape, open_upload_regions,
};
use t3dd_tasks::test_support::KeptRuns;
use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, BoundGraph, CompletionPort, CoreOccupancy, GraphSlot,
    NodeSpec, PortId, RunWait, Scheduler, SchedulerConfig, VersionBase,
};
use t3dd_topology::test_support::{TEST_CORES, one_level_machine};

use self::owner::Owner;
use self::probe::{Probe, Seen};
use super::largest_buffer_bytes;
use super::output::{
    DrawnOutput, LeavingWorld, Making, OutputPlace, SLOTS_PER_IMAGE, ShownBy, scene_key,
};
use super::scene::{Accounts, SceneMaking, WorldScene, array_names};
use crate::component::RenderedMesh;
use crate::cull::CullTests;
use crate::helpers::card::{CardMaking, HelperCard};
use crate::helpers::passes::HelperPipelines;
use crate::pipelines::Pipelines;
use crate::raster::groups::GROUPS;
use crate::scene::card::Left;
use crate::scene::delta::DeltaKind;
use crate::scene::intake::{
    ImagesMade, IntakeOutput, IntakeSetup, SceneChannels, SceneIntake, SceneStep, ran,
};
use crate::scene::model::SceneCounts;
use crate::scene::named::NamedMeshes;
use crate::scene::passes::ScenePipelines;
use crate::scene::retry::RetryWaits;
use crate::scene::table::Place;
use crate::settings::{
    RenderCullSettings, RenderMeshSettings, RenderMeshletSettings, RenderPlainLightSettings,
    RenderSceneSettings, RenderViewSettings, build_params,
};
use crate::shaders::generated::{CullCounts, DrawDelta, PlainLight};
use crate::state::{CountsBook, OutputReport, ViewCounts, ViewRoom};
use crate::view::camera::{CameraPlace, Projection};
use crate::view::contribution::LeftOut;
use crate::view::culling::shared_room;
use crate::view::desc::{
    ALL_LAYERS, CameraSource, ViewChange, ViewDesc, ViewExtent, ViewKind, ViewOutputId, ViewRules,
};
use crate::view::head::HeadView;
use crate::view::hooks::SectionHooks;
use crate::view::light::plain_light;
use crate::view::passes::ViewPipelines;
use crate::view::table::{RenderViews, ViewBoard};

/// Fixed (test): no pause between two looks of a wait: the thread yields.
pub(super) const NO_PAUSE: Duration = Duration::ZERO;
/// Fixed (test): the places of the queue of the contributions.
const PLACES: usize = 16;
/// Fixed (test): long enough that nothing of the graph leaves during a test, in nanoseconds.
const NEVER_NS: u64 = u64::MAX / 2;
/// Fixed (test): how many times its texels a resource is given room for, past what any card asks.
const ROOM: u64 = 2;
/// Fixed (test): the alignment every card accepts for a resource.
const ALIGN: u64 = 65_536;

/// Room enough on every card: the exact footprint of a resource is that of the device, tested with
/// the graph.
struct RoomEnough;

impl FootprintSource for RoomEnough {
    fn footprint(&self, shape: &ResourceShape) -> Result<Footprint, RenderGraphError> {
        let bytes = match *shape {
            ResourceShape::Texture {
                extent,
                layers,
                samples,
                format,
                ..
            } => {
                extent.map(u64::from).iter().product::<u64>()
                    * u64::from(layers)
                    * u64::from(samples)
                    * format.texel_bytes()
            }
            ResourceShape::Buffer { bytes } => bytes,
        };
        Ok(Footprint {
            bytes: (bytes * ROOM).next_multiple_of(ALIGN),
            align: ALIGN,
        })
    }
}

/// The compilations of the graph, played by the thread of the test.
#[derive(Default)]
struct Compilations {
    posted: VecDeque<(BackgroundTicket, Box<CompileWork>)>,
    last: u32,
}

impl CompilePoster for Compilations {
    fn post(
        &mut self,
        work: Box<CompileWork>,
        _traits: JobTraits,
    ) -> Result<BackgroundTicket, EngineError> {
        self.last += 1;
        let ticket = t3dd_module::test_support::ticket(0, self.last);
        self.posted.push_back((ticket, work));
        Ok(ticket)
    }

    fn cancel_idle(&mut self, _ticket: BackgroundTicket) -> bool {
        // Played as soon as they are posted: none rests.
        false
    }
}

/// An owner of an output that adds nothing to its images.
struct NoNode;

impl OutputHooks for NoNode {
    fn head(&self, _image: &Arc<OutputImage>) -> Vec<NodeSpec> {
        Vec::new()
    }

    fn before_submit(&self, _image: &Arc<OutputImage>) -> Option<NodeSpec> {
        None
    }

    fn after_submit(&self, _image: &Arc<OutputImage>) -> Vec<NodeSpec> {
        Vec::new()
    }
}

/// What a device draws with: its pipelines.
pub(super) type Pipes = Box<dyn Fn(&GpuDevice) -> Pipelines>;

/// How a device is opened: `None` where there is none at the floor.
type Open<'o> = &'o dyn Fn() -> Result<Option<GpuDevice>, GpuError>;

/// How a shape is built.
pub(super) type BuildShape = fn(&ShapeDesc, &BuildParams) -> Result<BuiltMesh, GeometryError>;

/// What a rig is made with.
#[derive(Clone)]
pub(super) struct Rules {
    pub(super) extent: [u32; EXTENT_AXES],
    pub(super) outputs: u32,
    pub(super) scene: RenderSceneSettings,
    /// Whether the steps are read in the upload ring; that of the device when absent.
    pub(super) unified: Option<bool>,
    /// `render.cull.visible_capacity`.
    pub(super) visible_meshlets: Option<u32>,
    /// `render.cull.visible_capacity_total`.
    pub(super) visible_total: Option<u32>,
    /// Whether a conductor numbers the images and the card times their passes.
    pub(super) timed: bool,
    /// `render.cull.backface_cone` and `render.cull.small_meshlets`.
    pub(super) tests: CullTests,
    /// `render.meshlet.*`: how the shapes are cut.
    pub(super) meshlet: RenderMeshletSettings,
    /// What builds the shapes: the engine's own, unless a test wants a surface no shape gives.
    pub(super) build: BuildShape,
    /// `gpu.upload.bytes_per_image` of the reference device.
    pub(super) upload_region_bytes: Option<u64>,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            extent: [64, 48],
            outputs: 1,
            scene: RenderSceneSettings {
                block_slots: 64,
                waiting_capacity: 64,
                upload_unit_slots: 64,
                ..RenderSceneSettings::default()
            },
            unified: None,
            visible_meshlets: None,
            visible_total: None,
            timed: false,
            tests: RenderCullSettings::default().tests(),
            meshlet: RenderMeshletSettings::default(),
            build: build_shape,
            upload_region_bytes: None,
        }
    }
}

/// One step, its values as the frame loop publishes them.
#[derive(Clone, Debug, Default)]
pub(super) struct Step {
    pub(super) complete: bool,
    pub(super) head: Vec<DrawDelta>,
    pub(super) rows: Vec<DrawDelta>,
    pub(super) placements: Vec<TransformRecord>,
    pub(super) added: Vec<TransformRecord>,
}

/// An object of the world of the tests.
#[derive(Clone, Copy, Debug)]
pub(super) struct Object {
    pub(super) generation: u32,
    pub(super) mesh: RenderedMesh,
    pub(super) position: WorldPosition,
    pub(super) rotation: Quat,
    pub(super) scale: Vec3,
}

impl Object {
    pub(super) fn new(mesh: RenderedMesh, position: [f64; t3dd_math::AXES]) -> Self {
        Self {
            generation: 1,
            mesh,
            position: WorldPosition::from_array(position),
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }

    /// Its placement, as the entity `index` publishes it.
    pub(super) fn record(&self, index: u32) -> TransformRecord {
        TransformRecord::new(index, 0, self.position, self.rotation, self.scale)
    }

    /// The row of the change `kind` of the entity `index`.
    pub(super) fn row(&self, kind: DeltaKind, index: u32) -> DrawDelta {
        DrawDelta::of_row(kind, self.handle(index), &self.mesh, None)
    }

    pub(super) fn handle(&self, index: u32) -> RawHandle {
        let generation = core::num::NonZeroU32::new(self.generation);
        RawHandle::new(
            index,
            generation.unwrap_or_else(|| panic!("a generation is never zero")),
        )
    }
}

/// One output of the rig.
struct RigOutput {
    drawn: DrawnOutput,
    slot: GraphSlot,
    /// The form installed; none yet.
    form: Option<u64>,
}

/// The scenes, the outputs and the graph of the tests, on one device.
pub(super) struct Rig {
    pub(super) rules: Rules,
    /// The world the main track publishes, by the index of the entities.
    pub(super) objects: BTreeMap<u32, Object>,
    pub(super) board: Arc<ViewBoard>,
    pub(super) hooks: SectionHooks,
    /// The place of the camera of each view that names no entity.
    pub(super) cameras: BTreeMap<u64, CameraPlace>,
    /// The hooks left out by the contributions given.
    pub(super) left_out: Vec<LeftOut>,
    /// The views said to have less room than they ask, once each time it begins.
    pub(super) reduced: Vec<ViewRoom>,
    /// The contributions given.
    pub(super) given: u32,
    /// Who numbers the images; none when the graph alone does.
    numbering: Option<Numbering>,
    /// Whether the test holds the card: no region opens again after an image, and none is awaited.
    pub(super) card_held: bool,
    /// Whether the compilations of the graph rest: the test plays a long one.
    pub(super) compilations_held: bool,
    /// The complete publications the scene asked.
    pub(super) republished: u32,
    /// Whether the last point of service asked another by itself.
    pub(super) comes_back: bool,
    /// The meshes registered under a name.
    pub(super) named: NamedMeshes,
    /// Whether a scene asked an image at the last point of service.
    pub(super) wants_image: bool,
    /// The records of placement the last complete publication sent, and those it had no room for.
    pub(super) whole_sent: Option<(u32, u64)>,
    /// The entities without a mesh, cameras or lights: a complete publication places them too.
    pub(super) unseen: u32,
    /// The last counts read of each view, by the number of their image.
    pub(super) counts: Vec<(ViewOutputId, u64, CullCounts)>,
    /// What the card counted of each view at rest beside one drawn, at each such image.
    pub(super) rested: Vec<(ViewOutputId, u64, CullCounts)>,
    /// The same counts as the module keeps them, and the overflows it says.
    book: CountsBook,
    pub(super) overflows_said: u32,
    /// What the light is.
    pub(super) light: PlainLight,
    pub(super) probe: Arc<Probe>,
    republish: bool,
    step: u64,
    pub(super) now_ns: u64,
    pipelines: Pipelines,
    accounts: Accounts,
    names: [NameId; crate::scene::card::ArrayName::ALL.len()],
    outputs: Vec<RigOutput>,
    leaving: Vec<LeavingWorld>,
    /// What was left at the last point of service of what outputs show no more.
    pub(super) left: Left,
    scenes: Vec<WorldScene>,
    /// The scenes made again since: the card may read them still.
    scenes_left: Vec<WorldScene>,
    pub(super) graphs: RenderGraphs,
    compilations: Compilations,
    me: AttachedThread,
    owner: Owner,
    pub(super) device: Arc<GpuDevice>,
    // Dropped last: the watcher of the device runs on it.
    scheduler: Scheduler,
}

pub(super) fn account(name: &'static str) -> MemoryAccount {
    declare_account(name).unwrap_or_else(|error| panic!("the account {name}: {error:?}"))
}

pub(super) fn named(text: &str) -> NameId {
    intern(text).unwrap_or_else(|error| panic!("the name {text}: {error:?}"))
}

fn graph_settings(timing: bool) -> GraphSettings {
    GraphSettings {
        order: OrderMode::Memory,
        alias: true,
        cuts: None,
        arena: None,
        // As in a project: the targets are larger than the image.
        headroom_permille: 125,
        warn_permille: 1_000,
        switches: PlanSwitches {
            skip_unchanged: true,
            kept: true,
            split: true,
        },
        limit_passes: 256,
        limit_resources: 256,
        timing,
        unused_window_ns: NEVER_NS,
        shrink_after_ns: NEVER_NS,
        release_after_ns: NEVER_NS,
        neutral_buffer_bytes: 256,
        timing_images: 1,
        history_ns: 1,
        trial_lost_images: lost_images(),
        retry_after_ns: 1,
    }
}

/// The images as a conductor gives them, each with its number.
struct Numbering {
    runs: Arc<KeptRuns>,
    port: PortId,
    last: Option<NumberedImage>,
}

impl Numbering {
    fn on(scheduler: &Scheduler) -> Self {
        let runs = Arc::new(KeptRuns::new(NonZeroUsize::MIN));
        let port = scheduler
            .register_port(Arc::clone(&runs) as Arc<dyn CompletionPort>)
            .unwrap_or_else(|error| panic!("the port of the images: {error}"));
        Self {
            runs,
            port,
            last: None,
        }
    }

    /// The input of the next image of `stage`. Its number is never that the graph counts by itself.
    fn next(&mut self, stage: (OutputId, u32)) -> Box<ImageInput> {
        let _ = self.runs.take();
        let number = self.last.map_or(FIRST_NUMBER, |last| last.number.0 + 1);
        let input = image_input(stage, FrameIndex(number));
        self.last = Some(NumberedImage::of(&input));
        input
    }
}

/// Fixed (test): the number of the first image of a [`Numbering`].
const FIRST_NUMBER: u64 = 1_000;

/// The images a form loses in a row before it is given up: those of a project that sets nothing.
pub(super) fn lost_images() -> u32 {
    t3dd_render_graph::settings::RenderGraphTrialSettings::default().lost_images
}

/// Pipelines of the reference, which run nothing: one stands for the computations, one for the draws.
pub(super) fn unrun(device: &GpuDevice) -> Pipelines {
    // The largest block a pass of the render pushes, that of the shared kernels.
    let push = t3dd_gpu_kernels::format::PUSH_BYTES;
    let counted = account("render.tests");
    let pipeline: PipelineId =
        unrun_kernel(device, push, named("render.tests.unrun_kernel"), counted);
    let draws = unrun_pipeline(
        device,
        TextureFormat::R32Uint,
        push,
        named("render.tests.unrun"),
        counted,
    );
    let overlays = unrun_pipeline(
        device,
        TextureFormat::Rgba16Float,
        push,
        named("render.tests.unrun_overlay"),
        counted,
    );
    Pipelines {
        scene: ScenePipelines {
            apply_moves: pipeline,
            apply_steps: pipeline,
        },
        views: ViewPipelines {
            view_setup: pipeline,
            cull_instances: pipeline,
            spread: ScanPipelines {
                reduce: pipeline,
                spine: pipeline,
                downsweep: pipeline,
            },
            write_meshlet_dispatch: pipeline,
            cull_meshlets: pipeline,
            write_groups: pipeline,
            sort_groups: pipeline,
            encode_draws: pipeline,
            raster: [draws; GROUPS],
            shade_plain: pipeline,
        },
        helpers: Some(HelperPipelines {
            items: overlays,
            grid: overlays,
        }),
    }
}

impl Rig {
    /// The rig on the reference device.
    pub(super) fn reference(rules: Rules) -> Self {
        let mut options = DeviceOptions::default();
        options.objects.upload.bytes_per_image = rules.upload_region_bytes;
        let open = || open_reference_with(&options).map(Some);
        Self::on(rules, &open, &(Box::new(unrun) as Pipes))
            .unwrap_or_else(|| panic!("the reference device is always there"))
    }

    /// The rig on the device `open` gives, its pipelines those of `pipes`; `None` without a device.
    pub(super) fn on(rules: Rules, open: Open<'_>, pipes: &Pipes) -> Option<Self> {
        let started = watched_device(
            &SchedulerConfig::for_tests(1, 1),
            &one_level_machine(TEST_CORES),
            open,
        );
        let (scheduler, device) =
            started.unwrap_or_else(|error| panic!("the device of the tests: {error}"))?;
        let accounts = Accounts {
            records: account(super::accounts::RECORDS),
            sources: account(super::accounts::SOURCES),
            card: account(super::accounts::CARD),
            geometry: account(super::accounts::GEOMETRY),
            helpers: account(super::accounts::HELPERS),
        };
        let owner = Owner::on(&scheduler);
        let mut graphs = RenderGraphs::new(
            ModuleName("render_graph"),
            graph_settings(rules.timed),
            NonZeroUsize::new(PLACES).unwrap_or(NonZeroUsize::MIN),
            account("render.tests.graph"),
            Box::new(|_| Box::new(RoomEnough)),
            MonotonicClock::start(),
        );
        let outputs = (0..rules.outputs)
            .map(|rank| {
                output(
                    &mut graphs,
                    &device,
                    &scheduler,
                    &owner,
                    (rank, rules.extent),
                )
            })
            .collect();
        let me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
            .unwrap_or_else(|error| panic!("the thread of the test: {error}"));
        let probe = Arc::new(Probe::new(&device, rules.extent));
        let pipelines = pipes(&device);
        let numbering = rules.timed.then(|| Numbering::on(&scheduler));
        let board = Arc::new(ViewBoard::new());
        board.set_most(crate::view::table::VIEW_PLACES);
        Some(Self {
            rules,
            objects: BTreeMap::new(),
            board,
            hooks: SectionHooks::default(),
            cameras: BTreeMap::new(),
            left_out: Vec::new(),
            reduced: Vec::new(),
            given: 0,
            numbering,
            republished: 0,
            comes_back: false,
            named: NamedMeshes::default(),
            wants_image: false,
            card_held: false,
            compilations_held: false,
            whole_sent: None,
            unseen: 0,
            counts: Vec::new(),
            rested: Vec::new(),
            book: CountsBook::default(),
            overflows_said: 0,
            light: plain_light(&RenderPlainLightSettings::default()),
            probe,
            republish: false,
            step: 0,
            now_ns: 0,
            pipelines,
            accounts,
            names: array_names().unwrap_or_else(|error| panic!("the names: {error:?}")),
            outputs,
            leaving: Vec::new(),
            left: Left::Nothing,
            scenes: Vec::new(),
            scenes_left: Vec::new(),
            graphs,
            compilations: Compilations::default(),
            me,
            owner,
            device,
            scheduler,
        })
    }

    /// Adds the hook that reads back what the views show, their depth copied by `copy_depth`.
    pub(super) fn watch(&mut self, copy_depth: PipelineId) {
        let _ = self.hooks.add(Box::new(probe::ProbeHook {
            probe: Arc::clone(&self.probe),
            copy_depth,
        }));
    }

    /// Opens a view of the output `rank`, seen from `place`.
    pub(super) fn open_view(
        &mut self,
        rank: usize,
        kind: ViewKind,
        projection: Projection,
        place: CameraPlace,
    ) -> ViewOutputId {
        let desc = ViewDesc {
            name: name_key("test"),
            output: self.outputs[rank].drawn.place.graph,
            world: TrackId::MAIN,
            kind,
            projection,
            camera: CameraSource::Entity(EntityHandle::DANGLING),
            extent: ViewExtent::Output,
            layers: ALL_LAYERS,
            rules: ViewRules::default(),
        };
        let view = self
            .board
            .open(desc)
            .unwrap_or_else(|error| panic!("a view: {error}"));
        self.cameras.insert(view.raw().to_word(), place);
        view
    }

    /// What `render.status` says of the output `rank`.
    pub(super) fn report_of(&self, rank: usize) -> OutputReport {
        self.outputs[rank].drawn.report()
    }

    /// The card refuses the shaders of the aids.
    pub(super) fn refuse_helpers(&mut self) {
        self.pipelines.helpers = None;
    }

    /// The views, as another module asks them.
    pub(super) fn views(&self) -> RenderViews {
        RenderViews::new(Arc::clone(&self.board), self.owner.service.clone())
    }

    /// What `present` shares of the window of the output `rank`.
    pub(super) fn window_of(&self, rank: usize) -> Arc<OutputShared> {
        let shared = self.outputs[rank].drawn.place.shared.clone();
        shared.unwrap_or_else(|| panic!("the output of a window"))
    }

    /// Whether the service of the owner of the outputs was asked since the last call.
    pub(super) fn service_asked(&self) -> bool {
        self.owner.asked()
    }

    /// The output `rank`, as the graph names it.
    pub(super) fn graph_of(&self, rank: usize) -> RenderOutputId {
        self.outputs[rank].drawn.place.graph
    }

    /// Puts `object` in the world as the entity `index`, and gives the step that says it.
    pub(super) fn add(&mut self, index: u32, object: Object) -> Step {
        self.objects.insert(index, object);
        Step {
            rows: vec![object.row(DeltaKind::Add, index)],
            added: vec![object.record(index)],
            ..Step::default()
        }
    }

    /// Takes the entity `index` out of the world, and gives the step that says it.
    pub(super) fn remove(&mut self, index: u32) -> Step {
        let gone = self
            .objects
            .remove(&index)
            .unwrap_or_else(|| panic!("the entity {index} is there"));
        let (position, scale) = (gone.position, gone.scale);
        Step {
            head: vec![
                DrawDelta::header(false),
                DrawDelta::removed(gone.handle(index)),
            ],
            // The frame loop says it too, in the head lane of the placements.
            placements: vec![TransformRecord::new(
                index,
                flags::VANISHED,
                position,
                gone.rotation,
                scale,
            )],
            ..Step::default()
        }
    }

    /// Moves the entity `index`, and gives the step that says it.
    pub(super) fn move_to(&mut self, index: u32, position: [f64; t3dd_math::AXES]) -> Step {
        let object = self
            .objects
            .get_mut(&index)
            .unwrap_or_else(|| panic!("the entity {index} is there"));
        object.position = WorldPosition::from_array(position);
        Step {
            placements: vec![object.record(index)],
            ..Step::default()
        }
    }

    /// The complete publication of the world as it is: every entity placed, and the objects told as
    /// added a second time, as the frame loop does.
    pub(super) fn whole(&self) -> Step {
        let added: Vec<TransformRecord> = self
            .objects
            .iter()
            .map(|(index, object)| object.record(*index))
            .collect();
        let first = self.objects.keys().next_back().map_or(0, |last| last + 1);
        let unseen = (first..first + self.unseen).map(|index| {
            let place = WorldPosition::default();
            TransformRecord::new(index, 0, place, Quat::IDENTITY, Vec3::ONE)
        });
        Step {
            complete: true,
            head: vec![DrawDelta::header(true)],
            rows: self
                .objects
                .iter()
                .map(|(index, object)| object.row(DeltaKind::Add, *index))
                .collect(),
            placements: added.iter().copied().chain(unseen).collect(),
            added,
        }
    }

    /// One point of service, in the order of that of the module, then that of the graph.
    pub(super) fn serve(&mut self) {
        let _ = service_point(&self.device);
        if self.rules.timed {
            serve_times(&self.device);
        }
        let sizes = self
            .outputs
            .iter()
            .map(|output| (output.drawn.place.graph, output.drawn.place.extent.clone()))
            .collect();
        self.board.with(|table| table.set_outputs(sizes));
        let _ = self
            .board
            .with(|table| table.serve_helpers(Nanos(self.now_ns)));
        let open: Vec<(ViewOutputId, ViewDesc)> = self
            .board
            .with(|table| table.iter().map(|(view, desc)| (view, *desc)).collect());
        for output in &mut self.outputs {
            output.drawn.set_views(&open, &mut self.leaving);
        }
        self.follow_worlds();
        self.serve_helpers();
        self.read_counts();
        self.write_heads(&open);
        self.serve_scenes();
        self.give();
        open_upload_regions(&self.device);
        self.serve_graph();
    }

    /// Lowers or raises the triangles of a meshlet on the scenes there are, as a change of the setting
    /// does.
    pub(super) fn cut_meshes_at(&mut self, max_triangles: u32) {
        self.rules.meshlet.max_triangles = max_triangles;
        let outputs = self.outputs.iter_mut().map(|output| &mut output.drawn);
        let leaving = super::take_leaving(&mut self.scenes, &|_| true, outputs);
        self.scenes_left.extend(leaving);
    }

    fn follow_worlds(&mut self) {
        let shown = self
            .outputs
            .iter()
            .any(|held| held.drawn.worlds().next().is_some());
        if shown && self.scenes.is_empty() {
            self.scenes.push(self.scene_of(TrackId::MAIN));
            // A consumer inscribed receives a complete publication first.
            self.republish = true;
        }
    }

    fn serve_helpers(&mut self) {
        let tag = HelperCard::tag(self.accounts.helpers)
            .unwrap_or_else(|error| panic!("the name of the aids: {error:?}"));
        let making = CardMaking {
            device: &self.device,
            tag: &tag,
            capacity: self.board.with(|table| table.helper_capacity()),
            now: Nanos(self.now_ns),
            waits: &RetryWaits::new(1, 1),
        };
        let board = &self.board;
        let feed_of = |view| board.with(|table| table.helper_feed(view).cloned());
        for output in &mut self.outputs {
            let _ = output.drawn.serve_helpers(&feed_of, &making);
        }
    }

    fn read_counts(&mut self) {
        let device = &self.device;
        let mut left = Left::Nothing;
        self.leaving.retain_mut(|leaving| {
            let here = leaving.serve(device, &mut |_| {});
            left = left.max(here);
            here != Left::Nothing
        });
        self.left = left;
        let (counts, book, said) = (&mut self.counts, &mut self.book, &mut self.overflows_said);
        let rested = &mut self.rested;
        let when = (Nanos(self.now_ns), NanoDuration(NEVER_NS));
        for output in &mut self.outputs {
            let _ = output.drawn.read_counts(&self.device, &mut |read| {
                let every = read.views.iter().zip(read.counts);
                let at_rest = every.filter(|(_, held)| held.rests != 0);
                rested.extend(at_rest.map(|(view, held)| (*view, read.image, *held)));
                for (view, held) in read.drawn() {
                    counts.retain(|(seen, ..)| *seen != view);
                    counts.push((view, read.image, *held));
                    let held = ViewCounts {
                        view,
                        image: read.image,
                        counts: *held,
                    };
                    *said += u32::from(book.note(held, when));
                }
            });
        }
    }

    fn write_heads(&self, open: &[(ViewOutputId, ViewDesc)]) {
        let near_m = RenderViewSettings::default().near_m;
        for output in &self.outputs {
            let missed = output.drawn.write_heads(
                &mut |view, parts| {
                    let (_, desc) = open.iter().find(|(held, _)| *held == view)?;
                    let held = self.board.with(|table| table.held(view));
                    let place = self.cameras.get(&view.raw().to_word()).copied();
                    Some(HeadView {
                        entity: None,
                        place: match held {
                            Some(_) => place.unwrap_or_default(),
                            None => place?,
                        },
                        held,
                        projection: desc.projection.with_near(near_m),
                        layers: desc.layers,
                        size: desc.extent,
                        values: parts.values,
                        extent: parts.extent,
                        helpers: parts.helpers,
                        window: parts.window,
                    })
                },
                &self.light,
            );
            assert!(!missed, "no head runs during a point of service");
        }
    }

    fn serve_scenes(&mut self) {
        let params = build_params(&self.rules.meshlet, &RenderMeshSettings::default());
        self.comes_back = false;
        self.wants_image = false;
        for scene in &mut self.scenes {
            let images: Vec<&ImagesMade> = self
                .outputs
                .iter()
                .filter_map(|output| output.drawn.images_of(scene.world))
                .chain(
                    self.leaving
                        .iter()
                        .filter_map(|held| held.images_of(scene.world)),
                )
                .collect();
            let done = ImagesMade::done(images.into_iter());
            scene.set_visible_capacity(self.rules.visible_meshlets);
            let named = &self.named;
            let served = scene.serve(&self.device, (done, Nanos(self.now_ns)), &mut |scene| {
                scene.follow_names(named);
            });
            let did = served
                .scene
                .unwrap_or_else(|| panic!("no head holds the scene at a point of service"));
            assert!(!did.over_budget, "the memory of the tests is never short");
            for work in &did.wanted {
                let built = (self.rules.build)(&work.shape.desc(), &params)
                    .unwrap_or_else(|error| panic!("a shape of the tests: {error:?}"));
                let _ = scene
                    .shared
                    .scene
                    .with(|scene| scene.built(work, Ok(built)));
            }
            self.comes_back |= did.again || did.under_way;
            self.wants_image |= did.wants_image;
            if did.republish {
                self.republish = true;
                self.republished += 1;
            }
        }
    }

    fn give(&mut self) {
        let sink = self.graphs.sink();
        let making = Making {
            device: &self.device,
            sink: &sink,
            service: &self.owner.service,
            pipelines: Some(self.pipelines),
            hooks: &self.hooks,
            screen: None,
            board: &self.board,
            unified: self
                .rules
                .unified
                .unwrap_or_else(|| self.device.adapter_info().unified_memory),
            max_triangles: self.rules.meshlet.max_triangles,
            tests: self.rules.tests,
            visible_total: shared_room(
                self.rules.visible_total,
                largest_buffer_bytes(&self.device),
            ),
        };
        for output in &mut self.outputs {
            let mut made = output.drawn.give(&making, &self.scenes);
            self.given += u32::from(made.given);
            self.left_out.append(&mut made.left_out);
            self.reduced.append(&mut made.reduced);
        }
    }

    fn serve_graph(&mut self) {
        let compiler = self.scheduler.graph_compiler();
        self.now_ns += 1;
        let _ = self
            .graphs
            .serve(&compiler, self.now_ns, &mut self.compilations);
        while !self.compilations_held
            && let Some((ticket, work)) = self.compilations.posted.pop_front()
        {
            let end = compiled_by_hand(work);
            let _ = self
                .graphs
                .compile_ended(ticket, end, &compiler, self.now_ns);
            let _ = self
                .graphs
                .serve(&compiler, self.now_ns, &mut self.compilations);
        }
        for output in &mut self.outputs {
            let id = output.drawn.place.graph;
            let refused = self.graphs.faults.refused;
            let refused = refused.map(|code| RenderGraphError::Refused { code });
            let failure = self.graphs.failure(id);
            // Rejected by the test alone (`go_back`).
            let rejected = matches!(failure, Some(RenderGraphError::FormRejected { .. }));
            assert!(
                failure.is_none() || failure == refused || rejected,
                "{failure:?}"
            );
            let Some(graph) = self.graphs.take_ready_graph(id) else {
                continue;
            };
            put_in_force(&self.scheduler, &mut self.graphs, output, graph);
        }
    }

    /// Asks another form of the same passes for every output, at the next point of service.
    pub(super) fn ask_another_form(&mut self) {
        self.graphs.apply_settings(GraphSettings {
            order: OrderMode::Declared,
            ..graph_settings(self.rules.timed)
        });
    }

    /// Whether the form of the output `rank` is on trial.
    pub(super) fn is_on_trial(&self, rank: usize) -> bool {
        let id = self.outputs[rank].drawn.place.graph;
        let facts = self.graphs.output_facts(id);
        facts.is_some_and(|facts| facts.trial == TrialState::OnTrial)
    }

    /// The form of the output `rank` on trial is given up: the one before it takes its place back.
    pub(super) fn go_back(&mut self, rank: usize) {
        let compiler = self.scheduler.graph_compiler();
        let output = &mut self.outputs[rank];
        let form = output.form.unwrap_or_else(|| panic!("a form"));
        let id = output.drawn.place.graph;
        let Ok(GraphBefore::Graph(graph)) = self.graphs.graph_before(id, form, &compiler) else {
            panic!("a form proved before");
        };
        put_in_force(&self.scheduler, &mut self.graphs, output, graph);
    }

    /// One image of the output `rank`, given `steps`: its head, then its passes once it has some.
    /// How it ended.
    pub(super) fn image(&mut self, rank: usize, steps: &[Step]) -> Option<ImageEnd> {
        self.head(rank, steps);
        self.passes(rank)
    }

    /// The head of an image of the output `rank`, given `steps`.
    pub(super) fn head(&mut self, rank: usize, steps: &[Step]) {
        let first = self.step + 1;
        self.step += t3dd_base::saturated_u64(steps.len());
        self.head_from(rank, first, steps);
    }

    /// The same, `steps` numbered from `first`: those another output took already are named again.
    pub(super) fn head_from(&mut self, rank: usize, first: u64, steps: &[Step]) {
        for (world, intake) in self.outputs[rank].drawn.intakes(&self.owner.service) {
            let scene = self
                .scenes
                .iter()
                .find(|scene| scene.world == world)
                .unwrap_or_else(|| panic!("the scene of a world shown"));
            feed(&intake, scene, first, steps);
        }
    }

    /// One image of the output `rank`, given `steps`, on the thread of the test: whether it was
    /// gathered, and the allocations its heads and its passes made. The card plays none of it: the
    /// next image carries the same records.
    pub(super) fn image_by_hand(&mut self, rank: usize, steps: &[Step]) -> (bool, u64) {
        let first = self.step + 1;
        self.step += t3dd_base::saturated_u64(steps.len());
        let output = &self.outputs[rank].drawn;
        let intakes = output.intakes(&self.owner.service);
        let Some(image) = self.graphs.image(output.place.graph) else {
            panic!("the passes of the image are ready");
        };
        let mut left = false;
        let made = allocations_of!(|| {
            for (world, intake) in &intakes {
                if let Some(scene) = self.scenes.iter().find(|scene| scene.world == *world) {
                    feed(intake, scene, first, steps);
                }
            }
            left = play_by_hand(&image, &self.device);
        });
        (left, made)
    }

    /// A scene of `world` that no point of service knows.
    fn scene_of(&self, world: TrackId) -> WorldScene {
        let making = SceneMaking {
            settings: &self.rules.scene,
            accounts: &self.accounts,
            names: self.names,
            readers: NonZeroUsize::new(usize::from(TEST_CORES)).unwrap_or(NonZeroUsize::MIN),
            images: 0,
        };
        WorldScene::new(world, &making)
    }

    /// An output with the views open, all of `world`, the scene of that world, and who their images
    /// ask: for a conductor that feeds them.
    pub(super) fn output_and_scene(
        &self,
        world: TrackId,
    ) -> (DrawnOutput, WorldScene, ServiceRequester) {
        let of_rig = &self.outputs[0].drawn;
        let mut drawn = DrawnOutput::new(of_rig.shown_by, of_rig.place.clone());
        let open: Vec<(ViewOutputId, ViewDesc)> = self.board.with(|table| {
            let views = table.iter();
            views
                .map(|(view, desc)| (view, ViewDesc { world, ..*desc }))
                .collect()
        });
        drawn.set_views(&open, &mut Vec::new());
        let mut scene = self.scene_of(world);
        if let Some(settled) = self.scenes.first() {
            // Its arrays are on the card: an image takes the steps.
            scene.shared = Arc::clone(&settled.shared);
        }
        (drawn, scene, self.owner.service.clone())
    }

    /// What makes the consumer of the first world of the output `rank`, given the channels and the
    /// track it reads.
    pub(super) fn consumer(
        &self,
        rank: usize,
    ) -> impl FnOnce(SceneChannels, TrackId) -> SceneIntake + Send + 'static + use<> {
        let shared = self.scenes.first().map(|scene| Arc::clone(&scene.shared));
        let mut intakes = self.outputs[rank].drawn.intakes(&self.owner.service);
        move |channels, track| {
            let (Some(shared), Some((world, output))) = (shared, intakes.pop()) else {
                panic!("a view shows a world");
            };
            let setup = IntakeSetup {
                key: scene_key(world),
                module: super::MODULE_NAME,
                track,
                slots_per_image: SLOTS_PER_IMAGE,
            };
            SceneIntake::new(&setup, channels, shared, output)
                .unwrap_or_else(|error| panic!("the consumer of the scene: {error}"))
        }
    }

    /// The last image, as the conductor of the test numbered it.
    pub(super) fn last_numbered(&self) -> NumberedImage {
        let numbering = self.numbering.as_ref();
        numbering
            .and_then(|numbering| numbering.last)
            .unwrap_or_else(|| panic!("an image numbered: `Rules::timed`"))
    }

    /// The number of the last step published.
    pub(super) fn last_step(&self) -> u64 {
        self.step
    }

    /// The passes of an image of the output `rank`; `None` without a form yet.
    pub(super) fn passes(&mut self, rank: usize) -> Option<ImageEnd> {
        let output = &self.outputs[rank];
        let form = output.form?;
        let (band, base) = (Band::Frame, VersionBase(0));
        let ticket = match self.numbering.as_mut().zip(output.drawn.place.stage) {
            Some((numbering, stage)) => {
                let input = numbering.next(stage);
                let run = self
                    .me
                    .run_graph_owned(output.slot, band, base, input, numbering.port);
                run.unwrap_or_else(|refused| panic!("an image: {}", refused.error))
            }
            None => self
                .me
                .run_graph(output.slot, band, base)
                .unwrap_or_else(|error| panic!("an image: {error}")),
        };
        match self.me.wait(ticket) {
            Ok(RunWait::Finished(_)) => {}
            other => panic!("an image that ends: {other:?}"),
        }
        let end = output.drawn.place.outcome.last();
        // What the frame loop does between two images: the next one takes a region the card is done
        // with.
        let device = &self.device;
        let mut open = || {
            // Each asked: one the card still reads holds back no other.
            let regions = 0..device.upload_ring().regions();
            regions.fold(true, |all, region| {
                all & (device.begin_upload_region(region) == Ok(RegionOutcome::Opened))
            })
        };
        if self.card_held {
            let _ = open();
        } else {
            let opened = until_within(TEST_WAIT_LIMIT, NO_PAUSE, &mut open);
            assert!(opened, "the card ends the image");
        }
        if ran(end) {
            let id = output.drawn.place.graph;
            self.graphs
                .form_proved(id, form)
                .unwrap_or_else(|error| panic!("the form proved: {error}"));
        }
        Some(end)
    }

    /// Serves and draws until every output drew the whole world once: every object has a slot, its
    /// mesh is on the card, nothing waits to be sent, and an image that left carried it all.
    pub(super) fn settle(&mut self) {
        let mut quiet = 0;
        let came = until_within(TEST_WAIT_LIMIT, NO_PAUSE, &mut || {
            self.serve();
            if core::mem::take(&mut self.republish) {
                let whole = self.whole();
                self.head(0, core::slice::from_ref(&whole));
                self.whole_sent = self
                    .shared()
                    .link
                    .lots
                    .read(|lot| (lot.plan.records(), lot.plan.lost()));
                let _ = self.passes(0);
                quiet = 0;
            }
            let drawn = (0..self.outputs.len())
                .map(|rank| self.image(rank, &[]))
                .all(|end| end.is_some_and(ran));
            if drawn && self.is_whole() && !self.republish {
                quiet += 1;
            } else {
                quiet = 0;
            }
            // Twice: the image that carried the last change, then one that found it there.
            quiet > 1
        });
        assert!(
            came,
            "the world is drawn whole: {:?}, {}",
            self.scene_counts(),
            self.with_scene(|scene| {
                let model = &scene.model;
                format!(
                    "{} instances of {}, {} waiting, {} without their mesh, changes {}, the card waits {}",
                    model.instances(),
                    self.objects.len(),
                    model.waiting(),
                    model.mesh_pending(),
                    model.has_changes(),
                    scene.card.waits(),
                )
            })
        );
    }

    pub(super) fn is_whole(&self) -> bool {
        self.with_scene(|scene| {
            let model = &scene.model;
            model.instances() == t3dd_base::saturated_u32(self.objects.len())
                && model.waiting() == 0
                && model.mesh_pending() == 0
                && !model.has_changes()
                && !scene.card.waits()
                && self
                    .shared()
                    .link
                    .lots
                    .read(|lot| !lot.has_work())
                    .unwrap_or(false)
        })
    }

    /// The changes of the scenes the images of the output `rank` recorded, and the bytes they sent.
    pub(super) fn brought(&self, rank: usize) -> (u64, u64) {
        self.outputs[rank].drawn.brought()
    }

    /// Reads the scene of the main world.
    pub(super) fn with_scene<R>(
        &self,
        read: impl FnOnce(&crate::scene::intake::DeviceScene) -> R,
    ) -> R {
        self.shared()
            .scene
            .with(|scene| read(scene))
            .unwrap_or_else(|| panic!("nothing holds the scene"))
    }

    pub(super) fn shared(&self) -> &Arc<crate::scene::intake::SharedScene> {
        match self.scenes.first() {
            Some(scene) => &scene.shared,
            None => panic!("a view shows the main world"),
        }
    }

    pub(super) fn scene_counts(&self) -> SceneCounts {
        self.with_scene(|scene| scene.model.counts())
    }

    /// The room of each view of the output `rank` in the list of the visible meshlets.
    pub(super) fn rooms(&self, rank: usize) -> Vec<ViewRoom> {
        self.outputs[rank].drawn.rooms().collect()
    }

    /// Another room asked for `view`; that of the setting for `None`.
    pub(super) fn ask_room(&self, view: ViewOutputId, visible_capacity: Option<u32>) {
        let rules = ViewRules {
            visible_capacity,
            ..ViewRules::default()
        };
        let change = ViewChange {
            rules: Some(rules),
            ..ViewChange::default()
        };
        self.board
            .set(view, &change)
            .unwrap_or_else(|error| panic!("the room of a view: {error}"));
    }

    /// The slots and the visible meshlets a view that asks no room of its own has room for.
    pub(super) fn view_room(&self) -> (u32, u32) {
        self.scenes.first().map_or((0, 0), WorldScene::view_room)
    }

    /// The entity whose instance is in `slot`.
    pub(super) fn entity_of(&self, slot: u32) -> Option<u32> {
        self.with_scene(|scene| {
            self.objects
                .keys()
                .copied()
                .find(|index| scene.model.place(*index) == Place::Slot(slot))
        })
    }

    /// The form of the output `rank`: its passes, and what each did at the last image.
    pub(super) fn decisions(&self, rank: usize) -> Vec<(String, Option<PassDecision>)> {
        let id = self.outputs[rank].drawn.place.graph;
        let Some(image) = self.graphs.image(id) else {
            return Vec::new();
        };
        image
            .form()
            .pass_names()
            .enumerate()
            .map(|(position, name)| (name.as_str().to_owned(), image.decision(position)))
            .collect()
    }

    /// Whether the output `rank` was given its passes, its consumers, and the scenes there are.
    pub(super) fn work(&self, rank: usize) -> (bool, usize, usize) {
        let drawn = &self.outputs[rank].drawn;
        (drawn.is_given(), drawn.worlds().count(), self.scenes.len())
    }

    /// Whether the form of the output `rank` lost so many images in a row that it is given up.
    pub(super) fn gives_up(&self, rank: usize) -> bool {
        self.outputs[rank].drawn.place.outcome.gives_up()
    }

    /// The stage of the output `rank`, drawn before the conductor added it, is added now. Whether
    /// it was taken for another output.
    pub(super) fn add_stage_late(&mut self, rank: usize) -> bool {
        let drawn = &mut self.outputs[rank].drawn;
        let added = drawn.place.clone();
        drawn.place.stage = None;
        drawn.follow(added, &mut self.leaving)
    }

    /// The forms compiled for the output `rank` since it opened.
    pub(super) fn compiled(&self, rank: usize) -> u64 {
        let id = self.outputs[rank].drawn.place.graph;
        self.graphs
            .output_facts(id)
            .map_or(0, |facts| facts.compiled)
    }

    /// Another size for the output `rank`, as its window writes it.
    pub(super) fn resize(&self, rank: usize, extent: [u32; EXTENT_AXES]) {
        self.outputs[rank].drawn.place.extent.write(extent);
    }

    /// Draws an image of the output `rank` that changes nothing, and gives what `view` shows in it.
    pub(super) fn seen(&mut self, rank: usize, view: ViewOutputId) -> Seen {
        let (slots, _) = self.view_room();
        let rooms = self.rooms(rank).into_iter();
        let meshlets = rooms
            .filter(|room| room.view == view)
            .map(|room| room.granted)
            .sum();
        self.probe.ask(&self.device, view, [slots, meshlets]);
        let mut taken = None;
        let mut asked = false;
        let mut last = None;
        let came = until_within(TEST_WAIT_LIMIT, NO_PAUSE, &mut || {
            self.serve();
            if !asked {
                let end = self.image(rank, &[]);
                last = end;
                asked = end.is_some_and(ran) && self.probe.is_under_way();
            }
            taken = self.probe.take(&self.device);
            taken.is_some()
        });
        assert!(
            came,
            "the image of the view is read back: asked {asked}, the last image {last:?}"
        );
        taken.unwrap_or_else(|| panic!("the image of the view"))
    }
}

/// Gives `scene` the steps of an image, numbered from `first`, by its head `intake`.
fn feed(intake: &IntakeOutput, scene: &WorldScene, first: u64, steps: &[Step]) {
    intake.head(&scene.shared, &[], |scene, lot, link| {
        let open = scene.open(lot);
        if open {
            for (number, step) in (first..).zip(steps) {
                let step = SceneStep {
                    number,
                    complete: step.complete,
                    head: core::slice::from_ref(&step.head),
                    rows: core::slice::from_ref(&step.rows),
                    placements: core::slice::from_ref(&step.placements),
                    added: core::slice::from_ref(&step.added),
                };
                scene.apply(lot, &step);
            }
        }
        scene.close(lot, link, open);
    });
}

/// Puts `graph` in the place of the graph of `output`, and says it in force.
fn put_in_force(
    scheduler: &Scheduler,
    graphs: &mut RenderGraphs,
    output: &mut RigOutput,
    graph: BoundGraph,
) {
    let id = output.drawn.place.graph;
    let _ = scheduler.clear_graph(output.slot);
    if let Err(refused) = scheduler.install_graph(output.slot, graph) {
        panic!("the graph of the image: {}", refused.error);
    }
    graphs
        .graph_in_force(id)
        .unwrap_or_else(|error| panic!("the graph in force: {error}"));
    output.form = graphs.form_in_force(id);
}

/// An output of `extent` pixels, of rank `rank`, that no window shows.
fn output(
    graphs: &mut RenderGraphs,
    device: &Arc<GpuDevice>,
    scheduler: &Scheduler,
    owner: &Owner,
    (rank, extent): (u32, [u32; EXTENT_AXES]),
) -> RigOutput {
    let access = device
        .image_access()
        .unwrap_or_else(|error| panic!("the gate of the images: {error}"));
    let desc = OutputDesc {
        name: name_key(&format!("output_{rank}")),
        access,
        images_in_flight: 1,
        extent,
        guard_band_permille: 0,
        views: 1,
        owner: owner.service.clone(),
    };
    let graph = graphs
        .open_output(desc, Box::new(NoNode))
        .unwrap_or_else(|error| panic!("an output: {error}"));
    let window = WindowId::from_raw(handle_at(rank));
    let place = OutputPlace {
        shared: Some(Arc::new(OutputShared::new(window))),
        graph,
        stage: Some(owner::stage(rank)),
        extent: graphs
            .extent_handle(graph)
            .unwrap_or_else(|error| panic!("its extent: {error}")),
        outcome: graphs
            .outcome_handle(graph)
            .unwrap_or_else(|error| panic!("its outcome: {error}")),
    };
    let slot = scheduler
        .reserve_graph_slot()
        .unwrap_or_else(|error| panic!("a slot of a graph: {error}"));
    RigOutput {
        drawn: DrawnOutput::new(ShownBy::Window(window), place),
        slot,
        form: None,
    }
}
