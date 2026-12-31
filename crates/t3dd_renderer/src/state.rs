//! The state of the module in the world: how another module asks views and adds passes, and what the
//! commands read, as the last point of service noted it. A command never waits for the head of an
//! image nor for the card.

use std::collections::VecDeque;
use std::sync::Weak;

use t3dd_base::{ErrorCode, HasErrorCode as _, NameKey, NanoDuration, Nanos, TrackId};
use t3dd_ecs::Resource;
use t3dd_frame::conductor::OutputId;
use t3dd_gpu::{DeviceId, NumberedImage};
use t3dd_reflect::Reflect;
use t3dd_render_graph::RenderOutputId;
use t3dd_shader::ShaderError;

use crate::component::MeshShape;
use crate::error::RenderError;
use crate::pipelines::LineState;
use crate::policy::{PolicyKey, PolicyRefused, RenderPolicy};
use crate::scene::delta::MeshKey;
use crate::scene::intake::{DeviceScene, SharedScene};
use crate::scene::meshes::{MeshEntry, MeshState};
use crate::scene::model::{SceneCounts, SceneFacts, SceneMemory};
use crate::scene::named::NamedMeshes;
use crate::shaders::generated::CullCounts;
use crate::view::desc::ViewOutputId;
use crate::view::hooks::{HookId, SectionHook, SectionHooks};
use crate::view::table::RenderViews;

/// The scene of a world on a device, as last noted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneReport {
    /// The device.
    pub device: DeviceId,
    /// The world, by its track.
    pub world: TrackId,
    /// The instances that hold a slot.
    pub instances: u32,
    /// Those that wait for one.
    pub waiting: u32,
    /// Those whose mesh is not on the card yet.
    pub mesh_pending: u32,
    /// The slots there are.
    pub capacity: u32,
    /// The bytes of the card `render.scene.trim` would give back: the slots past what the scene needs
    /// with its margin.
    pub spare_bytes: u64,
    /// The meshes.
    pub meshes: u32,
    /// The meshlets of the meshes on the card.
    pub meshlets: u64,
    /// Their triangles, each mesh once.
    pub triangles: u64,
    /// The visible meshlets a view has room for.
    pub visible_capacity: u32,
    /// The changes the last image applied: instances added, changed or removed.
    pub changes_applied: u64,
    /// The bytes the last image that left put in the upload ring for the scene.
    pub sent_bytes: u64,
    /// The bytes, by array.
    pub memory: SceneMemory,
    /// The bytes of the geometry on the card.
    pub geometry_bytes: u64,
    /// What it knows before an image is planned.
    pub facts: SceneFacts,
    /// What it counted.
    pub counts: SceneCounts,
    /// The records of placement lost for want of room.
    pub placements_lost: u64,
    /// The complete publications asked for a repair.
    pub republished: u64,
    /// The number of the complete publication asked last, never given twice; zero before the first.
    /// It comes with the next step of the world: whoever keeps its track paused plays one for each
    /// new number.
    pub publication_asked: u64,
    /// The bytes an image may hold of records of placement.
    pub step_records_bytes: u64,
}

impl SceneReport {
    /// The report of `scene`, that of `world` on `device`: what it says of itself, the rest at
    /// zero.
    pub fn of(device: DeviceId, world: TrackId, scene: &DeviceScene) -> Self {
        let model = &scene.model;
        Self {
            device,
            world,
            instances: model.instances(),
            waiting: model.waiting(),
            mesh_pending: model.mesh_pending(),
            capacity: model.capacity(),
            spare_bytes: spare_bytes(model.memory(), (model.capacity(), model.spare_slots())),
            meshes: model.meshes().len(),
            meshlets: 0,
            triangles: 0,
            visible_capacity: 0,
            changes_applied: scene.changes_of_the_image(),
            sent_bytes: 0,
            memory: model.memory(),
            geometry_bytes: scene.card.geometry_bytes(),
            facts: model.facts(),
            counts: model.counts(),
            placements_lost: scene.room.lost,
            republished: scene.room.republished,
            publication_asked: 0,
            step_records_bytes: u64::from(scene.records_of_an_image())
                * t3dd_base::saturated_u64(t3dd_frame::publish::TRANSFORM_RECORD_BYTES),
        }
    }
}

