//! What the command makes of the outputs of the measured program: the samples of the runs of
//! a build put together, their statistics, the comparisons, and the figures each rule of
//! decision of the demand reads.

use bench_runner::{NOISE_IQRS, noise_gap};
use serde_json::{Value, json};

/// The candidate every comparison is made against: the one the design keeps.
pub const KEPT: &str = "toml_edit";

/// The budgets the rules of decision of the demand name (`docs/plan/P1-bancs-preparatoires/
/// reglages.md`). Not settings of the bench: they are the demand's, and the bench only reads
/// its figures against them.
pub const BUDGET_F1_NS: [(&str, f64); 2] = [("flat-1000", 2e6), ("flat-10000", 20e6)];
/// F3: the user file of 200 keys written in at most 1 ms; the budget is read for that count of
/// keys only.
pub const BUDGET_F3_NS: f64 = 1e6;
pub const BUDGET_F3_KEYS: u64 = 200;
/// F6: at most 150 KiB added to the program by `toml_edit`, against `serde_json` alone.
pub const BUDGET_F6_BYTES: u64 = 150 * 1024;
/// The sets of F6 the rule 2 reads (`toml_edit` with the parser's `simd`, the chain the engine
/// links), and the one published beside it without a verdict.
const F6_TOML_EDIT: &str = "serde_json+toml_edit";
const F6_TOML_EDIT_NO_SIMD: &str = "serde_json+toml_edit-no-simd";
/// The base of F6 the rule 2 reads, the letter of the demand (against `serde_json` alone), and
/// the one published beside it without a verdict (README of the bench, F6): the names F6 writes
/// its two builds of each set under.
pub const F6_JUDGED_BASE: &str = "without_common_std";
pub const F6_INFORMATION_BASE: &str = "with_common_std";

/// Adds the cases of `next`, a later run of the same build, to `base`: case by case, their
/// samples and their passes per sample. A missing case is a failure, not a skip.
pub fn merge_run(base: &mut Value, next: &Value) -> Result<(), String> {
    let (Some(cases), Some(others)) = (base["cases"].as_array_mut(), next["cases"].as_array())
    else {
        return Err("a run has no cases".into());
    };
    if cases.len() != others.len() {
        return Err("two runs of a build have different cases".into());
    }
    for (case, other) in cases.iter_mut().zip(others) {
        if case["id"] != other["id"] {
            return Err(format!(
                "two runs differ: {} and {}",
                case["id"], other["id"]
            ));
        }
        let more = other["samples_ns_per_pass"]
            .as_array()
            .ok_or_else(|| format!("{}: no samples", other["id"]))?;
        let count = more.len();
        extend(case, "samples_ns_per_pass", more.iter().cloned())?;
        extend(
            case,
            "passes_per_sample",
            [other["passes_per_sample"].clone()],
        )?;
        extend(case, "samples_per_run", [json!(count)])?;
    }
    Ok(())
}

fn extend(
    case: &mut Value,
    key: &str,
    values: impl IntoIterator<Item = Value>,
) -> Result<(), String> {
    let id = case["id"].to_string();
    case[key]
        .as_array_mut()
        .ok_or_else(|| format!("{id}: no list {key}"))?
        .extend(values);
    Ok(())
}

/// The cases of the first run of a build put in the merged form: passes per sample and the
/// count of samples as lists, one entry per run.
pub fn first_run(result: &mut Value) {
    for case in result["cases"].as_array_mut().into_iter().flatten() {
        let passes = case["passes_per_sample"].take();
        let count = case["samples_ns_per_pass"].as_array().map_or(0, Vec::len);
        case["passes_per_sample"] = json!([passes]);
        case["samples_per_run"] = json!([count]);
    }
}

/// The `q` quantile of sorted values, interpolated between the two nearest ranks.
pub fn quantile(sorted: &[f64], q: f64) -> f64 {
    let at = q * (sorted.len().saturating_sub(1)) as f64;
    // Whole numbers already, between 0 and the last rank (`q` is in [0, 1]).
    let (low, high) = (at.floor() as usize, at.ceil() as usize);
    sorted[low] + (sorted[high] - sorted[low]) * (at - at.floor())
}

/// Median, p95, quartiles and interquartile range of `samples`; null when there are none.
pub fn statistics(samples: &[f64]) -> Value {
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
        "p95": quantile(&sorted, 0.95),
        "q1": q1,
        "q3": q3,
        "iqr": q3 - q1,
        "count": sorted.len(),
    })
}

