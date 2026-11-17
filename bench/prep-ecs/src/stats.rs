//! The statistics of the bench: the samples of every launch of a case put together, their
//! median and quartiles, and, for each question of the demand, the figures its rule reads.
//! The bench computes what each rule compares and says where a gap is in the noise; it does
//! not write the design's answer: the measuring agent reads it with the figures, the design
//! applies it.

use serde_json::{Map, Value, json};

/// The `q` quantile of sorted values, interpolated between the two nearest ranks.
pub fn quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let at = q * (sorted.len() - 1) as f64;
    // Whole numbers already, between 0 and the last rank (`q` is in [0, 1]).
    let (low, high) = (at.floor() as usize, at.ceil() as usize);
    sorted[low] + (sorted[high] - sorted[low]) * (at - at.floor())
}

/// Median, quartiles and interquartile range of `samples`.
pub fn summary(samples: &[f64]) -> Value {
    let mut sorted: Vec<f64> = samples.iter().copied().filter(|x| x.is_finite()).collect();
    sorted.sort_by(f64::total_cmp);
    let (q1, median, q3) = (
        quantile(&sorted, 0.25),
        quantile(&sorted, 0.5),
        quantile(&sorted, 0.75),
    );
    json!({ "median": median, "q1": q1, "q3": q3, "iqr": q3 - q1, "samples": sorted.len() })
}

/// The noise rule of the demand: a gap read only past twice the larger interquartile range.
pub fn verdict(a: (f64, f64), b: (f64, f64)) -> &'static str {
    let noise = 2.0 * a.1.max(b.1);
    if (a.0 - b.0).abs() <= noise {
        "in the noise"
    } else if a.0 < b.0 {
        "a faster"
    } else {
        "b faster"
    }
}

/// Adds the cases of a launch to `merged`, by id: the samples of each metric appended, the
/// passes per sample kept per launch. A case that failed its check stops the merge.
pub fn merge(merged: &mut Vec<Value>, launch: &Value) -> Result<(), String> {
    for case in launch["cases"].as_array().ok_or("a launch has no cases")? {
        if !case["check_failed"].is_null() {
            return Err(format!("{}: {}", case["id"], case["check_failed"]));
        }
        match merged.iter_mut().find(|m| m["id"] == case["id"]) {
            None => {
                let mut first = case.clone();
                first["passes_per_sample"] = json!([case["passes_per_sample"]]);
                first["facts_by_launch"] = json!([case["facts"]]);
                merged.push(first);
            }
            Some(m) => {
                let (Some(mine), Some(theirs)) =
                    (m["metrics"].as_array_mut(), case["metrics"].as_array())
                else {
                    return Err(format!("{}: no metrics", case["id"]));
                };
                if mine.len() != theirs.len() {
                    return Err(format!("{}: two launches differ", case["id"]));
                }
                for (a, b) in mine.iter_mut().zip(theirs) {
                    let more = b["samples_ns_per_unit"]
                        .as_array()
                        .ok_or("no samples")?
                        .clone();
                    a["samples_ns_per_unit"]
                        .as_array_mut()
                        .ok_or("no samples")?
                        .extend(more);
                }
                for key in ["passes_per_sample", "facts_by_launch"] {
                    let value = if key == "facts_by_launch" {
                        &case["facts"]
                    } else {
                        &case[key]
                    };
                    m[key]
                        .as_array_mut()
                        .ok_or("a merged case lacks a list")?
                        .push(value.clone());
                }
            }
        }
    }
    Ok(())
}

/// The statistics of every metric of every case.
pub fn summarise(cases: &mut [Value]) {
    for case in cases {
        for metric in case["metrics"].as_array_mut().into_iter().flatten() {
            let samples: Vec<f64> = metric["samples_ns_per_unit"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_f64)
                .collect();
            metric["ns_per_unit"] = summary(&samples);
        }
    }
}

/// The cases, indexed for the questions.
pub struct Cases<'a>(pub &'a [Value]);

/// One case's statistic.
#[derive(Clone, Copy, Debug)]
pub struct Stat {
    pub median: f64,
    pub iqr: f64,
}

impl Stat {
    fn json(self) -> Value {
        json!({ "median": self.median, "iqr": self.iqr })
    }
}

