//! The intake of a scene: the consumer of the slots of the frame loop, one per device, called in
//! the head of each image (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/003-architecture.md`
//! §3.5, R2.7, R2.11 to R2.14). It applies the steps it was not given yet to the model of the
//! scene, plans the copy of their placements, and keeps the packages until their image is made.
//! It waits for nothing and allocates nothing.

use core::num::{NonZeroU32, NonZeroUsize};
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use t3dd_base::{FrameIndex, ModuleName, NameKey, TrackId};
use t3dd_collections::BoundedQueue;
use t3dd_frame::publish::{
    ChannelRanks, ConsumerKey, ConsumerReserve, ConsumerTracks, ConsumerWants, PublishChannel,
    SlotConsumer, SlotFeed, TransformRecord,
};
use t3dd_frame::track::FrameError;

use crate::scene::model::SceneModel;
use crate::scene::step_records::{StepPlan, StepRoom};
use crate::shaders::generated::DrawDelta;

/// Fixed (structure): the images whose packages the intake holds: the one being made, and the one
/// before, whose copy is over at the next call (R2.13).
const IMAGES_HELD: NonZeroU32 = NonZeroU32::MIN.saturating_add(1);

/// The two channels the extraction writes.
#[derive(Clone, Copy)]
pub struct SceneChannels {
    /// The changes.
    pub deltas: PublishChannel<DrawDelta>,
    /// The placements of the instances added.
    pub added: PublishChannel<TransformRecord>,
}

/// The scene of a device and the plan of the image being made.
#[derive(Debug)]
pub struct DeviceScene {
    /// The model of the scene.
    pub model: SceneModel,
    /// The copies of the placements of this image.
    pub plan: StepPlan,
    /// The room of those copies.
    pub room: StepRoom,
    /// `render.scene.upload_unit_slots`.
    pub upload_unit: u32,
}

/// The scene of a device, handed from one owner to the next without waiting: the head of an image,
/// then its passes, then the point of service, never together on one device. A queue of one place
/// holds it between two.
#[derive(Debug)]
pub struct SceneCell {
    place: BoundedQueue<Box<DeviceScene>>,
    missed: AtomicU64,
}

impl SceneCell {
    /// The cell that holds `scene`. Off the image.
    pub fn new(scene: DeviceScene) -> Self {
        let place = BoundedQueue::new(NonZeroUsize::MIN);
        // A queue of one place, just made, has it free.
        let _ = place.push(Box::new(scene));
        Self {
            place,
            missed: AtomicU64::new(0),
        }
    }

    /// Lends the scene to `work`. `None`, counted, when another holds it: a fault of the order of
    /// the nodes, repaired by a complete publication.
    pub fn with<R>(&self, work: impl FnOnce(&mut DeviceScene) -> R) -> Option<R> {
        let Some(mut scene) = self.place.pop() else {
            // Relaxed: a count alone.
            self.missed.fetch_add(1, Ordering::Relaxed);
            return None;
        };
        let done = work(&mut scene);
        let _ = self.place.push(scene);
        Some(done)
    }

    /// The times the scene was not there, since the last call.
    pub fn take_missed(&self) -> u64 {
        self.missed.swap(0, Ordering::Relaxed)
    }
}

/// The consumer of a device.
pub struct SceneIntake {
    wants: ConsumerWants,
    reserve: ConsumerReserve,
    channels: SceneChannels,
    scene: Arc<SceneCell>,
    /// The last image whose packages may be given back.
    made: Option<FrameIndex>,
}

impl SceneIntake {
    /// The consumer of `track` for the scene of the device `key` names, which takes at most
    /// `slots_per_image` slots at an image. Off the image.
    ///
    /// # Errors
    ///
    /// What the reserve of a consumer refuses.
    pub fn new(
        key: NameKey,
        module: ModuleName,
        track: TrackId,
        slots_per_image: NonZeroU32,
        channels: SceneChannels,
        scene: Arc<SceneCell>,
    ) -> Result<Self, FrameError> {
        let mut ranks = ChannelRanks::new();
        // Two channels of one module: far under the room of the list.
        let _ = ranks.push(channels.deltas);
        let _ = ranks.push(channels.added);
        let wants = ConsumerWants {
            key: ConsumerKey(key),
            module,
            tracks: ConsumerTracks::One(track),
            placements: true,
            channels: ranks,
        };
        let mut reserve = ConsumerReserve::new(&wants, IMAGES_HELD, slots_per_image)?;
        reserve.add_channel(channels.deltas)?;
        reserve.add_channel(channels.added)?;
        Ok(Self {
            wants,
            reserve,
            channels,
            scene,
            made: None,
        })
    }
}

impl SlotConsumer for SceneIntake {
    fn wants(&self) -> &ConsumerWants {
        &self.wants
    }

    fn reserve(&mut self) -> &mut ConsumerReserve {
        &mut self.reserve
    }

    fn receive(&mut self, feed: &SlotFeed<'_>) {
        let _zone = t3dd_profiling::cpu_zone!("render.scene.intake");
        if let Some(made) = self.made.replace(feed.image) {
            self.reserve.release_through(made);
        }
        let channels = self.channels;
        self.scene.with(|scene| scene.take(feed, &channels));
    }
}

impl DeviceScene {
    /// Applies the steps of `feed` not applied yet, in their order, and plans their copies.
    fn take(&mut self, feed: &SlotFeed<'_>, channels: &SceneChannels) {
        self.model.begin_image(feed.image.0);
        self.plan.clear();
        let mut rank = 0;
        for slot in feed.taken() {
            if slot.already_taken() {
                continue;
            }
            for step in slot.steps() {
                if !self.model.begin_step(step.clock.tick.0, step.complete) {
                    continue;
                }
                let deltas = slot.channel(channels.deltas, step);
                for lane in deltas.head {
                    self.model.take_head(lane);
                }
                for lane in deltas.blocks {
                    self.model.take_rows(lane);
                }
                let placements = slot.placements(step);
                for lane in placements {
                    self.model.note_placements(lane);
                }
                self.model.end_step();
                let added = slot.channel(channels.added, step);
                let lanes = placements.iter().chain(added.blocks).map(|lane| lane.len());
                self.plan
                    .add_step(rank, lanes, self.upload_unit, self.room.records());
                rank += 1;
            }
        }
        self.room.note(&self.plan);
    }
}
