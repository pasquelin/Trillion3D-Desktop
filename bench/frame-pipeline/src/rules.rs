//! The two rules of the scenario « graph replaced while the conductor runs », written before any
//! measure (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md, F1.11 and F1.15).
//! The bench reads; it sets nothing to pass.

use bench_runner::{
    Gap, NOT_MEASURED, noise_gap, noise_rule_text_with_the_clock, noise_threshold,
    written_median_iqr,
};
use serde_json::{Value, json};

use crate::fields;

/// The verdict of a rule held.
const HELD: &str = "held";
/// The verdict of a rule not held.
const NOT_HELD: &str = "not held";

/// F1.11: the median of the cycles that exchange, less that of the same cycles when no graph waits,
/// under `most_ns`. A gap in the noise is held when the noise itself is under `most_ns`: past it,
/// the machine tells nothing.
fn exchange(cycles: &Value, tick: Option<f64>, most_ns: f64) -> Value {
    let rule = "the median of the cycles that exchange a graph, less that of the cycles with none \
                waiting, is under the budget (F1.11)";
    let read = |kind: &str| written_median_iqr(&cycles[kind]);
    let (Some(with), Some(without)) = (read(fields::EXCHANGE), read(fields::NONE_WAITING)) else {
        return json!({ "rule": rule, "verdict": NOT_MEASURED });
    };
    let delay = with.0 - without.0;
    let noise = noise_threshold(with.1, without.1);
    let verdict = match noise_gap(with, without, tick) {
        Gap::NotMeasured => NOT_MEASURED,
        Gap::InTheNoise if noise >= most_ns => NOT_MEASURED,
        _ if delay < most_ns => HELD,
        _ => NOT_HELD,
    };
    json!({
        "rule": rule,
        "verdict": verdict,
        "delay_ns": delay,
        "noise_ns": noise,
        "budget_ns": most_ns,
    })
}

/// F1.15: an image with no graph waiting costs the same for a stage whose graph was replaced and
/// for one whose graph never was: no gap past the noise that makes the first slower.
fn none_waiting(cycles: &Value, tick: Option<f64>) -> Value {
    let rule = "the cycles with no graph waiting cost the same for a stage whose graph was \
                replaced and for one whose graph never was, to the noise (F1.15)";
    let read = |kind: &str| written_median_iqr(&cycles[kind]);
    let (Some(after), Some(never)) = (read(fields::NONE_WAITING), read(fields::NEVER_REPLACED))
    else {
        return json!({ "rule": rule, "verdict": NOT_MEASURED });
    };
    let verdict = match noise_gap(after, never, tick) {
        Gap::NotMeasured => NOT_MEASURED,
        Gap::SecondLower => NOT_HELD,
        Gap::BelowTheClock | Gap::InTheNoise | Gap::FirstLower => HELD,
    };
    json!({
        "rule": rule,
        "verdict": verdict,
        "gap_ns": after.0 - never.0,
        "noise_ns": noise_threshold(after.1, never.1),
    })
}

/// The rules read on `result`, what the measured program printed.
pub fn read(result: &Value, exchange_most_ns: u64) -> Value {
    let cycles = &result[fields::CYCLE_NS];
    let tick = result[fields::TICK_NS].as_f64();
    json!({
        "noise_rule": noise_rule_text_with_the_clock(),
        "an_exchange_delays_its_cycle": exchange(cycles, tick, exchange_most_ns as f64),
        "no_cost_when_none_waits": none_waiting(cycles, tick),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A result of the measured program: the median and the range of each kind.
    fn result(never: (f64, f64), waiting: (f64, f64), exchange: (f64, f64)) -> Value {
        let spread = |(median, iqr): (f64, f64)| json!({ "median": median, "iqr": iqr });
        json!({
            fields::TICK_NS: 41.0,
            fields::CYCLE_NS: {
                fields::NEVER_REPLACED: spread(never),
                fields::NONE_WAITING: spread(waiting),
                fields::EXCHANGE: spread(exchange),
            },
        })
    }

    fn verdicts(result: &Value) -> [Value; 2] {
        let read = read(result, 10_000);
        ["an_exchange_delays_its_cycle", "no_cost_when_none_waits"]
            .map(|rule| read[rule]["verdict"].clone())
    }

    #[test]
    fn a_small_delay_and_equal_images_hold_both_rules() {
        let result = result((2000.0, 100.0), (2050.0, 100.0), (3000.0, 200.0));
        assert_eq!(verdicts(&result), [HELD, HELD]);
    }

    #[test]
    fn a_delay_past_the_budget_and_a_dearer_image_hold_none() {
        let result = result((2000.0, 100.0), (2500.0, 100.0), (12_500.0, 200.0));
        assert_eq!(verdicts(&result), [NOT_HELD, NOT_HELD]);
    }

    #[test]
    fn a_noise_past_the_budget_or_no_figure_tells_nothing() {
        let noisy = result((2000.0, 100.0), (2000.0, 100.0), (3000.0, 6000.0));
        assert_eq!(verdicts(&noisy), [NOT_MEASURED, HELD]);
        assert_eq!(verdicts(&json!({})), [NOT_MEASURED, NOT_MEASURED]);
    }
}
