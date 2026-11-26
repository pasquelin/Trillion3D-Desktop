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

/// Fixed (standard): the four 32-bit words of a block of Philox 4×32, its counter and its
/// output.
pub const BLOCK_WORDS: usize = 4;
/// Fixed (standard): the multiplier of the first product of a round of Philox 4×32, the
/// published one.
const MULTIPLIER_0: u32 = 0xD251_1F53;
/// Fixed (standard): the multiplier of the second product of a round of Philox 4×32, the
/// published one.
const MULTIPLIER_1: u32 = 0xCD9E_8D57;
/// Fixed (standard): the step added to the first word of the key between two rounds of
/// Philox 4×32: the fractional part of the golden ratio, on 32 bits.
const KEY_STEP_0: u32 = 0x9E37_79B9;
/// Fixed (standard): the step added to the second word of the key between two rounds of
/// Philox 4×32: the fractional part of √3, on 32 bits.
const KEY_STEP_1: u32 = 0xBB67_AE85;
/// Fixed (standard): the number of rounds: ten, the published variant Philox 4×32-10.
const ROUNDS: usize = 10;

/// Fixed (math): the scale of the 24 bits of an `f32` in [0, 1): 2⁻²⁴.
const F32_UNIT: f32 = 1.0 / 16_777_216.0;
/// Fixed (math): the scale of the 53 bits of an `f64` in [0, 1): 2⁻⁵³.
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
    low_word(low_word_64(counter >> (u32::BITS * i)))
}

/// The first two words of a block as one 64-bit value: word 0 low, word 1 high.
#[inline(always)]
fn first_two(words: [u32; BLOCK_WORDS]) -> u64 {
    u64::from(words[0]) | (u64::from(words[1]) << 32)
}

/// Four 32-bit words drawn for `key` and `counter`: Philox 4×32, ten rounds.
///
/// The counters whose high 64 bits are [`CHILD_KEY_STREAM`] are reserved to the keys of
/// children ([`child_key`]): a draw builds its counter elsewhere.
#[inline]
#[must_use]
pub fn block(key: u64, counter: u128) -> [u32; BLOCK_WORDS] {
    let mut c = [0; BLOCK_WORDS];
    for (i, word) in (0..).zip(&mut c) {
        *word = counter_word(counter, i);
    }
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
///
/// The stream [`CHILD_KEY_STREAM`] is reserved to the keys of children ([`child_key`]): a
/// draw never takes it, and a build with debug assertions stops one that does.
#[inline]
#[must_use]
pub fn word(key: u64, stream: u64, index: u64) -> u64 {
    debug_assert!(
        stream != CHILD_KEY_STREAM,
        "the stream of child keys is reserved to child_key"
    );
    first_two(block(key, stream_counter(stream, index)))
}

/// The counter of draw `index` on `stream`: the stream in the high half.
#[inline(always)]
fn stream_counter(stream: u64, index: u64) -> u128 {
    (u128::from(stream) << 64) | u128::from(index)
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

/// Fixed (structure): the stream reserved to the keys of children, the last one. No draw of a
/// key on any other stream is a child key. It is not a setting: changing it changes every child
/// key, which replays and the values pinned by the tests hold.
pub const CHILD_KEY_STREAM: u64 = u64::MAX;

/// The key of a child drawn by a parent: the first two words of the block of `parent` on the
/// stream reserved to child keys, [`CHILD_KEY_STREAM`], at `index`, word 0 low. The parent's
/// key and the child's stable index are mixed by the generator itself, so a child key is
/// never the same draw (the same block) as another key of another generation, as a draw of
/// its parent on another stream, or as the key of a world (`key_from_seed`, on stream 0);
/// two different draws give the same key only by chance, about once in 2⁶⁴.
#[inline]
#[must_use]
pub fn child_key(parent: u64, index: u64) -> u64 {
    first_two(block(parent, stream_counter(CHILD_KEY_STREAM, index)))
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
    fn child_keys_match_values_computed_apart() {
        // Fixed values, so that a change of formula fails here. They were computed once by a
        // reference Philox 4×32-10 written apart from the engine (the one that checks the
        // published vectors of counter_draw.txt), with the parent for key and, for counter,
        // the reserved stream u64::MAX in the high 64 bits and the index in the low 64 bits;
        // the key is the first word, then the second shifted by 32. To recompute one, run any
        // Philox 4×32-10 on that key and that counter. The last one has a key and a counter all
        // ones: its words are those of the second published vector.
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
            // The same value built by hand from the block, as the comment above says.
            let words = block(parent, (u128::from(u64::MAX) << 64) | u128::from(index));
            assert_eq!(u64::from(words[0]) | (u64::from(words[1]) << 32), key);
        }
    }

    #[test]
    fn a_child_key_is_no_other_draw() {
        const PARENT: u64 = 0x0123_4567_89AB_CDEF;
        for index in 0..1_000 {
            // One check covers both: the key of the world seeded `(P << 64) | i` is the draw
            // `word(P, 0, i)`.
            assert_ne!(child_key(PARENT, index), word(PARENT, 0, index));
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
