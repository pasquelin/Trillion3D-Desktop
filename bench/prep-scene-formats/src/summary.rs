//! The statistics of the samples, the comparisons with the noise rule, and the numbers each
//! rule of the demand reads (`docs/plan/P1-bancs-preparatoires/scene.md`, « Règles de
//! décision »). The rules are the design's to apply: what is written here is a reading aid,
//! the numbers next to the budget each rule names.

use crate::{FORMS, PARSER_CASES, READ_CASES, form_of};
use bench_runner::{Gap, NOISE_IQRS, noise_gap};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// The noise rule in words, as the result writes it: the shared rule of `bench_runner`
/// (DEC-103), between two medians, without the clock's case: each sample is a time per pass, a
/// pass lasting many steps of the clock, and no step is given.
pub fn noise_rule() -> String {
    format!(
        "the rule of bench_runner (noise_gap, between two medians, no clock step given): a gap is read only past {NOISE_IQRS} times the larger interquartile range of the two; otherwise: in the noise"
    )
}

/// Bytes in a megabyte (the demand's Mo/s: 10^6 bytes per second).
const MEGABYTE: f64 = 1e6;

// The budgets and limits of the demand's rules, quoted for the reading aid; they decide nothing
// here.
/// Rule 1: MB/s on one thread at the largest size, value-events form.
const RULE1_FAST_MB_S: f64 = 150.0;
const RULE1_SLOW_MB_S: f64 = 50.0;
/// Rule 1: peak memory, times the file.
const RULE1_MEMORY_FACTOR: f64 = 1.5;
/// Rule 2: the absolute budget of the TOML reading of the largest file on 8 threads, in
/// seconds; JSON Lines is published beside it and decides nothing (DEC-102, DEC-130).
const RULE2_SECONDS: f64 = 3.0;
/// Rule 2 and rule 3 read the speed on this many threads.
const RULE_THREADS: u64 = 8;
/// Rule 3: the slice size taken when several are beaten by no other, if it is one of them;
/// otherwise the fastest of them is.
const RULE3_FALLBACK: u64 = 1_048_576;
/// Rule 5: a share of trials in conflict past which the neighbouring fields are a limit.
const RULE5_HALF: f64 = 0.5;
/// Rule 6: `full` for 16 files of 1 MiB within this, in ms.
const RULE6_MS: f64 = 200.0;
const RULE6_FILES: u64 = 16;
const RULE6_BYTES: u64 = 1_048_576;

/// The formatters compared by rule 4, per value and on the whole file: (a, b).
const RULE4_PAIRS: [(&str, &str); 5] = [
    ("zmij", "std-debug"),
    ("zmij", "std-display"),
    ("ryu", "zmij"),
    ("ryu", "std-debug"),
    ("ryu", "std-display"),
];

/// The `q` quantile of sorted values, interpolated between the two nearest ranks.
pub fn quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let at = q * (sorted.len() - 1) as f64;
    // Whole numbers already, between 0 and the last rank: the conversions drop nothing.
    let (low, high) = (at.floor() as usize, at.ceil() as usize);
    sorted[low] + (sorted[high] - sorted[low]) * (at - at.floor())
}

/// Median, quartiles, interquartile range, 95th percentile, extremes and count.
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
        "p95": quantile(&sorted, 0.95),
        "min": sorted[0],
        "max": sorted[sorted.len() - 1],
        "count": sorted.len(),
    })
}

/// `stats` scaled by `factor` (a unit change: every field but the count).
fn scaled(stats: &Value, factor: f64) -> Value {
    let mut out = stats.clone();
    if let Some(map) = out.as_object_mut() {
        for (key, value) in map.iter_mut() {
            if key != "count"
                && let Some(v) = value.as_f64()
            {
                *value = json!(v * factor);
            }
        }
    }
    out
}

/// A throughput from a time per pass of `bytes`: the median and the quartiles, inverted.
fn throughput(stats: &Value, bytes: f64) -> Value {
    let rate = |key: &str| stats[key].as_f64().map(|ns| bytes / MEGABYTE / (ns * 1e-9));
    json!({ "median": rate("median"), "q1": rate("q3"), "q3": rate("q1") })
}

fn median(stats: &Value) -> Option<f64> {
    stats["median"].as_f64()
}

/// A named entry: its statistics (a time: lower is better).
struct Entry {
    label: String,
    stats: Value,
}

impl Entry {
    /// The entry `id` of `by_id`, labelled by its id.
    fn of(by_id: &BTreeMap<String, Value>, id: &str) -> Option<Self> {
        by_id.get(id).map(|stats| Entry {
            label: id.to_owned(),
            stats: stats.clone(),
        })
    }
}

/// The whole numbers of a JSON list; what is not one is left out.
fn whole_numbers(list: &Value) -> Vec<u64> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .collect()
}

/// Two entries compared: medians, ratio, and whether the gap is past the noise. `ratio_b_over_a`
/// above 1 means `a` is faster.
fn compare(question: &str, a: &Entry, b: &Entry) -> Option<Value> {
    compared(question, a, b).map(|(comparison, _)| comparison)
}

