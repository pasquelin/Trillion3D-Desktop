//! The game measured: the engine of a shipped game started by its facade, and the one module that
//! makes the scene, opens its views on an output no window shows, waits for the first whole image,
//! then counts the images.

use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use bench_runner::ParamsReader;
use serde_json::{Value, json};
use t3dd_alloc::AllocatorChoice;
use t3dd_base::{
    EngineError, HasErrorCode, HostKind, HostProfile, HostSet, ModuleName, MonotonicClock,
    NO_MODULES, NameKey, NanoDuration, Nanos, TrackId,
};
use t3dd_command::{CallRequest, CallSource, Grants, Registry};
use t3dd_ecs::spatial::Placement;
use t3dd_ecs::{Component, ReflectedValues, World};
use t3dd_engine::EngineBuilder;
use t3dd_gpu::{EXTENT_AXES, NumberedImage};
use t3dd_module::{
    BuildMark, ModuleDeclarations, ModuleDefinition, ModuleOpener, PrepareContext, PreparedModule,
    PresentModule, RunningModule, ServiceContext, StartOutput, StopContext,
};
use t3dd_render_graph::{PassSetBuilder, RenderGraphState, RenderOutputId};
use t3dd_renderer::component::{MeshSource, RenderedMesh};
use t3dd_renderer::{
    ALL_LAYERS, CameraSource, Projection, RenderError, RenderModule, SectionHook, ViewDesc,
    ViewExtent, ViewFacts, ViewKind, ViewOutputId, ViewResources, ViewRules, ViewSection,
};

use crate::images::{ImageLog, centiles};
use crate::offscreen::{ImageWatch, Offscreen, OffscreenRules};
use crate::{fields, scene};

/// The field: from the start of the module to the first image that holds the whole scene, in
/// milliseconds.
const WHOLE_AFTER_MS: &str = "whole_after_ms";
/// The field: the images whose processor time was read: the last ones the graph keeps.
const CPU_IMAGES: &str = "cpu_images";
/// The field: how long the last compilation of the graph of the scene took, in nanoseconds.
const GRAPH_COMPILE_NS: &str = "graph_compile_ns";
/// The field: the counts of the last image of each view.
const COUNTS: &str = "counts";
/// Fixed (format): the name of the module of the bench.
pub const MODULE_NAME: ModuleName = ModuleName("bench_scene");
/// Fixed (format): the command that stops the engine.
const STOP: &str = "engine.stop";
/// Fixed (math): the nanoseconds of a millisecond.
const NANOS_PER_MILLI: f64 = 1e6;
/// Fixed (structure): the time between two looks at the scene while it is waited for: twenty a
/// second. None is taken while the images are counted.
const LOOK: NanoDuration = NanoDuration::from_millis(50);
/// Fixed (structure): the least time between the starts of two images: a tenth of a millisecond, so
/// that the card and the processor alone give the cadence.
const PERIOD: NanoDuration = NanoDuration(100_000);

/// What the launch asks.
#[derive(Clone, Debug)]
struct Asked {
    objects: u32,
    meshes: u32,
    views: u32,
    extent: [u32; EXTENT_AXES],
    warmup: Duration,
    measure: Duration,
    limit: Duration,
}

impl Asked {
    fn read(reader: &ParamsReader<'_>) -> Result<Self, String> {
        Ok(Self {
            objects: reader.whole_u32(fields::OBJECTS)?,
            meshes: reader.whole_u32(fields::MESHES)?.max(1),
            views: reader.whole_u32(fields::VIEWS)?.max(1),
            extent: [
                reader.whole_u32(fields::WIDTH)?,
                reader.whole_u32(fields::HEIGHT)?,
            ],
            warmup: reader.millis(fields::WARMUP_MS)?,
            measure: reader.millis(fields::MEASURE_MS)?,
            limit: reader.millis(fields::WAIT_LIMIT_MS)?,
        })
    }
}

/// What the module reads as it is prepared, and what it answers: the engine makes it from a static.
static ASKED: OnceLock<Asked> = OnceLock::new();
static ANSWER: Mutex<Option<Result<Value, String>>> = Mutex::new(None);

