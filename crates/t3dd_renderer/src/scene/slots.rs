//! The slots of the instances of a scene: who holds each, which are free, which wait for the
//! card to be done with them (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/003-architecture.md`
//! §3.5). A slot is stable from the entry of its instance to its removal. No allocation while an
//! image is made: every list has the room of every slot, given when the scene grows.

use std::collections::VecDeque;

use t3dd_base::saturated_u32;

use crate::scene::at;

/// A slot given back at an image, not to be taken again while the card may read it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Resting {
    image: u64,
    slot: u32,
}

/// The slots of a scene, given out and taken back.
#[derive(Debug, Default)]
pub struct SlotAllocator {
    /// The slots there are.
    capacity: u32,
    /// The slots ever taken: those past it were never given out.
    reached: u32,
    /// The slots free under `reached`, the last given back first.
    free: Vec<u32>,
    /// The slots that rest, in the order of their images.
    resting: VecDeque<Resting>,
}

impl SlotAllocator {
    /// The slots there are.
    pub fn capacity(&self) -> u32 {
        self.capacity
    }

    /// The slots ever taken: what a pass over the scene walks.
    pub fn reached(&self) -> u32 {
        self.reached
    }

    /// The slots that may be taken now.
    pub fn available(&self) -> u32 {
        (self.capacity - self.reached).saturating_add(saturated_u32(self.free.len()))
    }

    /// The slots that rest until the card is done with them.
    pub fn resting(&self) -> u32 {
        saturated_u32(self.resting.len())
    }

    /// The slots an instance holds.
    pub fn held(&self) -> u32 {
        self.reached
            .saturating_sub(saturated_u32(self.free.len()))
            .saturating_sub(self.resting())
    }

    /// Grows to `capacity` slots, the room of every list with them. Off the image.
    pub fn grow(&mut self, capacity: u32) {
        self.capacity = self.capacity.max(capacity);
        let room = at(self.capacity);
        self.free
            .reserve_exact(room.saturating_sub(self.free.len()));
        self.resting
            .reserve_exact(room.saturating_sub(self.resting.len()));
    }

    /// Takes one slot: one given back before, or the next never taken. `None` when none is left.
    #[inline]
    pub fn take(&mut self) -> Option<u32> {
        if let Some(slot) = self.free.pop() {
            return Some(slot);
        }
        self.take_run(1)
    }

    /// Takes `count` slots that follow one another, never taken before, in one write whatever
    /// their count: the first. `None` when so many are not left there.
    #[inline]
    pub fn take_run(&mut self, count: u32) -> Option<u32> {
        let first = self.reached;
        let end = first.checked_add(count)?;
        if end > self.capacity {
            return None;
        }
        self.reached = end;
        Some(first)
    }

    /// Gives `slot` back at `image`: it rests until `release_through` says the card is done with
    /// that image.
    #[inline]
    pub fn give_back(&mut self, slot: u32, image: u64) {
        self.resting.push_back(Resting { image, slot });
    }

    /// Gives back at once a slot the card never read.
    #[inline]
    pub fn give_back_unseen(&mut self, slot: u32) {
        self.free.push(slot);
    }

    /// The card is done with the images up to `image`, included: the slots given back at them are
    /// free again. How many.
    pub fn release_through(&mut self, image: u64) -> u32 {
        let mut released = 0;
        while let Some(resting) = self.resting.front()
            && resting.image <= image
        {
            self.free.push(resting.slot);
            self.resting.pop_front();
            released += 1;
        }
        released
    }

    /// The bytes its lists hold.
    pub fn bytes(&self) -> usize {
        self.free.capacity() * size_of::<u32>() + self.resting.capacity() * size_of::<Resting>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A slot given back is not taken again while the card may read it. Fault to see failing: a
    /// slot given back put with the free ones at once.
    #[test]
    fn slot_is_not_reused_while_the_gpu_reads_it() {
        let mut slots = SlotAllocator::default();
        slots.grow(1);
        assert_eq!(slots.take(), Some(0));
        slots.give_back(0, 5);
        assert_eq!(slots.take(), None);
        assert_eq!(slots.release_through(4), 0);
        assert_eq!(slots.take(), None);
        assert_eq!(slots.release_through(5), 1);
        assert_eq!(slots.take(), Some(0));
    }

    /// A batch takes slots that follow one another, and a batch too large takes none. Fault to
    /// see failing: the cursor moved before the test of the capacity.
    #[test]
    fn a_batch_takes_one_run() {
        let mut slots = SlotAllocator::default();
        slots.grow(10);
        assert_eq!(slots.take_run(4), Some(0));
        assert_eq!(slots.take_run(7), None);
        assert_eq!(slots.take_run(6), Some(4));
        assert_eq!(slots.available(), 0);
        assert_eq!(slots.held(), 10);
    }

    /// No list grows while images are made, whatever is taken and given back. Fault to see
    /// failing: the room of the resting slots left out of `grow`.
    #[test]
    fn the_lists_hold_every_slot() {
        let mut slots = SlotAllocator::default();
        slots.grow(64);
        let before = slots.bytes();
        for image in 0..8 {
            while let Some(slot) = slots.take() {
                slots.give_back(slot, image);
            }
            assert_eq!(slots.resting(), 64);
            slots.release_through(image);
        }
        assert_eq!(slots.bytes(), before);
    }
}