/// [`compare`], with the gap the shared rule reads (`bench_runner::noise_gap`, between the two
/// medians, no clock step given: never `Gap::BelowTheClock`).
fn compared(question: &str, a: &Entry, b: &Entry) -> Option<(Value, Gap)> {
    let (ma, mb) = (median(&a.stats)?, median(&b.stats)?);
    let (ia, ib) = (a.stats["iqr"].as_f64()?, b.stats["iqr"].as_f64()?);
    let gap = noise_gap((ma, ia), (mb, ib), None);
    let comparison = json!({
        "question": question,
        "a": a.label,
        "b": b.label,
        "median_a": ma,
        "median_b": mb,
        "ratio_b_over_a": mb / ma,
        "noise_threshold": NOISE_IQRS * ia.max(ib),
        "verdict": gap.words("a faster", "b faster"),
    });
    Some((comparison, gap))
}

fn samples_of(timing: &Value, key: &str) -> Vec<f64> {
    timing[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_f64)
        .collect()
}

/// The bytes of each form at each size, from the generation.
pub(crate) fn bytes_of(generated: &Value, objects: u64, form: &str) -> Option<f64> {
    generated["sizes"]
        .as_array()?
        .iter()
        .find(|s| s["objects"].as_u64() == Some(objects))?["bytes"][form]
        .as_f64()
}

/// The samples and the passes per sample of each launch, by (size, build, case).
type Merged = BTreeMap<(u64, String, String), (Vec<f64>, Vec<Value>)>;

/// Q-SC1: the samples of every launch merged by (build, case, size).
fn q_sc1(raw: &Value, generated: &Value, comparisons: &mut Vec<Value>) -> Value {
    let mut merged: Merged = BTreeMap::new();
    for run in raw["runs"].as_array().into_iter().flatten() {
        let build = run["build"].as_str().unwrap_or("").to_owned();
        for size in run["result"]["sizes"].as_array().into_iter().flatten() {
            let n = size["objects"].as_u64().unwrap_or(0);
            for t in size["timings"].as_array().into_iter().flatten() {
                let id = t["id"].as_str().unwrap_or("").to_owned();
                let slot = merged.entry((n, build.clone(), id)).or_default();
                slot.0.extend(samples_of(t, "samples_ns_per_pass"));
                slot.1.push(t["passes_per_sample"].clone());
            }
        }
    }
    let mut sizes: BTreeMap<u64, Vec<Value>> = BTreeMap::new();
    let mut entries: BTreeMap<(u64, String), Entry> = BTreeMap::new();
    for ((n, build, id), (samples, passes)) in &merged {
        let ns = stats(samples);
        let bytes = bytes_of(generated, *n, form_of(id)).unwrap_or(f64::NAN);
        sizes.entry(*n).or_default().push(json!({
            "build": build,
            "case": id,
            "form": form_of(id),
            "bytes": bytes,
            "ns_per_pass": ns,
            "mb_per_s": throughput(&ns, bytes),
            "ns_per_object": scaled(&ns, 1.0 / *n as f64),
            "passes_per_sample_per_run": passes,
            "samples_ns_per_pass": samples,
        }));
        let label = format!("{build}:{id}@{n}");
        entries.insert((*n, format!("{build}:{id}")), Entry { label, stats: ns });
    }
    for &n in sizes.keys() {
        let get = |key: &str| entries.get(&(n, key.to_owned()));
        for id in READ_CASES.iter().filter(|c| c.starts_with(PARSER_CASES)) {
            if let (Some(a), Some(b)) = (get(&format!("simd:{id}")), get(&format!("base:{id}"))) {
                comparisons.extend(compare("Q-SC1 rule 7: simd against base", a, b));
            }
        }
        for build in ["base", "simd"] {
            for how in ["whole", "blocks"] {
                let direct = get(&format!("{build}:toml_parser/direct/{how}"));
                let values = get(&format!("{build}:toml_parser/value-events/{how}"));
                if let (Some(a), Some(b)) = (direct, values) {
                    comparisons.extend(compare(
                        "Q-SC1: cost of the translation into value events",
                        a,
                        b,
                    ));
                }
            }
            for form in ["direct", "value-events"] {
                let blocks = get(&format!("{build}:toml_parser/{form}/blocks"));
                let whole = get(&format!("{build}:toml_parser/{form}/whole"));
                if let (Some(a), Some(b)) = (blocks, whole) {
                    comparisons.extend(compare(
                        "Q-SC1: block by block against the whole document",
                        a,
                        b,
                    ));
                }
            }
        }
        let best_toml = entries
            .iter()
            .filter(|((m, key), _)| {
                *m == n && (key.contains(":toml_parser/") || key.ends_with(":toml/tree"))
            })
            .min_by(|x, y| {
                median(&x.1.stats)
                    .unwrap_or(f64::MAX)
                    .total_cmp(&median(&y.1.stats).unwrap_or(f64::MAX))
            });
        if let (Some(jsonl), Some((_, best))) = (get("base:serde_json/jsonl"), best_toml) {
            comparisons.extend(compare(
                "Q-SC1 rule 2: JSON Lines against the best TOML reading",
                jsonl,
                best,
            ));
        }
    }
    json!({
        "kdl_skipped_at": raw["kdl_skipped_at"],
        "sizes": sizes.into_iter().map(|(n, cases)| json!({ "objects": n, "cases": cases })).collect::<Vec<_>>(),
    })
}

