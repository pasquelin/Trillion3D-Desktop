//! Sets of small numbers shared between threads, one bit each, in atomic words of 64 bits: the
//! word (`AtomicBits`), whose every change says what it found, and the set of words reserved
//! once (`AtomicBitSet`). The place of a number and the walk of a word's bits are those of
//! `BitSet` (`bit_place`, `WordOnes`). Each operation takes the order of memory its caller
//! proves its exchanges with: the type chooses none. A read, and a `compare_exchange` that
//! fails, take the reading part of that order (`read_order`); only the guard of a change made
//! if a bit is found up or down reads relaxed. Nothing here allocates once made, nor waits.

use core::sync::atomic::{AtomicU64, Ordering};

use crate::bit_set::bit_place;

/// A word of 64 bits shared between threads, a bit per number of its word: raised by an atomic
/// « or », lowered by an atomic « and », taken whole by an exchange for zero. A bit is given as
/// its mask in the word (`bit_place`); a mask of several bits changes them all at once.
#[derive(Debug, Default)]
#[repr(transparent)]
pub struct AtomicBits(AtomicU64);

impl AtomicBits {
    /// A word with every bit down.
    pub const fn new() -> Self {
        Self(AtomicU64::new(0))
    }

    /// Raises the bits of `bit` (one `fetch_or` in `order`); whether one of them was up.
    #[inline]
    pub fn raise(&self, bit: u64, order: Ordering) -> bool {
        self.0.fetch_or(bit, order) & bit != 0
    }

    /// Lowers the bits of `bit` (one `fetch_and` in `order`); whether one of them was up.
    #[inline]
    pub fn lower(&self, bit: u64, order: Ordering) -> bool {
        self.0.fetch_and(!bit, order) & bit != 0
    }

    /// Raises `bit` (in `order`) only if a relaxed read finds it down: a writer that alone
    /// raises and lowers its bit pays no read-modify-write on a shared line while it is up.
    #[inline]
    pub fn raise_if_down(&self, bit: u64, order: Ordering) {
        if self.0.load(Ordering::Relaxed) & bit == 0 {
            self.0.fetch_or(bit, order);
        }
    }

    /// Lowers `bit` (in `order`) only if a relaxed read finds it up: no read-modify-write on a
    /// shared line while it is down.
    #[inline]
    pub fn lower_if_up(&self, bit: u64, order: Ordering) {
        if self.0.load(Ordering::Relaxed) & bit != 0 {
            self.0.fetch_and(!bit, order);
        }
    }

    /// The bits of the word, read in the reading part of `order` (`read_order`): a writing
    /// order never fails here.
    #[inline]
    pub fn load(&self, order: Ordering) -> u64 {
        self.0.load(read_order(order))
    }

    /// The bits of the word, all lowered by one exchange for zero in `order`: each bit up is
    /// given to one taker alone.
    #[inline]
    pub fn take(&self, order: Ordering) -> u64 {
        self.0.swap(0, order)
    }

    /// Takes the lowest bit up out of the word, exchanged in `order` until no other writer came
    /// between, read (first and on a failed exchange) in the reading part of `order`
    /// (`read_order`); its rank in the word, none when the word is found empty.
    #[inline]
    pub fn take_lowest(&self, order: Ordering) -> Option<usize> {
        let read = read_order(order);
        let mut bits = self.0.load(read);
        while bits != 0 {
            let rank = bits.trailing_zeros();
            match self
                .0
                .compare_exchange(bits, bits & !(1 << rank), order, read)
            {
                Ok(_) => return Some(rank as usize),
                Err(now) => bits = now,
            }
        }
        None
    }
}

/// The part of `order` a read can take: a read neither publishes nor accepts a writing order,
/// so `AcqRel` reads in `Acquire` and `Release` in `Relaxed`; the others are kept. The one
/// writing of this choice, for every read of the words below and the failure of an exchange.
#[inline]
const fn read_order(order: Ordering) -> Ordering {
    match order {
        Ordering::AcqRel => Ordering::Acquire,
        Ordering::Release => Ordering::Relaxed,
        other => other,
    }
}

/// A set of the numbers under a capacity fixed at creation, a bit each, shared between threads:
/// its words are reserved once and packed side by side, never grown, never given back. A
/// number past its last word is never held: it is neither raised nor lowered. The capacity is
/// rounded up to whole words: a number past the capacity but within the last word is held.
#[derive(Debug)]
pub struct AtomicBitSet {
    words: Box<[AtomicBits]>,
}

impl AtomicBitSet {
    /// An empty set for the numbers under `numbers`: a word per 64, reserved now.
    pub fn with_capacity(numbers: usize) -> Self {
        Self {
            words: (0..numbers.div_ceil(crate::bit_set::WORD_BITS))
                .map(|_| AtomicBits::new())
                .collect(),
        }
    }

    /// Raises `number` in `order`; whether it was up already, true past the last word, where no
    /// bit is ever raised.
    #[inline]
    pub fn raise(&self, number: usize, order: Ordering) -> bool {
        let (word, bit) = bit_place(number);
        self.words
            .get(word)
            .is_none_or(|word| word.raise(bit, order))
    }

    /// Lowers `number` in `order`; whether it was up, false past the last word.
    #[inline]
    pub fn lower(&self, number: usize, order: Ordering) -> bool {
        let (word, bit) = bit_place(number);
        self.words
            .get(word)
            .is_some_and(|word| word.lower(bit, order))
    }

