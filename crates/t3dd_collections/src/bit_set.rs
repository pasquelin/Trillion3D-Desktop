//! A set of small numbers, one bit each, in words of 64 bits; the place of a number in such
//! words, and the walk of the bits of one word, which the sets shared between threads
//! (`AtomicBitSet`) and every word of bits of the engine take from here.

use core::fmt;
use core::hash::{Hash, Hasher};
use core::iter::FusedIterator;

/// Fixed (structure): the numbers a word of bits holds, a bit each.
pub const WORD_BITS: usize = u64::BITS as usize;

/// The word that holds `number` in a set of words of bits, and its bit in that word: the one
/// writing of this place for every set of bits of the engine.
#[inline]
pub const fn bit_place(number: usize) -> (usize, u64) {
    (number / WORD_BITS, 1 << (number % WORD_BITS))
}

/// The numbers of the bits set in one word, lowest first, each given past `base`: the one
/// writing of the walk of a word's bits (its lowest bit found, then cleared).
#[derive(Clone, Copy, Debug)]
pub struct WordOnes {
    /// The bits not yet given.
    bits: u64,
    /// The number of the lowest bit of the word.
    base: usize,
}

impl WordOnes {
    /// The bits of `bits`, numbered from `base`: a multiple of 64 (the word's first number,
    /// `word * WORD_BITS`), joined to a bit's rank without a carry; a `base` saturated to
    /// `usize::MAX` gives `usize::MAX`.
    #[inline]
    pub const fn new(bits: u64, base: usize) -> Self {
        debug_assert!(base.is_multiple_of(WORD_BITS) || base == usize::MAX);
        Self { bits, base }
    }
}

impl Iterator for WordOnes {
    type Item = usize;

    #[inline]
    fn next(&mut self) -> Option<usize> {
        if self.bits == 0 {
            return None;
        }
        let rank = self.bits.trailing_zeros() as usize;
        self.bits &= self.bits - 1;
        Some(self.base | rank)
    }

    /// Exact: the bits left.
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = self.bits.count_ones() as usize;
        (left, Some(left))
    }
}

impl ExactSizeIterator for WordOnes {}

impl FusedIterator for WordOnes {}

/// A set of numbers from zero, a bit each. Its words are kept: removing or clearing never
/// gives memory back, and setting a bit under the capacity never allocates. Setting a bit
/// past it grows the set. Two sets with the same members are equal whatever their capacity.
#[derive(Clone, Default)]
pub struct BitSet {
    words: Vec<u64>,
}

impl BitSet {
    /// An empty set, without room.
    pub const fn new() -> Self {
        Self { words: Vec::new() }
    }

    /// An empty set with room for the numbers under `bits`, reserved now.
    pub fn with_capacity(bits: usize) -> Self {
        Self {
            words: vec![0; bits.div_ceil(WORD_BITS)],
        }
    }

    /// The numbers the set holds without growing: a multiple of 64.
    pub fn capacity(&self) -> usize {
        self.words.len() * WORD_BITS
    }

    /// Adds `bit`; whether it was absent. Grows the set when `bit` is past its capacity.
    #[inline]
    pub fn insert(&mut self, bit: usize) -> bool {
        let (word, mask) = bit_place(bit);
        if word >= self.words.len() {
            self.grow_to(word + 1);
        }
        let was_absent = self.words[word] & mask == 0;
        self.words[word] |= mask;
        was_absent
    }

    /// Makes room for the numbers under `bits`: none of them allocates from here on.
    #[inline]
    pub fn reserve(&mut self, bits: usize) {
        let words = bits.div_ceil(WORD_BITS);
        if words > self.words.len() {
            self.grow_to(words + 1);
        }
    }

    /// The cold path of `insert` and of `reserve`: a number past the capacity.
    #[cold]
    #[inline(never)]
    fn grow_to(&mut self, words: usize) {
        self.words.resize(words, 0);
    }

    /// Removes `bit`; whether it was present.
    #[inline]
    pub fn remove(&mut self, bit: usize) -> bool {
        let (word, mask) = bit_place(bit);
        match self.words.get_mut(word) {
            Some(slot) => {
                let was_present = *slot & mask != 0;
                *slot &= !mask;
                was_present
            }
            None => false,
        }
    }

    /// Whether `bit` is in the set.
    #[inline]
    pub fn contains(&self, bit: usize) -> bool {
        let (word, mask) = bit_place(bit);
        self.words.get(word).is_some_and(|slot| slot & mask != 0)
    }

