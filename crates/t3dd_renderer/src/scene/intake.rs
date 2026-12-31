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
use core::ops::Deref;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use t3dd_base::{ErrorCode, FrameIndex, ModuleName, NameKey, Nanos, TrackId};
use t3dd_frame::publish::{
    ChannelRanks, ConsumerKey, ConsumerReserve, ConsumerTracks, ConsumerWants, PublishChannel,
    SlotConsumer, SlotFeed, TransformRecord,
};
use t3dd_frame::track::FrameError;
use t3dd_geometry::BuiltMesh;
use t3dd_gpu::GpuDevice;
use t3dd_module::ServiceRequester;
use t3dd_render_graph::{ImageEnd, ImageLoss, OutputExtent, OutputOutcome};

use crate::scene::at;
use crate::scene::card::{CardScene, bytes_of};
use crate::scene::lent::Lent;
use crate::scene::lot::{ImageLot, SceneLink};
use crate::scene::meshes::MeshWork;
use crate::scene::model::{SceneModel, SceneSetup, Served};
use crate::scene::named::NamedMeshes;
use crate::scene::retry::{Retry, RetryWaits};
use crate::scene::squeeze::Squeeze;
use crate::scene::step_records::StepRoom;
use crate::settings::RenderSceneSettings;
use crate::shaders::generated::{DrawDelta, InstanceRecord, PlacementMove};
use crate::view::head::{HeadImage, HeadViews, WatchedCameras};

/// Fixed (structure): the images whose packages the intake holds: the one being made, and the one
/// before, whose copy is over at the next call (R2.13).
const IMAGES_HELD: NonZeroU32 = NonZeroU32::MIN.saturating_add(1);
/// Fixed (structure): the units a lot has besides those full of records: the last ones of the steps
/// it holds. A lot kept past them counts records lost, and the scene is published again.
const PARTIAL_UNITS: u32 = 256;
/// Fixed (structure): the least an image sends for a scene however short the upload ring is, two
/// ranges of an array: the scene always goes on.
const LEAST_BYTES: u64 = 4_096;
/// Fixed (format): the parts of a share in thousandths.
const PERMILLE: u64 = 1_000;
/// Fixed (structure): what the new instances, then the steps, take at most of what is left while
/// something else waits: half, so that none of them holds the others back.
const HALF: u64 = 2;

/// The two channels the extraction writes.
#[derive(Clone, Copy)]
pub struct SceneChannels {
    /// The changes.
    pub deltas: PublishChannel<DrawDelta>,
    /// The placements of the instances added.
    pub added: PublishChannel<TransformRecord>,
}

/// The settings of a scene taken without making it again.
#[derive(Clone, Copy, Debug)]
pub struct SceneRules {
    /// `render.scene.upload_unit_slots`.
    upload_unit: u32,
    /// `render.scene.headroom_permille`.
    headroom_permille: u32,
    /// `render.scene.upload_share_permille`.
    upload_share_permille: u32,
    /// When what was refused is asked again.
    pub(crate) waits: RetryWaits,
}

impl SceneRules {
    /// Those of `settings`.
    pub fn of(settings: &RenderSceneSettings) -> Self {
        Self {
            upload_unit: settings.upload_unit_slots.max(1),
            headroom_permille: settings.headroom_permille,
            upload_share_permille: settings.upload_share_permille,
            waits: RetryWaits::new(settings.retry_least_ms, settings.retry_most_ms),
        }
    }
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
    rules: SceneRules,
    /// The changes the model had taken before the last image.
    changes_before: u64,
    /// `render.scene.waiting_capacity`.
    waiting_capacity: u32,
    /// The last image that carried the scene.
    maker: Option<Maker>,
    /// Whether the arrays of the last image were written whole: a pass of the one before may have held
    /// one.
    written: bool,
    /// The last image that left whose content is counted with the card, or carried again.
    settled: u64,
    /// Whether an image is still to carry what the last one that left had no room for.
    behind: bool,
    /// How many times what an image may send is halved, a pass of an image having found no room.
    squeeze: Squeeze,
    /// The rank past the records kept at the first loss not repaired yet.
    lost_at: Option<u32>,
    /// The records an image may apply at most, those of a buffer found too short, and the contributions
    /// its output had been given then: the next one knows the room of now.
    short: Option<(u32, u64)>,
    /// A larger lot, taken by the head of the next image when it is ready; then the lot it
    /// replaced, dropped at a point of service.
    spare: Option<ImageLot>,
    spare_ready: bool,
    /// The bytes of a region of the upload ring at the last point of service.
    region_bytes: u64,
    /// The first image whose content the card may not have; `None` when it has everything.
    carried_from: Option<u64>,
    /// When the end of the image that carries it is read again once that image is late.
    carrier_again: Retry,
    /// Whether that image is late: a first wait went by.
    carrier_late: bool,
    /// Whether steps were left out, the card having no array yet: they are published again.
    left_out: bool,
    /// Where the cameras of its views are.
    pub(crate) cameras: WatchedCameras,
    /// The names registered, as last taken whole.
    names_taken: u64,
    /// Whether some of them wait for a place.
    names_wait: bool,
}