    /// Raises `number` in `order` only if a relaxed read finds it down
    /// (`AtomicBits::raise_if_down`).
    #[inline]
    pub fn raise_if_down(&self, number: usize, order: Ordering) {
        let (word, bit) = bit_place(number);
        if let Some(word) = self.words.get(word) {
            word.raise_if_down(bit, order);
        }
    }

    /// Whether `number` is up, read in the reading part of `order` (`read_order`); false past
    /// the last word.
    #[inline]
    pub fn is_up(&self, number: usize, order: Ordering) -> bool {
        let (word, bit) = bit_place(number);
        self.words
            .get(word)
            .is_some_and(|word| word.load(order) & bit != 0)
    }

    /// The word `at` (the numbers from `at * WORD_BITS`), none past the last word: for a caller
    /// that keeps the place of its number (`bit_place`).
    #[inline]
    pub fn word(&self, at: usize) -> Option<&AtomicBits> {
        self.words.get(at)
    }

    /// The words of the set, in the order of their numbers: for a walk (`WordOnes`).
    #[inline]
    pub fn words(&self) -> &[AtomicBits] {
        &self.words
    }
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::Ordering;

    use super::{AtomicBitSet, AtomicBits, read_order};
    use crate::{Ones, WordOnes, bit_place};

    #[test]
    fn a_word_says_what_each_change_found() {
        let word = AtomicBits::new();
        assert!(!word.raise(1 << 3, Ordering::SeqCst));
        assert!(word.raise(1 << 3, Ordering::SeqCst));
        word.raise_if_down(1 << 63, Ordering::SeqCst);
        word.raise_if_down(1 << 63, Ordering::SeqCst);
        assert_eq!(word.load(Ordering::SeqCst), (1 << 3) | (1 << 63));
        assert_eq!(word.take_lowest(Ordering::SeqCst), Some(3));
        assert!(word.lower(1 << 63, Ordering::SeqCst));
        assert!(!word.lower(1 << 63, Ordering::SeqCst));
        assert_eq!(word.take_lowest(Ordering::SeqCst), None);
        word.raise((1 << 7) | (1 << 9), Ordering::SeqCst);
        word.lower_if_up(1 << 8, Ordering::SeqCst);
        word.lower_if_up(1 << 7, Ordering::SeqCst);
        assert_eq!(word.take(Ordering::SeqCst), 1 << 9);
        assert_eq!(word.load(Ordering::SeqCst), 0);
    }

    /// A writing order is read in its reading part: no read panics, whatever the caller gives.
    #[test]
    fn a_writing_order_reads_in_its_reading_part() {
        assert_eq!(read_order(Ordering::AcqRel), Ordering::Acquire);
        assert_eq!(read_order(Ordering::Release), Ordering::Relaxed);
        for order in [Ordering::Relaxed, Ordering::Acquire, Ordering::SeqCst] {
            assert_eq!(read_order(order), order);
        }
        let set = AtomicBitSet::with_capacity(64);
        for order in [Ordering::Release, Ordering::AcqRel] {
            assert!(!set.raise(5, order));
            assert!(set.is_up(5, order));
            assert_eq!(set.words()[0].load(order), 1 << 5);
            assert_eq!(set.words()[0].take_lowest(order), Some(5));
        }
    }

    #[test]
    fn a_set_holds_the_numbers_under_its_capacity() {
        let set = AtomicBitSet::with_capacity(130);
        assert_eq!(set.words().len(), 3);
        assert!(!set.raise(0, Ordering::SeqCst));
        assert!(!set.raise(129, Ordering::SeqCst));
        assert!(set.raise(129, Ordering::SeqCst));
        set.raise_if_down(64, Ordering::SeqCst);
        assert!(set.is_up(64, Ordering::SeqCst) && !set.is_up(65, Ordering::SeqCst));
        // Past the capacity but within the last word: held.
        assert!(!set.raise(150, Ordering::SeqCst));
        assert!(set.is_up(150, Ordering::SeqCst));
        assert!(set.lower(150, Ordering::SeqCst));
        // Past the last word: never held, never raised nor lowered.
        assert!(set.raise(192, Ordering::SeqCst));
        assert!(!set.is_up(192, Ordering::SeqCst));
        assert!(!set.lower(192, Ordering::SeqCst));
        assert!(set.word(3).is_none());
        let (at, bit) = bit_place(129);
        assert!(
            set.word(at)
                .is_some_and(|word| word.lower(bit, Ordering::SeqCst))
        );
        assert!(!set.lower(129, Ordering::SeqCst));
        let words: Vec<u64> = set
            .words()
            .iter()
            .map(|word| word.load(Ordering::SeqCst))
            .collect();
        let up: Vec<usize> = Ones::over(&words).collect();
        assert_eq!(up, [0, 64]);
    }

    /// Two threads raise and lower their own bits of one word, and a third takes them: each
    /// bit raised is taken once, never lost.
    #[test]
    fn every_bit_raised_is_taken_once() {
        const ROUNDS: usize = 10_000;
        let word = AtomicBits::new();
        let taken = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for rank in [0_u32, 40] {
                let word = &word;
                scope.spawn(move || {
                    for _ in 0..ROUNDS {
                        while word.raise(1 << rank, Ordering::AcqRel) {
                            std::hint::spin_loop();
                        }
                    }
                });
            }
            scope.spawn(|| {
                while taken.load(Ordering::Relaxed) < 2 * ROUNDS {
                    let count = WordOnes::new(word.take(Ordering::AcqRel), 0).len();
                    taken.fetch_add(count, Ordering::Relaxed);
                }
            });
        });
        assert_eq!(taken.load(Ordering::Relaxed), 2 * ROUNDS);
        assert_eq!(word.load(Ordering::SeqCst), 0);
    }
}
