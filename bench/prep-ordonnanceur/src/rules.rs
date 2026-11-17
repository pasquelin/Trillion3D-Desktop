//! The demand's rules (`docs/plan/P1-bancs-preparatoires/ordonnanceur.md`), applied to what was
//! measured: one verdict per question of the design (Q-S1 to Q-S10), with the figures it reads.
//! The thresholds are the demand's, not settings of the bench: changing one changes the
//! question, not the measure. A rule whose figures are missing says "not measured".

use crate::params::{LOADS, PAIRS, Params};
use serde_json::{Value, json};

/// DEC-103, written in every result.
pub const NOISE_RULE: &str = "a gap that does not exceed twice the larger interquartile range of the two series compared is in the noise; the design then applies the question's fallback";

/// The demand's thresholds.
const ROUND_ROBIN_GAIN: f64 = 0.10;
const FRAME_SLOWDOWN: f64 = 0.03;
const BACKGROUND_PROGRESS_PER_SECOND: f64 = 1.0;
const UTILITY_EFFICIENCY_SHARE: f64 = 0.90;
const WAKE_CALL_P99_NS: f64 = 5_000.0;
const SERVICE_WAKE_P50_NS: f64 = 1_000_000.0;
const CHAIN_OVER_BURST: f64 = 1.20;
const CHAIN_SLEEPERS: u64 = 7;
const CALIBRATION_GAP: f64 = 0.30;
const CALIBRATION_SHARE: f64 = 0.90;
const CALIBRATION_MS: f64 = 20.0;
const QUEUE_P999_NS: f64 = 20_000.0;
const QUEUE_THRESHOLD: f64 = 1.10;
const STEADY_ALLOCATION_FROM: u64 = 64;
const REREAD_P99_US: f64 = 50.0;
const WEIGHT_COLD_SECONDS: f64 = 3.0;
/// The thread count at which the demand reads part A and the efficiency of part D.
const AT_THREADS: u64 = 8;
/// The sleep of part B the rotation cap and B4 read (1 ms, the demand's B4).
const REFERENCE_SLEEP_US: u64 = 1_000;

/// The `q` quantile of sorted values, interpolated between the two nearest ranks.
pub fn quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let at = q * (sorted.len() - 1) as f64;
    // Whole numbers between 0 and the last rank: nothing is dropped.
    let (low, high) = (at.floor() as usize, at.ceil() as usize);
    sorted[low] + (sorted[high] - sorted[low]) * (at - at.floor())
}

/// Whether `a` and `b` are apart by more than twice the larger of their interquartile ranges.
fn past_noise(a: f64, b: f64, iqr_a: f64, iqr_b: f64) -> bool {
    (a - b).abs() > 2.0 * iqr_a.max(iqr_b)
}

fn not_measured(why: &str) -> Value {
    json!({ "verdict": "not measured", "why": why })
}

/// The verdicts of every question whose part ran.
pub fn decide(parts: &Value, p: &Params) -> Value {
    let a = &parts["A"]["result"];
    let b = &parts["B"]["result"];
    json!({
        "Q-S1_frame_class": frame_class(a),
        "Q-S2_service_class": service_class(a),
        "Q-S10_bridled_process": bridled(&parts["A5"]["result"]),
        "Q-S3_spin_before_sleep": spin(b, p),
        "Q-S4_wake_policy": wake_policy(b),
        "Q-S9_calibration": calibration(&parts["B4"]["result"], b),
        "Q-S5_queues": queues(&parts["C"]["result"]),
        "Q-S6_speed_bar": speed_bar(&parts["D"]["result"]),
        "Q-S7_reread_interval": reread(&parts["E"]["result"]),
        "E2_low_power_mode": low_power(&parts["E2"]["result"]),
        "Q-S8_weight": weight(&parts["F"]["result"]),
    })
}

/// The run of `mode` at `threads` threads in a part A result.
fn run_of<'a>(a: &'a Value, mode: &str, threads: u64) -> Option<&'a Value> {
    a["runs"]
        .as_array()?
        .iter()
        .find(|r| r["mode"] == mode && r["threads"].as_u64() == Some(threads))
}