/// One step as a scene applies it: the lanes of its values, where the packages hold them.
pub(crate) struct SceneStep<'s, D, T> {
    /// Its number.
    pub(crate) number: u64,
    /// Whether it publishes the whole world.
    pub(crate) complete: bool,
    /// The heads of the changes: the head of the step, then the removals.
    pub(crate) head: &'s [D],
    /// The instances added or changed.
    pub(crate) rows: &'s [D],
    /// The placements of the instances that moved.
    pub(crate) placements: &'s [T],
    /// The placements of the instances added.
    pub(crate) added: &'s [T],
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
    /// Whether the card refuses the growth asked now: `due` says when it is asked again.
    pub growth_refused: bool,
    /// Whether an image is needed for the card to have what waits.
    pub wants_image: bool,
    /// Whether something waits for a later point of service.
    pub again: bool,
    /// Whether the image that carries the scene is under way: a later point of service reads its
    /// end, and no other image is needed for it.
    pub under_way: bool,
    /// When what the card refused is asked again.
    pub due: Option<Nanos>,
}

/// Whether the card ran what the passes of an image recorded. A command it does not encode is
/// refused again at each image: everything else ran, and sending it again would change nothing.
pub(crate) fn ran(end: ImageEnd) -> bool {
    end.lost.is_none_or(|lost| lost == ImageLoss::PathBlocked)
}

/// The number of the image that ended so, among those of its output, if the card ran it; else zero,
/// which numbers none.
pub(crate) fn left(end: ImageEnd) -> u64 {
    if ran(end) { end.begun } else { 0 }
}

impl DeviceScene {
    /// A scene the card holds nothing of yet.
    pub fn new(setup: SceneSetup, card: CardScene, rules: SceneRules) -> Self {
        Self {
            model: SceneModel::new(setup),
            card,
            room: StepRoom::default(),
            rules,
            changes_before: 0,
            waiting_capacity: setup.waiting_capacity,
            maker: None,
            written: false,
            settled: 0,
            behind: false,
            squeeze: Squeeze::default(),
            lost_at: None,
            short: None,
            spare: None,
            spare_ready: false,
            region_bytes: 0,
            carried_from: None,
            carrier_again: Retry::default(),
            carrier_late: false,
            left_out: false,
            cameras: WatchedCameras::default(),
            names_taken: 0,
            names_wait: false,
        }
    }

    /// The most records of placement an image applies: those the scene keeps, or those a region of the
    /// upload ring holds when it keeps more, which leave by parts.
    pub fn records_of_an_image(&self) -> u32 {
        let region = self.region_bytes / bytes_of::<TransformRecord>();
        self.room.records().min(t3dd_base::saturated_u32_of(region))
    }

    /// `render.scene.upload_unit_slots`.
    pub fn upload_unit(&self) -> u32 {
        self.rules.upload_unit
    }

    /// The changes the last image applied.
    pub fn changes_of_the_image(&self) -> u64 {
        let changes = self.model.counts().changes;
        changes.saturating_sub(self.changes_before)
    }

    /// Whether the image that carried the scene last left: what it sent is counted whole.
    pub(crate) fn last_image_left(&self) -> bool {
        self.maker.as_ref().is_some_and(Maker::has_left)
    }

    /// Takes new values of the settings: for the units of the next steps, the next growths, the
    /// next refusals.
    pub fn set_rules(&mut self, rules: &SceneRules) {
        self.rules = *rules;
        self.model.set_headroom(rules.headroom_permille);
        self.card.set_rules(rules.headroom_permille, rules.waits);
    }

    /// Whether the image that carried `lot` left with everything.
    pub(crate) fn has_arrived(&self, lot: &ImageLot, link: &SceneLink) -> bool {
        self.carried_from.is_some()
            && link.applied(lot.serial).is_some()
            && self.maker.as_ref().is_some_and(Maker::has_left)
    }

    /// Settles the lot of an image that is over, at the point of service. It is taken alone only
    /// then: a pass under way that finds it taken loses its image. `false` when a pass reads it at
    /// this instant: it is settled at a later point of service.
    pub(crate) fn settle_beside_the_images(&mut self, link: &SceneLink) -> bool {
        // The image under way did not take the lot, and its passes read it: the next head settles.
        if self
            .maker
            .as_ref()
            .is_some_and(|maker| maker.images.has_missed())
        {
            return true;
        }
        match link.lots.read(|lot| self.has_arrived(lot, link)) {
            Some(true) => link
                .lots
                .change(|lot| self.settle(lot, link, false))
                .is_some(),
            Some(false) => true,
            None => false,
        }
    }

