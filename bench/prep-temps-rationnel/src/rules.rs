//! The decision rule of the demand, written before the measure
//! (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, « Banc neuf — `bench/prep-temps-rationnel/` »,
//! and `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §12), read on the figures of the timed program. The bench reads; it sets
//! nothing to pass.

use crate::fields;
use crate::span::{DAY_END, START};
use bench_runner::{Gap, noise_gap, noise_rule_text_with_the_clock, noise_threshold};
use serde_json::{Value, json};

/// The families rule 2 reads: those of the demand. The third, past 64 bits, is published only.
const READ_FAMILIES: [&str; 2] = [START, DAY_END];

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
    let timed = group[fields::FORMS]
        .as_array()?
        .iter()
        .find(|f| f[fields::FORM] == form)?;
    bench_runner::written_median_iqr(&timed[fields::NS_PER_CALL])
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
    let mut skipped: Vec<Value> = Vec::new();
    for group in t1[fields::GROUPS].as_array().into_iter().flatten() {
        let family = group[fields::FAMILY].as_str().unwrap_or("");
        if group[fields::DEN] != 1 || !READ_FAMILIES.contains(&family) {
            continue;
        }
        let tick = group[fields::TICK_NS_PER_CALL].as_f64();
        let forms = [
            fields::REFERENCE_RATIONAL,
            fields::REFERENCE_INTEGER,
            fields::REFERENCE_RATIONAL_DEN1,
        ];
        let read = forms.map(|f| of(group, f));
        let [Some(rational), Some(integer), Some(den1)] = read else {
            // Said, never passed over: a case the rule should read and cannot.
            let missing: Vec<&str> = forms
                .iter()
                .zip(&read)
                .filter(|(_, r)| r.is_none())
                .map(|(f, _)| *f)
                .collect();
            skipped.push(json!({ fields::RATE: group[fields::RATE], fields::FAMILY: family, "missing": missing }));
            continue;
        };
        let case = json!({
            fields::RATE: group[fields::RATE],
            fields::FAMILY: family,
            "reference_rational_ns": rational.0,
            "reference_integer_ns": integer.0,
            "reference_rational_den1_ns": den1.0,
            fields::TICK_NS_PER_CALL: tick,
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
        "not measured: no whole rate in the families start and day_end with its three forms"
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
    // A verdict on some cases only says so, and names those it could not read.
    let verdict = if skipped.is_empty() || cases.is_empty() {
        verdict.to_owned()
    } else {
        let names: Vec<String> = skipped
            .iter()
            .map(|s| {
                format!(
                    "{} {}",
                    s[fields::RATE].as_str().unwrap_or("?"),
                    s[fields::FAMILY].as_str().unwrap_or("?")
                )
            })
            .collect();
        format!(
            "partial, {} cases skipped ({}): {verdict}",
            skipped.len(),
            names.join(", ")
        )
    };
    let cases: Vec<Value> = cases.into_iter().map(|c| c.case).collect();
    json!({
        "rule": rule,
        "cases": cases,
        "cases_skipped": skipped,
        "verdict": verdict,
    })
}

/// What rule 3 reads: the gaps it finds, and every value it looks for and does not find, which
/// leaves its point not measured, never held (rule 6 of `docs/regles/05-criteres-chiffres.md`).
#[derive(Default)]
struct Reading {
    gaps: Vec<String>,
    absent: Vec<String>,
}

impl Reading {
    /// The value at `path` in `value`; its absence noted under `name`.
    fn at<'a>(&mut self, value: &'a Value, name: &str, path: &[&str]) -> Option<&'a Value> {
        let found = path.iter().try_fold(value, |v, key| v.get(*key));
        if found.is_none() {
            self.absent.push(format!("{name}: {}", path.join(".")));
        }
        found
    }

    /// A count at `path`: `None` when absent or not a whole number, noted.
    fn count(&mut self, value: &Value, name: &str, path: &[&str]) -> Option<u64> {
        let found = self.at(value, name, path)?;
        let n = found.as_u64();
        if n.is_none() {
            self.absent
                .push(format!("{name}: {} is not a count", path.join(".")));
        }
        n
    }

    /// A yes or no at `path`: `None` when absent or not one, noted.
    fn flag(&mut self, value: &Value, name: &str, path: &[&str]) -> Option<bool> {
        let found = self.at(value, name, path)?;
        let b = found.as_bool();
        if b.is_none() {
            self.absent
                .push(format!("{name}: {} is not a yes or no", path.join(".")));
        }
        b
    }

    /// A text at `path`: `?` when absent or not text, noted.
    fn text<'a>(&mut self, value: &'a Value, name: &str, path: &[&str]) -> &'a str {
        match self.at(value, name, path).map(Value::as_str) {
            Some(Some(text)) => text,
            Some(None) => {
                self.absent
                    .push(format!("{name}: {} is not text", path.join(".")));
                "?"
            }
            None => "?",
        }
    }

    /// A list at `path`: empty and noted when absent or not a list.
    fn list<'a>(&mut self, value: &'a Value, name: &str, path: &[&str]) -> &'a [Value] {
        match self.at(value, name, path).map(Value::as_array) {
            Some(Some(list)) => list,
            Some(None) => {
                self.absent
                    .push(format!("{name}: {} is not a list", path.join(".")));
                &[]
            }
            None => &[],
        }
    }
}