fn a_operative(a: &Value) -> Result<(), Value> {
    if a.is_null() {
        return Err(not_measured("part A did not run"));
    }
    if a["method_operative"] != json!(true) {
        return Err(json!({
            "verdict": "method inoperative: fallback, interactive (0) for the frame, utility for the service",
            "why": a["why"],
        }));
    }
    Ok(())
}

fn frame_class(a: &Value) -> Value {
    if let Err(v) = a_operative(a) {
        return v;
    }
    let (Some(interactive), Some(round_robin)) = (
        run_of(a, "interactive", AT_THREADS),
        run_of(a, "round-robin-47", AT_THREADS),
    ) else {
        return not_measured("part A has no run of interactive and round-robin-47 at 8 threads");
    };
    let figures = |run: &Value| {
        let role = &run["roles"]["thread"];
        (
            role["classification"][0]["performance_share"].as_f64(),
            role["pooled_iterations_per_second"]["p10"].as_f64(),
            role["pooled_iterations_per_second"]["iqr"].as_f64(),
        )
    };
    let (Some(share_i), Some(p10_i), Some(iqr_i)) = figures(interactive) else {
        return not_measured("the interactive run lacks its figures");
    };
    let (Some(share_r), Some(p10_r), Some(iqr_r)) = figures(round_robin) else {
        return not_measured("the round-robin run lacks its figures");
    };
    let gain = (p10_r - p10_i) / p10_i;
    let beyond = past_noise(p10_r, p10_i, iqr_r, iqr_i);
    let round_robin_wins = share_r >= share_i && gain >= ROUND_ROBIN_GAIN && beyond;
    json!({
        "verdict": "interactive (0) stays the default of tasks.frame_class (DEC-108); the round robin's figures are published",
        "round_robin_meets_the_demand_condition": round_robin_wins,
        "in_the_noise": !beyond,
        "performance_share": { "interactive": share_i, "round_robin_47": share_r },
        "p10_iterations_per_second": { "interactive": p10_i, "round_robin_47": p10_r },
        "p10_gain_of_round_robin": gain,
        "rule": "round robin only if its performance share at 8 threads is at least the interactive one AND its p10 speed per thread is better by at least 10 % beyond the noise; even then the system's class stays the default",
    })
}

fn service_class(a: &Value) -> Value {
    if let Err(v) = a_operative(a) {
        return v;
    }
    let Some(runs) = a["runs"].as_array() else {
        return not_measured("part A has no runs");
    };
    // Each mix is read against the frame threads alone, run just before it.
    let pair = |mix: &str| {
        let at = runs.iter().position(|r| r["mode"] == mix)?;
        let alone = runs[..at]
            .iter()
            .rev()
            .find(|r| r["mode"] == "frame-alone")?;
        Some((alone, &runs[at]))
    };
    let Some((alone, with_utility)) = pair("mix-utility") else {
        return not_measured("part A has no mix-utility run after a frame-alone run");
    };
    let frame = |run: &Value| {
        (
            run["roles"]["frame"]["pooled_iterations_per_second"]["p50"].as_f64(),
            run["roles"]["frame"]["pooled_iterations_per_second"]["iqr"].as_f64(),
        )
    };
    let (Some(m_alone), Some(i_alone)) = frame(alone) else {
        return not_measured("the frame-alone run lacks its figures");
    };
    let (Some(m_with), Some(i_with)) = frame(with_utility) else {
        return not_measured("the mix-utility run lacks its figures");
    };
    let slowdown = 1.0 - m_with / m_alone;
    let beyond = past_noise(m_alone, m_with, i_alone, i_with);
    let background = pair("mix-background").map(|(alone_b, with_b)| {
        let progress = with_b["roles"]["service"]["least_slices_per_second"].as_f64();
        let (m_a, _) = frame(alone_b);
        let (m_b, _) = frame(with_b);
        json!({
            "least_slices_per_second_of_a_service_thread": progress,
            "frame_slowdown": match (m_a, m_b) { (Some(x), Some(y)) => json!(1.0 - y / x), _ => Value::Null },
            "service_threads_progress": progress.is_some_and(|v| v >= BACKGROUND_PROGRESS_PER_SECOND),
        })
    });
    let verdict = if !beyond {
        "in the noise: fallback, utility".to_owned()
    } else if slowdown <= FRAME_SLOWDOWN {
        "utility".to_owned()
    } else if background
        .as_ref()
        .is_some_and(|b| b["service_threads_progress"] == json!(true))
    {
        "background".to_owned()
    } else {
        "neither condition holds (the frame slows by more than 3 % with utility service threads, and background service threads do not progress): the rule gives no answer; fallback, utility".to_owned()
    };
    let orientation = run_of(a, "utility", 4).map(|run| {
        let share = run["roles"]["thread"]["classification"][0]["performance_share"].as_f64();
        let efficiency = share.map(|s| 1.0 - s);
        json!({
            "efficiency_share_at_4_threads": efficiency,
            "verdict": match efficiency {
                Some(e) if e >= UTILITY_EFFICIENCY_SHARE => "the utility class steers the service to the efficiency cores on this machine",
                Some(_) => "under 90 %: the design writes it as a risk",
                None => "not measured",
            },
        })
    });
    json!({
        "verdict": verdict,
        "frame_p50_iterations_per_second": { "alone": m_alone, "with_utility_service": m_with },
        "frame_slowdown_with_utility_service": slowdown,
        "in_the_noise": !beyond,
        "background": background,
        "orientation": orientation,
        "rule": "utility if the 8 frame threads slow by at most 3 % beside the 4 service threads; otherwise background, if background threads progress (at least one slice a second); the number of service workers is not decided here",
    })
}

