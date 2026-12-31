//! The reading of the figures, by the rules of the demand written before the measure
//! (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, « Banc neuf — `bench/prep-pistes/` »; README.md,
//! « Règles de décision »): the statistics of each case, the forms of the time read against each
//! other by the shared noise rule, the share of an image's period, and the round trip.

use crate::fields;
use bench_runner::{Gap, noise_gap, noise_rule_text_with_the_clock, noise_threshold, spread};
use serde_json::{Value, json};

/// The step of the clock divided by the curves of a pass, in ns.
const CLOCK_STEP_PER_CURVE: &str = "step_of_the_clock_ns_per_curve";

/// The forms of the time in seconds, read against the ticks ([`fields::TICKS`]).
pub const FLOAT_FORMS: [&str; 2] = [fields::F32_SECONDS, fields::F64_SECONDS];

/// The rule as the result writes it: the shared words, then what is this bench's own.
pub fn noise_rule() -> String {
    format!(
        "{}. The values read are the nanoseconds per curve of one image; the step of the clock in \
         that unit is clock_step_ns divided by the passes of a sample and the curves of a pass, \
         the coarser of the two cases compared",
        noise_rule_text_with_the_clock()
    )
}

/// The rule of the cost, the demand's proposed reading, retained by `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (§12, question 1 of
/// the second pass).
const COST_RULE: &str = "The time in whole ticks is decided (001-scene-sommaire-et-validation.md §3.20) and this bench does \
                         not question it. Where the ticks cost more than float seconds beyond the \
                         noise, the gap is published and the architect of the scene's spec seeks its \
                         cause by amendment (for example a change of rate prepared once per \
                         curve), the format unchanged. Both float witnesses are measured, f32 and \
                         f64.";

/// The rule of the round trip.
const ROUNDTRIP_RULE: &str = "The round trip of the ticks must be exact: 0 key differing and 0 \
                              key on another image; one is a defect, reviewed before the gate. \
                              For the float seconds, the keys whose time read falls on another \
                              image than their exact instant are published.";

/// One case as read: its form and reading, the nanoseconds per curve, the step of the clock in
/// that unit.
struct Case {
    form: String,
    reading: String,
    per_curve: Value,
    per_image: Value,
    step: Option<f64>,
}

/// The cases of a group, read from the timed program's samples (ns per pass, a pass being one
/// image of `curves` curves).
fn cases(group: &Value, curves: f64, clock_step_ns: Option<f64>, period_ns: f64) -> Vec<Case> {
    group[fields::CASES]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            let per_pass: Vec<f64> = bench_runner::written_numbers(&c["samples_ns_per_pass"]);
            let per_curve: Vec<f64> = per_pass.iter().map(|ns| ns / curves).collect();
            let passes = c["passes_per_sample"].as_f64().unwrap_or(1.0);
            let mut per_image = spread(&per_pass);
            if let Some(m) = per_image["median"].as_f64() {
                per_image["median_share_of_the_image_period"] = json!(m / period_ns);
            }
            Case {
                form: c[fields::FORM].as_str().unwrap_or("").to_owned(),
                reading: c[fields::READING].as_str().unwrap_or("").to_owned(),
                per_curve: spread(&per_curve),
                per_image,
                step: clock_step_ns.map(|s| s / (passes * curves)),
            }
        })
        .collect()
}

/// The ticks against one float form, in one reading: the gap and the comparison as written.
fn compare(ticks: &Case, float: &Case) -> Option<(Gap, Value)> {
    let (a, b) = (
        bench_runner::written_median_iqr(&ticks.per_curve)?,
        bench_runner::written_median_iqr(&float.per_curve)?,
    );
    let step = ticks.step.zip(float.step).map(|(x, y)| x.max(y));
    let gap = noise_gap(a, b, step);
    let verdict = gap.words("ticks lower", "float seconds lower");
    let reading = match gap {
        Gap::SecondLower => {
            "the ticks cost more beyond the noise: the gap is published, and the \
                             architect of the scene's spec seeks its cause by amendment, the format \
                             unchanged"
        }
        Gap::FirstLower => "the ticks cost less beyond the noise",
        Gap::InTheNoise | Gap::BelowTheClock => "no gap told: the ticks cost no more",
        Gap::NotMeasured => "not measured: a figure of the two is not a number",
    };
    let written = json!({
        "against": float.form,
        fields::READING: ticks.reading,
        "ticks_ns_per_curve": a.0,
        "float_ns_per_curve": b.0,
        "gap_ns_per_curve": a.0 - b.0,
        "ticks_over_float": a.0 / b.0,
        "threshold_ns_per_curve": noise_threshold(a.1, b.1),
        CLOCK_STEP_PER_CURVE: step,
        "verdict": verdict,
        "ticks_cost_more": gap == Gap::SecondLower,
        "decision": reading,
    });
    Some((gap, written))
}