impl<'a> Cases<'a> {
    /// The cases of part `part`, load `op`, at `n` (any when `None`).
    fn of(&self, part: &str, op: &str, n: Option<u64>) -> impl Iterator<Item = &'a Value> + '_ {
        let (part, op) = (part.to_owned(), op.to_owned());
        self.0.iter().filter(move |c| {
            c["part"] == part.as_str() && c["op"] == op.as_str() && n.is_none_or(|n| c["n"] == n)
        })
    }

    /// The sizes of a load, in order.
    fn sizes(&self, part: &str, op: &str) -> Vec<u64> {
        let mut sizes: Vec<u64> = self
            .of(part, op, None)
            .filter_map(|c| c["n"].as_u64())
            .collect();
        sizes.sort_unstable();
        sizes.dedup();
        sizes
    }
}

/// The statistic of metric `metric` of `case`.
pub fn stat(case: &Value, metric: &str) -> Option<Stat> {
    let m = case["metrics"]
        .as_array()?
        .iter()
        .find(|m| m["name"] == metric)?;
    Some(Stat {
        median: m["ns_per_unit"]["median"].as_f64()?,
        iqr: m["ns_per_unit"]["iqr"].as_f64()?,
    })
}

/// The fastest of `cases` on `metric`: its form and its statistic.
fn best<'a>(cases: impl Iterator<Item = &'a Value>, metric: &str) -> Option<(String, Stat)> {
    cases
        .filter_map(|c| {
            Some((
                format!("{}/{}", c["candidate"].as_str()?, c["form"].as_str()?),
                stat(c, metric)?,
            ))
        })
        .min_by(|a, b| a.1.median.total_cmp(&b.1.median))
}

fn library(c: &&Value) -> bool {
    c["candidate"] == "bevy_ecs" || c["candidate"] == "hecs"
}

/// Q-ECS1: the witness T1 against the best of `bevy_ecs` and `hecs`, load by load and size by
/// size (A7 thread count by thread count): hot loads within 10 %, structural changes within 25 %
/// (the second threshold is the architect's reading, to be confirmed by the maintainer).
fn q_ecs1(c: &Cases) -> Value {
    let mut rows = Vec::new();
    let loads: [(&str, &str, f64, bool); 7] = [
        ("A1", "pass", 0.10, true),
        ("A2", "pass", 0.10, true),
        ("A3", "pass", 0.10, true),
        ("A7", "pass", 0.10, true),
        ("A4", "pass", 0.25, false),
        ("A5", "create", 0.25, false),
        ("A5", "destroy", 0.25, false),
    ];
    for (op, metric, margin, hot) in loads {
        for n in c.sizes("A", op) {
            let mut threads: Vec<u64> = c
                .of("A", op, Some(n))
                .filter_map(|x| x["config"]["threads"].as_u64())
                .collect();
            threads.sort_unstable();
            threads.dedup();
            let thread_sets: Vec<Option<u64>> = if threads.is_empty() {
                vec![None]
            } else {
                threads.into_iter().map(Some).collect()
            };
            for k in thread_sets {
                let same = |x: &&Value| k.is_none_or(|k| x["config"]["threads"] == k);
                let t1 = best(
                    c.of("A", op, Some(n))
                        .filter(same)
                        .filter(|x| x["candidate"] == "t1"),
                    metric,
                );
                let lib = best(c.of("A", op, Some(n)).filter(same).filter(library), metric);
                let (Some((tf, ts)), Some((lf, ls))) = (t1, lib) else {
                    continue;
                };
                let ratio = ts.median / ls.median;
                rows.push(json!({
                    "op": op, "metric": metric, "n": n, "threads": k,
                    "hot": hot,
                    "t1_best": { "form": tf, "stat": ts.json() },
                    "library_best": { "form": lf, "stat": ls.json() },
                    "t1_over_library": ratio,
                    "margin": margin,
                    "within_margin": ratio <= 1.0 + margin,
                    "noise": verdict((ts.median, ts.iqr), (ls.median, ls.iqr)),
                    "every_form": c.of("A", op, Some(n)).filter(same).filter_map(|x| Some(json!({ "case": x["id"], "stat": stat(x, metric)?.json() }))).collect::<Vec<_>>(),
                }));
            }
        }
    }
    json!({
        "rule": "capacity first (design §10); then T1 is kept if within 10 % of the best library on every hot operation (A1, A2, A3, A7; DEC-114); the architect's reading, to be confirmed: within 25 % on the structural changes (A4, A5); before a switch, the witness is optimised and measured once more",
        "rows": rows,
    })
}