    /// Reads how the image that carried `lot` ended. One that left with everything: the card has what
    /// it carried, and what changed since, or found no room, leaves with the next ones. One lost, in
    /// the head of the next image: its arrays are written again, the rest stays. Elsewhere than in a
    /// head, an image that did not leave may be under way: nothing changes.
    fn settle(&mut self, lot: &mut ImageLot, link: &SceneLink, in_head: bool) {
        if self.carried_from.is_none() || self.settled == lot.serial {
            return;
        }
        let over = link.applied(lot.serial);
        let arrived = self.has_arrived(lot, link);
        if !arrived && !in_head {
            return;
        }
        if !arrived {
            self.send_less(link.take_short());
        }
        self.card.settle(arrived, &self.model);
        if !arrived {
            return;
        }
        self.squeeze.left_whole(lot.serial);
        // The arrays the steps were written through must be there whole: an entity whose place had
        // not arrived would have lost its placement. The same steps applied again change nothing.
        let whole = [self.card.current(), self.card.declared()]
            .into_iter()
            .flatten()
            .filter(|held| Some(held.serial) == over)
            .all(|held| !held.waits());
        if !whole || !self.written {
            return;
        }
        self.settled = lot.serial;
        self.model.sent();
        lot.landed();
        self.model
            .follow_records(lot.landed_rank(), lot.next_rank());
        // The places the instances held back come from are read by the images to come.
        self.carried_from = self.model.held_back_since();
        self.behind = self.carried_from.is_some() || lot.has_work();
        self.room.drains = self.waits_for_a_loss(lot);
        if !self.behind && !self.card.waits() {
            self.squeeze = Squeeze::default();
        }
        link.set_carries(false);
        if let Some(maker) = &self.maker {
            link.note_landed();
            maker.images.note_landed();
        }
    }

    /// The image that carried the scene is lost: when a pass of it had no room, the next one sends
    /// half as much, `short` the records of a buffer too small for it.
    fn send_less(&mut self, short: Option<u32>) {
        let Some(maker) = &self.maker else { return };
        if let Some(short) = short {
            self.short = Some((short.max(1), maker.images.given()));
        } else if maker.outcome.lacked_room() {
            self.squeeze.refused(self.most_halvings());
        }
    }

    /// Whether records kept before the first loss not repaired are still to leave: those that came
    /// after do not hold the repair back, or it would never come under a load without an end.
    fn waits_for_a_loss(&self, lot: &ImageLot) -> bool {
        let landed = lot.landed_rank();
        // Negative: a rank the card is past.
        self.lost_at
            .is_some_and(|rank| rank.wrapping_sub(landed).cast_signed() > 0)
    }

    /// Counts what the steps of the image lost, the lot being full. The room asked is that of what it
    /// keeps and of what it lost, up to two publications of the whole scene; past it the ring takes less
    /// than what comes, and more room would only make the steps older.
    fn note_lost(&mut self, lot: &ImageLot) {
        let lost = lot.plan.lost();
        let mut wanted = 0;
        if lost > 0 {
            let _ = self.lost_at.get_or_insert(lot.next_rank());
            let whole = u64::from(self.model.capacity());
            let kept = u64::from(lot.records_left())
                .saturating_add(lost)
                .min(whole.saturating_add(whole));
            wanted = lot.plan.wanted().max(kept);
        }
        self.room.note(lost, wanted, self.model.instances_held());
        self.room.drains = self.waits_for_a_loss(lot);
    }

    /// The most bytes an image may send for the scene: a share of a region of the upload ring, the rest
    /// being for its views.
    fn full_share(&self) -> u64 {
        // Before the first point of service, no region is known.
        let region = match self.region_bytes {
            0 => u64::MAX,
            bytes => bytes,
        };
        region / PERMILLE * u64::from(self.rules.upload_share_permille)
    }

    /// The most halvings of its share: past them, an image would send no less.
    fn most_halvings(&self) -> u32 {
        let useful = self.full_share().div_ceil(LEAST_BYTES);
        useful.next_power_of_two().ilog2()
    }

    /// The bytes the image to come may send for the scene: its share, halved each time an image had no
    /// room.
    fn allowance(&self) -> u64 {
        self.full_share()
            .checked_shr(self.squeeze.halvings())
            .unwrap_or(0)
            .max(LEAST_BYTES)
    }

    /// Shares `left` bytes among the arrays, those the steps and the elimination read first.
    fn share_arrays(&self, link: &SceneLink, left: u64) {
        let small = self.card.waiting_bytes().min(left);
        link.arrays.grant(small);
        link.geometry.grant(left - small);
    }