/// The part `evaluate`, read: every case's statistics, every comparison, and their count.
pub fn evaluate(raw: &Value, period_ns: f64) -> Value {
    let curves = raw[fields::CURVES].as_f64().unwrap_or(1.0);
    let clock_step_ns = raw[fields::CLOCK_STEP_NS].as_f64();
    let mut groups = Vec::new();
    let (mut more, mut less, mut none) = (0u64, 0u64, 0u64);
    let mut costing_more = Vec::new();
    for group in raw[fields::GROUPS].as_array().into_iter().flatten() {
        let cases = cases(group, curves, clock_step_ns, period_ns);
        let mut comparisons = Vec::new();
        for ticks in cases.iter().filter(|c| c.form == fields::TICKS) {
            for float in cases
                .iter()
                .filter(|c| c.reading == ticks.reading && FLOAT_FORMS.contains(&c.form.as_str()))
            {
                if let Some((gap, mut c)) = compare(ticks, float) {
                    // Every comparison says its group, so that each reads alone.
                    c[fields::CURVE_RATE] = group[fields::CURVE_RATE].clone();
                    c[fields::KIND] = group[fields::KIND].clone();
                    match gap {
                        Gap::SecondLower => {
                            more += 1;
                            costing_more.push(c.clone());
                        }
                        Gap::FirstLower => less += 1,
                        Gap::InTheNoise | Gap::BelowTheClock => none += 1,
                        // Neither more nor less: a comparison not measured is counted nowhere.
                        Gap::NotMeasured => {}
                    }
                    comparisons.push(c);
                }
            }
        }
        let read: Vec<Value> = cases
            .iter()
            .map(|c| {
                json!({
                    fields::FORM: c.form,
                    fields::READING: c.reading,
                    "ns_per_curve": c.per_curve,
                    "ns_per_image": c.per_image,
                    CLOCK_STEP_PER_CURVE: c.step,
                })
            })
            .collect();
        // Null when nothing was compared: no check is not a check that holds.
        let holds: Option<bool> = group[fields::SEQUENTIAL_EQUALS_RANDOM]
            .as_object()
            .into_iter()
            .flat_map(|m| m.values())
            .filter_map(|v| v[fields::VALUES_DIFFERING].as_u64())
            .map(|differing| differing == 0)
            .reduce(|a, b| a && b);
        groups.push(json!({
            fields::CURVE_RATE: group[fields::CURVE_RATE],
            fields::KIND: group[fields::KIND],
            fields::LAST_TICK: group[fields::LAST_TICK],
            fields::CASES: read,
            "comparisons": comparisons,
            fields::AGREEMENT: group[fields::AGREEMENT],
            fields::SEQUENTIAL_EQUALS_RANDOM: group[fields::SEQUENTIAL_EQUALS_RANDOM],
            "sequential_equals_random_holds": holds,
        }));
    }
    json!({
        "rule": COST_RULE,
        "image_period_ns": period_ns,
        // The scale of the values evaluated, which `largest_difference_on_the_same_keys` of each
        // group is read against.
        fields::DATA_RANGES: raw[fields::DATA_RANGES],
        // The step of the clock, read in the measured process, and the changes it was read over
        // (bench_runner, clock_step_ns): the noise rule's step comes from it.
        fields::CLOCK_STEP_NS: raw[fields::CLOCK_STEP_NS],
        fields::CLOCK_STEP_CHANGES: raw[fields::CLOCK_STEP_CHANGES],
        "comparisons": {
            "ticks_cost_more_beyond_the_noise": more,
            "ticks_cost_less_beyond_the_noise": less,
            "no_gap_told": none,
        },
        "where_the_ticks_cost_more": costing_more,
        fields::GROUPS: groups,
    })
}

