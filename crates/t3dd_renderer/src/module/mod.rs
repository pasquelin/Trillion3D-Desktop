//! The module `render`: a module a project chooses, which requires `present`, `render_graph`,
//! `screen_pass` and `shader`
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/003-architecture.md` §3.5,
//! `…/004-vues-et-niveaux-de-detail.md` §3.8, §3.9). Its point of service does all that allocates or
//! asks the card for something: it makes the scene of each world a view shows, builds the meshes in
//! the background, inscribes a consumer per output, and gives each output one contribution. Without
//! a view it holds nothing on the card and no image calls it.

mod builds;
mod output;
mod scene;

#[cfg(test)]
mod command_tests;
#[cfg(test)]
mod helper_tests;
#[cfg(test)]
mod image_tests;
#[cfg(test)]
#[cfg_attr(
    not(target_os = "macos"),
    expect(dead_code, reason = "what only the tests on the card read of an image")
)]
mod rig;
#[cfg(all(test, target_os = "macos"))]
mod sealed_tests;
#[cfg(test)]
mod step_tests;
#[cfg(test)]
mod switch_tests;

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};

use t3dd_base::{
    EngineError, FrameIndex, HasErrorCode as _, ModuleName, MonotonicClock, NanoDuration, Nanos,
    TrackId,
};
use t3dd_collections::NameId;
use t3dd_command::EVENT_PAYLOAD_WORDS;
use t3dd_ecs::spatial::GlobalPlacement;
use t3dd_ecs::{EntityHandle, Resource, World};
use t3dd_frame::conductor::OutputBoard;
use t3dd_gpu::{DeviceId, GpuDevice, NumberedImage, PipelineEnds, PipelineId};
use t3dd_module::{
    BackgroundDone, FactOutbox, HeldResource, LoadingWatch, ModuleDeclarations, ModuleDefinition,
    ModuleOpener, PrepareContext, PreparedModule, RunningModule, ServiceContext, ServiceRequester,
    StartOutput, StopContext, TopicEmitter,
};
use t3dd_present::{OutputFollow, PresentShared};
use t3dd_reflect::value_as;
use t3dd_render_graph::{ContributionSink, RenderGraphState, RenderOutputId};
use t3dd_screen_pass::{ScreenPass, ScreenPassFollow};
use t3dd_settings::{
    FactSet, FactValue, FieldBits, FieldIndex, ReloadTarget, SettingSetDecl, SettingSetValue,
    SettingValue,
};
use t3dd_shader::ShaderState;

use crate::commands;
use crate::component::{RENDER_COMPONENTS, RenderedMesh};
use crate::error::RenderError;
use crate::helpers::card::{CardMaking, CardServed, HelperCard};
use crate::module::builds::{Builds, Built};
use crate::module::output::{
    BoundView, DrawnOutput, HeadParts, LeavingWorld, Making, OutputPlace, ShownBy,
};
use crate::module::scene::{Accounts, SceneMaking, WorldScene, array_names};
use crate::pipelines::{OWNER, PipelineTable, Shaders};
use crate::scene::array::ArrayTag;
use crate::scene::card::{ArrayName, Left};
use crate::scene::extract::{
    AddedPlacements, DrawDeltas, EXTRACT_RENDERED_MESHES, PublishedRows, RENDER_RESOURCES,
    placement_record,
};
use crate::scene::intake::{ImagesMade, SceneChannels, SceneRules};
use crate::scene::named::NamedMeshes;
use crate::scene::retry::RetryWaits;
use crate::settings::{
    RenderCullSettings, RenderHelperSettings, RenderMeshSettings, RenderMeshletSettings,
    RenderPlainLightSettings, RenderSceneSettings, RenderStatsSettings, RenderViewSettings,
    RenderViewsSettings, SETTING_SETS, build_params,
};
use crate::shaders::generated::PlainLight;
use crate::state::{
    HeldScene, ImageTotals, ModuleReport, OutputImages, RenderModule, ViewCounts, ViewRoom,
};
use crate::view::camera::CameraPlace;
use crate::view::contribution::{LeftOut, WORKING_COLOR_SPACE};
use crate::view::counts::CountsRead;
use crate::view::culling::{most_views, shared_room};
use crate::view::desc::{ViewDesc, ViewOutputId};
use crate::view::head::{HeadView, WatchedCamera};
use crate::view::hooks::SectionHooks;
use crate::view::light::plain_light;
use crate::view::table::{RenderViews, VIEW_PLACES, ViewBoard};

/// Fixed (format): the name a project takes the module under, its domain of commands.
pub const MODULE_NAME: ModuleName = ModuleName("render");

// The provider the settings know the facts of this module by.
t3dd_base::named_below! {
    MODULE_NAME.0 => t3dd_settings::fact_providers::RENDER,
}

/// Fixed (format): the journal channel of the module.
const RENDER_CHANNEL: &str = "render";

/// Setting default (journal.level.render): what the module could not draw, and why.
pub const RENDER_CHANNEL_LEVEL: t3dd_journal::JournalLevel = t3dd_journal::JournalLevel::Info;

/// Fixed (format): the accounts of the memory of the scenes: the records and the sources on the
/// processor, the arrays and the geometry on the card; and that of the aids on the card.
mod accounts {
    pub(super) const RECORDS: &str = "render.scene.records";
    pub(super) const SOURCES: &str = "render.scene.mesh_sources";
    pub(super) const CARD: &str = "render.scene.card";
    pub(super) const GEOMETRY: &str = "render.scene.geometry";
    pub(super) const HELPERS: &str = "render.helpers.card";
}

/// The module `render`, which the generated list of a game names.
pub static MODULE: RenderModuleDefinition = RenderModuleDefinition;

/// The definition of the module `render`.
#[derive(Debug)]
pub struct RenderModuleDefinition;

impl ModuleDefinition for RenderModuleDefinition {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        for set in SETTING_SETS {
            declared.settings(set);
        }
        declared.error_codes(&crate::codes::LIST);
        declared.components(&RENDER_COMPONENTS);
        declared.resources(&RENDER_RESOURCES);
        declared.commands(&commands::SET);
        declared.system(&EXTRACT_RENDERED_MESHES);
        declared.journal_channel(
            RENDER_CHANNEL,
            t3dd_module::channel_level!(RENDER_CHANNEL_LEVEL),
        );
        declared.fact(t3dd_settings::fact_names::RENDER_WORKING_COLOR_SPACE);
        declared.reads_fact(t3dd_settings::fact_names::GPU_UNIFIED_MEMORY);
        for account in [
            accounts::RECORDS,
            accounts::SOURCES,
            accounts::CARD,
            accounts::GEOMETRY,
            accounts::HELPERS,
        ] {
            let _ = declared.memory_account(account)?;
        }
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let account =
            |name| t3dd_alloc::declare_account(name).map_err(|error| refused(error.code()));
        let accounts = Accounts {
            records: account(accounts::RECORDS)?,
            sources: account(accounts::SOURCES)?,
            card: account(accounts::CARD)?,
            geometry: account(accounts::GEOMETRY)?,
            helpers: account(accounts::HELPERS)?,
        };
        let emitters = Emitters {
            view_opened: context.emitter(commands::VIEW_OPENED.name)?,
            view_closed: context.emitter(commands::VIEW_CLOSED.name)?,
            mesh_ready: context.emitter(commands::MESH_READY.name)?,
            mesh_failed: context.emitter(commands::MESH_FAILED.name)?,
            over_budget: context.emitter(commands::SCENE_OVER_BUDGET.name)?,
            overflow: context.emitter(commands::CULL_OVERFLOW.name)?,
            room_reduced: context.emitter(commands::CULL_ROOM_REDUCED.name)?,
            section_failed: context.emitter(commands::VIEW_SECTION_FAILED.name)?,
            republished: context.emitter(commands::SCENE_REPUBLISHED.name)?,
        };
        let light: RenderPlainLightSettings =
            context.settings_or_default(RenderPlainLightSettings::DECL);
        let opener = context.opener().clone();
        let views = RenderViews::new(Arc::new(ViewBoard::new()), opener.service_requester());
        let helpers: RenderHelperSettings = context.settings_or_default(RenderHelperSettings::DECL);
        let rules = helpers.rules();
        views.board().with(|table| table.set_helper_rules(rules));
        Ok(Box::new(Prepared {
            running: Running {
                rules: Rules {
                    scene: context.settings_or_default(RenderSceneSettings::DECL),
                    cull: context.settings_or_default(RenderCullSettings::DECL),
                    stats: context.settings_or_default(RenderStatsSettings::DECL),
                    meshlet: context.settings_or_default(RenderMeshletSettings::DECL),
                    mesh: context.settings_or_default(RenderMeshSettings::DECL),
                    view: context.settings_or_default(RenderViewSettings::DECL),
                    views: context.settings_or_default(RenderViewsSettings::DECL),
                    light: plain_light(&light),
                    unified: is_unified(context.facts()),
                },
                clock: context.clock(),
                accounts,
                names: array_names().map_err(|error| refused(error.code()))?,
                helper_tag: HelperCard::tag(accounts.helpers)
                    .map_err(|error| refused(error.code()))?,
                emitters,
                facts: context.facts_out().clone(),
                service: opener.service_requester(),
                _loading: opener.loading_watch(),
                opener,
                views,
                known: Vec::new(),
                channels: None,
                present: None,
                screen: None,
                device: None,
                builds: Builds::default(),
                seen: Seen::default(),
                sections_failed: 0,
                former: Vec::new(),
                images: 0,
                reading: false,
                come_back: false,
                retry_at: None,
                cameras: Vec::new(),
                named: NamedMeshes::default(),
            },
        }))
    }
}

/// A step of the module refused by `code`.
fn refused(code: t3dd_base::ErrorCode) -> EngineError {
    EngineError::new(
        code,
        t3dd_base::message!(
            "the module render could not take what it needs: {code}",
            code = code.as_str()
        ),
    )
}

/// What is said of `error`: the code of the graph when it is the graph that refused.
fn refusal_code(error: RenderError) -> t3dd_base::ErrorCode {
    match error {
        RenderError::PassesRefused { cause } => cause,
        error => error.code(),
    }
}

/// Where the contributions are given; `None` without the module of the graph.
fn graph_sink(world: &World) -> Option<ContributionSink> {
    world
        .resource::<RenderGraphState>()
        .ok()
        .map(|state| state.graphs.sink())
}

/// The bytes of the largest buffer the shaders of `device` read.
fn largest_buffer_bytes(device: &GpuDevice) -> u64 {
    let limits = &device.capabilities().profile().limits;
    limits.max_buffer_bytes.min(limits.buffer_view_bytes)
}

/// The tolerance of a shear in `world`.
fn shear_tolerance(world: &World) -> f64 {
    world.spatial_rules().unwrap_or_default().shear_tolerance
}

/// Notes that `scene` leaves: its builds are forgotten, the number of its last image is kept.
fn note_leaving(scene: &WorldScene, builds: &mut Builds, images: &mut u64) {
    builds.forget(scene.world);
    *images = scene.images().max(*images);
}

/// Takes out of `scenes` those `asked` says leave, which `outputs` publish whole again, for the scenes
/// made anew.
fn take_leaving<'o>(
    scenes: &mut Vec<WorldScene>,
    asked: &dyn Fn(&WorldScene) -> bool,
    outputs: impl Iterator<Item = &'o mut DrawnOutput>,
) -> Vec<WorldScene> {
    let (leaving, kept): (Vec<_>, Vec<_>) = scenes.drain(..).partition(asked);
    *scenes = kept;
    for output in outputs {
        for scene in &leaving {
            output.publish_again(scene.world);
        }
    }
    leaving
}

/// Whether the memory of the card is the processor's; without a word of it, no: a copy too many is
/// only slower.
fn is_unified(facts: &FactSet) -> bool {
    matches!(
        facts.get(t3dd_settings::fact_names::GPU_UNIFIED_MEMORY),
        FactValue::Bool(true)
    )
}

/// The module prepared: placed in the world at its installation.
struct Prepared {
    running: Running,
}

impl PreparedModule for Prepared {
    fn install(
        self: Box<Self>,
        ctx: &mut ServiceContext<'_>,
        output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        let running = self.running;
        ctx.world
            .insert_resource(PublishedRows::default())
            .map_err(|error| refused(error.code()))?;
        output.resource(HeldResource::of::<PublishedRows>(PUBLISHED_ROWS));
        ctx.world
            .insert_resource(RenderModule::new(running.views.clone()))
            .map_err(|error| refused(error.code()))?;
        output.resource(HeldResource::of::<RenderModule>(STATE_RESOURCE));
        // `shader`, which this module requires, is installed: a package that loads after the views
        // opened wakes the module.
        if let Ok(mut shader) = ctx.world.resource_mut::<ShaderState>() {
            shader.follow_packages(OWNER, running.service.clone());
        }
        let space = WORKING_COLOR_SPACE.known_text().unwrap_or_default();
        running.facts.publish(
            t3dd_settings::fact_names::RENDER_WORKING_COLOR_SPACE,
            FactValue::Text(space.into()),
        )?;
        running.opener.request_service();
        Ok(Box::new(running))
    }
}

/// The names of the resources, as the installation registers them.
const STATE_RESOURCE: &str = <RenderModule as Resource>::DECL.desc.stable_name;
const PUBLISHED_ROWS: &str = <PublishedRows as Resource>::DECL.desc.stable_name;

/// The settings as last given, and what the module reads of the machine.
struct Rules {
    scene: RenderSceneSettings,
    cull: RenderCullSettings,
    stats: RenderStatsSettings,
    meshlet: RenderMeshletSettings,
    mesh: RenderMeshSettings,
    view: RenderViewSettings,
    views: RenderViewsSettings,
    light: PlainLight,
    unified: bool,
}

impl Rules {
    /// Takes the settings of `values`, when they are of its own: whether every scene is made again with
    /// them, its meshes too. The arrays of a scene have its blocks and its waiting places. The passes
    /// draw as many triangles a meshlet as the settings say: a mesh built with more would lose its last
    /// ones, so no scene keeps one.
    fn take(&mut self, values: &dyn SettingSetValue) -> bool {
        if let Some(scene) = value_as::<RenderSceneSettings>(values) {
            let before = core::mem::replace(&mut self.scene, scene.clone());
            return (before.waiting_capacity, before.block_slots)
                != (scene.waiting_capacity, scene.block_slots);
        } else if let Some(meshlet) = value_as::<RenderMeshletSettings>(values) {
            return core::mem::replace(&mut self.meshlet, meshlet.clone()) != *meshlet;
        } else if let Some(mesh) = value_as::<RenderMeshSettings>(values) {
            let before = core::mem::replace(&mut self.mesh, mesh.clone());
            return before.position_precision_m != mesh.position_precision_m;
        } else if let Some(cull) = value_as::<RenderCullSettings>(values) {
            self.cull = cull.clone();
        } else if let Some(stats) = value_as::<RenderStatsSettings>(values) {
            self.stats = stats.clone();
        } else if let Some(view) = value_as::<RenderViewSettings>(values) {
            self.view = view.clone();
        } else if let Some(views) = value_as::<RenderViewsSettings>(values) {
            self.views = views.clone();
        } else if let Some(light) = value_as::<RenderPlainLightSettings>(values) {
            self.light = plain_light(light);
        }
        false
    }
}

/// The events of the module.
struct Emitters {
    view_opened: TopicEmitter,
    view_closed: TopicEmitter,
    mesh_ready: TopicEmitter,
    mesh_failed: TopicEmitter,
    over_budget: TopicEmitter,
    overflow: TopicEmitter,
    room_reduced: TopicEmitter,
    section_failed: TopicEmitter,
    republished: TopicEmitter,
}

/// The words `said` of an event, the rest at zero.
fn words<const N: usize>(said: [u64; N]) -> [u64; EVENT_PAYLOAD_WORDS] {
    let mut words = [0; EVENT_PAYLOAD_WORDS];
    for (word, said) in words.iter_mut().zip(said) {
        *word = said;
    }
    words
}

/// The device served, and all that lives on it.
struct Served {
    device: Weak<GpuDevice>,
    id: DeviceId,
    /// The memory it allows itself.
    budget_bytes: u64,
    /// The largest buffer its shaders read.
    largest_buffer_bytes: u64,
    /// Whether it draws by tiles.
    tile_based: bool,
    ends: PipelineEnds,
    /// The creations that ended: emptied in place, its room kept.
    ended: Vec<PipelineId>,
    pipelines: PipelineTable,
    scenes: Vec<WorldScene>,
    /// The scenes no view shows any more, until their arrays are given back.
    scenes_leaving: Vec<WorldScene>,
    outputs: Vec<DrawnOutput>,
    /// What outputs showed and show no more, until their last images are done.
    leaving: Vec<LeavingWorld>,
    bound: Vec<BoundView>,
}

/// What the heads were last written with: written again when it changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Seen {
    /// The version of the table of the views.
    views: Option<u64>,
    /// Whether the light, the near plane or an output changed since.
    due: bool,
}

/// The outputs of `present`, and the lease of who follows them.
struct Followed<S, L> {
    shared: Arc<S>,
    _lease: L,
}

/// The module running.
struct Running {
    rules: Rules,
    clock: MonotonicClock,
    accounts: Accounts,
    names: [NameId; ArrayName::ALL.len()],
    helper_tag: ArrayTag,
    emitters: Emitters,
    facts: FactOutbox,
    service: ServiceRequester,
    opener: ModuleOpener,
    /// The closing of the window of loading wakes the module: what no package gave becomes absent.
    _loading: LoadingWatch,
    views: RenderViews,
    /// The views open at the last point of service, those the events said.
    known: Vec<ViewOutputId>,
    channels: Option<SceneChannels>,
    present: Option<Followed<PresentShared, OutputFollow>>,
    screen: Option<Followed<ScreenPass, ScreenPassFollow>>,
    device: Option<Served>,
    builds: Builds,
    seen: Seen,
    sections_failed: u64,
    /// The outputs of the device before, by what shows them, until those that replace them are
    /// there.
    former: Vec<(ShownBy, RenderOutputId)>,
    /// The number of the last image of the scenes that left.
    images: u64,
    /// Whether an image is on its way back from the card.
    reading: bool,
    /// Whether the card has not finished something the module waits for.
    come_back: bool,
    /// When what the memory of the card refused is asked again.
    retry_at: Option<Nanos>,
    /// Where the camera of each view open was last, for the view of one gone to stay there.
    cameras: Vec<(TrackId, WatchedCamera)>,
    /// The meshes registered by name, as the state of the module last had them.
    named: NamedMeshes,
}

/// Where the camera of `entity` is in `world` now; `None` while it has no placement.
fn camera_place(world: &World, entity: EntityHandle) -> Option<CameraPlace> {
    let tolerance = shear_tolerance(world);
    placement_of(world, entity)
        .map(|placement| CameraPlace::from(&placement_record(0, &placement, tolerance)))
}

/// Takes from `former`, the outputs of the device before by what shows them, those `place_of`
/// places again: `move_views` gives their views to the output of today. A window without an output
/// yet waits; the output of one gone goes to `gone`.
fn follow_former(
    former: &mut Vec<(ShownBy, RenderOutputId)>,
    place_of: &dyn Fn(ShownBy) -> Option<Option<RenderOutputId>>,
    move_views: &mut dyn FnMut(RenderOutputId, RenderOutputId),
    gone: &mut Vec<RenderOutputId>,
) {
    former.retain(|(shown_by, from)| match place_of(*shown_by) {
        Some(Some(to)) => {
            move_views(*from, to);
            false
        }
        Some(None) => true,
        None => {
            gone.push(*from);
            false
        }
    });
}

/// The camera of `entity` in the world `world`, among those followed.
fn last_of(
    cameras: &[(TrackId, WatchedCamera)],
    world: TrackId,
    entity: EntityHandle,
) -> Option<&WatchedCamera> {
    cameras
        .iter()
        .find(|(held, camera)| *held == world && camera.entity == entity)
        .map(|(_, camera)| camera)
}

/// The placement of `entity` in `world`.
pub(crate) fn placement_of(world: &World, entity: EntityHandle) -> Option<GlobalPlacement> {
    let key = world.types().key_of::<GlobalPlacement>()?;
    let value = world.read_reflected(entity, key).ok()?;
    value_as::<GlobalPlacement>(&*value).copied()
}

impl Served {
    fn new(device: &Arc<GpuDevice>, service: ServiceRequester) -> Self {
        Self {
            largest_buffer_bytes: largest_buffer_bytes(device),
            device: Arc::downgrade(device),
            id: device.id(),
            budget_bytes: device.capabilities().profile().memory.budget_bytes,
            tile_based: device.capabilities().profile().tile_based,
            ends: device.watch_pipeline_ends_for(service),
            ended: Vec::new(),
            pipelines: PipelineTable::default(),
            scenes: Vec::new(),
            scenes_leaving: Vec::new(),
            outputs: Vec::new(),
            leaving: Vec::new(),
            bound: Vec::new(),
        }
    }

    /// Follows the outputs of `present`, and those no window shows, as they are now. The views of
    /// one made again follow it; those of a window gone are closed. Whether one is new, or made
    /// again: its heads are to be written.
    fn follow_outputs(
        &mut self,
        present: Option<&PresentShared>,
        world: &World,
        board: &ViewBoard,
        former: &mut Vec<(ShownBy, RenderOutputId)>,
    ) -> bool {
        let graphs = world.resource::<RenderGraphState>().ok();
        let place_of = |graph, stage, shared| {
            let graphs = &graphs.as_ref()?.graphs;
            Some(OutputPlace {
                shared,
                graph,
                stage,
                extent: graphs.extent_handle(graph).ok()?,
                outcome: graphs.outcome_handle(graph).ok()?,
            })
        };
        let mut places: Vec<(ShownBy, Option<OutputPlace>)> = Vec::new();
        if let Some(present) = present {
            places.extend(present.outputs().iter().map(|record| {
                let place = record.graph.zip(record.stage).and_then(|(graph, stage)| {
                    place_of(graph, Some(stage), Some(Arc::clone(&record.shared)))
                });
                (ShownBy::Window(record.window), place)
            }));
        }
        board.with(|table| {
            places.extend(table.offscreen().iter().map(|output| {
                let place = place_of(output.graph, output.stage, None);
                (ShownBy::Nothing(output.graph), place)
            }));
        });
        let mut changed = false;
        let mut gone = Vec::new();
        // The views of the device before follow the output of their window.
        follow_former(
            former,
            &|shown_by| {
                let (_, place) = places.iter().find(|(held, _)| *held == shown_by)?;
                Some(place.as_ref().map(|place| place.graph))
            },
            &mut |from, to| board.with(|table| table.move_output(from, to)),
            &mut gone,
        );
        let mut kept = Vec::with_capacity(self.outputs.len());
        for mut output in self.outputs.drain(..) {
            match places
                .iter()
                .find(|(shown_by, _)| *shown_by == output.shown_by)
            {
                Some((_, place)) => {
                    // Without a place yet, it is being made again: its views wait.
                    if let Some(place) = place {
                        let (from, to) = (output.place.graph, place.graph);
                        if output.follow(place.clone(), &mut self.leaving) {
                            board.with(|table| table.move_output(from, to));
                            changed = true;
                        }
                    }
                    kept.push(output);
                }
                None => {
                    gone.push(output.place.graph);
                    output.end(None, &mut self.leaving);
                }
            }
        }
        for (shown_by, place) in places {
            if let Some(place) = place
                && !kept.iter().any(|held| held.shown_by == shown_by)
            {
                kept.push(DrawnOutput::new(shown_by, place));
                changed = true;
            }
        }
        self.outputs = kept;
        let open = self
            .outputs
            .iter()
            .map(|held| (held.place.graph, held.place.extent.clone()))
            .collect();
        board.with(|table| table.set_outputs(open));
        for graph in gone {
            board.close_all(graph);
        }
        changed
    }

    /// Makes the scenes the outputs show and lets go those none does.
    fn follow_worlds(
        &mut self,
        images: &mut u64,
        make: &mut dyn FnMut(TrackId, u64) -> WorldScene,
        builds: &mut Builds,
    ) {
        let (outputs, leaving) = (&self.outputs, &self.leaving);
        let shown = |world: TrackId| {
            outputs
                .iter()
                .any(|output| output.worlds().any(|held| held == world))
                || leaving.iter().any(|held| held.images_of(world).is_some())
        };
        let gone = &mut self.scenes_leaving;
        let mut rank = 0;
        while let Some(scene) = self.scenes.get(rank) {
            if shown(scene.world) {
                rank += 1;
            } else {
                note_leaving(scene, builds, images);
                gone.push(self.scenes.swap_remove(rank));
            }
        }
        for world in outputs.iter().flat_map(DrawnOutput::worlds) {
            if !self.scenes.iter().any(|scene| scene.world == world) {
                self.scenes.push(make(world, *images));
            }
        }
    }

    /// Lets everything go: the module stops, or the device left.
    fn end(mut self, sink: Option<&ContributionSink>, device: Option<&GpuDevice>) {
        for output in self.outputs.drain(..) {
            output.end(sink, &mut self.leaving);
        }
        let Some(device) = device else {
            // The card left with all it held.
            return;
        };
        for bound in &mut self.bound {
            bound.give_back(device);
        }
        for leaving in &mut self.leaving {
            leaving.end(device);
        }
        for scene in self.scenes.iter_mut().chain(&mut self.scenes_leaving) {
            let _ = scene.give_back(device, true);
        }
    }
}

impl Running {
    /// Serves `device`: another one takes nothing of the one before.
    fn follow_device(&mut self, device: Option<&Arc<GpuDevice>>, sink: Option<&ContributionSink>) {
        let same = match (&self.device, device) {
            (Some(served), Some(device)) => {
                core::ptr::eq(served.device.as_ptr(), Arc::as_ptr(device))
            }
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        if let Some(served) = self.device.take() {
            let before = served.device.upgrade();
            for scene in &served.scenes {
                note_leaving(scene, &mut self.builds, &mut self.images);
            }
            let outputs = served.outputs.iter();
            self.former
                .extend(outputs.map(|held| (held.shown_by, held.place.graph)));
            served.end(sink, before.as_deref());
            self.views.board().forget_images();
        }
        self.device = device.map(|device| Served::new(device, self.service.clone()));
        self.seen.due = true;
    }

    /// Follows the outputs of `present` and the plans of the final pass.
    fn follow_modules(&mut self, world: &World) {
        let present = t3dd_present::present_outputs(world);
        if self.present.as_ref().map(|held| Arc::as_ptr(&held.shared))
            != present.as_ref().map(Arc::as_ptr)
        {
            self.present = present.map(|shared| Followed {
                _lease: shared.follow_outputs(self.service.clone()),
                shared,
            });
        }
        let screen = t3dd_screen_pass::screen_pass(world);
        if self.screen.as_ref().map(|held| Arc::as_ptr(&held.shared))
            != screen.as_ref().map(Arc::as_ptr)
        {
            self.screen = screen.map(|shared| Followed {
                _lease: shared.follow(self.service.clone()),
                shared,
            });
        }
    }

    /// The channels of the scene, declared once in the registry of `board`.
    fn channels(&mut self, board: &OutputBoard) -> Option<SceneChannels> {
        if self.channels.is_none() {
            let registry = board.channels();
            let declared = registry
                .declare_value::<DrawDeltas>(MODULE_NAME)
                .and_then(|deltas| {
                    let added = registry.declare_value::<AddedPlacements>(MODULE_NAME)?;
                    Ok(SceneChannels { deltas, added })
                });
            match declared {
                Ok(channels) => self.channels = Some(channels),
                Err(error) => {
                    let code = error.code;
                    t3dd_journal::journal!(
                        warn,
                        RENDER_CHANNEL,
                        "the channels of the scene could not be declared ({}): nothing is drawn",
                        code.as_str()
                    );
                }
            }
        }
        self.channels
    }

    /// Says the views opened and closed since the last point of service.
    fn say_views(&mut self, open: &[(ViewOutputId, ViewDesc)]) {
        let is_open = |view: ViewOutputId| open.iter().any(|(held, _)| *held == view);
        for (view, _) in open {
            if !self.known.contains(view) {
                let _ = self
                    .emitters
                    .view_opened
                    .emit(words([view.raw().to_word()]));
            }
        }
        for view in self.known.iter().filter(|view| !is_open(**view)) {
            let _ = self
                .emitters
                .view_closed
                .emit(words([view.raw().to_word()]));
        }
        self.known.clear();
        self.known.extend(open.iter().map(|(view, _)| *view));
    }

    /// Says a mesh that could not be built.
    fn say_failed(&self, (asked, end): &Built) {
        let Err(code) = end else {
            return;
        };
        let (mesh, number) = (asked.work.mesh, crate::codes::number_of(*code));
        let _ = self.emitters.mesh_failed.emit(words([mesh.into(), number]));
        t3dd_journal::journal!(
            warn,
            RENDER_CHANNEL,
            "the mesh {} could not be built ({}): what names it is not drawn",
            mesh,
            code.as_str()
        );
    }

    /// Says a section another module fills that failed.
    fn say_left_out(&mut self, left_out: &LeftOut) {
        self.sections_failed = self.sections_failed.saturating_add(1);
        let code = refusal_code(left_out.error);
        let _ = self.emitters.section_failed.emit(words([
            left_out.view.raw().to_word(),
            left_out.section as u64,
            left_out.hook.number(),
            crate::codes::number_of(code),
        ]));
        t3dd_journal::journal!(
            warn,
            RENDER_CHANNEL,
            "a section {} added to the view {} failed ({}): the view is drawn without it",
            left_out.section.name(),
            left_out.view.raw(),
            code.as_str()
        );
    }

    /// Says a view that has less room in the list of the visible meshlets than it asks.
    fn say_reduced(&self, room: &ViewRoom) {
        let _ = self.emitters.room_reduced.emit(words([
            room.view.raw().to_word(),
            room.asked.into(),
            room.granted.into(),
        ]));
        t3dd_journal::journal!(
            warn,
            RENDER_CHANNEL,
            "the view {} has room for {} visible meshlets, not the {} it asks: the views of its output ask more than they share (render.cull.visible_capacity_total)",
            room.view.raw(),
            room.granted,
            room.asked
        );
    }

    /// Gives `served` the meshes built in the background, and says those that failed.
    fn take_built(&mut self, built: Vec<Built>) {
        for ended in &built {
            self.say_failed(ended);
        }
        let Some(served) = &self.device else {
            return;
        };
        let mut left = Vec::new();
        for (asked, end) in built {
            let scene = served
                .scenes
                .iter()
                .find(|scene| scene.world == asked.world);
            // A scene given back since: its meshes left with it.
            let Some(scene) = scene else {
                continue;
            };
            let mut end = Some(end);
            let given = scene.shared.scene.with(|scene| {
                if let Some(end) = end.take() {
                    scene.built(&asked.work, end);
                }
            });
            if given.is_none() {
                left.push((asked.world, asked.work));
            }
        }
        // Held by the head of an image, a fault of the order of the nodes: built again.
        for (world, work) in left {
            self.builds.ask(world, &[work]);
        }
    }

    /// The scenes: their room, their meshes, their repairs. Whether an image is wanted.
    fn serve_scenes(&mut self, device: &GpuDevice) -> bool {
        let Some(served) = &mut self.device else {
            return false;
        };
        let (cameras, now) = (&self.cameras, self.clock.now());
        let mut wants_image = false;
        let (outputs, leaving) = (&mut served.outputs, &served.leaving);
        let rules = SceneRules::of(&self.rules.scene);
        for scene in &mut served.scenes {
            let world = scene.world;
            let images: Vec<&ImagesMade> = outputs
                .iter()
                .filter_map(|output| output.images_of(world))
                .chain(leaving.iter().filter_map(|held| held.images_of(world)))
                .collect();
            // The last image never said it was over, lost or without a case left: another one will.
            let silent = !self.reading && images.iter().any(|images| images.is_behind());
            let done = ImagesMade::done(images.into_iter());
            let mut moved = false;
            scene.set_visible_capacity(self.rules.cull.visible_capacity);
            let named = &self.named;
            let result = scene.serve(device, (done, now), &mut |scene| {
                scene.set_rules(&rules);
                scene.follow_names(named);
                let watched = cameras.iter().filter(|(held, _)| *held == world);
                moved = scene.cameras.replace(watched.map(|(_, camera)| *camera));
            });
            let Some(did) = result.scene else {
                self.come_back = true;
                continue;
            };
            self.builds.ask(world, &did.wanted);
            for mesh in &did.ready {
                let _ = self.emitters.mesh_ready.emit(words([(*mesh).into()]));
            }
            if did.over_budget {
                let _ = self
                    .emitters
                    .over_budget
                    .emit(words([device.id().0.into(), served.budget_bytes]));
                t3dd_journal::journal!(
                    warn,
                    RENDER_CHANNEL,
                    "the memory of the graphics card {} has no room for the scene to grow: the instances past it wait",
                    device.id().0
                );
            }
            if did.republish {
                for output in outputs.iter_mut() {
                    output.publish_again(world);
                }
                let wanted = scene.report().map_or(0, |report| report.step_records_bytes);
                let _ = self.emitters.republished.emit(words([
                    device.id().0.into(),
                    result.lost,
                    wanted,
                ]));
            }
            // Without passes, an image would bring the card nothing.
            let drawn = outputs.iter().any(DrawnOutput::is_given);
            wants_image |= drawn && (moved || did.wants_image || (did.again && silent));
            self.come_back |= did.again || did.under_way;
            self.retry_at = self.retry_at.into_iter().chain(did.due).min();
        }
        wants_image
    }

    /// Makes the records on the card of the aids the views have, before their heads and their passes
    /// name them. Whether one came or went.
    fn serve_helpers(&mut self, device: &GpuDevice, board: &ViewBoard) -> bool {
        let Some(served) = &mut self.device else {
            return false;
        };
        let scene = &self.rules.scene;
        let making = CardMaking {
            device,
            tag: &self.helper_tag,
            capacity: board.with(|table| table.helper_capacity()),
            now: self.clock.now(),
            waits: &RetryWaits::new(scene.retry_least_ms, scene.retry_most_ms),
        };
        let feed_of = |view| board.with(|table| table.helper_feed(view).cloned());
        let mut did = CardServed::default();
        for output in &mut served.outputs {
            did.add(output.serve_helpers(&feed_of, &making));
        }
        self.seen.due |= did.changed;
        self.come_back |= did.again;
        self.retry_at = self.retry_at.into_iter().chain(did.due).min();
        did.changed
    }

    /// Follows the cameras of the views `open`, each where `world` has it, or where it was last once
    /// it has it no more.
    fn follow_cameras(&mut self, world: &World, open: &[(ViewOutputId, ViewDesc)]) {
        let next = open
            .iter()
            .filter_map(|(_, desc)| {
                let entity = desc.camera_entity()?;
                let now = camera_place(world, entity);
                let last = last_of(&self.cameras, desc.world, entity).map(|camera| camera.place);
                let camera = WatchedCamera {
                    entity,
                    place: now.or(last).unwrap_or_default(),
                    there: now.is_some(),
                };
                Some((desc.world, camera))
            })
            .collect();
        self.cameras = next;
    }

    /// The scenes `asked` says leave, each made anew by the outputs that show it and published whole.
    fn renew_scenes(&mut self, asked: &dyn Fn(&WorldScene) -> bool) {
        let Some(served) = &mut self.device else {
            return;
        };
        for scene in take_leaving(&mut served.scenes, asked, served.outputs.iter_mut()) {
            note_leaving(&scene, &mut self.builds, &mut self.images);
            served.scenes_leaving.push(scene);
        }
    }

    /// Takes what the commands asked of the state of the module: the meshes registered, and the
    /// scenes that give back what they hold past their need.
    fn take_asked(&mut self, state: &mut RenderModule) {
        if self.named.revision() != state.named_meshes().revision() {
            self.named = state.named_meshes().clone();
        }
        let trims = state.take_trims();
        let device = self.device.as_ref().map(|served| served.id);
        if device.is_some_and(|device| trims.contains(&device)) {
            self.renew_scenes(&|scene| scene.report().is_some_and(|report| report.spare_bytes > 0));
        }
    }

    /// What the graph counted of the images of each output, and the last one as the card times it.
    fn count_images(&self, world: &World) -> Vec<OutputImages> {
        let (Some(served), Ok(graphs)) = (&self.device, world.resource::<RenderGraphState>())
        else {
            return Vec::new();
        };
        served
            .outputs
            .iter()
            .filter_map(|output| {
                let graph = output.place.graph;
                let image = graphs.graphs.image(graph)?;
                let (changes, sent_bytes) = output.brought();
                let (images, number) = image.counts.last_image();
                let card = output.place.stage.zip(number);
                let card = card.map(|((stage, generation), number)| NumberedImage {
                    output: stage.to_raw(),
                    generation,
                    number: FrameIndex(number),
                });
                let read = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
                let totals = ImageTotals {
                    images,
                    recorded: read(&image.counts.recorded),
                    kept: read(&image.counts.kept),
                    skipped: read(&image.counts.skipped),
                    lost: read(&image.counts.images_lost),
                    changes,
                    sent_bytes,
                };
                Some((graph, totals, card))
            })
            .collect()
    }

    /// Writes what the heads read, when it changed.
    fn write_heads(&mut self, open: &[(ViewOutputId, ViewDesc)]) {
        let near_m = self.rules.view.near_m;
        let Some(served) = &self.device else {
            return;
        };
        let mut missed = false;
        for output in &served.outputs {
            missed |= output.write_heads(
                &mut |view, parts: HeadParts| {
                    let (_, desc) = open.iter().find(|(held, _)| *held == view)?;
                    let entity = desc.camera_entity();
                    Some(HeadView {
                        entity,
                        held: self.views.board().with(|table| table.held(view)),
                        place: entity
                            .and_then(|entity| last_of(&self.cameras, desc.world, entity))
                            .map(|camera| camera.place)
                            .unwrap_or_default(),
                        projection: desc.projection.with_near(near_m),
                        layers: desc.layers,
                        size: desc.extent,
                        values: parts.values,
                        extent: parts.extent,
                        helpers: parts.helpers,
                        window: parts.window,
                    })
                },
                &self.rules.light,
            );
        }
        self.seen.due = missed;
        self.come_back |= missed;
    }

    /// Reads what the images counted, and names the textures the views were written in.
    fn read_views(
        &mut self,
        device: &GpuDevice,
        board: &ViewBoard,
        state: Option<&mut RenderModule>,
    ) -> bool {
        let Some(served) = &mut self.device else {
            return false;
        };
        let overflow = &self.emitters.overflow;
        let mut state = state;
        let kept = NanoDuration::from_millis(self.rules.stats.history_ms.into());
        let when = (self.clock.now(), kept);
        let mut read = |read: &CountsRead<'_>| {
            for (view, counts) in read.drawn() {
                let Some(state) = state.as_deref_mut() else {
                    continue;
                };
                let held = ViewCounts {
                    view,
                    image: read.image,
                    counts: *counts,
                };
                if state.note_view(held, when) {
                    let _ = overflow.emit(words([
                        view.raw().to_word(),
                        counts.meshlets_overflow.into(),
                    ]));
                }
            }
        };
        let mut under_way = false;
        for output in &mut served.outputs {
            under_way |= output.read_counts(device, &mut read);
        }
        let mut left = Left::Nothing;
        served.leaving.retain_mut(|leaving| {
            let here = leaving.serve(device, &mut read);
            left = left.max(here);
            here != Left::Nothing
        });
        self.reading = under_way;
        let mut shown = false;
        served.bound.retain_mut(|bound| {
            let open = self.known.contains(&bound.view);
            if !open {
                bound.give_back(device);
            }
            open
        });
        for view in &self.known {
            if !served.bound.iter().any(|held| held.view == *view) {
                served.bound.push(BoundView::new(*view));
            }
        }
        for bound in &mut served.bound {
            shown |= bound.serve(device, board);
        }
        if shown {
            board.ask_shower();
        }
        served.scenes_leaving.retain_mut(|scene| {
            let here = scene.give_back(device, false);
            left = left.max(here);
            here != Left::Nothing
        });
        // What the graph holds still, it asks this service for as it lets it go: nobody looks.
        self.come_back |= under_way || left == Left::Refused;
        shown
    }

    /// Gives each output the contribution it needs. Whether one was given: its first image is asked.
    fn give_contributions(
        &mut self,
        device: &GpuDevice,
        sink: &ContributionSink,
        hooks: &SectionHooks,
        board: &ViewBoard,
    ) -> bool {
        let Some(served) = &mut self.device else {
            return false;
        };
        let making = Making {
            device,
            sink,
            service: &self.service,
            pipelines: served.pipelines.ready(),
            hooks,
            screen: self.screen.as_ref().map(|held| &held.shared),
            board,
            unified: self.rules.unified,
            max_triangles: self.rules.meshlet.max_triangles,
            tests: self.rules.cull.tests(),
            visible_total: shared_room(
                self.rules.cull.visible_capacity_total,
                served.largest_buffer_bytes,
            ),
        };
        let mut left_out = Vec::new();
        let mut reduced = Vec::new();
        let mut given = false;
        for output in &mut served.outputs {
            let mut made = output.give(&making, &served.scenes);
            left_out.append(&mut made.left_out);
            reduced.append(&mut made.reduced);
            self.come_back |= made.again;
            given |= made.given;
        }
        for left_out in &left_out {
            self.say_left_out(left_out);
        }
        for room in &reduced {
            self.say_reduced(room);
        }
        given
    }

    /// Notes what the commands read. Whether what a view shows, or why it shows nothing, may have
    /// changed.
    fn note(&self, state: &mut RenderModule) -> bool {
        let Some(served) = &self.device else {
            state.note_held(core::iter::empty());
            let mut moved = state.note_scenes(core::iter::empty());
            moved |= state.note_meshes(core::iter::empty());
            moved |= state.note_report(ModuleReport {
                sections_failed: self.sections_failed,
                max_shape_triangles: Some(self.rules.mesh.max_shape_triangles),
                ..ModuleReport::default()
            });
            return moved;
        };
        state.keep_views(|view| self.known.contains(&view));
        state.note_device(served.id, served.tile_based);
        state.note_held(served.scenes.iter().map(|scene| HeldScene {
            device: served.id,
            world: scene.world,
            shared: Arc::downgrade(&scene.shared),
        }));
        let mut moved = state.note_scenes(served.scenes.iter().filter_map(WorldScene::report));
        moved |= state.note_meshes(served.scenes.iter().flat_map(WorldScene::meshes));
        moved |= state.note_report(ModuleReport {
            device: Some(served.id),
            pipelines: served.pipelines.lines().collect(),
            outputs: served.outputs.iter().map(DrawnOutput::report).collect(),
            rooms: served.outputs.iter().flat_map(DrawnOutput::rooms).collect(),
            max_triangles: self.rules.meshlet.max_triangles,
            max_shape_triangles: Some(self.rules.mesh.max_shape_triangles),
            meshes_building: t3dd_base::saturated_u32(self.builds.len()),
            sections_failed: self.sections_failed,
        });
        moved
    }

    /// The most views there may be, those `open` among them, by the setting or by its rule.
    fn most_views(&self, open: &[(ViewOutputId, ViewDesc)]) -> u32 {
        self.rules.views.max_per_image.unwrap_or_else(|| {
            let Some(served) = &self.device else {
                // No budget to hold them under yet.
                return VIEW_PLACES;
            };
            let rooms = served.scenes.iter().map(WorldScene::view_room);
            let (slots, visible) = rooms.max().unwrap_or_default();
            let asked = open.iter().map(|(_, desc)| desc.rules.visible_capacity);
            let asked = asked.map(|asked| asked.unwrap_or(visible));
            most_views(served.budget_bytes, (slots, visible), asked)
        })
    }
}

impl RunningModule for Running {
    // Its scenes are what its views show: they leave with the last view.
    t3dd_module::trims_nothing!();

    fn settings_changed(
        &mut self,
        _set: &'static SettingSetDecl,
        _changed: &FieldBits,
        values: &dyn SettingSetValue,
        _ctx: &mut ServiceContext<'_>,
    ) {
        if self.rules.take(values) {
            self.renew_scenes(&|_| true);
        }
        if value_as::<RenderViewSettings>(values).is_some()
            || value_as::<RenderPlainLightSettings>(values).is_some()
        {
            self.seen.due = true;
        } else if let Some(helpers) = value_as::<RenderHelperSettings>(values) {
            let rules = helpers.rules();
            let board = self.views.board();
            board.with(|table| table.set_helper_rules(rules));
        }
        self.opener.request_service();
    }

    /// A value that waits for the reload of the module runs at once: `settings_changed` makes again
    /// what was made with the one before.
    fn settings_waiting(
        &mut self,
        _set: &'static SettingSetDecl,
        _field: FieldIndex,
        waiting: Option<&SettingValue>,
        _ctx: &mut ServiceContext<'_>,
    ) {
        if waiting.is_some() {
            let _ = self.opener.say_reloaded(ReloadTarget::Module);
        }
    }

    fn facts_changed(
        &mut self,
        _changed: &[&'static str],
        facts: &FactSet,
        _ctx: &mut ServiceContext<'_>,
    ) {
        self.rules.unified = is_unified(facts);
        self.opener.request_service();
    }

    fn background_done(&mut self, done: BackgroundDone, _ctx: &mut ServiceContext<'_>) {
        let built = self.builds.ended(done);
        self.take_built(built);
        self.opener.request_service();
    }

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        let _zone = t3dd_profiling::cpu_zone!("render.serve");
        self.come_back = false;
        self.retry_at = None;
        let board = Arc::clone(self.views.board());
        let device = t3dd_gpu::module_device(ctx.world).and_then(|device| device.upgrade());
        let sink = graph_sink(ctx.world);
        self.follow_device(device.as_ref(), sink.as_ref());
        self.follow_modules(ctx.world);

        // What the extraction reads in the world.
        let key = ctx.world.types().key_of::<RenderedMesh>();
        let tolerance = shear_tolerance(ctx.world);
        if let Ok(mut rows) = ctx.world.resource_mut::<PublishedRows>() {
            rows.serve(key, tolerance);
        }

        if let (Some(served), Some(device)) = (&mut self.device, &device)
            && let Ok(mut state) = ctx.world.resource_mut::<ShaderState>()
        {
            let _ = served.ends.take(&mut served.ended);
            served.ended.clear();
            let mut shaders = Shaders {
                system: &mut state.system,
                device,
                unserved: false,
            };
            let _ = served.pipelines.serve(&mut shaders);
            // A cause that passes: `shader` takes the device at its own next service.
            self.come_back |= shaders.unserved;
        }

        // The outputs first: a window gone closes its views.
        if let Some(served) = &mut self.device {
            let present = self.present.as_ref().map(|held| &*held.shared);
            self.seen.due |= served.follow_outputs(present, ctx.world, &board, &mut self.former);
        }
        let now = self.clock.now();
        let (version, open, (helpers_changed, next_leaves)) = board.with(|table| {
            let helpers = table.serve_helpers(now);
            let open: Vec<(ViewOutputId, ViewDesc)> =
                table.iter().map(|(view, desc)| (view, *desc)).collect();
            (table.version(), open, helpers)
        });
        self.say_views(&open);
        let changed = self.seen.views.replace(version) != Some(version);

        self.retry_at = next_leaves;

        if let Ok(mut state) = ctx.world.resource_mut::<RenderModule>() {
            self.take_asked(&mut state);
        }
        let mut wants_image = changed || self.seen.due || helpers_changed;
        if let Some(device) = &device {
            let (settings, accounts, names) = (&self.rules.scene, &self.accounts, self.names);
            if let Some(served) = &mut self.device {
                for output in &mut served.outputs {
                    output.set_views(&open, &mut served.leaving);
                }
                // As many tasks as the machine has units may read the lot of an image at once.
                let readers = t3dd_base::processing_units_seen()
                    .and_then(|units| NonZeroUsize::new(units as usize))
                    .unwrap_or(NonZeroUsize::MIN);
                served.follow_worlds(
                    &mut self.images,
                    &mut |world, images| {
                        let making = SceneMaking {
                            settings,
                            accounts,
                            names,
                            readers,
                            images,
                        };
                        WorldScene::new(world, &making)
                    },
                    &mut self.builds,
                );
            }
            wants_image |= self.serve_helpers(device, &board);
            // Before the scenes: what an image is done with is given to another at once.
            let mut state = ctx.world.resource_mut::<RenderModule>().ok();
            wants_image |= self.read_views(device, &board, state.as_deref_mut());
            drop(state);
            self.follow_cameras(ctx.world, &open);
            if changed || self.seen.due {
                self.write_heads(&open);
            }
            wants_image |= self.serve_scenes(device);
            let params = build_params(&self.rules.meshlet, &self.rules.mesh);
            let opener = &self.opener;
            let mut spawn = |work, traits| opener.spawn_background(work, traits).ok();
            self.come_back |= self.builds.post(&mut spawn, &params);
            if let Some(output) = ctx.output
                && let Some(channels) = self.channels(output)
                && let Some(served) = &mut self.device
            {
                for drawn in &mut served.outputs {
                    self.come_back |=
                        drawn.inscribe(output, channels, &mut served.scenes, &self.service);
                }
            }
            let hooks = ctx
                .world
                .resource::<RenderModule>()
                .ok()
                .map(|state| state.hooks().clone());
            if let (Some(sink), Some(hooks)) = (&sink, &hooks) {
                wants_image |= self.give_contributions(device, sink, hooks, &board);
            }
            if self
                .device
                .as_ref()
                .is_some_and(|served| served.outputs.iter().any(DrawnOutput::is_given))
            {
                // The passes write the camera, the light and the scene in the ring themselves: the
                // region an image sealed opens for the ones to come.
                t3dd_render_graph::open_upload_regions(device);
            }
        }
        board.set_most(self.most_views(&open));
        let images = self.count_images(ctx.world);
        if let Ok(mut state) = ctx.world.resource_mut::<RenderModule>() {
            if self.note(&mut state) {
                board.ask_shower();
            }
            let kept = NanoDuration::from_millis(self.rules.stats.history_ms.into());
            state.note_images(&images, (now, kept));
        }
        if let Some(output) = ctx.output {
            board.ask_images_by(|| output.image_requests());
        }
        if wants_image {
            board.ask_image();
        }
    }

    fn service_due(&self) -> Option<Nanos> {
        let wait = NanoDuration::from_micros(self.rules.scene.come_back_us.into());
        let soon = self
            .come_back
            .then(|| self.clock.now().saturating_add(wait));
        soon.into_iter().chain(self.retry_at).min()
    }

    /// Its passes withdrawn, its consumers taken out, its arrays, its views and its pipelines given
    /// back. It never waits: an image recorded meanwhile is given up, and its window keeps the one
    /// before.
    fn stop(mut self: Box<Self>, context: &mut StopContext<'_>) {
        let sink = graph_sink(context.world());
        if let Some(served) = self.device.take() {
            let device = served.device.upgrade();
            if let Some(device) = &device
                && let Ok(mut state) = context.world().resource_mut::<ShaderState>()
            {
                let _ = state.system.release(device.id(), OWNER);
            }
            served.end(sink.as_ref(), device.as_deref());
        }
        context.remove_resource(STATE_RESOURCE);
        context.remove_resource(PUBLISHED_ROWS);
        // Nothing draws the views any more: who lays their images takes them away.
        self.views.board().forget_images();
        self.views.board().ask_shower();
        let absent = t3dd_settings::fact_names::RENDER_WORKING_COLOR_SPACE;
        let _ = self.facts.publish(absent, FactValue::Absent);
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU32;

    use t3dd_base::RawHandle;
    use t3dd_platform::WindowId;
    use t3dd_render_graph::test_support::output_id;

    use super::*;

    /// A setting the meshes are built with, changed, makes every scene again; given again as it was, or
    /// one that only the images read, it makes none. Fault seen failing: the triangles of a meshlet
    /// lowered under meshes in place, whose last ones are drawn no more (request 321).
    #[test]
    fn a_setting_the_meshes_are_built_with_makes_the_scenes_again() {
        let mut rules = Rules {
            scene: RenderSceneSettings::default(),
            cull: RenderCullSettings::default(),
            stats: RenderStatsSettings::default(),
            meshlet: RenderMeshletSettings::default(),
            mesh: RenderMeshSettings::default(),
            view: RenderViewSettings::default(),
            views: RenderViewsSettings::default(),
            light: plain_light(&RenderPlainLightSettings::default()),
            unified: true,
        };
        let lower = RenderMeshletSettings {
            max_triangles: 32,
            ..RenderMeshletSettings::default()
        };
        assert!(rules.take(&lower));
        assert_eq!(rules.meshlet, lower);
        assert!(!rules.take(&lower), "nothing changed");
        let finer = RenderMeshSettings {
            position_precision_m: RenderMeshSettings::default().position_precision_m / 2.0,
            ..RenderMeshSettings::default()
        };
        assert!(rules.take(&finer));
        let cull = RenderCullSettings {
            backface_cone: false,
            ..RenderCullSettings::default()
        };
        assert!(!rules.take(&cull));
        assert_eq!(rules.cull, cull);
        let soon = RenderSceneSettings {
            come_back_us: 200,
            ..RenderSceneSettings::default()
        };
        assert!(!rules.take(&soon), "the scenes stay");
        assert_eq!(rules.scene.come_back_us, 200);
    }

    /// The device replaced, the views follow the output their window has on the next one, once it
    /// has one; those of a window gone are closed. Fault to see failing: a window whose output is not
    /// made yet taken for one gone, which closes its views.
    #[test]
    fn views_wait_for_the_output_of_their_window_on_another_device() {
        let window =
            |index| ShownBy::Window(WindowId::from_raw(RawHandle::new(index, NonZeroU32::MIN)));
        let mut former: Vec<_> = (0..3).map(|rank| (window(rank), output_id(rank))).collect();
        let (mut moved, mut gone) = (Vec::new(), Vec::new());
        // The first window has its output, the second one not yet, the third one is gone.
        let place_of = |held: ShownBy| {
            if held == window(0) {
                Some(Some(output_id(8)))
            } else if held == window(1) {
                Some(None)
            } else {
                None
            }
        };
        follow_former(
            &mut former,
            &place_of,
            &mut |from, to| moved.push((from, to)),
            &mut gone,
        );
        assert_eq!(former, [(window(1), output_id(1))]);
        assert_eq!(moved, [(output_id(0), output_id(8))]);
        assert_eq!(gone, [output_id(2)]);
        follow_former(
            &mut former,
            &|_| Some(Some(output_id(9))),
            &mut |from, to| moved.push((from, to)),
            &mut gone,
        );
        assert!(former.is_empty());
        assert_eq!(moved.last(), Some(&(output_id(1), output_id(9))));
        assert_eq!(gone.len(), 1);
    }
}
