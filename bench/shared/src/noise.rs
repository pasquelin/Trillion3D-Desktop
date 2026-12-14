//! The noise rule of DEC-103, one rule under two names, for every verdict of a bench that reads it:
//! two values, each with its interquartile range, are told apart only past [`noise_iqrs`] times the
//! larger of the two ranges, the setting `dev.bench.noise_iqr_permille`. For medians only
//! ([`noise_gap`]), the clock's case: never when both ranges are zero and the medians part by under
//! `ONE_STEP_FACTOR` ticks (1.5, the factor of `clock.rs`). Readings are whole nanoseconds, the
//! tick a real (41.67 ns): two medians one tick apart part by 41, 42 or 43 ns, all under 1.5 ticks.
//!
//! That clock case is for values read in whole steps: medians ([`noise_gap`]). A mean of many
//! reads is not ([`noise_gap_of_means`]): it falls between the steps, true to a small share of
//! one, so a gap under a step is a gap it can tell; it has no clock case, and only the
//! interquartile ranges decide.
//!
//! The words are here too: the rule as a result writes it ([`noise_rule_text`],
//! [`noise_rule_text_with_the_clock`]), taken by every `noise_rule` and by the decision rules
//! that quote it whole; the threshold a result publishes beside a verdict ([`noise_threshold`]);
//! and the two verdicts that tell nothing ([`IN_THE_NOISE`], [`BELOW_THE_CLOCK`]). A bench that
//! recalls the rule in its own words reads its factors here ([`noise_iqrs`], `ONE_STEP_FACTOR`).

use crate::clock::ONE_STEP_FACTOR;
use serde_json::{Value, json};

/// Setting default (dev.bench.noise_iqr_permille): the factor of the rule DEC-103 sets for
/// every verdict a bench publishes, in thousandths: a gap is read only past twice the larger
/// interquartile range of the two.
pub const DEFAULT_NOISE_IQR_PERMILLE: u64 = 2000;

/// Setting bound (dev.bench.noise_iqr_permille): the least factor, one thousandth: none would
/// read every gap, the noise with it.
pub const LEAST_NOISE_IQR_PERMILLE: u64 = 1;

/// Setting bound (dev.bench.noise_iqr_permille): the most factor, a hundred times the larger
/// interquartile range of the two, fifty times the factor DEC-103 sets: no rule a report reads
/// asks for more, and past it a slip of the keyboard is refused at the start of the bench. It
/// does not silence the rule wholly: when both interquartile ranges are zero (a count, a series
/// that never varies), the rule reads every gap the clock can tell, whatever the factor.
pub const MOST_NOISE_IQR_PERMILLE: u64 = 100_000;

/// Fixed (math): the thousandths in one, to read the factor of the rule from its setting.
const PERMILLE_IN_ONE: f64 = 1000.0;

/// The factor of the rule: a gap is read only past this many times the larger interquartile
/// range of the two. The setting `dev.bench.noise_iqr_permille`, from its variable
/// `T3DD_BENCH_NOISE_IQR_PERMILLE` or its default, read once by the process; every verdict of
/// the process reads the one value, and each result writes it in its rule.
///
/// # Panics
///
/// When the variable holds a value that is not a whole number from
/// [`LEAST_NOISE_IQR_PERMILLE`] to [`MOST_NOISE_IQR_PERMILLE`], with the message that says so:
/// never replaced. A run of a bench refuses that value before it starts (exit status 2); only a
/// process that reads the rule without a run gets here.
pub fn noise_iqrs() -> f64 {
    match crate::noise_iqr_permille() {
        Ok(permille) => factor_of(permille),
        Err(message) => panic!("{message}"),
    }
}

/// The factor `permille` thousandths give.
fn factor_of(permille: u64) -> f64 {
    // Exact for every whole number under 2^53, far past any factor of the rule.
    permille as f64 / PERMILLE_IN_ONE
}

/// The verdict of a gap within the noise ([`Gap::InTheNoise`]), as a result writes it.
pub const IN_THE_NOISE: &str = "in the noise";

/// The verdict of a gap below the clock's resolution ([`Gap::BelowTheClock`]), as a result
/// writes it.
pub const BELOW_THE_CLOCK: &str = "below the clock's resolution";