    /// Removes every number; the capacity is kept.
    pub fn clear(&mut self) {
        self.words.fill(0);
    }

    /// How many numbers the set holds.
    pub fn len(&self) -> usize {
        ones_in(&self.words)
    }

    /// Whether the set holds no number.
    pub fn is_empty(&self) -> bool {
        self.words.iter().all(|&word| word == 0)
    }

    /// The numbers of the set, in increasing order.
    pub fn iter(&self) -> Ones<'_> {
        Ones::over(&self.words)
    }

    /// Adds every number of `other`; grows when `other` reaches past the capacity.
    pub fn union_with(&mut self, other: &BitSet) {
        let used = other.used_words();
        if used > self.words.len() {
            self.grow_to(used);
        }
        for (word, &theirs) in self.words.iter_mut().zip(&other.words[..used]) {
            *word |= theirs;
        }
    }

    /// Keeps only the numbers also in `other`.
    pub fn intersect_with(&mut self, other: &BitSet) {
        let common = self.words.len().min(other.words.len());
        for (word, &theirs) in self.words.iter_mut().zip(&other.words) {
            *word &= theirs;
        }
        self.words[common..].fill(0);
    }

    /// Removes the numbers that are in `other`.
    pub fn difference_with(&mut self, other: &BitSet) {
        for (word, &theirs) in self.words.iter_mut().zip(&other.words) {
            *word &= !theirs;
        }
    }

    /// Whether every number of the set is in `other`.
    pub fn is_subset(&self, other: &BitSet) -> bool {
        let common = self.words.len().min(other.words.len());
        self.words
            .iter()
            .zip(&other.words)
            .all(|(&mine, &theirs)| mine & !theirs == 0)
            && self.words[common..].iter().all(|&word| word == 0)
    }

    /// Whether the set and `other` hold no number in common.
    pub fn is_disjoint(&self, other: &BitSet) -> bool {
        self.words
            .iter()
            .zip(&other.words)
            .all(|(&mine, &theirs)| mine & theirs == 0)
    }

    /// The words up to the last that holds a number.
    fn used_words(&self) -> usize {
        self.words
            .iter()
            .rposition(|&word| word != 0)
            .map_or(0, |last| last + 1)
    }
}

impl PartialEq for BitSet {
    fn eq(&self, other: &Self) -> bool {
        let used = self.used_words();
        used == other.used_words() && self.words[..used] == other.words[..used]
    }
}

impl Eq for BitSet {}

impl Hash for BitSet {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.words[..self.used_words()].hash(state);
    }
}

impl fmt::Debug for BitSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

impl<'a> IntoIterator for &'a BitSet {
    type Item = usize;
    type IntoIter = Ones<'a>;

    fn into_iter(self) -> Ones<'a> {
        self.iter()
    }
}

/// The numbers of a set, in increasing order.
#[derive(Clone, Debug)]
pub struct Ones<'a> {
    words: &'a [u64],
    /// The word being read.
    at: usize,
    /// Its bits not yet given.
    current: WordOnes,
}

impl<'a> Ones<'a> {
    /// The numbers of the bits set in `words`, in increasing order, word `w` holding the numbers
    /// from `w * WORD_BITS`: the one writing of the walk of a run of words of bits, a `BitSet`'s
    /// (`BitSet::iter`) or any other.
    #[inline]
    pub fn over(words: &'a [u64]) -> Self {
        Self {
            words,
            at: 0,
            current: WordOnes::new(words.first().copied().unwrap_or(0), 0),
        }
    }
}

impl Iterator for Ones<'_> {
    type Item = usize;

    #[inline]
    fn next(&mut self) -> Option<usize> {
        loop {
            if let Some(number) = self.current.next() {
                return Some(number);
            }
            self.at += 1;
            self.current = WordOnes::new(*self.words.get(self.at)?, self.at * WORD_BITS);
        }
    }

    /// Exact: the bits left in the word being read, and those of the words after it.
    fn size_hint(&self) -> (usize, Option<usize>) {
        let after = ones_in(self.words.get(self.at + 1..).unwrap_or_default());
        let left = self.current.len() + after;
        (left, Some(left))
    }
}

/// The bits set in `words`.
fn ones_in(words: &[u64]) -> usize {
    words.iter().map(|word| word.count_ones() as usize).sum()
}

impl ExactSizeIterator for Ones<'_> {}