/// Q-ECS2: the median of each load of B1 at each chunk size, and the smallest fraction whose
/// A1 and A2 are within 5 % of the best while A4 is within 10 % of its best.
fn q_ecs2(c: &Cases, fractions: &[(String, Option<f64>)]) -> Value {
    let mut table = Map::new();
    let mut by_load: Map<String, Value> = Map::new();
    for op in ["A1", "A2", "A3", "A4"] {
        let mut row = Map::new();
        for case in c.of("B1", op, None).filter(|x| x["candidate"] == "t1") {
            let Some(label) = case["config"]["chunk"].as_str() else {
                continue;
            };
            if let Some(s) = stat(case, "pass") {
                row.insert(label.to_owned(), s.json());
            }
        }
        by_load.insert(op.to_owned(), Value::Object(row));
    }
    let median = |op: &str, label: &str| by_load[op][label]["median"].as_f64();
    let best_of = |op: &str| {
        fractions
            .iter()
            .filter(|f| f.1.is_some())
            .filter_map(|(l, _)| median(op, l))
            .fold(f64::INFINITY, f64::min)
    };
    let (b1, b2, b4) = (best_of("A1"), best_of("A2"), best_of("A4"));
    let mut chosen = Value::Null;
    let mut ordered: Vec<&(String, Option<f64>)> =
        fractions.iter().filter(|f| f.1.is_some()).collect();
    ordered.sort_by(|a, b| a.1.unwrap_or(f64::MAX).total_cmp(&b.1.unwrap_or(f64::MAX)));
    for (label, fraction) in ordered {
        let ok = |op: &str, best: f64, margin: f64| {
            median(op, label).is_some_and(|m| m <= best * (1.0 + margin))
        };
        if ok("A1", b1, 0.05) && ok("A2", b2, 0.05) && ok("A4", b4, 0.10) {
            chosen = json!({ "label": label, "fraction": fraction });
            break;
        }
    }
    table.insert("by_load".into(), Value::Object(by_load));
    table.insert("rule".into(), json!("the smallest fraction whose A1 and A2 are within 5 % of the best time, if A4 there is not more than 10 % above the best; best taken among the fractions (the column without chunks is shown, not chosen)"));
    table.insert("smallest_fraction_meeting_the_rule".into(), chosen);
    Value::Object(table)
}

/// Q-ECS3: B2, per fraction of rows really changed: the writer, the reader and their sum of each
/// form, and the ratios the rule reads.
fn q_ecs3(c: &Cases) -> Value {
    let mut rows = Vec::new();
    let mut fractions: Vec<f64> = c
        .of("B2", "B2", None)
        .filter_map(|x| x["config"]["fraction_really_changed"].as_f64())
        .collect();
    fractions.sort_by(f64::total_cmp);
    fractions.dedup();
    for f in fractions {
        let get = |writing: &str, metric: &str| {
            c.of("B2", "B2", None)
                .find(|x| {
                    x["config"]["writing"] == writing
                        && x["config"]["fraction_really_changed"].as_f64() == Some(f)
                })
                .and_then(|x| stat(x, metric))
        };
        let mut forms = Map::new();
        for w in [
            "unmarked",
            "raw-slice",
            "tracked-slice",
            "rows",
            "enabled-runs",
            "pose-unmarked",
            "pose-raw-slice",
            "pose-tracked-slice",
        ] {
            forms.insert(
                w.into(),
                json!({
                    "writer": get(w, "writer").map(Stat::json),
                    "reader": get(w, "reader").map(Stat::json),
                    "writer+reader": get(w, "writer+reader").map(Stat::json),
                }),
            );
        }
        let ratio = |a: Option<Stat>, b: Option<Stat>| match (a, b) {
            (Some(a), Some(b)) => {
                json!({ "ratio": a.median / b.median, "noise": verdict((a.median, a.iqr), (b.median, b.iqr)) })
            }
            _ => Value::Null,
        };
        rows.push(json!({
            "fraction_really_changed": f,
            "forms": forms,
            "tracked_writer_over_raw_writer": ratio(get("tracked-slice", "writer"), get("raw-slice", "writer")),
            "tracked_sum_over_raw_sum": ratio(get("tracked-slice", "writer+reader"), get("raw-slice", "writer+reader")),
            "rows_writer_over_unmarked_writer": ratio(get("rows", "writer"), get("unmarked", "writer")),
            "enabled_runs_writer_over_tracked_writer": ratio(get("enabled-runs", "writer"), get("tracked-slice", "writer")),
            "pose_tracked_writer_over_pose_raw_writer": ratio(get("pose-tracked-slice", "writer"), get("pose-raw-slice", "writer")),
            "tracked_minus_raw_writer_ns_per_row": match (get("tracked-slice", "writer"), get("raw-slice", "writer")) {
                (Some(a), Some(b)) => json!(a.median - b.median),
                _ => Value::Null,
            },
        }));
    }
    json!({
        "rule": "(1) the tracked slice is the default if its writer costs at most 10 % more than the raw slice, or if writer + reader is smaller than the raw slice's at 1 % and at 10 %; (2) marking by row is the default if row by row costs at most 10 % more than unmarked; (3) published: at 100 %, what the tracked slice costs more than the raw slice",
        "rows": rows,
    })
}

