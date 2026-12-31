//! The first image the engine draws in 3D: a ground and twenty-one basic shapes, each of its own
//! colour, under the sun and the sky of the plain light, seen by a camera that turns around them
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/011-decoupage-en-lots.md`,
//! lot `rendu-L1`).
//!
//! The facade starts a game with the modules of the engine `gpu`, `input`, `window`,
//! `render_graph`, `present`, `shader`, `screen_pass` and `render`, `link` in a build for
//! development, and the module of the example, `first_scene`. It creates the entities of the scene
//! and the one of the camera, opens a window by the command `window.create`, and asks `render` for
//! a view of the first output there is. The system of the module places the camera, at each step
//! while it turns.
//!
//! The example is driven by commands, as every host is, by the terminal through the module `link` in
//! a build for development:
//!
//! - `setting.set first_scene.angle_deg`, `first_scene.radius_m`, `first_scene.height_m` move the
//!   camera, `first_scene.turn_s` makes it turn;
//! - `render.view.set` gives it another projection, another size, another entity to see from;
//! - `setting.set render.plain_light.*` moves the sun;
//! - `render.view.list`, then `gpu.texture.export` on its `image_texture`, write the image to a file;
//! - `render.status`, `render.scene.get`, `render.cull.read` say what was drawn.
//!
//! `first_scene.capture` writes the image to a PNG file of the project once the whole scene is in
//! it, then stops the engine; `first_scene.capture_wait_ms` ends the wait of an image that never
//! comes. Closing the window stops it too.
//!
//! In a build for development the panel of measures (`debug_panel`) is over the image; the command
//! `debug_panel.visibility.set` hides it and shows it again (`docs/help/en/tools/debug-panel.md`).
//!
//! Without a window (`--set module.window.initial_state=off`), the device opens off screen
//! (`gpu.headless = offscreen`, its default in development) and the scene is drawn in an output no
//! surface shows, of `first_scene.offscreen_width` by `first_scene.offscreen_height` pixels: the
//! way of a capture on a machine without a screen.
//!
//! The packages of shaders of `render` and of `screen_pass` are read from the folder
//! `shader.package.dir` names, in the settings of the project alone. They are sealed by the key of
//! the machine: a program built without its public key refuses them, and its window stays empty.
//! Three steps, `t3dd` being the tool of the engine (`cargo build -p t3dd_cli`):
//!
//! ```text
//! t3dd shader_build run --args '{"profile":"dev"}'      # writes target/t3dd-shaders/dev
//! t3dd shader_build key create                          # gives the public key of the machine
//! T3DD_GPU_SHADER_TRUST_KEY=<public key> cargo run -p p3-premiere-scene \
//!     --features t3dd-development -- --project <folder> [--set first_scene.turn_s=20] \
//!     [--set first_scene.capture=captures/first-scene.png] \
//!     [--set module.window.initial_state=off]
//! ```
//!
//! `<folder>/settings/project.toml` holds:
//!
//! ```text
//! format = "t3dd.settings.v1"
//!
//! [values]
//! "shader.package.dir" = "<the path of target/t3dd-shaders/dev>"
//! ```

mod offscreen;

use std::process::ExitCode;
use std::sync::Arc;

use crate::offscreen::{Offscreen, OffscreenRules};
use p3_premiere_scene::{Orbit, objects};
use t3dd_base::{
    EngineError, ErrorCode, HasErrorCode, HostKind, HostProfile, HostSet, ModuleName,
    MonotonicClock, NO_MODULES, NameKey, NanoDuration, Nanos, TrackId,
};
use t3dd_command::{
    AuthorKind, CallOrigin, CallRequest, CallSource, CallTicket, Envelope, Grants, LocalSource,
    Registry, ServiceWaker, Status,
};
use t3dd_ecs::query::With;
use t3dd_ecs::spatial::Placement;
use t3dd_ecs::{
    Component, ComponentSet, EcsError, EntityHandle, Query, ReflectedValues, SettingsRead, WakeAt,
    World, component_set, system,
};
use t3dd_engine::EngineBuilder;
use t3dd_gpu::{EXTENT_AXES, TextureId};
use t3dd_journal::JournalLevel;
use t3dd_module::{
    BuildMark, ModuleDeclarations, ModuleDefinition, ModuleOpener, PrepareContext, PreparedModule,
    PresentModule, RunningModule, ServiceContext, ServiceRequester, StartOutput, StopContext,
};
use t3dd_platform::WindowId;
use t3dd_present::{OutputFollow, PresentShared};
use t3dd_reflect::{Reflect, value_as};
use t3dd_render_graph::RenderOutputId;
use t3dd_renderer::component::RenderedMesh;
use t3dd_renderer::{
    ALL_LAYERS, CameraSource, Projection, RenderModule, ViewDesc, ViewExtent, ViewKind,
    ViewOutputId, ViewRules,
};
use t3dd_settings::{FieldBits, SettingSetDecl, SettingSetValue, Settings};

t3dd_alloc::install_engine_allocator!(auto);

/// The launch profile of a build for development.
#[cfg(feature = "t3dd-development")]
const LAUNCH_PROFILE: HostProfile = HostProfile::Development;

/// The launch profile of a shipped game, in the outputs "test" and "production".
#[cfg(not(feature = "t3dd-development"))]
const LAUNCH_PROFILE: HostProfile = HostProfile::ShippedGame;

