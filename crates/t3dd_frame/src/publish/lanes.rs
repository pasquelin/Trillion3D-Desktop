//! The lanes of a frame slot (`docs/design/frame.md` §3.6, §3.9): what the steps of a lot
//! publish, one lane per block of the world that changed, in the order of the blocks, and the
//! index of each step's segment in them.
//!
//! Two families of lanes. The **transforms**: every entity a step changed, what the graphics
//! card reads. The **display sets**: only the entities of the two sets the output treats
//! apart, those the processor interpolates (`CpuInterpolated`) and those it presents late
//! (`LatePresented`), and those that enter or leave one: what the processor reads, so that
//! its cost follows these sets, never the world.
//!
//! A lane is never copied: the closing node of the step exchanges the case of a block, where
//! the publication wrote, against a lane of the slot (three words), and the case gets the
//! lane's former buffer, with its capacity, for its next round. A slot grows a lane only past
//! its highest mark, counted; it never shrinks but by `release_capacity`, off the frame.

use t3dd_alloc::FrameBuffer;

use super::channel::SlotChannels;
use super::record::TransformRecord;
use super::settings_copy::SlotSettings;
use crate::clock::{RealAnchor, SimClock};

/// One family of lanes of a slot: the lanes in use, those kept with their capacity past
/// them, and the end of each step's segment.
#[derive(Default)]
pub struct Lanes {
    lanes: Vec<FrameBuffer<TransformRecord>>,
    used: usize,
    ends: Vec<u32>,
    grown: u64,
}

impl core::fmt::Debug for Lanes {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Lanes")
            .field("lanes", &self.lanes.len())
            .field("used", &self.used)
            .field("ends", &self.ends)
            .field("grown", &self.grown)
            .finish()
    }
}

impl Lanes {
    /// A family whose segment index holds `steps` steps, reserved now; no lane yet.
    fn new(steps: usize) -> Self {
        Self {
            lanes: Vec::new(),
            used: 0,
            ends: Vec::with_capacity(steps),
            grown: 0,
        }
    }

    /// Exchanges `case` against the next lane of the slot: the records of `case` become a
    /// lane of the step under way, and `case` gets the former buffer of that lane, to be
    /// emptied before its next writing. Past the highest mark of the slot, a lane is made
    /// under the account of `case`, counted (`grown`): one allocation, off the steady state.
    #[inline]
    pub fn exchange(&mut self, case: &mut FrameBuffer<TransformRecord>) {
        if self.used == self.lanes.len() {
            self.grow(case);
        }
        if let Some(lane) = self.lanes.get_mut(self.used) {
            core::mem::swap(lane, case);
            self.used += 1;
        }
    }

    /// The cold path of `exchange`: one more lane than ever before.
    #[cold]
    #[inline(never)]
    fn grow(&mut self, case: &FrameBuffer<TransformRecord>) {
        self.lanes.push(FrameBuffer::new(case.account(), 0));
        self.grown += 1;
    }

    /// The lanes made past the highest mark since the slot was made.
    pub fn grown(&self) -> u64 {
        self.grown
    }

    /// The lanes in use, every step of the slot together.
    pub fn used(&self) -> usize {
        self.used
    }

    /// The end of each step's segment: the lanes in use when the step closed.
    pub fn segment_ends(&self) -> &[u32] {
        &self.ends
    }

    /// The lanes of the step at `step` among the steps of the slot, from zero: none past
    /// them.
    pub fn of_step(&self, step: usize) -> &[FrameBuffer<TransformRecord>] {
        let end = self.ends.get(step).map_or(0, |&end| end as usize);
        let start = step
            .checked_sub(1)
            .and_then(|before| self.ends.get(before))
            .map_or(0, |&start| start as usize);
        self.lanes.get(start..end).unwrap_or(&[])
    }