/// Q-SC2: speed-ups, the cut's share, the slice size of rule 3.
fn q_sc2(raw: &Value, comparisons: &mut Vec<Value>) -> Value {
    let mut by_id: BTreeMap<String, Value> = BTreeMap::new();
    let mut samples: BTreeMap<String, Value> = BTreeMap::new();
    for t in raw["timings"].as_array().into_iter().flatten() {
        let id = t["id"].as_str().unwrap_or("").to_owned();
        by_id.insert(id.clone(), stats(&samples_of(t, "samples_ns_per_pass")));
        samples.insert(id, t["samples_ns_per_pass"].clone());
    }
    let chunks = whole_numbers(&raw["chunks"]);
    let threads = whole_numbers(&raw["threads"]);
    let fewest = threads.iter().copied().min().unwrap_or(1);
    let most = threads.iter().copied().max().unwrap_or(1);
    if let (Some(a), Some(b)) = (
        Entry::of(&by_id, "cut/memmem"),
        Entry::of(&by_id, "cut/lines"),
    ) {
        comparisons.extend(compare(
            "Q-SC2 rule 7: cut by memmem against the loop over lines",
            &a,
            &b,
        ));
    }
    // The parallel pass of toml_parser finds its slices by probing, not by the whole cut (as
    // JSON Lines finds the next line end): the share of each whole cut is read against the pass
    // that would cut first, that pass plus the cut named.
    let cut_medians =
        ["lines", "memmem"].map(|cut| (cut, by_id.get(&format!("cut/{cut}")).and_then(median)));
    let mut forms = Vec::new();
    for form in ["toml_parser/value-events", "serde_json/jsonl"] {
        let mut per_chunk = Vec::new();
        for &chunk in &chunks {
            let base = by_id
                .get(&format!("{form}/parallel/{chunk}/{fewest}"))
                .and_then(median);
            let mut rows = Vec::new();
            for &count in &threads {
                let id = format!("{form}/parallel/{chunk}/{count}");
                let Some(s) = by_id.get(&id) else { continue };
                let speedup = base.zip(median(s)).map(|(b, m)| b / m);
                let mut row = json!({
                    "threads": count,
                    "ns_per_pass": s,
                    "speedup_over_fewest_threads": speedup,
                    "samples_ns_per_pass": samples.get(&id),
                });
                if form.starts_with("toml_parser") {
                    for (cut, cut_median) in cut_medians {
                        let share = cut_median.zip(median(s)).map(|(c, pass)| c / (pass + c));
                        row[format!("share_of_cut_by_{cut}")] = json!(share);
                    }
                }
                rows.push(row);
            }
            per_chunk.push(json!({ "chunk": chunk, "threads": rows }));
        }
        forms.push(json!({ "form": form, "chunks": per_chunk }));
    }
    // Rule 3, on toml_parser at the most threads. The real speed-up is against the best time on
    // the fewest threads, whatever its slice size; the one against the same slice size on the
    // fewest threads is kept beside it.
    let parallel =
        |c: u64, t: u64| by_id.get(&format!("toml_parser/value-events/parallel/{c}/{t}"));
    let best_fewest = chunks
        .iter()
        .filter_map(|&c| parallel(c, fewest).and_then(median))
        .reduce(f64::min);
    // (slice size, real speed-up, speed-up against the same size, entry at the most threads).
    let at_most: Vec<(u64, f64, f64, Entry)> = chunks
        .iter()
        .filter_map(|&c| {
            let s = parallel(c, most)?;
            let at = median(s)?;
            let same_size = parallel(c, fewest).and_then(median)? / at;
            let entry = Entry {
                label: format!("toml chunk {c}"),
                stats: s.clone(),
            };
            Some((c, best_fewest? / at, same_size, entry))
        })
        .collect();
    // Each slice size against each other, by the noise rule on their times at the most threads
    // (each speed-up is the same best time over one of them: the same order; the rule is read on
    // the times).
    let question = format!("Q-SC2 rule 3: slice sizes at {most} threads");
    let mut beaten = vec![false; at_most.len()];
    for (i, a) in at_most.iter().enumerate() {
        for (j, b) in at_most.iter().enumerate().skip(i + 1) {
            if let Some((c, gap)) = compared(&question, &a.3, &b.3) {
                match gap {
                    Gap::FirstLower => beaten[j] = true,
                    Gap::SecondLower => beaten[i] = true,
                    Gap::InTheNoise | Gap::BelowTheClock => {}
                }
                comparisons.push(c);
            }
        }
    }
    // The sizes no other beats past the noise: at least one when any is measured (the lowest
    // time is beaten by none), in the noise of one another when there are several.
    let unbeaten: Vec<&(u64, f64, f64, Entry)> = at_most
        .iter()
        .zip(&beaten)
        .filter(|(_, beaten)| !**beaten)
        .map(|(x, _)| x)
        .collect();
    // The fallback when it is unbeaten; otherwise the fastest of the unbeaten (the only one when
    // there is one). The noise is not transitive: two sizes in the noise of each other may both
    // beat the fallback.
    let of_the_rule = unbeaten
        .iter()
        .find(|x| x.0 == RULE3_FALLBACK)
        .or_else(|| unbeaten.iter().max_by(|a, b| a.1.total_cmp(&b.1)));
    // The largest speed-up of all the sizes measured: the same among the unbeaten alone, the
    // lowest median being beaten by none.
    let best = at_most.iter().map(|x| x.1).fold(f64::NAN, f64::max);
    let unbeaten: Vec<u64> = unbeaten.iter().map(|x| x.0).collect();
    json!({
        "objects": raw["objects"],
        "bytes": raw["bytes"],
        "blocks": raw["blocks"],
        "cut": {
            "lines": by_id.get("cut/lines"),
            "memmem": by_id.get("cut/memmem"),
            "samples_ns_per_pass": { "lines": samples.get("cut/lines"), "memmem": samples.get("cut/memmem") },
        },
        "forms": forms,
        "rule_3_inputs": {
            "threads": most,
            "rule_reads_threads": RULE_THREADS,
            "fewest_threads": fewest,
            "best_time_on_the_fewest_threads_ns": best_fewest,
            "speedup_per_chunk": at_most.iter().map(|x| json!({
                "chunk": x.0,
                "speedup": x.1,
                "speedup_over_the_same_chunk_on_the_fewest_threads": x.2,
            })).collect::<Vec<_>>(),
            "speedup_is_against": "the best time on the fewest threads, any slice size",
            "best_speedup": best,
            "chunks_beaten_by_no_other_past_the_noise": unbeaten,
            "fallback_when_it_is_one_of_several_unbeaten": RULE3_FALLBACK,
            "chunk_of_the_rule": of_the_rule.map(|x| x.0),
            "speedup_of_the_rule": of_the_rule.map(|x| x.1),
        },
    })
}