/// The statistics of every case of a merged build: per pass, and per value of the file.
pub fn summarise(result: &mut Value) {
    for case in result["cases"].as_array_mut().into_iter().flatten() {
        let samples: Vec<f64> = case["samples_ns_per_pass"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_f64)
            .collect();
        let stats = statistics(&samples);
        if let (Some(median), Some(values)) = (stats["median"].as_f64(), case["values"].as_f64()) {
            case["ns_per_value_median"] = json!(median / values);
        }
        case["ns_per_pass"] = stats;
    }
}

/// The noise rule in words, as the result writes it: the one [`compare`] applies.
pub fn noise_rule() -> String {
    format!(
        "the rule of bench_runner (DEC-103; noise_gap, between two medians, no clock step given): a gap is read only past {NOISE_IQRS} times the larger interquartile range of the two; otherwise: in the noise"
    )
}

/// The comparisons of one build: each candidate against [`KEPT`], case by case, within the
/// same part, the same load and the same form (always within one process). `a` is `toml_edit`;
/// `ratio_b_over_a` above 1 means it is faster. The noise rule is the shared one of DEC-103
/// (`bench_runner::noise_gap`, between two medians): a gap within `NOISE_IQRS` times the larger
/// interquartile range of the two is `in the noise`. No clock step is given: a sample is a time
/// per pass, a pass far above a step of the clock.
pub fn compare(build: &str, result: &Value) -> Vec<Value> {
    let cases: Vec<&Value> = result["cases"].as_array().into_iter().flatten().collect();
    let mut out = Vec::new();
    for a in cases.iter().filter(|c| c["candidate"] == KEPT) {
        for b in cases.iter().filter(|c| {
            c["candidate"] != KEPT
                && c["part"] == a["part"]
                && c["load"] == a["load"]
                && c["form"] == a["form"]
        }) {
            let (sa, sb) = (&a["ns_per_pass"], &b["ns_per_pass"]);
            let (Some(ma), Some(mb), Some(ia), Some(ib)) = (
                sa["median"].as_f64(),
                sb["median"].as_f64(),
                sa["iqr"].as_f64(),
                sb["iqr"].as_f64(),
            ) else {
                continue;
            };
            let verdict = noise_gap((ma, ia), (mb, ib), None).words("a faster", "b faster");
            out.push(json!({
                "build": build,
                "part": a["part"],
                "load": a["load"],
                "form": a["form"],
                "a": a["id"],
                "b": b["id"],
                "median_a_ns": ma,
                "median_b_ns": mb,
                "ratio_b_over_a": mb / ma,
                "noise_threshold_ns": NOISE_IQRS * ia.max(ib),
                "verdict": verdict,
            }));
        }
    }
    out
}

/// The case `id` of a merged build.
fn case<'a>(result: &'a Value, id: &str) -> Option<&'a Value> {
    result["cases"].as_array()?.iter().find(|c| c["id"] == id)
}

/// A median read against a budget: the median, the p95, and whether the median holds.
fn against(result: &Value, id: &str, budget_ns: f64) -> Value {
    match case(result, id) {
        None => json!({ "case": id, "measured": false }),
        Some(c) => {
            let median = c["ns_per_pass"]["median"].as_f64();
            json!({
                "case": id,
                "budget_ns": budget_ns,
                "median_ns": median,
                "p95_ns": c["ns_per_pass"]["p95"],
                "median_within_budget": median.map(|m| m <= budget_ns),
            })
        }
    }
}

/// What the edit checks of a build say of the kept form of `candidate`: one line changed, the
/// new value written in place of the old in the file's form, and the new value read back, for
/// every kind of value; and the comment at the end of the line kept, for every kind checked on
/// a value that has one.
fn edits_hold(checks: &Value, candidate: &str) -> Value {
    let kept: Vec<&Value> = checks
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| {
            c["candidate"] == candidate && !c["way"].as_str().unwrap_or("").contains("not timed")
        })
        .collect();
    fn kinds<'a>(of: &[&'a Value]) -> Vec<&'a str> {
        let mut kinds: Vec<&str> = of.iter().filter_map(|c| c["kind"].as_str()).collect();
        kinds.sort_unstable();
        kinds.dedup();
        kinds
    }
    let commented: Vec<&Value> = kept
        .iter()
        .copied()
        .filter(|c| c["trailing_comment"].is_string())
        .collect();
    let kinds_kept = kinds(&kept);
    json!({
        "kinds_checked": kinds_kept.len(),
        "edits_checked": kept.len(),
        "edits_with_a_trailing_comment": commented.len(),
        "trailing_comment_kept_for_every_kind": kinds(&commented) == kinds_kept
            && every(&commented, |c| c["trailing_comment_kept"] == true),
        "one_line_changed_for_every_kind": every(&kept, |c| c["lines_changed"] == 1),
        "value_written_in_place_for_every_kind": every(&kept, |c| c["value_written_in_place"] == true),
        "new_value_read_back_for_every_kind": every(&kept, |c| c["holds_the_new_value"] == true),
    })
}

