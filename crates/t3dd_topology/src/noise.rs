//! What a measure of this crate reads in its durations: their quartiles, and the noise rule
//! of DEC-103 that says whether two medians part. The engine reads it the way the benches
//! read it (`bench/shared`, the common rule of `bench_runner`), so that the ratio of the
//! levels the engine measures at start is the ratio the bench measured with the same loop.

/// The factor of the rule: two medians part only past this many times the larger of their
/// interquartile ranges (DEC-103).
pub(crate) const NOISE_IQRS: f64 = 2.0;

/// The case of the clock: when both interquartile ranges are zero, two medians closer than
/// this many steps of the clock are told apart by nothing but the clock (the common rule).
pub(crate) const ONE_STEP_FACTOR: f64 = 1.5;

/// What the rule reads between two medians.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Gap {
    /// Both ranges zero, closer than `ONE_STEP_FACTOR` steps of the clock.
    BelowTheClock,
    /// Apart by at most `NOISE_IQRS` times the larger range.
    InTheNoise,
    /// The first is lower, beyond the noise.
    FirstLower,
    /// The second is lower, beyond the noise.
    SecondLower,
}

/// The rule between `(median, interquartile range)` pairs `first` and `second`, `tick` the
/// step of the clock that timed them.
pub(crate) fn noise_gap(first: (f64, f64), second: (f64, f64), tick: f64) -> Gap {
    let ((a, iqr_a), (b, iqr_b)) = (first, second);
    let gap = (a - b).abs();
    if iqr_a == 0.0 && iqr_b == 0.0 && gap < ONE_STEP_FACTOR * tick {
        Gap::BelowTheClock
    } else if gap <= NOISE_IQRS * iqr_a.max(iqr_b) {
        Gap::InTheNoise
    } else if a < b {
        Gap::FirstLower
    } else {
        Gap::SecondLower
    }
}

/// A whole count as a real, exact up to 2⁵³ and rounded to the nearest above: no conversion
/// that truncates in silence.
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

    #[test]
    fn the_rule_reads_the_noise_and_the_clock() {
        assert_eq!(
            noise_gap((100.0, 0.0), (101.0, 0.0), 1.0),
            Gap::BelowTheClock
        );
        assert_eq!(noise_gap((100.0, 0.0), (102.0, 0.0), 1.0), Gap::FirstLower);
        assert_eq!(noise_gap((100.0, 5.0), (110.0, 2.0), 1.0), Gap::InTheNoise);
        assert_eq!(noise_gap((120.0, 5.0), (100.0, 2.0), 1.0), Gap::SecondLower);
    }
}
