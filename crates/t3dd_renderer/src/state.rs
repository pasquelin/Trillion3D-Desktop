//! The state of the module in the world: how another module asks views and adds passes, and what the
//! commands read, as the last point of service noted it. A command never waits for the head of an
//! image nor for the card.

use std::collections::VecDeque;

use t3dd_base::{ErrorCode, NanoDuration, Nanos, TrackId};
use t3dd_ecs::Resource;
use t3dd_gpu::DeviceId;
use t3dd_reflect::Reflect;
use t3dd_render_graph::RenderOutputId;

use crate::error::RenderError;
use crate::pipelines::LineState;
use crate::scene::delta::MeshKey;
use crate::scene::intake::DeviceScene;
use crate::scene::meshes::{MeshEntry, MeshState};
use crate::scene::model::{SceneCounts, SceneFacts, SceneMemory};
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
            step_records_bytes: u64::from(scene.room.records())
                * t3dd_base::saturated_u64(t3dd_frame::publish::TRANSFORM_RECORD_BYTES),
        }
    }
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
        while images.len() > 1
            && images
                .back()
                .is_some_and(|(read, _)| read.saturating_add(kept) < now)
        {
            images.pop_back();
        }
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
    /// The instances that name it.
    pub users: u32,
}

impl MeshReport {
    /// The report of the mesh at `mesh`.
    pub fn of(mesh: u32, entry: &MeshEntry) -> Self {
        Self {
            mesh,
            key: entry.key,
            state: entry.state,
            meshlets: entry.record.meshlet_count,
            triangles: entry.triangles,
            users: entry.users,
        }
    }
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
    /// The views it shows.
    pub views: u32,
    /// Where its passes stand.
    pub drawing: OutputDrawing,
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
    /// The meshes being built in the background, or waiting to be.
    pub(crate) meshes_building: u32,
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
        }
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

    /// Notes the scenes there are.
    pub(crate) fn note_scenes(&mut self, scenes: impl Iterator<Item = SceneReport>) {
        self.scenes.clear();
        self.scenes.extend(scenes);
    }

    /// Notes the meshes of the scenes.
    pub(crate) fn note_meshes<'m>(&mut self, meshes: impl Iterator<Item = &'m MeshReport>) {
        self.meshes.clear();
        self.meshes.extend(meshes);
    }

    /// Notes the rest.
    pub(crate) fn note_report(&mut self, report: ModuleReport) {
        self.report = report;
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

    /// What the module says of itself.
    pub(crate) fn report(&self) -> &ModuleReport {
        &self.report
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
