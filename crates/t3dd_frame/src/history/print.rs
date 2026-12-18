//! The history of the fingerprints of the world of a track (`docs/design/frame.md` §3.16 point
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
    /// The steps of the window the ring holds.
    steps: NonZeroUsize,
    /// `frame.fingerprint.every_ticks`, as the copies of the world last said it.
    every: u32,
}

impl PrintHistory {
    /// The writer for `steps` steps of the window at one fingerprint every `every` steps, handed
    /// to the readers through `post`. Off the steady state: the ring is reserved here.
    pub(crate) fn new(
        steps: NonZeroUsize,
        every: u32,
        post: Arc<HistoryPost<PrintRecord>>,
    ) -> Self {
        Self {
            ring: HistoryRing::new(prints_for(steps, every), post),
            steps,
            every,
        }
    }

    /// Its ring reserved anew for `steps` steps at the interval in force. Off the steps.
    pub(crate) fn reserve_anew(&mut self, steps: NonZeroUsize) {
        self.steps = steps;
        self.ring.reserve_anew(prints_for(steps, self.every));
    }

    /// The box of this track leaves this ring: the next one numbers after it.
    pub(crate) fn retire(&self) {
        self.ring.retire();
    }

    /// The interval the copies say now. The ring keeps its room: a shorter interval than the one
    /// it was reserved for reaches back less far, until the next reserve.
    pub(crate) fn follow(&mut self, every: u32) {
        self.every = every;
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
    fn the_ring_holds_the_fingerprints_of_its_window() {
        let steps = NonZeroUsize::new(1_920).unwrap_or(NonZeroUsize::MIN);
        assert_eq!(prints_for(steps, 120).get(), 16);
        assert_eq!(prints_for(steps, 7).get(), 275);
        assert_eq!(prints_for(steps, 0).get(), 1);
    }
}
