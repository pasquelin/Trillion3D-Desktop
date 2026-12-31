//! The pseudo-random generator of the benches: SplitMix64 (Steele, Lea and Flood, "Fast
//! splittable pseudorandom number generators", OOPSLA 2014), the same sequence for a seed on
//! every machine. One writing for every bench, so that a published figure drawn from a seed is
//! drawn again the same: the first numbers of a known seed are fixed by a test.
//!
//! What a bench draws from it stays the bench's (a stream mixed from its own label, a draw in its
//! own range); the generator, a whole number below a bound by the remainder, a number in
//! `[0, 1)` and a shuffled order are written here once.

use crate::fnv::fnv1a;

/// Fixed (math): the step of the state, the fractional part of the golden ratio in 64 bits; it
/// defines the sequence. Also what the seed of a labelled stream is mixed with.
pub const SPLIT_MIX_STEP: u64 = 0x9E37_79B9_7F4A_7C15;
/// Fixed (math): the mixing of the state, a shift then a multiplication, twice; it defines the
/// sequence.
const MIX: [(u32, u64); 2] = [(30, 0xBF58_476D_1CE4_E5B9), (27, 0x94D0_49BB_1331_11EB)];
/// Fixed (math): the last shift of the mixing; it defines the sequence.
const LAST_SHIFT: u32 = 31;
/// Fixed (standard): the bits of the significand of an `f64` (IEEE 754 binary64, 52 bits of
/// fraction and the hidden one): a number in `[0, 1)` keeps this many top bits of a draw.
const UNIT_BITS: u32 = 53;

/// SplitMix64: a small, fast generator whose sequence is fixed by its state.
#[derive(Clone, Debug)]
pub struct SplitMix64(u64);

impl SplitMix64 {
    /// The generator whose state is `state`, as given: the seed of the bench, or the seed mixed
    /// the bench's own way.
    pub const fn new(state: u64) -> Self {
        Self(state)
    }

    /// A stream of its own for `label`: the seed mixed with `SPLIT_MIX_STEP`, then with the bytes of
    /// the label, one FNV-1a step each.
    pub fn labelled(seed: u64, label: &str) -> Self {
        Self(fnv1a(seed ^ SPLIT_MIX_STEP, label.as_bytes()))
    }

    /// The next number of the sequence.
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(SPLIT_MIX_STEP);
        Self::finalise(self.0)
    }

    /// The mixing of SplitMix64 applied to `z`: what turns a state into the number it gives,
    /// also a mixing of a word of its own (a hash of the benches).
    pub const fn finalise(mut z: u64) -> u64 {
        z = (z ^ (z >> MIX[0].0)).wrapping_mul(MIX[0].1);
        z = (z ^ (z >> MIX[1].0)).wrapping_mul(MIX[1].1);
        z ^ (z >> LAST_SHIFT)
    }

    /// A whole number in `0..bound` by the remainder of the next number: the low numbers are
    /// favoured by at most `bound / 2⁶⁴`, nothing an order or a data set of a bench shows. `0`
    /// when `bound` is `0`: there is nothing to draw from, and the sequence goes on.
    pub fn below(&mut self, bound: u64) -> u64 {
        self.next_u64().checked_rem(bound).unwrap_or(0)
    }

    /// A number in `[0, 1)`, from the `UNIT_BITS` top bits of the next number: every step of
    /// `2⁻⁵³` is as likely.
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> (u64::BITS - UNIT_BITS)) as f64 / (1u64 << UNIT_BITS) as f64
    }

    /// `order` shuffled in place ([`shuffle_by`]), each place drawn by [`SplitMix64::below`].
    pub fn shuffle<T>(&mut self, order: &mut [T]) {
        // `n` fits in a u64, and the draw is below it: no loss either way.
        shuffle_by(order, |n| self.below(n as u64) as usize);
    }

    /// The order `0..count`, shuffled ([`SplitMix64::shuffle`]).
    pub fn order(&mut self, count: usize) -> Vec<usize> {
        order_by(count, |n| self.below(n as u64) as usize)
    }
}

/// The order `0..count` shuffled by [`shuffle_by`] with `below`: the one shuffled order of the
/// benches, however a bench draws.
pub fn order_by(count: usize, below: impl FnMut(usize) -> usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..count).collect();
    shuffle_by(&mut order, below);
    order
}

/// `order` shuffled in place (Fisher and Yates, from the last place down), the place a value
/// goes to among the first `n` drawn by `below(n)`, which gives a number below `n`: the one
/// shuffle of the benches, whatever they order and however a bench draws.
pub fn shuffle_by<T>(order: &mut [T], mut below: impl FnMut(usize) -> usize) {
    for last in (1..order.len()).rev() {
        order.swap(last, below(last + 1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The seed of the fixed values: the default seed of several benches.
    const SEED: u64 = 20_261_117;

    #[test]
    fn the_sequence_of_a_seed_is_fixed() {
        // Taken from the writings each bench had before this one, and, for seed 0, the values
        // of the reference implementation of the paper.
        let mut zero = SplitMix64::new(0);
        assert_eq!(zero.next_u64(), 0xE220_A839_7B1D_CDAF);
        assert_eq!(zero.next_u64(), 0x6E78_9E6A_A1B9_65F4);
        let mut rng = SplitMix64::new(SEED);
        let drawn: Vec<u64> = (0..4).map(|_| rng.next_u64()).collect();
        assert_eq!(
            drawn,
            [
                0xAD80_FBC3_3EDD_9DA3,
                0xF431_37EC_E4D0_1579,
                0xE7DD_6644_9671_36E5,
                0x9860_F5CE_2FE1_9397,
            ]
        );
    }

    #[test]
    fn a_draw_below_nothing_is_none() {
        let mut rng = SplitMix64::new(SEED);
        assert_eq!(rng.below(0), 0);
        // One number of the sequence was taken, as by any draw.
        assert_eq!(rng.next_u64(), 0xF431_37EC_E4D0_1579);
    }

    #[test]
    fn the_draws_of_a_seed_are_fixed() {
        let mut labelled = SplitMix64::labelled(SEED, "order");
        assert_eq!(labelled.next_u64(), 0x1BB9_E2DD_48B2_859A);
        assert_eq!(labelled.next_u64(), 0x7A06_49D3_D8E2_6551);
        let mut rng = SplitMix64::new(SEED);
        let below: Vec<u64> = (0..4).map(|_| rng.below(1000)).collect();
        assert_eq!(below, [595, 297, 493, 879]);
        assert_eq!(SplitMix64::new(SEED).unit(), 0.677_749_381_224_990_1);
        assert_eq!(
            SplitMix64::new(SEED).order(10),
            [1, 8, 7, 3, 2, 0, 6, 9, 4, 5]
        );
        assert!(SplitMix64::new(SEED).order(0).is_empty());
    }
}
