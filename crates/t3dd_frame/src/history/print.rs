//! The history of the fingerprints of the world of a track (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md` §3.16 point
//! 10, `frame.fingerprint.every_ticks`): node 10 takes the fingerprint `layout` of the world at
//! the end of each step whose number the interval divides, and writes it with its step, so that
//! a replay compares its own with them. The ring is reserved with the ring of the steps, for the
//! fingerprints of its window at the interval then in force; at 0, one record, never written.

use core::num::NonZeroUsize;
use std::sync::Arc;

use t3dd_base::TickIndex;
use t3dd_collections::{CONTENT_HASH_BYTES, ContentHash, FixedRecord};
use t3dd_ecs::{FingerprintForm, World};

use super::{HistoryPost, HistoryRing};

/// Fixed (format): the bytes of the hash in one word of a record.
const WORD_BYTES: usize = 8;

/// Fixed (format): the words of the hash in a record of `t3dd.frame.fingerprint.v1`.
const HASH_WORDS: usize = CONTENT_HASH_BYTES / WORD_BYTES;

/// One record of the history of the fingerprints (`t3dd.frame.fingerprint.v1`, five words): the
/// step, then the hash of the world at its end, in four little-endian words.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PrintRecord {
    /// The step at whose end the fingerprint was taken.
    pub(crate) tick: u64,
    /// The fingerprint `layout` of the world.
    pub(crate) hash: ContentHash,
}

impl FixedRecord for PrintRecord {
    /// Fixed (format): the words of a record of `t3dd.frame.fingerprint.v1`.
    const WORDS: usize = 1 + HASH_WORDS;
    type Words = [u64; Self::WORDS];
    const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

    fn to_words(&self, out: &mut [u64]) {
        let mut words = Self::EMPTY_WORDS;
        words[0] = self.tick;
        let (parts, _) = self.hash.0.as_chunks::<WORD_BYTES>();
        for (word, part) in words.iter_mut().skip(1).zip(parts) {
            *word = u64::from_le_bytes(*part);
        }
        for (out, word) in out.iter_mut().zip(words) {
            *out = word;
        }
    }

    fn from_words(words: &[u64]) -> Self {
        let mut hash = [0_u8; CONTENT_HASH_BYTES];
        let (parts, _) = hash.as_chunks_mut::<WORD_BYTES>();
        for (part, word) in parts.iter_mut().zip(words.iter().skip(1)) {
            *part = word.to_le_bytes();
        }
        Self {
            tick: words.first().copied().unwrap_or_default(),
            hash: ContentHash(hash),
        }
    }
}

/// The records a ring of fingerprints holds for `steps` steps at one fingerprint every `every`
/// steps: ⌈`steps` ÷ `every`⌉, one at 0.
fn prints_for(steps: NonZeroUsize, every: u32) -> NonZeroUsize {
    match usize::try_from(every).ok().and_then(NonZeroUsize::new) {
        Some(every) => {
            NonZeroUsize::new(steps.get().div_ceil(every.get())).unwrap_or(NonZeroUsize::MIN)
        }
        None => NonZeroUsize::MIN,
    }
}

/// The writer of the history of the fingerprints of a track, with the interval its copies say.
pub(crate) struct PrintHistory {
    ring: HistoryRing<PrintRecord>,
    /// `frame.fingerprint.every_ticks`, as the copies of the world last said it.
    every: u32,
    /// The steps of the window the ring was reserved for.
    steps: NonZeroUsize,
    /// The records the ring holds.
    room: NonZeroUsize,
    /// The interval in force asks more records than the ring holds: the next lot of service, or
    /// the next opening of a boundary, reserves it anew (`reserve_short`).
    short: bool,
}

impl PrintHistory {
    /// The writer for `steps` steps of the window at one fingerprint every `every` steps, handed
    /// to the readers through `post`. Off the steady state: the ring is reserved here.
    pub(crate) fn new(
        steps: NonZeroUsize,
        every: u32,
        post: Arc<HistoryPost<PrintRecord>>,
    ) -> Self {
        let room = prints_for(steps, every);
        Self {
            ring: HistoryRing::new(room, post),
            every,
            steps,
            room,
            short: false,
        }
    }