fn bridled(a5: &Value) -> Value {
    let Some(runs) = a5["runs"].as_array() else {
        return not_measured("A5 did not run, or part A had no reference speeds");
    };
    let mut seen = Vec::new();
    let mut needs_detection = false;
    for run in runs {
        let Some(mix) = run["result"]["runs"]
            .as_array()
            .and_then(|r| r.iter().find(|x| x["mode"] == "mix-utility"))
        else {
            continue;
        };
        let frame = &mix["roles"]["frame"];
        let all_interactive = frame["classes_read_at_end"]
            .as_array()
            .is_some_and(|c| !c.is_empty() && c.iter().all(|x| x == "interactive"));
        let at_efficiency_speed =
            frame["classification"][0]["pooled_median_is_performance"] == json!(false);
        needs_detection |= all_interactive && at_efficiency_speed;
        seen.push(json!({
            "bridle": run["bridle"],
            "frame_classes_read_at_end": frame["classes_read_at_end"],
            "frame_performance_share": frame["classification"][0]["performance_share"],
            "frame_pooled_p10_iterations_per_second": frame["pooled_iterations_per_second"]["p10"],
            "frame_speed_is_that_of_efficiency_cores": at_efficiency_speed,
        }));
    }
    if seen.is_empty() {
        return not_measured("A5 has no mix-utility run");
    }
    json!({
        "verdict": if needs_detection {
            "the threads still read interactive while running at the speed of the efficiency cores: the design adds the detection of a bridled process to the facts it reads"
        } else {
            "the class read back shows the bridle (or the speed does not fall): reading the class back is enough"
        },
        "runs": seen,
    })
}

/// The cases of part B of `primitive` and `pair`.
fn cases<'a>(b: &'a Value, primitive: &'a str, pair: &'a str) -> impl Iterator<Item = &'a Value> {
    b["cases"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(move |c| c["primitive"] == primitive && c["pair"] == pair)
}

/// The case of part B of `std-park` frame to frame, asleep `asleep_us`.
fn park_frame_case(b: &Value, asleep_us: u64) -> Option<&Value> {
    cases(b, "std-park", "frame-frame").find(|c| c["asleep_us"].as_u64() == Some(asleep_us))
}

