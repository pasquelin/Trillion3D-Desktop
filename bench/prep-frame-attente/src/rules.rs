//! The figures each question of the demand reads (`docs/plan/P1-bancs-preparatoires/frame.md`,
//! « Questions et règles de décision »), set against its thresholds. The thresholds are the
//! demand's, not settings: changing one would change the question. The bench gives the figures
//! and says whether each threshold is met; the architect of `frame.md` decides.

use crate::settings::Settings;
use serde_json::{Value, json};

/// Q-W1: the deadlines the rule reads, 1 to 33 ms (33.333 ms written in whole nanoseconds).
const WINDOW_NS: (u64, u64) = (1_000_000, 33_333_334);
/// Q-W1: the loads the rule reads.
const Q_W1_LOADS: [&str; 2] = ["A-repos", "A-charge"];
const W1_P99_NS: f64 = 250_000.0;
const W1_P99_9_NS: f64 = 1_000_000.0;
const W3_P99_NS: f64 = 50_000.0;
/// Q-W1: the most of a core W3 may take at the step rate.
const W3_CPU_SHARE: f64 = 0.02;
/// Q-W2: the 99th percentile past which the design asks for the highest service class.
const FULL_LOAD_P99_NS: f64 = 1_000_000.0;
/// Q-W3.
const B1_LATENCY_P99_NS: f64 = 50_000.0;
const B1_COST_ASLEEP_NS: f64 = 1_000.0;
const B1_COST_AWAKE_NS: f64 = 50.0;
/// Q-W5: the time threshold of C-5 (`frame.md` §3.10): 1 ms of CPU per second.
const C5_CPU_NS_PER_SECOND: f64 = 1_000_000.0;
/// Q-W7: the publication of 10⁶ entities on the frame workers.
const Q_W7_ENTITIES: u64 = 1_000_000;
const PUBLICATION_NS: f64 = 1_500_000.0;

fn f(v: &Value) -> Option<f64> {
    v.as_f64()
}

/// The series of part A, each with its load.
fn a_series(a: &[Value]) -> Vec<(&str, &Value)> {
    a.iter()
        .flat_map(|launch| {
            let load = launch["result"]["load"].as_str().unwrap_or("");
            launch["result"]["series"]
                .as_array()
                .into_iter()
                .flatten()
                .map(move |s| (load, s))
        })
        .collect()
}

/// The deadline of a series in ns: the relative deadline, or the step of a grid.
fn deadline_ns(s: &Value) -> Option<u64> {
    s["deadline_ns"].as_u64().or_else(|| s["step_ns"].as_u64())
}

fn in_window(s: &Value) -> bool {
    deadline_ns(s).is_some_and(|d| (WINDOW_NS.0..=WINDOW_NS.1).contains(&d))
}

/// The worst of a percentile over series, with the series that gave it.
fn worst<'a>(series: &[(&'a str, &'a Value)], key: &str) -> Value {
    series
        .iter()
        .filter_map(|(load, s)| f(&s["lateness_ns"][key]).map(|v| (v, load, s)))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(Value::Null, |(v, load, s)| {
            json!({ "ns": v, "load": load, "kind": s["kind"], "deadline_ns": deadline_ns(s) })
        })
}

