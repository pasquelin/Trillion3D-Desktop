//! The noise rule of DEC-103, written once for the engine and its benches: two values, each
//! with its interquartile range, are told apart only past `iqrs` times the larger of the two
//! ranges. Between two medians read in whole steps of a clock, one more case: when both
//! ranges are zero and the medians part by under `clock_steps` steps, only the clock tells
//! them apart, and nothing is read. A mean of many reads falls between the steps of the
//! clock: it has no such case. The two factors are a `NoiseRule`, the settings
//! `task.noise.iqrs` and `task.noise.clock_steps` of the scheduler, which reads the rule
//! while it runs (`docs/design/core.md`, amendment 24 point 8); their defaults live here, the
//! one place a crate of the foundation can hold them. The median and the interquartile range
//! the rule compares are read here too, by the interpolation of the benches. It holds as well
//! the one conversion of a whole number to a real of the engine (`real`).

/// Setting default (task.noise.iqrs): a gap is read only past this many times the larger
/// interquartile range of the two (DEC-103).
pub const NOISE_IQRS: f64 = 2.0;

/// Setting default (task.noise.clock_steps): two medians whose ranges are both zero part
/// only past this many steps of the clock that timed them (DEC-103).
pub const ONE_STEP_FACTOR: f64 = 1.5;

/// The two factors of the rule, as the settings `task.noise.*` give them.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct NoiseRule {
    /// `task.noise.iqrs`: a gap is read only past this many times the larger interquartile
    /// range of the two.
    pub iqrs: f64,
    /// `task.noise.clock_steps`: two medians whose ranges are both zero part only past this
    /// many steps of the clock that timed them.
    pub clock_steps: f64,
}

/// The threshold of `rule` between two values of interquartile ranges `iqr_a` and `iqr_b`:
/// `rule.iqrs` times the larger. A gap at or under it is in the noise.
#[must_use]
pub fn noise_threshold(rule: &NoiseRule, iqr_a: f64, iqr_b: f64) -> f64 {
    rule.iqrs * iqr_a.max(iqr_b)
}

/// What the rule reads between two values.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Gap {
    /// Both interquartile ranges zero, the medians under `NoiseRule::clock_steps` steps of
    /// the clock apart.
    BelowTheClock,
    /// Apart by at most `NoiseRule::iqrs` times the larger interquartile range.
    InTheNoise,
    /// The first is lower, beyond the noise.
    FirstLower,
    /// The second is lower, beyond the noise.
    SecondLower,
}

/// `rule` between two medians `first` and `second`, each `(median, interquartile range)`,
/// `tick` the step of the clock that timed them when known.
#[must_use]
pub fn noise_gap(
    rule: &NoiseRule,
    first: (f64, f64),
    second: (f64, f64),
    tick: Option<f64>,
) -> Gap {
    gap_by(
        rule,
        first,
        second,
        tick.map(|step| rule.clock_steps * step),
    )
}

/// `rule` between two means `first` and `second`, each with the interquartile range of its
/// reads: no case of the clock.
#[must_use]
pub fn noise_gap_of_means(rule: &NoiseRule, first: (f64, f64), second: (f64, f64)) -> Gap {
    gap_by(rule, first, second, None)
}

/// The one definition of the rule.
fn gap_by(rule: &NoiseRule, first: (f64, f64), second: (f64, f64), clock_gap: Option<f64>) -> Gap {
    let ((a, iqr_a), (b, iqr_b)) = (first, second);
    let gap = (a - b).abs();
    if iqr_a == 0.0 && iqr_b == 0.0 && clock_gap.is_some_and(|step| gap < step) {
        Gap::BelowTheClock
    } else if gap <= noise_threshold(rule, iqr_a, iqr_b) {
        Gap::InTheNoise
    } else if a < b {
        Gap::FirstLower
    } else {
        Gap::SecondLower
    }
}