/// Q-SC3: each case's peak against the peak of the same file loaded and not read.
fn q_sc3(raw: &Value, kdl_by_size: &Value, generated: &Value, largest: u64) -> Value {
    let baseline = |form: &str| {
        raw["baselines"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|b| b["form"] == form)
            .and_then(|b| median(&b["measured"]["footprint"]))
    };
    let mut cases: Vec<Value> = raw["cases"].as_array().cloned().unwrap_or_default();
    for k in kdl_by_size.as_array().into_iter().flatten() {
        if k["objects"].as_u64() == Some(largest) {
            cases.push(json!({ "case": "kdl/tree", "objects": largest, "measured": k["measured"], "skipped": k["skipped"] }));
        }
    }
    let rows: Vec<Value> = cases
        .iter()
        .map(|c| {
            let case = c["case"].as_str().unwrap_or("");
            let form = form_of(case);
            let file = bytes_of(generated, largest, form);
            let peak = median(&c["measured"]["footprint"]);
            let base = baseline(form);
            let extra = peak.zip(base).map(|(p, b)| p - b);
            json!({
                "case": case,
                "objects": largest,
                "file_bytes": file,
                "skipped_foreseen_past_the_limit": c["skipped"].as_bool().unwrap_or(false),
                "peak_footprint_median": peak,
                "baseline_footprint_median": base,
                "reading_bytes": extra,
                // The memory the reading adds, then with the file text it reads, times the file.
                "reading_over_file": extra.zip(file).map(|(e, f)| e / f),
                "reading_and_file_over_file": extra.zip(file).map(|(e, f)| (e + f) / f),
            })
        })
        .collect();
    json!({
        "measure": "peak memory footprint of the process (time -l), median of the launches; baseline: the same file loaded, not read",
        "cases": rows,
        "forms": FORMS,
    })
}

/// The time per value of each case, and its samples per pass.
fn timings_per_value(raw: &Value) -> BTreeMap<String, (Value, Value)> {
    let mut out = BTreeMap::new();
    for t in raw["timings"].as_array().into_iter().flatten() {
        let values = t["values_per_pass"].as_f64().unwrap_or(1.0);
        let ns = stats(&samples_of(t, "samples_ns_per_pass"));
        out.insert(
            t["id"].as_str().unwrap_or("").to_owned(),
            (scaled(&ns, 1.0 / values), t["samples_ns_per_pass"].clone()),
        );
    }
    out
}

