//! The ring of frame slots, each owned by one stage at a time and handed from the step
//! lots to the output.
//!
//! Written by the lot frame-L2 (`docs/design/frame.md` §3.6).
//!
//! A slot carries what passes from the simulation to the output for some steps of a track:
//! the index of their segments, one per step, reserved for `frame.pipeline.max_pending_ticks`
//! steps when the ring is made, never grown. It moves, never copied, through four owners:
//!
//! ```text
//! free ──(lot of steps)──► written ──(lot back)──► published ──(taken by an image)──► read ──(image back)──► free
//! ```
//!
//! No stage waits for another, and the simulation never waits for the output: one free slot
//! stays in reserve (`frame.md` amendment 9, point 27). A lot of steps takes a free slot only
//! when more than one is free, or when no slot published and not yet taken can be continued;
//! otherwise it takes back the last slot published and not yet taken, and adds its steps to
//! it. So an image never takes every slot, and a long image never holds the steps. The only
//! back-pressure is the count of steps published and not taken, which the track's clock keeps
//! under `max_pending_ticks`. With several output stages, a published slot passes through them in
//! their order, each image taking what the stage before has read; without any stage, a slot
//! is free again as soon as it is published.

use std::collections::VecDeque;

use t3dd_base::{TickIndex, TrackId};

/// A slot of frame: the steps it holds and the index of their segments.
#[derive(Debug)]
pub struct FrameSlot {
    track: TrackId,
    first: TickIndex,
    segments: Vec<u32>,
    capacity: usize,
}

impl FrameSlot {
    /// A slot of `track` whose segment index holds `capacity` steps, reserved now.
    pub fn new(track: TrackId, capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            track,
            first: TickIndex(0),
            segments: Vec::with_capacity(capacity),
            capacity,
        }
    }

    /// The track that writes it.
    #[inline]
    pub fn track(&self) -> TrackId {
        self.track
    }

    /// The first step it holds.
    #[inline]
    pub fn first(&self) -> TickIndex {
        self.first
    }

    /// The steps it holds.
    #[inline]
    pub fn ticks(&self) -> u32 {
        u32::try_from(self.segments.len()).unwrap_or(u32::MAX)
    }

    /// The steps it holds at most: its segment index, reserved once.
    #[inline]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// The step after the last it holds.
    #[inline]
    pub fn end(&self) -> TickIndex {
        TickIndex(self.first.0.saturating_add(u64::from(self.ticks())))
    }

    /// The end of each step's segment in the lanes of the slot, by step.
    #[inline]
    pub fn segment_ends(&self) -> &[u32] {
        &self.segments
    }

    /// Starts the slot again from step `first`, empty: when a lot of steps takes a free slot.
    #[inline]
    pub fn restart(&mut self, first: TickIndex) {
        self.first = first;
        self.segments.clear();
    }

    /// Closes a step: the end of its segment in the lanes. Refused when the index is full,
    /// which the back-pressure never lets happen: the index never grows.
    #[inline]
    pub fn close_tick(&mut self, segment_end: u32) -> Result<(), SegmentIndexFull> {
        if self.segments.len() >= self.capacity {
            return Err(SegmentIndexFull);
        }
        self.segments.push(segment_end);
        Ok(())
    }
}

/// A step that a slot had no room for: refused rather than grown.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SegmentIndexFull;

/// A published slot and the rank of the output stage it waits for.
#[derive(Debug)]
struct Waiting {
    slot: FrameSlot,
    stage: u16,
}

/// The ring of the slots of one track: `frame.pipeline.slots` slots, those free and those
/// published and not yet read by every stage; the others are in a lot.
#[derive(Debug)]
pub struct FrameRing {
    track: TrackId,
    free: Vec<FrameSlot>,
    waiting: VecDeque<Waiting>,
    slots: usize,
    capacity: usize,
    pending_ticks: u32,
}

impl FrameRing {
    /// The ring of `track`: `slots` slots (at least two), each holding `capacity` steps
    /// (`max_pending_ticks`), all reserved now.
    pub fn new(track: TrackId, slots: usize, capacity: usize) -> Self {
        let slots = slots.max(2);
        Self {
            track,
            free: (0..slots)
                .map(|_| FrameSlot::new(track, capacity))
                .collect(),
            waiting: VecDeque::with_capacity(slots),
            slots,
            capacity,
            pending_ticks: 0,
        }
    }