fn spin(b: &Value, p: &Params) -> Value {
    if b.is_null() {
        return not_measured("part B did not run");
    }
    let park: Vec<&Value> = PAIRS
        .into_iter()
        .flat_map(|pair| cases(b, "std-park", pair))
        .collect();
    if park.is_empty() {
        return not_measured("part B has no case of std-park");
    }
    let worst_call_p99 = park
        .iter()
        .filter_map(|c| c["result"]["call_ns"]["p99"].as_f64())
        .fold(0.0, f64::max);
    let allocating = park.iter().any(|c| {
        c["result"]["allocations_per_wake"]
            .as_f64()
            .is_none_or(|a| a > 0.0)
    });
    let primitive = if worst_call_p99 <= WAKE_CALL_P99_NS && !allocating {
        "B1 (std::thread::park): it holds 5 µs at p99 on the waker's side, without allocation"
    } else {
        "B1 exceeds 5 µs at p99 or allocates: the design says so and the question becomes a boundary-crate case (DEC-083); nothing is decided here"
    };
    let cap_ns = 1e9 / p.real("FRAME_RATE") / p.real("SPIN_FRACTION_DENOMINATOR");
    let frame_p99 = park_frame_case(b, REFERENCE_SLEEP_US)
        .and_then(|c| c["result"]["latency_ns"]["p99"].as_f64());
    let cap = match frame_p99 {
        Some(p99) if cap_ns > p99 => {
            json!({ "verdict": "the cap (1/256 of the frame period at 120 per second) is above the p99 of a wake: 1/256 stays", "cap_ns": cap_ns, "wake_latency_p99_ns": p99 })
        }
        Some(p99) => {
            json!({ "verdict": "the cap is under the p99 of a wake: the default of tasks.spin_before_sleep_max_fraction becomes 1/128", "cap_ns": cap_ns, "wake_latency_p99_ns": p99 })
        }
        None => not_measured("no std-park frame-frame case asleep 1 ms"),
    };
    let service_p50 = cases(b, "std-park", "frame-service")
        .filter_map(|c| c["result"]["latency_ns"]["p50"].as_f64())
        .fold(f64::NAN, f64::max);
    let service = if service_p50.is_nan() {
        not_measured("no std-park frame-service case")
    } else {
        json!({
            "verdict": if service_p50 > SERVICE_WAKE_P50_NS { "the wake of a service worker exceeds 1 ms at p50: service workers spin (ratio 1)" } else { "0: service workers do not spin" },
            "worst_p50_latency_ns_over_the_sleeps": service_p50,
        })
    };
    json!({
        "primitive": { "verdict": primitive, "worst_call_p99_ns": worst_call_p99, "allocates": allocating },
        "rotation_cap": cap,
        "service_spin": service,
        "reading": "the cap is read against the frame-to-frame wake asleep 1 ms (the sleep of B4); the other sleeps are in the result",
    })
}

fn wake_policy(b: &Value) -> Value {
    let find = |policy: &str| {
        b["bursts"]
            .as_array()?
            .iter()
            .find(|x| x["policy"] == policy && x["sleepers"].as_u64() == Some(CHAIN_SLEEPERS))
    };
    let (Some(burst), Some(chain)) = (find("burst"), find("chain")) else {
        return not_measured("part B has no burst of 7 sleepers");
    };
    let figure = |x: &Value, key: &str| x["result"]["all_running_ns"][key].as_f64();
    let (Some(mb), Some(ib), Some(mc), Some(ic)) = (
        figure(burst, "p50"),
        figure(burst, "iqr"),
        figure(chain, "p50"),
        figure(chain, "iqr"),
    ) else {
        return not_measured("the bursts lack their figures");
    };
    let beyond = past_noise(mb, mc, ib, ic);
    let verdict = if !beyond {
        "in the noise: fallback, chain"
    } else if mc <= CHAIN_OVER_BURST * mb {
        "chain"
    } else {
        "burst, up to the number of tasks pushed"
    };
    json!({
        "verdict": verdict,
        "all_running_p50_ns": { "burst": mb, "chain": mc },
        "chain_over_burst": mc / mb,
        "in_the_noise": !beyond,
        "rule": "chain if 7 workers run at most 20 % later than when woken all at once",
    })
}