    /// Shares what the image may send: the instances it admits, the steps it applies, then the arrays,
    /// those the steps read first. Each leaves by parts when it passes its own, and what waits is
    /// asked of the upload ring. The steps go up to the first one that brought an instance still held
    /// back: what moves goes on while a load enters, but for the steps behind that one.
    fn share_image(&mut self, lot: &mut ImageLot, link: &SceneLink) {
        let mut left = self.allowance();
        let moved = bytes_of::<PlacementMove>();
        let record = bytes_of::<TransformRecord>();
        let given = self.maker.as_ref().map_or(0, |maker| maker.images.given());
        self.short = self.short.filter(|(_, short)| *short == given);
        let room = self.short.map_or(u32::MAX, |(room, _)| room);
        let records = |bytes: u64| t3dd_base::saturated_u32_of(bytes / record).clamp(1, room);
        self.model
            .follow_records(lot.landed_rank(), lot.next_rank());
        // Those of an image that did not settle are chosen again, with the steps of this one.
        self.model.hold_back();
        let admitted = left / HALF / (moved + bytes_of::<InstanceRecord>());
        let admitted = t3dd_base::saturated_u32_of(admitted).max(1);
        // The least this image applies: the moves are not counted yet, nor whether the arrays wait.
        let most_moved = u64::from(admitted.min(self.model.held_back())) * moved;
        let least = records(left.saturating_sub(most_moved) / HALF);
        self.model
            .admit(admitted, &|mark| lot.records_through(mark) <= least);
        self.written = !self.model.has_changes() || self.card.write_changes(&self.model);
        if self.written {
            self.model.note_written();
        }
        lot.moves.clear();
        lot.moves.extend(self.model.moves_to_send());
        left = left.saturating_sub(t3dd_base::saturated_u64(lot.moves.len()) * moved);
        let steps = if self.card.waits() { left / HALF } else { left };
        lot.open_window(records(steps).min(self.model.records_open()));
        let applied = t3dd_base::saturated_u64(lot.window().len());
        left = left.saturating_sub(applied * record);
        self.share_arrays(link, left);
        if let Some(maker) = &self.maker {
            let sends = applied > 0 || !lot.moves.is_empty() || self.card.waits();
            if sends && self.squeeze.halvings() < self.most_halvings() {
                maker.outcome.note_can_send_less();
            }
        }
        let held_back = u64::from(self.model.held_back());
        lot.waiting_bytes = held_back * moved + (u64::from(lot.records_left()) - applied) * record;
    }

    /// Applies the steps of `feed` not applied yet, in their order, and fills the lot of the image.
    /// The images of a scene are numbered by its lots, whatever the outputs that show it.
    fn take(
        &mut self,
        lot: &mut ImageLot,
        link: &SceneLink,
        feed: &SlotFeed<'_>,
        channels: &SceneChannels,
    ) {
        for slot in feed.taken() {
            for step in slot.steps() {
                for lane in slot.placements(step) {
                    self.cameras.follow(lane);
                }
            }
        }
        let open = self.open(lot);
        if open {
            for slot in feed.taken() {
                if slot.already_taken() {
                    continue;
                }
                for step in slot.steps() {
                    let deltas = slot.channel(channels.deltas, step);
                    let step = SceneStep {
                        number: step.clock.tick.0,
                        complete: step.complete,
                        head: deltas.head,
                        rows: deltas.blocks,
                        placements: slot.placements(step),
                        added: slot.channel(channels.added, step).blocks,
                    };
                    self.apply(lot, &step);
                }
            }
        }
        self.close(lot, link, open);
    }

    /// Opens the image of `lot`, in the larger room the point of service made. Whether the card has
    /// an array to write the steps through.
    pub(crate) fn open(&mut self, lot: &mut ImageLot) -> bool {
        if core::mem::take(&mut self.spare_ready)
            && let Some(spare) = &mut self.spare
        {
            lot.move_into(spare);
        }
        lot.plan.begin_image();
        self.changes_before = self.model.counts().changes;
        let named = self.card.current().map(|current| current.serial);
        let Some(named) = named.filter(|_| self.model.capacity() > 0) else {
            return false;
        };
        lot.generation = named;
        self.model.begin_image(lot.serial);
        true
    }