    /// The slots of the ring.
    pub fn slots(&self) -> usize {
        self.slots
    }

    /// Grows the ring to `slots` slots, new ones free and reserved now: when a stage is added,
    /// off the steady state (amendment 9, point 27). Never shrinks.
    pub fn grow_to(&mut self, slots: usize) {
        while self.slots < slots {
            self.free.push(FrameSlot::new(self.track, self.capacity));
            self.slots += 1;
        }
        self.waiting
            .reserve(self.slots.saturating_sub(self.waiting.len()));
    }

    /// The steps a slot holds at most.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// The steps published and not yet taken by every stage: what the back-pressure counts.
    #[inline]
    pub fn pending_ticks(&self) -> u32 {
        self.pending_ticks
    }

    /// The slots free.
    pub fn free_slots(&self) -> usize {
        self.free.len()
    }

    /// The slots published and waiting for a stage.
    pub fn waiting_slots(&self) -> usize {
        self.waiting.len()
    }

    /// A slot for a lot of steps from `first` (amendment 9, point 27): a free one, emptied,
    /// when more than one is free; otherwise the last published and not yet taken by any
    /// stage, to which the lot adds its steps (its steps leave the count of pending ones while
    /// it is written); the last free one only when none can be continued. `None` when every
    /// slot is in a lot or an image.
    #[inline]
    pub fn take_for_steps(&mut self, first: TickIndex) -> Option<FrameSlot> {
        if self.free.len() > 1 {
            return self.take_free(first);
        }
        // With several stages, a slot read by the first and waiting for the next may stand
        // behind it: the one continued is the last waiting for the first stage.
        let continued = self
            .waiting
            .iter()
            .enumerate()
            .rev()
            .find(|(_, waiting)| waiting.stage == 0)
            .filter(|(_, waiting)| waiting.slot.end() == first)
            .map(|(at, _)| at);
        let Some(at) = continued else {
            return self.take_free(first);
        };
        let waiting = self.waiting.remove(at)?;
        self.pending_ticks = self.pending_ticks.saturating_sub(waiting.slot.ticks());
        Some(waiting.slot)
    }

    /// Without a free slot nor one to continue: the oldest slot waiting for a stage of rank
    /// `from` or beyond, and not yet taken, emptied for a lot from `first` (amendment 9,
    /// point 28). That stage and the ones after it skip its steps; gives the slot, the rank
    /// of the stage it waited for, and the steps skipped. `from` is never the first stage
    /// nor beyond a stage that must show every step: the caller says so.
    #[inline]
    pub fn take_back_for_steps(
        &mut self,
        first: TickIndex,
        from: u16,
    ) -> Option<(FrameSlot, u16, u32)> {
        let at = self
            .waiting
            .iter()
            .position(|waiting| waiting.stage >= from.max(1))?;
        let waiting = self.waiting.remove(at)?;
        let ticks = waiting.slot.ticks();
        // Its steps counted as pending until the last stage took them: not any more.
        self.pending_ticks = self.pending_ticks.saturating_sub(ticks);
        let mut slot = waiting.slot;
        slot.restart(first);
        Some((slot, waiting.stage, ticks))
    }

    /// A free slot, emptied for a lot from `first`.
    #[inline]
    fn take_free(&mut self, first: TickIndex) -> Option<FrameSlot> {
        let mut slot = self.free.pop()?;
        slot.restart(first);
        Some(slot)
    }

    /// The slot of a lot of steps back: published for the first stage, or free at once when
    /// there is no stage, or when it holds no step.
    #[inline]
    pub fn publish(&mut self, slot: FrameSlot, stages: usize) {
        if stages == 0 || slot.ticks() == 0 {
            self.free.push(slot);
            return;
        }
        self.pending_ticks = self.pending_ticks.saturating_add(slot.ticks());
        self.waiting.push_back(Waiting { slot, stage: 0 });
    }

    /// Whether a slot waits for stage `stage`.
    #[inline]
    pub fn has_for(&self, stage: u16) -> bool {
        self.waiting.iter().any(|waiting| waiting.stage == stage)
    }