fn calibration(b4: &Value, b: &Value) -> Value {
    let Some(calm) = b4["calm"].as_array() else {
        return not_measured("B4 did not run");
    };
    let b1 = park_frame_case(b, REFERENCE_SLEEP_US)
        .and_then(|c| c["result"]["latency_ns"]["p50"].as_f64());
    let per_round_trips = |starts: &[Value], index: usize| {
        let values: Vec<&Value> = starts
            .iter()
            .filter_map(|s| s["calibrations"].get(index))
            .collect();
        let total = values.len();
        let fallback = values
            .iter()
            .filter(|v| v["used_fallback"] == json!(true))
            .count();
        let within = b1.map(|m| {
            values
                .iter()
                .filter(|v| {
                    v["value_ns"]
                        .as_f64()
                        .is_some_and(|x| (x - m).abs() <= CALIBRATION_GAP * m)
                        && v["duration_ms"]
                            .as_f64()
                            .is_some_and(|d| d < CALIBRATION_MS)
                })
                .count()
        });
        let mut durations: Vec<f64> = values
            .iter()
            .filter_map(|v| v["duration_ms"].as_f64())
            .collect();
        durations.sort_by(f64::total_cmp);
        let mut found: Vec<f64> = values
            .iter()
            .filter_map(|v| v["value_ns"].as_f64())
            .collect();
        found.sort_by(f64::total_cmp);
        let p10_gap = b1.map(|m| {
            values
                .iter()
                .filter_map(|v| v["fallback_percentile_ns"].as_f64())
                .map(|x| x - m)
                .collect::<Vec<_>>()
        });
        json!({
            "round_trips": values.first().map(|v| v["round_trips"].clone()),
            "starts": total,
            "share_within_30_percent_of_b1_and_under_20_ms": within.map(|w| w as f64 / total.max(1) as f64),
            "share_using_the_fallback_percentile": fallback as f64 / total.max(1) as f64,
            "value_ns": { "p50": quantile(&found, 0.5), "min": found.first(), "max": found.last() },
            "duration_ms": { "p50": quantile(&durations, 0.5), "p90": quantile(&durations, 0.9), "max": durations.last() },
            "fallback_percentile_minus_b1_ns": p10_gap,
        })
    };
    let calm_first = per_round_trips(calm, 0);
    let calm_second = per_round_trips(calm, 1);
    let loaded = b4["loaded"]
        .as_array()
        .map(|l| json!([per_round_trips(l, 0), per_round_trips(l, 1)]));
    let holds = |x: &Value| {
        x["share_within_30_percent_of_b1_and_under_20_ms"]
            .as_f64()
            .is_some_and(|s| s >= CALIBRATION_SHARE)
    };
    let verdict = if b1.is_none() {
        "not measured: part B gave no std-park frame-frame median asleep 1 ms to compare with"
    } else if holds(&calm_first) {
        "the calibration is kept (200 round trips)"
    } else if holds(&calm_second) {
        "the design moves to 400 round trips"
    } else {
        "neither 200 nor 400 round trips hold: the design says so by amendment"
    };
    json!({
        "verdict": verdict,
        "b1_median_latency_ns_asleep_1_ms": b1,
        "calm": [calm_first, calm_second],
        "loaded": loaded,
        "reading": "the value compared is the one before the cap (the cap would hide the gap); the order of the round trips is that of the setting",
        "rule": "kept if, on a calm machine, it falls within ±30 % of B1's median in 90 % of the starts and lasts under 20 ms; otherwise 400 round trips; otherwise an amendment",
    })
}

