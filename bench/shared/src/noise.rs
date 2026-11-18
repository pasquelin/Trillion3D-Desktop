//! The noise rule of DEC-103, one function for every verdict of a bench that reads it: two
//! values, each with its interquartile range, are told apart only past `NOISE_IQRS` times the
//! larger of the two ranges; and never when both ranges are zero and the values part by one
//! tick of the clock at most, the most the clock can tell apart.

/// The factor of the rule: a gap is read only past this many times the larger interquartile
/// range of the two (DEC-103).
pub const NOISE_IQRS: f64 = 2.0;

/// What the rule reads between two values.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gap {
    /// Both interquartile ranges zero, the values one tick of the clock apart at most.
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

/// The rule between `first` and `second`, each a value and its interquartile range, in the unit
/// of `tick` (the step of the clock that timed them, when known).
pub fn noise_gap(first: (f64, f64), second: (f64, f64), tick: Option<f64>) -> Gap {
    let ((a, iqr_a), (b, iqr_b)) = (first, second);
    let gap = (a - b).abs();
    if iqr_a == 0.0 && iqr_b == 0.0 && tick.is_some_and(|t| gap <= t) {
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
        // Neither moves, one tick apart: nothing is told.
        assert_eq!(
            noise_gap((10.0, 0.0), (51.0, 0.0), Some(41.0)),
            Gap::BelowTheClock
        );
        assert_eq!(
            noise_gap((10.0, 0.0), (52.0, 0.0), Some(41.0)),
            Gap::FirstLower
        );
        // A range that moves: the clock does not hide it.
        assert_eq!(
            noise_gap((10.0, 0.0), (40.0, 1.0), Some(41.0)),
            Gap::FirstLower
        );
        assert_eq!(noise_gap((10.0, 0.0), (10.0, 0.0), None), Gap::InTheNoise);
        assert_eq!(Gap::FirstLower.words("a", "b"), "a");
        assert_eq!(
            Gap::BelowTheClock.words("a", "b"),
            "below the clock's resolution"
        );
    }
}