/// One launch: the engine runs until the module stops it.
pub fn run(reader: &ParamsReader<'_>, allocator: AllocatorChoice) -> Result<Value, String> {
    let asked = Asked::read(reader)?;
    ASKED
        .set(asked)
        .map_err(|_| "one launch measures one case".to_owned())?;
    let _status = EngineBuilder::new(HostKind::Game, HostProfile::ShippedGame)
        .modules(MODULES, NO_MODULES, MARK)
        // None: a shipped game takes its project from its working folder, which the command gives.
        .arguments(Vec::<String>::new())
        .allocator(allocator)
        .run_to_exit();
    ANSWER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .unwrap_or_else(|| Err("the engine stopped before the end of the measure".to_owned()))
}

/// A hook that declares no pass and does not rest: every view is drawn at each image, though the
/// scene does not move.
struct EveryImage;

impl SectionHook for EveryImage {
    fn section(&self) -> ViewSection {
        ViewSection::Export
    }

    fn declare(
        &self,
        _view: &ViewFacts,
        _resources: &ViewResources,
        _set: &mut PassSetBuilder,
    ) -> Result<(), RenderError> {
        Ok(())
    }
}

/// The module of the bench.
#[derive(Debug)]
struct SceneModule;

static SCENE: SceneModule = SceneModule;

impl ModuleDefinition for SceneModule {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let asked = ASKED.get().cloned().ok_or_else(|| {
            EngineError::new(
                t3dd_renderer::codes::VIEW_INVALID,
                t3dd_base::message!("the bench gave no case"),
            )
        })?;
        context.opener().request_service();
        Ok(Box::new(Prepared {
            asked,
            commands: context.shared_commands(),
            opener: context.opener().clone(),
            clock: context.clock(),
        }))
    }
}

/// The module prepared.
struct Prepared {
    asked: Asked,
    commands: Arc<Registry>,
    opener: ModuleOpener,
    clock: MonotonicClock,
}

/// The name of the mesh of the seed `seed`.
fn mesh_name(seed: u32) -> Result<NameKey, EngineError> {
    NameKey::new(&format!("bench_mesh_{seed}"))
        .map_err(|error| EngineError::new(error.code(), t3dd_base::message!("a mesh has no name")))
}

/// Creates the instances of the scene in `world`, then its cameras, which it gives.
fn create_scene(
    world: &mut World,
    asked: &Asked,
) -> Result<Vec<t3dd_ecs::EntityHandle>, EngineError> {
    let refused = |error: t3dd_ecs::EcsError| {
        EngineError::new(
            error.code(),
            t3dd_base::message!("the scene of the bench is refused"),
        )
    };
    let names = (0..asked.meshes)
        .map(mesh_name)
        .collect::<Result<Vec<_>, _>>()?;
    for (rank, name) in (0..asked.objects).zip(names.iter().cycle()) {
        let mesh = RenderedMesh {
            mesh: MeshSource::Named(*name),
            ..RenderedMesh::default()
        };
        world
            .create_now(&mut ReflectedValues(&[
                (Placement::DECL, &scene::placement(rank, asked.objects)),
                (RenderedMesh::DECL, &mesh),
            ]))
            .map_err(refused)?;
    }
    (0..asked.views)
        .map(|rank| {
            let place = scene::camera(rank, asked.views, asked.objects);
            world
                .create_now(&mut ReflectedValues(&[(Placement::DECL, &place)]))
                .map_err(refused)
        })
        .collect()
}

impl PreparedModule for Prepared {
    fn install(
        self: Box<Self>,
        ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        let cameras = create_scene(ctx.world, &self.asked)?;
        // A second more than the measure: its last image comes back past its end.
        let lasts = self.asked.measure + Duration::from_secs(1);
        let log = Arc::new(ImageLog::new(
            u64::try_from(lasts.as_millis()).unwrap_or(u64::MAX),
        ));
        let watch: Arc<dyn ImageWatch> = Arc::<ImageLog>::clone(&log);
        let offscreen = Offscreen::new(OffscreenRules {
            extent: self.asked.extent,
            period: PERIOD,
            watch: Some(watch),
        });
        let started = self.clock.now();
        Ok(Box::new(Running {
            asked: self.asked,
            commands: self.commands,
            opener: self.opener,
            clock: self.clock,
            cameras,
            offscreen,
            log,
            views: Vec::new(),
            prepared: false,
            started,
            step: Step::Waiting,
            next_look: Some(started),
        }))
    }
}