/// Fixed (format): the name of the module of the example, the domain of its settings.
const MODULE_NAME: ModuleName = ModuleName("first_scene");
/// Fixed (format): the journal channel of the module of the example.
const CHANNEL: &str = "first_scene";
/// Setting default (journal.level.first_scene): what the module says, read in development; a
/// shipped game keeps its warnings only.
pub const CHANNEL_LEVEL: JournalLevel = JournalLevel::Info;
/// Fixed (format): the command that opens the window.
const CREATE_WINDOW: &str = "window.create";
/// Fixed (format): the command that writes the image to a file.
const EXPORT: &str = "gpu.texture.export";
/// Fixed (format): the command that stops the engine.
const STOP: &str = "engine.stop";
/// Fixed (format): the name of the view.
const VIEW_NAME: &str = "first_scene";
/// Fixed (math): the degrees of a whole turn.
const DEGREES: f64 = 360.0;

/// Setting bound (first_scene.radius_m): nearer, the camera is inside the shape of the centre.
pub const RADIUS_LEAST_M: f32 = 0.5;
/// Setting bound (first_scene.radius_m): past it the scene is a few pixels.
pub const RADIUS_MOST_M: f32 = 1_000.0;
/// Setting bound (first_scene.height_m): lower, the ground is seen by its edge.
pub const HEIGHT_LEAST_M: f32 = 0.5;
/// Setting bound (first_scene.height_m): past it the scene is a few pixels.
pub const HEIGHT_MOST_M: f32 = 1_000.0;
/// Setting bound (first_scene.turn_s): the slowest turn, one an hour.
pub const TURN_MOST_S: f32 = 3_600.0;
/// Setting bound (first_scene.angle_deg): a whole turn.
pub const ANGLE_MOST_DEG: f32 = 360.0;
/// Setting bound (first_scene.look_ms): the least time between two looks.
pub const LOOK_LEAST_MS: u32 = 1;
/// Setting bound (first_scene.look_ms): the most, a minute.
pub const LOOK_MOST_MS: u32 = 60_000;
/// Setting bound (first_scene.capture_wait_ms): the least wait, a second.
pub const CAPTURE_WAIT_LEAST_MS: u32 = 1_000;
/// Setting bound (first_scene.capture_wait_ms): the most, an hour.
pub const CAPTURE_WAIT_MOST_MS: u32 = 3_600_000;
/// Setting bound (first_scene.offscreen_width): the least side, of the height too.
pub const OFFSCREEN_LEAST_PX: u32 = 1;
/// Setting bound (first_scene.offscreen_width): half the largest side of a texture of the cards of
/// today, of the height too: the graph adds a margin (`render_graph.extent.headroom_permille`).
pub const OFFSCREEN_MOST_PX: u32 = 8_192;
/// Setting bound (first_scene.offscreen_image_ms): the least time between two images.
pub const OFFSCREEN_IMAGE_LEAST_MS: u32 = 1;
/// Setting bound (first_scene.offscreen_image_ms): the most, a minute.
pub const OFFSCREEN_IMAGE_MOST_MS: u32 = 60_000;
/// Setting bound (first_scene.capture): the longest path, in bytes.
pub const CAPTURE_BYTES_MOST: u32 = 1_024;
/// Setting bound (first_scene.capture): no path writes no file.
pub const CAPTURE_BYTES_LEAST: u32 = 0;