/// Q-ECS4: A6, the reader of T1 at 0 % (per pass, for the world's entities) and at 1 % against
/// `bevy_ecs` with its summary tick.
fn q_ecs4(c: &Cases) -> Value {
    let mut rows = Vec::new();
    for case in c.of("A", "A6", None) {
        let (Some(s), Some(n)) = (stat(case, "reader"), case["n"].as_f64()) else {
            continue;
        };
        rows.push(json!({
            "case": case["id"],
            "fraction_written": case["config"]["fraction_written"],
            "ns_per_entity": s.json(),
            "ns_per_pass": s.median * n,
            "iqr_ns_per_pass": s.iqr * n,
        }));
    }
    let pick = |candidate: &str, form: &str, f: f64| {
        c.of("A", "A6", None)
            .find(|x| {
                x["candidate"] == candidate
                    && x["form"].as_str().is_some_and(|s| s.starts_with(form))
                    && x["config"]["fraction_written"].as_f64() == Some(f)
            })
            .and_then(|x| Some((stat(x, "reader")?, x["n"].as_f64()?)))
    };
    let at_zero = pick("t1", "versions", 0.0).map(|(s, n)| s.median * n);
    let at_one = match (
        pick("t1", "versions", 0.01),
        pick("bevy_ecs", "summary-tick", 0.01),
    ) {
        (Some((a, _)), Some((b, _))) => {
            json!({ "t1_over_bevy_summary_tick": a.median / b.median, "noise": verdict((a.median, a.iqr), (b.median, b.iqr)) })
        }
        _ => Value::Null,
    };
    json!({
        "rule": "at 0 % of rows changed, the reader of T1 costs less than 1 µs for 1 000 000 entities; at 1 %, at least as fast as bevy_ecs with its summary tick",
        "t1_reader_ns_per_pass_at_0": at_zero,
        "t1_reader_under_1_us_at_0": at_zero.map(|ns| ns < 1000.0),
        "at_1_percent": at_one,
        "rows": rows,
    })
}

