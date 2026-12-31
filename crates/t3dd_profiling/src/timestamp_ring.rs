//! Hands out the numbers that identify pending GPU timestamps on one timeline.
//!
//! Slots are taken in order and given back in the same order: the oldest unresolved slot
//! is always the next to resolve. That keeps the bookkeeping to a few counters, with no
//! memory to allocate and nothing to lock. A GPU executes one queue in submission order,
//! so its timestamps come back in the order they were requested.
//!
//! Only compiled with instrumentation, and for the tests of this crate.

use crate::gpu::GpuTimelineError;

/// Fixed (format): number of distinct slots, the capture protocol identifying a pending GPU
/// timestamp with a 16-bit number. Fixed by the protocol, not a setting.
const SLOT_COUNT: u32 = 1 << u16::BITS;

/// Fixed (structure): slots one zone needs, one for its beginning, one for its end. Fixed by
/// what a zone is.
const SLOTS_PER_ZONE: u32 = 2;

/// Slot bookkeeping of one GPU timeline.
pub struct TimestampRing {
    /// Slot the next beginning or end of a zone takes.
    next_slot: u16,
    /// Slot the next resolved timestamp must be for.
    oldest_slot: u16,
    /// Slots taken and not yet resolved.
    unresolved: u32,
    /// Zones begun and not yet ended. Each one already owns the slot of its end.
    open_zones: u32,
    /// Zones begun while no slot was left, and the zones nested in them: their ends are
    /// swallowed too, so that the capture never holds half a zone.
    muted_zones: u32,
}

impl TimestampRing {
    pub const fn new() -> Self {
        Self {
            next_slot: 0,
            oldest_slot: 0,
            unresolved: 0,
            open_zones: 0,
            muted_zones: 0,
        }
    }

    /// Takes the slot of the beginning of a zone and sets one aside for its end.
    ///
    /// `None` when the zone cannot be recorded; its end will then return `None` as well.
    pub fn begin_zone(&mut self) -> Option<u16> {
        let committed = self.unresolved + self.open_zones;
        if self.muted_zones > 0 || committed + SLOTS_PER_ZONE > SLOT_COUNT {
            // Saturation is out of reach: it would take four billion nested zones.
            self.muted_zones = self.muted_zones.saturating_add(1);
            return None;
        }
        self.open_zones += 1;
        Some(self.take_slot())
    }

    /// Takes the slot of the end of the innermost open zone.
    ///
    /// `None` when that zone was not recorded, and when no zone is open.
    pub fn end_zone(&mut self) -> Option<u16> {
        if self.muted_zones > 0 {
            self.muted_zones -= 1;
            return None;
        }
        if self.open_zones == 0 {
            return None;
        }
        self.open_zones -= 1;
        Some(self.take_slot())
    }

    /// Gives `slot` back once its timestamp is known.
    ///
    /// Refused, with nothing changed, when `slot` is not the oldest unresolved one.
    pub fn resolve(&mut self, slot: u16) -> Result<(), GpuTimelineError> {
        if self.unresolved == 0 || slot != self.oldest_slot {
            return Err(GpuTimelineError::TimestampOutOfOrder);
        }
        self.oldest_slot = self.oldest_slot.wrapping_add(1);
        self.unresolved -= 1;
        Ok(())
    }

    fn take_slot(&mut self) -> u16 {
        let slot = self.next_slot;
        self.next_slot = self.next_slot.wrapping_add(1);
        self.unresolved += 1;
        slot
    }
}

#[cfg(test)]
mod tests {
    use super::{SLOT_COUNT, SLOTS_PER_ZONE, TimestampRing};
    use crate::gpu::GpuTimelineError::TimestampOutOfOrder;

    /// Most zones that can be open at once: each holds two of the slots.
    const MOST_OPEN_ZONES: u32 = SLOT_COUNT / SLOTS_PER_ZONE;

    #[test]
    fn slots_are_taken_in_order() {
        let mut ring = TimestampRing::new();
        assert_eq!(ring.begin_zone(), Some(0));
        assert_eq!(ring.begin_zone(), Some(1));
        assert_eq!(ring.end_zone(), Some(2));
        assert_eq!(ring.end_zone(), Some(3));
    }

    #[test]
    fn slots_resolve_oldest_first_and_only_once() {
        let mut ring = TimestampRing::new();
        assert_eq!(ring.begin_zone(), Some(0));
        assert_eq!(ring.end_zone(), Some(1));
        assert_eq!(ring.resolve(1), Err(TimestampOutOfOrder));
        assert_eq!(ring.resolve(0), Ok(()));
        assert_eq!(ring.resolve(0), Err(TimestampOutOfOrder));
        assert_eq!(ring.resolve(1), Ok(()));
        assert_eq!(ring.resolve(2), Err(TimestampOutOfOrder));
    }

    #[test]
    fn a_zone_begun_without_a_free_slot_is_dropped_whole() {
        let mut ring = TimestampRing::new();
        for _ in 0..MOST_OPEN_ZONES {
            assert!(ring.begin_zone().is_some());
        }
        // No slot is left for this zone, nor for the one nested in it.
        assert_eq!(ring.begin_zone(), None);
        assert_eq!(ring.begin_zone(), None);
        assert_eq!(ring.end_zone(), None);
        assert_eq!(ring.end_zone(), None);
        // Every recorded zone still gets the slot that was set aside for its end.
        for _ in 0..MOST_OPEN_ZONES {
            assert!(ring.end_zone().is_some());
        }
        // An end without a begin takes no slot: the next zone has the first one given back.
        assert_eq!(ring.end_zone(), None);
        assert_eq!(ring.resolve(0), Ok(()));
        assert_eq!(ring.resolve(1), Ok(()));
        assert_eq!(ring.begin_zone(), Some(0));
    }

    #[test]
    fn slots_freed_by_resolving_serve_again() {
        let mut ring = TimestampRing::new();
        for _ in 0..MOST_OPEN_ZONES {
            assert!(ring.begin_zone().is_some());
        }
        for _ in 0..MOST_OPEN_ZONES {
            assert!(ring.end_zone().is_some());
        }
        assert_eq!(ring.begin_zone(), None);
        assert_eq!(ring.end_zone(), None);
        for slot in 0..=u16::MAX {
            assert_eq!(ring.resolve(slot), Ok(()));
        }
        assert_eq!(ring.begin_zone(), Some(0));
    }

    #[test]
    fn slot_numbers_wrap_around() {
        let mut ring = TimestampRing::new();
        let mut expected_slot = 0_u16;
        // Twice the number of slots, so that every number is taken more than once.
        for _ in 0..SLOT_COUNT {
            for taken in [ring.begin_zone(), ring.end_zone()] {
                assert_eq!(taken, Some(expected_slot));
                assert_eq!(ring.resolve(expected_slot), Ok(()));
                expected_slot = expected_slot.wrapping_add(1);
            }
        }
    }
}