/// The settings `first_scene.*`: where the camera is, how it turns.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "first_scene.settings", version = 1, default)]
#[settings(domain = "first_scene", group = none)]
pub struct FirstSceneSettings {
    /// How far the camera is from the axis of the scene.
    #[reflect(range(RADIUS_LEAST_M..=RADIUS_MOST_M), unit = "m")]
    #[setting(default = 14.0, machine = none,
              origin = "reasoning: the ring of shapes, 8 m, fills the image of a field of view of 60 degrees",
              scope = track, simulation, sources = "project, scene, session", writer = author,
              takes_effect = next_boundary)]
    pub radius_m: f32,

    /// How high the camera is.
    #[reflect(range(HEIGHT_LEAST_M..=HEIGHT_MOST_M), unit = "m")]
    #[setting(default = 7.0, machine = none,
              origin = "reasoning: half the radius, so that no shape hides all of the next one",
              scope = track, simulation, sources = "project, scene, session", writer = author,
              takes_effect = next_boundary)]
    pub height_m: f32,

    /// Where the camera is around the axis when the simulation begins.
    #[reflect(range(0.0..=ANGLE_MOST_DEG), unit = "deg")]
    #[setting(default = 30.0, machine = none,
              origin = "reasoning: off the axes, so that two sides of each box are seen",
              scope = track, simulation, sources = "project, scene, session", writer = author,
              takes_effect = next_boundary)]
    pub angle_deg: f32,

    /// How long the camera takes to turn around the scene; zero holds it still.
    #[reflect(range(0.0..=TURN_MOST_S), unit = "s")]
    #[setting(default = 0.0, machine = none,
              origin = "reasoning: the camera turns when it is asked: a still scene draws no image",
              scope = track, simulation, sources = "project, scene, session", writer = author,
              takes_effect = next_boundary)]
    pub turn_s: f32,

    /// The file of the project the image is written to, once the whole scene is in it; the engine
    /// then stops. Empty: no file, and it runs until it is stopped.
    #[reflect(length(CAPTURE_BYTES_LEAST..=CAPTURE_BYTES_MOST))]
    #[setting(default = String::new(), machine = none,
              origin = "reasoning: no file unless asked",
              sources = "project, user, session", writer = author,
              takes_effect = reload(module, reason = "the image is written once, as the module starts"))]
    pub capture: String,

    /// The time between two looks at the image while `first_scene.capture` waits for it.
    #[reflect(range(LOOK_LEAST_MS..=LOOK_MOST_MS), unit = "ms")]
    #[setting(default = 50, machine = none,
              origin = "reasoning: an answer within what a person takes for at once, twenty looks a second",
              sources = "project, user, session", writer = author,
              takes_effect = reload(module, reason = "the module reads it as it starts"))]
    pub look_ms: u32,

    /// How long `first_scene.capture` waits for its file, from the start of the module: past it, the
    /// engine stops without one, and says so.
    #[reflect(range(CAPTURE_WAIT_LEAST_MS..=CAPTURE_WAIT_MOST_MS), unit = "ms")]
    #[setting(default = 120_000, machine = none,
              origin = "reasoning: the first creation of every pipeline on a busy machine, and an end for a script whose image never comes",
              sources = "project, user, session", writer = author,
              takes_effect = reload(module, reason = "the wait begins as the module starts"))]
    pub capture_wait_ms: u32,

    /// The width of the image drawn without a window.
    #[reflect(range(OFFSCREEN_LEAST_PX..=OFFSCREEN_MOST_PX), unit = "px")]
    #[setting(default = 1_280, machine = none,
              origin = "reasoning: an image a person reads whole on any screen",
              sources = "project, user, session", writer = author,
              takes_effect = reload(module, reason = "the output is opened once, as the module starts"))]
    pub offscreen_width: u32,

    /// The height of the image drawn without a window.
    #[reflect(range(OFFSCREEN_LEAST_PX..=OFFSCREEN_MOST_PX), unit = "px")]
    #[setting(default = 720, machine = none,
              origin = "reasoning: an image a person reads whole on any screen",
              sources = "project, user, session", writer = author,
              takes_effect = reload(module, reason = "the output is opened once, as the module starts"))]
    pub offscreen_height: u32,

    /// The least time between two images drawn without a window: no screen gives them a cadence.
    #[reflect(range(OFFSCREEN_IMAGE_LEAST_MS..=OFFSCREEN_IMAGE_MOST_MS), unit = "ms")]
    #[setting(default = 16, machine = none,
              origin = "reasoning: the period of a common screen, 60 images a second",
              sources = "project, user, session", writer = author,
              takes_effect = reload(module, reason = "the output is opened once, as the module starts"))]
    pub offscreen_image_ms: u32,
}

/// The entity the systems of the example move around the scene.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "first_scene.on_orbit", version = 1, default)]
#[component(predicted)]
pub struct OnOrbit;

/// Where the camera goes, as the settings of its world ask.
#[derive(Clone, Copy, PartialEq, Debug)]
struct CameraPath {
    /// How far from the axis, in metres.
    radius_m: f32,
    /// How high, in metres.
    height_m: f32,
    /// Where it begins, in degrees.
    angle_deg: f32,
    /// A whole turn, in seconds; zero holds it still.
    turn_s: f32,
}

impl CameraPath {
    /// The path `settings` ask.
    fn of(settings: &FirstSceneSettings) -> Self {
        Self {
            radius_m: settings.radius_m,
            height_m: settings.height_m,
            angle_deg: settings.angle_deg,
            turn_s: settings.turn_s,
        }
    }

    /// The place of the camera `seconds` after the simulation began.
    fn placement(&self, seconds: f64) -> Placement {
        let turned = if self.turn_s > 0.0 {
            seconds / f64::from(self.turn_s)
        } else {
            0.0
        };
        let orbit = Orbit {
            radius_m: self.radius_m.into(),
            height_m: self.height_m.into(),
        };
        // The fraction alone: the angle stays exact however long the camera turns.
        orbit.placement((f64::from(self.angle_deg) / DEGREES + turned).fract())
    }
}

/// The types of the module.
static COMPONENTS: ComponentSet = component_set!(first_scene: OnOrbit);

/// Places the camera for the step, and asks the next step while it turns. A camera held still asks
/// none and keeps its bits: nothing is marked changed, its track sleeps, and no image is drawn for
/// it until a setting of its world changes, which wakes it.
#[system(module = "first_scene", predicted)]
fn turn_camera(
    mut cameras: Query<'_, &mut Placement, With<OnOrbit>>,
    settings: SettingsRead<'_, FirstSceneSettings>,
    mut wake: WakeAt<'_>,
) -> Result<(), EcsError> {
    let path = CameraPath::of(&settings);
    if path.turn_s > 0.0 {
        wake.after(1);
    }
    let place = path.placement(t3dd_base::seconds_from_nanoseconds(wake.start().0));
    cameras.for_each_chunk(|view| view.split().write_tracked(|_| place))
}

/// Creates the scene and its camera in `world`: the shapes, then the camera.
fn create_scene(world: &mut World, path: &CameraPath) -> Result<Vec<EntityHandle>, EcsError> {
    let objects = objects();
    // The objects, then the camera.
    let mut created = Vec::with_capacity(objects.len() + 1);
    for object in objects {
        let placement = Placement {
            position: object.position,
            rotation: object.rotation,
            ..Placement::default()
        };
        created.push(world.create_now(&mut ReflectedValues(&[
            (Placement::DECL, &placement),
            (RenderedMesh::DECL, &object.mesh),
        ]))?);
    }
    created.push(world.create_now(&mut ReflectedValues(&[
        (Placement::DECL, &path.placement(0.0)),
        (OnOrbit::DECL, &OnOrbit),
    ]))?);
    Ok(created)
}

