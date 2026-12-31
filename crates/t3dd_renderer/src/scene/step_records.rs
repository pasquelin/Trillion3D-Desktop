//! The way of a step to the card: each record of placement copied once, whatever the views and
//! the outputs, in units a pass may split over the workers
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/003-architecture.md` R2.11
//! to R2.16).
//!
//! The records of the head lane of a step (what is gone, what left a set) make units of their own,
//! followed by a cut: the new owner of an index always comes after the former one. The units of
//! the rows of a step need no cut between them: an entity has one record there. What an image has
//! no room for is counted lost, never kept: once the room holds one, a complete publication
//! repairs it.

use t3dd_frame::publish::TransformRecord;

use crate::scene::{at, headroom};

/// One unit: some records of one step, which follow one another in its lanes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct StepUnit {
    /// The rank of its step among those of the image.
    pub step: u32,
    /// The lane its first record is in, among those of the step.
    pub lane: u32,
    /// The records of that lane before it.
    pub skip: u32,
    /// Its records.
    pub count: u32,
    /// Where its first record goes, in the records of the image: its place on the card where the
    /// memory is not shared.
    pub first: u32,
    /// Whether what was dispatched before must be over first.
    pub cut: bool,
}

/// The units of an image, planned by the intake and read by the passes. Its list keeps its room.
#[derive(Debug, Default)]
pub struct StepPlan {
    units: Vec<StepUnit>,
    records: u32,
    lost: u64,
    wanted: u64,
}

impl StepPlan {
    /// Makes room for `units` units. Off the image.
    pub fn reserve(&mut self, units: usize) {
        self.units
            .reserve_exact(units.saturating_sub(self.units.len()));
    }

    /// Empties the plan: the card has it all, or a complete step replaces it.
    pub fn clear(&mut self) {
        self.units.clear();
        self.records = 0;
        self.begin_image();
    }

    /// Forgets the first `records` records: the card has them. The rest keeps its order from zero on; of a
    /// unit cut in two, `lane` and `skip` still say where it began in its step. Nothing is allocated.
    pub fn forget(&mut self, records: u32) {
        let gone = self
            .units
            .partition_point(|unit| unit.first + unit.count <= records);
        self.units.drain(..gone);
        for unit in &mut self.units {
            unit.count -= records.saturating_sub(unit.first);
            unit.first = unit.first.saturating_sub(records);
        }
        self.records = self.records.saturating_sub(records);
    }

    /// Another image adds its steps after those kept: what it asks and loses is counted alone.
    pub fn begin_image(&mut self) {
        self.lost = 0;
        self.wanted = 0;
    }

    /// Whether it has room for `units` units.
    pub fn holds(&self, units: usize) -> bool {
        self.units.capacity() >= units
    }

    /// Takes the units and the counts of `other`, within its own room.
    pub fn copy_from(&mut self, other: &Self) {
        self.units.clear();
        self.units.extend_from_slice(&other.units);
        self.records = other.records;
        self.lost = other.lost;
        self.wanted = other.wanted;
    }

    /// The units, in the order they are applied.
    pub fn units(&self) -> &[StepUnit] {
        &self.units
    }

    /// The records the units hold.
    pub fn records(&self) -> u32 {
        self.records
    }

    /// The records the image had no room for.
    pub fn lost(&self) -> u64 {
        self.lost
    }

    /// The records the image was asked.
    pub fn wanted(&self) -> u64 {
        self.wanted
    }

    /// Adds the step of rank `step`, whose lanes hold `lanes` records each, the head lane first,
    /// cut in units of `unit` records at most, in an image that holds `room` records.
    pub fn add_step(
        &mut self,
        step: u32,
        mut lanes: impl Iterator<Item = usize>,
        unit: u32,
        room: u32,
    ) {
        let mut cut = !self.units.is_empty();
        let head = lanes.next().unwrap_or(0);
        self.add_part(step, core::iter::once((0, head)), unit, room, &mut cut);
        // A cut between the head and the rows, or between two steps when the head is empty.
        cut |= head > 0;
        self.add_part(step, (1_u32..).zip(lanes), unit, room, &mut cut);
    }

    /// Adds the records of `lanes`, end to end.
    fn add_part(
        &mut self,
        step: u32,
        lanes: impl Iterator<Item = (u32, usize)>,
        unit: u32,
        room: u32,
        cut: &mut bool,
    ) {
        let unit = unit.max(1);
        let mut open = StepUnit::default();
        for (lane, records) in lanes {
            let records = t3dd_base::saturated_u32(records);
            let mut skip = 0;
            while skip < records {
                if open.count == 0 {
                    open = StepUnit {
                        step,
                        lane,
                        skip,
                        ..StepUnit::default()
                    };
                }
                let taken = (records - skip).min(unit - open.count);
                open.count += taken;
                skip += taken;
                if open.count == unit {
                    self.close(core::mem::take(&mut open), room, cut);
                }
            }
        }
        if open.count > 0 {
            self.close(open, room, cut);
        }
    }

    /// Puts `unit` in the plan when the image holds it, or counts its records lost.
    fn close(&mut self, unit: StepUnit, room: u32, cut: &mut bool) {
        self.wanted += u64::from(unit.count);
        let holds = room.saturating_sub(self.records) >= unit.count
            && self.units.len() < self.units.capacity();
        if !holds {
            self.lost += u64::from(unit.count);
            return;
        }
        self.units.push(StepUnit {
            first: self.records,
            cut: core::mem::take(cut),
            ..unit
        });
        self.records += unit.count;
    }
}

/// Copies the records of `unit` from the lanes of its step into `out`, one after the other; the
/// records copied. `lanes`, those of the step, the head lane first.
pub fn copy_unit<'l>(
    unit: &StepUnit,
    lanes: impl Iterator<Item = &'l [TransformRecord]>,
    out: &mut [TransformRecord],
) -> usize {
    let room = at(unit.count).min(out.len());
    let mut done = 0;
    let mut skip = at(unit.skip);
    for lane in lanes.skip(at(unit.lane)) {
        let rest = lane.get(skip..).unwrap_or(&[]);
        skip = skip.saturating_sub(lane.len());
        let count = rest.len().min(room - done);
        if let (Some(to), Some(from)) = (out.get_mut(done..done + count), rest.get(..count)) {
            to.copy_from_slice(from);
        }
        done += count;
        if done == room {
            break;
        }
    }
    done
}

/// The room of the records of an image on the card, and its repair when a step was too large.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StepRoom {
    /// The records an image may hold.
    records: u32,
    /// The records the largest image that lost some asked: the room to grow to.
    wanted: u64,
    /// The records of the complete publication that repairs it: the room it cannot do without.
    needed: u64,
    /// The records of the last complete publication, and the instances the scene held then.
    whole: (u64, u64),
    /// Whether a growth that the budget refuses, and refuses still, was said.
    refused: bool,
    /// Whether steps kept before the first loss are still to leave: a complete publication asked now
    /// would begin them again, and the last ones would never leave.
    pub drains: bool,
    /// The records lost since the start.
    pub lost: u64,
    /// The complete publications asked for a repair.
    pub republished: u64,
}

/// What a point of service does of the room of the records.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Repair {
    /// The records the room now holds, when it grew.
    pub grown: Option<u32>,
    /// Whether the consumer asks a complete publication.
    pub republish: bool,
    /// Whether to say that the budget refuses the growth.
    pub over_budget: bool,
}

impl StepRoom {
    /// The records an image may hold.
    pub fn records(&self) -> u32 {
        self.records
    }

    /// Notes that an image that asked `wanted` records lost `lost` of them, the scene holding
    /// `instances`. A complete publication has the records of the last one, more or less the instances
    /// that came or went since: it also places what is not drawn, the cameras and the lights.
    pub fn note(&mut self, lost: u64, wanted: u64, instances: u64) {
        let (records, held) = self.whole;
        self.needed = records.saturating_add(instances).saturating_sub(held);
        if lost > 0 {
            self.lost = self.lost.saturating_add(lost);
            self.wanted = self.wanted.max(wanted);
        }
    }

    /// A complete publication of `records` records came, which leaves the scene `instances`: what was
    /// lost before it asks nothing more. What it loses itself asks another one only in a room that holds
    /// as many.
    pub fn whole_came(&mut self, records: u64, instances: u64) {
        self.whole = (records, instances);
        self.wanted = 0;
    }

    /// The point of service: grows to what the images asked, `headroom_permille` more, to what the
    /// publication that repairs a loss holds, at least to `least` records, when `may_grow` allows it; `least`, the slots the card has, in any case. A
    /// growth refused by the budget is said once, and again when one is refused after `may_grow` allowed
    /// some. A publication is asked as soon as the room holds it,
    /// whatever growth is refused; before, it would lose records again.
    pub fn serve(
        &mut self,
        least: u32,
        headroom_permille: u32,
        may_grow: &mut dyn FnMut(u32) -> bool,
    ) -> Repair {
        let mut repair = Repair::default();
        let asked = match self.wanted {
            0 => 0,
            wanted => (wanted + headroom(wanted, headroom_permille)).max(self.needed),
        };
        let target = t3dd_base::saturated_u32_of(asked.max(u64::from(least)));
        // Asked at each point of service, whatever is wanted: the end of a refusal is known so.
        let granted = may_grow(target);
        let records = if granted { target } else { least };
        if records > self.records {
            self.records = records;
            repair.grown = Some(records);
        }
        let lacks = self.wanted > 0 && self.wanted.max(self.needed) > u64::from(self.records);
        repair.over_budget = !granted && lacks && !self.refused;
        self.refused = !granted && (lacks || self.refused);
        let holds = self.needed <= u64::from(self.records);
        if holds && !self.drains && core::mem::take(&mut self.wanted) > 0 {
            repair.republish = true;
            self.republished = self.republished.saturating_add(1);
        }
        repair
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

    fn lanes(counts: &[u32]) -> Vec<Vec<TransformRecord>> {
        let mut next = 0;
        counts
            .iter()
            .map(|count| {
                let lane = (next..next + count).map(record).collect();
                next += count;
                lane
            })
            .collect()
    }

    fn plan_of(steps: &[Vec<Vec<TransformRecord>>], unit: u32, room: u32) -> StepPlan {
        let mut plan = StepPlan::default();
        plan.reserve(64);
        for (rank, step) in (0_u32..).zip(steps) {
            plan.add_step(rank, step.iter().map(Vec::len), unit, room);
        }
        plan
    }

    /// Every record of a step is copied once, in order, whatever the cut of the units. Fault to
    /// see failing: the records already skipped of the first lane forgotten.
    #[test]
    fn the_units_hold_each_record_once() {
        let step = lanes(&[2, 5, 0, 1, 9]);
        for unit in [1, 3, 4, 100] {
            let plan = plan_of(core::slice::from_ref(&step), unit, 1_000);
            let mut seen = Vec::new();
            for part in plan.units() {
                assert_eq!(at(part.first), seen.len());
                let mut out = vec![record(u32::MAX); at(part.count)];
                let copied = copy_unit(part, step.iter().map(Vec::as_slice), &mut out);
                assert_eq!(copied, out.len());
                seen.extend(out.iter().map(|record| record.instance));
            }
            assert_eq!(seen, (0..17).collect::<Vec<_>>());
            assert_eq!(plan.lost(), 0);
        }
    }

    /// A cut follows the records of the head lane and separates two steps; none separates two
    /// units of rows. Fault to see failing: the cut after the disappearances taken away.
    #[test]
    fn a_cut_follows_the_head_and_each_step() {
        let steps = [lanes(&[1, 4]), lanes(&[0, 2]), lanes(&[1, 1])];
        let plan = plan_of(&steps, 2, 1_000);
        let cuts: Vec<(u32, u32, bool)> = plan
            .units()
            .iter()
            .map(|unit| (unit.step, unit.lane, unit.cut))
            .collect();
        assert_eq!(
            cuts,
            [
                (0, 0, false),
                (0, 1, true),
                (0, 1, false),
                (1, 1, true),
                (2, 0, true),
                (2, 1, true),
            ]
        );
    }

    /// A step too large is repaired by a complete publication, once the room has grown; a growth
    /// refused asks nothing and is said once. Fault to see failing: the publication asked without
    /// the growth.
    #[test]
    fn a_growth_refused_asks_no_publication_again() {
        let steps = [lanes(&[0, 100])];
        let mut room = StepRoom::default();
        assert_eq!(room.serve(10, 250, &mut |_| true).grown, Some(10));
        let plan = plan_of(&steps, 10, room.records());
        assert_eq!((plan.records(), plan.lost()), (10, 90));
        // The step is the publication itself.
        room.note(plan.lost(), plan.wanted(), plan.wanted());
        let refused = room.serve(10, 250, &mut |_| false);
        assert!(refused.over_budget && !refused.republish);
        let again = room.serve(10, 250, &mut |_| false);
        assert_eq!(again, Repair::default());
        let repaired = room.serve(10, 250, &mut |_| true);
        assert_eq!(repaired.grown, Some(125));
        assert!(repaired.republish);
        assert_eq!(plan_of(&steps, 10, room.records()).lost(), 0);
        assert_eq!(room.serve(10, 250, &mut |_| true), Repair::default());
    }

    /// A step too large while the steps kept leave by parts: the publication that repairs it waits until
    /// they are all there. Fault to see failing: the world asked whole again at each image, its first
    /// parts alone ever sent.
    #[test]
    fn a_repair_waits_for_the_steps_that_leave_by_parts() {
        let mut room = StepRoom::default();
        assert_eq!(room.serve(10, 0, &mut |_| true).grown, Some(10));
        room.note(2, 12, 12);
        room.drains = true;
        let grown = room.serve(10, 0, &mut |_| true);
        assert_eq!((grown.grown, grown.republish), (Some(12), false));
        assert!(!room.serve(10, 0, &mut |_| true).republish);
        room.drains = false;
        assert!(room.serve(10, 0, &mut |_| true).republish);
        assert!(!room.serve(10, 0, &mut |_| true).republish);
    }

    /// The card gives no more: the room still follows the slots there are, so that a publication of
    /// the whole scene fits, and is asked. Fault to see failing: nothing grown when refused.
    #[test]
    fn the_room_follows_the_slots_whatever_the_card_refuses() {
        let mut room = StepRoom::default();
        room.serve(10, 250, &mut |_| true);
        room.note(5, 20, 20);
        let repair = room.serve(24, 250, &mut |_| false);
        assert_eq!(repair.grown, Some(24));
        assert!(repair.republish && !repair.over_budget);
    }

    /// Several images asked more than the room, which the card does not let grow, and holds the whole
    /// scene: the publication that repairs is asked all the same, and the refusal said once, until the card gives more again. One that
    /// came meanwhile leaves nothing to repair. Faults to see failing: the publication kept until the
    /// growth; what was lost before a publication asking another one; the refusal said at each loss; a new one mute.
    #[test]
    fn a_growth_refused_keeps_no_repair_the_room_holds() {
        let mut room = StepRoom::default();
        room.serve(10, 250, &mut |_| true);
        for loss in 0..2 {
            room.note(5, 20, 10);
            let repair = room.serve(10, 250, &mut |_| false);
            assert!(repair.republish);
            assert_eq!(repair.over_budget, loss == 0, "loss {loss}");
            assert_eq!(room.serve(10, 250, &mut |_| false), Repair::default());
        }
        room.note(5, 20, 10);
        room.whole_came(10, 10);
        assert_eq!(room.serve(10, 250, &mut |_| true), Repair::default());
        room.note(5, 20, 10);
        let again = room.serve(10, 250, &mut |_| false);
        assert!(again.over_budget, "another refusal");
    }

    /// A complete publication holds more records than the scene has instances, and the card gives no
    /// more: the one that lost records is not asked again in the same room, whatever is lost after it.
    /// It is once objects left, or once the room holds it. Fault to see failing: the instances alone
    /// counted, the world asked again without end.
    #[test]
    fn a_whole_publication_that_lost_records_is_not_asked_again_in_the_same_room() {
        const INSTANCES: u64 = 8;
        const PLACED: u64 = 14;
        let mut room = StepRoom::default();
        room.serve(10, 0, &mut |_| true);
        room.whole_came(PLACED, INSTANCES);
        room.note(PLACED - 10, PLACED, INSTANCES);
        assert!(room.serve(10, 0, &mut |_| false).over_budget, "said");
        for _ in 0..3 {
            assert_eq!(room.serve(10, 0, &mut |_| false), Repair::default());
            room.note(1, 11, INSTANCES);
        }
        let mut fewer = room;
        fewer.note(0, 0, INSTANCES - 4);
        assert!(fewer.serve(10, 0, &mut |_| false).republish, "it fits now");
        let grown = room.serve(10, 0, &mut |_| true);
        assert_eq!((grown.grown, grown.republish), (Some(14), true));
        room.whole_came(PLACED, INSTANCES);
        room.note(0, PLACED, INSTANCES);
        assert_eq!(room.serve(10, 0, &mut |_| false), Repair::default());
    }

    /// Objects come after a publication that lost records: the room grows to what the next one holds, not
    /// to what the images asked, and the world is repaired. Fault to see failing: the room that stops at
    /// what was asked, under what the repair waits for, and no repair ever.
    #[test]
    fn the_room_grows_to_the_publication_that_repairs() {
        let mut room = StepRoom::default();
        room.serve(10, 0, &mut |_| true);
        room.whole_came(14, 8);
        room.note(4, 14, 8);
        room.note(0, 0, 12);
        let repair = room.serve(10, 0, &mut |_| true);
        assert_eq!((repair.grown, repair.republish), (Some(18), true));
    }
}
