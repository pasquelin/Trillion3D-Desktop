//! The decision rule of the demand, written before the measure
//! (`docs/plan/P1-bancs-preparatoires/core.md`, « Banc neuf — `bench/prep-temps-rationnel/` »,
//! and `core.md` §12), read on the figures of the timed program. The bench reads; it sets
//! nothing to pass.

use bench_runner::{Gap, noise_gap, noise_rule_text_with_the_clock, noise_threshold};
use serde_json::{Value, json};

/// The families rule 2 reads: those of the demand. The third, past 64 bits, is published only.
const READ_FAMILIES: [&str; 2] = ["start", "day_end"];

/// The rule of the noise, as the result writes it.
pub fn noise_rule() -> String {
    format!(
        "{}; the step per call is the step of the clock divided by the calls of a sample \
         (tick_ns_per_call, tick_ns_per_conversion)",
        noise_rule_text_with_the_clock()
    )
}

/// The median and the interquartile range of `form` in a group of T1.
fn of(group: &Value, form: &str) -> Option<(f64, f64)> {
    let timed = group["forms"]
        .as_array()?
        .iter()
        .find(|f| f["form"] == form)?;
    let ns = &timed["ns_per_call"];
    Some((ns["median"].as_f64()?, ns["iqr"].as_f64()?))
}

/// Rule 2: at each whole rate, in the families of the demand, `reference_rational` against
/// `reference_integer`; when it is slower beyond the noise, `reference_rational_den1` against
/// `reference_integer`.
fn rule_2(t1: Option<&Value>) -> Value {
    let rule = "at each whole rate (den = 1), reference_rational against reference_integer: \
                slower beyond the noise, the den = 1 path keeps the integer formula without \
                changing the interface (core-L1 writes the branch), and the bench says whether \
                reference_rational_den1 is within the noise of reference_integer (otherwise the \
                question goes back to the architect with the figures); in the noise: one \
                formula, in 128 bits";
    let Some(t1) = t1 else {
        return json!({ "rule": rule, "verdict": "not measured: part T1 did not run" });
    };
    let mut cases = Vec::new();
    let (mut slower, mut den1_not_within) = (false, false);
    for group in t1["groups"].as_array().into_iter().flatten() {
        let family = group["family"].as_str().unwrap_or("");
        if group["den"] != 1 || !READ_FAMILIES.contains(&family) {
            continue;
        }
        let tick = group["tick_ns_per_call"].as_f64();
        let (Some(rational), Some(integer), Some(den1)) = (
            of(group, "reference_rational"),
            of(group, "reference_integer"),
            of(group, "reference_rational_den1"),
        ) else {
            continue;
        };
        let gap = noise_gap(rational, integer, tick);
        let mut case = json!({
            "rate": group["rate"],
            "family": family,
            "reference_rational_ns": rational.0,
            "reference_integer_ns": integer.0,
            "reference_rational_den1_ns": den1.0,
            "rational_against_integer": gap.words("reference_rational lower", "reference_integer lower"),
            "rational_against_integer_threshold_ns": noise_threshold(rational.1, integer.1),
            "tick_ns_per_call": tick,
        });
        if gap == Gap::SecondLower {
            slower = true;
            let den1_gap = noise_gap(den1, integer, tick);
            den1_not_within |= den1_gap == Gap::SecondLower;
            case["den1_against_integer"] =
                json!(den1_gap.words("reference_rational_den1 lower", "reference_integer lower"));
            case["den1_against_integer_threshold_ns"] = json!(noise_threshold(den1.1, integer.1));
        }
        cases.push(case);
    }
    let verdict = if cases.is_empty() {
        "not measured: no whole rate in the families start and day_end"
    } else if !slower {
        "one formula, in 128 bits: reference_rational is nowhere slower than reference_integer \
         beyond the noise"
    } else if den1_not_within {
        "the den = 1 path keeps the integer formula; reference_rational_den1 is slower than \
         reference_integer beyond the noise in a case at least: the question goes back to the \
         architect with the figures"
    } else {
        "the den = 1 path keeps the integer formula; reference_rational_den1 is not slower \
         than reference_integer beyond the noise"
    };
    json!({
        "rule": rule,
        "cases": cases,
        "verdict": verdict,
    })
}

/// A count read at `path` in `value`, 0 when absent.
fn count(value: &Value, path: &[&str]) -> u64 {
    path.iter()
        .fold(value, |v, key| &v[*key])
        .as_u64()
        .unwrap_or(0)
}

