//! The way of a step to the card: each record of placement copied once, whatever the views and
//! the outputs, in units a pass may split over the workers
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/003-architecture.md` R2.11
//! to R2.16).
//!
//! The records of the head lane of a step (what is gone, what left a set) make units of their own,
//! followed by a cut: the new owner of an index always comes after the former one. The units of
//! the rows of a step need no cut between them: an entity has one record there. What an image has
//! no room for is counted lost, never kept: once the room has grown, a complete publication
//! repairs it.

use t3dd_base::Nanos;
use t3dd_frame::publish::TransformRecord;

use crate::scene::retry::{Retry, RetryWaits};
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
        skip = 0;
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
    /// The records the largest image that lost some asked.
    wanted: u64,
    /// Whether the budget refuses the growth.
    refused: bool,
    /// The bytes of a region of the upload ring when it refused records, not repaired yet.
    ring_short: Option<u64>,
    /// When what it refused is published again, `ring_waits` once that is decided.
    ring_again: Retry,
    ring_waits: bool,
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

    /// Notes that an image that asked `wanted` records lost `lost` of them.
    pub fn note(&mut self, lost: u64, wanted: u64) {
        if lost > 0 {
            self.lost = self.lost.saturating_add(lost);
            self.wanted = self.wanted.max(wanted);
        }
    }

    /// Notes that the upload ring, whose regions held `region_bytes` then, had no room for `lost`
    /// records of an image.
    pub fn note_refused(&mut self, lost: u64, region_bytes: u64) {
        if lost > 0 {
            self.lost = self.lost.saturating_add(lost);
            self.ring_short.get_or_insert(region_bytes);
        }
    }

    /// Whether a publication may repair at `now` what the ring refused, its regions holding
    /// `region_bytes`: once they have grown; else, when they hold the `whole_bytes` of such a
    /// publication, further and further apart, the geometry sent before the steps having filled them.
    pub fn is_ring_repaired(
        &mut self,
        region_bytes: u64,
        whole_bytes: u64,
        (now, waits): (Nanos, &RetryWaits),
    ) -> bool {
        let Some(short) = self.ring_short else {
            if self.ring_again.is_over(now, waits) {
                self.ring_again = Retry::default();
            }
            return false;
        };
        let fits = whole_bytes <= region_bytes;
        if fits && !self.ring_waits {
            self.ring_again.put_off(now, waits);
        }
        self.ring_waits = fits;
        if region_bytes <= short && !(fits && self.ring_again.is_due(now)) {
            return false;
        }
        self.forget_ring();
        self.republished = self.republished.saturating_add(1);
        true
    }

    /// A complete publication is asked for another reason: it brings back what the ring refused.
    pub fn forget_ring(&mut self) {
        self.ring_short = None;
        self.ring_waits = false;
    }

    /// When what the ring refused is published again, for a scene at rest.
    pub fn ring_due(&self) -> Option<Nanos> {
        self.ring_waits.then(|| self.ring_again.due())
    }

    /// The point of service: grows to what the images asked, `headroom_permille` more, at least
    /// `least` records, when `may_grow` allows it; `least`, the slots the card has, in any case. A
    /// publication is asked only once the room holds what was asked: refused by the budget, nothing
    /// is asked, and it is said once.
    pub fn serve(
        &mut self,
        least: u32,
        headroom_permille: u32,
        may_grow: &mut dyn FnMut(u32) -> bool,
    ) -> Repair {
        let mut repair = Repair::default();
        let margin = headroom(self.wanted, headroom_permille);
        let target = t3dd_base::saturated_u32_of((self.wanted + margin).max(u64::from(least)));
        if target > self.records {
            let granted = may_grow(target);
            let records = if granted { target } else { least };
            if records > self.records {
                self.records = records;
                repair.grown = Some(records);
            }
            if !granted && self.wanted > u64::from(self.records) {
                repair.over_budget = !core::mem::replace(&mut self.refused, true);
                return repair;
            }
        }
        self.refused = false;
        if core::mem::take(&mut self.wanted) > 0 {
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

    fn waits() -> RetryWaits {
        RetryWaits::new(100, 4_000)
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
        room.note(plan.lost(), plan.wanted());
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

    /// What the upload ring refused is published again once its regions have grown, and only once.
    /// Fault to see failing: a publication asked at each image, refused again by the same ring.
    #[test]
    fn a_full_ring_asks_a_publication_once_it_has_grown() {
        let waits = waits();
        let start = Nanos(0);
        let mut room = StepRoom::default();
        assert!(!room.is_ring_repaired(64, 128, (start, &waits)));
        room.note_refused(3, 64);
        assert!(!room.is_ring_repaired(64, 128, (start, &waits)));
        room.note_refused(3, 128);
        assert!(room.is_ring_repaired(128, 128, (start, &waits)));
        assert!(!room.is_ring_repaired(256, 128, (start, &waits)));
        assert_eq!((room.lost, room.republished), (6, 1));
    }

    /// A ring that never grows is asked again all the same, further and further apart: what filled it
    /// may have left. Fault to see failing: the growth of its regions awaited alone.
    #[test]
    fn a_ring_that_does_not_grow_is_asked_again() {
        let rules = waits();
        let mut room = StepRoom::default();
        let mut now = Nanos(0);
        let mut waits = Vec::new();
        for _ in 0..3 {
            room.note_refused(1, 64);
            assert!(!room.is_ring_repaired(64, 64, (now, &rules)));
            let due = room.ring_due().unwrap_or(now);
            waits.push(due.0 - now.0);
            now = due;
            assert!(room.is_ring_repaired(64, 64, (now, &rules)));
            assert_eq!(room.ring_due(), None);
        }
        assert_eq!([waits[1], waits[2]], [waits[0] * 2, waits[0] * 4]);
        // A publication the regions do not hold is not asked: they would refuse it again.
        room.note_refused(1, 64);
        assert!(!room.is_ring_repaired(64, 65, (Nanos(u64::MAX), &rules)));
        assert_eq!(room.ring_due(), None);
    }

    /// The card gives no more: the room still follows the slots there are, so that a publication of
    /// the whole scene fits, and is asked. Fault to see failing: nothing grown when refused.
    #[test]
    fn the_room_follows_the_slots_whatever_the_card_refuses() {
        let mut room = StepRoom::default();
        room.serve(10, 250, &mut |_| true);
        room.note(5, 20);
        let repair = room.serve(24, 250, &mut |_| false);
        assert_eq!(repair.grown, Some(24));
        assert!(repair.republish && !repair.over_budget);
    }
}