/// Q-SC4: time per value, exactness, the whole file.
fn q_sc4(floats: &Value, write: &Value, comparisons: &mut Vec<Value>) -> Value {
    let per_value = timings_per_value(floats);
    let entry = |id: &str| {
        per_value.get(id).map(|(s, _)| Entry {
            label: id.to_owned(),
            stats: s.clone(),
        })
    };
    for kind in ["f32", "f64"] {
        for set in ["scene", "any-finite"] {
            for (a, b) in RULE4_PAIRS {
                if let (Some(ea), Some(eb)) = (
                    entry(&format!("{kind}/{set}/{a}")),
                    entry(&format!("{kind}/{set}/{b}")),
                ) {
                    comparisons.extend(compare("Q-SC4 rule 4: ns per value", &ea, &eb));
                }
            }
        }
    }
    let mut files = BTreeMap::new();
    let mut rows = Vec::new();
    for t in write["timings"].as_array().into_iter().flatten() {
        let id = t["id"].as_str().unwrap_or("").to_owned();
        let ns = stats(&samples_of(t, "samples_ns_per_pass"));
        let bytes = t["bytes"].as_f64().unwrap_or(f64::NAN);
        rows.push(json!({
            "case": id,
            "bytes": bytes,
            "same_bytes_as_std_debug": t["same_bytes_as_std_debug"],
            "ns_per_pass": ns,
            "mb_per_s": throughput(&ns, bytes),
            "samples_ns_per_pass": t["samples_ns_per_pass"],
        }));
        files.insert(id, ns);
    }
    let file = |name: &str| Entry::of(&files, &format!("toml-file/{name}"));
    for (a, b) in RULE4_PAIRS {
        if let (Some(ea), Some(eb)) = (file(a), file(b)) {
            comparisons.extend(compare("Q-SC4 rule 4: whole TOML file", &ea, &eb));
        }
    }
    json!({
        "values_per_pass": floats["timing_values"],
        "ns_per_value": per_value
            .iter()
            .map(|(id, (s, samples))| json!({ "case": id, "ns_per_value": s, "samples_ns_per_pass": samples }))
            .collect::<Vec<_>>(),
        "exactness": floats["exactness"],
        "exactness_set": floats["exactness_set"],
        "timing_sets": floats["timing_sets"],
        "whole_file": { "objects": write["objects"], "read_back": write["read_back"], "cases": rows },
    })
}

/// Q-SC6: durations per configuration, in ms.
fn q_sc6(raw: &Value, comparisons: &mut Vec<Value>) -> Value {
    let mut by_id: BTreeMap<String, Value> = BTreeMap::new();
    let mut rows = Vec::new();
    for t in raw["timings"].as_array().into_iter().flatten() {
        let ms = scaled(&stats(&samples_of(t, "samples_ns")), 1e-6);
        let id = t["id"].as_str().unwrap_or("").to_owned();
        rows.push(json!({
            "case": id,
            "way": t["way"],
            "files": t["files"],
            "bytes_per_file": t["bytes_per_file"],
            "ms": ms,
            "samples_ns": t["samples_ns"],
        }));
        by_id.insert(id, ms);
    }
    let configs: Vec<(u64, u64)> = raw["timings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| t["way"] == "full")
        .filter_map(|t| Some((t["files"].as_u64()?, t["bytes_per_file"].as_u64()?)))
        .collect();
    for (files, bytes) in configs {
        for (a, b, question) in [
            ("once", "full", "Q-SC6 rule 6: once against full"),
            (
                "once+folder",
                "full+folder",
                "Q-SC6 rule 6: once+folder against full+folder",
            ),
            (
                "full+folder",
                "full",
                "Q-SC6: cost of making the folder durable after full",
            ),
            (
                "once+folder",
                "once",
                "Q-SC6: cost of making the folder durable after once",
            ),
        ] {
            if let (Some(ea), Some(eb)) = (
                Entry::of(&by_id, &format!("{a}/{files}/{bytes}")),
                Entry::of(&by_id, &format!("{b}/{files}/{bytes}")),
            ) {
                comparisons.extend(compare(question, &ea, &eb));
            }
        }
    }
    json!({
        "folder": raw["folder"],
        "folder_sync": raw["folder_sync"],
        "warmup_rounds": raw["warmup_rounds"],
        "after_each_save": raw["after_each_save"],
        "cases": rows,
    })
}

fn find<'a>(list: &'a [Value], key: &str, value: &str) -> Option<&'a Value> {
    list.iter().find(|v| v[key] == value)
}

/// The items of a JSON list, borrowed; none when it is not one.
fn items(list: &Value) -> &[Value] {
    list.as_array().map_or(&[][..], Vec::as_slice)
}

/// The entry `key` of `map`, or null: a part not run leaves its result out, and what it would
/// give reads as nothing.
fn or_null<'a>(map: &'a Map<String, Value>, key: &str) -> &'a Value {
    static NULL: Value = Value::Null;
    map.get(key).unwrap_or(&NULL)
}