    /// Closes the step under way: the end of its segment. `false` when the index is full,
    /// which the back-pressure never lets happen.
    #[inline]
    fn close_step(&mut self) -> bool {
        if self.ends.len() == self.ends.capacity() {
            return false;
        }
        self.ends.push(u32::try_from(self.used).unwrap_or(u32::MAX));
        true
    }

    /// Starts again empty, the lanes kept with their capacity.
    #[inline]
    fn restart(&mut self) {
        self.used = 0;
        self.ends.clear();
    }

    /// Empties every lane and gives back its capacity above `keep` records; returns the bytes
    /// given back. Off the frame (node S5), on a slot at rest, whose records no stage reads
    /// any more: the lanes stay, for the next lot.
    fn release_capacity(&mut self, keep: usize) -> usize {
        self.restart();
        let mut given = 0;
        for lane in &mut self.lanes {
            lane.recycle();
            given += lane.release_capacity(keep);
        }
        given
    }
}

/// What the steps of a slot published: the two families of lanes, the clock of each step (its
/// instants), one per step, in the order of the steps, the lanes of the typed channels of the
/// modules, their values in the order of the steps, and the sets of settings the preparation
/// of the render reads that advanced.
#[derive(Debug, Default)]
pub struct SlotPublication {
    transforms: Lanes,
    sets: Lanes,
    clocks: Vec<SimClock>,
    real: Option<RealAnchor>,
    channels: SlotChannels,
    settings: SlotSettings,
}

/// A step the slot holds, as its consumers read it.
#[derive(Clone, Copy)]
pub struct PublishedStep<'s> {
    /// The step and its instants.
    pub clock: SimClock,
    /// The lanes of every entity it changed, in the order of the blocks.
    pub transforms: &'s [FrameBuffer<TransformRecord>],
    /// The lanes of the entities of the display sets it changed, and of those that entered or
    /// left one.
    pub sets: &'s [FrameBuffer<TransformRecord>],
}

/// A step the slot had no room for, refused rather than grown.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PublicationFull;

impl SlotPublication {
    /// The publication of a slot of `steps` steps, its indices reserved now.
    pub fn new(steps: usize) -> Self {
        Self {
            transforms: Lanes::new(steps),
            sets: Lanes::new(steps),
            clocks: Vec::with_capacity(steps),
            real: None,
            channels: SlotChannels::default(),
            settings: SlotSettings::default(),
        }
    }

    /// The lanes of the transforms.
    pub fn transforms(&self) -> &Lanes {
        &self.transforms
    }

    /// The lanes of the transforms, to exchange the cases of the step under way.
    pub fn transforms_mut(&mut self) -> &mut Lanes {
        &mut self.transforms
    }

    /// The lanes of the display sets.
    pub fn sets(&self) -> &Lanes {
        &self.sets
    }

    /// The lanes of the display sets, to exchange the cases of the step under way.
    pub fn sets_mut(&mut self) -> &mut Lanes {
        &mut self.sets
    }

    /// The real anchor its steps are due under, when the conductor gave it at the launch of
    /// the lot: what the output measures the delay of each step by, and places the instant
    /// of an image in simulated time.
    pub fn real_anchor(&self) -> Option<RealAnchor> {
        self.real
    }

    /// Sets the real anchor its steps are due under: at the launch of each lot of steps.
    #[inline]
    pub fn set_real_anchor(&mut self, real: RealAnchor) {
        self.real = Some(real);
    }

    /// The lanes of the typed channels.
    pub fn channels(&self) -> &SlotChannels {
        &self.channels
    }

    /// The same, for a module to write what its step publishes.
    pub fn channels_mut(&mut self) -> &mut SlotChannels {
        &mut self.channels
    }

    /// The sets of settings the preparation of the render reads, those that advanced marked.
    pub fn settings(&self) -> &SlotSettings {
        &self.settings
    }

    /// The same, for the extraction to write (`SettingsExtraction::extract`).
    pub fn settings_mut(&mut self) -> &mut SlotSettings {
        &mut self.settings
    }