    /// The slots that wait for stage `stage`, oldest first, given to `take` one by one: an
    /// image takes them. Their steps leave the count of pending ones when the last stage
    /// takes them.
    ///
    /// When the stages from `from` may skip steps and `stage` is one of them (amendment 9,
    /// point 28), and the image would leave the track no slot it can count on (none free, none
    /// another stage that may skip could give back: a slot waiting for an earlier stage is
    /// that stage's to take), its newest slot stays behind, for the track to take back if it
    /// must; otherwise the next image of the stage takes it, so that the stage still reads its
    /// steps in their order.
    #[inline]
    pub fn take_for_image(
        &mut self,
        stage: u16,
        stages: usize,
        from: Option<u16>,
        mut take: impl FnMut(FrameSlot) -> Result<(), FrameSlot>,
    ) {
        let spare = from.is_some_and(|from| {
            stage >= from.max(1)
                && self.free.is_empty()
                && !self
                    .waiting
                    .iter()
                    .any(|waiting| waiting.stage >= from && waiting.stage != stage)
        });
        // The slots this image takes: all of them, or all but the newest.
        let mut left = if spare {
            let waits = self
                .waiting
                .iter()
                .filter(|waiting| waiting.stage == stage)
                .count();
            waits.saturating_sub(1)
        } else {
            usize::MAX
        };
        let mut at = 0;
        while left > 0 && at < self.waiting.len() {
            let waits = self
                .waiting
                .get(at)
                .is_some_and(|waiting| waiting.stage == stage);
            if !waits {
                at += 1;
                continue;
            }
            left -= 1;
            let Some(waiting) = self.waiting.remove(at) else {
                return;
            };
            let ticks = waiting.slot.ticks();
            match take(waiting.slot) {
                Ok(()) => {
                    if usize::from(stage) + 1 >= stages {
                        self.pending_ticks = self.pending_ticks.saturating_sub(ticks);
                    }
                }
                Err(slot) => {
                    self.waiting.insert(at, Waiting { slot, stage });
                    return;
                }
            }
        }
    }

    /// A slot an image of stage `stage` read: on to the next stage, or free after the last.
    #[inline]
    pub fn read_by(&mut self, slot: FrameSlot, stage: u16, stages: usize) {
        let next = usize::from(stage) + 1;
        match u16::try_from(next) {
            Ok(next) if usize::from(next) < stages => {
                self.waiting.push_back(Waiting { slot, stage: next });
            }
            _ => self.free.push(slot),
        }
    }

    /// A slot an image of stage `stage` took but could not leave with (the scheduler refused
    /// it): it waits again for that stage, first, and its steps count again as pending when
    /// that stage was the last.
    #[inline]
    pub fn give_back_unread(&mut self, slot: FrameSlot, stage: u16, stages: usize) {
        if usize::from(stage) + 1 >= stages {
            self.pending_ticks = self.pending_ticks.saturating_add(slot.ticks());
        }
        self.waiting.push_front(Waiting { slot, stage });
    }