    /// Its ring reserved anew for `steps` steps at the interval in force. Off the steps.
    pub(crate) fn reserve_anew(&mut self, steps: NonZeroUsize) {
        self.steps = steps;
        self.room = prints_for(steps, self.every);
        self.ring.reserve_anew(self.room);
        self.short = false;
    }

    /// Its ring reserved anew for its window when the interval in force asks more records than
    /// it holds: node S6, in a lot of service, or the opening of a boundary; off the steps
    /// either way. Whether it reserved.
    pub(crate) fn reserve_short(&mut self) -> bool {
        if !self.short {
            return false;
        }
        self.reserve_anew(self.steps);
        true
    }

    /// The interval in force and the records its ring holds.
    #[cfg(test)]
    pub(crate) const fn shape(&self) -> (u32, NonZeroUsize) {
        (self.every, self.room)
    }

    /// The box of this track leaves this ring: the next one numbers after it.
    pub(crate) fn retire(&self) {
        self.ring.retire();
    }

    /// The interval the copies say now. An interval that asks more records than the ring holds
    /// (a shorter one, or one that leaves 0) reaches back less far until the next lot of service
    /// or the next opening of a boundary reserves the ring anew: whether one must. No
    /// allocation.
    pub(crate) fn follow(&mut self, every: u32) -> bool {
        self.every = every;
        self.short = prints_for(self.steps, every) > self.room;
        self.short
    }

    /// The end of step `tick` in `world`: its fingerprint written when the interval divides
    /// `tick`. One division per step; the walk of the world, which allocates nothing once its
    /// room has grown, only at those steps. A fingerprint the world refuses (a borrow held)
    /// leaves no record: the reader sees a step missing, never a false one.
    #[inline]
    pub(crate) fn note(&mut self, tick: TickIndex, world: &World) {
        if self.every == 0 || !tick.0.is_multiple_of(u64::from(self.every)) {
            return;
        }
        if let Ok(hash) = world.fingerprint(FingerprintForm::Layout) {
            self.ring.push(PrintRecord { tick: tick.0, hash });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fingerprint_record_round_trips_its_words() {
        let mut hash = [0_u8; CONTENT_HASH_BYTES];
        for (at, byte) in hash.iter_mut().enumerate() {
            *byte = u8::try_from(at).unwrap_or(u8::MAX).wrapping_mul(7);
        }
        let record = PrintRecord {
            tick: 1_234,
            hash: ContentHash(hash),
        };
        let mut words = PrintRecord::EMPTY_WORDS;
        record.to_words(&mut words);
        assert_eq!(PrintRecord::from_words(&words), record);
    }

    #[test]
    fn an_interval_that_leaves_zero_reserves_the_ring_anew() {
        let post = Arc::new(HistoryPost::new());
        let steps = NonZeroUsize::new(8).unwrap_or(NonZeroUsize::MIN);
        let mut prints = PrintHistory::new(steps, 0, Arc::clone(&post));
        // From 0 to every step: the ring of one record asks a reserve anew, off the steps.
        assert!(prints.follow(1));
        assert!(prints.reserve_short());
        assert!(!prints.reserve_short(), "reserved once");
        for tick in 0..8 {
            prints.ring.push(PrintRecord {
                tick,
                hash: ContentHash([0; CONTENT_HASH_BYTES]),
            });
        }
        let mut kept = 0;
        let _ = post.read(None, 64, |_, _| kept += 1);
        assert_eq!(kept, 8, "the window of every step kept");
        // A longer interval asks less than the ring holds: nothing to reserve.
        assert!(!prints.follow(2));
    }

    #[test]
    fn the_ring_holds_the_fingerprints_of_its_window() {
        let steps = NonZeroUsize::new(1_920).unwrap_or(NonZeroUsize::MIN);
        assert_eq!(prints_for(steps, 120).get(), 16);
        assert_eq!(prints_for(steps, 7).get(), 275);
        assert_eq!(prints_for(steps, 0).get(), 1);
    }
}