/// Where the measure is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// The whole scene is not in an image yet.
    Waiting,
    /// It is, `whole` after the start: drawn until `until`, not counted.
    Warming { whole: Nanos, until: Nanos },
    /// The images are counted until `until`.
    Counting { whole: Nanos, until: Nanos },
    /// The answer is given.
    Over,
}

/// The module running.
struct Running {
    asked: Asked,
    commands: Arc<Registry>,
    opener: ModuleOpener,
    clock: MonotonicClock,
    cameras: Vec<t3dd_ecs::EntityHandle>,
    offscreen: Offscreen,
    log: Arc<ImageLog>,
    views: Vec<ViewOutputId>,
    /// Whether the render has the meshes and the hook of the bench.
    prepared: bool,
    started: Nanos,
    step: Step,
    next_look: Option<Nanos>,
}

impl Running {
    /// Registers the meshes and the hook, once the render is there. Whether they are.
    fn prepare_render(&mut self, world: &mut World) -> Result<bool, String> {
        if self.prepared {
            return Ok(true);
        }
        let Ok(mut render) = world.resource_mut::<RenderModule>() else {
            return Ok(false);
        };
        for seed in 0..self.asked.meshes {
            let name = mesh_name(seed).map_err(|error| error.to_string())?;
            render
                .register_mesh(name, scene::mesh(seed).shape())
                .map_err(|_| format!("the mesh {seed} is refused"))?;
        }
        render
            .add_section_hook(Box::new(EveryImage))
            .map_err(|error| error.to_string())?;
        self.prepared = true;
        Ok(true)
    }

    /// Opens every view on `output`, once.
    fn open_views(&mut self, world: &World, output: RenderOutputId) -> Result<(), String> {
        let Some(views) = t3dd_renderer::render_views(world) else {
            return Ok(());
        };
        for (rank, camera) in self.cameras.iter().enumerate().skip(self.views.len()) {
            let view = views
                .open_view(ViewDesc {
                    name: NameKey::new(&format!("bench_view_{rank}"))
                        .map_err(|error| error.code().as_str().to_owned())?,
                    output,
                    world: TrackId::MAIN,
                    kind: ViewKind::Main,
                    projection: Projection::default(),
                    camera: CameraSource::Entity(*camera),
                    extent: ViewExtent::default(),
                    layers: ALL_LAYERS,
                    rules: ViewRules::default(),
                })
                .map_err(|error| format!("the view {rank}: {error}"))?;
            self.views.push(view);
        }
        Ok(())
    }

    /// The counts of the last image of each view; none until each has some.
    fn counts(&self, world: &World) -> Option<Vec<t3dd_renderer::shaders::generated::CullCounts>> {
        let render = world.resource::<RenderModule>().ok()?;
        self.views
            .iter()
            .map(|view| {
                let held = render.counts().find(|held| held.view == *view)?;
                Some(held.counts)
            })
            .collect()
    }

    /// Whether the last image of every view tested every instance, each with its mesh.
    fn holds_the_scene(&self, world: &World) -> bool {
        self.counts(world).is_some_and(|views| {
            !views.is_empty()
                && views.iter().all(|counts| {
                    counts
                        .instances_tested
                        .saturating_sub(counts.instances_hidden)
                        == self.asked.objects
                        && counts.mesh_pending == 0
                })
        })
    }

    /// The figures of the measure.
    fn figures(
        &self,
        world: &World,
        whole: Nanos,
        output: RenderOutputId,
    ) -> Result<Value, String> {
        let mut figures = self.log.figures()?;
        let counts = self
            .counts(world)
            .ok_or("the counts of the views are gone")?;
        if let Some(lost) = counts.iter().find(|counts| counts.meshlets_overflow > 0) {
            return Err(format!(
                "{} meshlets of a view had no room: it did not draw them",
                lost.meshlets_overflow
            ));
        }
        let state = world
            .resource::<RenderGraphState>()
            .map_err(|error| error.to_string())?;
        let image = state
            .graphs
            .image(output)
            .ok_or("the output of the scene is gone")?;
        let mut cpu = Vec::new();
        let mut measured = HashSet::new();
        image.timings(
            usize::MAX,
            NanoDuration::from_duration(self.asked.measure).0,
            |timing| {
                cpu.push((timing.plan_ns + timing.record_ns + timing.gather_ns) as f64);
                measured.extend(timing.numbered);
            },
        );
        cpu.sort_by(f64::total_cmp);
        figures[WHOLE_AFTER_MS] =
            json!(whole.saturating_since(self.started).0 as f64 / NANOS_PER_MILLI);
        figures[fields::CPU_NS] = centiles(&cpu);
        figures[CPU_IMAGES] = json!(cpu.len());
        figures[fields::CARD] = card_figures(world, &measured);
        figures[GRAPH_COMPILE_NS] = json!(
            state
                .graphs
                .output_facts(output)
                .map(|facts| facts.last_compile_ns)
        );
        figures[COUNTS] = counts.iter().map(written).collect::<Vec<_>>().into();
        Ok(figures)
    }

