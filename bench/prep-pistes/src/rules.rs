//! The reading of the figures, by the rules of the demand written before the measure
//! (`docs/plan/P1-bancs-preparatoires/scene.md`, « Banc neuf — `bench/prep-pistes/` »; README.md,
//! « Règles de décision »): the statistics of each case, the forms of the time read against each
//! other by the shared noise rule, the share of an image's period, and the round trip.

use bench_runner::{Gap, noise_gap, noise_rule_text_with_the_clock, noise_threshold};
use serde_json::{Value, json};

/// The forms of the time, as the timed program names them: (a) first, the one read against the
/// others.
pub const TICKS: &str = "ticks";
pub const FLOAT_FORMS: [&str; 2] = ["f32-seconds", "f64-seconds"];

/// The rule as the result writes it: the shared words, then what is this bench's own.
pub fn noise_rule() -> String {
    format!(
        "{}. The values read are the nanoseconds per curve of one image; the step of the clock in \
         that unit is clock_step_ns divided by the passes of a sample and the curves of a pass, \
         the coarser of the two cases compared",
        noise_rule_text_with_the_clock()
    )
}

/// The rule of the cost, the demand's proposed reading, retained by `scene.md` (§12, question 1 of
/// the second pass).
const COST_RULE: &str = "The time in whole ticks is decided (scene.md §3.20) and this bench does \
                         not question it. Where the ticks cost more than float seconds beyond the \
                         noise, the gap is published and the architect of scene.md seeks its \
                         cause by amendment (for example a change of rate prepared once per \
                         curve), the format unchanged. Both float witnesses are measured, f32 and \
                         f64.";

/// The rule of the round trip.
const ROUNDTRIP_RULE: &str = "The round trip of the ticks must be exact: 0 key differing and 0 \
                              key on another image; one is a defect, reviewed before the gate. \
                              For the float seconds, the keys whose time read falls on another \
                              image than their exact instant are published.";

/// The `q` quantile of `sorted`, linear between ranks.
pub fn quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let at = q * (sorted.len() - 1) as f64;
    // Whole numbers already, between 0 and the last rank: the conversions drop nothing.
    let (low, high) = (at.floor() as usize, at.ceil() as usize);
    sorted[low] + (sorted[high] - sorted[low]) * (at - at.floor())
}

/// Median, quartiles, interquartile range, extremes and count.
pub fn stats(samples: &[f64]) -> Value {
    if samples.is_empty() {
        return Value::Null;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let (q1, median, q3) = (
        quantile(&sorted, 0.25),
        quantile(&sorted, 0.5),
        quantile(&sorted, 0.75),
    );
    json!({
        "median": median,
        "q1": q1,
        "q3": q3,
        "iqr": q3 - q1,
        "min": sorted[0],
        "max": sorted[sorted.len() - 1],
        "count": sorted.len(),
    })
}

/// One case as read: its form and reading, the nanoseconds per curve, the step of the clock in
/// that unit.
struct Case {
    form: String,
    reading: String,
    per_curve: Value,
    per_image: Value,
    step: Option<f64>,
}

fn median_iqr(stats: &Value) -> Option<(f64, f64)> {
    Some((stats["median"].as_f64()?, stats["iqr"].as_f64()?))
}

/// The cases of a group, read from the timed program's samples (ns per pass, a pass being one
/// image of `curves` curves).
fn cases(group: &Value, curves: f64, clock_step_ns: Option<f64>, period_ns: f64) -> Vec<Case> {
    group["cases"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            let per_pass: Vec<f64> = c["samples_ns_per_pass"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_f64)
                .collect();
            let per_curve: Vec<f64> = per_pass.iter().map(|ns| ns / curves).collect();
            let passes = c["passes_per_sample"].as_f64().unwrap_or(1.0);
            let mut per_image = stats(&per_pass);
            if let Some(m) = per_image["median"].as_f64() {
                per_image["median_share_of_the_image_period"] = json!(m / period_ns);
            }
            Case {
                form: c["form"].as_str().unwrap_or("").to_owned(),
                reading: c["reading"].as_str().unwrap_or("").to_owned(),
                per_curve: stats(&per_curve),
                per_image,
                step: clock_step_ns.map(|s| s / (passes * curves)),
            }
        })
        .collect()
}

/// The ticks against one float form, in one reading: the gap and the comparison as written.
fn compare(ticks: &Case, float: &Case) -> Option<(Gap, Value)> {
    let (a, b) = (median_iqr(&ticks.per_curve)?, median_iqr(&float.per_curve)?);
    let step = ticks.step.zip(float.step).map(|(x, y)| x.max(y));
    let gap = noise_gap(a, b, step);
    let verdict = gap.words("ticks lower", "float seconds lower");
    let reading = match gap {
        Gap::SecondLower => {
            "the ticks cost more beyond the noise: the gap is published, and the \
                             architect of scene.md seeks its cause by amendment, the format \
                             unchanged"
        }
        Gap::FirstLower => "the ticks cost less beyond the noise",
        Gap::InTheNoise | Gap::BelowTheClock => "no gap told: the ticks cost no more",
    };
    let written = json!({
        "against": float.form,
        "reading": ticks.reading,
        "ticks_ns_per_curve": a.0,
        "float_ns_per_curve": b.0,
        "gap_ns_per_curve": a.0 - b.0,
        "ticks_over_float": a.0 / b.0,
        "threshold_ns_per_curve": noise_threshold(a.1, b.1),
        "step_of_the_clock_ns_per_curve": step,
        "verdict": verdict,
        "ticks_cost_more": gap == Gap::SecondLower,
        "decision": reading,
    });
    Some((gap, written))
}

