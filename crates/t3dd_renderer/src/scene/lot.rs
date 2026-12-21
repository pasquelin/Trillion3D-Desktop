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
    /// The placements to move before the steps.
    pub moves: Vec<PlacementMove>,
    records: Vec<TransformRecord>,
}

impl ImageLot {
    /// Makes room for `records` records, `units` units and `moves` moves. Off the image.
    pub fn reserve(&mut self, records: u32, units: usize, moves: usize) {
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

    /// Whether a pass has something of it to do.
    pub fn has_work(&self) -> bool {
        !self.moves.is_empty() || !self.plan.units().is_empty()
    }

    /// The card has it all.
    pub fn clear(&mut self) {
        self.plan.clear();
        self.moves.clear();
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
    /// Whether an array has bytes the card does not have.
    uploads: AtomicBool,
    /// The records the upload ring had no room for, in the image under way.
    refused: AtomicU32,
}

impl SceneLink {
    /// A link that `readers` tasks read at once. Off the image.
    pub fn new(readers: core::num::NonZeroUsize) -> Self {
        Self {
            lots: Shelf::new(ImageLot::default(), readers),
            reach: Arc::default(),
            applied: AtomicU64::new(0),
            over: AtomicU64::new(0),
            uploads: AtomicBool::new(false),
            refused: AtomicU32::new(0),
        }
    }

    /// Says whether an array has bytes to send. Relaxed, as every word here: the nodes of the
    /// image order the writing and the readings.
    pub fn set_uploads(&self, waits: bool) {
        self.uploads.store(waits, Ordering::Relaxed);
    }

    /// Whether an array has bytes to send.
    pub fn uploads(&self) -> bool {
        self.uploads.load(Ordering::Relaxed)
    }

    /// The steps of the lot `serial` are recorded, over the arrays of `generation`.
    pub fn note_applied(&self, serial: u64, generation: u64) {
        self.over.store(generation, Ordering::Relaxed);
        self.applied.store(serial, Ordering::Release);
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
        let mut lot = ImageLot::default();
        lot.reserve(16, 8, 0);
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
        lot.clear();
        assert!(!lot.has_work());
    }
}
