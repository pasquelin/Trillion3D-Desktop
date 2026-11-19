//! The noise rule of DEC-103, one function for every verdict of a bench that reads it: two
//! values, each with its interquartile range, are told apart only past `NOISE_IQRS` times the
//! larger of the two ranges; and never when both ranges are zero and the values part by one
//! tick of the clock at most, the most the clock can tell apart. Readings are whole
//! nanoseconds, the tick a real (41.67 ns): two medians one tick apart part by 41, 42 or 43 ns,
//! so a gap under `ONE_STEP_FACTOR` ticks (1.5, the factor of `clock.rs`) is one tick at most.
//!
//! That clock case is for values read in whole steps: medians ([`noise_gap`]). A mean of many
//! reads is not ([`noise_gap_of_means`]): it falls between the steps, true to a small share of
//! one, so a gap under a step is a gap it can tell; it has no clock case, and only the
//! interquartile ranges decide.

use crate::clock::ONE_STEP_FACTOR;

/// The factor of the rule: a gap is read only past this many times the larger interquartile
/// range of the two (DEC-103).
pub const NOISE_IQRS: f64 = 2.0;

/// What the rule reads between two values.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gap {
    /// Both interquartile ranges zero, the values under `ONE_STEP_FACTOR` ticks of the clock
    /// apart: one tick at most.
    BelowTheClock,
    /// Apart by at most `NOISE_IQRS` times the larger interquartile range.
    InTheNoise,
    /// The first is lower, beyond the noise.
    FirstLower,
    /// The second is lower, beyond the noise.
    SecondLower,
}

impl Gap {
    /// The verdict in words: the two that say nothing are the rule's; a lower value is named by
    /// the caller (`first_lower`, `second_lower`).
    pub fn words(self, first_lower: &'static str, second_lower: &'static str) -> &'static str {
        match self {
            Gap::BelowTheClock => "below the clock's resolution",
            Gap::InTheNoise => "in the noise",
            Gap::FirstLower => first_lower,
            Gap::SecondLower => second_lower,
        }
    }
}

/// The rule between two medians `first` and `second`, each with its interquartile range, in the
/// unit of `tick` (the step of the clock that timed them, when known): below the clock when both
/// ranges are zero and the gap is under `ONE_STEP_FACTOR` ticks.
pub fn noise_gap(first: (f64, f64), second: (f64, f64), tick: Option<f64>) -> Gap {
    rule(first, second, tick.map(|t| ONE_STEP_FACTOR * t))
}

/// The rule between two means `first` and `second`, each with the interquartile range of its
/// reads: no clock case, a mean being read between the steps of the clock.
pub fn noise_gap_of_means(first: (f64, f64), second: (f64, f64)) -> Gap {
    rule(first, second, None)
}

/// The one definition of the rule: below the clock when both ranges are zero and the gap is
/// under `clock_gap`, when there is one; then in the noise, or the lower value.
fn rule(first: (f64, f64), second: (f64, f64), clock_gap: Option<f64>) -> Gap {
    let ((a, iqr_a), (b, iqr_b)) = (first, second);
    let gap = (a - b).abs();
    if iqr_a == 0.0 && iqr_b == 0.0 && clock_gap.is_some_and(|g| gap < g) {
        Gap::BelowTheClock
    } else if gap <= NOISE_IQRS * iqr_a.max(iqr_b) {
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
    fn the_rule_reads_twice_the_larger_range_and_never_under_one_tick() {
        assert_eq!(noise_gap((10.0, 1.0), (12.0, 0.5), None), Gap::InTheNoise);
        assert_eq!(noise_gap((10.0, 1.0), (12.5, 0.5), None), Gap::FirstLower);
        assert_eq!(noise_gap((12.5, 0.5), (10.0, 1.0), None), Gap::SecondLower);
        // Neither moves, one tick of 41.67 ns apart, read 42 or 43 ns apart in whole
        // nanoseconds: nothing is told. Two ticks apart (83 ns), the gap is read.
        let tick = Some(125.0 / 3.0);
        assert_eq!(
            noise_gap((41.0, 0.0), (83.0, 0.0), tick),
            Gap::BelowTheClock
        );
        assert_eq!(
            noise_gap((41.0, 0.0), (84.0, 0.0), tick),
            Gap::BelowTheClock
        );
        assert_eq!(
            noise_gap((84.0, 0.0), (41.0, 0.0), tick),
            Gap::BelowTheClock
        );
        assert_eq!(noise_gap((41.0, 0.0), (124.0, 0.0), tick), Gap::FirstLower);
        // A range that moves: the clock does not hide it.
        assert_eq!(
            noise_gap((10.0, 0.0), (40.0, 1.0), Some(41.0)),
            Gap::FirstLower
        );
        assert_eq!(noise_gap((10.0, 0.0), (10.0, 0.0), None), Gap::InTheNoise);
        // Two means under a step apart, neither range moving: read, no clock case.
        assert_eq!(
            noise_gap_of_means((41.0, 0.0), (60.0, 0.0)),
            Gap::FirstLower
        );
        assert_eq!(
            noise_gap_of_means((60.0, 0.0), (41.0, 0.0)),
            Gap::SecondLower
        );
        assert_eq!(
            noise_gap_of_means((10.0, 1.0), (12.0, 0.5)),
            Gap::InTheNoise
        );
        assert_eq!(
            noise_gap_of_means((10.0, 0.0), (10.0, 0.0)),
            Gap::InTheNoise
        );
        assert_eq!(Gap::FirstLower.words("a", "b"), "a");
        assert_eq!(
            Gap::BelowTheClock.words("a", "b"),
            "below the clock's resolution"
        );
    }
}