/// Q-ECS5 and Q-ECS6: E, efficiency of each spread and least batch at each chunk size.
fn q_ecs5_6(c: &Cases) -> Value {
    let mut by_chunk = Vec::new();
    let mut labels: Vec<String> = c
        .of("E", "A1", None)
        .filter_map(|x| {
            x["config"]["chunk"]
                .as_str()
                .map(|s| s.trim_start_matches("1-thread@").to_owned())
        })
        .collect();
    labels.sort();
    labels.dedup();
    for label in labels {
        let base = c
            .of("E", "A1", None)
            .find(|x| {
                x["candidate"] == "t1"
                    && x["config"]["chunk"].as_str() == Some(&format!("1-thread@{label}"))
            })
            .and_then(|x| stat(x, "pass"));
        let Some(base) = base else { continue };
        let mut spreads = Map::new();
        for spread in [
            "contiguous",
            "interleaved",
            "contiguous-borrows-only",
            "contiguous-claims-only",
        ] {
            let mut list = Vec::new();
            for x in c
                .of("E", "A1", None)
                .filter(|x| x["candidate"] == "t1b" && x["config"]["chunk"] == label.as_str())
            {
                let (spread_of, probe) = (
                    x["config"]["spread"].as_str().unwrap_or(""),
                    x["config"]["probe"].as_str().unwrap_or(""),
                );
                let name = if probe == "loop" {
                    spread_of.to_owned()
                } else {
                    format!("{spread_of}-{probe}")
                };
                if name != spread {
                    continue;
                }
                let (Some(s), Some(m), Some(k)) = (
                    stat(x, "pass"),
                    x["config"]["least_chunks_per_batch"].as_u64(),
                    x["config"]["threads"].as_f64(),
                ) else {
                    continue;
                };
                list.push(json!({ "least_chunks_per_batch": m, "stat": s.json(), "speedup": base.median / s.median, "efficiency": base.median / s.median / k }));
            }
            list.sort_by_key(|v| v["least_chunks_per_batch"].as_u64());
            spreads.insert(spread.into(), json!(list));
        }
        let contiguous = spreads["contiguous"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let largest = contiguous.last().and_then(|v| v["efficiency"].as_f64());
        let q5 = largest.and_then(|top| {
            contiguous
                .iter()
                .find(|v| v["efficiency"].as_f64().is_some_and(|e| e >= 0.9 * top))
                .map(|v| v["least_chunks_per_batch"].clone())
        });
        let q6: Vec<Value> = contiguous
            .iter()
            .filter_map(|cv| {
                let m = cv["least_chunks_per_batch"].as_u64()?;
                let iv = spreads["interleaved"]
                    .as_array()?
                    .iter()
                    .find(|v| v["least_chunks_per_batch"] == m)?;
                let (a, b) = (
                    (cv["stat"]["median"].as_f64()?, cv["stat"]["iqr"].as_f64()?),
                    (iv["stat"]["median"].as_f64()?, iv["stat"]["iqr"].as_f64()?),
                );
                Some(json!({
                    "least_chunks_per_batch": m,
                    "interleaved_over_contiguous": b.0 / a.0,
                    "interleaved_faster_by_5_percent": b.0 <= 0.95 * a.0,
                    "noise": verdict(a, b),
                }))
            })
            .collect();
        let q10: Vec<Value> = contiguous
            .iter()
            .filter_map(|cv| {
                let m = cv["least_chunks_per_batch"].as_u64()?;
                let at = |key: &str| -> Option<f64> {
                    spreads[key].as_array()?.iter().find(|v| v["least_chunks_per_batch"] == m)?["stat"]["median"].as_f64()
                };
                let (borrows, claims, whole) = (at("contiguous-borrows-only")?, at("contiguous-claims-only")?, cv["stat"]["median"].as_f64()?);
                Some(json!({
                    "least_chunks_per_batch": m,
                    "borrows_net_of_claims_over_loop_net_of_claims": (borrows - claims) / (whole - claims),
                    "borrows_only_over_loop": borrows / whole,
                }))
            })
            .collect();
        by_chunk.push(json!({
            "chunk": label,
            "one_thread": base.json(),
            "spreads": spreads,
            "q_ecs5_smallest_least_batch_at_90_percent_of_the_largest": q5,
            "q_ecs6_by_least_batch": q6,
            "q_ecs10_borrows": q10,
        }));
    }
    json!({
        "rule_q_ecs5": "information for ordonnanceur.md: the smallest least batch that reaches 90 % of the efficiency of the largest, at each chunk size (contiguous ranges, the scheduler's split)",
        "rule_q_ecs6": "information for ordonnanceur.md: contiguous ranges unless interleaving is faster by 5 % out of the noise",
        "by_chunk": by_chunk,
    })
}

/// Q-ECS7: C, one column against three at each size, and double against single precision.
fn q_ecs7(c: &Cases) -> Value {
    let mut rows = Vec::new();
    for op in ["C1", "C2", "C3"] {
        for n in c.sizes("C", op) {
            let get = |form: &str| {
                c.of("C", op, Some(n))
                    .find(|x| x["form"] == form)
                    .and_then(|x| stat(x, "pass"))
            };
            let (one, three, single) = (
                get("dvec3-one-column"),
                get("f64-three-columns"),
                get("vec3-f32"),
            );
            if let (Some(o), Some(t)) = (one, three) {
                rows.push(json!({
                    "op": op, "n": n,
                    "one_column": o.json(), "three_columns": t.json(), "f32": single.map(Stat::json),
                    "three_columns_speedup": o.median / t.median,
                    "three_columns_at_least_1_3_times_faster": o.median >= 1.3 * t.median,
                    "noise": verdict((o.median, o.iqr), (t.median, t.iqr)),
                    "f64_one_column_over_f32": single.map(|s| o.median / s.median),
                }));
            }
        }
    }
    json!({
        "rule": "one column ([f64; 3] per row) unless three columns are at least 1.3 times faster on two of the three loops at 1 048 576; the cost of f64 over f32 published without threshold",
        "rows": rows,
    })
}

/// Q-ECS9: A8, the resident bytes per entity of each candidate, over its launches.
pub fn q_ecs9(memory: &[Value]) -> Value {
    let mut by: Map<String, Value> = Map::new();
    for m in memory {
        let (Some(c), Some(b)) = (m["candidate"].as_str(), m["bytes_per_entity"].as_f64()) else {
            continue;
        };
        if let Some(list) = by
            .entry(c.to_owned())
            .or_insert_with(|| json!([]))
            .as_array_mut()
        {
            list.push(json!(b));
        }
    }
    let table: Map<String, Value> = by
        .into_iter()
        .map(|(c, l)| {
            let samples: Vec<f64> = l
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_f64)
                .collect();
            (
                c,
                json!({ "bytes_per_entity": summary(&samples), "samples": samples }),
            )
        })
        .collect();
    json!({ "rule": "information: published for every form, without threshold", "by_candidate": table })
}