fn queues(c: &Value) -> Value {
    let Some(c1) = c["c1_worker_and_stealers"].as_array() else {
        return not_measured("part C did not run");
    };
    let c1_allocates = c1
        .iter()
        .filter(|x| {
            x["items_per_frame"]
                .as_u64()
                .is_some_and(|n| n >= STEADY_ALLOCATION_FROM)
        })
        .all(|x| {
            x["allocations_steady"]["frames_with_allocations"]
                .as_u64()
                .is_some_and(|f| f > 0)
        });
    let c1_large = c1.iter().any(|x| {
        x["items_per_frame"]
            .as_u64()
            .is_some_and(|n| n >= STEADY_ALLOCATION_FROM)
    });
    let c2 = c["c2_injector"].as_array();
    let c2_allocates = c2.is_some_and(|runs| {
        !runs.is_empty()
            && runs.iter().all(|x| {
                x["allocations_per_1000_items"]
                    .as_f64()
                    .is_some_and(|a| a > 0.0)
            })
    });
    let own_queues = c1_large && c1_allocates && c2_allocates;
    let by_items: Vec<Value> = c1
        .iter()
        .map(|x| {
            json!({
                "items_per_frame": x["items_per_frame"],
                "frames_with_allocations": x["allocations_steady"]["frames_with_allocations"],
                "allocations_per_frame_mean": x["allocations_steady"]["per_frame"]["mean"],
            })
        })
        .collect();
    let c2_by_producers: Vec<Value> = c2
        .into_iter()
        .flatten()
        .map(|x| json!({ "producers": x["producers"], "allocations_per_1000_items": x["allocations_per_1000_items"] }))
        .collect();
    let thresholds: Vec<Value> = c1
        .iter()
        .map(|x| {
            let push = x["push_ns_per_item"]["p50"].as_f64();
            let pop = x["pop_ns_per_item"]["p50"].as_f64();
            let steal = x["steal_success_ns"]["p50"].as_f64();
            json!({
                "items_per_frame": x["items_per_frame"],
                "push_plus_pop_p50_ns": push.zip(pop).map(|(a, b)| a + b),
                "steal_success_p50_ns": steal,
                "engine_queue_at_most_push_plus_pop_ns": push.zip(pop).map(|(a, b)| (a + b) * QUEUE_THRESHOLD),
                "engine_queue_at_most_steal_ns": steal.map(|s| s * QUEUE_THRESHOLD),
            })
        })
        .collect();
    let c3_runs = c["c3_array_queue"]["runs"].as_array();
    let most = c3_runs.and_then(|runs| {
        runs.iter()
            .max_by_key(|x| x["producers"].as_u64().unwrap_or(0))
    });
    let c3 = most.map(|x| {
        let worst = x["push_ns"]["p999"].as_f64()
            .unwrap_or(0.0)
            .max(x["pop_item_ns"]["p999"].as_f64().unwrap_or(0.0));
        json!({
            "producers": x["producers"],
            "worst_p999_ns_of_push_and_pop": worst,
            "verdict": if worst > QUEUE_P999_NS {
                "above 20 µs: the design adds a global queue per family of workers and cuts the producers sharing one"
            } else {
                "the bounded queue is kept"
            },
        })
    });
    json!({
        "verdict": if own_queues {
            "the work-stealing queue and the injector allocate in steady state: the design keeps its own fixed queue and its bounded global queue"
        } else {
            "no steady allocation where the demand expected one: crossbeam-deque is a candidate again for the local queue, to be decided by the announced bench"
        },
        "c1_allocates_in_steady_state_for_64_items_and_more": c1_allocates && c1_large,
        "c2_allocates_for_every_producer_count": c2_allocates,
        "c1_steady_allocations": by_items,
        "c2_allocations": c2_by_producers,
        "thresholds_for_bench_ordonnanceur": thresholds,
        "c3": c3,
    })
}

/// The figures of `load` in a part D run.
fn load_of<'a>(run: &'a Value, load: &str) -> Option<&'a Value> {
    run["loads"].as_array()?.iter().find(|l| l["load"] == load)
}

fn speed_bar(d: &Value) -> Value {
    let Some(runs) = d["runs"].as_array() else {
        return not_measured("part D did not run");
    };
    let (sequential, parallel): (Vec<&Value>, Vec<&Value>) =
        runs.iter().partition(|r| r["candidate"] == "sequential");
    let sequential = sequential.first().copied();
    let mut counts: Vec<u64> = parallel
        .iter()
        .filter_map(|r| r["threads"].as_u64())
        .collect();
    counts.sort_unstable();
    counts.dedup();
    let mut bars = Vec::new();
    for load in LOADS {
        for &t in &counts {
            let entries: Vec<(String, f64, f64, f64)> = parallel
                .iter()
                .filter(|r| r["threads"].as_u64() == Some(t))
                .filter_map(|r| {
                    let l = load_of(r, load)?;
                    Some((
                        r["candidate"].as_str()?.to_owned(),
                        l["frame_ns"]["p50"].as_f64()?,
                        l["frame_ns"]["p99"].as_f64()?,
                        l["allocations_per_frame"]["mean"]
                            .as_f64()
                            .unwrap_or(f64::NAN),
                    ))
                })
                .collect();
            if entries.is_empty() {
                continue;
            }
            let best_p50 = entries.iter().min_by(|a, b| a.1.total_cmp(&b.1));
            let best_p99 = entries.iter().min_by(|a, b| a.2.total_cmp(&b.2));
            bars.push(json!({
                "load": load,
                "threads": t,
                "best_p50": best_p50.map(|e| json!({ "candidate": e.0, "frame_ns": e.1 })),
                "best_p99": best_p99.map(|e| json!({ "candidate": e.0, "frame_ns": e.2 })),
                "allocations_per_frame_mean": entries.iter().map(|e| json!({ "candidate": e.0, "mean": e.3 })).collect::<Vec<_>>(),
            }));
        }
    }
    let efficiency: Vec<Value> = parallel
        .iter()
        .filter(|r| r["threads"].as_u64() == Some(AT_THREADS))
        .flat_map(|&r| {
            LOADS.into_iter().filter_map(move |load| {
                let own = load_of(r, load)?["frame_ns"]["p50"].as_f64()?;
                let alone = load_of(sequential?, load)?["frame_ns"]["p50"].as_f64()?;
                Some(json!({
                    "candidate": r["candidate"],
                    "load": load,
                    "efficiency_at_8_threads": alone / own / AT_THREADS as f64,
                }))
            })
        })
        .collect();
    json!({
        "verdict": "published: the engine's scheduler must do at least as well as the best candidate on D1 to D4 (p50 and p99), with zero allocation per frame, in the announced bench",
        "bars": bars,
        "efficiency": efficiency,
    })
}

