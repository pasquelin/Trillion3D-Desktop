//! What the command makes of the outputs of the measured program: the samples of the runs of
//! a build put together, their statistics, the comparisons, and the figures each rule of
//! decision of the demand reads.

use serde_json::{Value, json};

/// The candidate every comparison is made against: the one the design keeps.
pub const KEPT: &str = "toml_edit";

/// The budgets the rules of decision of the demand name (`docs/plan/P1-bancs-preparatoires/
/// reglages.md`). Not settings of the bench: they are the demand's, and the bench only reads
/// its figures against them.
pub const BUDGET_F1_NS: [(&str, f64); 2] = [("flat-1000", 2e6), ("flat-10000", 20e6)];
/// F3: the user file of 200 keys written in at most 1 ms.
pub const BUDGET_F3_NS: f64 = 1e6;
/// F6: at most 150 KiB added to the program by `toml_edit`, against `serde_json` alone.
pub const BUDGET_F6_BYTES: u64 = 150 * 1024;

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
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    if sorted.is_empty() {
        return Value::Null;
    }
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

/// The comparisons of one build: each candidate against [`KEPT`], case by case, within the
/// same part, the same load and the same form (always within one process). `a` is `toml_edit`;
/// `ratio_b_over_a` above 1 means it is faster. The noise rule is that of DEC-103: a gap within
/// twice the larger interquartile range of the two is `in the noise`.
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
            let noise = 2.0 * ia.max(ib);
            let verdict = if (ma - mb).abs() <= noise {
                "in the noise"
            } else if ma < mb {
                "a faster"
            } else {
                "b faster"
            };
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
                "noise_threshold_ns": noise,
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

/// What the edit checks of a build say of the kept form of `candidate`: one line changed and
/// the new value read back, for every kind of value.
fn edits_hold(checks: &Value, candidate: &str) -> Value {
    let kept: Vec<&Value> = checks
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| {
            c["candidate"] == candidate && !c["way"].as_str().unwrap_or("").contains("not timed")
        })
        .collect();
    json!({
        "kinds_checked": kept.len(),
        "one_line_changed_for_every_kind": !kept.is_empty() && kept.iter().all(|c| c["lines_changed"] == 1),
        "new_value_read_back_for_every_kind": !kept.is_empty() && kept.iter().all(|c| c["holds_the_new_value"] == true),
    })
}

/// What the record of F7 says of `candidate`: the position of every syntax error on the line
/// of its fault, and, for every value of the wrong kind, a kind that differs and a position on
/// that line.
fn faults_hold(faults: &Value, candidate: &str) -> Value {
    let of: Vec<&Value> = faults
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| f["candidate"] == candidate)
        .collect();
    let syntax: Vec<&&Value> = of.iter().filter(|f| f["parsed"] == false).collect();
    let typed: Vec<&&Value> = of
        .iter()
        .filter(|f| f["parsed"] == true && f["setting"]["expected_kind"].is_string())
        .collect();
    json!({
        "faults": of.len(),
        "syntax_errors": syntax.len(),
        "syntax_errors_on_their_line": syntax.iter().all(|f| f["error"]["names_the_fault_line"] == true),
        "parsed": typed.len(),
        "values_with_a_position": typed.iter().all(|f| f["setting"]["value_position_given"] == true),
        "values_on_the_fault_line": typed.iter().all(|f| f["setting"]["points_to_fault_line"] == true),
        "duplicates_kept_in_silence": of.iter().any(|f| f["setting"]["duplicate_kept_in_silence"] == true),
        "walks_refused": of.iter().filter(|f| f["walk_refused"].is_string()).count(),
    })
}

/// The figures each rule of decision of the demand reads, for `toml_edit` and for kdl with its
/// positions. The bench does not decide: the architect reads them, with the noise rule.
pub fn rules(
    base: Option<&Value>,
    span: Option<&Value>,
    faults: &[(String, Value)],
    sizes: &Value,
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
    let size_of = |set: &str| {
        sizes
            .as_array()
            .into_iter()
            .flatten()
            .find(|s| s["set"] == set)
            .and_then(|s| s["bytes"].as_u64())
    };
    let added = match (size_of("serde_json+toml_edit"), size_of("serde_json")) {
        (Some(with), Some(alone)) => Some(with as i64 - alone as i64),
        _ => None,
    };
    let ratio_to_toml: Vec<Value> = base
        .map(|r| compare("base", r))
        .unwrap_or_default()
        .into_iter()
        .filter(|c| c["part"] == "F1" && c["b"].as_str().is_some_and(|b| b.ends_with("/toml")))
        .collect();
    json!({
        "rule_1_files_of_the_author": {
            "toml_edit": candidate(base, "base", KEPT),
            "kdl_with_positions": candidate(span, "kdl-span", "kdl-span"),
        },
        "rule_2_user_file_of_a_shipped_game": {
            "f6_bytes_added_by_toml_edit": added,
            "f6_budget_bytes": BUDGET_F6_BYTES,
            "f6_within_budget": added.map(|a| a <= BUDGET_F6_BYTES as i64),
            "f3_toml_edit": base.map_or(Value::Null, |r| {
                let id = r["cases"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|c| c["part"] == "F3" && c["candidate"] == KEPT)
                    .and_then(|c| c["id"].as_str())
                    .unwrap_or("");
                against(r, id, BUDGET_F3_NS)
            }),
        },
        "rule_3_toml_edit_against_toml_in_f1": ratio_to_toml,
    })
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
        let sizes = json!([{ "set": "serde_json", "bytes": 1000 }, { "set": "serde_json+toml_edit", "bytes": 1000 + 200 * 1024 }]);
        let r = rules(Some(&base), None, &[], &sizes);
        let te = &r["rule_1_files_of_the_author"]["toml_edit"];
        assert_eq!(te["f1_budget"][0]["median_within_budget"], true);
        assert_eq!(te["f1_budget"][1]["median_within_budget"], false);
        assert_eq!(te["f4"]["one_line_changed_for_every_kind"], true);
        let r2 = &r["rule_2_user_file_of_a_shipped_game"];
        assert_eq!(r2["f6_within_budget"], false);
        assert_eq!(r2["f3_toml_edit"]["median_within_budget"], true);
    }
}