/// The bytes of the card `spare` slots take of `memory`, that of `capacity` slots.
fn spare_bytes(memory: SceneMemory, (capacity, spare): (u32, u32)) -> u64 {
    let slots = memory.card_records + memory.card_placements + memory.card_ranks;
    slots / u64::from(capacity.max(1)) * u64::from(spare)
}

impl SceneReport {
    /// Its world, the instances it holds and the publication it waits for, or waited for.
    fn held(&self) -> (TrackId, u32, u64) {
        (self.world, self.instances, self.publication_asked)
    }
}

/// How many of `meshes` are built, or on their way to the card.
fn coming(meshes: &[MeshReport]) -> usize {
    meshes
        .iter()
        .filter(|mesh| matches!(mesh.state, MeshState::Wanted(_) | MeshState::Building(_)))
        .count()
}

/// Puts the reports `next` in `kept`. Whether what they hold changed.
fn note_scenes(kept: &mut Vec<SceneReport>, next: impl Iterator<Item = SceneReport>) -> bool {
    let before: Vec<_> = kept.iter().map(SceneReport::held).collect();
    kept.clear();
    kept.extend(next);
    !kept.iter().map(SceneReport::held).eq(before)
}

/// The counts of a view, read from the card some images later.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewCounts {
    /// The view.
    pub view: ViewOutputId,
    /// The image the counts are of, by the number its scene gave it.
    pub image: u64,
    /// The counts.
    pub counts: CullCounts,
}

/// The counts of the images of one view, the newest first, each with when it was read.
type CountsHistory = VecDeque<(Nanos, ViewCounts)>;

/// Lets go what `held` noted more than `kept` before `now`, the newest left out.
fn forget_old<T>(held: &mut VecDeque<(Nanos, T)>, (now, kept): (Nanos, NanoDuration)) {
    let is_old = |(noted, _): &(Nanos, T)| noted.saturating_add(kept) < now;
    while held.len() > 1 && held.back().is_some_and(is_old) {
        held.pop_back();
    }
}

/// The counts of the views that drew an image.
#[derive(Debug, Default)]
pub(crate) struct CountsBook(Vec<CountsHistory>);

impl CountsBook {
    /// Notes `next`, read at `now`, in the place of its image, and lets go what was read more than
    /// `kept` ago, the newest image left out. Whether it is the newest and begins to leave meshlets
    /// out for want of room: said then, not at each image.
    pub(crate) fn note(&mut self, next: ViewCounts, (now, kept): (Nanos, NanoDuration)) -> bool {
        let known = self.0.iter().position(|images| {
            images
                .front()
                .is_some_and(|(_, held)| held.view == next.view)
        });
        let rank = known.unwrap_or_else(|| {
            self.0.push(CountsHistory::new());
            self.0.len() - 1
        });
        let images = &mut self.0[rank];
        // A late reading of an old image never hides a newer one.
        let place = images
            .iter()
            .position(|(_, held)| held.image <= next.image)
            .unwrap_or(images.len());
        let overflowed = images
            .front()
            .is_some_and(|(_, held)| held.counts.meshlets_overflow > 0);
        match images.get_mut(place) {
            Some((_, held)) if held.image == next.image => *held = next,
            _ => images.insert(place, (now, next)),
        }
        forget_old(images, (now, kept));
        place == 0 && next.counts.meshlets_overflow > 0 && !overflowed
    }

    /// The last image of each view.
    fn newest(&self) -> impl Iterator<Item = &ViewCounts> {
        self.0.iter().filter_map(|images| Some(&images.front()?.1))
    }
}

/// A mesh of a scene, as last noted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshReport {
    /// The world of its scene.
    pub world: TrackId,
    /// Its place in the table of the scene.
    pub mesh: u32,
    /// Its source.
    pub key: MeshKey,
    /// Its state.
    pub state: MeshState,
    /// The meshlets of its finest level; zero before it is on the card.
    pub meshlets: u32,
    /// Its triangles; zero before it is on the card.
    pub triangles: u32,
    /// The bytes of its geometry on the card; zero before it is there.
    pub bytes: u64,
    /// The name it is registered under.
    pub name: Option<NameKey>,
    /// The instances that name it.
    pub users: u32,
}

impl MeshReport {
    /// The report of the mesh at `mesh` of the scene of `world`.
    pub fn of(world: TrackId, mesh: u32, entry: &MeshEntry) -> Self {
        Self {
            world,
            mesh,
            key: entry.key,
            state: entry.state,
            meshlets: entry.record.meshlet_count,
            triangles: entry.triangles,
            bytes: entry.bytes,
            name: entry.name(),
            users: entry.instances(),
        }
    }
}

