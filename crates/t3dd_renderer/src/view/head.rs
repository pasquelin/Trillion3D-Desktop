//! What the head of an image writes for the views of its output: their size, their camera, their
//! light. The camera of a view is the placement its entity had at the last step the scene took, the
//! instant the instances are drawn at: both move together. A camera held by hand is where the hand
//! put it last.

use std::sync::Arc;

use t3dd_collections::RingReader;
use t3dd_ecs::EntityHandle;
use t3dd_frame::publish::{TransformRecord, flags};
use t3dd_gpu::EXTENT_AXES;
use t3dd_present::OutputShared;
use t3dd_render_graph::{ImageEnd, OutputExtent};

use crate::helpers::card::HelperCard;
use crate::shaders::generated::PlainLight;
use crate::view::camera::{Camera, CameraPlace, Projection};
use crate::view::desc::ViewExtent;
use crate::view::held::newest;
use crate::view::passes::ViewValues;

/// Where the cameras of a world are: found among the placements of each step by the consumer that
/// takes it, for the views of every output.
#[derive(Debug, Default)]
pub(crate) struct WatchedCameras {
    held: Vec<WatchedCamera>,
}

/// A camera watched.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WatchedCamera {
    pub(crate) entity: EntityHandle,
    /// Where it was last.
    pub(crate) place: CameraPlace,
    /// Whether its entity is there: gone, or without a placement, its index may name another one,
    /// and the view stays where it was.
    pub(crate) there: bool,
}

impl WatchedCameras {
    /// Takes the placements `records` of one lane, the last one of an entity winning. In the head of
    /// an image: one comparison per placement and camera.
    pub(crate) fn follow(&mut self, records: &[TransformRecord]) {
        for camera in &mut self.held {
            let index = camera.entity.raw().index();
            for record in records.iter().filter(|held| held.instance == index) {
                if record.flags & flags::VANISHED != 0 {
                    camera.there = false;
                }
                if camera.there {
                    camera.place = CameraPlace::from(record);
                }
            }
        }
    }

    /// The camera of `entity`.
    fn of(&self, entity: EntityHandle) -> Option<&WatchedCamera> {
        self.held.iter().find(|held| held.entity == entity)
    }

    /// Watches the cameras `next`, each as the world has it: one watched already stays where the steps
    /// put it, another begins where it is told. Whether one came back, for an image to show it. Off
    /// the image.
    pub(crate) fn replace(&mut self, next: impl Iterator<Item = WatchedCamera>) -> bool {
        let mut came_back = false;
        let next = next
            .map(|told| match self.of(told.entity).copied() {
                Some(before) if before.there || !told.there => WatchedCamera {
                    // Gone from the world: the notice of its end may have been missed.
                    there: told.there,
                    ..before
                },
                before => {
                    came_back |= before.is_some();
                    told
                }
            })
            .collect();
        self.held = next;
        came_back
    }
}

/// One view, as the head of an image writes it.
#[derive(Clone, Debug)]
pub(crate) struct HeadView {
    /// The entity of its camera.
    pub(crate) entity: Option<EntityHandle>,
    /// The hand its camera is in.
    pub(crate) held: Option<RingReader<CameraPlace>>,
    /// Where it was last.
    pub(crate) place: CameraPlace,
    pub(crate) projection: Projection,
    pub(crate) layers: u32,
    pub(crate) size: ViewExtent,
    /// What its passes read.
    pub(crate) values: Arc<ViewValues>,
    pub(crate) extent: OutputExtent,
    /// Its aids; none while there is none to draw.
    pub(crate) helpers: Option<Arc<HelperCard>>,
    /// The window that shows it: an interface painted there gives the place of the view, and its
    /// size with it, image by image.
    pub(crate) window: Option<Arc<OutputShared>>,
}

impl HeadView {
    /// Writes its values for an image of an output of `output` pixels.
    fn write(&self, output: [u32; EXTENT_AXES], light: &PlainLight) {
        let placed = self.window.as_ref().and_then(|window| window.view_area());
        let placed = placed.filter(|area| !area.is_empty());
        let size = placed.map_or(self.size, |area| ViewExtent::Pixels([area.w, area.h]));
        let extent = size.within(output);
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
            if let Some(place) = view.held.as_ref().and_then(newest) {
                view.place = place;
            }
            if let Some(entity) = view.entity {
                let index = entity.raw().index();
                let camera = cameras.and_then(|cameras| cameras.of(entity));
                if let Some(camera) = camera {
                    view.place = camera.place;
                }
                let is_its_own = |held: &&TransformRecord| {
                    held.instance == index && held.flags & flags::VANISHED == 0
                };
                if camera.is_none_or(|camera| camera.there)
                    && let Some(record) = late.iter().rev().find(is_its_own)
                {
                    view.place = CameraPlace::from(record);
                }
            }
            view.write(output, &self.light);
        }
    }

    /// Writes the aids of every view, the image before having ended as `last`. In the head of an
    /// image: nothing allocated.
    pub(crate) fn write_helpers(&self, last: ImageEnd) {
        for card in self.views.iter().filter_map(|view| view.helpers.as_ref()) {
            card.write(last);
        }
    }
}

#[cfg(test)]
mod tests {
    use core::num::{NonZeroU32, NonZeroUsize};