/// A count as a gap writes it: the count, or `not measured` when it was not found.
fn shown(count: Option<u64>) -> String {
    count.map_or_else(|| bench_runner::NOT_MEASURED.to_owned(), |n| n.to_string())
}

/// Rule 3: zero everywhere, or a defect of the design's formula, named: the instants (the
/// forward formula), the inverse (`index_at`), the timecode. A value the rule looks for and does
/// not find makes its point not measured.
fn rule_3(t2: Option<&Value>, t3: Option<&Value>) -> Value {
    let rule = "the rational form: 0 image lost or doubled and 0 ns from the floor of the exact \
                fraction (the instant the design defines) over 24 h, at each rate; the timecode: \
                0 wrong round trip, every skipped code refused. One gap is a defect of the \
                design's formula, reviewed by the architect before the gate; a value not found \
                leaves its point not measured; nothing is set in the bench to pass";
    let mut r = Reading::default();
    let (mut forward, mut inverse, mut timecode) = (false, false, false);
    if let Some(t2) = t2 {
        for rate in r.list(t2, "T2", &[fields::RATES]) {
            let name = r.text(rate, "T2", &[fields::RATE]);
            let not_floor = r.count(
                rate,
                name,
                &[fields::RATIONAL, fields::INSTANTS_NOT_THE_FLOOR],
            );
            let gap_ns = r.count(
                rate,
                name,
                &[fields::RATIONAL, fields::LARGEST_GAP_TO_THE_FLOOR],
            );
            // A count above 0 is a fault, whether the other is known or not.
            if not_floor.is_some_and(|n| n > 0) || gap_ns.is_some_and(|n| n > 0) {
                forward = true;
                r.gaps.push(format!(
                    "{name}: {} instants not the floor of the fraction, {} ns at most from the \
                     floor of the exact fraction",
                    shown(not_floor),
                    shown(gap_ns)
                ));
            }
            let lost = r.count(
                rate,
                name,
                &[fields::RATIONAL, fields::IMAGES_LOST_OR_DOUBLED],
            );
            let at_k = r.count(
                rate,
                name,
                &[fields::RATIONAL, fields::INDEX_AT_INSTANT_K_NOT_K],
            );
            let at_end = r.count(
                rate,
                name,
                &[fields::RATIONAL, fields::INDEX_BEFORE_THE_NEXT_NOT_K],
            );
            // One image lost or doubled is enough; a detail not found is said not measured.
            if let Some(lost) = lost
                && lost > 0
            {
                inverse = true;
                let instants = match (not_floor, gap_ns) {
                    (Some(0), Some(0)) => "the instants are exact",
                    (Some(_), Some(_)) => "the instants are not exact either",
                    _ => "whether the instants are exact is not measured",
                };
                r.gaps.push(format!(
                    "{name}: {lost} indices where the design's inverse (index_at) does not give \
                     k back ({} at instant(k), {} at instant(k+1) - 1); {instants}",
                    shown(at_k),
                    shown(at_end)
                ));
            }
        }
    }
    if let Some(t3) = t3 {
        for format in r.list(t3, "T3", &[fields::FORMATS]) {
            let name = r.text(format, "T3", &[fields::FORMAT]);
            let before = r.gaps.len();
            for family in [
                fields::IN_A_ROW_FROM_0,
                fields::DRAWN_OVER_A_DAY,
                fields::AROUND_EACH_CHANGE_OF_MINUTE,
                fields::AROUND_EACH_CHANGE_OF_DAY,
            ] {
                if let Some(n) = r.count(format, name, &[family, fields::ROUND_TRIPS_WRONG])
                    && n > 0
                {
                    r.gaps
                        .push(format!("{name}, {family}: {n} round trips wrong"));
                }
            }
            if r.flag(
                format,
                name,
                &[fields::DAYS_APART, fields::IMAGES_PER_DAY_RIGHT],
            ) == Some(false)
            {
                r.gaps.push(format!(
                    "{name}: a day does not hold {} images",
                    format[fields::DAYS_APART][fields::IMAGES_PER_DAY_EXPECTED]
                ));
            }
            if r.flag(
                format,
                name,
                &[fields::DAYS_APART, fields::LAST_IMAGE_OF_A_DAY_RIGHT],
            ) == Some(false)
            {
                r.gaps.push(format!(
                    "{name}: the last image of a day is not 23:59:59 and the last image of a \
                     second"
                ));
            }
            if let Some(wrong) = r.count(
                format,
                name,
                &[fields::DAYS_APART, fields::FIRST_IMAGES_OF_A_DAY_WRONG],
            ) && wrong > 0
            {
                r.gaps.push(format!(
                    "{name}: {wrong} first images of a day not given their days apart"
                ));
            }
            let codes = r.count(format, name, &[fields::SKIPPED_CODES, fields::CODES]);
            let refused = r.count(
                format,
                name,
                &[fields::SKIPPED_CODES, fields::REFUSED_AS_SKIPPED],
            );
            if let (Some(codes), Some(refused)) = (codes, refused)
                && refused != codes
            {
                r.gaps.push(format!(
                    "{name}: {} skipped codes of {codes} not refused",
                    codes.saturating_sub(refused)
                ));
            }
            let mut missed = 0;
            for value in r.list(format, name, &[fields::PUBLISHED_VALUES]) {
                let which = format!("{name}, published value of frame {}", value[fields::FRAME]);
                if r.flag(value, &which, &[fields::BOTH_WAYS_RIGHT]) == Some(false) {
                    missed += 1;
                }
            }
            if missed > 0 {
                r.gaps
                    .push(format!("{name}: {missed} published values not met"));
            }
            timecode |= r.gaps.len() > before;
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
    let unread = if r.absent.is_empty() {
        String::new()
    } else {
        format!("; {} values not found: not measured there", r.absent.len())
    };
    let verdict = if !faulty.is_empty() {
        format!(
            "a defect of the design's formula of {}: back to the architect before the \
             gate{measured}{unread}",
            faulty.join(", ")
        )
    } else if !r.absent.is_empty() {
        format!(
            "not measured: {} values not found{measured}",
            r.absent.len()
        )
    } else {
        format!("held: no gap{measured}")
    };
    json!({ "rule": rule, "gaps": r.gaps, "not_found": r.absent, "verdict": verdict })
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

    /// A case the rule should read and cannot is named, not passed over.
    #[test]
    fn rule_2_names_a_case_it_cannot_read() {
        let mut partial = group(120, "start", 2.0, 2.0, 2.0);
        if let Some(forms) = partial["forms"].as_array_mut() {
            forms.retain(|f| f["form"] != "reference_integer");
        }
        let read = rule_2(Some(&json!({ "groups": [partial] })));
        assert_eq!(
            read["cases_skipped"],
            json!([{ "rate": "120", "family": "start", "missing": ["reference_integer"] }])
        );
        assert!(verdict(&read).starts_with(bench_runner::NOT_MEASURED));
        // Beside a case read, the verdict is partial and names the case skipped.
        let mut partial = group(60, "day_end", 2.0, 2.0, 2.0);
        if let Some(forms) = partial["forms"].as_array_mut() {
            forms.retain(|f| f["form"] != "reference_rational_den1");
        }
        let both = json!({ "groups": [group(120, "start", 2.0, 2.0, 2.0), partial] });
        assert!(
            verdict(&rule_2(Some(&both)))
                .starts_with("partial, 1 cases skipped (60 day_end): one formula")
        );
    }

    /// The inverse is at fault as soon as one image is lost or doubled, its details not found
    /// said not measured; the instants as soon as one known count is above 0.
    #[test]
    fn rule_3_takes_a_fault_from_the_counts_it_has() {
        let t2 = json!({ "rates": [{ "rate": "120", "rational": {
            "images_lost_or_doubled": 3, "instants_not_the_floor": 2 } }] });
        let read = rule_3(Some(&t2), Some(&timecode_clean()));
        assert_eq!(
            read["gaps"],
            json!([
                "120: 2 instants not the floor of the fraction, not measured ns at most from \
                 the floor of the exact fraction",
                "120: 3 indices where the design's inverse (index_at) does not give k back \
                 (not measured at instant(k), not measured at instant(k+1) - 1); whether the \
                 instants are exact is not measured"
            ])
        );
        assert!(verdict(&read).starts_with(
            "a defect of the design's formula of the instants, the inverse (index_at)"
        ));
        let mut unnamed = timecode_clean();
        if let Some(value) = unnamed["formats"][0]["published_values"][0].as_object_mut() {
            value.remove("both_ways_right");
            value.insert("frame".to_owned(), json!(1800));
        }
        let read = rule_3(None, Some(&unnamed));
        assert!(
            read["not_found"]
                .as_array()
                .is_some_and(|n| n.contains(&json!(
                    "30000/1001 drop, published value of frame 1800: both_ways_right"
                ))),
            "{read}"
        );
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
        assert!(verdict(&rule_2(Some(&past))).starts_with(bench_runner::NOT_MEASURED));
        assert!(verdict(&rule_2(None)).starts_with(bench_runner::NOT_MEASURED));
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
            "drawn_over_a_day": { "round_trips_wrong": 0 },
            "around_each_change_of_minute": { "round_trips_wrong": 0 },
            "around_each_change_of_day": { "round_trips_wrong": 0 },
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
            "largest_gap_to_the_floor_of_the_fraction_ns": 0 } }] });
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
        let clean = json!({ "rates": [{ "rate": "120", "rational": {
            "images_lost_or_doubled": 0, "index_at_instant_k_not_k": 0,
            "index_at_instant_k_plus_1_less_1_ns_not_k": 0, "instants_not_the_floor": 0,
            "largest_gap_to_the_floor_of_the_fraction_ns": 0 } }] });
        assert_eq!(
            rule_3(Some(&clean), Some(&t3))["verdict"],
            json!("held: no gap")
        );
        // A value not found is not measured, never held.
        let empty = json!({ "rates": [{ "rate": "120", "rational": {} }] });
        let read = rule_3(Some(&empty), Some(&t3));
        assert_eq!(read["verdict"], json!("not measured: 5 values not found"));
        assert_eq!(
            read["not_found"][0],
            json!("120: rational.instants_not_the_floor")
        );
        let mut unread = timecode_clean();
        unread["formats"][0]
            .as_object_mut()
            .map(|f| f.remove("skipped_codes"));
        assert!(
            verdict(&rule_3(Some(&clean), Some(&unread))).starts_with(bench_runner::NOT_MEASURED)
        );
        assert!(
            verdict(&rule_3(Some(&json!({})), Some(&t3))).starts_with(bench_runner::NOT_MEASURED)
        );
        assert!(verdict(&rule_3(Some(&clean), None)).contains("T3 did not run"));
        let mut late = timecode_clean();
        late["formats"][0]["days_apart"]["last_image_of_a_day_right"] = json!(false);
        assert!(verdict(&rule_3(Some(&clean), Some(&late))).contains("of the timecode"));
    }
}