/// The module of the example.
#[derive(Debug)]
struct FirstSceneModule;

/// The module of the example, as its list names it.
static FIRST_SCENE: FirstSceneModule = FirstSceneModule;

impl ModuleDefinition for FirstSceneModule {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.settings(FirstSceneSettings::DECL);
        declared.components(&COMPONENTS);
        declared.journal_channel(CHANNEL, t3dd_module::channel_level!(CHANNEL_LEVEL));
        declared.system(&TURN_CAMERA);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        context.opener().request_service();
        Ok(Box::new(Prepared {
            settings: context.settings_or_default(FirstSceneSettings::DECL),
            commands: context.shared_commands(),
            opener: context.opener().clone(),
            clock: context.clock(),
        }))
    }
}

/// The module prepared.
struct Prepared {
    settings: FirstSceneSettings,
    commands: Arc<Registry>,
    opener: ModuleOpener,
    clock: MonotonicClock,
}

/// What refuses an installation.
fn refused(what: &str, error: &EcsError) -> EngineError {
    EngineError::new(
        error.code(),
        t3dd_base::message!(
            "the module first_scene could not {what}: {error}",
            what = what,
            error = error.to_string().as_str()
        ),
    )
}

impl PreparedModule for Prepared {
    fn install(
        self: Box<Self>,
        ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        // Where the first step places it again, by the settings of its world.
        let path = CameraPath::of(&self.settings);
        let scene =
            create_scene(ctx.world, &path).map_err(|error| refused("create its scene", &error))?;
        let capture = (!self.settings.capture.is_empty()).then_some(Capture::Awaited);
        let wait = NanoDuration::from_millis(u64::from(self.settings.capture_wait_ms));
        let capture_until = self.clock.now().saturating_add(wait);
        Ok(Box::new(Running {
            settings: self.settings,
            commands: self.commands,
            opener: self.opener,
            clock: self.clock,
            scene,
            window_asked: false,
            offscreen: None,
            present: None,
            view: None,
            said: None,
            capture,
            capture_until,
            next_look: None,
        }))
    }
}

/// Where the file of `first_scene.capture` is.
enum Capture {
    /// The whole scene is not in an image yet.
    Awaited,
    /// The command that writes the texture runs: the source of its call, to which its answer comes
    /// apart, never among those of the clients of `link`.
    Writing(Box<LocalSource>, TextureId),
}

/// Where the view of the scene is shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Shown {
    /// In a window.
    Window(WindowId),
    /// In the output no window shows.
    Offscreen(RenderOutputId),
}

/// Asks the service of the module when an answer comes to its source.
struct AnswerCame(ServiceRequester);

impl ServiceWaker for AnswerCame {
    fn wake(&self) {
        self.0.request();
    }
}

/// The module running.
struct Running {
    settings: FirstSceneSettings,
    commands: Arc<Registry>,
    opener: ModuleOpener,
    clock: MonotonicClock,
    /// The entities of the scene, the camera last.
    scene: Vec<EntityHandle>,
    window_asked: bool,
    /// The output the scene is drawn in without the module `window`.
    offscreen: Option<Offscreen>,
    /// The outputs of `present`, and the lease of who follows them.
    present: Option<(Arc<PresentShared>, OutputFollow)>,
    /// The view of the scene and where it is shown.
    view: Option<(ViewOutputId, Shown)>,
    /// The refusal of the view said last: said again only when it changes.
    said: Option<ErrorCode>,
    capture: Option<Capture>,
    /// When the capture is given up.
    capture_until: Nanos,
    next_look: Option<Nanos>,
}

impl Running {
    /// A source of the calls of the module, granted every class: the code of the game of the person
    /// who launched it.
    fn caller(&self) -> Option<CallSource> {
        let mut source = CallSource::interface(self.commands.take_source_number()?);
        source.set_grants(Grants::interface().grant_all());
        Some(source)
    }

    /// Calls `command`; what refuses it at once is said.
    fn call(&self, command: &str, args: &str) -> Option<CallTicket> {
        let mut source = self.caller()?;
        let ticket = self
            .commands
            .call(&mut source, CallRequest::json(command, args));
        if let CallTicket::Ready(envelope) = &ticket
            && envelope.error.is_some()
        {
            t3dd_journal::journal!(
                warn,
                CHANNEL,
                "{} was refused: {}",
                command,
                envelope.to_json(&self.commands)
            );
        }
        Some(ticket)
    }

    /// Follows the outputs of `present`, which asks the service again as they change.
    fn follow_present(&mut self, world: &World) {
        let present = t3dd_present::present_outputs(world);
        if self.present.as_ref().map(|(held, _)| Arc::as_ptr(held))
            == present.as_ref().map(Arc::as_ptr)
        {
            return;
        }
        self.present = present.map(|shared| {
            let follow = shared.follow_outputs(self.opener.service_requester());
            (shared, follow)
        });
    }