    /// The steps published, in order.
    pub fn steps(&self) -> impl ExactSizeIterator<Item = PublishedStep<'_>> + '_ {
        self.clocks
            .iter()
            .enumerate()
            .map(|(at, &clock)| PublishedStep {
                clock,
                transforms: self.transforms.of_step(at),
                sets: self.sets.of_step(at),
            })
    }

    /// The clocks of the steps published, in order.
    pub fn clocks(&self) -> &[SimClock] {
        &self.clocks
    }

    /// Closes the step `clock`: the lanes exchanged since the last close are its segment.
    ///
    /// # Errors
    ///
    /// `PublicationFull` past the steps reserved: the step is left out whole, in both
    /// families.
    #[inline]
    pub fn close_step(&mut self, clock: SimClock) -> Result<(), PublicationFull> {
        if self.clocks.len() == self.clocks.capacity()
            || self.transforms.ends.len() == self.transforms.ends.capacity()
            || self.sets.ends.len() == self.sets.ends.capacity()
        {
            return Err(PublicationFull);
        }
        let closed = self.transforms.close_step() & self.sets.close_step();
        self.clocks.push(clock);
        if closed { Ok(()) } else { Err(PublicationFull) }
    }

    /// Starts again empty, when a lot of steps takes a free slot: the lanes kept with their
    /// capacity.
    #[inline]
    pub fn restart(&mut self) {
        self.transforms.restart();
        self.sets.restart();
        self.clocks.clear();
        self.channels.restart();
        self.settings.restart();
    }

    /// Empties the publication and gives back the capacity of each lane above `keep` records;
    /// returns the bytes given back. Off the frame, on a slot at rest (node S5): its lanes stay.
    pub fn release_capacity(&mut self, keep: usize) -> usize {
        let given = self.transforms.release_capacity(keep) + self.sets.release_capacity(keep);
        self.restart();
        given
    }
}

#[cfg(test)]
mod tests {
    use t3dd_alloc::declare_account;
    use t3dd_base::TickIndex;
    use t3dd_math::{Quat, Vec3, WorldPosition};

    use super::*;
    use crate::clock::SimInstant;

    fn clock(tick: u64) -> SimClock {
        SimClock {
            tick: TickIndex(tick),
            start: SimInstant(tick * 10),
            end: SimInstant(tick * 10 + 10),
        }
    }

    fn record(instance: u32) -> TransformRecord {
        TransformRecord::new(
            instance,
            0,
            WorldPosition::ORIGIN,
            Quat::IDENTITY,
            Vec3::ONE,
        )
    }

    #[test]
    fn lanes_follow_their_steps_and_keep_their_capacity() {
        let Ok(account) = declare_account("test.frame.lanes") else {
            panic!("an account");
        };
        let mut publication = SlotPublication::new(2);
        let mut case = FrameBuffer::new(account, 4);
        for step in 0..2_u32 {
            for block in 0..2 {
                case.recycle();
                case.push(record(step * 10 + block));
                publication.transforms_mut().exchange(&mut case);
            }
            assert_eq!(publication.close_step(clock(u64::from(step))), Ok(()));
        }
        assert_eq!(publication.close_step(clock(2)), Err(PublicationFull));
        let seen: Vec<Vec<u32>> = publication
            .steps()
            .map(|step| {
                step.transforms
                    .iter()
                    .flat_map(|lane| lane.iter().map(|record| record.instance))
                    .collect()
            })
            .collect();
        assert_eq!(seen, [vec![0, 1], vec![10, 11]]);
        assert_eq!(publication.transforms().grown(), 4);
        // Started again, the lanes are taken in turn without a new one.
        publication.restart();
        for _ in 0..4 {
            case.recycle();
            publication.transforms_mut().exchange(&mut case);
        }
        assert_eq!(publication.transforms().grown(), 4);
        assert_eq!(publication.steps().len(), 0);
    }
}
