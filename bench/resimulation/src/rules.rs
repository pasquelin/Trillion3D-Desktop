//! The rule of the bench, written before any measure
//! (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/011-plan-de-tests-et-mesures.md, « rafales,
//! mesurées »). The bench reads; it sets nothing to pass.

use bench_runner::NOT_MEASURED;
use serde_json::{Value, json};

use crate::fields;
use crate::settings::Settings;

/// The verdict of a rule held.
const HELD: &str = "held";
/// The verdict of a rule not held.
const NOT_HELD: &str = "not held";

/// The rule read on `result`, what the measured program printed: the 95th percentile of the longest
/// burst of the smallest predicted set is within the budget. The 95th percentile and not the median:
/// a burst that lasts too long once is an image missed once.
pub fn read(result: &Value, settings: &Settings) -> Value {
    let (predicted, steps) = settings.judged();
    let slow = result[fields::CASES]
        .as_array()
        .into_iter()
        .flatten()
        .find(|case| case[fields::PREDICTED] == predicted && case[fields::STEPS] == steps)
        .and_then(|case| case[fields::BURST_US]["p95"].as_f64());
    let verdict = match slow {
        None => NOT_MEASURED,
        Some(slow) if slow <= settings.burst_most_us as f64 => HELD,
        Some(_) => NOT_HELD,
    };
    json!({
        "a_burst_fits_its_budget": {
            "rule": "the 95th percentile of the longest burst of the smallest predicted set is within \
                     the budget",
            "verdict": verdict,
            fields::PREDICTED: predicted,
            fields::STEPS: steps,
            "p95_us": slow,
            "budget_us": settings.burst_most_us,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The verdict on a result whose judged case has `p95` for its 95th percentile.
    fn verdict(p95: f64) -> Value {
        let settings = Settings::defaults();
        let (predicted, steps) = settings.judged();
        let case = |predicted: u64, p95: f64| {
            json!({
                fields::PREDICTED: predicted,
                fields::STEPS: steps,
                fields::BURST_US: { "p95": p95 },
            })
        };
        // Another case, far past the budget, which the rule does not read.
        let result = json!({ fields::CASES: [case(predicted + 1, 1e9), case(predicted, p95)] });
        read(&result, &settings)["a_burst_fits_its_budget"]["verdict"].clone()
    }

    #[test]
    fn the_rule_reads_the_longest_burst_of_the_smallest_set() {
        assert_eq!(verdict(4200.0), HELD);
        assert_eq!(verdict(4201.0), NOT_HELD);
        let none = read(&json!({}), &Settings::defaults());
        assert_eq!(none["a_burst_fits_its_budget"]["verdict"], NOT_MEASURED);
    }
}
