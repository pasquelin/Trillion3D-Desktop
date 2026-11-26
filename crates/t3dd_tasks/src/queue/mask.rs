//! A set of participants, one bit each, a word of 64 bits per slice of 64 participants, each
//! word on its own line (§3.6, §3.9): the participants whose queue of a band may hold work,
//! the sleepers of a family. A band without work is told by one read per word, not by
//! walking the queues: one read up to 64 participants, one more per slice of 64.

use core::sync::atomic::{AtomicU64, Ordering};

use t3dd_alloc::CacheAligned;

/// Participants in a word.
const PER_WORD: usize = 64;

/// Which participants a walk of a set visits.
#[derive(Clone, Copy)]
pub(crate) enum Within<'a> {
    /// All of them.
    All,
    /// Those also in this set (a domain).
    Inside(&'a ParticipantMask),
    /// Those not in this set (the other domains).
    Outside(&'a ParticipantMask),
}

/// A set of participants.
pub(crate) struct ParticipantMask {
    words: Box<[CacheAligned<AtomicU64>]>,
}

impl ParticipantMask {
    /// An empty set for `participants` participants.
    pub(crate) fn new(participants: usize) -> Self {
        let words = participants.div_ceil(PER_WORD).max(1);
        Self {
            words: (0..words)
                .map(|_| CacheAligned(AtomicU64::new(0)))
                .collect(),
        }
    }

    /// The word and the bit of `participant`.
    #[inline]
    fn place(participant: usize) -> (usize, u64) {
        (participant / PER_WORD, 1_u64 << (participant % PER_WORD))
    }

    /// Adds `participant`; whether it was absent.
    #[inline]
    pub(crate) fn insert(&self, participant: usize, order: Ordering) -> bool {
        let (word, bit) = Self::place(participant);
        self.words
            .get(word)
            .is_some_and(|word| word.fetch_or(bit, order) & bit == 0)
    }

    /// Adds `participant` if a plain read says it is absent: the owner of a queue, which
    /// alone adds and removes its bit, never pays a read-modify-write when it is set.
    #[inline]
    pub(crate) fn insert_owned(&self, participant: usize) {
        let (word, bit) = Self::place(participant);
        if let Some(word) = self.words.get(word)
            && word.load(Ordering::Relaxed) & bit == 0
        {
            word.fetch_or(bit, Ordering::SeqCst);
        }
    }

    /// Removes `participant` if a plain read says it is present: the owner of a queue that
    /// found it empty pays no read-modify-write on a line other participants share, unless
    /// its bit is set.
    #[inline]
    pub(crate) fn remove_owned(&self, participant: usize) {
        let (word, bit) = Self::place(participant);
        if let Some(word) = self.words.get(word)
            && word.load(Ordering::Relaxed) & bit != 0
        {
            word.fetch_and(!bit, Ordering::Relaxed);
        }
    }

    /// Removes `participant`; whether it was present.
    #[inline]
    pub(crate) fn remove(&self, participant: usize, order: Ordering) -> bool {
        let (word, bit) = Self::place(participant);
        self.words
            .get(word)
            .is_some_and(|word| word.fetch_and(!bit, order) & bit != 0)
    }

    /// Whether the set is empty: one read per word.
    #[inline]
    pub(crate) fn is_empty(&self, order: Ordering) -> bool {
        self.words.iter().all(|word| word.load(order) == 0)
    }

    /// The participants in the set, starting from `start` and wrapping, `except` left out,
    /// within `within` when given (a domain's set): one read per word, and the bits walked
    /// one by one.
    #[inline]
    pub(crate) fn each_from(
        &self,
        start: usize,
        except: usize,
        within: Within<'_>,
        mut visit: impl FnMut(usize) -> bool,
    ) {
        let count = self.words.len();
        let first_word = (start / PER_WORD) % count;
        // The first word is walked in two parts: from `start` on, then, at the last step, the
        // bits before `start` — none when `start` begins a word, and the word is not read
        // again.
        let shift = start % PER_WORD;
        for step in 0..=count {
            if step == count && shift == 0 {
                break;
            }
            let at = (first_word + step) % count;
            let mut bits = self.words[at].load(Ordering::Acquire);
            match within {
                Within::All => {}
                Within::Inside(mask) => bits &= mask.word(at),
                Within::Outside(mask) => bits &= !mask.word(at),
            }
            if step == 0 {
                bits &= u64::MAX << shift;
            } else if step == count {
                bits &= !(u64::MAX << shift);
            }
            while bits != 0 {
                let bit = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                let participant = at * PER_WORD + bit;
                if participant != except && !visit(participant) {
                    return;
                }
            }
        }
    }

    /// Takes one participant out of the set, the first found from `start`; the one taken.
    #[inline]
    pub(crate) fn take_one(&self, start: usize) -> Option<usize> {
        let count = self.words.len();
        for step in 0..count {
            let at = (start / PER_WORD + step) % count;
            let word = &self.words[at];
            let mut bits = word.load(Ordering::SeqCst);
            while bits != 0 {
                let bit = 1_u64 << bits.trailing_zeros();
                match word.compare_exchange(bits, bits & !bit, Ordering::SeqCst, Ordering::SeqCst) {
                    Ok(_) => return Some(at * PER_WORD + bit.trailing_zeros() as usize),
                    Err(now) => bits = now,
                }
            }
        }
        None
    }

    /// The word `at`, 0 past the end.
    #[inline]
    fn word(&self, at: usize) -> u64 {
        self.words
            .get(at)
            .map_or(0, |word| word.load(Ordering::Relaxed))
    }

    /// The participants in the set: a reading for the status, off the frame.
    pub(crate) fn count(&self) -> u32 {
        self.words
            .iter()
            .map(|word| word.load(Ordering::Relaxed).count_ones())
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::Ordering;

    use super::{ParticipantMask, Within};

    #[test]
    fn the_set_is_walked_from_any_start_and_wraps() {
        let mask = ParticipantMask::new(130);
        for participant in [1, 63, 64, 129] {
            assert!(mask.insert(participant, Ordering::SeqCst));
        }
        assert!(!mask.insert(64, Ordering::SeqCst));
        assert_eq!(mask.count(), 4);
        let mut seen = Vec::new();
        mask.each_from(64, 129, Within::All, |participant| {
            seen.push(participant);
            true
        });
        assert_eq!(seen, [64, 1, 63]);
        let mut seen = Vec::new();
        mask.each_from(70, usize::MAX, Within::All, |participant| {
            seen.push(participant);
            true
        });
        assert_eq!(seen, [129, 1, 63, 64]);
        assert_eq!(mask.take_one(128), Some(129));
        assert_eq!(mask.take_one(100), Some(64));
        assert!(mask.remove(1, Ordering::SeqCst));
        assert!(!mask.remove(1, Ordering::SeqCst));
        mask.insert_owned(5);
        assert!(mask.remove(5, Ordering::SeqCst));
        let within = ParticipantMask::new(130);
        within.insert(63, Ordering::SeqCst);
        let mut seen = Vec::new();
        mask.each_from(0, usize::MAX, Within::Inside(&within), |participant| {
            seen.push(participant);
            true
        });
        assert_eq!(seen, [63]);
        // Outside the set: what is left once the set is taken out.
        mask.insert(7, Ordering::SeqCst);
        let mut seen = Vec::new();
        mask.each_from(0, usize::MAX, Within::Outside(&within), |participant| {
            seen.push(participant);
            true
        });
        assert_eq!(seen, [7]);
        assert!(!mask.is_empty(Ordering::SeqCst));
    }
}