fn reread(e: &Value) -> Value {
    let costs = &e["costs"];
    if costs.is_null() {
        return not_measured("part E did not run");
    }
    let full = costs["full_reread"]["microseconds"]["p99"].as_f64();
    let key = costs["sysctl_perflevel0_logicalcpu"]["microseconds"]["p99"].as_f64();
    let verdict = match (full, key) {
        (Some(f), _) if f <= REREAD_P99_US => "2000 ms, the full reading",
        (_, Some(k)) if k <= REREAD_P99_US => {
            "2000 ms for hw.perflevel0.logicalcpu alone; the rest on command"
        }
        (Some(_), Some(_)) => "10000 ms",
        _ => "not measured",
    };
    json!({
        "verdict": verdict,
        "full_reread_p99_us": full,
        "perflevel0_logicalcpu_p99_us": key,
        "rule": "2000 ms if the full reading costs at most 50 µs at p99; otherwise hw.perflevel0.logicalcpu alone at that cadence; if even it costs more than 50 µs, 10000 ms",
    })
}

fn low_power(e2: &Value) -> Value {
    if e2.is_null() {
        return not_measured("E2 runs by a command of its own, the low power mode on (README.md)");
    }
    let now = &e2["topology"]["values"];
    let before = &e2["main_values"];
    let keys = [
        "hw.perflevel0.logicalcpu",
        "hw.perflevel0.logicalcpu_max",
        "hw.perflevel1.logicalcpu",
    ];
    let compared: Vec<Value> = keys
        .iter()
        .map(|k| json!({ "key": k, "main": before[k], "low_power": now[k] }))
        .collect();
    let active = (
        &before["energy"]["active_processors"],
        &now["energy"]["active_processors"],
    );
    let changed =
        !before.is_null() && (keys.iter().any(|k| before[k] != now[k]) || active.0 != active.1);
    json!({
        "verdict": if before.is_null() {
            "the main result was not found: the values are published without comparison"
        } else if changed {
            "the low power mode changes the cores available: the reread follows it"
        } else {
            "the low power mode does not change the number of cores available: the design says so, and the reread keeps the thermal state for the log"
        },
        "low_power_mode_read": now["energy"]["low_power_mode"],
        "compared": compared,
        "active_processors": { "main": active.0, "low_power": active.1 },
    })
}

