//! The flags that tell the conductor a track has work for its scene node (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/006-editions-annulation-et-reglages-de-scene.md
//! §3.15, §4): one bit per track, raised by whoever deposits work for it, read in one atomic
//! load before the conductor schedules a service batch (`ServiceDemand::SCENE`), lowered by
//! the node once the track has nothing left. No lock: a raise is one atomic or, a read one
//! atomic load.

use core::sync::atomic::Ordering;

use t3dd_base::TrackId;
use t3dd_collections::AtomicBitSet;

/// One flag per track, by its number.
pub struct PendingFlags {
    flags: AtomicBitSet,
}

impl PendingFlags {
    /// The flags of every track, all lowered.
    pub fn new() -> Self {
        Self {
            // A flag for every number a track may take: 8 KiB of words, made once when the
            // module is switched on, so that no track is ever past the table.
            flags: AtomicBitSet::with_capacity(TrackId::NUMBERS),
        }
    }

    /// Raises the flag of `track`: work waits for its scene node.
    pub fn raise(&self, track: TrackId) {
        // Release: the work deposited before is seen by the node that reads the flag.
        self.flags
            .raise(usize::from(track.to_raw()), Ordering::Release);
    }

    /// Lowers the flag of `track`: its node has nothing left.
    pub fn lower(&self, track: TrackId) {
        self.flags
            .lower(usize::from(track.to_raw()), Ordering::Release);
    }
}

impl Default for PendingFlags {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether the scene has work for `track`: read by the conductor before it schedules the
/// service batch of the track, one atomic load.
pub fn has_pending(track: TrackId, flags: &PendingFlags) -> bool {
    flags
        .flags
        .is_up(usize::from(track.to_raw()), Ordering::Acquire)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flag_is_raised_read_and_lowered_per_track() {
        let flags = PendingFlags::new();
        let [three, last, four] = [3, u16::MAX, 4].map(TrackId::from_raw);
        assert!(!has_pending(three, &flags));
        flags.raise(three);
        flags.raise(last);
        assert!(has_pending(three, &flags));
        assert!(has_pending(last, &flags));
        assert!(!has_pending(four, &flags));
        flags.lower(three);
        assert!(!has_pending(three, &flags));
        assert!(has_pending(last, &flags));
    }
}
