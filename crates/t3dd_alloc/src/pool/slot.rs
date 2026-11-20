//! One slot of a pool: a generation that says both who occupies the slot and whether it is
//! occupied, so that a reading, by a valid handle or a stale one, compares one word.

use core::num::NonZeroU32;

/// One slot. The generation is odd while the slot is occupied, even while it is free: an
/// insertion and a removal each add one. A handle carries the odd generation of its
/// occupant, so equal generations mean "occupied, by this occupant". A slot whose
/// generation reaches `u32::MAX` is retired at its removal instead of wrapping, so a stale
/// handle never becomes valid again.
pub(super) struct Slot<T> {
    generation: u32,
    state: SlotState<T>,
}

/// What a slot holds: its value, or the link to the next free slot of its block. The
/// enum makes the two share their place, safely.
enum SlotState<T> {
    Occupied(T),
    Free { next: u32 },
    Retired,
}

/// The link that ends a free list.
pub(super) const NO_SLOT: u32 = u32::MAX;

/// `count` fresh slots, each linked to the next, the last to `NO_SLOT`.
pub(super) fn free_run<T>(count: u32) -> Box<[Slot<T>]> {
    (1..=count)
        .map(|next| Slot::new_free(if next == count { NO_SLOT } else { next }))
        .collect()
}

impl<T> Slot<T> {
    /// A slot never used, linked to `next`.
    pub(super) const fn new_free(next: u32) -> Self {
        Self {
            generation: 0,
            state: SlotState::Free { next },
        }
    }

    /// A free slot rebuilt with the generation it had, linked to `next`; a generation that
    /// cannot take another occupant stays retired.
    pub(super) fn with_generation(generation: u32, next: u32) -> Self {
        if generation == u32::MAX {
            Self {
                generation,
                state: SlotState::Retired,
            }
        } else {
            Self {
                generation,
                state: SlotState::Free { next },
            }
        }
    }

    /// The generation, to keep when the slot's block is given back.
    pub(super) const fn generation(&self) -> u32 {
        self.generation
    }

    /// Whether the slot was retired.
    pub(super) const fn is_retired(&self) -> bool {
        matches!(self.state, SlotState::Retired)
    }

    /// The value, if `generation` is its occupant's.
    #[inline]
    pub(super) fn get(&self, generation: NonZeroU32) -> Option<&T> {
        if self.generation != generation.get() {
            return None;
        }
        match &self.state {
            SlotState::Occupied(value) => Some(value),
            SlotState::Free { .. } | SlotState::Retired => None,
        }
    }

    /// The value, mutably, if `generation` is its occupant's.
    #[inline]
    pub(super) fn get_mut(&mut self, generation: NonZeroU32) -> Option<&mut T> {
        if self.generation != generation.get() {
            return None;
        }
        match &mut self.state {
            SlotState::Occupied(value) => Some(value),
            SlotState::Free { .. } | SlotState::Retired => None,
        }
    }

    /// The value and the generation of its occupant, if occupied.
    #[inline]
    pub(super) fn occupant(&self) -> Option<(NonZeroU32, &T)> {
        match &self.state {
            SlotState::Occupied(value) => NonZeroU32::new(self.generation).map(|g| (g, value)),
            SlotState::Free { .. } | SlotState::Retired => None,
        }
    }

    /// Places `value` in this free slot; returns the occupant's generation and the next
    /// free slot of the list. `Err(value)`, and nothing changes, if the slot is not free.
    #[inline]
    pub(super) fn occupy(&mut self, value: T) -> Result<(NonZeroU32, u32), T> {
        let SlotState::Free { next } = self.state else {
            return Err(value);
        };
        let generation = self.generation.wrapping_add(1);
        let Some(occupant) = NonZeroU32::new(generation) else {
            return Err(value);
        };
        self.generation = generation;
        self.state = SlotState::Occupied(value);
        Ok((occupant, next))
    }

    /// Takes the value out if `generation` is its occupant's, and links the slot to `next`;
    /// says whether the slot is free again (`true`) or retired (`false`).
    #[inline]
    pub(super) fn vacate(&mut self, generation: NonZeroU32, next: u32) -> Option<(T, bool)> {
        if self.generation != generation.get() || !matches!(self.state, SlotState::Occupied(_)) {
            return None;
        }
        let reusable = self.generation != u32::MAX;
        let state = if reusable {
            self.generation += 1;
            SlotState::Free { next }
        } else {
            SlotState::Retired
        };
        match core::mem::replace(&mut self.state, state) {
            SlotState::Occupied(value) => Some((value, reusable)),
            SlotState::Free { .. } | SlotState::Retired => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_generation_says_who_and_whether() {
        let mut slot = Slot::new_free(NO_SLOT);
        let Ok((first, next)) = slot.occupy(5_u32) else {
            panic!("a free slot takes a value");
        };
        assert_eq!((first.get(), next), (1, NO_SLOT));
        assert_eq!(slot.get(first), Some(&5));
        assert_eq!(slot.vacate(first, 9), Some((5, true)));
        assert_eq!(slot.get(first), None);
        assert_eq!(slot.generation(), 2);
        let Ok((second, next)) = slot.occupy(6) else {
            panic!("a freed slot takes a value");
        };
        assert_eq!((second.get(), next), (3, 9));
        assert_eq!(slot.get(first), None);
        assert!(slot.occupy(7).is_err());
    }

    #[test]
    fn the_last_generation_retires_the_slot() {
        let mut slot = Slot::with_generation(u32::MAX - 1, NO_SLOT);
        let Ok((last, _)) = slot.occupy(1_u8) else {
            panic!("one generation is left");
        };
        assert_eq!(last.get(), u32::MAX);
        assert_eq!(slot.vacate(last, NO_SLOT), Some((1, false)));
        assert!(slot.is_retired());
        assert!(slot.occupy(2).is_err());
        assert!(Slot::<u8>::with_generation(u32::MAX, NO_SLOT).is_retired());
    }
}