fn weight(f: &Value) -> Value {
    let Some(variants) = f["variants"].as_array() else {
        return not_measured("part F did not run");
    };
    let cold = |name: &str| {
        variants
            .iter()
            .find(|v| v["variant"].as_str().is_some_and(|n| n.starts_with(name)))
            .and_then(|v| v["cold_build_seconds"]["p50"].as_f64())
    };
    let added = cold("c-").zip(cold("a-")).map(|(c, a)| c - a);
    json!({
        "verdict": match added {
            Some(s) if s > WEIGHT_COLD_SECONDS => "the dependencies add more than 3 s to a cold build: the design signals it in the report of P1",
            Some(_) => "published",
            None => "not measured",
        },
        "cold_seconds_added_by_c_over_a_p50": added,
        "cold_seconds_added_by_b_over_a_p50": cold("b-").zip(cold("a-")).map(|(b, a)| b - a),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_noise_rule_is_twice_the_larger_interquartile_range() {
        assert!(!past_noise(10.0, 12.0, 1.0, 0.5));
        assert!(past_noise(10.0, 12.5, 1.0, 0.5));
    }

    fn mode(mode: &str, threads: u64, share: f64, p10: f64, iqr: f64) -> Value {
        json!({ "mode": mode, "threads": threads, "roles": { "thread": {
            "classification": [{ "performance_share": share }],
            "pooled_iterations_per_second": { "p10": p10, "iqr": iqr },
        }}})
    }

    #[test]
    fn q_s1_publishes_and_keeps_interactive() {
        let a = json!({ "method_operative": true, "runs": [
            mode("interactive", 8, 0.9, 100.0, 1.0),
            mode("round-robin-47", 8, 0.95, 120.0, 1.0),
        ]});
        let v = frame_class(&a);
        assert_eq!(v["round_robin_meets_the_demand_condition"], true);
        let a = json!({ "method_operative": true, "runs": [
            mode("interactive", 8, 0.9, 100.0, 15.0),
            mode("round-robin-47", 8, 0.95, 120.0, 1.0),
        ]});
        assert_eq!(frame_class(&a)["in_the_noise"], true);
        assert_eq!(
            frame_class(&json!({ "method_operative": false }))["verdict"]
                .as_str()
                .map(|v| v.starts_with("method inoperative")),
            Some(true)
        );
    }

    fn frame_run(mode: &str, p50: f64, iqr: f64, progress: f64) -> Value {
        json!({ "mode": mode, "threads": 12, "roles": {
            "frame": { "pooled_iterations_per_second": { "p50": p50, "iqr": iqr } },
            "service": { "least_slices_per_second": progress },
        }})
    }

    #[test]
    fn q_s2_reads_each_mix_against_the_run_before_it() {
        let a = json!({ "method_operative": true, "runs": [
            frame_run("frame-alone", 100.0, 0.1, 0.0),
            frame_run("mix-utility", 98.0, 0.1, 0.0),
            frame_run("frame-alone", 100.0, 0.1, 0.0),
            frame_run("mix-background", 99.0, 0.1, 2.0),
        ]});
        assert_eq!(service_class(&a)["verdict"], "utility");
        let a = json!({ "method_operative": true, "runs": [
            frame_run("frame-alone", 100.0, 0.1, 0.0),
            frame_run("mix-utility", 90.0, 0.1, 0.0),
            frame_run("frame-alone", 100.0, 0.1, 0.0),
            frame_run("mix-background", 99.0, 0.1, 2.0),
        ]});
        assert_eq!(service_class(&a)["verdict"], "background");
    }

    #[test]
    fn q_s4_chain_or_burst() {
        let burst = |policy: &str, p50: f64| json!({ "policy": policy, "sleepers": 7, "result": { "all_running_ns": { "p50": p50, "iqr": 1.0 } } });
        let b = json!({ "bursts": [burst("burst", 100.0), burst("chain", 115.0)] });
        assert_eq!(wake_policy(&b)["verdict"], "chain");
        let b = json!({ "bursts": [burst("burst", 100.0), burst("chain", 130.0)] });
        assert_eq!(
            wake_policy(&b)["verdict"],
            "burst, up to the number of tasks pushed"
        );
        assert_eq!(wake_policy(&json!({}))["verdict"], "not measured");
    }

    #[test]
    fn q_s7_cadence() {
        let e = |full: f64, key: f64| {
            json!({ "costs": {
                "full_reread": { "microseconds": { "p99": full } },
                "sysctl_perflevel0_logicalcpu": { "microseconds": { "p99": key } },
            }})
        };
        assert_eq!(
            reread(&e(10.0, 5.0))["verdict"],
            "2000 ms, the full reading"
        );
        assert_eq!(
            reread(&e(60.0, 5.0))["verdict"]
                .as_str()
                .map(|v| v.contains("alone")),
            Some(true)
        );
        assert_eq!(reread(&e(60.0, 55.0))["verdict"], "10000 ms");
    }

    #[test]
    fn quantiles() {
        assert_eq!(quantile(&[1.0, 2.0, 3.0, 4.0], 0.5), 2.5);
        assert!(quantile(&[], 0.5).is_nan());
    }
}
