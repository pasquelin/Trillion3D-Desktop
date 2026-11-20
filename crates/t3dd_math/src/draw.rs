//! The one random generator of the engine: a function of a key and a counter, without state.
//!
//! The function is Philox 4×32 with ten rounds (Salmon, Moraes, Dror and Shaw, "Parallel
//! Random Numbers: As Easy as 1, 2, 3", SC11): a 64-bit key, a 128-bit counter, four 32-bit
//! words out. It uses only integer operations (32 × 32 → 64-bit products, exclusive or,
//! wrapping additions), so it gives the same bits on every architecture, with or without the
//! `deterministic` feature. Two draws never depend on each other, nor on the order in which
//! they are made, nor on the number of threads that make them.
//!
//! Each user builds its own counter from what identifies a draw (an entity, a step, a rank;
//! an effect and a birth index; a cell, a rule and an index); nothing is added to the
//! function for them.
//!
//! The words of the key and of the counter are taken from the lowest up: word `i` of the
//! counter is bits `32·i` to `32·i + 31`; word 0 of the key is its low half.

/// The multipliers of the two products of a round.
const MULTIPLIER_0: u32 = 0xD251_1F53;
const MULTIPLIER_1: u32 = 0xCD9E_8D57;
/// The steps added to the two words of the key between two rounds: the fractional parts of
/// the golden ratio and of √3, on 32 bits.
const KEY_STEP_0: u32 = 0x9E37_79B9;
const KEY_STEP_1: u32 = 0xBB67_AE85;
/// The number of rounds: ten, the published variant.
const ROUNDS: usize = 10;

/// The scale of the 24 bits of an `f32` in [0, 1): 2⁻²⁴.
const F32_UNIT: f32 = 1.0 / 16_777_216.0;
/// The scale of the 53 bits of an `f64` in [0, 1): 2⁻⁵³.
const F64_UNIT: f64 = 1.0 / 9_007_199_254_740_992.0;

/// The low 32 bits of `v`, the high ones dropped on purpose.
#[inline(always)]
const fn low_word(v: u64) -> u32 {
    v as u32
}

/// The high 32 bits of `v`.
#[inline(always)]
const fn high_word(v: u64) -> u32 {
    (v >> 32) as u32
}

/// The low 64 bits of `v`, the high ones dropped on purpose.
#[inline(always)]
const fn low_word_64(v: u128) -> u64 {
    v as u64
}

/// Word `i` of a 128-bit counter, from the lowest up.
#[inline(always)]
const fn counter_word(counter: u128, i: u32) -> u32 {
    low_word(low_word_64(counter >> (32 * i)))
}

/// The first two words of a block as one 64-bit value: word 0 low, word 1 high.
#[inline(always)]
fn first_two(words: [u32; 4]) -> u64 {
    u64::from(words[0]) | (u64::from(words[1]) << 32)
}

/// Four 32-bit words drawn for `key` and `counter`: Philox 4×32, ten rounds.
#[inline]
#[must_use]
pub fn block(key: u64, counter: u128) -> [u32; 4] {
    let mut c = [
        counter_word(counter, 0),
        counter_word(counter, 1),
        counter_word(counter, 2),
        counter_word(counter, 3),
    ];
    let mut k = [low_word(key), high_word(key)];
    for round in 0..ROUNDS {
        if round > 0 {
            k = [k[0].wrapping_add(KEY_STEP_0), k[1].wrapping_add(KEY_STEP_1)];
        }
        let p0 = u64::from(MULTIPLIER_0) * u64::from(c[0]);
        let p1 = u64::from(MULTIPLIER_1) * u64::from(c[2]);
        c = [
            high_word(p1) ^ c[1] ^ k[0],
            low_word(p1),
            high_word(p0) ^ c[3] ^ k[1],
            low_word(p0),
        ];
    }
    c
}

/// A 64-bit draw for `key`, a `stream` and an `index` in it: the first two words of
/// `block(key, (stream << 64) | index)`, word 0 low.
#[inline]
#[must_use]
pub fn word(key: u64, stream: u64, index: u64) -> u64 {
    first_two(block(key, (u128::from(stream) << 64) | u128::from(index)))
}

/// A value in [0, 1) from the top 24 bits of `bits`: exact, every value a multiple of 2⁻²⁴.
#[inline]
#[must_use]
pub fn unit_f32(bits: u32) -> f32 {
    // Under 2²⁴: exact in an `f32`.
    (bits >> 8) as f32 * F32_UNIT
}