    /// Applies one step to the model and copies its placements in `lot`; nothing of a step applied
    /// already.
    pub(crate) fn apply<D, T>(&mut self, lot: &mut ImageLot, step: &SceneStep<'_, D, T>)
    where
        D: Deref<Target = [DrawDelta]>,
        T: Deref<Target = [TransformRecord]>,
    {
        if !self.model.begin_step(step.number, step.complete) {
            return;
        }
        if step.complete {
            // It says where every instance is: the steps kept of images lost say nothing more, and what
            // was lost before it is repaired.
            lot.clear_steps();
            self.lost_at = None;
        }
        self.model
            .follow_records(lot.landed_rank(), lot.next_rank());
        for lane in step.head {
            self.model.take_head(lane);
        }
        for lane in step.rows {
            self.model.take_rows(lane);
        }
        for lane in step.placements {
            self.model.note_placements(lane);
        }
        self.model.end_step();
        // A complete publication places every entity already, those it adds too.
        let added = step.added.iter().filter(|_| !step.complete);
        let lanes = step.placements.iter().chain(added);
        lot.add_step(lanes.map(|lane| &**lane), self.rules.upload_unit);
        if step.complete {
            // The lot was emptied: what it was asked is that publication alone.
            self.room
                .whole_came(lot.plan.wanted(), self.model.instances_held());
        }
    }

    /// Closes the image: what the card must be told is written, and the passes know whether they
    /// have something to send. `open` is what [`Self::open`] said.
    pub(crate) fn close(&mut self, lot: &mut ImageLot, link: &SceneLink, open: bool) {
        let changed = self.model.has_changes();
        if open {
            self.note_lost(lot);
            self.share_image(lot, link);
            link.reach.write(self.model.reached());
        } else {
            self.left_out = true;
            // Nothing to write yet: the first arrays leave with their first content.
            self.written = true;
            self.share_arrays(link, self.allowance());
        }
        let asked = link.take_upload_asked() || link.uploads();
        let uploads = (changed || asked || self.carried_from.is_some()) && self.card.waits();
        link.set_uploads(uploads);
        if (uploads || changed || lot.has_work()) && self.carried_from.is_none() {
            self.carried_from = Some(lot.serial);
        }
        link.set_carries(self.carried_from.is_some());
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

    /// Takes the names registered as they are now, once for each change of them; those without a place
    /// wait for the growth [`Self::serve`] asks. Off the image.
    pub fn follow_names(&mut self, names: &NamedMeshes) {
        if self.names_taken == names.revision() {
            return;
        }
        let image = self.model.image();
        let card = &mut self.card;
        let all = self
            .model
            .follow_names(names, |mesh| card.drop_mesh(mesh, image));
        if all {
            self.names_taken = names.revision();
        }
        self.names_wait = !all;
    }

    /// The point of service, at `now`, the card done with the images up to `done`. Off the image: the
    /// only place that allocates.
    pub fn serve(
        &mut self,
        device: &GpuDevice,
        link: &SceneLink,
        done: u64,
        now: Nanos,
    ) -> SceneServed {
        let mut served = SceneServed::default();
        // Read before the scene is settled: one that ends in between is settled at the next service.
        let left = self.last_image_left();
        served.again |= !self.settle_beside_the_images(link);
        // The image that carries the scene ends without a word to anybody: read again until then.
        // What it brings opens the rest: the first arrays, the slots, the meshes to name. One that
        // is late may be lost: read further and further apart, and another image carries the scene.
        let carried = self.carried_from.is_some() && !left;
        let late = carried && self.carrier_again.is_late(now);
        let read_at = self
            .carrier_again
            .look_again(carried, now, &self.rules.waits);
        self.carrier_late = carried && (late || self.carrier_late);
        served.under_way = carried && !self.carrier_late;
        // What an image lost read is read again by the one that carries it: nothing it names is
        // given to another before.
        let image = self.model.image();
        let done = self
            .carried_from
            .map_or(done, |first| done.min(first.saturating_sub(1)));
        let model = &mut self.model;
        self.card.take_ready(image, &mut |mesh, there| {
            let taken = model.meshes_mut().built(mesh, Ok(there));
            if taken {
                served.ready.push(mesh);
            }
            taken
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
        served.again |= card.serve(device, (done, now), model);
        served.model = model.serve(done, &mut |room| card.growth(room));
        let least = self.rules.upload_unit.max(model.room().slots);
        let refused = card.refused().is_some();
        let repair = self
            .room
            .serve(least, self.rules.headroom_permille, &mut |_| !refused);
        served.over_budget = served.model.over_budget || repair.over_budget;
        served.growth_refused = refused;
        let region_bytes = device.upload_ring().region_bytes();
        if core::mem::replace(&mut self.region_bytes, region_bytes) != region_bytes {
            self.squeeze = Squeeze::default();
        }
        if repair.republish {
            self.lost_at = None;
        }
        served.republish = served.model.republish || repair.republish;
        self.left_out |= link.take_missed();
        if model.capacity() > 0 {
            served.republish |= core::mem::take(&mut self.left_out);
        }
        let read_at = read_at.filter(|_| !served.under_way);
        served.due = card.due().into_iter().chain(read_at).min();
        let records = self.room.records();
        let units = records.div_ceil(self.rules.upload_unit) + PARTIAL_UNITS;
        let moves = at(model.room().slots).saturating_add(at(self.waiting_capacity));
        // Made here, taken by the head of the next image: the passes of this one read the lot.
        let holds = |lot: &ImageLot| lot.holds(records, at(units), moves);
        match link.lots.read(holds) {
            Some(true) => {
                self.spare = None;
                self.spare_ready = false;
            }
            Some(false) => {
                if !(self.spare_ready && self.spare.as_ref().is_some_and(holds)) {
                    self.spare = Some(ImageLot::with_room(records, at(units), moves));
                    self.spare_ready = true;
                }
            }
            None => served.again = true,
        }
        if card.waits() {
            link.ask_upload();
            served.wants_image = true;
        }
        served.wants_image |= late || self.behind || model.has_changes();
        // The growth they wait for is refused, asked again at `due`; or an image brings it, which asks
        // the next point of service: coming back before it would find nothing new.
        served.again |= self.names_wait && !served.wants_image && !served.growth_refused;
        served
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

/// The image that carried a scene last.
#[derive(Debug)]
struct Maker {
    /// How the images of its output end.
    outcome: OutputOutcome,
    /// Which of them reached the scene.
    images: Arc<ImagesMade>,
    /// The images its output had begun before.
    begun: u64,
}

impl Maker {
    /// Whether it left with everything. The end read is its own alone: not that of the image before
    /// it, nor that of one after it, whose head missed the scene or did not read it.
    fn has_left(&self) -> bool {
        // Before the word that says which one it is of: an image begun meanwhile said it first.
        let last = left(self.outcome.last());
        let left = if self.images.has_missed() {
            self.images.reached.load(Ordering::Relaxed)
        } else {
            last
        };
        left == self.begun.wrapping_add(1)
    }
}

/// What the images of an output brought the card for its scenes, since it opened.
#[derive(Debug, Default)]
pub(crate) struct Brought {
    changes: AtomicU64,
    bytes: AtomicU64,
}

impl Brought {
    /// The changes of the scenes recorded, and the bytes sent.
    pub(crate) fn counts(&self) -> (u64, u64) {
        let read = |count: &AtomicU64| count.load(Ordering::Relaxed);
        (read(&self.changes), read(&self.bytes))
    }
}

/// How far an output is with the images of a scene, by the numbers of its lots: what one still
/// reads is given to nobody.
#[derive(Debug, Default)]
pub struct ImagesMade {
    /// Whether passes of the output read the scene.
    read: AtomicBool,
    begun: AtomicU64,
    /// The last image whose passes read the scene, the one under way until it is known not to; and
    /// the one before it.
    reads: AtomicU64,
    read_before: AtomicU64,
    done: AtomicU64,
    /// The images of the output that carried the scene and left.
    landed: AtomicU64,
    /// What they brought the card, counted with the images of its other worlds.
    brought: Arc<Brought>,
    /// Whether the head of the last image reached the scene. Not before the first head: the passes of
    /// an image without one, or whose head missed it, send none of the arrays.
    followed: AtomicBool,
    /// The last image whose head reached it, as `left` says it; written before `followed` falls.
    reached: AtomicU64,
    /// The contributions given to the graph of the output.
    given: AtomicU64,
    /// Whether the conductor asked a complete publication again for its consumer, which no point of
    /// service said yet.
    asked_again: AtomicBool,
}

impl ImagesMade {
    /// Those of a world of the output whose images count in `brought`.
    pub(crate) fn counted_in(brought: &Arc<Brought>) -> Self {
        Self {
            brought: Arc::clone(brought),
            ..Self::default()
        }
    }

    /// The head of the image to come missed the scene; `end` is how the one before ended. The end of
    /// an image that reached the scene is kept through all those that miss it.
    fn note_missed(&self, end: ImageEnd) {
        if self.followed.load(Ordering::Relaxed) {
            self.reached.store(left(end), Ordering::Relaxed);
            // Release: a point of service that reads it missed reads the end kept.
            self.followed.store(false, Ordering::Release);
        }
    }

    /// Whether the head of the image under way missed the scene, or no head came yet: the consumer of
    /// an output without a window is inscribed after its first images begin.
    pub(crate) fn has_missed(&self) -> bool {
        !self.followed.load(Ordering::Acquire)
    }

    /// The image `image` begins. In its head, before it reads anything of the scene.
    fn begin(&self, image: u64) {
        let before = self.reads.swap(image, Ordering::Relaxed);
        self.read_before.store(before, Ordering::Relaxed);
        self.begun.store(image, Ordering::Release);
    }

    /// No view of the output has an image to draw: the passes of the one under way read nothing of
    /// the scene, and nobody will say the card is done with it. In the plan of the image.
    pub(crate) fn note_idle(&self) {
        let before = self.read_before.load(Ordering::Relaxed);
        self.reads.store(before, Ordering::Relaxed);
    }

    /// An image of the output carried the scene and left.
    fn note_landed(&self) {
        self.landed.fetch_add(1, Ordering::Relaxed);
    }

    /// The images of the output that carried the scene and left.
    pub(crate) fn landed(&self) -> u64 {
        self.landed.load(Ordering::Relaxed)
    }

    /// An image of the output recorded `changes` changes of the scene. In its passes: its plan is
    /// counted by then.
    pub(crate) fn note_changes(&self, changes: u64) {
        self.brought.changes.fetch_add(changes, Ordering::Relaxed);
    }

    /// An image of the output sent `bytes` bytes for the scene. In its passes.
    pub(crate) fn note_sent(&self, bytes: u64) {
        self.brought.bytes.fetch_add(bytes, Ordering::Relaxed);
    }

    /// The last image begun.
    pub fn begun(&self) -> u64 {
        self.begun.load(Ordering::Acquire)
    }

    /// The card is done with the image `image`. At a point of service.
    pub fn note_done(&self, image: u64) {
        self.done.fetch_max(image, Ordering::Relaxed);
    }

    /// Passes that read the scene are given to the output: its images count from now on. At a point
    /// of service, before the passes are given.
    pub fn begin_reading(&self) {
        self.read.store(true, Ordering::Release);
    }

    /// Whether a complete publication was asked again for its consumer since the last call. At a
    /// point of service.
    pub(crate) fn take_asked_again(&self) -> bool {
        self.asked_again.load(Ordering::Relaxed) && self.asked_again.swap(false, Ordering::Relaxed)
    }

    /// A complete publication was asked again for its consumer, or the scene could not say it yet:
    /// the next point of service does.
    pub(crate) fn note_asked_again(&self) {
        self.asked_again.store(true, Ordering::Relaxed);
    }

    /// The contributions given to the graph of the output so far: the passes of one know by it
    /// whether another follows.
    pub(crate) fn given(&self) -> u64 {
        self.given.load(Ordering::Relaxed)
    }

    /// A contribution was given to the graph of the output. At a point of service.
    pub(crate) fn note_given(&self) {
        self.given.fetch_add(1, Ordering::Relaxed);
    }

    /// The last image the card is done with, when one after it that reads the scene is not.
    fn behind(&self) -> Option<u64> {
        let done = self.done.load(Ordering::Relaxed);
        let reads = self.reads.load(Ordering::Relaxed);
        (self.read.load(Ordering::Acquire) && done < reads).then_some(done)
    }

    /// Whether the card is not known to be done with an image begun.
    pub(crate) fn is_behind(&self) -> bool {
        self.behind().is_some()
    }

    /// The images the card is done with, for all the outputs `outputs` of a scene.
    pub(crate) fn done<'m>(outputs: impl Iterator<Item = &'m Self> + Clone) -> u64 {
        // First: an image that begins after this line is past it.
        let begun = outputs.clone().map(Self::begun).max().unwrap_or(0);
        outputs.filter_map(Self::behind).fold(begun, u64::min)
    }
}

/// The consumer of a scene for one output.
pub struct SceneIntake {
    wants: ConsumerWants,
    reserve: ConsumerReserve,
    channels: SceneChannels,
    shared: Arc<SharedScene>,
    output: IntakeOutput,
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

/// What a consumer writes for its output, and reads of it.
pub struct IntakeOutput {
    /// How its images end.
    pub outcome: OutputOutcome,
    /// Its size.
    pub extent: OutputExtent,
    /// How far it is with the images of the scene.
    pub images: Arc<ImagesMade>,
    /// Its views of the scene.
    pub(crate) views: Arc<Lent<HeadViews>>,
    /// The point of service, asked after each image: a scene that changed may want a mesh built, a
    /// place, a room.
    pub service: ServiceRequester,
}

impl IntakeOutput {
    /// The head of an image of this output: how the one before ended is read, `steps` gives the
    /// scene those not applied yet, and the values of the views are written, a camera in `late`
    /// where it is said last.
    pub(crate) fn head(
        &self,
        shared: &SharedScene,
        late: &[TransformRecord],
        steps: impl FnOnce(&mut DeviceScene, &mut ImageLot, &SceneLink),
    ) {
        let link = &*shared.link;
        let write = |cameras: Option<&WatchedCameras>| {
            let image = HeadImage {
                late,
                output: self.extent.read(),
                last: self.outcome.last(),
                scene: link.version(self.images.landed()),
            };
            // Changed at this instant by the point of service: the values of the image before stay.
            self.views.with(|views| views.write(cameras, &image));
        };
        // Begun whether it reaches the scene or not: its passes read it.
        let image = link.next_image();
        self.images.begin(image);
        let written = shared.scene.with(|scene| {
            let taken = link.lots.change(|lot| {
                scene.settle(lot, link, true);
                lot.serial = image;
                link.count_anew(scene.last_image_left());
                scene.maker = Some(Maker {
                    outcome: self.outcome.clone(),
                    images: Arc::clone(&self.images),
                    begun: self.outcome.last().begun,
                });
                scene.carrier_again = Retry::default();
                scene.carrier_late = false;
                self.images.followed.store(true, Ordering::Release);
                steps(scene, lot, link);
                lot.changes = scene.model.counts().changes;
            });
            scene.left_out |= taken.is_none();
            write(Some(&scene.cameras));
            taken.is_some()
        });
        if written.is_none() {
            // The point of service holds the scene: its steps are published again.
            link.note_missed();
            write(None);
        }
        if written != Some(true) {
            self.images.note_missed(self.outcome.last());
            // The scene chose no share for this image: nothing says that it sends the least it can.
            self.outcome.note_can_send_less();
        }
        self.service.request();
    }
}

impl SceneIntake {
    /// The consumer of `setup` for `shared`, on the output `output`. Off the image.
    ///
    /// # Errors
    ///
    /// What the reserve of a consumer refuses.
    pub fn new(
        setup: &IntakeSetup,
        channels: SceneChannels,
        shared: Arc<SharedScene>,
        output: IntakeOutput,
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
            output,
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
        let channels = &self.channels;
        self.output
            .head(&self.shared, feed.late, |scene, lot, link| {
                scene.take(lot, link, feed, channels);
            });
    }

    fn publication_asked_again(&mut self) {
        // Said by the scene at the point of service asked here, so that a track that plays no step by
        // itself is played one (`SceneReport::publication_asked`).
        self.output.images.note_asked_again();
        self.output.service.request();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The images done of a scene are those of the output that is the farthest behind; one at rest
    /// holds nothing back; an image begun after the reading is never counted done. Fault to see
    /// failing: the output at rest counted as behind.
    #[test]
    fn an_output_at_rest_holds_nothing_back() {
        let [still, moving] = [ImagesMade::default(), ImagesMade::default()];
        let done = || ImagesMade::done([&still, &moving].into_iter());
        assert_eq!(done(), 0);
        // Without a pass, nothing is read.
        still.begin(1);
        assert_eq!(done(), 1);
        still.begin_reading();
        moving.begin_reading();
        assert_eq!(done(), 0);
        moving.begin(2);
        assert_eq!(done(), 0);
        still.note_done(1);
        moving.begin(3);
        assert_eq!(done(), 0);
        moving.note_done(2);
        assert_eq!(done(), 2);
        moving.note_done(3);
        assert_eq!(done(), 3);
        moving.begin(4);
        assert_eq!(done(), 3);
        // Its views are off: the image reads nothing.
        moving.note_idle();
        assert_eq!(done(), 4);
        moving.begin(5);
        assert_eq!(done(), 3);
        moving.begin(6);
        moving.note_idle();
        assert_eq!(done(), 3, "the fifth one is not over");
        moving.note_done(5);
        assert_eq!(done(), 6);
    }

    /// What the images of an output brought is counted whatever the world, and stays when one leaves.
    /// Fault to see failing: a world that leaves takes its count with it.
    #[test]
    fn what_an_output_brought_outlives_a_world() {
        let brought = Arc::default();
        let [stays, leaves] = [(), ()].map(|()| ImagesMade::counted_in(&brought));
        stays.note_changes(3);
        leaves.note_changes(4);
        leaves.note_sent(64);
        drop(leaves);
        assert_eq!(brought.counts(), (7, 64));
    }

    /// The scene is another for every output at each image that carries something, and once more for
    /// those that did not carry it, when that image left. Fault to see failing: the images landed
    /// not counted, a second window left with the scene of before.
    #[test]
    fn an_output_sees_what_another_one_brought() {
        let link = SceneLink::new(core::num::NonZeroUsize::MIN, 0);
        let [carrier, other] = [ImagesMade::default(), ImagesMade::default()];
        let seen = || [&carrier, &other].map(|output| link.version(output.landed()));
        let before = seen();
        link.set_carries(true);
        let carried = seen();
        assert!(before[0] != carried[0] && before[1] != carried[1]);
        link.set_carries(false);
        link.note_landed();
        carrier.note_landed();
        let landed = seen();
        assert_eq!(landed[0], carried[0], "its own image showed it");
        assert_ne!(landed[1], carried[1]);
        assert!(!link.carries());
    }
}