    /// The size of the output without a window, and the time between its images.
    fn offscreen_rules(&self) -> OffscreenRules {
        OffscreenRules {
            extent: [
                self.settings.offscreen_width,
                self.settings.offscreen_height,
            ],
            period: NanoDuration::from_millis(u64::from(self.settings.offscreen_image_ms)),
            watch: None,
        }
    }

    /// Follows the output no window shows, when there is one. The output, and whether to come back.
    fn serve_offscreen(&mut self, ctx: &mut ServiceContext<'_>) -> (Option<RenderOutputId>, bool) {
        let service = self.opener.service_requester();
        let Some(offscreen) = &mut self.offscreen else {
            return (None, false);
        };
        let served = offscreen.serve(ctx, &service);
        if let Some(code) = served.failure {
            eprintln!("the scene is not drawn: {}", code.as_str());
            t3dd_journal::journal!(
                warn,
                CHANNEL,
                "the output without a window draws no more ({})",
                code.as_str()
            );
        }
        (served.output, served.awaits)
    }

    /// Opens the view of the scene on the output without a window, `offscreen`, or on the first one
    /// there is, once for each: its window gone, the next one shows the scene.
    fn open_view(&mut self, world: &World, offscreen: Option<RenderOutputId>) {
        if let Some((view, shown)) = self.view {
            let there = match shown {
                Shown::Window(window) => self.present.as_ref().is_some_and(|(present, _)| {
                    present.outputs().iter().any(|held| held.window == window)
                }),
                Shown::Offscreen(output) => offscreen == Some(output),
            };
            if there {
                return;
            }
            self.view = None;
            if let Some(views) = t3dd_renderer::render_views(world) {
                // Closed with its window: nothing left to close.
                let _ = views.close_view(view);
            }
        }
        let first = offscreen
            .map(|output| (output, Shown::Offscreen(output)))
            .or_else(|| {
                let (present, _) = self.present.as_ref()?;
                let outputs = present.outputs();
                outputs
                    .iter()
                    .find_map(|held| Some((held.graph?, Shown::Window(held.window))))
            });
        let Some((output, shown)) = first else {
            return;
        };
        let (Some(views), Some(camera), Ok(name)) = (
            t3dd_renderer::render_views(world),
            self.scene.last(),
            NameKey::new(VIEW_NAME),
        ) else {
            return;
        };
        let opened = views.open_view(ViewDesc {
            name,
            output,
            world: TrackId::MAIN,
            kind: ViewKind::Main,
            projection: Projection::default(),
            camera: CameraSource::Entity(*camera),
            extent: ViewExtent::default(),
            layers: ALL_LAYERS,
            rules: ViewRules::default(),
        });
        match opened {
            Ok(view) => self.view = Some((view, shown)),
            Err(error) => {
                // Asked again at the next change of the outputs.
                if self.said.replace(error.code()) != Some(error.code()) {
                    t3dd_journal::journal!(
                        warn,
                        CHANNEL,
                        "the view of the scene is not open: {}",
                        error.to_string()
                    );
                }
            }
        }
    }

    /// The texture of the image of the view and the size drawn in it, once it holds the whole
    /// scene.
    fn whole_image(&self, world: &World) -> Option<(TextureId, [u32; EXTENT_AXES])> {
        let (view, _) = self.view?;
        let render = world.resource::<RenderModule>().ok()?;
        let read = render.counts().find(|held| held.view == view)?;
        let counts = read.counts;
        // The camera is the only entity without a mesh.
        let drawn = counts
            .instances_tested
            .saturating_sub(counts.instances_hidden) as usize;
        // An instance whose mesh is not on the card yet is tested, and draws nothing.
        let whole = drawn + 1 == self.scene.len()
            && counts.mesh_pending == 0
            && counts.meshlets_overflow == 0;
        if !whole {
            return None;
        }
        let views = render.views();
        Some((views.texture(view)?, views.drawn_extent(view)?))
    }

    /// Writes the image once the whole scene is in it, then stops the engine; stops it without a file
    /// once the wait is over.
    fn serve_capture(&mut self, world: &World) {
        let Some(capture) = self.capture.take() else {
            self.next_look = None;
            return;
        };
        let now = self.clock.now();
        self.capture = match capture {
            Capture::Awaited => match self.whole_image(world) {
                None => Some(Capture::Awaited),
                Some((texture, size)) => self.write(texture, size),
            },
            Capture::Writing(source, texture) => self.answered(source, texture, world),
        };
        if self.capture.is_some() && now >= self.capture_until {
            eprintln!(
                "no image of the scene was written within {} ms",
                self.settings.capture_wait_ms
            );
            t3dd_journal::journal!(
                warn,
                CHANNEL,
                "no image of the scene was written within {} ms",
                self.settings.capture_wait_ms
            );
            self.capture = None;
        }
        if self.capture.is_none() {
            let _ = self.call(STOP, "{}");
        }
        self.next_look = self.capture.is_some().then(|| self.look_after(now));
    }

    /// When to look again, `now` being the last look.
    fn look_after(&self, now: Nanos) -> Nanos {
        now.saturating_add(NanoDuration::from_millis(u64::from(self.settings.look_ms)))
    }

