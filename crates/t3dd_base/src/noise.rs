//! The noise rule of DEC-103, written once for the engine and its benches: two values, each
//! with its interquartile range, are told apart only past `NOISE_IQRS` times the larger of
//! the two ranges. Between two medians read in whole steps of a clock, one more case: when
//! both ranges are zero and the medians part by under `ONE_STEP_FACTOR` steps, only the
//! clock tells them apart, and nothing is read. A mean of many reads falls between the steps
//! of the clock: it has no such case. The median and the interquartile range the rule
//! compares are read here too, by the interpolation of the benches. It holds as well the one
//! conversion of a whole number to a real of the engine (`real`).

/// The factor of the rule: a gap is read only past this many times the larger interquartile
/// range of the two (DEC-103).
pub const NOISE_IQRS: f64 = 2.0;

/// The case of the clock: two medians whose ranges are both zero part only past this many
/// steps of the clock that timed them.
pub const ONE_STEP_FACTOR: f64 = 1.5;

/// The threshold of the rule between two values of interquartile ranges `iqr_a` and
/// `iqr_b`: `NOISE_IQRS` times the larger. A gap at or under it is in the noise.
#[must_use]
pub fn noise_threshold(iqr_a: f64, iqr_b: f64) -> f64 {
    NOISE_IQRS * iqr_a.max(iqr_b)
}

/// What the rule reads between two values.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Gap {
    /// Both interquartile ranges zero, the medians under `ONE_STEP_FACTOR` steps of the
    /// clock apart.
    BelowTheClock,
    /// Apart by at most `NOISE_IQRS` times the larger interquartile range.
    InTheNoise,
    /// The first is lower, beyond the noise.
    FirstLower,
    /// The second is lower, beyond the noise.
    SecondLower,
}

/// The rule between two medians `first` and `second`, each `(median, interquartile range)`,
/// `tick` the step of the clock that timed them when known.
#[must_use]
pub fn noise_gap(first: (f64, f64), second: (f64, f64), tick: Option<f64>) -> Gap {
    rule(first, second, tick.map(|step| ONE_STEP_FACTOR * step))
}

/// The rule between two means `first` and `second`, each with the interquartile range of its
/// reads: no case of the clock.
#[must_use]
pub fn noise_gap_of_means(first: (f64, f64), second: (f64, f64)) -> Gap {
    rule(first, second, None)
}

/// The one definition of the rule.
fn rule(first: (f64, f64), second: (f64, f64), clock_gap: Option<f64>) -> Gap {
    let ((a, iqr_a), (b, iqr_b)) = (first, second);
    let gap = (a - b).abs();
    if iqr_a == 0.0 && iqr_b == 0.0 && clock_gap.is_some_and(|step| gap < step) {
        Gap::BelowTheClock
    } else if gap <= noise_threshold(iqr_a, iqr_b) {
        Gap::InTheNoise
    } else if a < b {
        Gap::FirstLower
    } else {
        Gap::SecondLower
    }
}

/// A whole count as a real: exact up to 2⁵³, rounded to the nearest real beyond (a real
/// holds 53 bits of a number); no conversion that truncates in silence.
#[must_use]
pub fn real(count: u64) -> f64 {
    let high = u32::try_from(count >> 32).unwrap_or(u32::MAX);
    let low = u32::try_from(count & u64::from(u32::MAX)).unwrap_or(u32::MAX);
    f64::from(high) * f64::from(1_u32 << 16) * f64::from(1_u32 << 16) + f64::from(low)
}

/// The quantile `numerator / denominator` of `sorted`, between its two nearest values by
/// linear interpolation (the quantile of the benches); `None` when empty.
fn quantile(sorted: &[u64], numerator: u64, denominator: u64) -> Option<f64> {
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

/// The median and the interquartile range of the values `sorted` (sorted from the smallest),
/// each quartile between its two nearest values by linear interpolation, as the benches read
/// them: what the rule above compares, read at one place for the engine and its benches.
/// `None` when empty.
#[must_use]
pub fn median_and_range(sorted: &[u64]) -> Option<(f64, f64)> {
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
        assert_eq!(median_and_range(&[]), None);
    }

    #[test]
    fn a_count_reads_as_the_nearest_real() {
        assert_eq!(real(u64::MAX), 18_446_744_073_709_551_615.0);
        assert_eq!(real(3), 3.0);
        assert_eq!(real(1 << 53), 9_007_199_254_740_992.0);
    }

    #[test]
    fn the_rule_reads_the_noise_and_the_clock() {
        assert_eq!(
            noise_gap((100.0, 0.0), (101.0, 0.0), Some(1.0)),
            Gap::BelowTheClock
        );
        assert_eq!(noise_gap((100.0, 0.0), (101.0, 0.0), None), Gap::FirstLower);
        assert_eq!(
            noise_gap((100.0, 0.0), (102.0, 0.0), Some(1.0)),
            Gap::FirstLower
        );
        assert_eq!(
            noise_gap((100.0, 5.0), (110.0, 2.0), Some(1.0)),
            Gap::InTheNoise
        );
        assert_eq!(
            noise_gap((120.0, 5.0), (100.0, 2.0), None),
            Gap::SecondLower
        );
        assert_eq!(
            noise_gap_of_means((100.0, 0.0), (100.5, 0.0)),
            Gap::FirstLower
        );
        assert_eq!(noise_threshold(3.0, 5.0), 10.0);
    }
}