/// The images of one output, counted since it opened, as the graph counts them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ImageTotals {
    /// The images planned.
    pub(crate) images: u64,
    /// The passes recorded.
    pub(crate) recorded: u64,
    /// The passes whose commands of an image before were taken again.
    pub(crate) kept: u64,
    /// The passes left out.
    pub(crate) skipped: u64,
    /// The images lost.
    pub(crate) lost: u64,
    /// The changes of the scenes its images recorded, each once.
    pub(crate) changes: u64,
    /// The bytes its images sent for the scenes.
    pub(crate) sent_bytes: u64,
}

impl ImageTotals {
    /// What was counted since `before`; everything of the graph when it counts anew: the scenes do not.
    fn since(self, before: Self) -> Self {
        let scenes = before;
        let before = if self.images < before.images {
            Self::default()
        } else {
            before
        };
        Self {
            images: self.images.saturating_sub(before.images),
            recorded: self.recorded.saturating_sub(before.recorded),
            kept: self.kept.saturating_sub(before.kept),
            skipped: self.skipped.saturating_sub(before.skipped),
            lost: self.lost.saturating_sub(before.lost),
            changes: self.changes.saturating_sub(scenes.changes),
            sent_bytes: self.sent_bytes.saturating_sub(scenes.sent_bytes),
        }
    }

    /// The same, `more` counted too.
    fn with(self, more: Self) -> Self {
        Self {
            images: self.images + more.images,
            recorded: self.recorded + more.recorded,
            kept: self.kept + more.kept,
            skipped: self.skipped + more.skipped,
            lost: self.lost + more.lost,
            changes: self.changes + more.changes,
            sent_bytes: self.sent_bytes + more.sent_bytes,
        }
    }
}

/// What the images of an output did between two points of service: one image, unless some followed
/// one another before the module was served.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ImageStats {
    /// The output.
    pub(crate) output: RenderOutputId,
    /// The number of the last of these images, among those of the output.
    pub(crate) image: u64,
    /// What they did, all together.
    pub(crate) did: ImageTotals,
    /// That last image as the graphics card times it; `None` for one no conductor numbered.
    pub(crate) card: Option<NumberedImage>,
}

/// What an output counted of its images since it opened, and the last of them as the graphics card
/// times it.
pub(crate) type OutputImages = (RenderOutputId, ImageTotals, Option<NumberedImage>);

/// The images of the outputs, the newest first, each with when it was noted.
#[derive(Debug, Default)]
pub(crate) struct StatsBook {
    images: VecDeque<(Nanos, ImageStats)>,
    /// What each output had counted when last noted.
    counted: Vec<(RenderOutputId, ImageTotals)>,
}

impl StatsBook {
    /// Notes the images `output` made since the last time, `totals` being its counts; lets go what was
    /// noted more than `kept` before `now`. The graph counts an image at its plan: what its passes, or
    /// its loss, count after it was noted goes with it, like an image lost before its plan. An output
    /// that made none is not noted.
    fn note(&mut self, (output, totals, card): OutputImages, (now, kept): (Nanos, NanoDuration)) {
        let known = self.counted.iter_mut().find(|(held, _)| *held == output);
        let before = known
            .as_ref()
            .map_or_else(ImageTotals::default, |(_, held)| *held);
        let did = totals.since(before);
        let is_noted = if did.images > 0 {
            self.images.push_front((
                now,
                ImageStats {
                    output,
                    image: totals.images,
                    did,
                    card,
                },
            ));
            true
        } else if did == ImageTotals::default() {
            true
        } else {
            let mut noted = self.images.iter_mut().map(|(_, stats)| stats);
            let last = noted.find(|stats| stats.output == output);
            // None: what was counted waits for the first image noted.
            last.map(|last| last.did = last.did.with(did)).is_some()
        };
        match known {
            Some((_, held)) if is_noted => *held = totals,
            None if is_noted => self.counted.push((output, totals)),
            _ => {}
        }
        forget_old(&mut self.images, (now, kept));
    }

    /// Forgets what the outputs `open` does not say open had counted.
    fn keep(&mut self, open: impl Fn(RenderOutputId) -> bool) {
        self.counted.retain(|(output, _)| open(*output));
    }
}