/// The part `evaluate`, read: every case's statistics, every comparison, and their count.
pub fn evaluate(raw: &Value, period_ns: f64) -> Value {
    let curves = raw["curves"].as_f64().unwrap_or(1.0);
    let clock_step_ns = raw["clock_step_ns"].as_f64();
    let mut groups = Vec::new();
    let (mut more, mut less, mut none) = (0u64, 0u64, 0u64);
    let mut costing_more = Vec::new();
    for group in raw["groups"].as_array().into_iter().flatten() {
        let cases = cases(group, curves, clock_step_ns, period_ns);
        let mut comparisons = Vec::new();
        for ticks in cases.iter().filter(|c| c.form == TICKS) {
            for float in cases
                .iter()
                .filter(|c| c.reading == ticks.reading && FLOAT_FORMS.contains(&c.form.as_str()))
            {
                if let Some((gap, mut c)) = compare(ticks, float) {
                    // Every comparison says its group, so that each reads alone.
                    c["curve_rate"] = group["curve_rate"].clone();
                    c["kind"] = group["kind"].clone();
                    match gap {
                        Gap::SecondLower => {
                            more += 1;
                            costing_more.push(c.clone());
                        }
                        Gap::FirstLower => less += 1,
                        Gap::InTheNoise | Gap::BelowTheClock => none += 1,
                    }
                    comparisons.push(c);
                }
            }
        }
        let read: Vec<Value> = cases
            .iter()
            .map(|c| {
                json!({
                    "form": c.form,
                    "reading": c.reading,
                    "ns_per_curve": c.per_curve,
                    "ns_per_image": c.per_image,
                    "step_of_the_clock_ns_per_curve": c.step,
                })
            })
            .collect();
        // Null when nothing was compared: no check is not a check that holds.
        let holds: Option<bool> = group["sequential_equals_random"]
            .as_object()
            .into_iter()
            .flat_map(|m| m.values())
            .filter_map(|v| v["values_differing"].as_u64())
            .map(|differing| differing == 0)
            .reduce(|a, b| a && b);
        groups.push(json!({
            "curve_rate": group["curve_rate"],
            "kind": group["kind"],
            "last_tick": group["last_tick"],
            "cases": read,
            "comparisons": comparisons,
            "agreement": group["agreement"],
            "sequential_equals_random": group["sequential_equals_random"],
            "sequential_equals_random_holds": holds,
        }));
    }
    json!({
        "rule": COST_RULE,
        "image_period_ns": period_ns,
        // The scale of the values evaluated, which `largest_difference_on_the_same_keys` of each
        // group is read against.
        "data_ranges": raw["data_ranges"],
        // The step of the clock, read in the measured process, and the changes it was read over
        // (bench_runner, clock_step_ns): the noise rule's step comes from it.
        "clock_step_ns": raw["clock_step_ns"],
        "clock_step_changes": raw["clock_step_changes"],
        "comparisons": {
            "ticks_cost_more_beyond_the_noise": more,
            "ticks_cost_less_beyond_the_noise": less,
            "no_gap_told": none,
        },
        "where_the_ticks_cost_more": costing_more,
        "groups": groups,
    })
}

/// The part `roundtrip`, read: each case with its verdict.
pub fn roundtrip(raw: &Value) -> Value {
    let mut defects = 0u64;
    let cases: Vec<Value> = raw["cases"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            let zero = |key: &str| c[key].as_u64() == Some(0);
            let back = zero("keys_differing") && zero("curves_differing") && zero("misplaced");
            let mut c = c.clone();
            let verdict = if c["form"] == TICKS {
                if back && zero("keys_on_another_image_exact") {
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
        "cases": cases,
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
    fn quantiles_of_one_an_even_count_and_twenty_one() {
        assert_eq!(quantile(&[5.0], 0.5), 5.0);
        let even = [1.0, 2.0, 3.0, 4.0];
        assert_eq!(quantile(&even, 0.5), 2.5);
        assert_eq!(quantile(&even, 0.25), 1.75);
        let twenty_one: Vec<f64> = (0..21).map(f64::from).collect();
        assert_eq!(quantile(&twenty_one, 0.5), 10.0);
        assert_eq!(quantile(&twenty_one, 0.25), 5.0);
        assert_eq!(quantile(&twenty_one, 0.75), 15.0);
        assert!(quantile(&[], 0.5).is_nan());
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
