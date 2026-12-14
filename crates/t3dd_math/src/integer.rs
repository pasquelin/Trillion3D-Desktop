//! The arithmetic of whole numbers the crates share, written once: the least common multiple of
//! two sizes, on the greatest common divisor of the foundation (`t3dd_base`).

use t3dd_base::greatest_common_divisor_u64;

/// The least common multiple of `a` and `b`: an offset that is a multiple of it is a multiple of
/// both. No power of two is assumed. Zero when either is zero. `None` when it passes 64 bits,
/// never a product wrapped in silence.
pub const fn least_common_multiple(a: u64, b: u64) -> Option<u64> {
    let divisor = greatest_common_divisor_u64(a, b);
    // The divisor is zero only when both are: their multiple is then zero too.
    match a.checked_div(divisor) {
        Some(part) => part.checked_mul(b),
        None => Some(0),
    }
}

/// The least common multiple of two steps of 32 bits, as 64 bits: it always fits, a part of `a`
/// times `b` staying under 2⁶⁴, so no case is left to the caller. Zero when either is zero.
pub const fn steps_multiple(a: u32, b: u32) -> u64 {
    let divisor = greatest_common_divisor_u64(a as u64, b as u64);
    match (a as u64).checked_div(divisor) {
        // At most (2³² − 1)², under 2⁶⁴.
        Some(part) => part * b as u64,
        None => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::{least_common_multiple, steps_multiple};

    #[test]
    fn the_least_common_multiple_is_a_multiple_of_both() {
        assert_eq!(least_common_multiple(4, 6), Some(12));
        assert_eq!(least_common_multiple(12, 16), Some(48));
        assert_eq!(least_common_multiple(3, 16), Some(48));
        assert_eq!(least_common_multiple(7, 7), Some(7));
        assert_eq!(steps_multiple(256, 64), 256);
        assert_eq!(
            steps_multiple(u32::MAX, u32::MAX - 1),
            u64::from(u32::MAX) * u64::from(u32::MAX - 1)
        );
    }

    #[test]
    fn a_zero_gives_zero() {
        assert_eq!(least_common_multiple(0, 5), Some(0));
        assert_eq!(least_common_multiple(5, 0), Some(0));
        assert_eq!(least_common_multiple(0, 0), Some(0));
        assert_eq!(steps_multiple(0, 9), 0);
    }

    #[test]
    fn a_multiple_past_64_bits_is_refused() {
        assert_eq!(least_common_multiple(u64::MAX, u64::MAX - 1), None);
    }
}