/// Q-ECS10: what the borrows of T1-B cost against T1, in A1 (one thread), A7, and B1.
fn q_ecs10(c: &Cases) -> Value {
    let mut a1 = Vec::new();
    for n in c.sizes("A", "A1") {
        let t1 = c
            .of("A", "A1", Some(n))
            .find(|x| x["candidate"] == "t1" && x["form"] == "slices-raw")
            .and_then(|x| stat(x, "pass"));
        let t1b = c
            .of("A", "A1", Some(n))
            .find(|x| x["candidate"] == "t1b")
            .and_then(|x| stat(x, "pass"));
        if let (Some(a), Some(b)) = (t1, t1b) {
            a1.push(json!({ "n": n, "t1b_over_t1": b.median / a.median, "noise": verdict((b.median, b.iqr), (a.median, a.iqr)) }));
        }
    }
    let mut a7 = Vec::new();
    for x in c.of("A", "A7", None).filter(|x| {
        x["candidate"] == "t1b"
            && x["form"]
                .as_str()
                .is_some_and(|f| f.starts_with("workers@"))
    }) {
        let k = &x["config"]["threads"];
        let borrows = c.of("A", "A7", x["n"].as_u64()).find(|y| {
            y["candidate"] == "t1b"
                && y["config"]["threads"] == *k
                && y["form"]
                    .as_str()
                    .is_some_and(|f| f.starts_with("workers-borrows-only"))
        });
        let empty = c.of("A", "A7", x["n"].as_u64()).find(|y| {
            y["candidate"] == "overhead"
                && y["config"]["threads"] == *k
                && y["form"]
                    .as_str()
                    .is_some_and(|f| f.starts_with("workers-empty"))
        });
        let (Some(l), Some(b)) = (stat(x, "pass"), borrows.and_then(|b| stat(b, "pass"))) else {
            continue;
        };
        let e = empty
            .and_then(|e| stat(e, "pass"))
            .map_or(0.0, |s| s.median);
        a7.push(json!({ "n": x["n"], "threads": k, "borrows_over_loop": (b.median - e) / (l.median - e), "loop": l.json(), "borrows_only": b.json(), "dispatch_only_median": e }));
    }
    let mut b1 = Vec::new();
    for x in c.of("B1", "A1", None).filter(|x| x["candidate"] == "t1b") {
        let label = &x["config"]["chunk"];
        let t1 = c
            .of("B1", "A1", None)
            .find(|y| y["candidate"] == "t1" && y["config"]["chunk"] == *label)
            .and_then(|y| stat(y, "pass"));
        if let (Some(a), Some(b)) = (t1, stat(x, "pass")) {
            b1.push(json!({ "chunk": label, "t1b_over_t1": b.median / a.median, "noise": verdict((b.median, b.iqr), (a.median, a.iqr)) }));
        }
    }
    json!({
        "rule": "the form B stays if it costs at most 1 % of the loop's time at the retained chunk size and batch; otherwise the store is taken at the node, once per run, by amendment; the gap published (E: see Q-ECS5-and-6.by_chunk[].q_ecs10_borrows)",
        "a1_one_thread": a1,
        "a7_borrows_net_of_dispatch_over_loop_net_of_dispatch": a7,
        "b1": b1,
    })
}

