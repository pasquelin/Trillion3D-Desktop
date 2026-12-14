//! The arithmetic of whole numbers the crates share, written once.

/// The least common multiple of `a` and `b`, by the greatest common divisor of Euclid's algorithm:
/// an offset that is a multiple of it is a multiple of both. No power of two is assumed. Zero when
/// either is zero. The caller keeps the product within 64 bits (sizes and alignments of a few
/// kibibytes); past it, the multiplication overflows as every integer product does.
pub const fn least_common_multiple(a: u64, b: u64) -> u64 {
    let (mut x, mut y) = (a, b);
    while y != 0 {
        let rest = x % y;
        x = y;
        y = rest;
    }
    // `x` is 0 only when both are: their multiple is then 0 too.
    match a.checked_div(x) {
        Some(part) => part * b,
        None => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::least_common_multiple;

    #[test]
    fn the_least_common_multiple_is_a_multiple_of_both() {
        assert_eq!(least_common_multiple(4, 6), 12);
        assert_eq!(least_common_multiple(12, 16), 48);
        assert_eq!(least_common_multiple(3, 16), 48);
        assert_eq!(least_common_multiple(7, 7), 7);
        assert_eq!(least_common_multiple(1, 9), 9);
    }

    #[test]
    fn a_zero_gives_zero() {
        assert_eq!(least_common_multiple(0, 5), 0);
        assert_eq!(least_common_multiple(5, 0), 0);
        assert_eq!(least_common_multiple(0, 0), 0);
    }
}
