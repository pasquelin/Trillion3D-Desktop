//! The decision rule of the demand, written before the measure
//! (`docs/plan/P1-bancs-preparatoires/core.md`, « Banc neuf — `bench/prep-temps-rationnel/` »,
//! and `core.md` §12), read on the figures of the timed program. The bench reads; it sets
//! nothing to pass.

use crate::span::FAMILIES;
use bench_runner::{Gap, noise_gap, noise_rule_text_with_the_clock, noise_threshold};
use serde_json::{Value, json};

/// The families rule 2 reads: those of the demand. The third, past 64 bits, is published only.
const READ_FAMILIES: [&str; 2] = [FAMILIES[0], FAMILIES[1]];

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

/// One case of rule 2: a whole rate in a family of the demand, its three forms read.
struct Case {
    case: Value,
    rational: (f64, f64),
    integer: (f64, f64),
    den1: (f64, f64),
    tick: Option<f64>,
}

/// Rule 2, in two passes: at each whole rate, in the families of the demand,
/// `reference_rational` against `reference_integer`; then, when one case at least is slower
/// beyond the noise (the `den = 1` path is then kept for every whole rate),
/// `reference_rational_den1` against `reference_integer` in every case read.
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
    let mut cases: Vec<Case> = Vec::new();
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
        let case = json!({
            "rate": group["rate"],
            "family": family,
            "reference_rational_ns": rational.0,
            "reference_integer_ns": integer.0,
            "reference_rational_den1_ns": den1.0,
            "tick_ns_per_call": tick,
        });
        cases.push(Case {
            case,
            rational,
            integer,
            den1,
            tick,
        });
    }
    // First pass: the rational form against the integer one, everywhere.
    let mut slower = false;
    for c in &mut cases {
        let gap = noise_gap(c.rational, c.integer, c.tick);
        slower |= gap == Gap::SecondLower;
        c.case["rational_against_integer"] =
            json!(gap.words("reference_rational lower", "reference_integer lower"));
        c.case["rational_against_integer_threshold_ns"] =
            json!(noise_threshold(c.rational.1, c.integer.1));
    }
    // Second pass, when the den = 1 path is kept: the branch against the integer form, in every
    // case read, since the branch then serves every whole rate.
    let mut den1_not_within = false;
    if slower {
        for c in &mut cases {
            let gap = noise_gap(c.den1, c.integer, c.tick);
            den1_not_within |= gap == Gap::SecondLower;
            c.case["den1_against_integer"] =
                json!(gap.words("reference_rational_den1 lower", "reference_integer lower"));
            c.case["den1_against_integer_threshold_ns"] =
                json!(noise_threshold(c.den1.1, c.integer.1));
        }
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
         than reference_integer beyond the noise in any case read"
    };
    let cases: Vec<Value> = cases.into_iter().map(|c| c.case).collect();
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

