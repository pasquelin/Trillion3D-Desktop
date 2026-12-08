//! The flags that tell the conductor a track has work for its scene node (docs/design/scene.md
//! §3.15, §4): one bit per track, raised by whoever deposits work for it, read in one atomic
//! load before the conductor schedules a service batch (`ServiceDemand::SCENE`), lowered by
//! the node once the track has nothing left. No lock: a raise is one atomic or, a read one
//! atomic load.

use core::sync::atomic::{AtomicU64, Ordering};

use t3dd_base::TrackId;

/// Fixed (structure): the tracks one word of flags holds.
const BITS: usize = u64::BITS as usize;

/// Fixed (structure): the words that hold a flag for every number a track may take: 8 KiB, made
/// once when the module is switched on, so that no track is ever past the table.
const WORDS: usize = (u16::MAX as usize + 1) / BITS;

/// One flag per track, by its number.
pub struct PendingFlags {
    words: Box<[AtomicU64]>,
}

impl PendingFlags {
    /// The flags of every track, all lowered.
    pub fn new() -> Self {
        Self {
            words: (0..WORDS).map(|_| AtomicU64::new(0)).collect(),
        }
    }

    /// The word and the bit of `track`.
    fn place(&self, track: TrackId) -> Option<(&AtomicU64, u64)> {
        let number = usize::from(track.to_raw());
        let word = self.words.get(number / BITS)?;
        Some((word, 1 << (number % BITS)))
    }

    /// Raises the flag of `track`: work waits for its scene node.
    pub fn raise(&self, track: TrackId) {
        if let Some((word, bit)) = self.place(track) {
            // Release: the work deposited before is seen by the node that reads the flag.
            word.fetch_or(bit, Ordering::Release);
        }
    }

    /// Lowers the flag of `track`: its node has nothing left.
    pub fn lower(&self, track: TrackId) {
        if let Some((word, bit)) = self.place(track) {
            word.fetch_and(!bit, Ordering::Release);
        }
    }

    /// Whether the flag of `track` is raised.
    pub fn is_raised(&self, track: TrackId) -> bool {
        self.place(track)
            .is_some_and(|(word, bit)| word.load(Ordering::Acquire) & bit != 0)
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
    flags.is_raised(track)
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