/// Rule 3: zero everywhere, or a defect of the design's formula.
fn rule_3(t2: Option<&Value>, t3: Option<&Value>) -> Value {
    let rule = "the rational form: 0 image lost or doubled and 0 ns from the exact fraction over \
                24 h, at each rate; the timecode: 0 wrong round trip, every skipped code refused. \
                One gap is a defect of the design's formula, reviewed by the architect before \
                the gate; nothing is set in the bench to pass";
    let mut gaps: Vec<String> = Vec::new();
    for rate in t2.and_then(|t| t["rates"].as_array()).into_iter().flatten() {
        let name = rate["rate"].as_str().unwrap_or("?");
        for (key, words) in [
            ("images_lost_or_doubled", "images lost or doubled"),
            (
                "instants_not_the_floor",
                "instants not the floor of the fraction",
            ),
            (
                "largest_gap_to_the_exact_fraction_ns",
                "ns at most from the exact fraction",
            ),
        ] {
            let n = count(rate, &["rational", key]);
            if n > 0 {
                gaps.push(format!("{name}: {n} {words}"));
            }
        }
    }
    for format in t3
        .and_then(|t| t["formats"].as_array())
        .into_iter()
        .flatten()
    {
        let name = format["format"].as_str().unwrap_or("?");
        for family in [
            "in_a_row_from_0",
            "drawn_over_a_day",
            "around_each_change_of_minute",
            "around_each_change_of_day",
        ] {
            for key in ["round_trips_wrong", "days_not_apart"] {
                let n = count(format, &[family, key]);
                if n > 0 {
                    gaps.push(format!("{name}, {family}: {n} {key}"));
                }
            }
        }
        let codes = count(format, &["skipped_codes", "codes"]);
        let refused = count(format, &["skipped_codes", "refused_as_skipped"]);
        if refused != codes {
            gaps.push(format!(
                "{name}: {} skipped codes of {codes} not refused",
                codes.saturating_sub(refused)
            ));
        }
        let missed = format["published_values"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|v| v["both_ways_right"] != true)
            .count();
        if missed > 0 {
            gaps.push(format!("{name}: {missed} published values not met"));
        }
    }
    let measured = match (t2.is_some(), t3.is_some()) {
        (true, true) => "",
        (true, false) => " (part T3 did not run: the timecode is not measured)",
        (false, true) => " (part T2 did not run: the drift is not measured)",
        (false, false) => {
            return json!({ "rule": rule, "verdict": "not measured: parts T2 and T3 did not run" });
        }
    };
    let verdict = if gaps.is_empty() {
        format!("held: no gap{measured}")
    } else {
        format!("a defect of the design's formula: back to the architect before the gate{measured}")
    };
    json!({ "rule": rule, "gaps": gaps, "verdict": verdict })
}

/// The four points of the rule, read on the parts that ran.
pub fn read(t1: Option<&Value>, t2: Option<&Value>, t3: Option<&Value>) -> Value {
    json!({
        "rule_1": "the rational rate stays: decided (DEC-181); the bench does not put it in question",
        "rule_2": rule_2(t1),
        "rule_3": rule_3(t2, t3),
        "rule_4": "published without a rule: the cost at den = 1001, that of the inverses and of \
                   the timecode, the drift of the witnesses; and, the bench's own, the family \
                   past 64 bits",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bench_runner::IN_THE_NOISE;

    fn group(rate: u32, family: &str, rational: f64, integer: f64, den1: f64) -> Value {
        let form = |name: &str, median: f64| json!({ "form": name, "ns_per_call": { "median": median, "iqr": 0.01 } });
        json!({
            "rate": rate.to_string(), "den": 1, "family": family, "tick_ns_per_call": 0.00004,
            "forms": [
                form("reference_rational", rational),
                form("reference_integer", integer),
                form("reference_rational_den1", den1),
            ],
        })
    }

    #[test]
    fn rule_2_reads_the_whole_rates_of_the_demand_s_families() {
        let within = json!({ "groups": [group(120, "start", 2.0, 2.0, 2.0)] });
        assert!(
            rule_2(Some(&within))["verdict"]
                .as_str()
                .is_some_and(|v| v.starts_with("one formula"))
        );
        let slower = json!({ "groups": [group(120, "day_end", 3.0, 2.0, 2.0)] });
        let read = rule_2(Some(&slower));
        assert!(
            read["verdict"].as_str().is_some_and(
                |v| v.ends_with("is not slower than reference_integer beyond the noise")
            )
        );
        assert_eq!(
            read["cases"][0]["den1_against_integer"],
            json!(IN_THE_NOISE)
        );
        let den1_slower = json!({ "groups": [group(60, "start", 3.0, 2.0, 2.5)] });
        assert!(
            rule_2(Some(&den1_slower))["verdict"]
                .as_str()
                .is_some_and(|v| v.contains("goes back to the architect"))
        );
        // Past 64 bits is published only.
        let past = json!({ "groups": [group(120, "past_64_bits", 9.0, 2.0, 2.0)] });
        assert!(
            rule_2(Some(&past))["verdict"]
                .as_str()
                .is_some_and(|v| v.starts_with("not measured"))
        );
        assert!(
            rule_2(None)["verdict"]
                .as_str()
                .is_some_and(|v| v.starts_with("not measured"))
        );
    }

    #[test]
    fn rule_3_names_every_gap() {
        let t2 = json!({ "rates": [{ "rate": "120", "rational": {
            "images_lost_or_doubled": 3, "instants_not_the_floor": 0,
            "largest_gap_to_the_exact_fraction_ns": 0 } }] });
        let t3 = json!({ "formats": [{ "format": "30000/1001 drop",
            "in_a_row_from_0": { "round_trips_wrong": 0, "days_not_apart": 0 },
            "skipped_codes": { "codes": 2592, "refused_as_skipped": 2592 },
            "published_values": [{ "both_ways_right": true }] }] });
        let read = rule_3(Some(&t2), Some(&t3));
        assert_eq!(read["gaps"], json!(["120: 3 images lost or doubled"]));
        assert!(
            read["verdict"]
                .as_str()
                .is_some_and(|v| v.starts_with("a defect"))
        );
        let clean = json!({ "rates": [{ "rate": "120", "rational": {} }] });
        assert_eq!(
            rule_3(Some(&clean), Some(&t3))["verdict"],
            json!("held: no gap")
        );
        assert!(
            rule_3(Some(&clean), None)["verdict"]
                .as_str()
                .is_some_and(|v| v.contains("T3 did not run"))
        );
    }
}