    /// Brings the measure forward at `now`: the answer once it is over.
    fn advance(
        &mut self,
        ctx: &mut ServiceContext<'_>,
        now: Nanos,
    ) -> Result<Option<Value>, String> {
        let served = self.offscreen.serve(ctx, &self.opener.service_requester());
        if let Some(code) = served.failure {
            return Err(format!("the scene is not drawn: {}", code.as_str()));
        }
        if let Some(output) = served.output
            && self.prepare_render(ctx.world)?
        {
            self.open_views(ctx.world, output)?;
        }
        match self.step {
            Step::Waiting if self.holds_the_scene(ctx.world) => {
                let until = now.saturating_add(NanoDuration::from_duration(self.asked.warmup));
                self.step = Step::Warming { whole: now, until };
            }
            Step::Waiting => {
                if now
                    >= self
                        .started
                        .saturating_add(NanoDuration::from_duration(self.asked.limit))
                {
                    return Err(format!(
                        "no image held the whole scene within {} s",
                        self.asked.limit.as_secs()
                    ));
                }
            }
            Step::Warming { whole, until } if now >= until => {
                self.log.restart();
                let until = now.saturating_add(NanoDuration::from_duration(self.asked.measure));
                self.step = Step::Counting { whole, until };
            }
            Step::Counting { whole, until } if now >= until => {
                let output = served.output.ok_or("the output of the scene closed")?;
                return self.figures(ctx.world, whole, output).map(Some);
            }
            Step::Warming { .. } | Step::Counting { .. } | Step::Over => {}
        }
        Ok(None)
    }

    /// When the point of service comes back.
    fn next(&self, now: Nanos) -> Option<Nanos> {
        match self.step {
            Step::Waiting => Some(now.saturating_add(LOOK)),
            Step::Warming { until, .. } | Step::Counting { until, .. } => Some(until),
            Step::Over => None,
        }
    }

    /// Gives `answer` to the program, then stops the engine.
    fn finish(&mut self, answer: Result<Value, String>) {
        *ANSWER.lock().unwrap_or_else(PoisonError::into_inner) = Some(answer);
        self.step = Step::Over;
        if let Some(number) = self.commands.take_source_number() {
            let mut source = CallSource::interface(number);
            source.set_grants(Grants::interface().grant_all());
            let _ = self
                .commands
                .call(&mut source, CallRequest::json(STOP, "{}"));
        }
    }
}

/// The times of the card of the images `measured` its history keeps, whole and by pass; why there is none
/// otherwise.
fn card_figures(world: &World, measured: &HashSet<NumberedImage>) -> Value {
    let Some(device) = t3dd_gpu::module_device(world).and_then(|device| device.upgrade()) else {
        return json!({ fields::CARD_WHY: "no graphics card is open" });
    };
    let times = device.card_times(|image| measured.contains(&image));
    let mut whole: Vec<f64> = times
        .images
        .iter()
        .filter_map(|image| image.gpu_ns)
        .map(|nanos| nanos as f64)
        .collect();
    if whole.is_empty() {
        let why = times.why_none();
        return json!({ fields::CARD_WHY: why.unwrap_or("the history of the card holds no image of the measure") });
    }
    whole.sort_by(f64::total_cmp);
    let mut passes: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    for pass in times.images.iter().flat_map(|image| &image.passes) {
        let held = passes.entry(pass.name.text()).or_default();
        held.extend(pass.gpu_ns.map(|nanos| nanos as f64));
    }
    // A pass the card did not time apart is named, without a figure.
    let passes: serde_json::Map<String, Value> = passes
        .into_iter()
        .map(|(name, mut nanos)| {
            nanos.sort_by(f64::total_cmp);
            let figure = (!nanos.is_empty()).then(|| centiles(&nanos));
            (name.to_owned(), json!(figure))
        })
        .collect();
    json!({
        fields::CARD_IMAGES: whole.len(),
        fields::CARD_NS: centiles(&whole),
        fields::CARD_PASSES: passes,
    })
}

