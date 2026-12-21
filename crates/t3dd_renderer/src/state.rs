//! What the commands of the render read: the scene of each device and the counts of each view, as
//! the last point of service noted them. A command never waits for the head of an image nor for
//! the card.

use t3dd_ecs::Resource;
use t3dd_reflect::Reflect;

use crate::scene::intake::DeviceScene;
use crate::scene::model::{SceneCounts, SceneFacts, SceneMemory};
use crate::shaders::generated::CullCounts;

/// The scene of a device, as last noted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SceneReport {
    /// The device, by its group.
    pub device: u32,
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
    /// The bytes, by array.
    pub memory: SceneMemory,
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
    /// The report of `scene`, on `device`.
    pub fn of(device: u32, scene: &DeviceScene) -> Self {
        let model = &scene.model;
        Self {
            device,
            instances: model.instances(),
            waiting: model.waiting(),
            mesh_pending: model.mesh_pending(),
            capacity: model.capacity(),
            meshes: model.meshes().len(),
            meshlets: model
                .meshes()
                .iter()
                .map(|(_, entry)| u64::from(entry.record.meshlet_count))
                .sum(),
            memory: model.memory(),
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
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ViewReport {
    /// The view, by its identifier.
    pub view: String,
    /// The image the counts are of.
    pub image: u64,
    /// The counts.
    pub counts: CullCounts,
}

/// The state the commands of the render read.
#[derive(Debug, Default, Reflect, Resource)]
#[reflect(name = "render.state")]
pub struct RenderState {
    #[reflect(skip)]
    scenes: Vec<SceneReport>,
    #[reflect(skip)]
    views: Vec<ViewReport>,
}

impl RenderState {
    /// Notes `report` in the place of that of its device. Off the image.
    pub fn note_scene(&mut self, report: SceneReport) {
        match self
            .scenes
            .iter_mut()
            .find(|held| held.device == report.device)
        {
            Some(held) => *held = report,
            None => self.scenes.push(report),
        }
    }

    /// Notes `counts`, those of the image `image` of `view`. Off the image; an older image never
    /// replaces a newer one.
    pub fn note_view(&mut self, view: &str, image: u64, counts: CullCounts) {
        match self.views.iter_mut().find(|held| held.view == view) {
            Some(held) if held.image <= image => {
                held.image = image;
                held.counts = counts;
            }
            Some(_) => {}
            None => self.views.push(ViewReport {
                view: view.to_owned(),
                image,
                counts,
            }),
        }
    }

    /// Forgets a view closed.
    pub fn forget_view(&mut self, view: &str) {
        self.views.retain(|held| held.view != view);
    }

    /// The scenes, by device.
    pub fn scenes(&self) -> &[SceneReport] {
        &self.scenes
    }

    /// The views that have counts.
    pub fn views(&self) -> &[ViewReport] {
        &self.views
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A late reading of an old image never hides a newer one. Fault to see failing: the numbers of
    /// the images not compared.
    #[test]
    fn the_newest_counts_of_a_view_stay() {
        let kept = |instances_kept| CullCounts {
            instances_kept,
            ..CullCounts::default()
        };
        let mut state = RenderState::default();
        state.note_view("0v1", 4, kept(4));
        state.note_view("0v1", 6, kept(6));
        state.note_view("0v1", 5, kept(5));
        let [view] = state.views() else {
            panic!("one view");
        };
        assert_eq!((view.image, view.counts.instances_kept), (6, 6));
        state.forget_view("0v1");
        assert!(state.views().is_empty());
    }
}