/// A scene as the commands of the instances read it: lent, as to the point of service.
#[derive(Clone, Debug)]
pub(crate) struct HeldScene {
    /// The device.
    pub(crate) device: DeviceId,
    /// The world, by its track.
    pub(crate) world: TrackId,
    /// The scene.
    pub(crate) shared: Weak<SharedScene>,
}

/// The table of policy of a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DevicePolicy {
    device: DeviceId,
    /// What a measure of the card says, or the safe default.
    measured: RenderPolicy,
    /// The same, the lines forced in their place.
    taken: RenderPolicy,
}

/// Where the contribution of an output stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OutputDrawing {
    /// No view shows it.
    #[default]
    WithoutView,
    /// Its passes wait for the pipelines, or for the first arrays of the scene.
    Waiting,
    /// Its passes are given to the graph.
    Given,
    /// The graph refused its passes, by this code.
    Refused(ErrorCode),
}

impl OutputDrawing {
    /// Its name, as `render.status` says it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::WithoutView => "without_view",
            Self::Waiting => "waiting",
            Self::Given => "given",
            Self::Refused(_) => "refused",
        }
    }
}

/// An output of a window, as last noted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutputReport {
    /// Its identifier in the graph.
    pub output: RenderOutputId,
    /// Its stage in the conductor and the generation of its place: with the number of an image, what
    /// joins it to its times of the card; `None` while the conductor has not added it.
    pub stage: Option<(OutputId, u32)>,
    /// The views it shows.
    pub views: u32,
    /// Where its passes stand.
    pub drawing: OutputDrawing,
    /// Whether its passes draw the aids of its views: not while none has some, nor while the card
    /// refuses their shaders, its views drawn without them.
    pub helpers: bool,
}

/// The room of a view in the list of the visible meshlets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ViewRoom {
    pub(crate) view: ViewOutputId,
    /// What its own rule asks, or the common setting.
    pub(crate) asked: u32,
    /// What it has: less when the views of its world ask more than they share.
    pub(crate) granted: u32,
}

impl ViewRoom {
    /// Whether it has less than it asks.
    pub(crate) const fn is_reduced(&self) -> bool {
        self.granted < self.asked
    }
}

/// What `render.status` reads besides the scenes.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ModuleReport {
    /// The device served.
    pub(crate) device: Option<DeviceId>,
    /// The pipelines, by the name of their recipe.
    pub(crate) pipelines: Vec<(&'static str, LineState)>,
    /// The outputs.
    pub(crate) outputs: Vec<OutputReport>,
    /// The rooms of the views in the lists of the visible meshlets.
    pub(crate) rooms: Vec<ViewRoom>,
    /// The meshes being built in the background, or waiting to be.
    pub(crate) meshes_building: u32,
    /// The most triangles of a meshlet, those the meshes are built with.
    pub(crate) max_triangles: u32,
    /// The most triangles of a basic shape; `None` before the first point of service.
    pub(crate) max_shape_triangles: Option<u32>,
    /// The sections another module fills that failed, all together.
    pub(crate) sections_failed: u64,
}

/// The render, as another module reaches it in the world: its views, the passes added to their
/// sections, and what it says of itself.
#[derive(Debug, Reflect, Resource)]
#[reflect(name = "render.state")]
pub struct RenderModule {
    #[reflect(skip)]
    views: RenderViews,
    #[reflect(skip)]
    hooks: SectionHooks,
    #[reflect(skip)]
    scenes: Vec<SceneReport>,
    #[reflect(skip)]
    counts: CountsBook,
    #[reflect(skip)]
    meshes: Vec<MeshReport>,
    #[reflect(skip)]
    report: ModuleReport,
    #[reflect(skip)]
    stats: StatsBook,
    #[reflect(skip)]
    held: Vec<HeldScene>,
    #[reflect(skip)]
    policies: Vec<DevicePolicy>,
    #[reflect(skip)]
    names: NamedMeshes,
    /// The devices whose scenes are to give back what they hold past their need.
    #[reflect(skip)]
    trims: Vec<DeviceId>,
}

impl RenderModule {
    /// The render whose views are `views`.
    pub(crate) fn new(views: RenderViews) -> Self {
        Self {
            views,
            hooks: SectionHooks::default(),
            scenes: Vec::new(),
            counts: CountsBook::default(),
            meshes: Vec::new(),
            report: ModuleReport::default(),
            stats: StatsBook::default(),
            held: Vec::new(),
            policies: Vec::new(),
            names: NamedMeshes::default(),
            trims: Vec::new(),
        }
    }