    /// Asks the file of the image of `texture`, drawn at `size`: the texture is larger, the margin
    /// past the image holds nothing of the scene. What is left to wait for; nothing when it is
    /// refused, which is said.
    fn write(&self, texture: TextureId, size: [u32; EXTENT_AXES]) -> Option<Capture> {
        let raw = texture.raw();
        let args = export_args(
            &format!("texture:{}v{}", raw.index(), raw.generation()),
            &self.settings.capture,
            size,
        );
        let mut source = match self.commands.open_local_source(
            CallOrigin::Local,
            Grants::interface().grant_all(),
            (AuthorKind::Person, 0),
            Box::new(AnswerCame(self.opener.service_requester())),
        ) {
            Ok(source) => Box::new(source),
            Err(error) => {
                t3dd_journal::journal!(
                    warn,
                    CHANNEL,
                    "the image of the scene cannot be asked: {}",
                    error.to_string()
                );
                return None;
            }
        };
        match source.call(&self.commands, CallRequest::json(EXPORT, &args)) {
            CallTicket::Ready(envelope) if envelope.status != Status::Pending => {
                self.say_image(&envelope);
                None
            }
            CallTicket::Ready(_) | CallTicket::Queued(_) => Some(Capture::Writing(source, texture)),
        }
    }

    /// Reads the answers come to `source`: nothing is left to wait for once the file of `texture` is
    /// written, or refused. Refused for a texture the view left meanwhile, it is asked again.
    fn answered(
        &self,
        mut source: Box<LocalSource>,
        texture: TextureId,
        world: &World,
    ) -> Option<Capture> {
        while let Some(envelope) = source.next_answer(&self.commands) {
            if envelope.status != Status::Pending {
                let shown = self.whole_image(world).map(|(texture, _)| texture);
                if envelope.status == Status::Failed && shown != Some(texture) {
                    return Some(Capture::Awaited);
                }
                self.say_image(&envelope);
                return None;
            }
        }
        Some(Capture::Writing(source, texture))
    }

    /// Says what the command that writes the image answered, in the terminal too: who asked for the
    /// file there reads why it is not written.
    fn say_image(&self, envelope: &Envelope) {
        let answer = envelope.to_json(&self.commands);
        eprintln!("the image of the scene: {answer}");
        t3dd_journal::journal!(info, CHANNEL, "the image of the scene: {}", answer);
    }
}

/// The arguments of the command that writes the image of `size` pixels in the corner of the texture
/// `handle` to the file `path` of the project.
fn export_args(handle: &str, path: &str, [width, height]: [u32; EXTENT_AXES]) -> String {
    format!(
        r#"{{"handle":"{handle}","path":"project:{}","region":{{"x":0,"y":0,"width":{width},"height":{height}}}}}"#,
        json_text(path)
    )
}

/// `text` as the inside of a string of JSON.
fn json_text(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for each in text.chars() {
        match each {
            '"' | '\\' => escaped.extend(['\\', each]),
            control if control.is_control() => {
                escaped.push_str(&format!("\\u{:04x}", u32::from(control)));
            }
            other => escaped.push(other),
        }
    }
    escaped
}

impl RunningModule for Running {
    t3dd_module::trims_nothing!();

    fn settings_changed(
        &mut self,
        _set: &'static SettingSetDecl,
        _changed: &FieldBits,
        values: &dyn SettingSetValue,
        _ctx: &mut ServiceContext<'_>,
    ) {
        // The camera reads the settings of its world itself, at each step they move; the rest is
        // read at the start.
        if let Some(settings) = value_as::<FirstSceneSettings>(values) {
            self.settings.look_ms = settings.look_ms;
        }
    }

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        if !self.window_asked {
            if t3dd_platform::window_client(ctx.world).is_some() {
                self.window_asked = true;
                // The module `window` was switched on: its window shows the scene from now on.
                if let Some(mut offscreen) = self.offscreen.take() {
                    offscreen.close(ctx.world);
                }
                let _ = self.call(CREATE_WINDOW, "{}");
            } else if self.offscreen.is_none() {
                // The module `window` starts before this one: absent here, it is off.
                self.offscreen = Some(Offscreen::new(self.offscreen_rules()));
            }
        }
        self.follow_present(ctx.world);
        let (offscreen, awaits) = self.serve_offscreen(ctx);
        self.open_view(ctx.world, offscreen);
        self.serve_capture(ctx.world);
        if awaits && self.next_look.is_none() {
            self.next_look = Some(self.look_after(self.clock.now()));
        }
    }

    fn service_due(&self) -> Option<Nanos> {
        self.next_look
    }

    /// Closes the view and takes the scene out, so that a module switched off leaves nothing of it.
    fn stop(mut self: Box<Self>, context: &mut StopContext<'_>) {
        if let Some(offscreen) = &mut self.offscreen {
            offscreen.close(context.world());
        }
        if let Some((view, _)) = self.view
            && let Some(views) = t3dd_renderer::render_views(context.world())
        {
            // Closed by a command already: nothing left to close.
            let _ = views.close_view(view);
        }
        for entity in self.scene {
            match context.world().destroy_now(entity) {
                Ok(()) | Err(EcsError::Stale) => {}
                Err(refused) => t3dd_journal::journal!(
                    warn,
                    CHANNEL,
                    "an entity of the scene was left in the world: {}",
                    refused.to_string()
                ),
            }
        }
    }
}

/// The hosts of the modules that draw.
const DRAWN_HOSTS: HostSet = HostSet::of(&[HostKind::Game, HostKind::Editor]);

/// The module `gpu`.
static GPU: PresentModule = PresentModule::new(
    t3dd_gpu::MODULE_NAME,
    &[],
    HostSet::of(&[HostKind::Game, HostKind::Editor, HostKind::Tool]),
    &t3dd_gpu_module::MODULE,
);

