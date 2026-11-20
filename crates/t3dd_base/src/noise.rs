//! The noise rule of DEC-103, written once for the engine and its benches: two values, each
//! with its interquartile range, are told apart only past `NOISE_IQRS` times the larger of
//! the two ranges. Between two medians read in whole steps of a clock, one more case: when
//! both ranges are zero and the medians part by under `ONE_STEP_FACTOR` steps, only the
//! clock tells them apart, and nothing is read. A mean of many reads falls between the steps
//! of the clock: it has no such case.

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

#[cfg(test)]
mod tests {
    use super::*;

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
