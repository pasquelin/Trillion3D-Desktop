//! What one image takes to the card for a scene besides its arrays: the records of placement of its
//! steps, in units, and the placements the new instances start from
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/003-architecture.md`
//! R2.11 to R2.20). Filled in the head of the image, read by its passes.
//!
//! It is a copy of the packages of the frame loop, those it only lends included. An image lost
//! therefore costs nothing: the lot stays, the next image adds its steps after and carries both,
//! as if it had received them together.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use bytemuck::Zeroable;
use t3dd_frame::publish::TransformRecord;

use crate::scene::at;
use crate::scene::lent::Shelf;
use crate::scene::step_records::{StepPlan, StepUnit, copy_unit};
use crate::shaders::generated::PlacementMove;
use crate::view::culling::SceneReach;

/// What the images carry until the card has it.
#[derive(Debug, Default)]
pub struct ImageLot {
    /// The number of the image that carries it, among those of the scene.
    pub serial: u64,
    /// The arrays of the card it is written for: a pass declared with older ones is not to run.
    pub generation: u64,
    /// The units of the steps.
    pub plan: StepPlan,
    /// The steps it holds.
    pub steps: u32,
    /// The changes the scene took up to it, since it is made.
    pub changes: u64,
    /// The placements to move before the steps.
    pub moves: Vec<PlacementMove>,
    records: Vec<TransformRecord>,
}

impl ImageLot {
    /// A lot with room for `records` records, `units` units and `moves` moves. Off the image.
    pub fn with_room(records: u32, units: usize, moves: usize) -> Self {
        let mut lot = Self::default();
        lot.reserve(records, units, moves);
        lot
    }

    fn reserve(&mut self, records: u32, units: usize, moves: usize) {
        let records = at(records).max(self.records.len());
        self.records
            .reserve_exact(records.saturating_sub(self.records.len()));
        self.records.resize(records, TransformRecord::zeroed());
        self.plan.reserve(units);
        self.moves
            .reserve_exact(moves.saturating_sub(self.moves.len()));
    }

    /// The records it has room for.
    pub fn room(&self) -> u32 {
        t3dd_base::saturated_u32(self.records.len())
    }

    /// Whether it has room for `records` records, `units` units and `moves` moves.
    pub fn holds(&self, records: u32, units: usize, moves: usize) -> bool {
        self.room() >= records && self.plan.holds(units) && self.moves.capacity() >= moves
    }

    /// Moves to the room of `larger`, which takes its own. In the head of an image: what is kept is
    /// copied, nothing is allocated.
    pub fn move_into(&mut self, larger: &mut Self) {
        larger.serial = self.serial;
        larger.generation = self.generation;
        larger.steps = self.steps;
        larger.changes = self.changes;
        larger.plan.copy_from(&self.plan);
        larger.moves.clear();
        larger.moves.extend_from_slice(&self.moves);
        let kept = at(self.plan.records());
        if let (Some(to), Some(from)) = (larger.records.get_mut(..kept), self.records.get(..kept)) {
            to.copy_from_slice(from);
        }
        core::mem::swap(self, larger);
    }

    /// Whether a pass has something of it to do.
    pub fn has_work(&self) -> bool {
        !self.moves.is_empty() || !self.plan.units().is_empty()
    }

    /// The card has it all.
    pub fn clear(&mut self) {
        self.clear_steps();
        self.moves.clear();
    }

    /// A complete step replaces those kept.
    pub fn clear_steps(&mut self) {
        self.plan.clear();
        self.steps = 0;
    }

    /// Adds a step whose records lie in `lanes`, the head lane first, in units of `unit` records.
    /// Its records are copied now: its packages may leave.
    pub fn add_step<'l>(
        &mut self,
        lanes: impl Iterator<Item = &'l [TransformRecord]> + Clone,
        unit: u32,
    ) {
        let before = self.plan.units().len();
        self.plan.add_step(
            self.steps,
            lanes.clone().map(<[TransformRecord]>::len),
            unit,
            self.room(),
        );
        self.steps = self.steps.saturating_add(1);
        for unit in self.plan.units().iter().skip(before) {
            if let Some(out) = self.records.get_mut(at(unit.first)..) {
                copy_unit(unit, lanes.clone(), out);
            }
        }
    }

    /// The records of `unit`.
    pub fn records_of(&self, unit: &StepUnit) -> &[TransformRecord] {
        let first = at(unit.first);
        self.records
            .get(first..first + at(unit.count))
            .unwrap_or(&[])
    }
}

/// What the head of an image and the passes of a scene share.
#[derive(Debug)]
pub struct SceneLink {
    /// The lot of the image.
    pub lots: Shelf<ImageLot>,
    /// How far the slots are used, for the elimination.
    pub reach: Arc<SceneReach>,
    /// The number of the last lot whose steps were recorded.
    applied: AtomicU64,
    /// The arrays they were recorded over.
    over: AtomicU64,
    /// The changes the scene had taken up to that lot.
    changes: AtomicU64,
    /// Whether the image under way sends bytes of the arrays: written by the heads alone, so that
    /// the passes of an image all read one answer.
    uploads: AtomicBool,
    /// Whether the point of service has bytes for the next image that reaches the scene.
    upload_asked: AtomicBool,
    /// The records the upload ring had no room for, in the image under way.
    refused: AtomicU32,
    /// The bytes the passes of the image under way put in the upload ring.
    sent: AtomicU64,
    /// Those of the last image that left before it.
    sent_before: AtomicU64,
    /// Whether the head of an image did not reach the scene: its steps are published again.
    missed: AtomicBool,
    /// The number of the last image of the scene.
    images: AtomicU64,
    /// Whether an image is still to carry something of the scene to the card.
    carries: AtomicBool,
    /// Raised by each image that carries something: what the scene shows is another.
    version: AtomicU64,
    /// The images that carried the scene and left: from there another output shows what they brought.
    landed: AtomicU64,
}

impl SceneLink {
    /// A link that `readers` tasks read at once, the images of the scenes before numbered up to
    /// `images`. Off the image.
    pub fn new(readers: core::num::NonZeroUsize, images: u64) -> Self {
        Self {
            lots: Shelf::new(ImageLot::default(), readers),
            reach: Arc::default(),
            applied: AtomicU64::new(0),
            over: AtomicU64::new(0),
            changes: AtomicU64::new(0),
            uploads: AtomicBool::new(false),
            upload_asked: AtomicBool::new(false),
            refused: AtomicU32::new(0),
            sent: AtomicU64::new(0),
            sent_before: AtomicU64::new(0),
            missed: AtomicBool::new(false),
            images: AtomicU64::new(images),
            carries: AtomicBool::new(false),
            version: AtomicU64::new(0),
            landed: AtomicU64::new(0),
        }
    }

    /// The number of a new image of the scene, whatever its output.
    pub fn next_image(&self) -> u64 {
        self.images.fetch_add(1, Ordering::Relaxed).wrapping_add(1)
    }

    /// The number of the last image.
    pub fn images(&self) -> u64 {
        self.images.load(Ordering::Relaxed)
    }

    /// The head of an image did not reach the scene.
    pub fn note_missed(&self) {
        self.missed.store(true, Ordering::Relaxed);
    }

    /// Whether a head did not reach the scene since the last call.
    pub fn take_missed(&self) -> bool {
        self.missed.swap(false, Ordering::Relaxed)
    }

    /// Asks the next head that reaches the scene to send the bytes an array has. Off the image.
    pub fn ask_upload(&self) {
        self.upload_asked.store(true, Ordering::Relaxed);
    }

    /// Whether [`Self::ask_upload`] was called since the last head that asked it.
    pub fn take_upload_asked(&self) -> bool {
        self.upload_asked.swap(false, Ordering::Relaxed)
    }

    /// Says whether an array has bytes to send. By the head. Relaxed, as every word here: the nodes of the
    /// image order the writing and the readings.
    pub fn set_uploads(&self, waits: bool) {
        self.uploads.store(waits, Ordering::Relaxed);
    }

    /// Whether an array has bytes to send.
    pub fn uploads(&self) -> bool {
        self.uploads.load(Ordering::Relaxed)
    }

    /// Says whether the image under way carries something of the scene to the card; the scene
    /// shows another state then.
    pub(crate) fn set_carries(&self, carries: bool) {
        self.carries.store(carries, Ordering::Relaxed);
        if carries {
            self.version.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Whether an image is still to carry something of the scene to the card.
    pub(crate) fn carries(&self) -> bool {
        self.carries.load(Ordering::Relaxed)
    }

    /// An image that carried the scene left with everything.
    pub(crate) fn note_landed(&self) {
        self.landed.fetch_add(1, Ordering::Relaxed);
    }

    /// The version of what the scene shows an output that carried `own` of the images landed. What
    /// it carries itself, its own image shows; what another carries, the card has once that image
    /// left.
    pub(crate) fn version(&self, own: u64) -> u64 {
        let of_others = self.landed.load(Ordering::Relaxed).wrapping_sub(own);
        self.version.load(Ordering::Relaxed).wrapping_add(of_others)
    }

    /// The steps of the lot `serial` are recorded, over the arrays of `generation`.
    pub fn note_applied(&self, serial: u64, generation: u64) {
        self.over.store(generation, Ordering::Relaxed);
        self.applied.store(serial, Ordering::Release);
    }

    /// A lot is recorded, the scene having taken `changes` changes up to it. How many no image recorded
    /// before: each one is counted once, whatever the images lost and the outputs.
    pub(crate) fn newly_recorded(&self, changes: u64) -> u64 {
        changes.saturating_sub(self.changes.fetch_max(changes, Ordering::Relaxed))
    }

    /// The generation the steps of the lot `serial` were recorded over; `None` while they are not.
    pub fn applied(&self, serial: u64) -> Option<u64> {
        let applied = self.applied.load(Ordering::Acquire) == serial;
        applied.then(|| self.over.load(Ordering::Relaxed))
    }

    /// Counts `records` records the upload ring had no room for.
    pub fn note_refused(&self, records: u32) {
        self.refused.fetch_add(records, Ordering::Relaxed);
    }

    /// Counts `bytes` bytes put in the upload ring.
    pub fn note_sent(&self, bytes: u64) {
        self.sent.fetch_add(bytes, Ordering::Relaxed);
    }

    /// Counts what a new image sends alone; the count of the one before is kept if it `left`. In a
    /// head that holds the scene: a point of service reads the count with the image it is of.
    pub fn count_anew(&self, left: bool) {
        let sent = self.sent.swap(0, Ordering::Relaxed);
        if left {
            self.sent_before.store(sent, Ordering::Relaxed);
        }
    }

    /// The bytes the last image sent, once it `left`; else those of the last one that did: a point of
    /// service comes while the passes still count.
    pub fn sent(&self, left: bool) -> u64 {
        let sent = if left { &self.sent } else { &self.sent_before };
        sent.load(Ordering::Relaxed)
    }

    /// The records refused since the last call.
    pub fn take_refused(&self) -> u32 {
        self.refused.swap(0, Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use t3dd_math::{Quat, Vec3, WorldPosition};

    use super::*;

    fn record(instance: u32) -> TransformRecord {
        TransformRecord::new(
            instance,
            0,
            WorldPosition::default(),
            Quat::IDENTITY,
            Vec3::ONE,
        )
    }

    /// A lot kept after an image lost carries the steps of both images, in their order, though the
    /// packages of the first one are gone. Fault to see failing: the plan emptied at each image.
    #[test]
    fn a_lot_kept_carries_the_steps_of_both_images() {
        let mut lot = ImageLot::with_room(16, 8, 0);
        for step in 0..2_u32 {
            // The lanes live for one step only, as a slot lent does.
            let head = [record(step * 10)];
            let rows = [record(step * 10 + 1), record(step * 10 + 2)];
            lot.add_step([&head[..], &rows[..]].into_iter(), 4);
        }
        let seen: Vec<u32> = lot
            .plan
            .units()
            .iter()
            .flat_map(|unit| lot.records_of(unit))
            .map(|record| record.instance)
            .collect();
        assert_eq!(seen, [0, 1, 2, 10, 11, 12]);
        let cuts: Vec<bool> = lot.plan.units().iter().map(|unit| unit.cut).collect();
        assert_eq!(cuts, [false, true, true, true]);
        // A larger room takes what is kept, without an allocation.
        let mut larger = ImageLot::with_room(64, 16, 4);
        let moving = t3dd_base::test_support::allocations_of!(|| lot.move_into(&mut larger));
        assert_eq!(moving, 0);
        assert!(lot.holds(64, 16, 4));
        let last = lot.plan.units().last().map(|unit| lot.records_of(unit));
        assert_eq!(last.map(|kept| kept[1].instance), Some(12));
        lot.clear();
        assert!(!lot.has_work());
    }

    /// Images lost one after another: what the last one asked is counted alone, and a complete step
    /// takes the place of all those kept. Fault to see failing: the records asked by every image kept
    /// added up, which makes the room grow without end.
    #[test]
    fn an_image_counts_its_own_records_only() {
        let mut lot = ImageLot::with_room(6, 8, 0);
        let rows = [record(0), record(1), record(2), record(3)];
        for lost in [0, 4] {
            lot.plan.begin_image();
            lot.add_step([&[][..], &rows[..]].into_iter(), 4);
            assert_eq!((lot.plan.wanted(), lot.plan.lost()), (4, lost));
        }
        lot.clear_steps();
        lot.add_step([&[][..], &rows[..]].into_iter(), 4);
        assert_eq!((lot.plan.records(), lot.plan.lost()), (4, 0));
    }

    /// The bytes the point of service asks to send wait for a head: the passes of the image under way
    /// keep the answer they had, and one head alone takes the demand. Fault to see failing: the point of
    /// service writing the word the passes read.
    #[test]
    fn an_upload_asked_waits_for_the_next_head() {
        let link = SceneLink::new(core::num::NonZeroUsize::MIN, 0);
        link.ask_upload();
        assert!(!link.uploads());
        assert!(link.take_upload_asked());
        assert!(!link.take_upload_asked());
    }
}