/// The numbers each rule reads, next to its budgets.
fn reading_aid(results: &Map<String, Value>, comparisons: &[Value], largest: u64) -> Value {
    let result = |key: &str| or_null(results, key);
    let sc1 = result("q_sc1");
    let at_largest = items(&sc1["sizes"])
        .iter()
        .find(|s| s["objects"].as_u64() == Some(largest))
        .map_or(&[][..], |s| items(&s["cases"]));
    let rate = |build: &str, case: &str| {
        at_largest
            .iter()
            .find(|c| c["build"] == build && c["case"] == case)
            .map(|c| c["mb_per_s"]["median"].clone())
    };
    let sc3 = items(&result("q_sc3")["cases"]);
    let memory = |case: &str| {
        find(sc3, "case", case).map(|c| {
            json!({
                "reading_over_file": c["reading_over_file"],
                "reading_and_file_over_file": c["reading_and_file_over_file"],
            })
        })
    };
    let verdicts = |question: &str| -> Vec<Value> {
        comparisons
            .iter()
            .filter(|c| {
                c["question"]
                    .as_str()
                    .is_some_and(|q| q.starts_with(question))
            })
            .cloned()
            .collect()
    };
    // The comparisons of `question` made at the largest size.
    let at_largest_size = format!("@{largest}");
    let verdicts_at_largest = |question: &str| -> Vec<Value> {
        verdicts(question)
            .into_iter()
            .filter(|c| {
                c["a"]
                    .as_str()
                    .is_some_and(|a| a.ends_with(&at_largest_size))
            })
            .collect()
    };
    let sc2 = result("q_sc2");
    let most = sc2["rule_3_inputs"]["threads"]
        .as_u64()
        .unwrap_or(RULE_THREADS);
    let best_parallel = |form: &str| -> Option<f64> {
        sc2["forms"]
            .as_array()?
            .iter()
            .find(|f| f["form"] == form)?["chunks"]
            .as_array()?
            .iter()
            .flat_map(|c| items(&c["threads"]))
            .filter(|t| t["threads"].as_u64() == Some(most))
            .filter_map(|t| median(&t["ns_per_pass"]))
            .reduce(f64::min)
    };
    let toml_best = best_parallel("toml_parser/value-events");
    // The demand's pass cuts, then reads: the best probing pass plus the whole cut by memmem.
    let cut_by_memmem = median(&sc2["cut"]["memmem"]);
    let sc6 = items(&result("q_sc6")["cases"]);
    let rule6_config = format!("/{RULE6_FILES}/{RULE6_BYTES}");
    let full_16 = find(sc6, "case", &format!("full{rule6_config}")).map(|c| c["ms"].clone());
    let sc5 = result("q_sc5");
    let layouts = items(&sc5["layouts"]);
    let fewest = layouts
        .iter()
        .min_by_key(|l| l["in_conflict"].as_u64().unwrap_or(u64::MAX));
    let overlapping: Vec<Value> = fewest
        .map(|f| {
            let high = f["share_in_conflict_95"][1].as_f64().unwrap_or(0.0);
            layouts
                .iter()
                .filter(|l| l["share_in_conflict_95"][0].as_f64().unwrap_or(1.0) <= high)
                .map(|l| l["layout"].clone())
                .collect()
        })
        .unwrap_or_default();
    let exactness: Vec<Value> = result("q_sc4")["exactness"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| json!({ "formatter": e["formatter"], "type": e["type"], "not_read_back": e["not_read_back"] }))
        .collect();
    json!({
        "note": "the numbers each rule of the demand reads, next to its budgets; the design applies the rule",
        "rule_1": {
            "thresholds_mb_per_s": [RULE1_SLOW_MB_S, RULE1_FAST_MB_S],
            "memory_factor": RULE1_MEMORY_FACTOR,
            "objects": largest,
            "value_events_mb_per_s": {
                "base_whole": rate("base", "toml_parser/value-events/whole"),
                "base_blocks": rate("base", "toml_parser/value-events/blocks"),
                "simd_whole": rate("simd", "toml_parser/value-events/whole"),
                "simd_blocks": rate("simd", "toml_parser/value-events/blocks"),
            },
            "value_events_memory": {
                "whole": memory("toml_parser/value-events/whole"),
                "blocks": memory("toml_parser/value-events/blocks"),
            },
        },
        "rule_2": {
            "seconds_on_8_threads": RULE2_SECONDS,
            "jsonl_against_best_toml_one_thread": verdicts_at_largest("Q-SC1 rule 2"),
            "threads_measured": most,
            "parallel_pass": "slices found by probing, no whole cut, in both forms; the whole cut timed alone in cut/*",
            "toml_best_seconds_on_most_threads": toml_best.map(|ns| ns * 1e-9),
            "toml_best_plus_cut_by_memmem_seconds": toml_best.zip(cut_by_memmem).map(|(pass, cut)| (pass + cut) * 1e-9),
            "jsonl_best_seconds_on_most_threads": best_parallel("serde_json/jsonl").map(|ns| ns * 1e-9),
        },
        "rule_3": sc2["rule_3_inputs"],
        "rule_4": {
            "exactness": exactness,
            "verdicts": verdicts("Q-SC4 rule 4"),
        },
        "rule_5": {
            "fewest_in_conflict": fewest.map(|f| f["layout"].clone()),
            "layouts_whose_interval_reaches_it": overlapping,
            "neighbouring_fields_share_in_conflict": sc5["neighbouring_fields"]["share_in_conflict"],
            "neighbouring_fields_limit_past": RULE5_HALF,
        },
        "rule_6": {
            "threshold_ms": RULE6_MS,
            "full_16_files_of_1_mib_ms": full_16,
            "files": RULE6_FILES,
            "bytes_per_file": RULE6_BYTES,
            "once_against_full": verdicts("Q-SC6 rule 6")
                .into_iter()
                .filter(|c| c["a"].as_str().is_some_and(|a| a.ends_with(&rule6_config)))
                .collect::<Vec<_>>(),
        },
        "rule_7": {
            "simd_against_base": verdicts_at_largest("Q-SC1 rule 7"),
            "cut_memmem_against_lines": verdicts("Q-SC2 rule 7"),
            "cut_share": "q_sc2.forms[toml_parser/value-events].chunks[].threads[].share_of_cut_by_*",
        },
    })
}

