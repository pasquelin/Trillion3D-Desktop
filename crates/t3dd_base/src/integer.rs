//! The arithmetic of whole numbers the crates share, written once: the greatest common divisor,
//! by Euclid's algorithm, for each width a crate counts in.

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

#[cfg(test)]
mod tests {
    use super::{
        greatest_common_divisor_u32, greatest_common_divisor_u64, greatest_common_divisor_u128,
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
}