/// The module `input`.
static INPUT: PresentModule = PresentModule::new(
    t3dd_input::MODULE_NAME,
    &[],
    HostSet::of(&[HostKind::Game, HostKind::Editor, HostKind::Tool]),
    &t3dd_input::MODULE,
);

/// The module `window`, on winit.
static WINDOW: PresentModule = PresentModule::new(
    t3dd_platform::MODULE_NAME,
    &[t3dd_input::MODULE_NAME.0],
    DRAWN_HOSTS,
    &t3dd_platform::MODULE,
);

/// The module `render_graph`.
static RENDER_GRAPH: PresentModule = PresentModule::new(
    t3dd_render_graph::MODULE_NAME,
    &[t3dd_gpu::MODULE_NAME.0],
    DRAWN_HOSTS,
    &t3dd_render_graph::MODULE,
);

/// The module `present`.
static PRESENT: PresentModule = PresentModule::new(
    t3dd_present::MODULE_NAME,
    &[t3dd_gpu::MODULE_NAME.0, t3dd_render_graph::MODULE_NAME.0],
    DRAWN_HOSTS,
    &t3dd_present::MODULE,
);

/// The module `shader`.
static SHADER: PresentModule = PresentModule::new(
    t3dd_shader::MODULE_NAME,
    &[t3dd_gpu::MODULE_NAME.0],
    DRAWN_HOSTS,
    &t3dd_shader::MODULE,
);

/// The module `screen_pass`.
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

/// The module `render`.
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

/// The module `debug_panel`, in a build for development alone: the measures over the image, shown as
/// the window opens.
#[cfg(feature = "t3dd-development")]
static DEBUG_PANEL: PresentModule = PresentModule {
    initial_state: t3dd_module::InitialState {
        development: true,
        shipped: false,
    },
    ..PresentModule::new(
        t3dd_debug_panel::MODULE_NAME,
        &[
            t3dd_present::MODULE_NAME.0,
            t3dd_render_graph::MODULE_NAME.0,
        ],
        HostSet::of(&[HostKind::Game, HostKind::Editor]),
        &t3dd_debug_panel::MODULE,
    )
};

/// The module `link`, marked `test`: on in development, present and off in the output "test".
#[cfg(feature = "t3dd-test")]
static LINK: PresentModule = PresentModule {
    switch_needs_admin: true,
    initial_state: t3dd_module::InitialState {
        development: true,
        shipped: false,
    },
    ..PresentModule::new(
        t3dd_link::MODULE_NAME,
        &[],
        HostSet::of(&[HostKind::Game, HostKind::Editor, HostKind::Server]),
        &t3dd_link::MODULE,
    )
};

/// The module of the example, last: it uses the component and the views of `render`.
static FIRST_SCENE_ENTRY: PresentModule = PresentModule::new(
    MODULE_NAME,
    &[t3dd_renderer::MODULE_NAME.0],
    HostSet::of(&[HostKind::Game]),
    &FIRST_SCENE,
);

/// The modules of the example, in start order.
static MODULES: &[&PresentModule] = &[
    &GPU,
    &INPUT,
    &WINDOW,
    &RENDER_GRAPH,
    &PRESENT,
    &SHADER,
    &SCREEN_PASS,
    &RENDER,
    #[cfg(feature = "t3dd-test")]
    &LINK,
    #[cfg(feature = "t3dd-development")]
    &DEBUG_PANEL,
    &FIRST_SCENE_ENTRY,
];

/// Fixed (format): the build mark of the example, which names no build: its list is written by
/// hand.
const MARK: BuildMark = BuildMark("");

fn main() -> ExitCode {
    EngineBuilder::new(HostKind::Game, LAUNCH_PROFILE)
        .modules(MODULES, NO_MODULES, MARK)
        .allocator(ENGINE_ALLOCATOR)
        .run_to_exit()
}

#[cfg(test)]
mod tests {
    use t3dd_base::{HostKind, Rate, TickIndex, TrackId};
    use t3dd_ecs::change::VersionRange;
    use t3dd_ecs::test_support::{close_step, test_rules};
    use t3dd_ecs::{Activation, GraphSlot, StepTime, SystemSetup, TestWorld};
    use t3dd_frame::clock::RateAnchor;
    use t3dd_frame::step::STEP_RESOURCES;
    use t3dd_settings::test_support::{registry_of_sets, session_write};
    use t3dd_settings::{
        Address, FactSet, PublishTarget, SettingRef, SettingValue, SettingsBatch, SettingsRegistry,
        TrackName, VersionOut,
    };
    use t3dd_tasks::NodeRank;

    use super::*;

    type Outcome<T = ()> = Result<T, Box<dyn std::error::Error>>;

    /// The rate of the steps of the tests.
    const RATE: u32 = 60;

    /// A setting of the camera written: where, which, and its value.
    type Written = (Address, SettingRef, f64);

    /// A world of the example with its camera, the copies of its settings, and their registry.
    fn world_with_settings() -> Outcome<(TestWorld, SettingsRegistry)> {
        let mut world = TestWorld::new(&[&COMPONENTS], &[&STEP_RESOURCES], &test_rules())?;
        let _camera = world.create_now(&mut ReflectedValues(&[
            (Placement::DECL, &Placement::default()),
            (OnOrbit::DECL, &OnOrbit),
        ]))?;
        let mut registry = registry_of_sets(
            HostKind::Game,
            &[(MODULE_NAME.0, FirstSceneSettings::DECL)],
            FactSet::new(),
            None,
        )?;
        let copies = registry.track_born(TrackId::MAIN, None, None);
        world.install_settings(copies, registry.decl_index())?;
        Ok((world, registry))
    }