    /// Registers `shape` under `name`, in place of the one it had: built in the background, then
    /// drawn by the entities whose mesh is `MeshSource::Named(name)`, in every world. The same shape
    /// again changes nothing: [`Self::ask_mesh`] tries once more one whose build failed.
    ///
    /// # Errors
    ///
    /// The other name registered whose fingerprint is the same: choose another one.
    pub fn register_mesh(&mut self, name: NameKey, shape: MeshShape) -> Result<(), NameKey> {
        let before = self.names.revision();
        self.names.set(name, shape)?;
        if self.names.revision() != before {
            self.views.ask();
        }
        Ok(())
    }

    /// The same, but the shape the name had already is asked again: it is built once more where its
    /// build failed.
    ///
    /// # Errors
    ///
    /// Those of [`Self::register_mesh`].
    pub fn ask_mesh(&mut self, name: NameKey, shape: MeshShape) -> Result<(), NameKey> {
        self.names.ask(name, shape)?;
        self.views.ask();
        Ok(())
    }

    /// Forgets the mesh `name`: what names it draws nothing any more. The shape it had; `None` when
    /// nothing is registered under it.
    pub fn unregister_mesh(&mut self, name: NameKey) -> Option<MeshShape> {
        let shape = self.names.remove(name)?;
        self.views.ask();
        Some(shape)
    }

    /// The meshes registered.
    pub fn named_meshes(&self) -> &NamedMeshes {
        &self.names
    }

    /// Asks the scenes of `device` to give back what they hold past their need.
    pub(crate) fn trim(&mut self, device: DeviceId) {
        if !self.trims.contains(&device) {
            self.trims.push(device);
        }
        self.views.ask();
    }

    /// The devices whose scenes were asked to give back, once.
    pub(crate) fn take_trims(&mut self) -> Vec<DeviceId> {
        core::mem::take(&mut self.trims)
    }

    /// Notes the device served, which draws by tiles or not: its table of policy, kept from then on.
    pub(crate) fn note_device(&mut self, device: DeviceId, tile_based: bool) {
        if self.policies.iter().any(|held| held.device == device) {
            return;
        }
        let measured = RenderPolicy::unmeasured(tile_based);
        self.policies.push(DevicePolicy {
            device,
            measured,
            taken: measured,
        });
    }

    /// The tables of policy, by device.
    pub fn policies(&self) -> impl Iterator<Item = (DeviceId, &RenderPolicy)> {
        self.policies.iter().map(|held| (held.device, &held.taken))
    }

    /// The table of policy of `device`; `None` for a device never served.
    pub(crate) fn policy_of(&self, device: DeviceId) -> Option<&RenderPolicy> {
        self.policies()
            .find(|(held, _)| *held == device)
            .map(|(_, policy)| policy)
    }

    /// Forces the line `key` of the table of `device` to the choice of the word `choice`, or gives it
    /// back to the measure when absent; `None` for a device never served.
    pub(crate) fn force_policy(
        &mut self,
        device: DeviceId,
        key: PolicyKey,
        choice: Option<&str>,
    ) -> Option<Result<(), PolicyRefused>> {
        let held = self
            .policies
            .iter_mut()
            .find(|held| held.device == device)?;
        Some(match choice {
            Some(choice) => held.taken.force(key, choice),
            None => {
                held.taken.give_back(key, &held.measured);
                Ok(())
            }
        })
    }

    /// Notes the scenes the commands may read.
    pub(crate) fn note_held(&mut self, held: impl Iterator<Item = HeldScene>) {
        self.held.clear();
        self.held.extend(held);
    }

    /// The scenes the commands may read.
    pub(crate) fn held(&self) -> &[HeldScene] {
        &self.held
    }

    /// Notes the counts of the images of the outputs, at the instant and kept for the time `when`
    /// gives.
    pub(crate) fn note_images(&mut self, totals: &[OutputImages], when: (Nanos, NanoDuration)) {
        for output in totals {
            self.stats.note(*output, when);
        }
        self.stats
            .keep(|output| totals.iter().any(|(held, ..)| *held == output));
    }