/// The part `roundtrip`, read: each case with its verdict.
pub fn roundtrip(raw: &Value) -> Value {
    let mut defects = 0u64;
    let cases: Vec<Value> = raw[fields::CASES]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            let zero = |key: &str| c[key].as_u64() == Some(0);
            let back = zero(fields::KEYS_DIFFERING)
                && zero(fields::CURVES_DIFFERING)
                && zero(fields::MISPLACED);
            let mut c = c.clone();
            let verdict = if c[fields::FORM] == fields::TICKS {
                if back && zero(fields::KEYS_ON_ANOTHER_IMAGE_EXACT) {
                    "exact"
                } else {
                    defects += 1;
                    "defect: reviewed before the gate"
                }
            } else if back {
                "every key back bit for bit; the keys on another image are published"
            } else {
                "keys not back bit for bit: the float writers or the reader are at fault"
            };
            c["verdict"] = json!(verdict);
            c
        })
        .collect();
    json!({
        "rule": ROUNDTRIP_RULE,
        "ticks_defects": defects,
        fields::CASES: cases,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(ticks: &[f64], float: &[f64]) -> Value {
        json!({
            "curve_rate": "120",
            "kind": "linear",
            "cases": [
                { "form": "ticks", "reading": "random", "passes_per_sample": 100, "samples_ns_per_pass": ticks },
                { "form": "f32-seconds", "reading": "random", "passes_per_sample": 100, "samples_ns_per_pass": float },
            ],
            "sequential_equals_random": {},
        })
    }

    #[test]
    fn the_ticks_are_read_against_each_float_form_by_the_noise_rule() {
        let raw = |t: &[f64], f: &[f64]| json!({ "curves": 10, "clock_step_ns": 41.0, "groups": [group(t, f)] });
        // 100 ns a pass is 10 ns a curve: ticks at 20, floats at 10, no spread: ticks cost more.
        let read = evaluate(&raw(&[200.0; 5], &[100.0; 5]), 1000.0);
        assert_eq!(read["comparisons"]["ticks_cost_more_beyond_the_noise"], 1);
        assert_eq!(read["where_the_ticks_cost_more"][0]["kind"], "linear");
        let c = &read["groups"][0]["comparisons"][0];
        assert_eq!(c["verdict"], "float seconds lower");
        assert_eq!(c["ticks_ns_per_curve"], 20.0);
        // A share of the period of the image: 200 ns of a 1000 ns image.
        assert_eq!(
            read["groups"][0]["cases"][0]["ns_per_image"]["median_share_of_the_image_period"],
            0.2
        );
        // Spread wide enough: in the noise.
        let read = evaluate(
            &raw(&[100.0, 150.0, 200.0, 250.0, 300.0], &[190.0; 5]),
            1000.0,
        );
        assert_eq!(read["comparisons"]["no_gap_told"], 1);
        // Ticks lower; every comparison says its group.
        let read = evaluate(&raw(&[100.0; 5], &[200.0; 5]), 1000.0);
        assert_eq!(read["comparisons"]["ticks_cost_less_beyond_the_noise"], 1);
        assert_eq!(read["groups"][0]["comparisons"][0]["kind"], "linear");
        assert_eq!(read["groups"][0]["comparisons"][0]["curve_rate"], "120");
        // No sequential reading compared: not checked, not held.
        assert!(read["groups"][0]["sequential_equals_random_holds"].is_null());
        let mut checked = group(&[100.0; 5], &[200.0; 5]);
        checked["sequential_equals_random"] = json!({ "ticks": { "values_differing": 0 } });
        let one = |g: Value| evaluate(&json!({ "curves": 10, "groups": [g] }), 1000.0);
        assert_eq!(
            one(checked.clone())["groups"][0]["sequential_equals_random_holds"],
            true
        );
        checked["sequential_equals_random"]["f32-seconds"] = json!({ "values_differing": 3 });
        assert_eq!(
            one(checked)["groups"][0]["sequential_equals_random_holds"],
            false
        );
    }

    #[test]
    fn the_round_trip_of_the_ticks_is_exact_or_a_defect() {
        let case = |form: &str, differing: u64, shifted: u64| json!({ "form": form, "keys_differing": differing, "curves_differing": 0, "misplaced": 0, "keys_on_another_image_exact": shifted });
        let read =
            roundtrip(&json!({ "cases": [case("ticks", 0, 0), case("f64-seconds", 0, 12)] }));
        assert_eq!(read["ticks_defects"], 0);
        assert_eq!(read["cases"][0]["verdict"], "exact");
        assert!(
            read["cases"][1]["verdict"]
                .as_str()
                .is_some_and(|v| v.starts_with("every key"))
        );
        let read = roundtrip(&json!({ "cases": [case("ticks", 1, 0)] }));
        assert_eq!(read["ticks_defects"], 1);
        let read = roundtrip(&json!({ "cases": [case("ticks", 0, 1)] }));
        assert_eq!(read["ticks_defects"], 1);
    }
}