/// Q-ECS11: F, the sums at each size: bit identity of (b) across chunk sizes and threads, the
/// gap of (a) between chunk sizes, the cost of (b) over (a) on one thread, the errors.
fn q_ecs11(c: &Cases) -> Value {
    let mut rows = Vec::new();
    for n in c.sizes("F", "F") {
        let of_sum = |sum: &str| {
            c.of("F", "F", Some(n))
                .filter(move |x| x["config"]["sum"] == sum)
                .collect::<Vec<_>>()
        };
        let bits = |cases: &[&Value]| -> Vec<String> {
            let mut b: Vec<String> = cases
                .iter()
                .flat_map(|x| {
                    x["facts_by_launch"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|f| f["result_bits"].as_str().map(str::to_owned))
                        .collect::<Vec<_>>()
                })
                .collect();
            b.sort();
            b.dedup();
            b
        };
        let (simple, levels, seq) = (
            of_sum("b-pairwise-simple"),
            of_sum("b-pairwise-levels"),
            of_sum("a-sequential"),
        );
        let mut pairwise_all: Vec<&Value> = simple.clone();
        pairwise_all.extend(levels.iter().copied());
        let one_thread = |cases: &[&Value]| -> Vec<Value> {
            cases
                .iter()
                .filter(|x| x["config"]["threads"] == 1)
                .filter_map(|x| {
                    Some(json!({ "chunk": x["config"]["chunk"], "stat": stat(x, "pass")?.json() }))
                })
                .collect()
        };
        let ratio_b_over_a: Vec<Value> = seq
            .iter()
            .filter(|a| a["config"]["threads"] == 1)
            .filter_map(|a| {
                let chunk = &a["config"]["chunk"];
                let sa = stat(a, "pass")?;
                let lv = levels
                    .iter()
                    .find(|b| b["config"]["threads"] == 1 && b["config"]["chunk"] == *chunk)
                    .and_then(|b| stat(b, "pass"));
                let sv = simple
                    .iter()
                    .find(|b| b["config"]["threads"] == 1 && b["config"]["chunk"] == *chunk)
                    .and_then(|b| stat(b, "pass"));
                Some(json!({
                    "chunk": chunk,
                    "levels_over_sequential": lv.map(|b| b.median / sa.median),
                    "simple_over_sequential": sv.map(|b| b.median / sa.median),
                    "levels_within_1_5_times": lv.map(|b| b.median <= 1.5 * sa.median),
                }))
            })
            .collect();
        let errors: Vec<Value> = c
            .of("F", "F", Some(n))
            .map(|x| json!({ "case": x["id"], "relative_error": x["facts"]["relative_error"], "result_bits": x["facts"]["result_bits"] }))
            .collect();
        rows.push(json!({
            "n": n,
            "pairwise_results_bits": bits(&pairwise_all),
            "pairwise_identical_in_every_configuration": bits(&pairwise_all).len() == 1,
            "sequential_results_bits": bits(&seq),
            "sequential_differs_between_chunk_sizes": bits(&seq).len() > 1,
            "one_thread": { "a": one_thread(&seq), "b_levels": one_thread(&levels), "b_simple": one_thread(&simple) },
            "b_over_a_one_thread": ratio_b_over_a,
            "errors": errors,
        }));
    }
    json!({
        "rule": "(b) identical bit for bit in the four configurations (otherwise a defect of design, reviewed before the gate); (b) stays the form of ReduceInOrder if it costs at most 1.5 times (a) per row on one thread; the relative errors of (a) and (b) published",
        "rows": rows,
    })
}

