//! One slot of a pool: its state and its generation in one enum, so that the generation
//! takes no room of its own beside the value. A reading, by a valid handle or a stale one,
//! compares the variant and one generation.

use core::num::NonZeroU32;

/// One slot. Each insertion and each removal adds one to the generation, so it is odd
/// while the slot is occupied and even while it is free, and a handle carries the
/// generation of its occupant alone. A slot whose generation reaches `u32::MAX` is retired
/// at its removal instead of wrapping, so a stale handle never becomes valid again. The
/// generation lives in each variant: for a value aligned on 8 bytes, the slot is 8 bytes
/// smaller than with the generation beside the enum.
pub(super) enum Slot<T> {
    /// Its value, and the generation of the value's occupancy.
    Occupied { generation: NonZeroU32, value: T },
    /// Free, linked to the next free slot of its list.
    Free { generation: u32, next: u32 },
    /// Retired: its generation is spent (`u32::MAX`), it never takes a value again.
    Retired,
}

/// The link that ends a free list.
pub(super) const NO_SLOT: u32 = u32::MAX;

/// The generation of a retired slot: the last one.
const SPENT_GENERATION: u32 = u32::MAX;

/// Whether `generation` is spent: the slot that had it is retired. The one place that
/// tells a spent generation.
pub(super) const fn is_spent(generation: u32) -> bool {
    generation == SPENT_GENERATION
}

/// `count` fresh slots, each linked to the next, the last to `NO_SLOT`.
pub(super) fn free_run<T>(count: u32) -> Box<[Slot<T>]> {
    (1..=count)
        .map(|next| Slot::new_free(if next == count { NO_SLOT } else { next }))
        .collect()
}

impl<T> Slot<T> {
    /// A slot never used, linked to `next`.
    pub(super) const fn new_free(next: u32) -> Self {
        Self::Free {
            generation: 0,
            next,
        }
    }

    /// A free slot rebuilt with the generation it had, linked to `next`; a spent
    /// generation gives a retired slot.
    pub(super) const fn with_generation(generation: u32, next: u32) -> Self {
        if is_spent(generation) {
            Self::Retired
        } else {
            Self::Free { generation, next }
        }
    }

    /// The generation, to keep when the slot's block is given back.
    pub(super) const fn generation(&self) -> u32 {
        match self {
            Self::Occupied { generation, .. } => generation.get(),
            Self::Free { generation, .. } => *generation,
            Self::Retired => SPENT_GENERATION,
        }
    }

    /// Whether the slot was retired.
    pub(super) const fn is_retired(&self) -> bool {
        matches!(self, Self::Retired)
    }

    /// The value, if `generation` is its occupant's.
    #[inline]
    pub(super) fn get(&self, generation: NonZeroU32) -> Option<&T> {
        match self {
            Self::Occupied {
                generation: occupant,
                value,
            } if *occupant == generation => Some(value),
            Self::Occupied { .. } | Self::Free { .. } | Self::Retired => None,
        }
    }

    /// The value, mutably, if `generation` is its occupant's.
    #[inline]
    pub(super) fn get_mut(&mut self, generation: NonZeroU32) -> Option<&mut T> {
        match self {
            Self::Occupied {
                generation: occupant,
                value,
            } if *occupant == generation => Some(value),
            Self::Occupied { .. } | Self::Free { .. } | Self::Retired => None,
        }
    }

    /// The value and the generation of its occupant, if occupied.
    #[inline]
    pub(super) fn occupant(&self) -> Option<(NonZeroU32, &T)> {
        match self {
            Self::Occupied { generation, value } => Some((*generation, value)),
            Self::Free { .. } | Self::Retired => None,
        }
    }

    /// Places `value` in this free slot; returns the occupant's generation and the next
    /// free slot of the list. `Err(value)`, and nothing changes, if the slot is not free.
    #[inline]
    pub(super) fn occupy(&mut self, value: T) -> Result<(NonZeroU32, u32), T> {
        let Self::Free { generation, next } = *self else {
            return Err(value);
        };
        // A free generation is under the spent one: the next generation exists.
        let Some(occupant) = generation.checked_add(1).and_then(NonZeroU32::new) else {
            return Err(value);
        };
        *self = Self::Occupied {
            generation: occupant,
            value,
        };
        Ok((occupant, next))
    }

    /// Takes the value out if `generation` is its occupant's, and links the slot to `next`;
    /// says whether the slot is free again (`true`) or retired (`false`).
    #[inline]
    pub(super) fn vacate(&mut self, generation: NonZeroU32, next: u32) -> Option<(T, bool)> {
        let Self::Occupied {
            generation: occupant,
            ..
        } = *self
        else {
            return None;
        };
        if occupant != generation {
            return None;
        }
        let after = occupant
            .get()
            .checked_add(1)
            .map_or(Self::Retired, |free| Self::with_generation(free, next));
        let reusable = !after.is_retired();
        match core::mem::replace(self, after) {
            Self::Occupied { value, .. } => Some((value, reusable)),
            Self::Free { .. } | Self::Retired => None,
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
        assert_eq!(slot.vacate(first, 0), None);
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
        assert_eq!(slot.generation(), u32::MAX);
        assert!(slot.occupy(2).is_err());
        assert!(Slot::<u8>::with_generation(u32::MAX, NO_SLOT).is_retired());
    }

    #[test]
    fn the_generation_takes_no_room_beside_a_value_aligned_on_8() {
        // The generation and the variant share the padding before the value.
        assert_eq!(size_of::<Slot<u64>>(), 16);
        assert_eq!(size_of::<Slot<[u64; 4]>>(), 40);
        assert_eq!(size_of::<Slot<(u64, u32)>>(), 24);
        // Values aligned on 4 bytes or less: a word of generation, and the variant.
        assert!(size_of::<Slot<u32>>() <= 12);
        assert!(size_of::<Slot<[u32; 4]>>() <= 24);
    }
}