/// Whether `items` has at least one item and `property` holds for all: a property read on
/// nothing is false, never true by default.
fn every(items: &[&Value], property: impl Fn(&Value) -> bool) -> bool {
    !items.is_empty() && items.iter().all(|v| property(v))
}

/// What the record of F7 says of `candidate`: the position of every syntax error on the line
/// of its fault, and, for every value of the wrong kind read, a kind that differs (a duplicate
/// key aside: its values are of the right kind) and a position on that line. A property read
/// on no fault at all is false, never true by default: a record missing or renamed must not read
/// as holding (as [`edits_hold`]).
fn faults_hold(faults: &Value, candidate: &str) -> Value {
    let of: Vec<&Value> = faults
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| f["candidate"] == candidate)
        .collect();
    let syntax: Vec<&Value> = of
        .iter()
        .copied()
        .filter(|f| f["parsed"] == false)
        .collect();
    let typed: Vec<&Value> = of
        .iter()
        .copied()
        .filter(|f| f["parsed"] == true && f["setting"]["expected_kind"].is_string())
        .collect();
    let wrong_kind: Vec<&Value> = typed
        .iter()
        .copied()
        .filter(|f| f["duplicate"] != true)
        .collect();
    json!({
        "faults": of.len(),
        "syntax_errors": syntax.len(),
        "syntax_errors_on_their_line": every(&syntax, |f| f["error"]["names_the_fault_line"] == true),
        "parsed": typed.len(),
        "kinds_differ_for_every_value": every(&wrong_kind, |f| {
            f["setting"]["kind_differs_so_a_strict_reader_refuses"] == true
        }),
        "values_with_a_position": every(&typed, |f| f["setting"]["value_position_given"] == true),
        "values_on_the_fault_line": every(&typed, |f| f["setting"]["points_to_fault_line"] == true),
        "duplicates_kept_in_silence": of.iter().any(|f| f["setting"]["duplicate_kept_in_silence"] == true),
        "walks_refused": of.iter().filter(|f| f["walk_refused"].is_string()).count(),
    })
}

