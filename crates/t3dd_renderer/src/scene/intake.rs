//! The intake of a scene: the consumer of the slots of the frame loop, one per output that shows
//! the scene, called in the head of its images
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/003-architecture.md`
//! §3.5, R2.7, R2.11 to R2.20). It applies the steps the scene was not given yet to its model,
//! copies their placements in the lot of the image, and gives the packages back at the next call.
//! It waits for nothing and allocates nothing.
//!
//! An image lost loses nothing: what it carried stays in the lot, in the model and in the arrays
//! until an image that left carried it.

use core::num::NonZeroU32;
use std::sync::Arc;

use t3dd_base::{ErrorCode, FrameIndex, ModuleName, NameKey, TrackId};
use t3dd_frame::publish::{
    ChannelRanks, ConsumerKey, ConsumerReserve, ConsumerTracks, ConsumerWants, PublishChannel,
    SlotConsumer, SlotFeed, TransformRecord,
};
use t3dd_frame::track::FrameError;
use t3dd_geometry::BuiltMesh;
use t3dd_gpu::GpuDevice;
use t3dd_render_graph::OutputOutcome;

use crate::scene::at;
use crate::scene::card::CardScene;
use crate::scene::lent::Lent;
use crate::scene::lot::{ImageLot, SceneLink};
use crate::scene::meshes::MeshWork;
use crate::scene::model::{SceneModel, SceneSetup, Served};
use crate::scene::step_records::StepRoom;
use crate::shaders::generated::DrawDelta;

/// Fixed (structure): the images whose packages the intake holds: the one being made, and the one
/// before, whose copy is over at the next call (R2.13).
const IMAGES_HELD: NonZeroU32 = NonZeroU32::MIN.saturating_add(1);
/// Fixed (structure): the units a lot has besides those full of records: the last ones of the steps
/// it holds. A lot kept past them counts records lost, and the scene is published again.
const PARTIAL_UNITS: u32 = 256;

/// The two channels the extraction writes.
#[derive(Clone, Copy)]
pub struct SceneChannels {
    /// The changes.
    pub deltas: PublishChannel<DrawDelta>,
    /// The placements of the instances added.
    pub added: PublishChannel<TransformRecord>,
}

/// One world shown on one device: the model the processor keeps, and the arrays of the card.
#[derive(Debug)]
pub struct DeviceScene {
    /// The model of the scene.
    pub model: SceneModel,
    /// Its arrays.
    pub card: CardScene,
    /// The room of the records of an image.
    pub room: StepRoom,
    /// `render.scene.upload_unit_slots`.
    upload_unit: u32,
    /// `render.scene.headroom_permille`.
    headroom_permille: u32,
    /// `render.scene.waiting_capacity`.
    waiting_capacity: u32,
    /// How the last image that carried the scene ended.
    maker: Option<OutputOutcome>,
    /// The first image whose content the card may not have; `None` when it has everything.
    carried_from: Option<u64>,
    /// Whether steps were left out, the card having no array yet: they are published again.
    left_out: bool,
}

/// What a point of service did of a scene, for the module to follow.
#[derive(Debug, Default)]
pub struct SceneServed {
    /// What the model did.
    pub model: Served,
    /// The meshes to build in the background.
    pub wanted: Vec<MeshWork>,
    /// The meshes the card has now.
    pub ready: Vec<u32>,
    /// Whether the consumers ask a complete publication.
    pub republish: bool,
    /// Whether to say that the budget refuses a growth, for the first time.
    pub over_budget: bool,
    /// Whether an image is needed for the card to have what waits.
    pub wants_image: bool,
    /// Whether something waits for a later point of service.
    pub again: bool,
}

impl DeviceScene {
    /// A scene the card holds nothing of yet.
    pub fn new(setup: SceneSetup, card: CardScene, upload_unit: u32) -> Self {
        Self {
            model: SceneModel::new(setup),
            card,
            room: StepRoom::default(),
            upload_unit: upload_unit.max(1),
            headroom_permille: setup.headroom_permille,
            waiting_capacity: setup.waiting_capacity,
            maker: None,
            carried_from: None,
            left_out: false,
        }
    }

    /// `render.scene.upload_unit_slots`.
    pub fn upload_unit(&self) -> u32 {
        self.upload_unit
    }

    /// Takes a new value of `render.scene.upload_unit_slots`: the units of the next steps.
    pub fn set_upload_unit(&mut self, records: u32) {
        self.upload_unit = records.max(1);
    }

    /// Reads how the image that carried `lot` ended. One that left with everything: the card has
    /// it. One lost, in the head of the next image: its arrays are written again, the rest stays.
    /// Elsewhere than in a head, an image that did not leave may be under way: nothing changes.
    fn settle(&mut self, lot: &mut ImageLot, link: &SceneLink, in_head: bool) {
        if self.carried_from.is_none() {
            return;
        }
        let over = link.applied(lot.serial);
        let left = self
            .maker
            .as_ref()
            .is_some_and(|maker| maker.last().lost.is_none());
        let arrived = over.is_some() && left;
        if !arrived && !in_head {
            return;
        }
        self.card.settle(arrived, &self.model);
        let refused = link.take_refused();
        if !arrived {
            return;
        }
        // The arrays the steps were written through must be there whole: an entity whose place had
        // not arrived would have lost its placement. The same steps applied again change nothing.
        let whole = [self.card.current(), self.card.declared()]
            .into_iter()
            .flatten()
            .filter(|held| Some(held.serial) == over)
            .all(|held| !held.waits());
        if !whole {
            return;
        }
        self.room.note(u64::from(refused), lot.plan.wanted());
        self.model.sent();
        lot.clear();
        self.carried_from = None;
    }

    /// Applies the steps of `feed` not applied yet, in their order, and fills the lot of the image.
    fn take(
        &mut self,
        lot: &mut ImageLot,
        link: &SceneLink,
        feed: &SlotFeed<'_>,
        channels: &SceneChannels,
    ) {
        lot.serial = lot.serial.wrapping_add(1);
        let named = self.card.current().map(|current| current.serial);
        if let Some(serial) = named.filter(|_| self.model.capacity() > 0) {
            lot.generation = serial;
            self.model.begin_image(feed.image.0);
            let lost = lot.plan.lost();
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
                    let lanes = placements.iter().chain(added.blocks).map(|lane| &**lane);
                    lot.add_step(lanes, self.upload_unit);
                }
            }
            self.room.note(lot.plan.lost() - lost, lot.plan.wanted());
            if self.model.has_changes() {
                self.card.write_changes(&self.model);
            }
            lot.moves.clear();
            lot.moves.extend(self.model.moves_to_send());
            link.reach.write(self.model.reached());
        } else {
            self.left_out = true;
        }
        let changed = self.model.has_changes();
        let uploads =
            (changed || link.uploads() || self.carried_from.is_some()) && self.card.waits();
        link.set_uploads(uploads);
        if (uploads || changed || lot.has_work()) && self.carried_from.is_none() {
            self.carried_from = Some(feed.image.0);
        }
    }

    /// The build of the mesh `work` ended. Off the image.
    pub fn built(&mut self, work: &MeshWork, end: Result<BuiltMesh, ErrorCode>) {
        let asked = self.model.meshes().get(work.mesh);
        if !asked.is_some_and(|entry| entry.is_built_from(work)) {
            // The mesh left, or its name was given another shape, whose build follows.
            return;
        }
        match end {
            Ok(built) => self.card.add_mesh(work.mesh, Arc::new(built)),
            Err(code) => {
                self.model.meshes_mut().built(work.mesh, Err(code));
            }
        }
    }

    /// The point of service, the card done with the images up to `done`. Off the image: the only
    /// place that allocates.
    pub fn serve(&mut self, device: &GpuDevice, link: &SceneLink, done: u64) -> SceneServed {
        let mut served = SceneServed::default();
        // A lot read by a pass at this instant is settled at a later point of service.
        let settled = link.lots.change(|lot| self.settle(lot, link, false));
        served.again |= settled.is_none();
        // What an image lost read is read again by the one that carries it: nothing it names is
        // given to another before.
        let image = self.model.image();
        let done = self
            .carried_from
            .map_or(done, |first| done.min(first.saturating_sub(1)));
        let model = &mut self.model;
        self.card.take_ready(image, &mut |mesh, record| {
            if model.meshes_mut().built(mesh, Ok(record)) {
                served.ready.push(mesh);
            }
        });
        let card = &mut self.card;
        model
            .meshes_mut()
            .retire_idle(image, |mesh, _| card.drop_mesh(mesh, image));
        model
            .meshes_mut()
            .take_wanted(|work| served.wanted.push(work));
        for work in &served.wanted {
            card.forget_unready(work.mesh, image);
        }
        served.again |= card.serve(device, done, model);
        served.model = model.serve(done, &mut |room| card.growth(room));
        let least = self.upload_unit.max(model.room().slots);
        let refused = card.refused().is_some();
        let repair = self
            .room
            .serve(least, self.headroom_permille, &mut |_| !refused);
        served.over_budget = served.model.over_budget || repair.over_budget;
        served.republish = served.model.republish || repair.republish;
        if model.capacity() > 0 {
            served.republish |= core::mem::take(&mut self.left_out);
        }
        let records = self.room.records();
        let units = records.div_ceil(self.upload_unit) + PARTIAL_UNITS;
        let moves = at(model.room().slots).saturating_add(at(self.waiting_capacity));
        let made = link
            .lots
            .change(|lot| lot.reserve(records, at(units), moves));
        served.again |= made.is_none();
        if card.waits() {
            link.set_uploads(true);
            served.wants_image = true;
        }
        served.wants_image |= model.has_changes();
        served
    }

    /// Notes that steps were never taken: they are published again.
    pub fn note_left_out(&mut self) {
        self.left_out = true;
    }
}

/// A scene as its outputs share it: what one owner at a time changes, and what the passes read.
#[derive(Debug)]
pub struct SharedScene {
    /// The scene: the head of an image, then the point of service.
    pub scene: Lent<DeviceScene>,
    /// What the head gives the passes.
    pub link: Arc<SceneLink>,
}

/// The consumer of a scene for one output.
pub struct SceneIntake {
    wants: ConsumerWants,
    reserve: ConsumerReserve,
    channels: SceneChannels,
    shared: Arc<SharedScene>,
    /// How the images of its output end.
    outcome: OutputOutcome,
    /// The last image whose packages may be given back.
    made: Option<FrameIndex>,
}

/// What a consumer is made for.
#[derive(Clone, Copy, Debug)]
pub struct IntakeSetup {
    /// The key all the consumers of one scene share: a step goes to the first that asks it.
    pub key: NameKey,
    /// The module.
    pub module: ModuleName,
    /// The world shown.
    pub track: TrackId,
    /// The most slots of an image.
    pub slots_per_image: NonZeroU32,
}

impl SceneIntake {
    /// The consumer of `setup` for `shared`, on the output whose images end as `outcome` says. Off
    /// the image.
    ///
    /// # Errors
    ///
    /// What the reserve of a consumer refuses.
    pub fn new(
        setup: &IntakeSetup,
        channels: SceneChannels,
        shared: Arc<SharedScene>,
        outcome: OutputOutcome,
    ) -> Result<Self, FrameError> {
        let mut ranks = ChannelRanks::new();
        // Two channels of one module: far under the room of the list.
        let _ = ranks.push(channels.deltas);
        let _ = ranks.push(channels.added);
        let wants = ConsumerWants {
            key: ConsumerKey(setup.key),
            module: setup.module,
            tracks: ConsumerTracks::One(setup.track),
            placements: true,
            channels: ranks,
        };
        let mut reserve = ConsumerReserve::new(&wants, IMAGES_HELD, setup.slots_per_image)?;
        reserve.add_channel(channels.deltas)?;
        reserve.add_channel(channels.added)?;
        Ok(Self {
            wants,
            reserve,
            channels,
            shared,
            outcome,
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
        // The lot holds a copy of every record: the packages may leave, their image lost or not.
        if let Some(made) = self.made.replace(feed.image) {
            self.reserve.release_through(made);
        }
        let link = &*self.shared.link;
        let channels = &self.channels;
        let outcome = &self.outcome;
        self.shared.scene.with(|scene| {
            let taken = link.lots.change(|lot| {
                scene.settle(lot, link, true);
                scene.maker = Some(outcome.clone());
                scene.take(lot, link, feed, channels);
            });
            if taken.is_none() {
                scene.left_out = true;
            }
        });
    }
}