impl FusedIterator for Ones<'_> {}

#[cfg(test)]
mod tests {
    use super::{BitSet, Ones, WORD_BITS, WordOnes};

    #[test]
    fn the_bits_of_a_word_are_walked_lowest_first() {
        let ones = WordOnes::new((1 << 63) | (1 << 5) | 1, 128);
        assert_eq!(ones.len(), 3);
        assert_eq!(ones.collect::<Vec<_>>(), [128, 133, 191]);
        assert_eq!(WordOnes::new(0, 0).next(), None);
        assert_eq!(WordOnes::new(u64::MAX, 0).count(), WORD_BITS);
        // A base saturated: every bit gives the last number.
        assert!(WordOnes::new(0b11, usize::MAX).all(|number| number == usize::MAX));
    }

    /// A run of words is walked in increasing order, past its empty words, to its last bit.
    #[test]
    fn the_bits_of_a_run_of_words_are_walked_in_order() {
        assert_eq!(Ones::over(&[]).next(), None);
        let words = [0b101, 0, 1 << 63, 0];
        let ones = Ones::over(&words);
        assert_eq!(ones.len(), 3);
        assert_eq!(ones.collect::<Vec<_>>(), [0, 2, 191]);
    }

    #[test]
    fn room_reserved_keeps_the_numbers() {
        let mut set = BitSet::new();
        set.insert(3);
        set.reserve(130);
        assert_eq!(set.capacity(), 3 * WORD_BITS);
        set.reserve(1);
        assert_eq!(set.capacity(), 3 * WORD_BITS);
        assert!(set.iter().eq([3]));
    }

    #[test]
    fn bits_are_set_read_and_cleared() {
        let mut set = BitSet::with_capacity(100);
        assert_eq!(set.capacity(), 128);
        assert!(set.insert(0));
        assert!(set.insert(63));
        assert!(set.insert(64));
        assert!(!set.insert(64));
        assert!(set.contains(63) && set.contains(64) && !set.contains(65));
        assert!(!set.contains(10_000));
        assert_eq!(set.len(), 3);
        assert_eq!(set.iter().collect::<Vec<_>>(), [0, 63, 64]);
        let mut ones = set.iter();
        assert_eq!(ones.len(), 3);
        assert_eq!(ones.next(), Some(0));
        assert_eq!(ones.len(), 2);
        assert_eq!(ones.by_ref().count(), 2);
        assert_eq!((ones.next(), ones.next(), ones.len()), (None, None, 0));
        assert!(set.remove(63));
        assert!(!set.remove(63));
        assert!(!set.remove(10_000));
        set.clear();
        assert!(set.is_empty());
        assert_eq!(set.capacity(), 128);
    }

    #[test]
    fn a_bit_past_the_capacity_grows_the_set() {
        let mut set = BitSet::new();
        assert!(set.insert(200));
        assert_eq!(set.capacity(), 256);
        assert_eq!(set.iter().collect::<Vec<_>>(), [200]);
    }

    #[test]
    fn set_operations_follow_their_members() {
        let mut left = BitSet::new();
        let mut right = BitSet::with_capacity(512);
        for bit in [1, 5, 70] {
            left.insert(bit);
        }
        for bit in [5, 70, 300] {
            right.insert(bit);
        }
        let mut union = left.clone();
        union.union_with(&right);
        assert_eq!(union.iter().collect::<Vec<_>>(), [1, 5, 70, 300]);
        let mut both = left.clone();
        both.intersect_with(&right);
        assert_eq!(both.iter().collect::<Vec<_>>(), [5, 70]);
        let mut only_left = left.clone();
        only_left.difference_with(&right);
        assert_eq!(only_left.iter().collect::<Vec<_>>(), [1]);
        assert!(both.is_subset(&left) && both.is_subset(&right));
        assert!(!left.is_subset(&right));
        assert!(only_left.is_disjoint(&right));
        assert!(!left.is_disjoint(&right));
    }

    #[test]
    fn equal_members_are_equal_whatever_the_capacity() {
        use core::hash::BuildHasher;
        let mut small = BitSet::new();
        let mut large = BitSet::with_capacity(4096);
        small.insert(3);
        large.insert(3);
        assert_eq!(small, large);
        let hash = crate::FastHash::default();
        assert_eq!(hash.hash_one(&small), hash.hash_one(&large));
        large.insert(4000);
        assert_ne!(small, large);
    }
}
