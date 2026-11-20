//! What a measure of this crate reads in its durations: their quartiles, by the linear
//! interpolation the benches use, so that the ratio of the levels the engine measures at start
//! is read as the bench read it with the same loop. The rule that tells two medians apart is
//! the foundation's (`t3dd_base::noise`, DEC-103).

/// A whole count as a real: exact up to 2⁵³, rounded to the nearest real beyond (a real
/// holds 53 bits of a number); no conversion that truncates in silence.
pub(crate) fn real(count: u64) -> f64 {
    let high = u32::try_from(count >> 32).unwrap_or(u32::MAX);
    let low = u32::try_from(count & u64::from(u32::MAX)).unwrap_or(u32::MAX);
    f64::from(high) * f64::from(1_u32 << 16) * f64::from(1_u32 << 16) + f64::from(low)
}

/// The quantile `numerator / denominator` of `sorted`, between its two nearest values by
/// linear interpolation (the quantile of the benches); `None` when empty.
pub(crate) fn quantile(sorted: &[u64], numerator: u64, denominator: u64) -> Option<f64> {
    let last = sorted.len().checked_sub(1)?;
    let last = u64::try_from(last).ok()?;
    let scaled = last * numerator;
    let low = scaled / denominator.max(1);
    let fraction = scaled % denominator.max(1);
    let low_index = usize::try_from(low).ok()?;
    let low_value = real(*sorted.get(low_index)?);
    if fraction == 0 {
        return Some(low_value);
    }
    let high_value = real(*sorted.get(low_index + 1)?);
    Some(low_value + (high_value - low_value) * real(fraction) / real(denominator))
}

/// The median and the interquartile range of `sorted`; `None` when empty.
pub(crate) fn median_and_range(sorted: &[u64]) -> Option<(f64, f64)> {
    let first = quantile(sorted, 1, 4)?;
    let median = quantile(sorted, 1, 2)?;
    let third = quantile(sorted, 3, 4)?;
    Some((median, third - first))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantiles_interpolate_between_the_nearest_values() {
        let values: Vec<u64> = (0..=20).collect();
        assert_eq!(quantile(&values, 1, 2), Some(10.0));
        assert_eq!(median_and_range(&values), Some((10.0, 10.0)));
        assert_eq!(quantile(&[10, 20], 1, 2), Some(15.0));
        assert_eq!(quantile(&[7], 3, 4), Some(7.0));
        assert_eq!(quantile(&[], 1, 2), None);
        assert_eq!(real(u64::MAX), 18_446_744_073_709_551_615.0);
        assert_eq!(real(3), 3.0);
    }
}