    /// What the last images did, the newest first, as many as are kept.
    pub(crate) fn image_stats(&self) -> impl Iterator<Item = &ImageStats> {
        self.stats.images.iter().map(|(_, stats)| stats)
    }

    /// The views: a module that asks some clones them.
    pub fn views(&self) -> &RenderViews {
        &self.views
    }

    /// Adds the passes of `hook` to its section, in every view: the contributions are made again,
    /// compiled in the background.
    ///
    /// # Errors
    ///
    /// None today: the refusal of its passes is said when they are declared.
    pub fn add_section_hook(&mut self, hook: Box<dyn SectionHook>) -> Result<HookId, RenderError> {
        let added = self.hooks.add(hook);
        self.views.ask();
        Ok(added)
    }

    /// Takes the passes of a hook out of every view.
    ///
    /// # Errors
    ///
    /// `render.unknown_hook`.
    pub fn remove_section_hook(&mut self, hook: HookId) -> Result<(), RenderError> {
        self.hooks.remove(hook)?;
        self.views.ask();
        Ok(())
    }

    /// The hooks in place.
    pub(crate) fn hooks(&self) -> &SectionHooks {
        &self.hooks
    }

    /// Notes the scenes there are. Whether what `holds_scene` reads of them changed.
    pub(crate) fn note_scenes(&mut self, scenes: impl Iterator<Item = SceneReport>) -> bool {
        note_scenes(&mut self.scenes, scenes)
    }

    /// Notes the meshes of the scenes. Whether more, or fewer, are on their way to the card.
    pub(crate) fn note_meshes<'m>(&mut self, meshes: impl Iterator<Item = &'m MeshReport>) -> bool {
        let before = coming(&self.meshes);
        self.meshes.clear();
        self.meshes.extend(meshes);
        coming(&self.meshes) != before
    }

    /// Notes the rest. Whether what `undrawn` reads of it changed.
    pub(crate) fn note_report(&mut self, report: ModuleReport) -> bool {
        let moved =
            self.report.missing() != report.missing() || self.report.outputs != report.outputs;
        self.report = report;
        moved
    }

    /// Notes the counts of a view, read at the instant and kept for the time `when` gives. Off the
    /// image. Whether it begins to leave meshlets out for want of room.
    pub(crate) fn note_view(&mut self, counts: ViewCounts, when: (Nanos, NanoDuration)) -> bool {
        self.counts.note(counts, when)
    }

    /// Keeps the counts of the views `open` says open.
    pub(crate) fn keep_views(&mut self, open: impl Fn(ViewOutputId) -> bool) {
        self.counts
            .0
            .retain(|images| images.front().is_some_and(|(_, held)| open(held.view)));
    }

    /// The scenes, by device and world.
    pub fn scenes(&self) -> &[SceneReport] {
        &self.scenes
    }

    /// The meshes of the scenes, in the order of their places.
    pub fn meshes(&self) -> &[MeshReport] {
        &self.meshes
    }

    /// The counts of the last image of each view that drew one.
    pub fn counts(&self) -> impl Iterator<Item = &ViewCounts> {
        self.counts.newest()
    }

    /// The counts of the last `images` images of each view, the newest first, as many as are kept.
    pub fn last_counts(&self, images: usize) -> impl Iterator<Item = &ViewCounts> {
        self.counts
            .0
            .iter()
            .flat_map(move |held| held.iter().take(images).map(|(_, counts)| counts))
    }

    /// Whether the scene of `world` holds `instances` at least and no mesh is on its way to the card:
    /// an image drawn from now on shows them. A mesh that failed is not waited for. `false` while no
    /// view shows that world.
    pub fn holds_scene(&self, world: TrackId, instances: usize) -> bool {
        let mut scenes = self.scenes.iter().filter(|scene| scene.world == world);
        scenes.any(|scene| scene.instances >= t3dd_base::saturated_u32(instances))
            && coming(&self.meshes) == 0
    }

    /// Why no view of `output` is drawn, when it is not a matter of time: the pipeline the card
    /// refused, by the name of its recipe, or the passes the graph refused, and the code; no code for
    /// a pipeline no package gave.
    pub fn undrawn(&self, output: RenderOutputId) -> Option<(&'static str, Option<ErrorCode>)> {
        self.report.missing().or_else(|| {
            let mut outputs = self.report.outputs.iter();
            let drawing = outputs.find(|held| held.output == output)?.drawing;
            match drawing {
                OutputDrawing::Refused(code) => Some(("render.view", Some(code))),
                _ => None,
            }
        })
    }

    /// Whether the aids given to the views of `output` are drawn (`RenderViews::set_helpers`): who lets
    /// a pointer take them asks it first.
    pub fn draws_helpers(&self, output: RenderOutputId) -> bool {
        let mut outputs = self.report.outputs.iter();
        outputs.any(|held| held.output == output && held.helpers)
    }

    /// What the module says of itself.
    pub(crate) fn report(&self) -> &ModuleReport {
        &self.report
    }
}