    use t3dd_base::RawHandle;
    use t3dd_collections::SequencedRing;
    use t3dd_math::{Quat, Vec3, WorldPosition};
    use t3dd_present::Area;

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
            held: None,
            place: origin(),
            projection: Projection::Orthographic {
                half_height_m: 1.0,
                depth_m: 10.0,
            },
            layers: 1,
            size,
            values: Arc::default(),
            extent: OutputExtent::new([1, 1], Arc::default()),
            helpers: None,
            window: None,
        }
    }

    fn camera(view: &HeadView) -> CameraBlock {
        bytemuck::cast(view.values.camera())
    }

    /// The camera `index` as the world has it.
    fn told(index: u32, place: Option<CameraPlace>) -> WatchedCamera {
        WatchedCamera {
            entity: entity(index),
            place: place.unwrap_or_default(),
            there: place.is_some(),
        }
    }

    fn origin() -> CameraPlace {
        CameraPlace::new(WorldPosition::default(), Quat::IDENTITY)
    }

    /// A camera takes the last placement of its entity, and only its own; one presented late wins.
    /// Fault to see failing: the first placement of a lane kept.
    #[test]
    fn a_camera_follows_its_entity() {
        let mut cameras = WatchedCameras::default();
        cameras.replace([told(7, Some(origin()))].into_iter());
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

    /// Under a painted interface, a view is drawn at the size of its place in that very image, not at
    /// the one it was last asked: the two never differ while its pane is resized. Fault to see
    /// failing: the size asked drawn, an old strip left along the edge of a pane made larger.
    #[test]
    fn a_view_under_an_interface_is_drawn_at_its_place() {
        let id = t3dd_platform::WindowId::from_raw(RawHandle::new(0, NonZeroU32::MIN));
        let window = Arc::new(OutputShared::new(id));
        let mut under = view(ViewExtent::Pixels([30, 20]));
        under.window = Some(Arc::clone(&window));
        let mut head = HeadViews {
            views: vec![under],
            light: PlainLight::default(),
        };
        head.write(None, &[], [200, 100]);
        assert_eq!(head.views[0].extent.read(), [30, 20], "no place yet");
        t3dd_present::test_support::place_view(&window, Area::new(5, 6, 80, 40));
        head.write(None, &[], [200, 100]);
        assert_eq!(head.views[0].extent.read(), [80, 40]);
        assert_eq!(camera(&head.views[0]).half_width, 2.0);
    }

    /// A camera in the hand is where the hand put it last, before any step, and stays where it was
    /// until it is put somewhere. Fault to see failing: the oldest place kept.
    #[test]
    fn a_camera_in_the_hand_is_where_it_was_put_last() {
        let mut hand = SequencedRing::new(NonZeroUsize::MIN.saturating_add(1));
        let mut held = view(ViewExtent::Output);
        held.entity = None;
        held.held = Some(hand.reader());
        let mut head = HeadViews {
            views: vec![held],
            light: PlainLight::default(),
        };
        head.write(None, &[], [200, 100]);
        assert_eq!(camera(&head.views[0]).position_high, [0.0; 3]);
        for x in [1.0, 2.0, 3.0] {
            let _ = hand.push(CameraPlace::from(&record(0, x)));
        }
        head.write(None, &[], [200, 100]);
        assert_eq!(camera(&head.views[0]).position_high, [3.0, 0.0, 0.0]);
    }

    /// The entity of a camera destroyed: the view stays where it was, whoever takes its index, until
    /// the world has the camera again. Fault to see failing: the notice of the end read as a
    /// placement, at the origin.
    #[test]
    fn a_camera_gone_leaves_its_view_in_place() {
        let mut cameras = WatchedCameras::default();
        cameras.replace([told(7, Some(origin()))].into_iter());
        let gone = TransformRecord::new(
            7,
            flags::VANISHED,
            WorldPosition::default(),
            Quat::IDENTITY,
            Vec3::ZERO,
        );
        cameras.follow(&[record(7, 2.0), gone, record(7, 8.0)]);
        cameras.follow(&[record(7, 9.0)]);
        let mut head = HeadViews {
            views: vec![view(ViewExtent::Output)],
            light: PlainLight::default(),
        };
        head.write(Some(&cameras), &[record(7, 5.0)], [200, 100]);
        assert_eq!(camera(&head.views[0]).position_high, [2.0, 0.0, 0.0]);
        assert!(!cameras.replace([told(7, None)].into_iter()));
        cameras.follow(&[record(7, 9.0)]);
        head.write(Some(&cameras), &[], [200, 100]);
        assert_eq!(camera(&head.views[0]).position_high, [2.0, 0.0, 0.0]);
        let back = CameraPlace::from(&record(7, 3.0));
        assert!(cameras.replace([told(7, Some(back))].into_iter()));
        cameras.follow(&[record(7, 4.0)]);
        head.write(Some(&cameras), &[], [200, 100]);
        assert_eq!(camera(&head.views[0]).position_high, [4.0, 0.0, 0.0]);
    }

    /// The notice of the end of a camera missed: the world, which has it no more, is enough for its
    /// view to stay where it was. Fault to see failing: the camera watched as before.
    #[test]
    fn a_camera_gone_without_notice_follows_nobody() {
        let mut cameras = WatchedCameras::default();
        cameras.replace([told(7, Some(origin()))].into_iter());
        cameras.follow(&[record(7, 2.0)]);
        assert!(!cameras.replace([told(7, None)].into_iter()));
        cameras.follow(&[record(7, 9.0)]);
        let place = cameras.of(entity(7)).map(|held| held.place.position_high);
        assert_eq!(place, Some([2.0, 0.0, 0.0]));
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
        cameras.replace([told(7, Some(origin()))].into_iter());
        cameras.follow(&[record(7, 3.0)]);
        let next = [8, 7].map(|index| told(index, Some(origin())));
        assert!(!cameras.replace(next.into_iter()));
        let place = |index| {
            cameras
                .of(entity(index))
                .map(|held| held.place.position_high)
        };
        assert_eq!(place(7), Some([3.0, 0.0, 0.0]));
        assert_eq!(place(8), Some([0.0; 3]));
        assert_eq!(place(9), None);
    }
}
