//! The arithmetic of whole numbers the crates share, written once: the greatest common divisor,
//! by Euclid's algorithm, for each width a crate counts in; and the narrowing of a whole number
//! to a narrower width, exact or saturated, for each pair of widths a crate narrows in.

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
/// value read at run time whose refusal the caller handles. `$from` is at least as wide as `$to`
/// on every target: the bound is compared in it.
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
            value => panic!("a value narrowed exactly fits the narrower width")
        );
    };
    (saturated $(#[$doc:meta])* $name:ident, $from:ty => $to:ty) => {
        narrowing!(
            @function
            $(#[$doc])*
            $name, $from => $to,
            value => <$to>::MAX
        );
    };
    (@function $(#[$doc:meta])* $name:ident, $from:ty => $to:ty, $value:ident => $past:expr) => {
        $(#[$doc])*
        #[must_use]
        #[inline]
        pub const fn $name($value: $from) -> $to {
            // Widening cast: exact; compared in the wider width first.
            if $value > <$to>::MAX as $from {
                $past
            } else {
                // Checked above: the cast is exact.
                $value as $to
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

#[cfg(test)]
mod tests {
    use super::{
        exact_u8_of_u32, exact_u8_of_usize, exact_u16_of_usize, exact_u32_of_u64,
        exact_u32_of_usize, exact_usize_of_u64, greatest_common_divisor_u32,
        greatest_common_divisor_u64, greatest_common_divisor_u128, saturated_u32, saturated_u32_of,
        saturated_u32_of_u128,
    };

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
}