/// The figures each rule of decision of the demand reads, for `toml_edit` and for kdl with its
/// positions, from the merged builds, the records of F7, the sizes of F6, the comparisons of
/// [`compare`] and the keys of the user file of F3. The bench does not decide: the architect
/// reads them, with the noise rule.
pub fn rules(
    [base, span, no_simd]: [Option<&Value>; 3],
    faults: &[(String, Value)],
    sizes: &Value,
    comparisons: &[Value],
    user_keys: u64,
) -> Value {
    let faults_of = |build: &str| {
        faults
            .iter()
            .find(|(b, _)| b == build)
            .map_or(Value::Null, |(_, f)| f["faults"].clone())
    };
    let f1 = |result: Option<&Value>, candidate: &str| -> Value {
        result.map_or(Value::Null, |r| {
            json!(
                BUDGET_F1_NS
                    .iter()
                    .map(|(load, budget)| against(r, &format!("F1/{load}/{candidate}"), *budget))
                    .collect::<Vec<_>>()
            )
        })
    };
    let candidate = |result: Option<&Value>, build: &str, name: &str| {
        json!({
            "build": build,
            "f1_budget": f1(result, name),
            "f4": result.map_or(Value::Null, |r| edits_hold(&r["edit_checks"], name)),
            "f7": faults_hold(&faults_of(build), name),
        })
    };
    // F6 against `serde_json` alone, the letter of the demand; the figures on the common part
    // of the standard library beside, without a verdict (README of the bench).
    // What the build of `set` on `base` adds to `serde_json` alone: in the file, in its sections.
    let of_set = |set: &str, base: &str| {
        let one = sizes["sets"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|s| s["set"] == set)
            .map(|s| &s[base]);
        let added = |field: &str| one.and_then(|o| o[field].as_i64());
        (
            added("bytes_added_to_serde_json_alone"),
            added("section_bytes_added_to_serde_json_alone"),
        )
    };
    let added_by = |set: &str, base: &str| {
        let (bytes, sections) = of_set(set, base);
        json!({
            "bytes_added_by_toml_edit": bytes,
            "section_bytes_added_by_toml_edit": sections,
        })
    };
    let mut f6_judged = added_by(F6_TOML_EDIT, F6_JUDGED_BASE);
    let judged_bytes = f6_judged["bytes_added_by_toml_edit"].as_i64();
    f6_judged["budget_bytes"] = json!(BUDGET_F6_BYTES);
    f6_judged["within_budget"] = json!(judged_bytes.map(|a| a <= BUDGET_F6_BYTES as i64));
    let f3_of = |result: Option<&Value>| {
        result.map_or(Value::Null, |r| {
            let id = r["cases"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|c| c["part"] == "F3" && c["candidate"] == KEPT)
                .and_then(|c| c["id"].as_str())
                .unwrap_or("");
            against(r, id, BUDGET_F3_NS)
        })
    };
    let mut f3 = f3_of(base);
    if f3.is_object() {
        f3["user_keys"] = json!(user_keys);
        f3["budget_keys"] = json!(BUDGET_F3_KEYS);
        if user_keys != BUDGET_F3_KEYS {
            // The budget is the demand's for 200 keys: another count is not read against it.
            f3["median_within_budget"] = Value::Null;
        }
    }
    let ratio_to_toml: Vec<&Value> = comparisons
        .iter()
        .filter(|c| {
            c["build"] == "base"
                && c["part"] == "F1"
                && c["b"].as_str().is_some_and(|b| b.ends_with("/toml"))
        })
        .collect();
    json!({
        "rule_1_files_of_the_author": {
            "toml_edit": candidate(base, "base", KEPT),
            "kdl_with_positions": candidate(span, "kdl-span", "kdl-span"),
        },
        "rule_2_user_file_of_a_shipped_game": {
            "f6_judged_without_common_std": f6_judged,
            "f6_with_common_std_no_verdict": added_by(F6_TOML_EDIT, F6_INFORMATION_BASE),
            "f3_toml_edit": f3,
        },
        "rule_3_toml_edit_against_toml_in_f1": ratio_to_toml,
        // The demand: the variant without the parser's `simd` is published beside, and no rule
        // reads it.
        "toml_edit_without_simd_no_verdict": {
            "build": "no-simd",
            "f1": no_verdict(f1(no_simd, KEPT)),
            "f3": no_verdict(f3_of(no_simd)),
            "f6_without_common_std": added_by(F6_TOML_EDIT_NO_SIMD, F6_JUDGED_BASE),
            "f6_with_common_std": added_by(F6_TOML_EDIT_NO_SIMD, F6_INFORMATION_BASE),
        },
    })
}

