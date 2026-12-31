//! The one fast mixer of 64 bits of the engine: the finaliser of SplitMix64 (Steele, Lea and
//! Flood, *Fast splittable pseudorandom number generators*, OOPSLA 2014), its constants its
//! definition. A few nanoseconds, never a content hash: equal inputs give equal outputs, a
//! changed input changes the output with a high probability, nothing more is promised. What
//! names a content uses the content hash of `t3dd_collections`.
//!
//! Beside it, the one step of the generator xorshift of 64 bits (Marsaglia, *Xorshift RNGs*,
//! Journal of Statistical Software 8(14), 2003), shifts 13, 7 and 17: the cheapest sequence of
//! the engine, without a product, for what only needs scattered numbers (where a participant
//! starts its search, the cases a test draws). It fails the tests of linearity a mixer passes:
//! nothing that must look random takes it.

/// Fixed (math): the fractional part of the golden ratio in 64 bits, odd: the increment of
/// SplitMix64, and the one writing of the constant for every crate that steps or spreads by it (a
/// sequence of Weyl, the multiplicative spread of a small number over the 64 bits).
pub const GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;
/// Fixed (math): the first multiplier of the finaliser of SplitMix64.
const FIRST: u64 = 0xBF58_476D_1CE4_E5B9;
/// Fixed (math): the second multiplier of the finaliser of SplitMix64.
const SECOND: u64 = 0x94D0_49BB_1331_11EB;
/// Fixed (math): the shifts of the finaliser of SplitMix64.
const SHIFTS: [u32; 3] = [30, 27, 31];
/// Fixed (math): the shifts of a step of xorshift of 64 bits, left, right, left.
const XORSHIFT_SHIFTS: [u32; 3] = [13, 7, 17];

/// The finaliser of SplitMix64 alone: `value` mixed, without the increment of a step. What a
/// format that fixed these bits mixes by (the shards of a scene).
#[inline]
#[must_use]
pub const fn finalize(value: u64) -> u64 {
    let value = (value ^ (value >> SHIFTS[0])).wrapping_mul(FIRST);
    let value = (value ^ (value >> SHIFTS[1])).wrapping_mul(SECOND);
    value ^ (value >> SHIFTS[2])
}

/// One step of SplitMix64 from `value`: `value` advanced by its increment, then finalised.
#[inline]
#[must_use]
pub const fn split_mix(value: u64) -> u64 {
    finalize(value.wrapping_add(GAMMA))
}

/// The next number of the sequence of SplitMix64 from `state`: the state advanced by its
/// increment, then finalised. A generator of a fixed seed draws by it, the same on every machine.
#[inline]
#[must_use]
pub const fn next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(GAMMA);
    finalize(*state)
}

/// Mixes `value` into `state`: one step of SplitMix64 from their sum.
#[inline]
#[must_use]
pub const fn mix_into(state: u64, value: u64) -> u64 {
    split_mix(state.wrapping_add(value))
}

/// The next number of the sequence of xorshift of 64 bits held in `state`, and the new state.
/// `state` must not be 0: from 0 it stays 0, which the debug builds refuse; from any other state
/// it never reaches 0. The same on every machine.
#[inline]
#[must_use]
pub const fn xorshift(state: &mut u64) -> u64 {
    debug_assert!(*state != 0, "a state of xorshift is never 0");
    *state ^= *state << XORSHIFT_SHIFTS[0];
    *state ^= *state >> XORSHIFT_SHIFTS[1];
    *state ^= *state << XORSHIFT_SHIFTS[2];
    *state
}

#[cfg(test)]
mod tests {
    use super::{GAMMA, finalize, mix_into, next, split_mix, xorshift};

    /// The first output of SplitMix64 from the seed 0, as its authors publish it: the mixer is
    /// the one named. Fault seen failing: a shift of the finaliser changed.
    #[test]
    fn split_mix_is_the_published_one() {
        assert_eq!(split_mix(0), 0xE220_A839_7B1D_CDAF);
        assert_eq!(finalize(0), 0, "the finaliser keeps zero");
        assert_eq!(split_mix(0), finalize(0x9E37_79B9_7F4A_7C15));
        let mut state = 0;
        assert_eq!(
            next(&mut state),
            split_mix(0),
            "the first of the sequence from 0"
        );
        assert_eq!(next(&mut state), split_mix(0x9E37_79B9_7F4A_7C15));
        assert_ne!(mix_into(1, 2), mix_into(2, 2));
        assert_eq!(GAMMA, 0x9E37_79B9_7F4A_7C15);
    }

    /// The first two steps of xorshift of 64 bits from 1, by the triple 13, 7, 17, worked out
    /// apart: the sequence every crate drew before it was written once here. Fault seen failing:
    /// a shift changed.
    #[test]
    fn xorshift_steps_by_its_triple() {
        let mut state = 1;
        assert_eq!(xorshift(&mut state), 0x4082_2041);
        assert_eq!(state, 0x4082_2041, "the state is the number drawn");
        assert_eq!(xorshift(&mut state), 0x1000_4106_0C01_1441);
    }

    /// A state of 0 is refused by the debug builds (from 0 the sequence would stay 0). Fault seen
    /// failing: the check of the state removed.
    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "a state of xorshift is never 0")]
    fn xorshift_refuses_a_state_of_zero() {
        let mut zero = 0;
        let _ = xorshift(&mut zero);
    }
}
