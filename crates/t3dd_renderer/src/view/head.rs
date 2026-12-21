//! What the head of an image writes for the views of its output: their size, their camera, their
//! light. The camera of a view is the placement its entity had at the last step the scene took, the
//! instant the instances are drawn at: both move together.

use std::sync::Arc;

use t3dd_ecs::EntityHandle;
use t3dd_frame::publish::TransformRecord;
use t3dd_gpu::EXTENT_AXES;
use t3dd_render_graph::OutputExtent;

use crate::shaders::generated::PlainLight;
use crate::view::camera::{Camera, CameraPlace, Projection};
use crate::view::desc::ViewExtent;
use crate::view::passes::ViewValues;

/// Where the cameras of a world are: found among the placements of each step by the consumer that
/// takes it, for the views of every output.
#[derive(Debug, Default)]
pub(crate) struct WatchedCameras {
    held: Vec<(EntityHandle, CameraPlace)>,
}

impl WatchedCameras {
    /// Takes the placements `records` of one lane, the last one of an entity winning. In the head of
    /// an image: one comparison per placement and camera.
    pub(crate) fn follow(&mut self, records: &[TransformRecord]) {
        for (entity, place) in &mut self.held {
            let index = entity.raw().index();
            if let Some(record) = records.iter().rev().find(|held| held.instance == index) {
                *place = CameraPlace::from(record);
            }
        }
    }

    /// Where the camera of `entity` was last.
    fn place(&self, entity: EntityHandle) -> Option<CameraPlace> {
        self.held
            .iter()
            .find(|(held, _)| *held == entity)
            .map(|(_, place)| *place)
    }

    /// Watches the cameras `next`: one watched already stays where the steps put it, another begins
    /// where it is told. Off the image.
    pub(crate) fn replace(&mut self, mut next: Vec<(EntityHandle, CameraPlace)>) {
        for (entity, place) in &mut next {
            if let Some(before) = self.place(*entity) {
                *place = before;
            }
        }
        self.held = next;
    }
}

/// One view, as the head of an image writes it.
#[derive(Clone, Debug)]
pub(crate) struct HeadView {
    /// The entity of its camera.
    pub(crate) entity: Option<EntityHandle>,
    /// Where it was last.
    pub(crate) place: CameraPlace,
    pub(crate) projection: Projection,
    pub(crate) layers: u32,
    pub(crate) size: ViewExtent,
    /// What its passes read.
    pub(crate) values: Arc<ViewValues>,
    pub(crate) extent: OutputExtent,
}

impl HeadView {
    /// Writes its values for an image of an output of `output` pixels.
    fn write(&self, output: [u32; EXTENT_AXES], light: &PlainLight) {
        let extent = match self.size {
            ViewExtent::Output => output,
            ViewExtent::Pixels(asked) => core::array::from_fn(|axis| asked[axis].min(output[axis])),
        };
        self.extent.write(extent);
        let camera = Camera {
            place: self.place,
            projection: self.projection,
            layers: self.layers,
        };
        self.values.write(&camera.block(extent), light);
    }
}

/// The views of one world on one output.
#[derive(Debug, Default)]
pub(crate) struct HeadViews {
    pub(crate) views: Vec<HeadView>,
    pub(crate) light: PlainLight,
}

impl HeadViews {
    /// Writes every view for an output of `output` pixels, its camera where `cameras` says, or where
    /// `late`, presented at the last moment, does. In the head of an image: nothing allocated.
    pub(crate) fn write(
        &mut self,
        cameras: Option<&WatchedCameras>,
        late: &[TransformRecord],
        output: [u32; EXTENT_AXES],
    ) {
        for view in &mut self.views {
            if let Some(entity) = view.entity {
                let index = entity.raw().index();
                if let Some(place) = cameras.and_then(|cameras| cameras.place(entity)) {
                    view.place = place;
                }
                if let Some(record) = late.iter().rev().find(|held| held.instance == index) {
                    view.place = CameraPlace::from(record);
                }
            }
            view.write(output, &self.light);
        }
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU32;

    use t3dd_base::RawHandle;
    use t3dd_math::{Quat, Vec3, WorldPosition};

    use super::*;
    use crate::shaders::generated::CameraBlock;

    fn entity(index: u32) -> EntityHandle {
        EntityHandle::from_raw(RawHandle::new(index, NonZeroU32::MIN))
    }

    fn record(index: u32, x: f64) -> TransformRecord {
        let position = WorldPosition::from_array([x, 0.0, 0.0]);
        TransformRecord::new(index, 0, position, Quat::IDENTITY, Vec3::ONE)
    }

    fn view(size: ViewExtent) -> HeadView {
        HeadView {
            entity: Some(entity(7)),
            place: origin(),
            projection: Projection::Orthographic {
                half_height_m: 1.0,
                depth_m: 10.0,
            },
            layers: 1,
            size,
            values: Arc::default(),
            extent: OutputExtent::new([1, 1], Arc::default()),
        }
    }

    fn camera(view: &HeadView) -> CameraBlock {
        bytemuck::cast(view.values.camera())
    }

    fn origin() -> CameraPlace {
        CameraPlace::new(WorldPosition::default(), Quat::IDENTITY)
    }

    /// A camera takes the last placement of its entity, and only its own; one presented late wins.
    /// Fault to see failing: the first placement of a lane kept.
    #[test]
    fn a_camera_follows_its_entity() {
        let mut cameras = WatchedCameras::default();
        cameras.replace(vec![(entity(7), origin())]);
        cameras.follow(&[record(7, 1.0), record(3, 9.0), record(7, 2.0)]);
        cameras.follow(&[record(4, 5.0)]);
        let mut head = HeadViews {
            views: vec![view(ViewExtent::Output)],
            light: PlainLight::default(),
        };
        head.write(Some(&cameras), &[], [200, 100]);
        assert_eq!(camera(&head.views[0]).position_high, [2.0, 0.0, 0.0]);
        assert_eq!(camera(&head.views[0]).half_width, 2.0);
        head.write(Some(&cameras), &[record(7, 4.0)], [200, 100]);
        assert_eq!(camera(&head.views[0]).position_high, [4.0, 0.0, 0.0]);
        // The scene held by another at this instant: the camera stays where it was.
        head.write(None, &[], [200, 100]);
        assert_eq!(camera(&head.views[0]).position_high, [4.0, 0.0, 0.0]);
    }

    /// A view never goes past its output, and the camera follows the shape of the view. Fault to see
    /// failing: the shape of the output given to the camera.
    #[test]
    fn a_view_stays_within_its_output() {
        let view = view(ViewExtent::Pixels([50, 400]));
        view.write([200, 100], &PlainLight::default());
        assert_eq!(view.extent.read(), [50, 100]);
        assert_eq!(camera(&view).half_width, 0.5);
    }

    /// A camera watched already keeps where the steps put it; another begins where it is told. Fault
    /// to see failing: the place told given to every camera.
    #[test]
    fn a_camera_watched_again_keeps_its_place() {
        let mut cameras = WatchedCameras::default();
        cameras.replace(vec![(entity(7), origin())]);
        cameras.follow(&[record(7, 3.0)]);
        cameras.replace(vec![(entity(8), origin()), (entity(7), origin())]);
        let place = |index| cameras.place(entity(index)).map(|held| held.position_high);
        assert_eq!(place(7), Some([3.0, 0.0, 0.0]));
        assert_eq!(place(8), Some([0.0; 3]));
        assert_eq!(place(9), None);
    }
}