/// Rule 3: zero everywhere, or a defect of the design's formula, named: the instants (the
/// forward formula), the inverse (`index_at`), the timecode.
fn rule_3(t2: Option<&Value>, t3: Option<&Value>) -> Value {
    let rule = "the rational form: 0 image lost or doubled and 0 ns from the exact fraction over \
                24 h, at each rate; the timecode: 0 wrong round trip, every skipped code refused. \
                One gap is a defect of the design's formula, reviewed by the architect before \
                the gate; nothing is set in the bench to pass";
    let mut gaps: Vec<String> = Vec::new();
    let (mut forward, mut inverse, mut timecode) = (false, false, false);
    for rate in t2.and_then(|t| t["rates"].as_array()).into_iter().flatten() {
        let name = rate["rate"].as_str().unwrap_or("?");
        let at = |key: &str| count(rate, &["rational", key]);
        let (not_floor, gap_ns) = (
            at("instants_not_the_floor"),
            at("largest_gap_to_the_exact_fraction_ns"),
        );
        if not_floor > 0 || gap_ns > 0 {
            forward = true;
            gaps.push(format!(
                "{name}: {not_floor} instants not the floor of the fraction, {gap_ns} ns at most \
                 from the exact fraction"
            ));
        }
        let lost = at("images_lost_or_doubled");
        if lost > 0 {
            inverse = true;
            let instants = if not_floor == 0 && gap_ns == 0 {
                "the instants are exact"
            } else {
                "the instants are not exact either"
            };
            gaps.push(format!(
                "{name}: {lost} indices where the design's inverse (index_at) does not give k \
                 back ({} at instant(k), {} at instant(k+1) - 1); {instants}",
                at("index_at_instant_k_not_k"),
                at("index_at_instant_k_plus_1_less_1_ns_not_k"),
            ));
        }
    }
    for format in t3
        .and_then(|t| t["formats"].as_array())
        .into_iter()
        .flatten()
    {
        let name = format["format"].as_str().unwrap_or("?");
        let before = gaps.len();
        for family in [
            "in_a_row_from_0",
            "drawn_over_a_day",
            "around_each_change_of_minute",
            "around_each_change_of_day",
        ] {
            let n = count(format, &[family, "round_trips_wrong"]);
            if n > 0 {
                gaps.push(format!("{name}, {family}: {n} round trips wrong"));
            }
        }
        let days = &format["days_apart"];
        if days["images_per_day_right"] != true {
            gaps.push(format!(
                "{name}: a day does not hold {} images",
                days["images_per_day_expected"]
            ));
        }
        if days["last_image_of_a_day_right"] != true {
            gaps.push(format!(
                "{name}: the last image of a day is not 23:59:59 and the last image of a second"
            ));
        }
        let wrong = count(days, &["first_images_of_a_day_wrong"]);
        if wrong > 0 {
            gaps.push(format!(
                "{name}: {wrong} first images of a day not given their days apart"
            ));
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
        timecode |= gaps.len() > before;
    }
    let measured = match (t2.is_some(), t3.is_some()) {
        (true, true) => "",
        (true, false) => " (part T3 did not run: the timecode is not measured)",
        (false, true) => " (part T2 did not run: the drift is not measured)",
        (false, false) => {
            return json!({ "rule": rule, "verdict": "not measured: parts T2 and T3 did not run" });
        }
    };
    let mut faulty = Vec::new();
    if forward {
        faulty.push("the instants");
    }
    if inverse {
        faulty.push("the inverse (index_at)");
    }
    if timecode {
        faulty.push("the timecode");
    }
    let verdict = if faulty.is_empty() {
        format!("held: no gap{measured}")
    } else {
        format!(
            "a defect of the design's formula of {}: back to the architect before the \
             gate{measured}",
            faulty.join(", ")
        )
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

    fn verdict(read: &Value) -> &str {
        read["verdict"].as_str().unwrap_or("")
    }

    #[test]
    fn rule_2_reads_the_whole_rates_of_the_demand_s_families() {
        let within = json!({ "groups": [group(120, "start", 2.0, 2.0, 2.0)] });
        let read = rule_2(Some(&within));
        assert!(verdict(&read).starts_with("one formula"));
        assert_eq!(read["cases"][0].get("den1_against_integer"), None);
        let slower = json!({ "groups": [group(120, "day_end", 3.0, 2.0, 2.0)] });
        let read = rule_2(Some(&slower));
        assert!(verdict(&read).ends_with("in any case read"));
        assert_eq!(
            read["cases"][0]["den1_against_integer"],
            json!(IN_THE_NOISE)
        );
        let den1_slower = json!({ "groups": [group(60, "start", 3.0, 2.0, 2.5)] });
        assert!(verdict(&rule_2(Some(&den1_slower))).contains("goes back to the architect"));
        // Past 64 bits is published only.
        let past = json!({ "groups": [group(120, "past_64_bits", 9.0, 2.0, 2.0)] });
        assert!(verdict(&rule_2(Some(&past))).starts_with("not measured"));
        assert!(verdict(&rule_2(None)).starts_with("not measured"));
    }

    /// The branch serves every whole rate once kept: it is read in every case, also where the
    /// rational form did not lose, and a slower branch there sends the question back.
    #[test]
    fn rule_2_reads_the_branch_in_every_case_once_it_is_kept() {
        let t1 = json!({ "groups": [
            group(120, "start", 3.0, 2.0, 2.0),
            group(60, "start", 2.0, 2.0, 2.5),
        ] });
        let read = rule_2(Some(&t1));
        assert_eq!(
            read["cases"][1]["rational_against_integer"],
            json!(IN_THE_NOISE)
        );
        assert_eq!(
            read["cases"][1]["den1_against_integer"],
            json!("reference_integer lower")
        );
        assert!(verdict(&read).contains("goes back to the architect"));
    }

    fn timecode_clean() -> Value {
        json!({ "formats": [{ "format": "30000/1001 drop",
            "in_a_row_from_0": { "round_trips_wrong": 0 },
            "days_apart": { "images_per_day_expected": 2_589_408, "images_per_day_right": true,
                            "last_image_of_a_day_right": true, "first_images_of_a_day_wrong": 0 },
            "skipped_codes": { "codes": 2592, "refused_as_skipped": 2592 },
            "published_values": [{ "both_ways_right": true }] }] })
    }

    #[test]
    fn rule_3_names_every_gap_and_the_formula_at_fault() {
        let t2 = json!({ "rates": [{ "rate": "120", "rational": {
            "images_lost_or_doubled": 3, "index_at_instant_k_not_k": 3,
            "index_at_instant_k_plus_1_less_1_ns_not_k": 0, "instants_not_the_floor": 0,
            "largest_gap_to_the_exact_fraction_ns": 0 } }] });
        let t3 = timecode_clean();
        let read = rule_3(Some(&t2), Some(&t3));
        assert_eq!(
            read["gaps"],
            json!([
                "120: 3 indices where the design's inverse (index_at) does not give k back \
                 (3 at instant(k), 0 at instant(k+1) - 1); the instants are exact"
            ])
        );
        assert_eq!(
            read["verdict"],
            json!(
                "a defect of the design's formula of the inverse (index_at): back to the \
                 architect before the gate"
            )
        );
        let clean = json!({ "rates": [{ "rate": "120", "rational": {} }] });
        assert_eq!(
            rule_3(Some(&clean), Some(&t3))["verdict"],
            json!("held: no gap")
        );
        assert!(verdict(&rule_3(Some(&clean), None)).contains("T3 did not run"));
        let mut late = timecode_clean();
        late["formats"][0]["days_apart"]["last_image_of_a_day_right"] = json!(false);
        assert!(verdict(&rule_3(Some(&clean), Some(&late))).contains("of the timecode"));
    }
}