/// Writes the saturated narrowing of a whole number to a `u32` for one source width: the one
/// writing of "compared in the wider width, then converted", `u32::MAX` past what a `u32` holds,
/// never a conversion that truncates in silence. A constant function, which `TryFrom` is not yet
/// (its constant form is unstable in the standard library), so that a constant takes it too.
/// `$from` is at least as wide as `u32` on every target: the bound is compared in it.
macro_rules! saturated_narrowing {
    ($(#[$doc:meta])* $name:ident, $from:ty) => {
        $(#[$doc])*
        #[must_use]
        #[inline]
        pub const fn $name(value: $from) -> u32 {
            // Widening cast: exact; compared in the wider width first.
            if value > u32::MAX as $from {
                u32::MAX
            } else {
                // Checked above: the cast is exact.
                value as u32
            }
        }
    };
}

saturated_narrowing!(
    /// A count (a length, a rank) as a `u32`, `u32::MAX` past what a `u32` holds.
    saturated_u32,
    usize
);
saturated_narrowing!(
    /// A wide value as a `u32`, `u32::MAX` past what a `u32` holds: the same rule as
    /// [`saturated_u32`], for a value held on 64 bits.
    saturated_u32_of,
    u64
);
saturated_narrowing!(
    /// A very wide value (a count of milliseconds or of microseconds of a duration) as a `u32`,
    /// `u32::MAX` past what a `u32` holds: the same rule as [`saturated_u32`], for a value held
    /// on 128 bits.
    saturated_u32_of_u128,
    u128
);

/// A whole count as a real: exact up to 2⁵³, rounded to the nearest real beyond (a real
/// holds 53 bits of a number); no conversion that truncates in silence.
#[must_use]
pub fn real(count: u64) -> f64 {
    let high = saturated_u32_of(count >> 32);
    let low = saturated_u32_of(count & u64::from(u32::MAX));
    f64::from(high) * f64::from(1_u32 << 16) * f64::from(1_u32 << 16) + f64::from(low)
}

/// A real as a whole count, rounded down: none at or below zero (or for what is not a
/// number), `u64::MAX` past what a count holds. The whole part is read as the seconds of a
/// duration, which rounds the real to the nearest nanosecond first: a value less than half a
/// nanosecond under a whole number gives that number. No conversion that truncates in
/// silence; the one writing of it, for the rules of the engine.
#[must_use]
pub fn whole_of(value: f64) -> u64 {
    if value.is_nan() || value <= 0.0 {
        return 0;
    }
    core::time::Duration::try_from_secs_f64(value).map_or(u64::MAX, |whole| whole.as_secs())
}

/// A real as a whole count, rounded up after the same tolerance as `whole_of`: the real is
/// first rounded to the nearest nanosecond of a duration, so that a product that falls a
/// hair above a whole number gives that number (50 × 0.14 gives 7, not 8). None at or below
/// zero, `u64::MAX` past what a count holds. The one writing of it.
///
/// Zero is a whole number too: a positive value under half a nanosecond's worth of the
/// tolerance (below 5 × 10⁻¹⁰) gives 0, not 1; a caller that needs one at least says so.
#[must_use]
pub fn whole_rounded_up(value: f64) -> u64 {
    if value.is_nan() || value <= 0.0 {
        return 0;
    }
    core::time::Duration::try_from_secs_f64(value).map_or(u64::MAX, |whole| {
        whole
            .as_secs()
            .saturating_add(u64::from(whole.subsec_nanos() > 0))
    })
}

/// Fixed (math): the parts a quartile counts in, four quarters.
const QUARTERS: u64 = 4;

/// Fixed (math): the first quartile, one quarter.
const FIRST_QUARTER: u64 = 1;

/// Fixed (math): the third quartile, three quarters.
const THIRD_QUARTERS: u64 = 3;

/// Fixed (math): the two halves of a median, the middle of a sorted list: an odd count has a
/// middle, at half its count rounded down; an even one, a multiple of two, has none. The
/// one writing of it: the rules of the probe and of its settings read it here.
pub const MEDIAN_HALVES: u32 = 2;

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
    let first = quantile(sorted, FIRST_QUARTER, QUARTERS)?;
    let median = quantile(sorted, 1, u64::from(MEDIAN_HALVES))?;
    let third = quantile(sorted, THIRD_QUARTERS, QUARTERS)?;
    Some((median, third - first))
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// Rounded up after the tolerance of the rounding down: a product a hair above a whole
    /// number gives that number; a part of a nanosecond or more above gives the next one.
    #[test]
    fn a_count_rounds_up_after_the_same_tolerance() {
        assert_eq!(whole_rounded_up(real(50) * 0.14), 7);
        assert_eq!(whole_of(real(50) * 0.14), 7);
        assert_eq!(whole_rounded_up(7.5), 8);
        assert_eq!(whole_rounded_up(7.0), 7);
        assert_eq!(whole_rounded_up(0.0), 0);
        assert_eq!(whole_rounded_up(-1.0), 0);
        assert_eq!(whole_rounded_up(f64::NAN), 0);
        assert_eq!(whole_rounded_up(f64::INFINITY), u64::MAX);
        // Under the tolerance, a positive value is the whole number 0.
        assert_eq!(whole_rounded_up(f64::EPSILON), 0);
    }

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

    /// The rule of DEC-103: the defaults of `task.noise.*`.
    const DEC_103: NoiseRule = NoiseRule {
        iqrs: NOISE_IQRS,
        clock_steps: ONE_STEP_FACTOR,
    };

    #[test]
    fn the_rule_reads_the_noise_and_the_clock() {
        let rule = &DEC_103;
        assert_eq!(
            noise_gap(rule, (100.0, 0.0), (101.0, 0.0), Some(1.0)),
            Gap::BelowTheClock
        );
        assert_eq!(
            noise_gap(rule, (100.0, 0.0), (101.0, 0.0), None),
            Gap::FirstLower
        );
        assert_eq!(
            noise_gap(rule, (100.0, 0.0), (102.0, 0.0), Some(1.0)),
            Gap::FirstLower
        );
        assert_eq!(
            noise_gap(rule, (100.0, 5.0), (110.0, 2.0), Some(1.0)),
            Gap::InTheNoise
        );
        assert_eq!(
            noise_gap(rule, (120.0, 5.0), (100.0, 2.0), None),
            Gap::SecondLower
        );
        assert_eq!(
            noise_gap_of_means(rule, (100.0, 0.0), (100.5, 0.0)),
            Gap::FirstLower
        );
        assert_eq!(noise_threshold(rule, 3.0, 5.0), 10.0);
    }

    /// Each factor changes what the rule reads: a wider noise hides a gap the default reads,
    /// a coarser clock hides a gap of two steps.
    #[test]
    fn the_factors_of_the_rule_change_what_it_reads() {
        let wide = NoiseRule {
            iqrs: 4.0,
            ..DEC_103
        };
        assert_eq!(
            noise_gap(&DEC_103, (100.0, 2.0), (106.0, 2.0), None),
            Gap::FirstLower
        );
        assert_eq!(
            noise_gap(&wide, (100.0, 2.0), (106.0, 2.0), None),
            Gap::InTheNoise
        );
        let coarse = NoiseRule {
            clock_steps: 3.0,
            ..DEC_103
        };
        assert_eq!(
            noise_gap(&DEC_103, (100.0, 0.0), (102.0, 0.0), Some(1.0)),
            Gap::FirstLower
        );
        assert_eq!(
            noise_gap(&coarse, (100.0, 0.0), (102.0, 0.0), Some(1.0)),
            Gap::BelowTheClock
        );
    }
}