fn q_w1(s: &Settings, a: &[Value]) -> Value {
    let all = a_series(a);
    let read: Vec<(&str, &Value)> = all
        .iter()
        .filter(|(load, s)| Q_W1_LOADS.contains(load) && in_window(s))
        .copied()
        .collect();
    let of = |form: &str| -> Vec<(&str, &Value)> {
        read.iter()
            .filter(|(_, s)| s["form"] == form)
            .copied()
            .collect()
    };
    let loads_read: Vec<&str> = Q_W1_LOADS
        .iter()
        .filter(|l| all.iter().any(|(load, _)| load == *l))
        .copied()
        .collect();
    let w1 = of("W1");
    let w1_holds = (!w1.is_empty() && loads_read.len() == Q_W1_LOADS.len()).then(|| {
        w1.iter().all(|(_, s)| {
            f(&s["lateness_ns"]["p99"]).is_some_and(|v| v <= W1_P99_NS)
                && f(&s["lateness_ns"]["p99_9"]).is_some_and(|v| v <= W1_P99_9_NS)
                && (s["kind"] != "grid" || s["drift"]["verdict"] == "no accumulation")
        })
    });
    let mut margins: Vec<(u64, String)> = read
        .iter()
        .filter_map(|(_, s)| s["form"].as_str())
        .filter_map(|id| {
            id.strip_prefix("W3-")
                .and_then(|m| m.parse().ok())
                .map(|m| (m, id.to_owned()))
        })
        .collect();
    margins.sort_unstable();
    margins.dedup();
    let w3: Vec<Value> = margins
        .iter()
        .map(|(margin, id)| {
            let series = of(id);
            let p99_holds = series
                .iter()
                .all(|(_, s)| f(&s["lateness_ns"]["p99"]).is_some_and(|v| v <= W3_P99_NS));
            let cost: Vec<f64> = all
                .iter()
                .filter(|(load, x)| {
                    Q_W1_LOADS.contains(load)
                        && x["form"] == id.as_str()
                        && x["grid_hz"].as_u64() == Some(s.steps_per_second)
                })
                .filter_map(|(_, x)| f(&x["cpu_share_of_a_core"]))
                .collect();
            let cost_max = cost.iter().copied().reduce(f64::max);
            json!({
                "form": id,
                "margin_us": margin,
                "worst_p99": worst(&series, "p99"),
                "p99_at_most_50_us": p99_holds,
                "cpu_share_of_a_core_at_step_rate": cost_max,
                "cpu_at_most_2_percent": cost_max.map(|c| c <= W3_CPU_SHARE),
                "holds": p99_holds && cost_max.is_some_and(|c| c <= W3_CPU_SHARE),
            })
        })
        .collect();
    let smallest = w3
        .iter()
        .find(|x| x["holds"] == json!(true))
        .map(|x| x["form"].clone());
    let reading = match (w1_holds, &smallest) {
        (None, _) => "not measured: W1 or one of the loads A-repos and A-charge was not run",
        (Some(true), _) => "W1 meets the rule",
        (Some(false), Some(_)) => {
            "W1 misses the rule; the smallest W3 margin that meets it is named"
        }
        (Some(false), None) => {
            "W1 misses the rule and no W3 margin meets it: W1 all the same, its precision written as a limit"
        }
    };
    json!({
        "rule": "W1 if, on A-repos and A-charge, p99 <= 250 us and p99.9 <= 1 ms for every deadline of 1 to 33 ms (relative and grid), and no accumulation on the grids; otherwise W3 with the smallest margin giving p99 <= 50 us, if its CPU cost at the step rate stays <= 2 % of a core; otherwise W1 all the same",
        "loads_read": loads_read,
        "step_rate_hz": s.steps_per_second,
        "w1": {
            "worst_p99": worst(&w1, "p99"),
            "worst_p99_9": worst(&w1, "p99_9"),
            "grids_with_accumulation": w1.iter().filter(|(_, s)| s["kind"] == "grid" && s["drift"]["verdict"] != "no accumulation").count(),
            "holds": w1_holds,
        },
        "w3": w3,
        "smallest_w3_meeting_the_rule": smallest,
        "reading": reading,
    })
}

fn q_w2(a: &[Value]) -> Value {
    let full: Vec<(&str, &Value)> = a_series(a)
        .into_iter()
        .filter(|(load, s)| *load == "A-charge-12" && s["form"] == "W1")
        .collect();
    let over: Vec<Value> = full
        .iter()
        .filter(|(_, s)| f(&s["lateness_ns"]["p99"]).is_some_and(|v| v > FULL_LOAD_P99_NS))
        .map(|(_, s)| json!({ "kind": s["kind"], "deadline_ns": deadline_ns(s), "p99_ns": s["lateness_ns"]["p99"] }))
        .collect();
    json!({
        "rule": "published; past p99 > 1 ms, the design notes that the conductor asks for the highest service class",
        "measured": !full.is_empty(),
        "worst_p99": worst(&full, "p99"),
        "series_past_1_ms": over,
    })
}

