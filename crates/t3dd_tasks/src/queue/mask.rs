//! A set of participants, one bit each, a word of 64 bits per slice of 64 participants, each
//! word on its own line (§3.6, §3.9): the participants whose queue of a band may hold work,
//! the sleepers of a family. A band without work is told by one read per word, not by
//! walking the queues: one read up to 64 participants, one more per slice of 64.

use core::sync::atomic::{AtomicU64, Ordering};

use t3dd_alloc::CacheAligned;

use super::HALF_WORD;

/// Participants in a word: a bit each.
const PER_WORD: usize = u64::BITS as usize;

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
        let mut at = self.first_word(start);
        // The first word is walked in two parts: from `start` on, then, at a last step, the
        // bits before `start` — none when `start` begins a word, and the word is not read
        // again.
        let shift = start % PER_WORD;
        let steps = count + usize::from(shift != 0);
        for step in 0..steps {
            if step > 0 {
                at = self.next_word(at);
            }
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

    /// A start for a walk of the set drawn at random among its bits, `except` left out, every
    /// bit with the same chance (§3.6): one read per word, no division, no allocation. With a
    /// domain, two starts in the same pass, one among the bits inside the domain and one
    /// among those outside; without, the one start among all the bits is `rest`. A part
    /// without a bit when read has no start: an empty set gives none at all.
    ///
    /// `domain` finds the domain, and is called once, at the first word with bits: an empty
    /// set costs its read alone, never the search of the domain.
    ///
    /// Each word with bits replaces the word kept so far with the chance of its bits among
    /// those counted so far (a draw of a reservoir, weighed by a multiplication and a shift);
    /// the start is then the bit of a random rank in the word kept. `draw` gives 64 random
    /// bits a call, of which the high 32 are used; it is called once per word with bits in
    /// each part, past the first word of that part — with a domain, one word can call it for
    /// both parts — and once per start.
    #[inline]
    pub(crate) fn random_starts<'d>(
        &self,
        except: usize,
        domain: impl FnOnce() -> Option<&'d Self>,
        mut draw: impl FnMut() -> u64,
    ) -> RandomStarts {
        let (except_word, except_bit) = Self::place(except);
        let mut inside = Reservoir::default();
        let mut rest = Reservoir::default();
        let mut find = Some(domain);
        let mut domain = None;
        for (at, word) in self.words.iter().enumerate() {
            let mut bits = word.load(Ordering::Acquire);
            if at == except_word {
                bits &= !except_bit;
            }
            if bits == 0 {
                continue;
            }
            if let Some(find) = find.take() {
                domain = find();
            }
            match domain {
                Some(domain) => {
                    let near = domain.word(at);
                    inside.offer(at, bits & near, &mut draw);
                    rest.offer(at, bits & !near, &mut draw);
                }
                None => rest.offer(at, bits, &mut draw),
            }
        }
        RandomStarts {
            inside: inside.start(&mut draw),
            rest: rest.start(&mut draw),
        }
    }

    /// Takes one participant out of the set: the lowest set bit of the first word with bits,
    /// from the word of `start` and wrapping, wherever `start` falls in its word; the one
    /// taken.
    #[inline]
    pub(crate) fn take_one(&self, start: usize) -> Option<usize> {
        let mut at = self.first_word(start);
        for step in 0..self.words.len() {
            if step > 0 {
                at = self.next_word(at);
            }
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

    /// The word a walk from `start` begins with: the word of `start`, wrapped to the set. A
    /// start within the set, the case of every walk of a steal, costs no division.
    #[inline]
    fn first_word(&self, start: usize) -> usize {
        let at = start / PER_WORD;
        if at < self.words.len() {
            at
        } else {
            at % self.words.len()
        }
    }

    /// The word after `at` in a walk, back to the first past the last: no division.
    #[inline]
    fn next_word(&self, at: usize) -> usize {
        let next = at + 1;
        if next == self.words.len() { 0 } else { next }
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

/// The random starts of a walk: one inside a domain, one for the rest (all the bits without
/// a domain); none for a part without a bit when read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct RandomStarts {
    /// Among the bits inside the domain.
    pub(crate) inside: Option<usize>,
    /// Among the other bits: all of them without a domain.
    pub(crate) rest: Option<usize>,
}

impl RandomStarts {
    /// Whether no part had a bit: nothing to walk.
    #[inline]
    pub(crate) fn is_none(self) -> bool {
        self.inside.is_none() && self.rest.is_none()
    }
}

/// A draw of one bit among a stream of words, every bit with the same chance.
#[derive(Default)]
struct Reservoir {
    /// The bits counted so far.
    total: u64,
    /// The word kept: its place and its bits.
    kept: Option<(usize, u64)>,
}

impl Reservoir {
    /// Offers the word `at` and its `bits`: kept with the chance of its bits among all those
    /// counted so far.
    #[inline]
    fn offer(&mut self, at: usize, bits: u64, draw: &mut impl FnMut() -> u64) {
        let count = u64::from(bits.count_ones());
        if count == 0 {
            return;
        }
        self.total += count;
        if self.kept.is_none() || below(draw(), self.total) < count {
            self.kept = Some((at, bits));
        }
    }

    /// The start drawn: a bit of random rank in the word kept.
    #[inline]
    fn start(&self, draw: &mut impl FnMut() -> u64) -> Option<usize> {
        let (at, bits) = self.kept?;
        let rank = below(draw(), u64::from(bits.count_ones()));
        Some(at * PER_WORD + nth_bit(bits, rank))
    }
}

/// A number below `bound` from the high 32 bits of `random`, by a multiplication and a
/// shift, no division: `bound` stays far below 2^32 (participants), so the bias is below
/// `bound / 2^32`.
#[inline]
fn below(random: u64, bound: u64) -> u64 {
    ((random >> HALF_WORD) * bound) >> HALF_WORD
}

/// Fixed (math): the shift that halves the part of a word searched at each step of the
/// search of a bit.
const HALVING: u32 = 1;

/// The place of the bit of rank `rank` (from the lowest, from 0) among the bits of `bits`,
/// which holds more than `rank`: a binary search on the halves of the word, one count of
/// bits per halving, whatever the rank.
#[inline]
fn nth_bit(bits: u64, rank: u64) -> usize {
    let (mut bits, mut rank, mut at) = (bits, rank, 0_u32);
    let mut half = HALF_WORD;
    while half > 0 {
        let low = bits & ((1_u64 << half) - 1);
        let below_half = u64::from(low.count_ones());
        if rank < below_half {
            bits = low;
        } else {
            rank -= below_half;
            bits >>= half;
            at += half;
        }
        half >>= HALVING;
    }
    at as usize
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::Ordering;

    use super::{PER_WORD, ParticipantMask, RandomStarts, Within, nth_bit};

    /// The bit of each rank is found, in a full word, a sparse one, and at both ends.
    #[test]
    fn the_bit_of_a_rank_is_found() {
        for bits in [
            u64::MAX,
            1,
            1 << 63,
            0b1010_0110,
            (1 << 40) | (1 << 3) | (1 << 63),
        ] {
            let mut walk = bits;
            let mut rank = 0;
            while walk != 0 {
                assert_eq!(nth_bit(bits, rank), walk.trailing_zeros() as usize);
                walk &= walk - 1;
                rank += 1;
            }
        }
    }

    /// The starts are drawn among the bits of their part, the excepted bit left out; an
    /// empty part has none.
    #[test]
    fn the_starts_are_drawn_within_their_part() {
        let mask = ParticipantMask::new(130);
        let domain = ParticipantMask::new(130);
        for participant in [2, 70, 129] {
            mask.insert(participant, Ordering::SeqCst);
        }
        domain.insert(70, Ordering::SeqCst);
        domain.insert(5, Ordering::SeqCst);
        let mut seed = 0x1234_5678_9ABC_DEF1_u64;
        let mut draw = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..64 {
            let starts = mask.random_starts(129, || Some(&domain), &mut draw);
            assert_eq!(starts.inside, Some(70));
            assert_eq!(starts.rest, Some(2));
            let all = mask.random_starts(usize::MAX, || None, &mut draw);
            assert_eq!(all.inside, None);
            assert!(matches!(all.rest, Some(2 | 70 | 129)));
        }
        mask.remove(70, Ordering::SeqCst);
        let starts = mask.random_starts(129, || Some(&domain), &mut draw);
        assert_eq!(starts.inside, None);
        assert!(!starts.is_none());
        mask.remove(2, Ordering::SeqCst);
        let starts = mask.random_starts(129, || Some(&domain), &mut draw);
        assert_eq!(
            starts,
            RandomStarts {
                inside: None,
                rest: None
            }
        );
        assert!(starts.is_none());
    }

    /// The domain is looked up once, at the first word with bits: never for an empty set, nor
    /// for a set whose only bit is the one left out.
    #[test]
    fn the_domain_is_looked_up_only_for_a_set_with_bits() {
        let mask = ParticipantMask::new(130);
        let domain = ParticipantMask::new(130);
        let lookups = core::cell::Cell::new(0);
        // Both closures hold shared borrows only: each call takes a copy.
        let draw = || u64::MAX;
        let find = || {
            lookups.set(lookups.get() + 1);
            Some(&domain)
        };
        assert!(mask.random_starts(usize::MAX, find, draw).is_none());
        mask.insert(129, Ordering::SeqCst);
        assert!(mask.random_starts(129, find, draw).is_none());
        assert_eq!(lookups.get(), 0);
        for participant in [3, 64, 100] {
            mask.insert(participant, Ordering::SeqCst);
        }
        assert!(!mask.random_starts(129, find, draw).is_none());
        assert_eq!(lookups.get(), 1);
    }

    /// The walk as it was written with a division per word: the reference of the order.
    fn walk_by_division(mask: &ParticipantMask, start: usize, except: usize) -> Vec<usize> {
        let count = mask.words.len();
        let first_word = (start / PER_WORD) % count;
        let shift = start % PER_WORD;
        let mut seen = Vec::new();
        for step in 0..count + usize::from(shift != 0) {
            let at = (first_word + step) % count;
            let mut bits = mask.word(at);
            if step == 0 {
                bits &= u64::MAX << shift;
            } else if step == count {
                bits &= !(u64::MAX << shift);
            }
            while bits != 0 {
                let participant = at * PER_WORD + bits.trailing_zeros() as usize;
                bits &= bits - 1;
                if participant != except {
                    seen.push(participant);
                }
            }
        }
        seen
    }

    /// The takes as they were written with a division per word: the reference of the order.
    fn take_by_division(mask: &ParticipantMask, start: usize) -> Option<usize> {
        let count = mask.words.len();
        (0..count).find_map(|step| {
            let at = (start / PER_WORD + step) % count;
            let bits = mask.word(at);
            (bits != 0).then(|| {
                let participant = at * PER_WORD + bits.trailing_zeros() as usize;
                mask.remove(participant, Ordering::SeqCst);
                participant
            })
        })
    }

    /// The walks without a division visit the bits in exactly the order of the walks with
    /// one, from every start, inside the set and past it, for a set of one word and of three.
    #[test]
    fn the_walks_keep_their_order_without_a_division() {
        let cases: [(usize, &[usize]); 3] = [
            (40, &[0, 5, 39]),
            (130, &[1, 63, 64, 100, 129]),
            (192, &[0, 130, 191]),
        ];
        for (participants, set) in cases {
            let fill = |mask: &ParticipantMask| {
                for &place in set {
                    mask.insert(place, Ordering::SeqCst);
                }
            };
            let mask = ParticipantMask::new(participants);
            fill(&mask);
            let span = 3 * mask.words.len() * PER_WORD;
            for start in 0..span {
                for except in [usize::MAX, set[0], set[set.len() - 1]] {
                    let mut seen = Vec::new();
                    mask.each_from(start, except, Within::All, |participant| {
                        seen.push(participant);
                        true
                    });
                    assert_eq!(seen, walk_by_division(&mask, start, except), "from {start}");
                }
                let (taken, reference) = (
                    ParticipantMask::new(participants),
                    ParticipantMask::new(participants),
                );
                fill(&taken);
                fill(&reference);
                loop {
                    let one = taken.take_one(start);
                    assert_eq!(one, take_by_division(&reference, start), "from {start}");
                    if one.is_none() {
                        break;
                    }
                }
            }
        }
    }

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