    /// The camera of `world` after the step `tick`, whose boundary applies `written` first.
    fn placed(
        (world, registry): &mut (TestWorld, SettingsRegistry),
        written: Option<Written>,
        tick: u64,
    ) -> Outcome<Placement> {
        let step = VersionRange::after(world.version(), 1);
        let time = StepTime {
            tick: TickIndex(tick),
            anchor: RateAnchor::at_birth(Rate::whole(RATE)),
            variable_step: false,
        };
        world.open_step(step, time)?;
        if let Some((address, setting, value)) = written {
            let mut batch = SettingsBatch::new();
            batch.push(
                1,
                session_write(setting, address, SettingValue::Float(value)),
            );
            let mut out = VersionOut::new();
            let delta = registry
                .apply_batch(&mut batch, &mut out)
                .and_then(|mut version| version.take_delta(PublishTarget::Track(TrackId::MAIN)));
            if let Some(mut delta) = delta {
                world.apply_settings_delta(&mut delta)?;
            }
        }
        let _wrote = close_step(world, step);
        let _report = world.run(&TURN_CAMERA)?;
        let mut state =
            t3dd_ecs::query::QueryState::<&Placement, With<OnOrbit>>::new(world.types())?;
        let mut found = Placement::default();
        world
            .query(&mut state, t3dd_ecs::change::WorldVersion(0))?
            .for_each_chunk(|view| {
                if let Some(first) = view.split().first() {
                    found = *first;
                }
            })?;
        Ok(found)
    }

    /// The camera stays where its angle says and asks no step until a turn is asked, then moves with
    /// the steps, each one asked. Faults to see failing: a turn of zero seconds that divides the
    /// time; the next step asked by a camera held still.
    #[test]
    fn the_camera_turns_when_it_is_asked() -> Outcome {
        let mut held = world_with_settings()?;
        let still = CameraPath::of(&FirstSceneSettings::default());
        let start = placed(&mut held, None, 1)?;
        assert_eq!(start, still.placement(0.0));
        assert_eq!(placed(&mut held, None, 600)?, start);
        assert_eq!(held.0.next_deadline(GraphSlot::TESTS), None);
        let turn = (Address::Common, FirstSceneSettings::TURN_S, 20.0);
        let moved = placed(&mut held, Some(turn), 660)?;
        assert!(moved != start);
        let next = Some(TickIndex(661));
        assert_eq!(held.0.next_deadline(GraphSlot::TESTS), next);
        // Always as far, always as high.
        let [x, y, z] = moved.position.to_array();
        assert!((x.hypot(z) - f64::from(still.radius_m)).abs() < 1.0e-6);
        assert_eq!(y, f64::from(still.height_m));
        Ok(())
    }

    /// The camera follows the value its own world has, and a common value written later does not
    /// take its place. Fault seen failing: the path taken from the common values.
    #[test]
    fn the_camera_follows_the_settings_of_its_world() -> Outcome {
        let mut held = world_with_settings()?;
        let start = placed(&mut held, None, 1)?;
        let height = FirstSceneSettings::HEIGHT_M;
        let own = Address::Track(TrackName::Id(TrackId::MAIN));
        let raised = placed(&mut held, Some((own, height, 9.0)), 2)?;
        assert!(raised != start);
        assert_eq!(raised.position.to_array().get(1), Some(&9.0));
        let common = Some((Address::Common, height, 3.0));
        assert_eq!(placed(&mut held, common, 3)?, raised);
        Ok(())
    }

    /// No system of the example keeps its track awake while the camera is still: none runs at each
    /// step by itself, and the one that turns asks its next step only while a turn is asked. Fault
    /// seen failing: a system that reads the clock of the steps, or an exclusive one (the
    /// simulation never sleeps, and the window draws every image of a scene that does not move).
    #[test]
    fn a_still_camera_lets_its_track_sleep() -> Outcome {
        let world = TestWorld::new(&[&COMPONENTS], &[&STEP_RESOURCES], &test_rules())?;
        for system in FIRST_SCENE.declare()?.systems() {
            let built =
                system.build_for(&SystemSetup::new(world.id(), world.types(), NodeRank(0)))?;
            assert!(
                matches!(
                    built.activation,
                    Activation::OnChange | Activation::AtDeadline
                ),
                "{} runs at each step",
                built.name
            );
        }
        Ok(())
    }

    /// The file holds the image drawn, not the margin of its texture. Fault to see failing: the
    /// region left out.
    #[test]
    fn the_file_holds_the_image_drawn() {
        assert_eq!(
            export_args("texture:3v1", "a.png", [1_280, 720]),
            r#"{"handle":"texture:3v1","path":"project:a.png","region":{"x":0,"y":0,"width":1280,"height":720}}"#
        );
    }

    /// A path with a quote stays one value. Fault to see failing: the quote that ends the text.
    #[test]
    fn a_path_stays_one_text() {
        assert_eq!(json_text("a\"b\\c"), "a\\\"b\\\\c");
        assert_eq!(json_text("\n"), "\\u000a");
    }
}