/// The series of part B.
fn b_series(b: &Value) -> Vec<&Value> {
    b["result"]["series"]
        .as_array()
        .into_iter()
        .flatten()
        .collect()
}

fn q_w3(b: &Value) -> Value {
    let b1: Vec<&Value> = b_series(b)
        .into_iter()
        .filter(|s| s["wake"] == "B1")
        .collect();
    let asleep: Vec<&&Value> = b1.iter().filter(|s| s["conductor"] == "asleep").collect();
    let awake: Vec<&&Value> = b1.iter().filter(|s| s["conductor"] == "awake").collect();
    let cost = |s: &Value| f(&s["waker_cost_mean_less_clock_ns"]);
    let all_at_most = |list: &[&&Value], read: &dyn Fn(&Value) -> Option<f64>, limit: f64| {
        (!list.is_empty()).then(|| list.iter().all(|s| read(s).is_some_and(|v| v <= limit)))
    };
    let latency = all_at_most(&asleep, &|s| f(&s["latency_ns"]["p99"]), B1_LATENCY_P99_NS);
    let cost_asleep = all_at_most(&asleep, &cost, B1_COST_ASLEEP_NS);
    let cost_awake = all_at_most(&awake, &cost, B1_COST_AWAKE_NS);
    let figures: Vec<Value> = b1
        .iter()
        .map(|s| {
            json!({
                "waker": s["waker"], "conductor": s["conductor"],
                "latency_p99_ns": s["latency_ns"]["p99"],
                "waker_cost_mean_less_clock_ns": s["waker_cost_mean_less_clock_ns"],
            })
        })
        .collect();
    json!({
        "rule": "B1 kept if its latency p99 <= 50 us and its cost on the waker's side <= 1 us conductor asleep, <= 50 ns awake; beyond, the design wakes less and publishes the figure",
        "figures": figures,
        "latency_p99_at_most_50_us": latency,
        "cost_asleep_at_most_1_us": cost_asleep,
        "cost_awake_at_most_50_ns": cost_awake,
        "holds": match (latency, cost_asleep, cost_awake) {
            (Some(l), Some(s), Some(w)) => json!(l && s && w),
            _ => Value::Null,
        },
    })
}

fn q_w4(b: &Value) -> Value {
    let all = b_series(b);
    let mut out = Vec::new();
    for s in all.iter().filter(|s| s["wake"] != "B1") {
        let Some(b1) = all.iter().find(|x| {
            x["wake"] == "B1" && x["waker"] == s["waker"] && x["conductor"] == s["conductor"]
        }) else {
            continue;
        };
        let (c1, c) = (&b1["waker_cost_ns"], &s["waker_cost_ns"]);
        let verdict = match (f(&c1["p50"]), f(&c1["iqr"]), f(&c["p50"]), f(&c["iqr"])) {
            (Some(m1), Some(i1), Some(m), Some(i)) => json!(match crate_noise(m1, i1, m, i) {
                "a lower" => "B1 cheaper",
                "b lower" => "B1 dearer",
                other => other,
            }),
            _ => Value::Null,
        };
        out.push(json!({
            "wake": s["wake"], "waker": s["waker"], "conductor": s["conductor"],
            "b1_mean_less_clock_ns": b1["waker_cost_mean_less_clock_ns"],
            "mean_less_clock_ns": s["waker_cost_mean_less_clock_ns"],
            "b1_median_ns": c1["p50"], "median_ns": c["p50"],
            "medians_by_the_noise_rule": verdict,
        }));
    }
    json!({
        "rule": "witnesses: B1 must be at least as fast on the waker's side; if B2 were faster and lock-free in the measured case, the design reconsiders (it is not, from the source)",
        "note": "the clock of the machine ticks every 41.7 ns (24 MHz): a single call is timed to the tick, the medians of the cheap calls move by whole ticks; the means, less the mean of an empty pair of clock reads, are the figures to read below a microsecond",
        "comparisons": out,
    })
}