/// The words a result writes of a figure, a comparison or a verdict that was not measured: among
/// them, those of the rule when one of its figures is not a number or is infinite (a series with
/// no value): no gap is told, the comparison is not measured.
pub const NOT_MEASURED: &str = "not measured";

/// The words a result writes of a case the design names that this machine cannot measure, the
/// matter blocked only where the machine lacks it (DEC-142): another machine measures it.
pub(crate) const BLOCKED_HERE: &str = "blocked here";

/// The field of a result that lists what the design names and this machine does not measure
/// (DEC-142, DEC-148), each written by [`case_not_measured`] or [`machine_blocked_here`].
pub const DESIGNED_NOT_MEASURED_HERE: &str = "designed_not_measured_here";

/// What a result writes of a matter the design names that a run does not measure (DEC-142,
/// DEC-148): `{ <kind>: <named>, "status": <status>, "why": <why> }`, in that order; the one
/// writing of it, under [`case_not_measured`] and [`machine_blocked_here`].
fn said_not_measured(kind: &str, named: &str, status: &str, why: &str) -> Value {
    json!({ kind: named, "status": status, "why": why })
}

/// A case the design names that this run does not measure, and why: `case`, then `status`
/// [`NOT_MEASURED`], then `why`.
pub fn case_not_measured(case: &str, why: &str) -> Value {
    said_not_measured("case", case, NOT_MEASURED, why)
}

/// A machine the design names that this one cannot measure for (DEC-142), and why: `machine`,
/// then `status` « blocked here » (`BLOCKED_HERE`), then `why`.
pub fn machine_blocked_here(machine: &str, why: &str) -> Value {
    said_not_measured("machine", machine, BLOCKED_HERE, why)
}

/// The threshold of the rule between two values of interquartile ranges `iqr_a` and `iqr_b`:
/// [`noise_iqrs`] times the larger. A gap at or under it is in the noise; a result publishes it
/// beside a verdict.
pub fn noise_threshold(iqr_a: f64, iqr_b: f64) -> f64 {
    noise_iqrs() * iqr_a.max(iqr_b)
}

/// The rule as a result writes it (`noise_rule`), for a bench that compares two medians and
/// gives no step of the clock (`noise_gap(.., None)`), its factor read here. A bench adds what
/// is its own after it.
pub fn noise_rule_text() -> String {
    format!(
        "DEC-103, the noise rule of bench_runner between two medians (noise_gap), no step of the \
         clock given: {}",
        rule_words(noise_iqrs())
    )
}

/// The rule as a result writes it (`noise_rule`), for a bench that compares two medians and
/// gives the step of the clock (`noise_gap(.., Some(step))`): the clock's case too, its factor
/// read in `clock.rs`. A bench adds what is its own after it (the unit of its step, a reading
/// of means).
pub fn noise_rule_text_with_the_clock() -> String {
    format!(
        "DEC-103, the noise rule of bench_runner between two medians (noise_gap), the step of the \
         clock given: {}; both ranges zero and the gap under {ONE_STEP_FACTOR} steps of the \
         clock: {BELOW_THE_CLOCK}",
        rule_words(noise_iqrs())
    )
}

/// The words both texts share: the threshold of the rule at the factor `iqrs`, and the verdict
/// within it.
fn rule_words(iqrs: f64) -> String {
    format!(
        "a gap is read only past {iqrs} times the larger interquartile range of the two; \
         otherwise: {IN_THE_NOISE}"
    )
}

/// What the rule reads between two values.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gap {
    /// Both interquartile ranges zero, the values under `ONE_STEP_FACTOR` ticks of the clock
    /// apart: one tick at most.
    BelowTheClock,
    /// Apart by at most [`noise_iqrs`] times the larger interquartile range.
    InTheNoise,
    /// The first is lower, beyond the noise.
    FirstLower,
    /// The second is lower, beyond the noise.
    SecondLower,
    /// A median, a mean or a range not a number or infinite (a series with no value): nothing
    /// is told, the comparison is not measured.
    NotMeasured,
}

