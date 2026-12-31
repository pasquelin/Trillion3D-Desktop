//! What one image takes to the card for a scene besides its arrays: the records of placement of its
//! steps, in units, and the placements the new instances start from
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/003-architecture.md`
//! R2.11 to R2.20). Filled in the head of the image, read by its passes.
//!
//! It is a copy of the packages of the frame loop, those it only lends included. An image lost
//! therefore costs nothing: the lot stays, the next image adds its steps after and carries both,
//! as if it had received them together.

use core::ops::Range;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use bytemuck::Zeroable;
use t3dd_frame::publish::TransformRecord;

use crate::scene::array::Allowance;
use crate::scene::at;
use crate::scene::lent::Shelf;
use crate::scene::step_records::{StepPlan, StepUnit, copy_unit};
use crate::shaders::generated::PlacementMove;
use crate::view::culling::SceneReach;

/// Fixed (structure): the parts records that follow one another are held in at most: one to the end of the
/// room, one from its start.
pub(crate) const PARTS: usize = 2;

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
    /// The bytes that wait for a later image: what the upload ring grows for.
    pub waiting_bytes: u64,
    /// The records this image applies, the first ones of the plan; those after leave with later images.
    window: u32,
    /// The rank of the first record of the plan, among those taken since the scene was made; it wraps.
    first_rank: u32,
    /// The records of the plan, one after the other from `begin` on, the first place after the last one:
    /// the room of those the card has is free at once, and nothing moves.
    records: Vec<TransformRecord>,
    begin: usize,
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
        larger.waiting_bytes = self.waiting_bytes;
        larger.window = self.window;
        larger.first_rank = self.first_rank;
        larger.plan.copy_from(&self.plan);
        larger.moves.clear();
        larger.moves.extend_from_slice(&self.moves);
        larger.begin = 0;
        let mut kept = larger.records.as_mut_slice();
        for part in self.held(0, self.plan.records()) {
            if let Some((to, rest)) = kept.split_at_mut_checked(part.len()) {
                to.copy_from_slice(part);
                kept = rest;
            } else {
                break;
            }
        }
        core::mem::swap(self, larger);
    }

    /// Whether something of it is still to reach the card.
    pub fn has_work(&self) -> bool {
        !self.moves.is_empty() || self.records_left() > 0
    }

    /// The records the card does not have.
    pub fn records_left(&self) -> u32 {
        self.plan.records()
    }

    /// The rank of the first record the card does not have.
    pub fn landed_rank(&self) -> u32 {
        self.first_rank
    }

    /// The rank of the next record it takes.
    pub fn next_rank(&self) -> u32 {
        self.first_rank.wrapping_add(self.plan.records())
    }

    /// The records the card does not have, up to the last one of the step whose first one is `rank`;
    /// of the one after when that step has none.
    pub fn records_through(&self, rank: u32) -> u32 {
        let units = self.plan.units();
        // Negative: a rank the card is past, whose step may have a rest.
        let from = rank.wrapping_sub(self.first_rank).cast_signed().max(0);
        let from = from.cast_unsigned();
        let first = units.partition_point(|unit| unit.first + unit.count <= from);
        units.get(first).map_or(self.plan.records(), |begun| {
            let end = units.partition_point(|unit| unit.step <= begun.step);
            units
                .get(end)
                .map_or(self.plan.records(), |after| after.first)
        })
    }

    /// The records this image applies.
    pub fn window(&self) -> Range<u32> {
        0..self.window
    }

    /// This image applies the first `most` of the records the card does not have.
    pub fn open_window(&mut self, most: u32) {
        self.window = most.min(self.plan.records());
    }

    /// The card has what the image carried: its moves, the records of its window, whose room is free.
    pub fn landed(&mut self) {
        self.moves.clear();
        let landed = core::mem::take(&mut self.window);
        self.first_rank = self.first_rank.wrapping_add(landed);
        self.begin = self.place(landed);
        self.plan.forget(landed);
        if self.records_left() == 0 {
            self.steps = 0;
        }
    }

    /// Where the record `rank` of the plan is.
    fn place(&self, rank: u32) -> usize {
        let place = self.begin + at(rank);
        // Never two turns: the plan holds no more records than there is room.
        if place < self.records.len() {
            place
        } else {
            place - self.records.len()
        }
    }

    /// The `count` records from the record `first` of the plan on: in two parts, the second one empty but
    /// past the last place.
    fn held(&self, first: u32, count: u32) -> [&[TransformRecord]; PARTS] {
        let (before, from) = self.records.split_at(self.place(first));
        let (part, _) = from.split_at(at(count).min(from.len()));
        let (rest, _) = before.split_at((at(count) - part.len()).min(before.len()));
        [part, rest]
    }

    /// A complete step replaces those kept.
    pub fn clear_steps(&mut self) {
        self.first_rank = self.next_rank();
        self.plan.clear();
        self.steps = 0;
        self.window = 0;
    }

    /// The units that hold the records of the window, the last one cut to it
    /// ([`Self::in_window`]).
    pub fn window_units(&self) -> &[StepUnit] {
        let units = self.plan.units();
        let end = units.partition_point(|unit| unit.first < self.window);
        units.get(..end).unwrap_or(&[])
    }

    /// The part of `unit` the window holds.
    pub fn in_window(&self, unit: &StepUnit) -> StepUnit {
        StepUnit {
            count: unit.count.min(self.window.saturating_sub(unit.first)),
            ..*unit
        }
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
        for rank in before..self.plan.units().len() {
            let Some(unit) = self.plan.units().get(rank).copied() else {
                break;
            };
            let place = self.place(unit.first);
            let (before, from) = self.records.split_at_mut(place);
            let done = copy_unit(&unit, lanes.clone(), from);
            let rest = StepUnit {
                skip: unit.skip + t3dd_base::saturated_u32(done),
                count: unit.count - t3dd_base::saturated_u32(done),
                ..unit
            };
            copy_unit(&rest, lanes.clone(), before);
        }
    }

    /// The records of `unit`, in the two parts it may be held in.
    pub fn records_of(&self, unit: &StepUnit) -> [&[TransformRecord]; PARTS] {
        self.held(unit.first, unit.count)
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
    /// The records of the smallest buffer a pass was declared with, when it was too short for the
    /// window of an image; `u32::MAX` while none was.
    short: AtomicU32,
    /// What the image under way may still send of the arrays the steps and the elimination read.
    pub(crate) arrays: Allowance,
    /// The same for the geometry, which nothing names before it is there.
    pub(crate) geometry: Allowance,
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
            short: AtomicU32::new(u32::MAX),
            arrays: Allowance::default(),
            geometry: Allowance::default(),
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

    /// The buffer of a pass holds `room` records only, fewer than the window of the image.
    pub fn note_short(&self, room: u32) {
        self.short.fetch_min(room, Ordering::Relaxed);
    }

    /// The records of the smallest buffer found too short since the last call.
    pub fn take_short(&self) -> Option<u32> {
        let short = self.short.swap(u32::MAX, Ordering::Relaxed);
        (short != u32::MAX).then_some(short)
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
            .flat_map(|unit| lot.records_of(unit).concat())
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
        assert_eq!(last.map(|kept| kept[0][1].instance), Some(12));
        // By parts: a window cuts the units it does not hold whole, and what it carried leaves alone.
        let parts = |lot: &ImageLot| -> Vec<u32> {
            let units = lot.window_units().iter().map(|unit| lot.in_window(unit));
            units
                .flat_map(|unit| lot.records_of(&unit).concat())
                .map(|record| record.instance)
                .collect()
        };
        for held in [vec![0, 1, 2, 10], vec![11, 12]] {
            lot.open_window(4);
            assert_eq!(parts(&lot), held);
            assert!(lot.has_work());
            lot.landed();
        }
        assert!(!lot.has_work());
        assert_eq!(lot.plan.records(), 0, "its room comes back");
    }

    /// A load that never ends: the card takes what each step brings, a remainder always waiting. The
    /// room of what it has comes back, units held in two parts included; the order and the ranks hold,
    /// nothing is lost nor allocated.
    /// Fault seen failing: the room given back only once the lot is empty (request 385).
    #[test]
    fn a_lot_that_never_empties_gives_back_the_room_of_what_landed() {
        const ROOM: u32 = 16;
        const EACH: u32 = 3;
        let mut lot = ImageLot::with_room(ROOM, 16, 0);
        let step = |first: u32| [record(first), record(first + 1), record(first + 2)];
        lot.add_step([&[][..], &step(0)[..]].into_iter(), 4);
        lot.add_step([&step(EACH)[..1], &step(EACH)[1..]].into_iter(), 4);
        for turn in 0..ROOM {
            lot.plan.begin_image();
            let next = step((turn + 2) * EACH);
            let made = t3dd_base::test_support::allocations_of!(|| {
                lot.add_step([&next[..1], &next[1..]].into_iter(), 4);
            });
            assert_eq!((made, lot.plan.lost()), (0, 0));
            assert_eq!(lot.next_rank(), (turn + 3) * EACH);
            // To the end of the step whose first record is the one before the last taken.
            assert_eq!(
                lot.records_through((turn + 1) * EACH),
                (turn + 2) * EACH - lot.landed_rank()
            );
            // Cut across the units: one record late, then as many as came.
            lot.open_window(if turn == 0 { EACH - 1 } else { EACH });
            let first = lot.landed_rank();
            let seen: Vec<u32> = lot
                .window_units()
                .iter()
                .flat_map(|unit| lot.records_of(&lot.in_window(unit)).concat())
                .map(|record| record.instance)
                .collect();
            let expected: Vec<u32> =
                (first..first + t3dd_base::saturated_u32(lot.window().len())).collect();
            assert_eq!(seen, expected);
            lot.landed();
            assert!(lot.records_left() > EACH);
        }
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