/// The noise rule (DEC-103), as in the timed program.
fn crate_noise(a: f64, iqr_a: f64, b: f64, iqr_b: f64) -> &'static str {
    if (a - b).abs() <= 2.0 * iqr_a.max(iqr_b) {
        "in the noise"
    } else if a < b {
        "a lower"
    } else {
        "b lower"
    }
}

fn q_w5(c: &[Value]) -> Value {
    let rows: Vec<(u64, Option<f64>, Option<f64>)> = c
        .iter()
        .map(|x| {
            (
                x["period_ns"].as_u64().unwrap_or(0),
                f(&x["sleeper"]["process_cpu_ns_per_second"]),
                f(&x["top"]["context_switches_per_second"]),
            )
        })
        .collect();
    let base = rows.iter().find(|r| r.0 == 0);
    let per_wake: Vec<Value> = rows
        .iter()
        .filter(|r| r.0 != 0)
        .map(|&(period, cpu, wakes)| {
            let cost = match (base, cpu, wakes) {
                (Some(&(_, Some(c0), Some(w0))), Some(c), Some(w)) if w > w0 => {
                    json!((c - c0) / (w - w0))
                }
                _ => Value::Null,
            };
            json!({
                "period_ns": period,
                "process_cpu_ns_per_second": cpu,
                "context_switches_per_second": wakes,
                "cpu_ns_per_wake_over_no_deadline": cost,
            })
        })
        .collect();
    let one_second = rows.iter().find(|r| r.0 == 1_000_000_000).and_then(|r| r.1);
    json!({
        "rule": "checks the threshold of C-5 (frame.md §3.10: <= 1 wake per second for the whole process, <= 1 ms of CPU per second): if the measured wake makes the time threshold untenable at the wakes allowed, the time threshold is revised in the report of P1; the thresholds in counts do not move",
        "no_deadline": base.map(|r| json!({ "process_cpu_ns_per_second": r.1, "context_switches_per_second": r.2 })),
        "per_period": per_wake,
        "process_cpu_ns_per_second_at_one_wake_per_second": one_second,
        "time_threshold_tenable_at_one_wake_per_second": one_second.map(|v| v <= C5_CPU_NS_PER_SECOND),
    })
}

fn q_w6(a: &[Value]) -> Value {
    let all = a_series(a);
    let mut out = Vec::new();
    for (load, s) in all.iter().filter(|(_, s)| s["form"] == "W4-default") {
        let Some((_, hint)) = all.iter().find(|(l, x)| {
            l == load
                && x["form"] == "W4-spin-hint"
                && x["kind"] == s["kind"]
                && deadline_ns(x) == deadline_ns(s)
        }) else {
            continue;
        };
        out.push(json!({
            "load": load, "kind": s["kind"], "deadline_ns": deadline_ns(s),
            "yield_p99_ns": s["lateness_ns"]["p99"], "spin_hint_p99_ns": hint["lateness_ns"]["p99"],
            "yield_p99_9_ns": s["lateness_ns"]["p99_9"], "spin_hint_p99_9_ns": hint["lateness_ns"]["p99_9"],
            "yield_cpu_share": s["cpu_share_of_a_core"], "spin_hint_cpu_share": hint["cpu_share_of_a_core"],
        }));
    }
    json!({
        "rule": "published as the state of the art: confirms or not, on the machine, Apple's advice not to yield the core in a wait",
        "comparisons": out,
    })
}

