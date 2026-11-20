//! The conversions of numbers the readings share: the quota of the control groups, the
//! ratio of the levels, the probe and the levels of the kernel call them, from here only.

/// A whole count as a real: exact up to 2⁵³, rounded to the nearest real beyond (a real
/// holds 53 bits of a number); no conversion that truncates in silence.
pub(crate) fn real(count: u64) -> f64 {
    let high = u32::try_from(count >> 32).unwrap_or(u32::MAX);
    let low = u32::try_from(count & u64::from(u32::MAX)).unwrap_or(u32::MAX);
    f64::from(high) * f64::from(1_u32 << 16) * f64::from(1_u32 << 16) + f64::from(low)
}

#[cfg(test)]
mod tests {
    use super::real;

    #[test]
    fn a_count_reads_as_the_nearest_real() {
        assert_eq!(real(u64::MAX), 18_446_744_073_709_551_615.0);
        assert_eq!(real(3), 3.0);
        assert_eq!(real(1 << 53), 9_007_199_254_740_992.0);
    }
}