/// Every summary, from the raw outputs of the parts.
pub fn summarise(raw: &Map<String, Value>, generated: &Value, largest: u64) -> Value {
    let mut comparisons = Vec::new();
    let mut results = Map::new();
    if let Some(r) = raw.get("q_sc1_raw") {
        results.insert("q_sc1".into(), q_sc1(r, generated, &mut comparisons));
    }
    if let Some(r) = raw.get("q_sc2_raw") {
        results.insert("q_sc2".into(), q_sc2(r, &mut comparisons));
    }
    let kdl_by_size = or_null(raw, "kdl_by_size");
    if let Some(r) = raw.get("q_sc3_raw") {
        results.insert("q_sc3".into(), q_sc3(r, kdl_by_size, generated, largest));
    }
    if !kdl_by_size.is_null() {
        results.insert("kdl_by_size".into(), kdl_by_size.clone());
    }
    if raw.contains_key("q_sc4_floats_raw") || raw.contains_key("q_sc4_write_raw") {
        let floats = or_null(raw, "q_sc4_floats_raw");
        let write = or_null(raw, "q_sc4_write_raw");
        results.insert("q_sc4".into(), q_sc4(floats, write, &mut comparisons));
    }
    if let Some(r) = raw.get("q_sc5") {
        results.insert("q_sc5".into(), r.clone());
    }
    if let Some(r) = raw.get("q_sc6_raw") {
        results.insert("q_sc6".into(), q_sc6(r, &mut comparisons));
    }
    if !generated.is_null() {
        results.insert(
            "q_sc7".into(),
            json!({
                "bytes_per_form": generated["sizes"].as_array().into_iter().flatten().map(|s| json!({ "objects": s["objects"], "bytes": s["bytes"] })).collect::<Vec<_>>(),
                "compressed": "not measured: no zstd at level 3 in safe Rust without a new licence (README.md, « Candidates », paragraph « Compression (Q-SC7) »)",
            }),
        );
    }
    let aid = reading_aid(&results, &comparisons, largest);
    results.insert("comparisons".into(), json!(comparisons));
    results.insert("reading_aid".into(), aid);
    Value::Object(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantiles_of_one_an_even_count_and_twenty_one() {
        assert_eq!(quantile(&[5.0], 0.5), 5.0);
        let even = [1.0, 2.0, 3.0, 4.0];
        assert_eq!(quantile(&even, 0.5), 2.5);
        assert_eq!(quantile(&even, 0.25), 1.75);
        let twenty_one: Vec<f64> = (0..21).map(f64::from).collect();
        assert_eq!(quantile(&twenty_one, 0.95), 19.0);
        assert!(quantile(&[], 0.5).is_nan());
    }

    #[test]
    fn the_noise_rule_is_twice_the_larger_interquartile_range() {
        let entry = |m: f64, iqr: f64| Entry {
            label: format!("{m}"),
            stats: json!({ "median": m, "iqr": iqr }),
        };
        let verdict = |a: &Entry, b: &Entry| compare("q", a, b).map(|c| c["verdict"].clone());
        assert_eq!(
            verdict(&entry(10.0, 1.0), &entry(12.0, 0.5)),
            Some(json!("in the noise"))
        );
        assert_eq!(
            verdict(&entry(10.0, 1.0), &entry(12.5, 0.5)),
            Some(json!("a faster"))
        );
        assert_eq!(
            verdict(&entry(12.5, 0.5), &entry(10.0, 1.0)),
            Some(json!("b faster"))
        );
    }

    #[test]
    fn a_throughput_inverts_the_quartiles() {
        let s = json!({ "median": 1e9, "q1": 0.5e9, "q3": 2e9 });
        let t = throughput(&s, 100e6);
        assert_eq!(t["median"], json!(100.0));
        assert_eq!(t["q1"], json!(50.0));
        assert_eq!(t["q3"], json!(200.0));
    }

    #[test]
    fn a_part_measured_alone_is_summarised() {
        let largest = 1000;
        let empty = summarise(&Map::new(), &Value::Null, largest);
        assert!(empty["reading_aid"].is_object());
        let mut raw = Map::new();
        raw.insert(
            "q_sc4_floats_raw".into(),
            json!({ "timing_values": 10, "timings": [], "exactness": [] }),
        );
        let floats = summarise(&raw, &Value::Null, largest);
        assert!(floats["q_sc4"].is_object());
        assert!(floats["reading_aid"]["rule_4"].is_object());
    }

    #[test]
    fn rule_3_reads_the_speedup_against_the_best_single_thread_time() {
        let timing = |chunk: u64, threads: u64, ns: f64| json!({ "id": format!("toml_parser/value-events/parallel/{chunk}/{threads}"), "samples_ns_per_pass": [ns, ns, ns] });
        let raw = json!({
            "chunks": [1, 2],
            "threads": [1, 8],
            "timings": [timing(1, 1, 200.0), timing(1, 8, 50.0), timing(2, 1, 100.0), timing(2, 8, 40.0)],
        });
        let out = q_sc2(&raw, &mut Vec::new());
        let speedups = &out["rule_3_inputs"]["speedup_per_chunk"];
        // Against the best on one thread (100), not against its own size's (200 for chunk 1).
        assert_eq!(speedups[0]["speedup"], json!(2.0));
        assert_eq!(
            speedups[0]["speedup_over_the_same_chunk_on_the_fewest_threads"],
            json!(4.0)
        );
        assert_eq!(speedups[1]["speedup"], json!(2.5));
        // Chunk 2 (40 ns) beats chunk 1 (50 ns) past the noise, neither spread: the rule's.
        assert_eq!(
            out["rule_3_inputs"]["chunks_beaten_by_no_other_past_the_noise"],
            json!([2])
        );
        assert_eq!(out["rule_3_inputs"]["chunk_of_the_rule"], json!(2));
    }

    /// Q-SC2's raw output for three slice sizes, 64 KiB, 256 KiB and 1 MiB (the fallback): the
    /// same samples on one thread, `at_8` on 8 threads.
    fn three_sizes(at_8: [[f64; 5]; 3]) -> Value {
        let timing = |chunk: u64, threads: u64, samples: [f64; 5]| json!({ "id": format!("toml_parser/value-events/parallel/{chunk}/{threads}"), "samples_ns_per_pass": samples });
        let chunks = [65_536, 262_144, RULE3_FALLBACK];
        let mut timings = Vec::new();
        for (chunk, samples) in chunks.into_iter().zip(at_8) {
            timings.push(timing(chunk, 1, [200.0; 5]));
            timings.push(timing(chunk, 8, samples));
        }
        json!({ "chunks": chunks, "threads": [1, 8], "timings": timings })
    }

    #[test]
    fn rule_3_takes_the_fallback_when_it_is_one_of_several_unbeaten() {
        // At 8 threads: 64 KiB (median 100, IQR 1) and 1 MiB (median 101, IQR 1) in the
        // noise of each other (1 against 2); 256 KiB (median 120, IQR 1) beaten by both.
        let raw = three_sizes([
            [99.0, 99.5, 100.0, 100.5, 101.0],
            [119.0, 119.5, 120.0, 120.5, 121.0],
            [100.0, 100.5, 101.0, 101.5, 102.0],
        ]);
        let mut comparisons = Vec::new();
        let out = q_sc2(&raw, &mut comparisons);
        assert_eq!(comparisons.len(), 3);
        assert_eq!(
            out["rule_3_inputs"]["chunks_beaten_by_no_other_past_the_noise"],
            json!([65_536, RULE3_FALLBACK])
        );
        assert_eq!(
            out["rule_3_inputs"]["chunk_of_the_rule"],
            json!(RULE3_FALLBACK)
        );
        // The best speed-up is that of all the sizes, 64 KiB's (200 over 100); the rule's is
        // the fallback's (200 over 101).
        assert_eq!(out["rule_3_inputs"]["best_speedup"], json!(2.0));
        assert_eq!(
            out["rule_3_inputs"]["speedup_of_the_rule"],
            json!(200.0 / 101.0)
        );
    }

    #[test]
    fn rule_3_takes_the_fastest_unbeaten_when_both_beat_the_fallback() {
        // The noise is not transitive. At 8 threads: 64 KiB (median 100, IQR 1) and 256 KiB
        // (median 103, IQR 5) in the noise of each other (3 against 10); 1 MiB (median 115,
        // IQR 1) beaten by both (15 against 2, 12 against 10). The fallback is beaten: the
        // fastest of the unbeaten, 64 KiB.
        let raw = three_sizes([
            [99.0, 99.5, 100.0, 100.5, 101.0],
            [100.0, 100.5, 103.0, 105.5, 106.0],
            [114.0, 114.5, 115.0, 115.5, 116.0],
        ]);
        let mut comparisons = Vec::new();
        let out = q_sc2(&raw, &mut comparisons);
        let verdicts: Vec<&str> = comparisons
            .iter()
            .filter_map(|c| c["verdict"].as_str())
            .collect();
        assert_eq!(verdicts, ["in the noise", "a faster", "a faster"]);
        assert_eq!(
            out["rule_3_inputs"]["chunks_beaten_by_no_other_past_the_noise"],
            json!([65_536, 262_144])
        );
        assert_eq!(out["rule_3_inputs"]["chunk_of_the_rule"], json!(65_536));
        // 64 KiB's speed-up: 200 on one thread over 100 on 8.
        assert_eq!(out["rule_3_inputs"]["speedup_of_the_rule"], json!(2.0));
    }

    #[test]
    fn the_runs_of_the_reading_merge_by_build_case_and_size() {
        let run = |build: &str, samples: Value| {
            json!({ "build": build, "result": { "sizes": [{ "objects": 10, "timings": [
                { "id": "toml_parser/direct/whole", "passes_per_sample": 1, "samples_ns_per_pass": samples }
            ]}]}})
        };
        let raw = json!({ "runs": [run("base", json!([1.0, 3.0])), run("base", json!([2.0])), run("simd", json!([1.0]))] });
        let generated = json!({ "sizes": [{ "objects": 10, "bytes": { "toml": 1000 } }] });
        let mut comparisons = Vec::new();
        let out = q_sc1(&raw, &generated, &mut comparisons);
        let cases = &out["sizes"][0]["cases"];
        assert_eq!(cases[0]["build"], "base");
        assert_eq!(cases[0]["samples_ns_per_pass"], json!([1.0, 3.0, 2.0]));
        assert_eq!(cases[0]["ns_per_pass"]["median"], json!(2.0));
        assert_eq!(comparisons.len(), 1);
        assert_eq!(
            comparisons[0]["question"],
            "Q-SC1 rule 7: simd against base"
        );
    }
}