fn q_w7(s: &Settings, d: &Value) -> Value {
    let series: Vec<&Value> = d["result"]["series"]
        .as_array()
        .into_iter()
        .flatten()
        .collect();
    let at = |pass: &str, threads: u64| -> Option<f64> {
        series
            .iter()
            .find(|x| x["pass"] == pass && x["n"] == Q_W7_ENTITIES && x["threads"] == threads)
            .and_then(|x| f(&x["ns_per_pass"]["p50"]))
    };
    let fastest = |pass: &str| -> Option<u64> {
        series
            .iter()
            .find(|x| {
                x["pass"] == pass && x["n"] == Q_W7_ENTITIES && x.get("fastest_threads").is_some()
            })
            .and_then(|x| x["fastest_threads"].as_u64())
    };
    let per_second = |ns: Option<f64>| ns.map(|v| v * s.steps_per_second as f64 / 1e6);
    let d1 = |threads: Option<u64>| {
        let ns = threads.and_then(|t| at("D1", t));
        json!({ "threads": threads, "ns_per_pass_median": ns, "ms_per_second_at_step_rate": per_second(ns) })
    };
    let publication = at("D2", s.frame_workers);
    json!({
        "rule": "the time of the 'processor at every image' path at 10^6 entities, times the step rate, is published; the publication of 10^6 entities must hold under 1.5 ms on all the frame workers, otherwise the design says so before the gate and proposes the 'double-buffered columns' amendment",
        "step_rate_hz": s.steps_per_second,
        "frame_workers": s.frame_workers,
        "d1_processor_at_every_image": {
            "one_thread": d1(Some(1)),
            "frame_workers": d1(Some(s.frame_workers)),
            "fastest": d1(fastest("D1")),
        },
        "d2_publication_on_the_frame_workers_ns": publication,
        "d2_publication_at_most_1_5_ms": publication.map(|v| v <= PUBLICATION_NS),
        "d2_fastest": { "threads": fastest("D2"), "ns_per_pass_median": fastest("D2").and_then(|t| at("D2", t)) },
    })
}