/// Every question's table.
pub fn questions(
    cases: &[Value],
    fractions: &[(String, Option<f64>)],
    memory: &[Value],
    derive: &Value,
) -> Value {
    let c = Cases(cases);
    json!({
        "Q-ECS1": q_ecs1(&c),
        "Q-ECS2": q_ecs2(&c, fractions),
        "Q-ECS3": q_ecs3(&c),
        "Q-ECS4": q_ecs4(&c),
        "Q-ECS5-and-6": q_ecs5_6(&c),
        "Q-ECS7": q_ecs7(&c),
        "Q-ECS8": {
            "rule": "information: the time per type of the serde derivation (a) becomes the budget of our derivation, checked after its implementation by bench/macros-expansion; the number of versions of syn published",
            "part_d": derive,
        },
        "Q-ECS9": q_ecs9(memory),
        "Q-ECS10": q_ecs10(&c),
        "Q-ECS11": q_ecs11(&c),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[expect(
        clippy::too_many_arguments,
        reason = "the fields of a case, each named"
    )]
    fn case(
        id: &str,
        part: &str,
        op: &str,
        n: u64,
        candidate: &str,
        form: &str,
        config: Value,
        median: f64,
    ) -> Value {
        json!({
            "id": id, "part": part, "op": op, "n": n, "candidate": candidate, "form": form, "config": config,
            "check_failed": null, "passes_per_sample": 3,
            "metrics": [{ "name": "pass", "samples_ns_per_unit": [median, median, median] }],
        })
    }

    #[test]
    fn quantiles_of_one_an_even_count_and_twenty_one() {
        assert_eq!(quantile(&[5.0], 0.5), 5.0);
        let even = [1.0, 2.0, 3.0, 4.0];
        assert_eq!(quantile(&even, 0.5), 2.5);
        assert_eq!(quantile(&even, 0.25), 1.75);
        let twenty_one: Vec<f64> = (0..21).map(f64::from).collect();
        assert_eq!(quantile(&twenty_one, 0.75), 15.0);
    }

    #[test]
    fn the_noise_rule_is_twice_the_larger_interquartile_range() {
        assert_eq!(verdict((10.0, 1.0), (12.0, 0.5)), "in the noise");
        assert_eq!(verdict((10.0, 1.0), (12.5, 0.5)), "a faster");
        assert_eq!(verdict((12.5, 0.5), (10.0, 1.0)), "b faster");
    }

    #[test]
    fn launches_merge_and_refuse_a_failed_check() {
        let launch =
            |m: f64| json!({ "cases": [case("x", "A", "A1", 10, "t1", "f", json!({}), m)] });
        let mut merged = Vec::new();
        assert!(merge(&mut merged, &launch(1.0)).is_ok());
        assert!(merge(&mut merged, &launch(2.0)).is_ok());
        summarise(&mut merged);
        assert_eq!(merged[0]["metrics"][0]["ns_per_unit"]["samples"], 6);
        assert_eq!(merged[0]["metrics"][0]["ns_per_unit"]["median"], 1.5);
        assert_eq!(merged[0]["passes_per_sample"], json!([3, 3]));
        let mut bad = launch(1.0);
        bad["cases"][0]["check_failed"] = json!("wrong");
        assert!(merge(&mut merged, &bad).is_err());
    }

    #[test]
    fn q_ecs1_takes_the_best_of_each_side() {
        let mut cases = vec![
            case("1", "A", "A1", 10, "t1", "slices-raw", json!({}), 1.05),
            case("2", "A", "A1", 10, "t1", "rows", json!({}), 2.0),
            case("3", "A", "A1", 10, "hecs", "rows", json!({}), 1.0),
            case("4", "A", "A1", 10, "bevy_ecs", "rows", json!({}), 3.0),
            case("5", "A", "A1", 10, "t0", "slices", json!({}), 0.5),
        ];
        summarise(&mut cases);
        let q = q_ecs1(&Cases(&cases));
        let row = &q["rows"][0];
        assert_eq!(row["t1_best"]["form"], "t1/slices-raw");
        assert_eq!(row["library_best"]["form"], "hecs/rows");
        assert_eq!(row["within_margin"], true);
    }

    #[test]
    fn q_ecs2_picks_the_smallest_fraction_that_meets_the_rule() {
        let mut cases = Vec::new();
        for (label, a1, a4) in [("0.125", 1.2, 1.0), ("0.25", 1.04, 1.05), ("0.5", 1.0, 1.0)] {
            for op in ["A1", "A2"] {
                cases.push(case(
                    &format!("{op}{label}"),
                    "B1",
                    op,
                    10,
                    "t1",
                    "x",
                    json!({ "chunk": label }),
                    a1,
                ));
            }
            cases.push(case(
                &format!("A4{label}"),
                "B1",
                "A4",
                10,
                "t1",
                "x",
                json!({ "chunk": label }),
                a4,
            ));
        }
        summarise(&mut cases);
        let fractions = vec![
            ("0.125".to_owned(), Some(0.125)),
            ("0.25".to_owned(), Some(0.25)),
            ("0.5".to_owned(), Some(0.5)),
        ];
        let q = q_ecs2(&Cases(&cases), &fractions);
        assert_eq!(q["smallest_fraction_meeting_the_rule"]["label"], "0.25");
    }
}