impl Gap {
    /// The verdict in words: the two that say nothing are the rule's; a lower value is named by
    /// the caller (`first_lower`, `second_lower`).
    pub fn words(self, first_lower: &'static str, second_lower: &'static str) -> &'static str {
        match self {
            Gap::BelowTheClock => BELOW_THE_CLOCK,
            Gap::InTheNoise => IN_THE_NOISE,
            Gap::FirstLower => first_lower,
            Gap::SecondLower => second_lower,
            Gap::NotMeasured => NOT_MEASURED,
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

/// The one definition of the rule: not measured when a figure is not finite; below the clock
/// when both ranges are zero and the gap is under `clock_gap`, when there is one; then in the
/// noise, or the lower value.
fn rule(first: (f64, f64), second: (f64, f64), clock_gap: Option<f64>) -> Gap {
    let ((a, iqr_a), (b, iqr_b)) = (first, second);
    if ![a, iqr_a, b, iqr_b].iter().all(|figure| figure.is_finite()) {
        return Gap::NotMeasured;
    }
    let gap = (a - b).abs();
    if iqr_a == 0.0 && iqr_b == 0.0 && clock_gap.is_some_and(|g| gap < g) {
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

    /// A figure that is not a number (an empty series) or infinite tells no gap: not measured,
    /// never a lower value, whichever side it is on.
    #[test]
    fn a_figure_not_finite_is_not_measured() {
        for (first, second) in [
            ((f64::NAN, 1.0), (10.0, 1.0)),
            ((10.0, 1.0), (f64::NAN, 1.0)),
            ((10.0, f64::NAN), (12.0, 1.0)),
            ((10.0, 1.0), (f64::INFINITY, 1.0)),
        ] {
            let tick = Some(1.0);
            assert_eq!(
                noise_gap(first, second, tick),
                Gap::NotMeasured,
                "{first:?} {second:?}"
            );
            assert_eq!(
                noise_gap_of_means(first, second).words("first", "second"),
                NOT_MEASURED,
                "{first:?} {second:?}"
            );
        }
    }

    #[test]
    fn the_rule_reads_the_threshold_and_never_under_one_tick() {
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
        assert_eq!(Gap::InTheNoise.words("a", "b"), IN_THE_NOISE);
        assert_eq!(IN_THE_NOISE, "in the noise");
    }

    #[test]
    fn the_threshold_is_the_factor_times_the_larger_range() {
        assert_eq!(noise_threshold(1.0, 0.5), 2.0);
        assert_eq!(noise_threshold(0.5, 1.5), 3.0);
        assert_eq!(noise_threshold(0.0, 0.0), 0.0);
        // The rule reads the same threshold: a gap at it is in the noise, past it is read.
        let at = 10.0 + noise_threshold(1.0, 0.5);
        assert_eq!(noise_gap((10.0, 1.0), (at, 0.5), None), Gap::InTheNoise);
        assert_eq!(
            noise_gap((10.0, 1.0), (at + 0.1, 0.5), None),
            Gap::FirstLower
        );
    }

    /// At its default, the factor is two interquartile ranges, and the rule is written word
    /// for word as it was when the factor was not a setting: no verdict and no text a result
    /// publishes changes. Another factor is written as it reads.
    #[test]
    fn the_default_factor_writes_the_rule_as_before() {
        assert_eq!(factor_of(DEFAULT_NOISE_IQR_PERMILLE), 2.0);
        assert_eq!(
            rule_words(factor_of(DEFAULT_NOISE_IQR_PERMILLE)),
            "a gap is read only past 2 times the larger interquartile range of the two; \
             otherwise: in the noise"
        );
        assert_eq!(
            rule_words(factor_of(2500)),
            "a gap is read only past 2.5 times the larger interquartile range of the two; \
             otherwise: in the noise"
        );
        assert_eq!(factor_of(LEAST_NOISE_IQR_PERMILLE), 0.001);
    }

    #[test]
    fn the_rule_is_written_with_its_factors() {
        let without = noise_rule_text();
        let with = noise_rule_text_with_the_clock();
        for text in [&without, &with] {
            assert!(
                text.starts_with("DEC-103, the noise rule of bench_runner"),
                "{text}"
            );
            assert!(
                text.contains(&format!("past {} times the larger", noise_iqrs())),
                "{text}"
            );
            assert!(
                text.contains(&format!("otherwise: {IN_THE_NOISE}")),
                "{text}"
            );
        }
        assert!(without.contains("no step of the clock given"), "{without}");
        assert!(!without.contains(BELOW_THE_CLOCK), "{without}");
        assert!(
            with.ends_with(&format!(
                "under {ONE_STEP_FACTOR} steps of the clock: {BELOW_THE_CLOCK}"
            )),
            "{with}"
        );
    }
}