impl ModuleReport {
    /// The first pipeline that misses, when it is not a matter of time, and its refusal; without a
    /// code no package gave it.
    fn missing(&self) -> Option<(&'static str, Option<ErrorCode>)> {
        // The bytes of its package are read again, and the pipeline asked again then; a reading that
        // fails is said by `shader`.
        let read_again = ShaderError::NotPrepared.code();
        self.pipelines.iter().find_map(|(name, line)| match line {
            LineState::Absent => Some((*name, None)),
            LineState::Refused(code) if *code != read_again => Some((*name, Some(*code))),
            LineState::Refused(_)
            | LineState::Waiting
            | LineState::Asked(_)
            | LineState::Ready(_) => None,
        })
    }
}

/// The render of the world `world`; `None` when the module `render` is absent, off, or not
/// installed there. Its views are asked by [`RenderModule::views`].
pub fn render_views(world: &t3dd_ecs::World) -> Option<RenderViews> {
    world
        .resource::<RenderModule>()
        .ok()
        .map(|render| render.views().clone())
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU32;

    use t3dd_base::RawHandle;

    use super::*;

    /// Fixed (test): how long the counts are kept.
    const KEPT: NanoDuration = NanoDuration(10);

    /// The image `image` of a view, which left `meshlets_overflow` meshlets out.
    fn counted(image: u64, meshlets_overflow: u32) -> ViewCounts {
        ViewCounts {
            view: ViewOutputId::from_raw(RawHandle::new(0, NonZeroU32::MIN)),
            image,
            counts: CullCounts {
                meshlets_overflow,
                ..CullCounts::default()
            },
        }
    }

    /// The report of a scene of `instances` instances.
    fn scene(instances: u32) -> SceneReport {
        SceneReport {
            device: DeviceId(0),
            world: TrackId::MAIN,
            instances,
            waiting: 0,
            mesh_pending: 0,
            capacity: 0,
            spare_bytes: 0,
            meshes: 0,
            meshlets: 0,
            triangles: 0,
            visible_capacity: 0,
            changes_applied: 0,
            sent_bytes: 0,
            memory: SceneMemory::default(),
            geometry_bytes: 0,
            facts: SceneFacts::default(),
            counts: SceneCounts::default(),
            placements_lost: 0,
            republished: 0,
            publication_asked: 0,
            step_records_bytes: 0,
        }
    }

    /// A pipeline that misses is named, without a code when no package gives it; one whose package is
    /// read again is not said. Fault to see failing: a cause that passes said as a refusal.
    #[test]
    fn a_pipeline_that_misses_is_named() {
        let report = |line| ModuleReport {
            pipelines: vec![("render.a", LineState::Waiting), ("render.b", line)],
            ..ModuleReport::default()
        };
        assert_eq!(
            report(LineState::Absent).missing(),
            Some(("render.b", None))
        );
        let refused = |error: ShaderError| report(LineState::Refused(error.code())).missing();
        assert_eq!(
            refused(ShaderError::NoDevice),
            Some(("render.b", Some(ShaderError::NoDevice.code())))
        );
        assert_eq!(refused(ShaderError::NotPrepared), None);
    }

    /// What a scene holds is said when it changes, never at rest, and when the scene leaves. Fault to
    /// see failing: any other count said, a wake at each image.
    #[test]
    fn what_a_scene_holds_is_said_when_it_changes() {
        let mut kept = Vec::new();
        assert!(note_scenes(&mut kept, [scene(2)].into_iter()));
        assert!(note_scenes(&mut kept, [scene(3)].into_iter()));
        let sent = SceneReport {
            sent_bytes: 8,
            ..scene(3)
        };
        assert!(!note_scenes(&mut kept, [sent].into_iter()));
        let asked = SceneReport {
            publication_asked: 1,
            ..scene(3)
        };
        assert!(note_scenes(&mut kept, [asked].into_iter()));
        assert!(!note_scenes(&mut kept, [asked].into_iter()));
        assert!(note_scenes(&mut kept, core::iter::empty()));
        assert!(kept.is_empty());
    }

    /// A late reading of an old image never hides a newer one: it takes its place after it. Fault
    /// to see failing: the numbers of the images not compared.
    #[test]
    fn the_newest_counts_of_a_view_stay() {
        let mut book = CountsBook::default();
        for image in [4, 6, 5] {
            let _ = book.note(counted(image, 0), (Nanos(0), KEPT));
        }
        assert_eq!(book.newest().collect::<Vec<_>>(), [&counted(6, 0)]);
        let images: Vec<u64> = book.0[0].iter().map(|(_, held)| held.image).collect();
        assert_eq!(images, [6, 5, 4]);
    }

    /// The counts leave after the time of the setting, those of the last image never. Fault to see
    /// failing: the images kept without end.
    #[test]
    fn the_counts_kept_leave_after_their_time() {
        let mut book = CountsBook::default();
        for (image, now) in [(1, 0), (2, 5), (3, 12)] {
            let _ = book.note(counted(image, 0), (Nanos(now), KEPT));
        }
        assert_eq!(book.0[0].len(), 2);
        let _ = book.note(counted(4, 0), (Nanos(1_000), KEPT));
        assert_eq!(book.0[0].len(), 1);
        assert_eq!(
            book.newest().map(|held| held.image).collect::<Vec<_>>(),
            [4]
        );
    }

    /// The images of an output are counted from one point of service to the next, those of a graph that
    /// counts anew from its start; an output that made none adds nothing; they leave after their time.
    /// Faults to see failing: the counts since the opening given as those of an image; an output at
    /// rest noted at each point of service.
    #[test]
    fn the_images_are_counted_between_two_points_of_service() {
        let output = t3dd_render_graph::test_support::output_id(0);
        let totals = |images, recorded| ImageTotals {
            images,
            recorded,
            ..ImageTotals::default()
        };
        let mut book = StatsBook::default();
        for (now, counted) in [(1, totals(2, 20)), (2, totals(3, 21)), (3, totals(3, 21))] {
            book.note((output, counted, None), (Nanos(now), KEPT));
        }
        let did: Vec<_> = book.images.iter().map(|(_, held)| held.did).collect();
        assert_eq!(did, [totals(1, 1), totals(2, 20)]);
        book.note((output, totals(1, 9), None), (Nanos(100), KEPT));
        let did: Vec<_> = book.images.iter().map(|(_, held)| held.did).collect();
        assert_eq!(did, [totals(1, 9)]);
    }

    /// What the passes of an image send, and its loss, are counted after its plan: they go with it, not
    /// with the image that follows; a loss before any image waits for the first one. Faults to see
    /// failing: the bytes of an image given to the next one; a loss forgotten.
    #[test]
    fn what_an_image_counts_after_its_plan_goes_with_it() {
        let output = t3dd_render_graph::test_support::output_id(0);
        let mut book = StatsBook::default();
        let early = ImageTotals {
            lost: 1,
            ..ImageTotals::default()
        };
        let planned = ImageTotals {
            images: 1,
            changes: 4,
            ..early
        };
        let sent = ImageTotals {
            sent_bytes: 64,
            lost: 2,
            ..planned
        };
        let next = ImageTotals { images: 2, ..sent };
        for (now, counted) in (1..).zip([early, planned, sent, next]) {
            book.note((output, counted, None), (Nanos(now), KEPT));
        }
        let did: Vec<_> = book.images.iter().map(|(_, held)| held.did).collect();
        let alone = ImageTotals {
            images: 1,
            ..ImageTotals::default()
        };
        assert_eq!(did, [alone, sent]);
    }

    /// A list too short is said as it begins, once however many images last so, and again after one
    /// that had room. Fault to see failing: said at each image.
    #[test]
    fn an_overflow_is_said_once_as_it_begins() {
        let mut book = CountsBook::default();
        let said: Vec<bool> = [(1, 0), (2, 7), (3, 7), (4, 9), (5, 0), (6, 1)]
            .map(|(image, over)| book.note(counted(image, over), (Nanos(image), KEPT)))
            .into();
        assert_eq!(said, [false, true, false, false, false, true]);
    }
}