/// Every question, from the parts that ran (a question whose part did not run reads nothing).
pub fn read(s: &Settings, a: &[Value], b: &Value, c: &[Value], d: &Value) -> Value {
    json!({
        "Q-W1": q_w1(s, a),
        "Q-W2": q_w2(a),
        "Q-W3": q_w3(b),
        "Q-W4": q_w4(b),
        "Q-W5": q_w5(c),
        "Q-W6": q_w6(a),
        "Q-W7": q_w7(s, d),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        Settings {
            parts: vec![],
            seed: 0,
            steps_per_second: 120,
            a: Value::Null,
            loads: vec![],
            b: Value::Null,
            c_periods_ns: vec![],
            c_seconds: 1,
            c_top_interval_s: 1,
            c_settle_s: 0,
            d: Value::Null,
            frame_workers: 8,
            frame_workers_from: String::new(),
        }
    }

    fn series(form: &str, deadline: u64, p99: f64, p999: f64) -> Value {
        json!({ "form": form, "kind": "relative", "deadline_ns": deadline,
                "lateness_ns": { "p99": p99, "p99_9": p999 }, "cpu_share_of_a_core": 0.001 })
    }

    fn grid(form: &str, hz: u64, p99: f64, cpu: f64, drift: &str) -> Value {
        json!({ "form": form, "kind": "grid", "grid_hz": hz, "step_ns": 1_000_000_000 / hz,
                "lateness_ns": { "p99": p99, "p99_9": p99 }, "cpu_share_of_a_core": cpu,
                "drift": { "verdict": drift } })
    }

    fn load(name: &str, series: Vec<Value>) -> Value {
        json!({ "result": { "load": name, "series": series } })
    }

    #[test]
    fn q_w1_keeps_w1_when_it_holds_and_reads_the_window_only() {
        let a = |w1_p99: f64| {
            ["A-repos", "A-charge"]
                .map(|l| {
                    load(
                        l,
                        vec![
                            series("W1", 1_000_000, w1_p99, 900_000.0),
                            // Outside the window: not read.
                            series("W1", 100_000_000, 9e9, 9e9),
                            grid("W1", 120, w1_p99, 0.001, "no accumulation"),
                            series("W3-25", 1_000_000, 60_000.0, 0.0),
                            series("W3-50", 1_000_000, 40_000.0, 0.0),
                            grid("W3-25", 120, 40_000.0, 0.01, "no accumulation"),
                            grid("W3-50", 120, 40_000.0, 0.01, "no accumulation"),
                        ],
                    )
                })
                .to_vec()
        };
        let held = q_w1(&settings(), &a(200_000.0));
        assert_eq!(held["w1"]["holds"], json!(true));
        let missed = q_w1(&settings(), &a(300_000.0));
        assert_eq!(missed["w1"]["holds"], json!(false));
        assert_eq!(missed["smallest_w3_meeting_the_rule"], json!("W3-50"));
        let one_load = q_w1(&settings(), &a(200_000.0)[..1]);
        assert_eq!(one_load["w1"]["holds"], Value::Null);
    }

    #[test]
    fn q_w1_refuses_a_w3_that_costs_too_much_or_a_drifting_grid() {
        let a: Vec<Value> = ["A-repos", "A-charge"]
            .map(|l| {
                load(
                    l,
                    vec![
                        grid("W1", 120, 1.0, 0.001, "delays grow"),
                        grid("W3-25", 120, 1.0, 0.05, "no accumulation"),
                    ],
                )
            })
            .to_vec();
        let read = q_w1(&settings(), &a);
        assert_eq!(read["w1"]["holds"], json!(false));
        assert_eq!(read["smallest_w3_meeting_the_rule"], Value::Null);
    }

    #[test]
    fn q_w5_gives_the_cost_of_a_wake() {
        let c = vec![
            json!({ "period_ns": 0, "sleeper": { "process_cpu_ns_per_second": 100.0 }, "top": { "context_switches_per_second": 0.0 } }),
            json!({ "period_ns": 1_000_000_000u64, "sleeper": { "process_cpu_ns_per_second": 600.0 }, "top": { "context_switches_per_second": 1.0 } }),
        ];
        let read = q_w5(&c);
        assert_eq!(
            read["per_period"][0]["cpu_ns_per_wake_over_no_deadline"],
            json!(500.0)
        );
        assert_eq!(
            read["time_threshold_tenable_at_one_wake_per_second"],
            json!(true)
        );
    }

    #[test]
    fn q_w7_reads_the_publication_on_the_frame_workers() {
        let d = json!({ "result": { "series": [
            { "pass": "D2", "n": 1_000_000, "threads": 8, "ns_per_pass": { "p50": 1_400_000.0 } },
            { "pass": "D1", "n": 1_000_000, "threads": 1, "ns_per_pass": { "p50": 2_000_000.0 } },
            { "pass": "D1", "n": 1_000_000, "fastest_threads": 1 },
        ]}});
        let read = q_w7(&settings(), &d);
        assert_eq!(read["d2_publication_at_most_1_5_ms"], json!(true));
        assert_eq!(
            read["d1_processor_at_every_image"]["one_thread"]["ms_per_second_at_step_rate"],
            json!(240.0)
        );
        assert_eq!(
            read["d1_processor_at_every_image"]["fastest"]["threads"],
            json!(1)
        );
    }

    #[test]
    fn q_w3_and_q_w4_read_part_b() {
        let s = |wake: &str, conductor: &str, cost: f64| {
            json!({ "wake": wake, "waker": "idle", "conductor": conductor,
                    "latency_ns": { "p99": 10_000.0 }, "waker_cost_mean_less_clock_ns": cost,
                    "waker_cost_ns": { "p50": cost, "iqr": 1.0 } })
        };
        let b = json!({ "result": { "series": [
            s("B1", "asleep", 900.0), s("B1", "awake", 40.0), s("B2", "awake", 400.0),
        ]}});
        assert_eq!(q_w3(&b)["holds"], json!(true));
        let w4 = q_w4(&b);
        assert_eq!(
            w4["comparisons"][0]["medians_by_the_noise_rule"],
            json!("B1 cheaper")
        );
    }
}