/// `figures` without their verdict against a budget: for a variant no rule reads.
fn no_verdict(mut figures: Value) -> Value {
    let without = |one: &mut Value| {
        if let Some(fields) = one.as_object_mut() {
            fields.remove("median_within_budget");
        }
    };
    match figures.as_array_mut() {
        Some(all) => all.iter_mut().for_each(without),
        None => without(&mut figures),
    }
    figures
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(id: &str, part: &str, candidate: &str, samples: &[f64]) -> Value {
        json!({
            "id": id, "part": part, "load": "flat-1000", "candidate": candidate, "values": 10,
            "passes_per_sample": 2, "samples_ns_per_pass": samples,
        })
    }

    #[test]
    fn quantiles_of_one_an_even_count_and_thirty() {
        assert_eq!(quantile(&[5.0], 0.95), 5.0);
        let even = [1.0, 2.0, 3.0, 4.0];
        assert_eq!(quantile(&even, 0.5), 2.5);
        assert_eq!(quantile(&even, 0.25), 1.75);
        let thirty: Vec<f64> = (0..30).map(f64::from).collect();
        assert_eq!(quantile(&thirty, 0.5), 14.5);
        assert!((quantile(&thirty, 0.95) - 27.55).abs() < 1e-9);
    }

    #[test]
    fn runs_merge_their_samples_and_refuse_to_differ() {
        let run = |samples: &[f64]| json!({ "cases": [case("F1/flat-1000/toml_edit", "F1", "toml_edit", samples)] });
        let mut base = run(&[3.0, 1.0]);
        first_run(&mut base);
        assert!(merge_run(&mut base, &run(&[2.0])).is_ok());
        summarise(&mut base);
        let c = &base["cases"][0];
        assert_eq!(c["samples_ns_per_pass"], json!([3.0, 1.0, 2.0]));
        assert_eq!(c["passes_per_sample"], json!([2, 2]));
        assert_eq!(c["samples_per_run"], json!([2, 1]));
        assert_eq!(c["ns_per_pass"]["median"], json!(2.0));
        assert_eq!(c["ns_per_value_median"], json!(0.2));
        let other = json!({ "cases": [case("F1/flat-1000/toml", "F1", "toml", &[1.0])] });
        assert!(merge_run(&mut base, &other).is_err());
        assert!(merge_run(&mut base, &json!({ "cases": [] })).is_err());
        assert!(merge_run(&mut run(&[1.0]), &run(&[1.0])).is_err());
    }

    #[test]
    fn comparisons_are_against_the_kept_candidate_and_read_the_noise() {
        let mut result = json!({ "cases": [
            case("F1/flat-1000/toml_edit", "F1", "toml_edit", &[10.0, 10.0, 10.0, 10.0]),
            case("F1/flat-1000/toml", "F1", "toml", &[5.0, 5.0, 5.0, 5.0]),
            case("F1/flat-1000/ron", "F1", "ron", &[9.0, 10.0, 11.0, 12.0]),
            case("F3/user/toml", "F3", "toml", &[1.0]),
        ]});
        summarise(&mut result);
        let found = compare("base", &result);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0]["verdict"], "b faster");
        assert_eq!(found[0]["ratio_b_over_a"], 0.5);
        assert_eq!(found[1]["verdict"], "in the noise");
    }

    #[test]
    fn the_rules_read_the_budgets() {
        let mut base = json!({ "cases": [
            case("F1/flat-1000/toml_edit", "F1", "toml_edit", &[1.5e6]),
            case("F1/flat-10000/toml_edit", "F1", "toml_edit", &[25e6]),
            case("F3/user/toml_edit", "F3", "toml_edit", &[0.5e6]),
        ], "edit_checks": [
            { "candidate": "toml_edit", "way": "kept decor", "lines_changed": 1, "holds_the_new_value": true },
            { "candidate": "toml_edit", "way": "plain (not timed)", "lines_changed": 2, "holds_the_new_value": true },
        ]});
        summarise(&mut base);
        let sizes = json!({ "sets": [{
            "set": "serde_json+toml_edit",
            "with_common_std": { "bytes_added_to_serde_json_alone": 140 * 1024 },
            "without_common_std": { "bytes_added_to_serde_json_alone": 160 * 1024 },
        }, {
            "set": "serde_json+toml_edit-no-simd",
            "with_common_std": { "bytes_added_to_serde_json_alone": 120 * 1024 },
            "without_common_std": { "bytes_added_to_serde_json_alone": 130 * 1024 },
        }]});
        let r = rules(
            [Some(&base), None, Some(&base)],
            &[],
            &sizes,
            &[],
            BUDGET_F3_KEYS,
        );
        let te = &r["rule_1_files_of_the_author"]["toml_edit"];
        assert_eq!(te["f1_budget"][0]["median_within_budget"], true);
        assert_eq!(te["f1_budget"][1]["median_within_budget"], false);
        assert_eq!(te["f4"]["one_line_changed_for_every_kind"], true);
        let r2 = &r["rule_2_user_file_of_a_shipped_game"];
        let judged = &r2["f6_judged_without_common_std"];
        assert_eq!(judged["bytes_added_by_toml_edit"], 160 * 1024);
        assert_eq!(judged["budget_bytes"], 153600);
        assert_eq!(judged["within_budget"], false);
        let information = &r2["f6_with_common_std_no_verdict"];
        assert_eq!(information["bytes_added_by_toml_edit"], 140 * 1024);
        assert!(information.get("within_budget").is_none());
        assert_eq!(r2["f3_toml_edit"]["median_within_budget"], true);
        let no_simd = &r["toml_edit_without_simd_no_verdict"];
        assert_eq!(no_simd["f1"][0]["median_ns"], 1.5e6);
        assert!(no_simd["f1"][0].get("median_within_budget").is_none());
        assert!(no_simd["f3"].get("median_within_budget").is_none());
        let no_simd_judged = &no_simd["f6_without_common_std"];
        assert_eq!(no_simd_judged["bytes_added_by_toml_edit"], 130 * 1024);
        assert!(no_simd_judged.get("within_budget").is_none());
        assert_eq!(
            no_simd["f6_with_common_std"]["bytes_added_by_toml_edit"],
            120 * 1024
        );
        let other = rules([Some(&base), None, None], &[], &sizes, &[], 30);
        let f3 = &other["rule_2_user_file_of_a_shipped_game"]["f3_toml_edit"];
        assert_eq!(f3["median_within_budget"], Value::Null);
        assert_eq!(f3["user_keys"], 30);
    }

    #[test]
    fn the_trailing_comment_is_read_for_every_kind_checked() {
        let edit = |kind: &str, trailing: bool, kept: bool| {
            json!({ "candidate": "toml_edit", "way": "kept decor", "kind": kind,
                "lines_changed": 1, "value_written_in_place": true, "holds_the_new_value": true,
                "trailing_comment": trailing.then_some("by hand"),
                "trailing_comment_kept": trailing.then_some(kept) })
        };
        let plain = json!({ "candidate": "toml_edit", "way": "plain (not timed)", "kind": "text",
            "trailing_comment": "by hand", "trailing_comment_kept": false });
        let all = json!([
            edit("integer", true, true),
            edit("integer", false, false),
            edit("text", true, true),
            plain
        ]);
        let held = edits_hold(&all, "toml_edit");
        assert_eq!(held["kinds_checked"], 2);
        assert_eq!(held["edits_checked"], 3);
        assert_eq!(held["edits_with_a_trailing_comment"], 2);
        assert_eq!(held["trailing_comment_kept_for_every_kind"], true);
        let lost = json!([edit("integer", true, true), edit("text", true, false)]);
        assert_eq!(
            edits_hold(&lost, "toml_edit")["trailing_comment_kept_for_every_kind"],
            false
        );
        // A kind checked only on a value without a comment: the decor kept is not shown for it.
        let missing = json!([edit("integer", true, true), edit("text", false, false)]);
        assert_eq!(
            edits_hold(&missing, "toml_edit")["trailing_comment_kept_for_every_kind"],
            false
        );
        let none = json!([edit("integer", false, false)]);
        assert_eq!(
            edits_hold(&none, "toml_edit")["trailing_comment_kept_for_every_kind"],
            false
        );
    }

    #[test]
    fn faults_hold_nothing_on_an_empty_record() {
        for faults in [json!([]), Value::Null, json!([{ "candidate": "toml" }])] {
            let held = faults_hold(&faults, "toml_edit");
            assert_eq!(held["faults"], 0, "{faults}");
            for property in [
                "syntax_errors_on_their_line",
                "kinds_differ_for_every_value",
                "values_with_a_position",
                "values_on_the_fault_line",
            ] {
                assert_eq!(held[property], false, "{property} on {faults}");
            }
        }
        // A record with only syntax errors: those hold, the properties of the values read do
        // not.
        let syntax = json!([{ "candidate": "toml_edit", "parsed": false,
            "error": { "names_the_fault_line": true } }]);
        let held = faults_hold(&syntax, "toml_edit");
        assert_eq!(held["syntax_errors_on_their_line"], true);
        assert_eq!(held["values_with_a_position"], false);
        // Only the duplicate key read: no value of the wrong kind to differ.
        let duplicate = json!([{ "candidate": "kdl", "parsed": true, "duplicate": true,
            "setting": { "expected_kind": "integer", "value_position_given": true,
                "points_to_fault_line": true } }]);
        let held = faults_hold(&duplicate, "kdl");
        assert_eq!(held["kinds_differ_for_every_value"], false);
        assert_eq!(held["values_with_a_position"], true);
    }

    #[test]
    fn the_kinds_are_read_without_the_duplicate_key() {
        let fault = |name: &str, duplicate: bool, differs: bool| {
            json!({ "candidate": "kdl", "fault": name, "duplicate": duplicate, "parsed": true,
                "setting": { "expected_kind": "integer", "kind_differs_so_a_strict_reader_refuses": differs } })
        };
        let faults = json!([
            fault("duplicate key", true, false),
            fault("2.7", false, true)
        ]);
        assert_eq!(
            faults_hold(&faults, "kdl")["kinds_differ_for_every_value"],
            true
        );
        let faults = json!([fault("2.7", false, true), fault("\"On\"", false, false)]);
        assert_eq!(
            faults_hold(&faults, "kdl")["kinds_differ_for_every_value"],
            false
        );
    }
}