    /// The track of the ring.
    pub fn track(&self) -> TrackId {
        self.track
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRACK: TrackId = TrackId::from_raw(0);

    #[test]
    fn a_slot_passes_through_every_stage_then_is_free() {
        let mut ring = FrameRing::new(TRACK, 3, 16);
        let Some(mut slot) = ring.take_for_steps(TickIndex(0)) else {
            panic!("a free slot");
        };
        for end in 0..4 {
            assert!(slot.close_tick(end).is_ok());
        }
        ring.publish(slot, 2);
        assert_eq!(ring.pending_ticks(), 4);
        let mut read = Vec::new();
        ring.take_for_image(0, 2, None, |slot| {
            read.push(slot);
            Ok(())
        });
        assert_eq!(ring.pending_ticks(), 4, "the second stage has not taken it");
        for slot in read.drain(..) {
            ring.read_by(slot, 0, 2);
        }
        assert!(ring.has_for(1));
        ring.take_for_image(1, 2, None, |slot| {
            read.push(slot);
            Ok(())
        });
        assert_eq!(ring.pending_ticks(), 0);
        for slot in read.drain(..) {
            ring.read_by(slot, 1, 2);
        }
        assert_eq!(ring.free_slots(), 3);
    }

    #[test]
    fn without_a_free_slot_to_spare_the_last_published_is_continued() {
        let mut ring = FrameRing::new(TRACK, 2, 16);
        let Some(mut slot) = ring.take_for_steps(TickIndex(0)) else {
            panic!("a free slot");
        };
        assert!(slot.close_tick(1).is_ok());
        ring.publish(slot, 1);
        // One free slot left: it stays in reserve, the published one is continued.
        let Some(mut slot) = ring.take_for_steps(TickIndex(1)) else {
            panic!("the last published, continued");
        };
        assert_eq!(slot.ticks(), 1);
        assert_eq!(ring.free_slots(), 1, "the reserve");
        assert_eq!(ring.pending_ticks(), 0);
        assert!(slot.close_tick(2).is_ok());
        ring.publish(slot, 1);
        assert_eq!(ring.pending_ticks(), 2);
        // Nothing to continue (a step that does not follow): the reserve is taken.
        let Some(slot) = ring.take_for_steps(TickIndex(7)) else {
            panic!("the reserve");
        };
        assert_eq!(slot.first(), TickIndex(7));
        assert_eq!(ring.free_slots(), 0);
        let mut full = FrameSlot::new(TRACK, 1);
        assert!(full.close_tick(0).is_ok());
        assert_eq!(full.close_tick(1), Err(SegmentIndexFull));
    }

    /// Two stages, no free slot: a slot the first stage read waits for the second behind the
    /// newest slot of the first; the lot of steps continues that one.
    #[test]
    fn with_two_stages_the_newest_of_the_first_is_continued() {
        let mut ring = FrameRing::new(TRACK, 2, 16);
        let Some(mut older) = ring.take_for_steps(TickIndex(0)) else {
            panic!("a free slot");
        };
        assert!(older.close_tick(1).is_ok());
        ring.publish(older, 2);
        // The first stage takes the older slot; the newer is published while its image runs.
        let mut read = Vec::new();
        ring.take_for_image(0, 2, None, |slot| {
            read.push(slot);
            Ok(())
        });
        let Some(mut newer) = ring.take_for_steps(TickIndex(1)) else {
            panic!("the second free slot");
        };
        assert!(newer.close_tick(1).is_ok());
        ring.publish(newer, 2);
        for slot in read.drain(..) {
            ring.read_by(slot, 0, 2);
        }
        assert_eq!(ring.free_slots(), 0);
        assert_eq!(ring.waiting_slots(), 2);
        let Some(continued) = ring.take_for_steps(TickIndex(2)) else {
            panic!("the newest slot of the first stage, continued");
        };
        assert_eq!(continued.first(), TickIndex(1));
        assert_eq!(
            ring.pending_ticks(),
            1,
            "the slot of the second stage still counts"
        );
        assert!(ring.has_for(1));
        // A step that does not follow it continues nothing.
        ring.publish(continued, 2);
        assert!(ring.take_for_steps(TickIndex(5)).is_none());
    }

    /// An image takes every slot published: the reserve is what the next lot finds, so a
    /// long image never holds the steps (`frame.md` amendment 9, point 27).
    #[test]
    fn an_image_never_takes_the_reserve() {
        let mut ring = FrameRing::new(TRACK, 3, 16);
        let mut first = TickIndex(0);
        // Four lots while no image runs: two slots published, one kept free.
        for _ in 0..4 {
            let Some(mut slot) = ring.take_for_steps(first) else {
                panic!("a slot");
            };
            assert!(slot.close_tick(slot.ticks() + 1).is_ok());
            first = TickIndex(first.0 + 1);
            ring.publish(slot, 1);
        }
        assert_eq!(ring.waiting_slots(), 2);
        assert_eq!(ring.free_slots(), 1);
        // A long image takes both; the next lot finds the reserve.
        let mut taken = Vec::new();
        ring.take_for_image(0, 1, None, |slot| {
            taken.push(slot);
            Ok(())
        });
        assert_eq!(taken.len(), 2);
        assert!(ring.take_for_steps(first).is_some(), "never blocked");
        // Grown when a stage is added: new free slots.
        let mut ring = FrameRing::new(TRACK, 3, 16);
        ring.grow_to(4);
        assert_eq!(ring.slots(), 4);
        assert_eq!(ring.free_slots(), 4);
    }

    /// No slot free nor to continue, a slot waiting for the second stage: it is taken back,
    /// the second stage skips its steps (`frame.md` amendment 9, point 28).
    #[test]
    fn a_slot_waiting_for_a_later_stage_is_taken_back() {
        let mut ring = FrameRing::new(TRACK, 2, 16);
        let Some(mut slot) = ring.take_for_steps(TickIndex(0)) else {
            panic!("a free slot");
        };
        assert!(slot.close_tick(1).is_ok());
        ring.publish(slot, 2);
        // The first stage reads it: it waits for the second.
        let mut read = Vec::new();
        ring.take_for_image(0, 2, None, |slot| {
            read.push(slot);
            Ok(())
        });
        for slot in read.drain(..) {
            ring.read_by(slot, 0, 2);
        }
        // The other slot in a lot: nothing free, nothing to continue.
        let Some(_writing) = ring.take_for_steps(TickIndex(1)) else {
            panic!("the reserve");
        };
        assert!(ring.take_for_steps(TickIndex(2)).is_none());
        assert_eq!(ring.pending_ticks(), 1);
        // Never from the first stage; from the second, the slot comes back emptied.
        let Some((slot, stage, skipped)) = ring.take_back_for_steps(TickIndex(2), 1) else {
            panic!("the slot waiting for the second stage");
        };
        assert_eq!(
            (slot.first(), slot.ticks(), stage, skipped),
            (TickIndex(2), 0, 1, 1)
        );
        assert_eq!(ring.pending_ticks(), 0);
        assert!(!ring.has_for(1));
    }

    /// An image of a stage that may skip leaves its newest slot behind when it would leave
    /// the track nothing to write in (`frame.md` amendment 9, point 28).
    #[test]
    fn an_image_of_a_later_stage_spares_the_last_slot() {
        let mut ring = FrameRing::new(TRACK, 3, 16);
        // Two slots read by the first stage, waiting for the second; the third in a lot.
        for first in 0..2 {
            let Some(mut slot) = ring.take_for_steps(TickIndex(first * 10)) else {
                panic!("a free slot");
            };
            assert!(slot.close_tick(1).is_ok());
            ring.publish(slot, 2);
            let mut read = Vec::new();
            ring.take_for_image(0, 2, None, |slot| {
                read.push(slot);
                Ok(())
            });
            for slot in read.drain(..) {
                ring.read_by(slot, 0, 2);
            }
        }
        let Some(mut writing) = ring.take_for_steps(TickIndex(30)) else {
            panic!("the reserve");
        };
        // The second stage may skip: its image takes the older slot, the newer stays.
        let mut taken = Vec::new();
        ring.take_for_image(1, 2, Some(1), |slot| {
            taken.push(slot.first());
            Ok(())
        });
        assert_eq!(taken, vec![TickIndex(0)]);
        assert!(ring.has_for(1), "the newer stays behind");
        // The lot published, its slot waits for the first stage: that stage's, not the track's.
        assert!(writing.close_tick(1).is_ok());
        ring.publish(writing, 2);
        taken.clear();
        ring.take_for_image(1, 2, Some(1), |slot| {
            taken.push(slot.first());
            Ok(())
        });
        assert!(taken.is_empty(), "the newer still stays");
        // Read by the first stage, it waits for the second: the next image takes the older of
        // the two, in order, and leaves the newer.
        let mut read = Vec::new();
        ring.take_for_image(0, 2, None, |slot| {
            read.push(slot);
            Ok(())
        });
        for slot in read.drain(..) {
            ring.read_by(slot, 0, 2);
        }
        ring.take_for_image(1, 2, Some(1), |slot| {
            taken.push(slot.first());
            Ok(())
        });
        assert_eq!(taken, vec![TickIndex(10)]);
        let taken_back = ring.take_back_for_steps(TickIndex(31), 1);
        assert_eq!(
            taken_back.map(|(_, stage, ticks)| (stage, ticks)),
            Some((1, 1))
        );
        assert!(!ring.has_for(1));
    }
}