/// The counts of a view, as the result writes them.
fn written(counts: &t3dd_renderer::shaders::generated::CullCounts) -> Value {
    json!({
        "instances_tested": counts.instances_tested,
        "instances_kept": counts.instances_kept,
        "instances_by_distance": counts.instances_by_distance,
        "instances_by_frustum": counts.instances_by_frustum,
        "meshlets_tested": counts.meshlets_tested,
        "meshlets_kept": counts.meshlets_kept,
        "meshlets_by_frustum": counts.meshlets_by_frustum,
        "meshlets_by_cone": counts.meshlets_by_cone,
        "meshlets_by_size": counts.meshlets_by_size,
        "triangles": counts.triangles,
        "draws": counts.draws,
    })
}

impl RunningModule for Running {
    t3dd_module::trims_nothing!();

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        if self.step == Step::Over {
            return;
        }
        let now = self.clock.now();
        if let Some(answer) = self.advance(ctx, now).transpose() {
            self.finish(answer);
        }
        self.next_look = self.next(now);
    }

    fn service_due(&self) -> Option<Nanos> {
        self.next_look
    }

    fn stop(mut self: Box<Self>, context: &mut StopContext<'_>) {
        if let Some(views) = t3dd_renderer::render_views(context.world()) {
            for view in self.views.drain(..) {
                // Closed with its output already: nothing left to close.
                let _ = views.close_view(view);
            }
        }
        self.offscreen.close(context.world());
    }
}

/// The hosts of the modules that draw.
const DRAWN_HOSTS: HostSet = HostSet::of(&[HostKind::Game]);

static GPU: PresentModule = PresentModule::new(
    t3dd_gpu::MODULE_NAME,
    &[],
    DRAWN_HOSTS,
    &t3dd_gpu_module::MODULE,
);
static RENDER_GRAPH: PresentModule = PresentModule::new(
    t3dd_render_graph::MODULE_NAME,
    &[t3dd_gpu::MODULE_NAME.0],
    DRAWN_HOSTS,
    &t3dd_render_graph::MODULE,
);
static PRESENT: PresentModule = PresentModule::new(
    t3dd_present::MODULE_NAME,
    &[t3dd_gpu::MODULE_NAME.0, t3dd_render_graph::MODULE_NAME.0],
    DRAWN_HOSTS,
    &t3dd_present::MODULE,
);
static SHADER: PresentModule = PresentModule::new(
    t3dd_shader::MODULE_NAME,
    &[t3dd_gpu::MODULE_NAME.0],
    DRAWN_HOSTS,
    &t3dd_shader::MODULE,
);
static SCREEN_PASS: PresentModule = PresentModule::new(
    t3dd_screen_pass::MODULE_NAME,
    &[
        t3dd_present::MODULE_NAME.0,
        t3dd_render_graph::MODULE_NAME.0,
        t3dd_shader::MODULE_NAME.0,
    ],
    DRAWN_HOSTS,
    &t3dd_screen_pass::MODULE,
);
static RENDER: PresentModule = PresentModule::new(
    t3dd_renderer::MODULE_NAME,
    &[
        t3dd_present::MODULE_NAME.0,
        t3dd_render_graph::MODULE_NAME.0,
        t3dd_screen_pass::MODULE_NAME.0,
        t3dd_shader::MODULE_NAME.0,
    ],
    DRAWN_HOSTS,
    &t3dd_renderer::MODULE,
);
/// The module of the bench, last: it uses the component and the views of `render`.
static SCENE_ENTRY: PresentModule = PresentModule::new(
    MODULE_NAME,
    &[t3dd_renderer::MODULE_NAME.0],
    DRAWN_HOSTS,
    &SCENE,
);

/// The modules of the game, in start order.
static MODULES: &[&PresentModule] = &[
    &GPU,
    &RENDER_GRAPH,
    &PRESENT,
    &SHADER,
    &SCREEN_PASS,
    &RENDER,
    &SCENE_ENTRY,
];

/// Fixed (format): the build mark of the program, which names no build: its list is written by hand.
const MARK: BuildMark = BuildMark("");