/// A value in [0, 1) from the top 53 bits of `bits`: exact, every value a multiple of 2⁻⁵³.
#[inline]
#[must_use]
pub fn unit_f64(bits: u64) -> f64 {
    // Under 2⁵³: exact in an `f64`.
    (bits >> 11) as f64 * F64_UNIT
}

/// The stream reserved to the keys of children: the last one. No draw of a key on any other
/// stream is a child key.
pub const CHILD_KEY_STREAM: u64 = u64::MAX;

/// The key of a child drawn by a parent: `word(parent, CHILD_KEY_STREAM, index)`, the first
/// two words of a block on the stream reserved to child keys. The parent's key and the
/// child's stable index are mixed by the generator itself, so the keys of different
/// generations do not overlap (a child does not draw the numbers of one of its own children,
/// nor two lines of descent the same key), and a child key is never also a draw of its parent
/// on another stream, nor the key of a world (`key_from_seed`, whose counter has the high half
/// of the seed for key and the low half alone for counter, on stream 0).
#[inline]
#[must_use]
pub fn child_key(parent: u64, index: u64) -> u64 {
    word(parent, CHILD_KEY_STREAM, index)
}

/// The key of a world, from its 128-bit seed: the first two words of
/// `block(high half of the seed, low half of the seed)`, word 0 low. All 128 bits count.
/// Computed once, when the world is made, and never stored: it is recomputed from the seed.
#[inline]
#[must_use]
pub fn key_from_seed(seed: u128) -> u64 {
    let high = low_word_64(seed >> 64);
    let low = u128::from(low_word_64(seed));
    first_two(block(high, low))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_stay_below_one() {
        assert_eq!(unit_f32(0), 0.0);
        assert_eq!(unit_f32(u32::MAX), 1.0 - F32_UNIT);
        assert_eq!(unit_f64(0), 0.0);
        assert_eq!(unit_f64(u64::MAX), 1.0 - F64_UNIT);
    }

    #[test]
    fn words_come_from_the_lowest_up() {
        assert_eq!(
            counter_word(0x0000_0004_0000_0003_0000_0002_0000_0001, 0),
            1
        );
        assert_eq!(
            counter_word(0x0000_0004_0000_0003_0000_0002_0000_0001, 3),
            4
        );
        assert_eq!(first_two([1, 2, 0, 0]), 0x0000_0002_0000_0001);
    }

    #[test]
    fn a_world_key_depends_on_both_halves_of_its_seed() {
        let seed = 0x0123_4567_89AB_CDEF_FEDC_BA98_7654_3210_u128;
        let base = key_from_seed(seed);
        assert_ne!(base, key_from_seed(seed ^ 1));
        assert_ne!(base, key_from_seed(seed ^ (1 << 100)));
    }

    #[test]
    fn child_keys_are_the_published_mix() {
        // Computed once by an implementation apart from the engine (the one that checks the
        // published vectors in counter_draw.txt): a change of formula fails here. The last
        // one is the second published vector, whose key and counter are all ones.
        let known = [
            (0, 0, 0x81D0_75E2_D684_21A3),
            (0x0123_4567_89AB_CDEF, 1, 0x03D8_640B_6AA8_7473),
            (0x0123_4567_89AB_CDEF, 2, 0x0BE5_DF5E_BEE7_2441),
            (42, 7, 0x5DCC_72CF_BE3B_1D45),
            (u64::MAX, u64::MAX, 0x41C8_3B0E_408F_276D),
        ];
        for (parent, index, key) in known {
            assert_eq!(
                child_key(parent, index),
                key,
                "child_key({parent:#x}, {index})"
            );
        }
    }

    #[test]
    fn a_child_key_is_no_other_draw() {
        const PARENT: u64 = 0x0123_4567_89AB_CDEF;
        for index in 0..1_000 {
            let key = child_key(PARENT, index);
            assert_ne!(key, word(PARENT, 0, index));
            assert_ne!(
                key,
                key_from_seed((u128::from(PARENT) << 64) | u128::from(index))
            );
        }
    }

    #[test]
    fn child_keys_do_not_overlap_over_generations() {
        const PARENT: u64 = 0x0123_4567_89AB_CDEF;
        let first = child_key(PARENT, 1);
        assert_ne!(child_key(first, 0), first);
        assert_ne!(child_key(first, 2), child_key(child_key(PARENT, 2), 1));
        // Three generations of four children each, and the parent: all keys apart.
        let mut keys = vec![PARENT];
        let mut generation = vec![PARENT];
        for _ in 0..3 {
            generation = generation
                .iter()
                .flat_map(|&key| (0..4).map(move |index| child_key(key, index)))
                .collect();
            keys.extend(&generation);
        }
        let count = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), count);
    }
}
