//! The arithmetic of whole numbers the crates share, written once: the greatest common divisor,
//! by Euclid's algorithm, for each width a crate counts in; the narrowing of a whole number
//! to a narrower width, exact or saturated, for each pair of widths a crate narrows in; and the
//! two halves of 32 bits of a word of 64 bits, split and joined.

/// Writes the greatest common divisor for one width: the one writing of Euclid's algorithm.
macro_rules! greatest_common_divisor {
    ($(#[$doc:meta])* $vis:vis $name:ident, $ty:ty) => {
        $(#[$doc])*
        ///
        /// Zero only when both are zero.
        $vis const fn $name(mut a: $ty, mut b: $ty) -> $ty {
            while b != 0 {
                let rest = a % b;
                a = b;
                b = rest;
            }
            a
        }
    };
}

greatest_common_divisor!(
    /// The greatest common divisor of two numbers of 32 bits: the terms of a rate.
    pub greatest_common_divisor_u32,
    u32
);
greatest_common_divisor!(
    /// The greatest common divisor of two numbers of 64 bits: sizes and alignments.
    pub greatest_common_divisor_u64,
    u64
);
greatest_common_divisor!(
    /// The greatest common divisor of two numbers of 128 bits: the long decimals of a rate.
    pub(crate) greatest_common_divisor_u128,
    u128
);

/// Writes a narrowing of a whole number for one pair of widths: the one writing of "compared in
/// the wider width, then converted", either **exact** (`exact`: a value that always fits by
/// construction, a constant of the engine in the width of a bound, the rank of a table; one that
/// does not fit panics, and in a constant stops the compilation) or **saturated** (`saturated`:
/// the greatest value of the narrower width past what it holds). Never a conversion that cuts in
/// silence. A constant function, which `TryFrom` is not yet (its constant form is unstable in the
/// standard library), so that a constant takes it: `<narrow>::try_from` stays the conversion of a
/// value read at run time whose refusal the caller handles. The bound is compared in `$from`:
/// where `$from` is at least as wide as `$to`, exactly; where it is narrower (a count of the
/// machine, `usize`, on a target of 32 bits, widened to 64), the bound cast to it is its own
/// greatest value, which no value passes, and every value is kept whole.
macro_rules! narrowing {
    (exact $(#[$doc:meta])* $name:ident, $from:ty => $to:ty) => {
        narrowing!(
            @function
            $(#[$doc])*
            ///
            /// # Panics
            ///
            /// When `value` does not fit; in a constant, the compilation stops there. Never cut
            /// in silence.
            $name, $from => $to,
            panic!("a value narrowed exactly fits the narrower width")
        );
    };
    (saturated $(#[$doc:meta])* $name:ident, $from:ty => $to:ty) => {
        narrowing!(
            @function
            $(#[$doc])*
            $name, $from => $to,
            <$to>::MAX
        );
    };
    (@function $(#[$doc:meta])* $name:ident, $from:ty => $to:ty, $past:expr) => {
        $(#[$doc])*
        #[must_use]
        #[inline]
        pub const fn $name(value: $from) -> $to {
            // Widening cast: exact; compared in the wider width first.
            if value > <$to>::MAX as $from {
                $past
            } else {
                // Checked above: the cast is exact.
                value as $to
            }
        }
    };
}

narrowing!(
    exact
    /// A value of 64 bits in 32 bits, exactly: a unit of the foundation (a kibibyte, the
    /// thousandths of a whole, the microseconds of a second) in the width of a bound.
    exact_u32_of_u64,
    u64 => u32
);
narrowing!(
    exact
    /// A count of the machine (a length, a size in bytes) in 32 bits, exactly.
    exact_u32_of_usize,
    usize => u32
);
narrowing!(
    exact
    /// A value of 64 bits as a count of the machine, exactly: a size the stack holds.
    exact_usize_of_u64,
    u64 => usize
);
narrowing!(
    exact
    /// A count of the machine (the variants of a table) in 16 bits, exactly.
    exact_u16_of_usize,
    usize => u16
);
narrowing!(
    exact
    /// A count of bits in a byte, exactly.
    exact_u8_of_u32,
    u32 => u8
);
narrowing!(
    exact
    /// A count of the machine (the lanes of a vector, the bits of a type) in a byte, exactly.
    exact_u8_of_usize,
    usize => u8
);
narrowing!(
    saturated
    /// A count (a length, a rank) as a `u32`, `u32::MAX` past what a `u32` holds.
    saturated_u32,
    usize => u32
);
narrowing!(
    saturated
    /// A wide value as a `u32`, `u32::MAX` past what a `u32` holds: the same rule as
    /// [`saturated_u32`], for a value held on 64 bits.
    saturated_u32_of,
    u64 => u32
);
narrowing!(
    saturated
    /// A very wide value (a count of milliseconds or of microseconds of a duration) as a `u32`,
    /// `u32::MAX` past what a `u32` holds: the same rule as [`saturated_u32`], for a value held
    /// on 128 bits.
    saturated_u32_of_u128,
    u128 => u32
);
narrowing!(
    saturated
    /// A count (a length, a rank) as a `u16`, `u16::MAX` past what a `u16` holds: the same rule
    /// as [`saturated_u32`], in 16 bits.
    saturated_u16,
    usize => u16
);
narrowing!(
    saturated
    /// A value of 32 bits as a `u16`, `u16::MAX` past what a `u16` holds.
    saturated_u16_of_u32,
    u32 => u16
);
narrowing!(
    saturated
    /// A very wide value (a ratio computed on 128 bits) as a `u16`, `u16::MAX` past what a
    /// `u16` holds: the same rule as [`saturated_u16`], for a value held on 128 bits.
    saturated_u16_of_u128,
    u128 => u16
);
narrowing!(
    saturated
    /// A count (a length, a rank) as a `u8`, `u8::MAX` past what a `u8` holds: the same rule as
    /// [`saturated_u32`], in a byte.
    saturated_u8,
    usize => u8
);
narrowing!(
    saturated
    /// A value of 16 bits (the number of a button) as a `u8`, `u8::MAX` past what a `u8` holds.
    saturated_u8_of_u16,
    u16 => u8
);
narrowing!(
    saturated
    /// A value of 32 bits as a `u8`, `u8::MAX` past what a `u8` holds.
    saturated_u8_of_u32,
    u32 => u8
);
narrowing!(
    saturated
    /// A wide value as a `u8`, `u8::MAX` past what a `u8` holds: the same rule as
    /// [`saturated_u8`], for a value held on 64 bits.
    saturated_u8_of,
    u64 => u8
);

narrowing!(
    saturated
    /// A count of the machine (a length, a capacity) as a `u64`, `u64::MAX` past what a `u64`
    /// holds: exact wherever a count of the machine is at most 64 bits wide, saturated on a
    /// wider one, never cut.
    saturated_u64,
    usize => u64
);

/// Fixed (structure): the halves of a word, and the values of a pair a word holds.
const HALVES: usize = 2;

/// The low 32 bits of a word of 64 bits: the half a packed word keeps in its low bits.
#[must_use]
#[inline(always)]
pub const fn low_half(word: u64) -> u32 {
    // The low half, kept on purpose: the high half is read by `high_half`.
    word as u32
}

/// The high 32 bits of a word of 64 bits: the half a packed word keeps in its high bits.
#[must_use]
#[inline(always)]
pub const fn high_half(word: u64) -> u32 {
    // Shifted down first: the cast keeps all of it.
    (word >> u32::BITS) as u32
}

/// The word of 64 bits whose low 32 bits are `low` and high 32 bits `high`: the inverse of
/// [`low_half`] and [`high_half`].
#[must_use]
#[inline(always)]
pub const fn word_of_halves(low: u32, high: u32) -> u64 {
    // Widening casts: exact.
    (high as u64) << u32::BITS | low as u64
}

/// A pair of values of 32 bits in one word of 64 bits, the first in the high half: two words
/// compare as their pairs do, the first value before the second. What an atomic word keeps of
/// a size or an extent (the width first) or of any two values read and written as one.
#[must_use]
#[inline(always)]
pub const fn word_of_pair(pair: [u32; HALVES]) -> u64 {
    word_of_halves(pair[1], pair[0])
}

/// The pair a word of [`word_of_pair`] holds: the high half first.
#[must_use]
#[inline(always)]
pub const fn pair_of_word(word: u64) -> [u32; HALVES] {
    [high_half(word), low_half(word)]
}

#[cfg(test)]
mod tests {
    use super::{
        exact_u8_of_u32, exact_u8_of_usize, exact_u16_of_usize, exact_u32_of_u64,
        exact_u32_of_usize, exact_usize_of_u64, greatest_common_divisor_u32,
        greatest_common_divisor_u64, greatest_common_divisor_u128, high_half, low_half,
        pair_of_word, saturated_u8, saturated_u8_of, saturated_u8_of_u16, saturated_u8_of_u32,
        saturated_u16, saturated_u16_of_u32, saturated_u16_of_u128, saturated_u32,
        saturated_u32_of, saturated_u32_of_u128, saturated_u64, word_of_halves, word_of_pair,
    };

    /// A count of the machine is kept whole in 64 bits.
    #[test]
    fn a_count_of_the_machine_is_kept_whole_in_64_bits() {
        assert_eq!(saturated_u64(0), 0);
        assert_eq!(saturated_u64(7), 7);
    }

    /// On a machine of 64 bits, the greatest count is the greatest `u64`, the one before it the
    /// one before.
    #[cfg(target_pointer_width = "64")]
    #[test]
    fn the_greatest_count_of_a_machine_of_64_bits_is_the_greatest_u64() {
        assert_eq!(saturated_u64(usize::MAX - 1), u64::MAX - 1);
        assert_eq!(saturated_u64(usize::MAX), u64::MAX);
    }

    /// In a constant too, as the other narrowings.
    #[test]
    fn a_count_of_the_machine_is_widened_in_a_constant() {
        const WIDENED: u64 = saturated_u64(42);
        assert_eq!(WIDENED, 42);
    }

    #[test]
    fn the_greatest_common_divisor_divides_both() {
        assert_eq!(greatest_common_divisor_u32(24_000, 1_001), 1);
        assert_eq!(greatest_common_divisor_u32(120, 48), 24);
        assert_eq!(greatest_common_divisor_u64(12, 16), 4);
        assert_eq!(greatest_common_divisor_u128(1 << 100, 1 << 70), 1 << 70);
    }

    #[test]
    fn zero_is_divided_by_everything() {
        assert_eq!(greatest_common_divisor_u64(0, 7), 7);
        assert_eq!(greatest_common_divisor_u64(7, 0), 7);
        assert_eq!(greatest_common_divisor_u64(0, 0), 0);
    }

    #[test]
    fn a_value_that_fits_is_narrowed_exactly() {
        const AT_COMPILE_TIME: u32 = exact_u32_of_u64(u32::MAX as u64);
        assert_eq!(AT_COMPILE_TIME, u32::MAX);
        assert_eq!(exact_u32_of_usize(4_096), 4_096);
        assert_eq!(exact_usize_of_u64(1_024), 1_024);
        assert_eq!(exact_u8_of_u32(u64::BITS), 64);
        assert_eq!(exact_u8_of_usize(255), u8::MAX);
        assert_eq!(exact_u16_of_usize(5), 5);
    }

    #[test]
    #[should_panic(expected = "a value narrowed exactly fits the narrower width")]
    fn a_value_past_the_narrower_width_is_refused() {
        let past = std::hint::black_box(u64::from(u32::MAX) + 1);
        let _ = exact_u32_of_u64(past);
    }

    /// A count is kept up to what a `u32` holds and saturates past it, in each source width, in a
    /// constant too.
    #[test]
    fn a_count_saturates_at_the_most_a_u32_holds() {
        const IN_A_CONSTANT: u32 = saturated_u32_of(u64::MAX);
        assert_eq!(IN_A_CONSTANT, u32::MAX);
        assert_eq!(saturated_u32(7), 7);
        assert_eq!(saturated_u32_of(u64::from(u32::MAX)), u32::MAX);
        assert_eq!(saturated_u32_of(u64::from(u32::MAX) + 1), u32::MAX);
        assert_eq!(saturated_u32_of_u128(9), 9);
        assert_eq!(saturated_u32_of_u128(u128::from(u32::MAX) + 1), u32::MAX);
    }

    /// A count is kept up to what a `u16` or a `u8` holds and saturates past it, in each source
    /// width, in a constant too: the same rule as in 32 bits.
    #[test]
    fn a_count_saturates_at_the_most_a_u16_or_a_u8_holds() {
        const IN_A_CONSTANT: u16 = saturated_u16_of_u128(u128::MAX);
        assert_eq!(IN_A_CONSTANT, u16::MAX);
        assert_eq!(saturated_u16(7), 7);
        assert_eq!(saturated_u16(usize::from(u16::MAX)), u16::MAX);
        assert_eq!(saturated_u16(usize::from(u16::MAX) + 1), u16::MAX);
        assert_eq!(saturated_u16_of_u32(u32::from(u16::MAX) - 1), u16::MAX - 1);
        assert_eq!(saturated_u16_of_u32(u32::MAX), u16::MAX);
        assert_eq!(saturated_u16_of_u128(9), 9);
        assert_eq!(saturated_u16_of_u128(u128::from(u16::MAX)), u16::MAX);
        assert_eq!(saturated_u16_of_u128(u128::MAX), u16::MAX);
        assert_eq!(saturated_u8(3), 3);
        assert_eq!(saturated_u8(usize::from(u8::MAX) + 1), u8::MAX);
        assert_eq!(saturated_u8_of_u16(u16::from(u8::MAX)), u8::MAX);
        assert_eq!(saturated_u8_of_u16(u16::from(u8::MAX) + 1), u8::MAX);
        assert_eq!(saturated_u8_of_u32(4), 4);
        assert_eq!(saturated_u8_of_u32(u32::MAX), u8::MAX);
        assert_eq!(saturated_u8_of(u64::from(u8::MAX) - 1), u8::MAX - 1);
        assert_eq!(saturated_u8_of(u64::MAX), u8::MAX);
        for value in [0, 1, 200, 255, 256, 65_535, 65_536, u64::MAX] {
            assert_eq!(
                saturated_u8_of(value),
                u8::try_from(value).unwrap_or(u8::MAX)
            );
            assert_eq!(
                saturated_u16_of_u128(u128::from(value)),
                u16::try_from(value).unwrap_or(u16::MAX)
            );
        }
    }

    /// A word is split into its two halves of 32 bits and joined back, the low half first, in a
    /// constant too.
    #[test]
    fn a_word_is_split_into_its_halves_and_joined_back() {
        const WORD: u64 = word_of_halves(0x89ab_cdef, 0x0123_4567);
        assert_eq!(WORD, 0x0123_4567_89ab_cdef);
        assert_eq!(
            (low_half(WORD), high_half(WORD)),
            (0x89ab_cdef, 0x0123_4567)
        );
        for word in [0, 1, u64::from(u32::MAX), u64::from(u32::MAX) + 1, u64::MAX] {
            assert_eq!(word_of_halves(low_half(word), high_half(word)), word);
            assert_eq!(u64::from(low_half(word)), word & u64::from(u32::MAX));
            assert_eq!(u64::from(high_half(word)), word >> u32::BITS);
            assert_eq!(word_of_pair(pair_of_word(word)), word);
        }
    }

    /// A pair is kept in one word, its first value high: words compare as their pairs.
    #[test]
    fn a_pair_is_kept_in_one_word_its_first_value_high() {
        const WORD: u64 = word_of_pair([1_920, 1_080]);
        assert_eq!(WORD, (1_920 << u32::BITS) | 1_080);
        assert_eq!(pair_of_word(WORD), [1_920, 1_080]);
        assert_eq!(pair_of_word(u64::MAX), [u32::MAX, u32::MAX]);
        assert!(word_of_pair([1, 0]) > word_of_pair([0, u32::MAX]));
    }
}
