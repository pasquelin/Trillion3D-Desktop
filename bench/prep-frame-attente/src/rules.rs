//! The figures each question of the demand reads (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`,
//! « Questions et règles de décision »), set against its thresholds. The thresholds are the
//! demand's, not settings: changing one would change the question. The bench gives the figures
//! and says whether each threshold is met; the architect of `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` decides.

use crate::drift::{DELAYS_GROW, DELAYS_SHRINK};
use crate::fields;
use crate::second_pass::Way;
use crate::settings::{CONDUCTOR_STATES, Settings, WAKER_STATES};
use bench_runner::{
    BELOW_THE_CLOCK, Gap, NANOS_PER_MILLI, NANOS_PER_SECOND, ONE_STEP_FACTOR, noise_gap,
    noise_gap_of_means, noise_iqrs, noise_rule_text_with_the_clock,
};
use serde_json::{Value, json};

/// The rule of the latency of B1, as its verdict writes it: p99 at most 50 µs.
const LATENCY_HELD: &str = "latency_p99_at_most_50_us";
/// The gate of B1 on the cost of a wake of a sleeping thread (1 µs at most), as published.
const COST_ASLEEP_HELD: &str = "cost_asleep_at_most_1_us";
/// The gate of B1 on the cost of a wake of a thread awake (50 ns at most), as published.
const COST_AWAKE_HELD: &str = "cost_awake_at_most_50_ns";

/// Q-W1: the deadlines the rule reads, 1 to 33 ms (33.333 ms written in whole nanoseconds).
const WINDOW_NS: (u64, u64) = (1_000_000, 33_333_334);
/// Q-W1: the relative deadlines of the demand in that window, each of which the rule needs.
const RULE_RELATIVE_NS: [u64; 5] = [1_000_000, 4_000_000, 8_333_333, 16_666_667, 33_333_333];
/// Q-W1: the grids each of which the rule needs (their steps, 33.3 to 4.2 ms, fall in the
/// window): the demand's, and 30 Hz, the longest wait of the window and with 60 Hz the worst case
/// (`002-boucle-d-image` A22.6).
const RULE_GRID_HZ: [u64; 5] = [30, 60, 120, 144, 240];
/// Q-W1: the margins of W3 the demand asks for, in microseconds: a margin of the rule that did
/// not run, under the smallest one that meets it, leaves that smallest margin not measured.
const RULE_MARGINS_US: [u64; 5] = [25, 50, 100, 200, 500];
/// Q-W1: the loads the rule reads.
const Q_W1_LOADS: [&str; 2] = ["A-repos", "A-charge"];
/// The loads the budget of each form reads: those of Q-W1 and the saturated cores
/// (`002-boucle-d-image` A22.7, A22.8: under the loads of the bench).
const BUDGET_LOADS: [&str; 3] = ["A-repos", "A-charge", "A-charge-12"];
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
/// The noise rule as the result publishes it (`result.noise_rule`): one rule, of bench/shared,
/// in its words, under two names: `noise_gap` for medians (the clock's case), `noise_gap_of_means`
/// for Q-W4's means (no clock's case).
pub fn noise_rule() -> String {
    format!(
        "{}; {ONE_STEP_FACTOR} steps being one step at most in whole nanoseconds, the step read in the same launch: for the drift of part A and the threads of part D (the timed program) and the classes of part A; the same rule under its second name, noise_gap_of_means, for Q-W4's means (no clock's case: a mean falls between the steps, true to a small share of one), Q-W4: between the lowest means less the clock",
        noise_rule_text_with_the_clock()
    )
}
/// Q-W5: the time threshold of C-5
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` §3.10): 1
/// ms of CPU per second.
const C5_CPU_NS_PER_SECOND: f64 = 1_000_000.0;
/// Q-W5: the period of part C at one wake per second, the most C-5 allows the whole process
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` §3.10): the
/// time threshold is tenable if this period costs no more than `C5_CPU_NS_PER_SECOND`. The
/// demand's, like the thresholds: not a setting.
const C5_PERIOD_NS: u64 = NANOS_PER_SECOND;
/// Q-W7: the publication of 10⁶ entities on the frame workers.
const Q_W7_ENTITIES: u64 = 1_000_000;
const PUBLICATION_NS: f64 = 1_500_000.0;

fn f(v: &Value) -> Option<f64> {
    v.as_f64()
}

/// The series of one launch of the timed program.
fn launch_series(launch: &Value) -> Vec<&Value> {
    launch["result"][fields::SERIES]
        .as_array()
        .into_iter()
        .flatten()
        .collect()
}

/// The series of part A, each with its load.
fn a_series(a: &[Value]) -> Vec<(&str, &Value)> {
    a.iter()
        .flat_map(|launch| {
            let load = launch["result"][fields::LOAD].as_str().unwrap_or("");
            launch_series(launch).into_iter().map(move |s| (load, s))
        })
        .collect()
}

/// The deadline of a series in ns: the relative deadline, or the step of a grid.
fn deadline_ns(s: &Value) -> Option<u64> {
    s[fields::DEADLINE_NS]
        .as_u64()
        .or_else(|| s[fields::STEP_NS].as_u64())
}

fn in_window(s: &Value) -> bool {
    deadline_ns(s).is_some_and(reads_the_deadline)
}

/// Whether Q-W1 reads a wait of `deadline_ns`, a relative deadline or the step of a grid: in its
/// window, 1 to 33 ms.
pub fn reads_the_deadline(deadline_ns: u64) -> bool {
    (WINDOW_NS.0..=WINDOW_NS.1).contains(&deadline_ns)
}

/// The worst of a percentile over series, with the series that gave it.
fn worst<'a>(series: &[(&'a str, &'a Value)], key: &str) -> Value {
    series
        .iter()
        .filter_map(|(load, s)| f(&s[fields::LATENESS_NS][key]).map(|v| (v, load, s)))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(Value::Null, |(v, load, s)| {
            json!({ "ns": v, fields::LOAD: load, fields::KIND: s[fields::KIND], fields::DEADLINE_NS: deadline_ns(s) })
        })
}

/// Every answer known and true: `Some(true)`; one false: `Some(false)`; otherwise unknown.
fn all_known(items: impl IntoIterator<Item = Option<bool>>) -> Option<bool> {
    let mut unknown = false;
    for item in items {
        match item {
            Some(false) => return Some(false),
            None => unknown = true,
            Some(true) => {}
        }
    }
    (!unknown).then_some(true)
}

/// The deadlines and grids of the rule that `form` lacks on one of `loads`.
fn missing(all: &[(&str, &Value)], form: &str, loads: &[&str]) -> Vec<Value> {
    let has = |load: &str, test: &dyn Fn(&Value) -> bool| {
        all.iter()
            .any(|(l, s)| *l == load && s[fields::FORM] == form && test(s))
    };
    let mut out = Vec::new();
    for &load in loads {
        for d in RULE_RELATIVE_NS {
            if !has(load, &|s| {
                s[fields::KIND] == fields::RELATIVE && s[fields::DEADLINE_NS] == d
            }) {
                out.push(json!({ fields::LOAD: load, fields::KIND: fields::RELATIVE, fields::DEADLINE_NS: d }));
            }
        }
        for hz in RULE_GRID_HZ {
            if !has(load, &|s| {
                s[fields::KIND] == fields::GRID && s[fields::GRID_HZ] == hz
            }) {
                out.push(
                    json!({ fields::LOAD: load, fields::KIND: fields::GRID, fields::GRID_HZ: hz }),
                );
            }
        }
    }
    out
}

/// The drift of a grid against the rule: only growing delays are an accumulation; unknown when
/// the grid has no verdict.
fn no_accumulation(s: &Value) -> Option<bool> {
    if s[fields::KIND] != fields::GRID {
        return Some(true);
    }
    s[fields::DRIFT][fields::VERDICT]
        .as_str()
        .map(|v| v != DELAYS_GROW)
}

/// The budget of Q-W1 read on every form (`002-boucle-d-image` A22.6 and A22.7), as published.
const BUDGET_RULE: &str = "the budget of Q-W1 read on every form of the class (002-boucle-d-image A22.6, A22.7, A22.8): on A-repos, A-charge and A-charge-12 (the saturated cores), p99 <= 250 us and p99.9 <= 1 ms for every deadline of 1 to 33 ms (relative and grid), no accumulation on the grids, and at most 2 % of a core at the step rate (the grid at that rate, the highest of the three loads); every deadline and grid of the rule needed, else not measured unless a known figure misses; the form that holds it at the least cost becomes the default (lot frame-attente-precise); none: the question goes to the maintainer";

/// A percentile of the lateness of a series at most `limit`; unknown when the figure is.
fn at_most(s: &Value, key: &str, limit: f64) -> Option<bool> {
    f(&s[fields::LATENESS_NS][key]).map(|v| v <= limit)
}

/// `test` on every series, with what the form lacks (`lacks`): not measured while it lacks one.
fn on_every_series(
    series: &[(&str, &Value)],
    lacks: &[Value],
    test: impl Fn(&Value) -> Option<bool>,
) -> Option<bool> {
    all_known(
        series
            .iter()
            .map(|(_, s)| test(s))
            .chain([lacks.is_empty().then_some(true)]),
    )
}

/// The share of a core of form `id` on the grid at the step rate, the highest of `loads`; unknown
/// when that grid was not run on one.
fn cost_at_step_rate(
    all: &[(&str, &Value)],
    id: &str,
    step_rate: u64,
    loads: &[&str],
) -> Option<f64> {
    loads
        .iter()
        .map(|load| {
            all.iter()
                .find(|(l, x)| {
                    l == load
                        && x[fields::FORM] == id
                        && x[fields::GRID_HZ].as_u64() == Some(step_rate)
                })
                .and_then(|(_, x)| f(&x[fields::CPU_SHARE_OF_A_CORE]))
        })
        .collect::<Option<Vec<f64>>>()
        .and_then(|c| c.into_iter().reduce(f64::max))
}

/// The budget of Q-W1 on the series `series` of form `id` (in the window, on [`BUDGET_LOADS`]),
/// `all` the series of every load: its worst 95th, 99th and 99.9th percentiles, what it lacks,
/// each gate, and whether it holds.
fn budget(all: &[(&str, &Value)], series: &[(&str, &Value)], id: &str, step_rate: u64) -> Value {
    let lacks = missing(all, id, &BUDGET_LOADS);
    let p99 = on_every_series(series, &lacks, |s| at_most(s, fields::P99, W1_P99_NS));
    let p99_9 = on_every_series(series, &lacks, |s| at_most(s, fields::P99_9, W1_P99_9_NS));
    let drift = on_every_series(series, &lacks, no_accumulation);
    let cost = cost_at_step_rate(all, id, step_rate, &BUDGET_LOADS);
    let cost_holds = cost.map(|c| c <= W3_CPU_SHARE);
    json!({
        fields::FORM: id,
        "worst_p95": worst(series, fields::P95),
        "worst_p99": worst(series, fields::P99),
        "worst_p99_9": worst(series, fields::P99_9),
        "missing": lacks,
        "p99_at_most_250_us": p99,
        "p99_9_at_most_1_ms": p99_9,
        "no_accumulation": drift,
        "cpu_share_of_a_core_at_step_rate": cost,
        "cpu_at_most_2_percent": cost_holds,
        "holds": all_known([p99, p99_9, drift, cost_holds]),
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
            .filter(|(_, s)| s[fields::FORM] == form)
            .copied()
            .collect()
    };
    let w1 = of(fields::W1);
    let w1_missing = missing(&all, fields::W1, &Q_W1_LOADS);
    // A load, a deadline or a grid missing, or a figure unknown (a 99.9th percentile under a
    // thousand waits, a grid with no drift verdict): not measured, unless a figure misses.
    let w1_holds = on_every_series(&w1, &w1_missing, |s| {
        all_known([
            at_most(s, fields::P99, W1_P99_NS),
            at_most(s, fields::P99_9, W1_P99_9_NS),
            no_accumulation(s),
        ])
    });
    let grids_by = |verdict: Option<&str>| {
        w1.iter()
            .filter(|(_, s)| {
                s[fields::KIND] == fields::GRID
                    && s[fields::DRIFT][fields::VERDICT].as_str() == verdict
            })
            .count()
    };
    let mut margins: Vec<(u64, String)> = read
        .iter()
        .filter_map(|(_, s)| s[fields::FORM].as_str())
        .filter_map(|id| {
            id.strip_prefix(fields::W3)
                .and_then(|m| m.parse().ok())
                .map(|m| (m, id.to_owned()))
        })
        .collect();
    margins.sort_unstable();
    margins.dedup();
    let w3: Vec<(Option<bool>, Value)> = margins
        .iter()
        .map(|(margin, id)| {
            let series = of(id);
            let lacks = missing(&all, id, &Q_W1_LOADS);
            let p99_holds =
                on_every_series(&series, &lacks, |s| at_most(s, fields::P99, W3_P99_NS));
            let cost_max = cost_at_step_rate(&all, id, s.steps_per_second, &Q_W1_LOADS);
            let cost_holds = cost_max.map(|c| c <= W3_CPU_SHARE);
            let holds = all_known([p99_holds, cost_holds]);
            let row = json!({
                fields::FORM: id,
                "margin_us": margin,
                "worst_p99": worst(&series, fields::P99),
                "missing": lacks,
                "p99_at_most_50_us": p99_holds,
                "cpu_share_of_a_core_at_step_rate": cost_max,
                "cpu_at_most_2_percent": cost_holds,
                "holds": holds,
            });
            (holds, row)
        })
        .collect();
    let budget_read: Vec<(&str, &Value)> = all
        .iter()
        .filter(|(load, s)| BUDGET_LOADS.contains(load) && in_window(s))
        .copied()
        .collect();
    let mut ids: Vec<&str> = budget_read
        .iter()
        .filter_map(|(_, s)| s[fields::FORM].as_str())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let budget_by_form: Vec<Value> = ids
        .into_iter()
        .map(|id| {
            let series: Vec<(&str, &Value)> = budget_read
                .iter()
                .filter(|(_, s)| s[fields::FORM] == id)
                .copied()
                .collect();
            budget(&all, &series, id, s.steps_per_second)
        })
        .collect();
    // The smallest margin that meets the rule, once every smaller one is known to miss it;
    // `None` (not measured) when a smaller one is unknown, when a smaller margin of the rule was
    // not run (every margin of the rule, when none run meets it), or when no margin was run.
    let first_not_known_to_miss = w3.iter().find(|(holds, _)| *holds != Some(false));
    let under = first_not_known_to_miss
        .and_then(|(_, row)| row["margin_us"].as_u64())
        .unwrap_or(u64::MAX);
    let not_run: Vec<String> = RULE_MARGINS_US
        .into_iter()
        .filter(|m| *m < under && margins.iter().all(|(ran, _)| ran != m))
        .map(|m| format!("W3-{m}"))
        .collect();
    let smallest: Option<Option<Value>> = match first_not_known_to_miss {
        _ if !not_run.is_empty() => None,
        Some((Some(true), row)) => Some(Some(row[fields::FORM].clone())),
        Some(_) => None,
        None => (!w3.is_empty()).then_some(None),
    };
    let reading = match (w1_holds, &smallest) {
        (None, _) => {
            "not measured: W1 lacks a load, a deadline or a grid of the rule, or one of its figures is unknown (see w1.missing, the 99.9th percentiles and the drifts)".to_owned()
        }
        (Some(true), _) => "W1 meets the rule".to_owned(),
        (Some(false), Some(Some(_))) => {
            "W1 misses the rule; the smallest W3 margin that meets it is named".to_owned()
        }
        (Some(false), None) if w3.is_empty() => {
            "W1 misses the rule; no W3 margin was run, so whether one meets it is not measured".to_owned()
        }
        (Some(false), None) if !not_run.is_empty() => format!(
            "W1 misses the rule; whether a W3 margin meets it is not measured: {} not run, {}",
            not_run.join(", "),
            if first_not_known_to_miss.is_some() {
                "under the smallest margin run not known to miss it"
            } else {
                "and every margin run misses it"
            }
        ),
        (Some(false), None) => {
            "W1 misses the rule; whether a W3 margin meets it is not measured (a deadline, the grid at the step rate or a figure is missing for a margin)".to_owned()
        }
        (Some(false), Some(None)) => {
            "W1 misses the rule and no W3 margin meets it: an open defect, not a limit (002-boucle-d-image A22.6); budget_by_form says which form of this class holds the budget; none: the question goes to the maintainer, with the figures".to_owned()
        }
    };
    json!({
        "rule": "W1 if, on A-repos and A-charge, p99 <= 250 us and p99.9 <= 1 ms for every deadline of 1 to 33 ms (relative and grid), and no accumulation on the grids; otherwise W3 with the smallest margin giving p99 <= 50 us, if its CPU cost at the step rate stays <= 2 % of a core; otherwise an open defect, not a limit: every form is read against the budget (budget_by_form), the one that holds it at the least cost becomes the default, and with none the question goes to the maintainer",
        "deadlines_of_the_rule": { "relative_ns": RULE_RELATIVE_NS, fields::GRID_HZ: RULE_GRID_HZ },
        "loads_read": Q_W1_LOADS
            .iter()
            .filter(|l| all.iter().any(|(load, _)| load == *l))
            .collect::<Vec<_>>(),
        "step_rate_hz": s.steps_per_second,
        "w1": {
            "worst_p99": worst(&w1, fields::P99),
            "worst_p99_9": worst(&w1, fields::P99_9),
            "missing": w1_missing,
            "grids_with_growing_delays": grids_by(Some(DELAYS_GROW)),
            "grids_with_shrinking_delays": grids_by(Some(DELAYS_SHRINK)),
            "grids_with_no_drift_verdict": grids_by(None),
            "holds": w1_holds,
        },
        "w3": w3.into_iter().map(|(_, row)| row).collect::<Vec<_>>(),
        "budget_rule": BUDGET_RULE,
        "budget_by_form": budget_by_form,
        "w3_margins_of_the_rule_us": RULE_MARGINS_US,
        "w3_margins_of_the_rule_not_run": not_run,
        "smallest_w3_meeting_the_rule": smallest.flatten(),
        "reading": reading,
    })
}

fn q_w2(a: &[Value]) -> Value {
    let full: Vec<(&str, &Value)> = a_series(a)
        .into_iter()
        .filter(|(load, s)| *load == "A-charge-12" && s[fields::FORM] == fields::W1)
        .collect();
    let over: Vec<Value> = full
        .iter()
        .filter(|(_, s)| f(&s[fields::LATENESS_NS][fields::P99]).is_some_and(|v| v > FULL_LOAD_P99_NS))
        .map(|(_, s)| json!({ fields::KIND: s[fields::KIND], fields::DEADLINE_NS: deadline_ns(s), "p99_ns": s[fields::LATENESS_NS][fields::P99] }))
        .collect();
    json!({
        "rule": "published; past p99 > 1 ms, the design notes that the conductor asks for the highest service class",
        "measured": !full.is_empty(),
        "worst_p99": worst(&full, fields::P99),
        "series_past_1_ms": over,
    })
}

/// The one corrected cost of a series of part B, read by Q-W3 and Q-W4: the mean of its
/// cheapest calls less the same mean of the empty clock pairs.
fn corrected_cost(s: &Value) -> Option<f64> {
    f(&s[fields::WAKER_COST_LOWEST_MEAN])
}

/// The corrected cost of a series of part B ([`corrected_cost`]) and the interquartile range of
/// its calls: the two figures Q-W3 and Q-W4 compare by the rule on means.
fn corrected_cost_iqr(s: &Value) -> Option<(f64, f64)> {
    Some((
        corrected_cost(s)?,
        f(&s[fields::WAKER_COST_NS][fields::IQR])?,
    ))
}

/// The share of the calls the corrected cost keeps, as the notes of Q-W3 and Q-W4 write it: the
/// share part B ran with, or "not measured" when part B did not run, as for the clock's tick.
fn kept_share(b: &Value) -> String {
    b["result"][fields::KEPT_PERCENT].as_u64().map_or_else(
        || "share (kept_percent: not measured)".to_owned(),
        |k| format!("{k} %"),
    )
}

/// The gates of Q-W3 read on the series of one wake: its latency and its two costs, each `None`
/// when one of its figures is missing; the states it did not run in; its figures as published.
struct Gates {
    latency: Option<bool>,
    cost_asleep: Option<bool>,
    cost_awake: Option<bool>,
    lacks: Vec<Value>,
    figures: Vec<Value>,
}

impl Gates {
    /// The gates of `wake` among `all`, the series of one launch of part B.
    fn of(all: &[&Value], wake: &str) -> Self {
        let series: Vec<&Value> = all
            .iter()
            .copied()
            .filter(|s| s[fields::WAKE] == wake)
            .collect();
        let asleep: Vec<&Value> = series
            .iter()
            .copied()
            .filter(|s| s[fields::CONDUCTOR] == fields::ASLEEP)
            .collect();
        let awake: Vec<&Value> = series
            .iter()
            .copied()
            .filter(|s| s[fields::CONDUCTOR] == fields::AWAKE)
            .collect();
        // A gate is read only on every figure of its series: one missing (`null`, a series with
        // no call), and the gate is not measured, never failed.
        let all_at_most = |list: &[&Value], read: &dyn Fn(&Value) -> Option<f64>, limit: f64| {
            if list.is_empty() {
                return None;
            }
            let figures: Option<Vec<f64>> = list.iter().map(|s| read(s)).collect();
            figures.map(|figures| figures.iter().all(|&v| v <= limit))
        };
        // The states of the rule the wake did not run in: any one missing, and the rule is not
        // measured.
        let lacks = WAKER_STATES
            .into_iter()
            .flat_map(|w| CONDUCTOR_STATES.into_iter().map(move |c| (w, c)))
            .filter(|&(w, c)| {
                !series
                    .iter()
                    .any(|s| s[fields::WAKER] == w && s[fields::CONDUCTOR] == c)
            })
            .map(|(w, c)| json!({ fields::WAKER: w, fields::CONDUCTOR: c }))
            .collect();
        let figures = series
            .iter()
            .map(|s| {
                json!({
                    fields::WAKER: s[fields::WAKER], fields::CONDUCTOR: s[fields::CONDUCTOR],
                    "latency_p99_ns": s[fields::LATENCY_NS][fields::P99],
                    fields::WAKER_COST_MEAN: s[fields::WAKER_COST_MEAN],
                    fields::WAKER_COST_LOWEST_MEAN: s[fields::WAKER_COST_LOWEST_MEAN],
                    // At or under zero, the call costs no more than an empty pair of clock reads.
                    "below_the_clock_resolution": corrected_cost(s).map(|c| c <= 0.0),
                })
            })
            .collect();
        Gates {
            latency: all_at_most(
                &asleep,
                &|s| f(&s[fields::LATENCY_NS][fields::P99]),
                B1_LATENCY_P99_NS,
            ),
            cost_asleep: all_at_most(&asleep, &corrected_cost, B1_COST_ASLEEP_NS),
            cost_awake: all_at_most(&awake, &corrected_cost, B1_COST_AWAKE_NS),
            lacks,
            figures,
        }
    }

    /// Whether the three gates hold, `null` when one is not measured or a state is missing.
    fn holds(&self) -> Value {
        match (self.latency, self.cost_asleep, self.cost_awake) {
            (Some(l), Some(s), Some(w)) if self.lacks.is_empty() => json!(l && s && w),
            _ => Value::Null,
        }
    }

    /// The gates as the result publishes them.
    fn published(&self) -> Value {
        json!({
            "figures": self.figures,
            "missing": self.lacks,
            LATENCY_HELD: self.latency,
            COST_ASLEEP_HELD: self.cost_asleep,
            COST_AWAKE_HELD: self.cost_awake,
            "holds": self.holds(),
        })
    }
}

/// The series of `wake` in the states of `like`, among `all`.
fn same_states<'a>(all: &[&'a Value], wake: &str, like: &Value) -> Option<&'a Value> {
    all.iter().copied().find(|x| {
        x[fields::WAKE] == wake
            && x[fields::WAKER] == like[fields::WAKER]
            && x[fields::CONDUCTOR] == like[fields::CONDUCTOR]
    })
}

/// Whether a list of rule readings stops: true when one does, `null` when none does and one is
/// not measured (or the list is empty), false otherwise.
fn any_stop(stops: impl IntoIterator<Item = Option<bool>>) -> Value {
    let mut measured = true;
    let mut seen = false;
    for stop in stops {
        seen = true;
        match stop {
            Some(true) => return json!(true),
            Some(false) => {}
            None => measured = false,
        }
    }
    if measured && seen {
        json!(false)
    } else {
        Value::Null
    }
}

/// The three stops of the flag's wake (`002-boucle-d-image` A32.3), in one launch: (1) B1F
/// misses a gate of Q-W3 that B1 holds; (2) the p99 per round of B1F is above B1's beyond the
/// noise (`noise_gap`, the step of the clock given), conductor asleep; (3) in a state, the cost
/// of B1F is above that of B1 plus B1F-store beyond the noise (`cost_gap`: B1F-store counted at
/// zero at least, the larger interquartile range of B1 and B1F-store, below the clock under one
/// step with no spread). `null` when B1F did not run.
fn flag_stops(all: &[&Value], b1: &Gates, b1f: &Gates, tick: Option<f64>) -> Value {
    let gate_missed = |name: &str, one: Option<bool>, flag: Option<bool>| {
        let stops = match (one, flag) {
            (Some(one), Some(flag)) => Some(one && !flag),
            _ => None,
        };
        (
            json!({ "gate": name, "b1": one, "b1f": flag, "stops": stops }),
            stops,
        )
    };
    let gates = [
        gate_missed(LATENCY_HELD, b1.latency, b1f.latency),
        gate_missed(COST_ASLEEP_HELD, b1.cost_asleep, b1f.cost_asleep),
        gate_missed(COST_AWAKE_HELD, b1.cost_awake, b1f.cost_awake),
    ];
    let flags: Vec<&Value> = all
        .iter()
        .copied()
        .filter(|s| s[fields::WAKE] == fields::B1F)
        .collect();
    let per_round = |s: &Value| bench_runner::written_median_iqr(&s[fields::LATENCY_P99_PER_ROUND]);
    let latencies: Vec<(Value, Option<bool>)> = flags
        .iter()
        .filter(|s| s[fields::CONDUCTOR] == fields::ASLEEP)
        .map(|s| {
            let one = same_states(all, fields::B1, s);
            let gap = match (one.and_then(per_round), per_round(s)) {
                (Some(one), Some(flag)) => noise_gap(one, flag, tick),
                _ => Gap::NotMeasured,
            };
            let stops = (gap != Gap::NotMeasured).then_some(gap == Gap::FirstLower);
            (
                json!({
                    fields::WAKER: s[fields::WAKER],
                    "b1": one.map(|one| &one[fields::LATENCY_P99_PER_ROUND]),
                    "b1f": s[fields::LATENCY_P99_PER_ROUND],
                    fields::VERDICT: gap.words("B1 lower", "B1F lower"),
                    "stops": stops,
                }),
                stops,
            )
        })
        .collect();
    let cost = corrected_cost_iqr;
    let costs: Vec<(Value, Option<bool>)> = flags
        .iter()
        .map(|s| {
            let one = same_states(all, fields::B1, s).and_then(cost);
            let store = same_states(all, fields::B1F_STORE, s).and_then(cost);
            // A write cheaper than the empty pair of clock reads costs nothing: it never lowers
            // what B1 alone explains.
            let explained = one
                .zip(store)
                .map(|(one, store)| (one.0 + store.0.max(0.0), one.1.max(store.1)));
            let gap = match (explained, cost(s)) {
                (Some(explained), Some(flag)) => cost_gap(explained, flag, tick),
                _ => Gap::NotMeasured,
            };
            let stops = (gap != Gap::NotMeasured).then_some(gap == Gap::FirstLower);
            (
                json!({
                    fields::WAKER: s[fields::WAKER], fields::CONDUCTOR: s[fields::CONDUCTOR],
                    "b1_and_store_lowest_mean_less_clock_ns": explained.map(|e| e.0),
                    "b1f_lowest_mean_less_clock_ns": s[fields::WAKER_COST_LOWEST_MEAN],
                    fields::VERDICT: gap.words("B1F dearer than the write explains", "B1F cheaper"),
                    "stops": stops,
                }),
                stops,
            )
        })
        .collect();
    let stops = gates
        .iter()
        .chain(&latencies)
        .chain(&costs)
        .map(|(_, stops)| *stops);
    json!({
        "rule": "the flag's wake stops, in one launch, if (1) B1F misses a gate of Q-W3 that B1 holds; (2) its latency p99 per round is above B1's beyond the noise (noise_gap, the step of the clock given), conductor asleep; (3) in a state, its cost is above that of B1 plus B1F-store beyond the noise (noise_gap_of_means on the lowest means less the clock, B1F-store counted at zero at least, the larger interquartile range of B1 and B1F-store; every range zero and the gap under one step of the clock: below the clock's resolution, no stop)",
        "gate_missed": gates.iter().map(|(read, _)| read).collect::<Vec<_>>(),
        "latency_p99_per_round_above_b1": latencies.iter().map(|(read, _)| read).collect::<Vec<_>>(),
        "cost_beyond_the_write": costs.iter().map(|(read, _)| read).collect::<Vec<_>>(),
        "stops": any_stop(stops),
    })
}

/// The gap of stop (3) between the cost B1 and B1F-store explain and that of B1F, each a mean
/// with its interquartile range: below the clock's resolution when both ranges are zero and the
/// means part by under one step of the clock `tick` (no clock case without it), as Q-W4 says it
/// of two means at or under the empty pair; otherwise the rule of the means
/// (`noise_gap_of_means`).
fn cost_gap(explained: (f64, f64), flag: (f64, f64), tick: Option<f64>) -> Gap {
    let no_spread = explained.1 == 0.0 && flag.1 == 0.0;
    if no_spread && tick.is_some_and(|tick| (explained.0 - flag.0).abs() < tick) {
        return Gap::BelowTheClock;
    }
    noise_gap_of_means(explained, flag)
}

/// Q-W3: the gates read on B1, published under `b1`; once B1F ran in the launch, its gates
/// beside them, the stops of the flag's wake (`flag_stops`), and the rule said held or not by
/// the figures of B1F (`002-boucle-d-image` A32.3), the wake the engine waits on.
fn q_w3(b: &Value) -> Value {
    let all = launch_series(b);
    let tick = f(&b["result"][fields::CLOCK_TICK_NS]);
    // The cost gates read the mean of the cheapest calls (`kept_percent`), less the clock pair
    // read the same way: a few calls a preemption stretches (a hundred of 50 us add 50 ns to a
    // mean of 10^5) would otherwise decide the 50 ns gate. The mean of every call is published
    // beside it.
    let (kept_percent, share) = (&b["result"][fields::KEPT_PERCENT], kept_share(b));
    let b1 = Gates::of(&all, fields::B1);
    let flag_ran = all.iter().any(|s| s[fields::WAKE] == fields::B1F);
    let (b1f, stops, holds, read_on) = if flag_ran {
        let b1f = Gates::of(&all, fields::B1F);
        let stops = flag_stops(&all, &b1, &b1f, tick);
        let holds = b1f.holds();
        (b1f.published(), stops, holds, fields::B1F)
    } else {
        (Value::Null, Value::Null, b1.holds(), fields::B1)
    };
    json!({
        "rule": "B1 kept if its latency p99 <= 50 us and its cost on the waker's side <= 1 us conductor asleep, <= 50 ns awake; beyond, the design wakes less and publishes the figure; once B1F (B1 on a flag, the engine's wait) ran, the rule is held or not by its figures, and its stops are read",
        "cost_read_on": format!("the mean of the lowest {share} of the calls, less the same mean of the empty clock pairs ({lowest}); the mean of every call, less the clock, is published beside it ({mean})", lowest = fields::WAKER_COST_LOWEST_MEAN, mean = fields::WAKER_COST_MEAN),
        fields::KEPT_PERCENT: kept_percent,
        "holds": holds,
        "holds_read_on": read_on,
        "b1": b1.published(),
        "b1f": b1f,
        "flag_stops": stops,
    })
}

/// Q-W4 on the lowest means less the clock pair, the cost Q-W3 reads: below the clock's
/// resolution when both calls cost no more than the empty pair; then in the noise (DEC-103) when
/// the means part by at most the common threshold (`bench_runner::noise_threshold`, `noise_iqrs()`
/// times the larger interquartile range); otherwise the lower mean.
/// No other clock case: a mean falls between the steps, a gap under one is read
/// (`noise_gap_of_means`).
fn means_verdict(b1: (f64, f64), other: (f64, f64)) -> &'static str {
    // Both at or under the empty pair: the clock cannot tell them apart.
    if b1.0 <= 0.0 && other.0 <= 0.0 {
        return BELOW_THE_CLOCK;
    }
    bench_runner::noise_gap_of_means(b1, other).words("B1 cheaper", "B1 dearer")
}

fn q_w4(b: &Value) -> Value {
    let all = launch_series(b);
    let tick = f(&b["result"][fields::CLOCK_TICK_NS]);
    let share = kept_share(b);
    let mut out = Vec::new();
    // Q-W4 reads wakes only: B1F-store, which wakes nothing and would be the cheapest series,
    // never enters its comparison.
    for s in all
        .iter()
        .filter(|s| s[fields::WAKE] != fields::B1 && s[fields::WAKE] != fields::B1F_STORE)
    {
        let Some(b1) = all.iter().find(|x| {
            x[fields::WAKE] == fields::B1
                && x[fields::WAKER] == s[fields::WAKER]
                && x[fields::CONDUCTOR] == s[fields::CONDUCTOR]
        }) else {
            continue;
        };
        // The one corrected cost of a series, the one Q-W3 reads: a preemption does not turn the
        // verdict.
        let read = corrected_cost_iqr;
        let verdict = match (read(b1), read(s)) {
            (Some(one), Some(other)) => json!(means_verdict(one, other)),
            _ => Value::Null,
        };
        out.push(json!({
            fields::WAKE: s[fields::WAKE], fields::WAKER: s[fields::WAKER], fields::CONDUCTOR: s[fields::CONDUCTOR],
            "b1_lowest_mean_less_clock_ns": b1[fields::WAKER_COST_LOWEST_MEAN],
            "lowest_mean_less_clock_ns": s[fields::WAKER_COST_LOWEST_MEAN],
            "b1_mean_less_clock_ns": b1[fields::WAKER_COST_MEAN],
            "mean_less_clock_ns": s[fields::WAKER_COST_MEAN],
            "b1_median_ns": b1[fields::WAKER_COST_NS][fields::P50], "median_ns": s[fields::WAKER_COST_NS][fields::P50],
            "b1_iqr_ns": b1[fields::WAKER_COST_NS][fields::IQR], "iqr_ns": s[fields::WAKER_COST_NS][fields::IQR],
            "verdict_on_the_lowest_means": verdict,
        }));
    }
    // The tick of this run's clock, as part B measured it, not a figure of a given machine.
    let measured_tick = tick.map_or_else(
        || bench_runner::NOT_MEASURED.to_owned(),
        |t| format!("{t} ns as measured here"),
    );
    json!({
        "rule": "witnesses: B1 must be at least as fast on the waker's side; if B2 were faster and lock-free in the measured case, the design reconsiders (it is not, from the source)",
        "note": format!("the clock of the machine ticks every clock_tick_ns ({measured_tick}): a single call is timed to the tick, the medians of the cheap calls move by whole ticks; the verdict reads the mean of the lowest {share} of the calls, less the same mean of the empty pairs of clock reads (lowest_mean_less_clock_ns, the cost Q-W3 reads; the mean of every call, less the clock, is published beside it), and says 'below the clock's resolution' when both are at or under zero, and only then: a mean falls between the ticks, true to a small share of one, and a gap under a tick is read; then 'in the noise' (DEC-103) when the means part by at most {iqrs} times the larger of the two interquartile ranges; otherwise the lower mean", iqrs = noise_iqrs()),
        fields::CLOCK_TICK_NS: tick,
        "comparisons": out,
    })
}

/// What Q-W5 reads of one period of part C: the period, the CPU of the process per second, its
/// wakes per second, and the span `top` saw in seconds.
type Period = (u64, Option<f64>, Option<f64>, Option<f64>);

fn q_w5(s: &Settings, c: &[Value]) -> Value {
    let rows: Vec<Period> = c
        .iter()
        .map(|x| {
            (
                x[fields::PERIOD_NS].as_u64().unwrap_or(0),
                f(&x[fields::SLEEPER][fields::PROCESS_CPU_PER_SECOND]),
                f(&x["top"][crate::CONTEXT_SWITCHES_PER_SECOND]),
                f(&x["top"]["span_seconds"]),
            )
        })
        .collect();
    let base = rows.iter().find(|r| r.0 == 0);
    let (cpu0, wakes0) = (base.and_then(|r| r.1), base.and_then(|r| r.2));
    let gap = s.c_least_wake_gap as f64;
    let per_wake: Vec<Value> = rows
        .iter()
        .filter(|r| r.0 != 0)
        .map(|&(period, cpu, wakes, span)| {
            let wake_gap = match (wakes0, wakes, span) {
                (Some(w0), Some(w), Some(span)) => Some((w - w0) * span),
                _ => None,
            };
            // Null when the period costs no more than no deadline, or outnumbers it by too few
            // wakes to divide by.
            let cost = match (cpu0, cpu, wakes0, wakes, wake_gap) {
                (Some(c0), Some(c), Some(w0), Some(w), Some(g)) if c > c0 && g >= gap => {
                    json!((c - c0) / (w - w0))
                }
                _ => Value::Null,
            };
            json!({
                fields::PERIOD_NS: period,
                fields::PROCESS_CPU_PER_SECOND: cpu,
                crate::CONTEXT_SWITCHES_PER_SECOND: wakes,
                "wakes_over_no_deadline_in_the_span": wake_gap,
                "cpu_ns_per_wake_over_no_deadline": cost,
            })
        })
        .collect();
    let one_second = rows.iter().find(|r| r.0 == C5_PERIOD_NS).and_then(|r| r.1);
    json!({
        "rule": "checks the threshold of C-5 (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md §3.10: <= 1 wake per second for the whole process, <= 1 ms of CPU per second): if the measured wake makes the time threshold untenable at the wakes allowed, the time threshold is revised in the report of P1; the thresholds in counts do not move",
        "least_wake_gap": s.c_least_wake_gap,
        "no_deadline": base.map(|r| json!({ fields::PROCESS_CPU_PER_SECOND: r.1, crate::CONTEXT_SWITCHES_PER_SECOND: r.2 })),
        "per_period": per_wake,
        "process_cpu_ns_per_second_at_one_wake_per_second": one_second,
        "time_threshold_tenable_at_one_wake_per_second": one_second.map(|v| v <= C5_CPU_NS_PER_SECOND),
    })
}

/// Q-W6: the two strategies of W4 it sets against each other, yielding the core and the spin
/// hint.
const Q_W6_FORMS: [&str; 2] = [fields::W4_DEFAULT, fields::W4_SPIN_HINT];

fn q_w6(a: &[Value]) -> Value {
    let all = a_series(a);
    let [yielding, hinting] = Q_W6_FORMS;
    let mut out = Vec::new();
    for (load, s) in all.iter().filter(|(_, s)| s[fields::FORM] == yielding) {
        let Some((_, hint)) = all.iter().find(|(l, x)| {
            l == load
                && x[fields::FORM] == hinting
                && x[fields::KIND] == s[fields::KIND]
                && deadline_ns(x) == deadline_ns(s)
        }) else {
            continue;
        };
        out.push(json!({
            fields::LOAD: load, fields::KIND: s[fields::KIND], fields::DEADLINE_NS: deadline_ns(s),
            "yield_p99_ns": s[fields::LATENESS_NS][fields::P99], "spin_hint_p99_ns": hint[fields::LATENESS_NS][fields::P99],
            "yield_p99_9_ns": s[fields::LATENESS_NS][fields::P99_9], "spin_hint_p99_9_ns": hint[fields::LATENESS_NS][fields::P99_9],
            "yield_cpu_share": s[fields::CPU_SHARE_OF_A_CORE], "spin_hint_cpu_share": hint[fields::CPU_SHARE_OF_A_CORE],
        }));
    }
    let not_run: Vec<&str> = Q_W6_FORMS
        .into_iter()
        .filter(|form| all.iter().all(|(_, s)| s[fields::FORM] != *form))
        .collect();
    let reading = if not_run.is_empty() {
        "published: the two strategies, load by load and deadline by deadline".to_owned()
    } else {
        format!("not measured: {} not run", not_run.join(" and "))
    };
    json!({
        "rule": "published as the state of the art: confirms or not, on the machine, Apple's advice not to yield the core in a wait",
        "comparisons": out,
        "reading": reading,
    })
}

fn q_w7(s: &Settings, d: &Value) -> Value {
    let series = launch_series(d);
    let at = |pass: &str, threads: u64| -> Option<f64> {
        series
            .iter()
            .find(|x| {
                x[fields::PASS] == pass
                    && x[fields::N] == Q_W7_ENTITIES
                    && x[fields::THREADS] == threads
            })
            .and_then(|x| f(&x[fields::NS_PER_PASS][fields::P50]))
    };
    let fastest = |pass: &str| -> Option<u64> {
        series
            .iter()
            .find(|x| {
                x[fields::PASS] == pass
                    && x[fields::N] == Q_W7_ENTITIES
                    && x.get(fields::FASTEST_THREADS).is_some()
            })
            .and_then(|x| x[fields::FASTEST_THREADS].as_u64())
    };
    let per_second =
        |ns: Option<f64>| ns.map(|v| v * s.images_per_second as f64 / NANOS_PER_MILLI as f64);
    let d1 = |threads: Option<u64>| {
        let ns = threads.and_then(|t| at(fields::D1, t));
        json!({ fields::THREADS: threads, "ns_per_pass_median": ns, "ms_per_second_at_image_rate": per_second(ns) })
    };
    let publication = at(fields::D2, s.frame_workers);
    let d2_fastest = fastest(fields::D2);
    json!({
        "rule": format!("the time of the 'processor at every image' path at 10^6 entities, times {} images per second (image_rate_hz; the demand says 120), is published; the publication of 10^6 entities must hold under 1.5 ms on all the frame workers, otherwise the design says so before the gate and proposes the 'double-buffered columns' amendment", s.images_per_second),
        "image_rate_hz": s.images_per_second,
        "frame_workers": s.frame_workers,
        "d1_processor_at_every_image": {
            "one_thread": d1(Some(1)),
            "frame_workers": d1(Some(s.frame_workers)),
            "fastest": d1(fastest(fields::D1)),
        },
        "d2_publication_on_the_frame_workers_ns": publication,
        "d2_publication_at_most_1_5_ms": publication.map(|v| v <= PUBLICATION_NS),
        "d2_fastest": { fields::THREADS: d2_fastest, "ns_per_pass_median": d2_fastest.and_then(|t| at(fields::D2, t)) },
    })
}

/// The reading of the class by DEC-130 (no threshold between two measured options).
fn class_rule() -> String {
    format!(
        "DEC-130: the waiting threads of part A are made by the timed program, one per class, born before the load threads; a series runs in both classes in the same launch, in turn (relative deadlines: a round in each class, the class that goes first turning at every round, A-B, B-A, A-B, the first drawn from the seed; grids: each class's whole grid, one after the other, the class that goes first drawn once for the launch, then moved on by the form and by the rate; a pair of grids not run under the same thermal pressure, before and after, or whose pressure could not be read, gets no verdict). The class critical wins a series (same load, form, kind and deadline) when its median delay is lower than in the class unset beyond the noise ({}; {ONE_STEP_FACTOR} steps being one step at most in whole nanoseconds, the step read in the launch), whatever the gap; a gap in the noise keeps the class unset. A pose the system degraded gives no verdict. Read on the medians; the 99th and 99.9th percentiles, which Q-W1 and Q-W2 guard, are published beside",
        noise_rule_text_with_the_clock()
    )
}

/// The class read against `unset`: the highest.
const POSED_CLASS: &str = fields::CRITICAL;
/// The class of a new thread, none posed: what the posed class is read against.
const UNPOSED_CLASS: &str = fields::UNSET;

/// The launches of part A with only the series of `class` in each.
fn of_class(a: &[Value], class: &str) -> Vec<Value> {
    a.iter()
        .map(|launch| {
            let mut kept = launch.clone();
            if let Some(series) = kept["result"][fields::SERIES].as_array_mut() {
                series.retain(|s| s[fields::CLASS] == class);
            }
            kept
        })
        .collect()
}

/// `read` on the launches of part A for each class of `classes`, on the series of that class only;
/// a class that is not read says why ([`not_read`]).
fn by_class(classes: &[&str], a: &[Value], read: impl Fn(&[Value]) -> Value) -> Value {
    classes
        .iter()
        .map(|&class| {
            let said = not_read(a, class).unwrap_or_else(|| read(&of_class(a, class)));
            (class.to_owned(), said)
        })
        .collect::<serde_json::Map<_, _>>()
        .into()
}

/// Q-W1, Q-W2 and Q-W6, each read for each class of the waiting threads of part A.
fn part_a_by_class(s: &Settings, a: &[Value]) -> [Value; 3] {
    let classes = &s.conductor_classes;
    [
        q_w1_by_class(s, classes, a),
        by_class(classes, a, q_w2),
        by_class(classes, a, q_w6),
    ]
}

/// Why the questions of part A are not read for `class`, as the result says it; `None` when they
/// are. A pose the system degraded in one launch: the class asked was not the one measured; on a
/// load thread, the load was not the one asked, for every class.
fn not_read(a: &[Value], class: &str) -> Option<Value> {
    if load_degraded_in_a_launch(a) {
        Some(json!(
            "not measured: the pose of a load thread was degraded"
        ))
    } else if degraded_in_a_launch(a, class) {
        Some(json!(format!(
            "not measured: the pose of {class} was degraded"
        )))
    } else {
        None
    }
}

/// Q-W1 read for each class of `classes` ([`by_class`]): what picks the ways of the second pass, and
/// what reads it.
pub fn q_w1_by_class(s: &Settings, classes: &[&str], a: &[Value]) -> Value {
    by_class(classes, a, |launches| q_w1(s, launches))
}

/// Whether the system degraded the pose of a load thread of a launch of part A, whatever its class.
fn load_degraded_in_a_launch(a: &[Value]) -> bool {
    pose_degraded_in_a_launch(a, fields::LOAD_CLASSES, |_| true)
}

/// Whether the system degraded the pose of `class` on the waiting thread of a launch of part A.
fn degraded_in_a_launch(a: &[Value], class: &str) -> bool {
    pose_degraded_in_a_launch(a, fields::CONDUCTOR_CLASSES, |c| c[fields::CLASS] == class)
}

/// Whether the system degraded a pose of the list `poses` that `kept` keeps, in a launch of part A.
fn pose_degraded_in_a_launch(a: &[Value], poses: &str, kept: impl Fn(&Value) -> bool) -> bool {
    a.iter().any(|l| {
        l["result"][poses]
            .as_array()
            .into_iter()
            .flatten()
            .any(|c| kept(c) && c[fields::BORN][fields::DEGRADED] == true)
    })
}

/// The thermal pressure level before and after a series of part A, as it published them.
fn thermal_pressure(series: &Value) -> [&Value; 2] {
    [
        &series[fields::THERMAL_BEFORE],
        &series[fields::THERMAL_AFTER],
    ]
}

/// Adds one to the count of `verdict`.
fn tally(counts: &mut serde_json::Map<String, Value>, verdict: &str) {
    let n = counts.get(verdict).and_then(Value::as_u64).unwrap_or(0);
    counts.insert(verdict.to_owned(), json!(n + 1));
}

/// A series in the class critical against the same series in the class unset, by the noise rule
/// on the median delays and the step of the clock of the launch.
fn class_verdict(posed: &Value, unposed: &Value, tick: Option<f64>) -> &'static str {
    let read = bench_runner::written_p50_iqr;
    match (read(posed), read(unposed)) {
        (Some(a), Some(b)) => {
            bench_runner::noise_gap(a, b, tick).words("lower in critical", "higher in critical")
        }
        _ => bench_runner::NOT_MEASURED,
    }
}

/// The classes of the waiting threads of part A: what each launch's threads read at their birth,
/// posed and read back; and, when both classes ran, every series in the class critical against
/// the same series in the class unset, by [`class_rule`], with the count of each verdict, for every
/// form and for W1 alone (the conductor's method). No verdict when a pose was degraded.
pub fn conductor_class(s: &Settings, a: &[Value]) -> Value {
    let born: Vec<Value> = a
        .iter()
        .map(
            |l| json!({ fields::LOAD: l["result"][fields::LOAD], "classes": l["result"][fields::CONDUCTOR_CLASSES] }),
        )
        .collect();
    let both = [POSED_CLASS, UNPOSED_CLASS]
        .iter()
        .all(|c| s.conductor_classes.iter().any(|k| k == c));
    let degraded = degraded_in_a_launch(a, POSED_CLASS);
    let against = if !both {
        json!("not read: the classes critical and unset are not both measured")
    } else if degraded {
        json!("not read: the system degraded the pose of the class critical in a launch (see born)")
    } else if load_degraded_in_a_launch(a) {
        json!(
            "not read: the system degraded the pose of a load thread in a launch (see load_classes)"
        )
    } else {
        let (mut counts, mut w1_counts) = (serde_json::Map::new(), serde_json::Map::new());
        let mut pairs = Vec::new();
        for launch in a {
            let tick = f(&launch["result"][fields::CLOCK_TICK_NS]);
            let load = launch["result"][fields::LOAD].as_str().unwrap_or("");
            let all = launch_series(launch);
            for x in all.iter().filter(|x| x[fields::CLASS] == POSED_CLASS) {
                let Some(y) = all.iter().find(|y| {
                    y[fields::CLASS] == UNPOSED_CLASS
                        && y[fields::FORM] == x[fields::FORM]
                        && y[fields::KIND] == x[fields::KIND]
                        && deadline_ns(y) == deadline_ns(x)
                }) else {
                    continue;
                };
                // Two grids, one after the other: under another thermal pressure, the class is
                // not what they compare.
                let (x_pressure, y_pressure) = (thermal_pressure(x), thermal_pressure(y));
                let grid = x[fields::KIND] == fields::GRID;
                let unread = x_pressure.iter().chain(&y_pressure).any(|v| v.is_null());
                let verdict = if grid && unread {
                    // Outside macOS, the pressure is not read (DEC-148): nothing tells the two
                    // grids ran under the same.
                    "not read: the thermal pressure could not be read"
                } else if grid && x_pressure != y_pressure {
                    "not read: the thermal pressure differed between the two grids"
                } else {
                    class_verdict(&x[fields::LATENESS_NS], &y[fields::LATENESS_NS], tick)
                };
                tally(&mut counts, verdict);
                if x[fields::FORM] == fields::W1 {
                    tally(&mut w1_counts, verdict);
                }
                pairs.push(json!({
                    fields::LOAD: load, fields::FORM: x[fields::FORM], fields::KIND: x[fields::KIND], fields::DEADLINE_NS: deadline_ns(x),
                    fields::FIRST_CLASS: x[fields::FIRST_CLASS],
                    "critical_p50_ns": x[fields::LATENESS_NS][fields::P50], "critical_iqr_ns": x[fields::LATENESS_NS][fields::IQR],
                    "unset_p50_ns": y[fields::LATENESS_NS][fields::P50], "unset_iqr_ns": y[fields::LATENESS_NS][fields::IQR],
                    "critical_p99_ns": x[fields::LATENESS_NS][fields::P99], "unset_p99_ns": y[fields::LATENESS_NS][fields::P99],
                    "critical_p99_9_ns": x[fields::LATENESS_NS][fields::P99_9], "unset_p99_9_ns": y[fields::LATENESS_NS][fields::P99_9],
                    "critical_thermal_pressure_before_after": x_pressure,
                    "unset_thermal_pressure_before_after": y_pressure,
                    fields::CLOCK_TICK_NS: tick,
                    fields::VERDICT: verdict,
                }));
            }
        }
        json!({ "verdicts": counts, "verdicts_of_w1": w1_counts, "pairs": pairs })
    };
    json!({
        fields::ASKED: s.conductor_classes,
        fields::BORN: born,
        "rule": class_rule(),
        "critical_against_unset": against,
    })
}

/// The ways that hold the budget of Q-W1 on the first pass (spec 380): in each class of
/// `classes`, in that order, the forms whose budget holds (`q_w1`, read by class as
/// [`q_w1_by_class`] gives it), each with its cost and its worst delays. A budget not measured or
/// missed is not a way; nor is a class the first pass could not read (a degraded pose).
pub fn ways_holding_the_budget(q_w1: &Value, classes: &[&str]) -> Vec<Way> {
    classes
        .iter()
        .flat_map(|&class| {
            q_w1[class]["budget_by_form"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|row| row["holds"] == true)
                .filter_map(move |row| {
                    Some(Way {
                        class: class.to_owned(),
                        form: row[fields::FORM].as_str()?.to_owned(),
                        cost: f(&row["cpu_share_of_a_core_at_step_rate"])?,
                        worst_p99_9_ns: f(&row["worst_p99_9"]["ns"])?,
                        worst_p99_ns: f(&row["worst_p99"]["ns"])?,
                    })
                })
        })
        .collect()
}

/// Whether `way` wins over `kept` by DEC-130: the lower cost beyond the noise; costs in the noise,
/// the lower worst 99.9th percentile beyond the noise, then the lower worst 99th. Each figure is
/// one value with no spread published (the share of a core of one grid, the worst of several
/// series), so the noise rule reads its ranges as zero: two figures are in the noise only when
/// equal. All in the noise: `kept`, the earlier in the order of the classes and the forms asked.
fn wins_over(way: &Way, kept: &Way) -> bool {
    [
        (way.cost, kept.cost),
        (way.worst_p99_9_ns, kept.worst_p99_9_ns),
        (way.worst_p99_ns, kept.worst_p99_ns),
    ]
    .into_iter()
    .find_map(
        |(mine, theirs)| match noise_gap_of_means((mine, 0.0), (theirs, 0.0)) {
            Gap::FirstLower => Some(true),
            Gap::SecondLower | Gap::NotMeasured => Some(false),
            Gap::InTheNoise | Gap::BelowTheClock => None,
        },
    )
    .unwrap_or(false)
}

/// The forms measured as witnesses only: no other thread can wake them, so the conductor of the
/// engine cannot wait by them, whatever their budget.
const WITNESS_FORMS: [&str; 3] = [fields::W2, fields::W4_DEFAULT, fields::W4_SPIN_HINT];

/// The way that becomes the default (spec 380, `002-boucle-d-image` TM-R1), the one the second
/// pass runs: among `ways`, the least cost, ties read by DEC-130 ([`wins_over`]), the witnesses
/// left out: the forms of [`WITNESS_FORMS`], and the class of a new thread ([`UNPOSED_CLASS`]), which
/// the conductor of the engine does not keep. None holds: none.
pub fn chosen_way(ways: &[Way]) -> Option<&Way> {
    let engine_ways = ways
        .iter()
        .filter(|way| way.class != UNPOSED_CLASS && !WITNESS_FORMS.contains(&way.form.as_str()));
    engine_ways.fold(None, |kept, way| match kept {
        Some(kept) if !wins_over(way, kept) => Some(kept),
        _ => Some(way),
    })
}

/// Every question, from the parts that ran (a question whose part did not run reads nothing).
/// The questions of part A are read for each class of its waiting threads.
pub fn read(s: &Settings, a: &[Value], b: &Value, c: &[Value], d: &Value) -> Value {
    let [w1, w2, w6] = part_a_by_class(s, a);
    json!({
        "Q-W1": w1,
        "Q-W2": w2,
        "Q-W3": q_w3(b),
        "Q-W4": q_w4(b),
        "Q-W5": q_w5(s, c),
        "Q-W6": w6,
        "Q-W7": q_w7(s, d),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{DEFAULT_DEADLINES_NS, DEFAULT_GRID_HZ};

    fn settings() -> Settings {
        Settings {
            parts: vec![],
            conductor_classes: vec!["unset"],
            load_classes: vec!["unset"],
            seed: 0,
            steps_per_second: 120,
            images_per_second: 120,
            a: Value::Null,
            a_second_pass_waits: 100_000,
            a_resume: None,
            loads: vec![],
            b: Value::Null,
            c_periods_ns: vec![],
            c_seconds: 1,
            c_top_interval_s: 1,
            c_settle_s: 0,
            c_least_wake_gap: 50,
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
        json!({ "form": form, "kind": "grid", "grid_hz": hz, "step_ns": NANOS_PER_SECOND / hz,
                "lateness_ns": { "p99": p99, "p99_9": p99 }, "cpu_share_of_a_core": cpu,
                "drift": { "verdict": drift } })
    }

    fn load(name: &str, series: Vec<Value>) -> Value {
        json!({ "result": { "load": name, "series": series } })
    }

    /// Every deadline and grid of the rule for `form`.
    fn every(form: &str, p99: f64, p999: f64, cpu: f64, drift: &str) -> Vec<Value> {
        let mut out: Vec<Value> = RULE_RELATIVE_NS
            .iter()
            .map(|&d| series(form, d, p99, p999))
            .collect();
        out.extend(
            RULE_GRID_HZ
                .iter()
                .map(|&hz| grid(form, hz, p99, cpu, drift)),
        );
        out
    }

    fn both_loads(series: impl Fn() -> Vec<Value>) -> Vec<Value> {
        Q_W1_LOADS.map(|l| load(l, series())).to_vec()
    }

    /// The loads of Q-W1 and the saturated cores, the loads the budget reads.
    fn every_load(series: impl Fn() -> Vec<Value>) -> Vec<Value> {
        let mut out = both_loads(&series);
        out.push(load("A-charge-12", series()));
        out
    }

    /// A series of part B: its mean of every call and its mean of the lowest share, each less
    /// the clock; the median is the lowest mean, the interquartile range 1 ns.
    fn wake_series(wake: &str, waker: &str, conductor: &str, mean: f64, lowest: f64) -> Value {
        json!({ "wake": wake, "waker": waker, "conductor": conductor,
                "latency_ns": { "p99": 10_000.0 }, "waker_cost_mean_less_clock_ns": mean,
                "waker_cost_lowest_mean_less_clock_ns": lowest,
                "waker_cost_ns": { "p50": lowest, "iqr": 1.0 } })
    }

    /// A launch of part B with B1, B1F and B1F-store in the four states: B1 and B1F hold every
    /// gate of Q-W3 (latency p99 of 10 us, 900 ns asleep, 40 ns awake, the p99 per round 10 us
    /// with a range of 1 us), B1F-store costs 5 ns; `flag` changes B1F's series.
    fn flag_launch(flag: &dyn Fn(&mut Value)) -> Value {
        let mut series = Vec::new();
        for waker in WAKER_STATES {
            for conductor in CONDUCTOR_STATES {
                let cost = if conductor == "asleep" { 900.0 } else { 40.0 };
                let mut one = wake_series("B1", waker, conductor, cost, cost);
                let mut on_flag = wake_series("B1F", waker, conductor, cost, cost);
                if conductor == "asleep" {
                    let per_round = json!({ "rounds": 10, "median": 10_000.0, "iqr": 1_000.0 });
                    one["latency_p99_per_round"] = per_round.clone();
                    on_flag["latency_p99_per_round"] = per_round;
                }
                flag(&mut on_flag);
                series.extend([
                    one,
                    on_flag,
                    wake_series("B1F-store", waker, conductor, 5.0, 5.0),
                ]);
            }
        }
        json!({ "result": { "kept_percent": 99, "clock_tick_ns": 41, "series": series } })
    }

    /// The same B1F as B1: no stop, and Q-W3 held, read on B1F; without B1F, read on B1 and
    /// no stop read.
    #[test]
    fn q_w3_is_read_on_b1f_once_it_ran() {
        let read = q_w3(&flag_launch(&|_| {}));
        assert_eq!(read["holds_read_on"], json!("B1F"));
        assert_eq!(read["holds"], json!(true));
        assert_eq!(read["flag_stops"]["stops"], json!(false), "{read}");
        // B1F over the latency gate: Q-W3 no longer holds, though B1 does.
        let read = q_w3(&flag_launch(&|s| s["latency_ns"]["p99"] = json!(60_000.0)));
        assert_eq!(read["b1"]["latency_p99_at_most_50_us"], json!(true));
        assert_eq!(read["holds"], json!(false));
        let without: Vec<Value> = launch_series(&flag_launch(&|_| {}))
            .into_iter()
            .filter(|s| s["wake"] == "B1")
            .cloned()
            .collect();
        let read = q_w3(&json!({ "result": { "kept_percent": 99, "series": without } }));
        assert_eq!(read["holds_read_on"], json!("B1"));
        assert_eq!(read["holds"], json!(true));
        assert_eq!(read["flag_stops"], Value::Null);
    }

    /// Stop (1): B1F misses a gate of Q-W3 that B1 holds.
    #[test]
    fn the_flag_stops_on_a_gate_b1_holds_and_b1f_misses() {
        let read = q_w3(&flag_launch(&|s| {
            if s["conductor"] == "awake" {
                s["waker_cost_lowest_mean_less_clock_ns"] = json!(60.0);
            }
        }));
        let stops = &read["flag_stops"];
        assert_eq!(stops["stops"], json!(true), "{stops}");
        assert_eq!(stops["gate_missed"][2]["stops"], json!(true), "{stops}");
        assert_eq!(stops["gate_missed"][0]["stops"], json!(false), "{stops}");
    }

    /// Stop (2): the p99 per round of B1F above B1's beyond the noise; within it, no stop.
    #[test]
    fn the_flag_stops_on_a_latency_per_round_above_b1_beyond_the_noise() {
        let above = |median: f64| {
            q_w3(&flag_launch(&move |s| {
                if s["conductor"] == "asleep" && s["waker"] == "idle" {
                    s["latency_p99_per_round"]["median"] = json!(median);
                }
            }))
        };
        let read = above(20_000.0);
        let stops = &read["flag_stops"];
        assert_eq!(stops["stops"], json!(true), "{stops}");
        assert_eq!(
            stops["latency_p99_per_round_above_b1"][0]["verdict"],
            json!("B1 lower"),
            "{stops}"
        );
        // A gap under the threshold of the noise: no stop.
        assert_eq!(above(10_500.0)["flag_stops"]["stops"], json!(false));
    }

    /// Stop (3): the cost of B1F above B1 plus B1F-store beyond the noise; what the write of the
    /// flag explains, no stop.
    #[test]
    fn the_flag_stops_on_a_cost_the_write_does_not_explain() {
        let dearer = |extra: f64| {
            q_w3(&flag_launch(&move |s| {
                if s["conductor"] == "asleep" && s["waker"] == "computing" {
                    s["waker_cost_lowest_mean_less_clock_ns"] = json!(900.0 + extra);
                }
            }))
        };
        let read = dearer(100.0);
        let stops = &read["flag_stops"];
        assert_eq!(stops["stops"], json!(true), "{stops}");
        assert!(
            stops["cost_beyond_the_write"]
                .as_array()
                .is_some_and(|all| all.iter().any(|c| c["stops"] == json!(true))),
            "{stops}"
        );
        // The write of the flag, 5 ns, explains the 5 ns more.
        assert_eq!(dearer(5.0)["flag_stops"]["stops"], json!(false));
    }

    /// The launch of `flag_launch` with the same B1F as B1, `change` applied to every series of
    /// the state computing, conductor asleep: B1, B1F and B1F-store.
    fn launch_changed_in_one_state(change: &dyn Fn(&mut Value)) -> Value {
        let mut launch = flag_launch(&|_| {});
        if let Some(all) = launch["result"]["series"].as_array_mut() {
            all.iter_mut()
                .filter(|s| s["waker"] == "computing" && s["conductor"] == "asleep")
                .for_each(change);
        }
        launch
    }

    /// Stop (3): a B1F-store below the empty pair of clock reads counts as zero in the cost B1
    /// and B1F-store explain; it never lowers it under B1's alone.
    #[test]
    fn a_write_below_the_clock_never_lowers_what_b1_explains() {
        let read = q_w3(&launch_changed_in_one_state(&|s| {
            if s["wake"] == "B1F-store" {
                s["waker_cost_lowest_mean_less_clock_ns"] = json!(-30.0);
            }
        }));
        let stops = &read["flag_stops"];
        assert_eq!(stops["stops"], json!(false), "{stops}");
        let explained: Vec<&Value> = stops["cost_beyond_the_write"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| c["waker"] == "computing" && c["conductor"] == "asleep")
            .map(|c| &c["b1_and_store_lowest_mean_less_clock_ns"])
            .collect();
        assert_eq!(explained, [&json!(900.0)], "{stops}");
    }

    /// Stop (3): with every interquartile range zero, a gap under one step of the clock (41 ns
    /// here) is below the clock's resolution, no stop; a gap past it stops.
    #[test]
    fn a_cost_gap_under_one_step_of_the_clock_with_no_spread_is_no_stop() {
        let flag_above = |extra: f64| {
            q_w3(&launch_changed_in_one_state(&move |s| {
                s["waker_cost_ns"]["iqr"] = json!(0.0);
                if s["wake"] == "B1F" {
                    s["waker_cost_lowest_mean_less_clock_ns"] = json!(900.0 + 5.0 + extra);
                }
            }))
        };
        let read = flag_above(30.0);
        let stops = &read["flag_stops"];
        assert_eq!(stops["stops"], json!(false), "{stops}");
        assert!(
            stops["cost_beyond_the_write"]
                .as_array()
                .is_some_and(|all| all.iter().any(|c| c["verdict"] == json!(BELOW_THE_CLOCK))),
            "{stops}"
        );
        assert_eq!(flag_above(50.0)["flag_stops"]["stops"], json!(true));
    }

    /// Q-W4 reads wakes only: B1F is compared to B1, B1F-store, which wakes nothing, never.
    #[test]
    fn q_w4_leaves_the_write_of_the_flag_alone_out() {
        let read = q_w4(&json!({ "result": { "kept_percent": 99, "series": [
            wake_series("B1", "idle", "asleep", 1_000.0, 900.0),
            wake_series("B1F", "idle", "asleep", 1_000.0, 910.0),
            wake_series("B1F-store", "idle", "asleep", 5.0, 4.0),
        ] } }));
        let compared: Vec<&Value> = read["comparisons"]
            .as_array()
            .map(|all| all.iter().map(|c| &c["wake"]).collect())
            .unwrap_or_default();
        assert_eq!(compared, [&json!("B1F")]);
    }

    #[test]
    fn the_defaults_hold_every_deadline_of_the_rule() {
        let read =
            |text: &str| -> Vec<u64> { text.split(',').filter_map(|v| v.parse().ok()).collect() };
        let deadlines = read(DEFAULT_DEADLINES_NS);
        assert!(RULE_RELATIVE_NS.iter().all(|d| deadlines.contains(d)));
        let grids = read(DEFAULT_GRID_HZ);
        assert!(RULE_GRID_HZ.iter().all(|hz| grids.contains(hz)));
    }

    #[test]
    fn q_w1_keeps_w1_when_it_holds_and_reads_the_window_only() {
        let a = |w1_p99: f64| {
            both_loads(|| {
                let mut s = every("W1", w1_p99, 900_000.0, 0.001, "no accumulation");
                // Outside the window: not read.
                s.push(series("W1", 100_000_000, 9e9, 9e9));
                s.extend(every("W3-25", 60_000.0, 0.0, 0.01, "no accumulation"));
                s.extend(every("W3-50", 40_000.0, 0.0, 0.01, "no accumulation"));
                s
            })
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
    fn q_w1_says_not_measured_when_a_deadline_or_a_figure_is_missing() {
        // A deadline of the rule left out.
        let partial = both_loads(|| every("W1", 1.0, 1.0, 0.001, "no accumulation")[1..].to_vec());
        let read = q_w1(&settings(), &partial);
        assert_eq!(read["w1"]["holds"], Value::Null);
        assert_eq!(read["w1"]["missing"].as_array().map(Vec::len), Some(2));
        // A 99.9th percentile under a thousand waits is null.
        let unknown = both_loads(|| {
            let mut s = every("W1", 1.0, 1.0, 0.001, "no accumulation");
            s[0]["lateness_ns"]["p99_9"] = Value::Null;
            s
        });
        assert_eq!(q_w1(&settings(), &unknown)["w1"]["holds"], Value::Null);
    }

    #[test]
    fn q_w1_counts_only_growing_delays_as_an_accumulation() {
        let shrink = both_loads(|| every("W1", 1.0, 1.0, 0.001, DELAYS_SHRINK));
        let read = q_w1(&settings(), &shrink);
        assert_eq!(read["w1"]["holds"], json!(true));
        assert_eq!(read["w1"]["grids_with_shrinking_delays"], json!(10));
        let grow = both_loads(|| every("W1", 1.0, 1.0, 0.001, "delays grow"));
        assert_eq!(q_w1(&settings(), &grow)["w1"]["holds"], json!(false));
    }

    #[test]
    fn q_w1_refuses_a_w3_that_costs_too_much_or_a_drifting_grid() {
        let a = both_loads(|| {
            vec![
                grid("W1", 120, 1.0, 0.001, "delays grow"),
                grid("W3-25", 120, 1.0, 0.05, "no accumulation"),
            ]
        });
        let read = q_w1(&settings(), &a);
        assert_eq!(read["w1"]["holds"], json!(false));
        assert_eq!(read["smallest_w3_meeting_the_rule"], Value::Null);
    }

    #[test]
    fn q_w1_does_not_judge_a_w3_without_the_grid_at_the_step_rate() {
        let a = both_loads(|| {
            let mut s = every("W1", 300_000.0, 1.0, 0.001, "no accumulation");
            s.extend(every("W3-25", 1.0, 1.0, 0.001, "no accumulation"));
            s
        });
        let mut other_rate = settings();
        other_rate.steps_per_second = 90;
        let read = q_w1(&other_rate, &a);
        assert_eq!(read["w3"][0]["holds"], Value::Null);
        assert_eq!(read["smallest_w3_meeting_the_rule"], Value::Null);
        assert!(
            read["reading"]
                .as_str()
                .is_some_and(|r| r.contains(bench_runner::NOT_MEASURED))
        );
    }

    #[test]
    fn q_w5_gives_the_cost_of_a_wake_only_over_enough_wakes() {
        let row = |period: u64, cpu: f64, wakes: f64| {
            json!({ "period_ns": period, "sleeper": { "process_cpu_ns_per_second": cpu },
                    "top": { "context_switches_per_second": wakes, "span_seconds": 60.0 } })
        };
        let c = vec![
            row(0, 100.0, 0.0),
            row(C5_PERIOD_NS, 600.0, 1.0),
            // 6 wakes in 60 s: too few to divide by.
            row(10_000_000_000, 200.0, 0.1),
            // Cheaper than no deadline: no cost.
            row(100_000_000, 50.0, 10.0),
        ];
        let read = q_w5(&settings(), &c);
        let cost = |k: usize| read["per_period"][k]["cpu_ns_per_wake_over_no_deadline"].clone();
        assert_eq!(cost(0), json!(500.0));
        assert_eq!(cost(1), Value::Null);
        assert_eq!(cost(2), Value::Null);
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
            read["d1_processor_at_every_image"]["one_thread"]["ms_per_second_at_image_rate"],
            json!(240.0)
        );
        assert_eq!(
            read["d1_processor_at_every_image"]["fastest"]["threads"],
            json!(1)
        );
    }

    #[test]
    fn q_w3_reads_its_cost_gates_on_the_lowest_mean_not_the_mean() {
        // Awake, a mean of 90 ns that a few preemptions pull up, 30 ns without them.
        let s = |waker: &str, conductor: &str, mean: f64, lowest: f64| {
            wake_series("B1", waker, conductor, mean, lowest)
        };
        let b = |awake_lowest: f64| {
            json!({ "result": { "kept_percent": 99, "series": [
                s("idle", "asleep", 1_500.0, 900.0),
                s("idle", "awake", 90.0, awake_lowest),
                s("computing", "asleep", 1_500.0, 900.0),
                s("computing", "awake", 90.0, awake_lowest),
            ]}})
        };
        let read = q_w3(&b(30.0));
        assert_eq!(read["b1"]["cost_awake_at_most_50_ns"], json!(true));
        assert_eq!(read["b1"]["cost_asleep_at_most_1_us"], json!(true));
        assert_eq!(read["holds"], json!(true));
        // The mean of every call is published beside it.
        assert_eq!(
            read["b1"]["figures"][1]["waker_cost_mean_less_clock_ns"],
            json!(90.0)
        );
        assert_eq!(
            read["b1"]["figures"][1]["waker_cost_lowest_mean_less_clock_ns"],
            json!(30.0)
        );
        assert!(
            read["cost_read_on"]
                .as_str()
                .is_some_and(|r| r.contains("lowest 99 %"))
        );
        // Over 50 ns on the lowest share, the gate is missed.
        assert_eq!(
            q_w3(&b(60.0))["b1"]["cost_awake_at_most_50_ns"],
            json!(false)
        );
        // Below the clock's resolution is read on the same cost, not on the mean of every call.
        let under = q_w3(&b(-2.0));
        assert_eq!(
            under["b1"]["figures"][1]["below_the_clock_resolution"],
            json!(true)
        );
        assert_eq!(
            read["b1"]["figures"][1]["below_the_clock_resolution"],
            json!(false)
        );
    }

    #[test]
    fn q_w3_and_q_w4_read_part_b() {
        let s = |wake: &str, waker: &str, conductor: &str, cost: f64| {
            wake_series(wake, waker, conductor, cost, cost)
        };
        let b = |series: Vec<Value>| json!({ "result": { "clock_tick_ns": 41, "series": series }});
        let idle = vec![
            s("B1", "idle", "asleep", 900.0),
            s("B1", "idle", "awake", 40.0),
            s("B2", "idle", "awake", 400.0),
        ];
        let mut every_state = idle.clone();
        every_state.extend([
            s("B1", "computing", "asleep", 900.0),
            s("B1", "computing", "awake", 40.0),
        ]);
        let read = q_w3(&b(every_state));
        assert_eq!(read["holds"], json!(true));
        assert_eq!(read["b1"]["missing"], json!([]));
        // The waker computing never ran: the rule is not measured.
        let read = q_w3(&b(idle.clone()));
        assert_eq!(read["holds"], Value::Null);
        assert_eq!(read["b1"]["missing"].as_array().map(Vec::len), Some(2));
        let w4 = q_w4(&b(idle));
        assert_eq!(
            w4["comparisons"][0]["verdict_on_the_lowest_means"],
            json!("B1 cheaper")
        );
        // A few preempted calls pull B1's mean of every call above B2's: Q-W4 reads, as Q-W3
        // does, the mean of the lowest share, and B1 stays the cheaper.
        let preempted = vec![
            wake_series("B1", "idle", "awake", 900.0, 40.0),
            s("B2", "idle", "awake", 400.0),
        ];
        let w4 = q_w4(&b(preempted));
        assert_eq!(
            w4["comparisons"][0]["verdict_on_the_lowest_means"],
            json!("B1 cheaper")
        );
        assert_eq!(w4["comparisons"][0]["b1_mean_less_clock_ns"], json!(900.0));
        assert_eq!(
            w4["comparisons"][0]["b1_lowest_mean_less_clock_ns"],
            json!(40.0)
        );
    }

    #[test]
    fn an_empty_series_writes_a_null_cost_that_no_rule_reads_as_under_the_clock() {
        // The corrected cost of an empty series is not a number, so `null`: not measured, never
        // "no more than the clock".
        let b = |series: Vec<Value>| json!({ "result": { "kept_percent": 99, "series": series } });
        let empty = || {
            json!({ "wake": "B1", "waker": "idle", "conductor": "awake",
                    "latency_ns": { "p99": 10_000.0 },
                    "waker_cost_lowest_mean_less_clock_ns": f64::NAN,
                    "waker_cost_ns": { "iqr": 1.0 } })
        };
        let read = q_w3(&b(vec![empty()]));
        assert_eq!(
            read["b1"]["figures"][0]["below_the_clock_resolution"],
            Value::Null
        );
        assert_eq!(read["b1"]["cost_awake_at_most_50_ns"], Value::Null);
        // Every state run, every other figure within its gate: the rule is not measured, never
        // failed, on the figure that is missing.
        let within = |waker: &str, conductor: &str| {
            json!({ "wake": "B1", "waker": waker, "conductor": conductor,
                    "latency_ns": { "p99": 10_000.0 },
                    "waker_cost_lowest_mean_less_clock_ns": 1.0,
                    "waker_cost_ns": { "iqr": 1.0 } })
        };
        let every_state = q_w3(&b(vec![
            empty(),
            within("computing", "awake"),
            within("idle", "asleep"),
            within("computing", "asleep"),
        ]));
        assert_eq!(every_state["b1"]["missing"], json!([]));
        assert_eq!(every_state["b1"]["cost_asleep_at_most_1_us"], json!(true));
        assert_eq!(every_state["b1"]["cost_awake_at_most_50_ns"], Value::Null);
        assert_eq!(every_state["holds"], Value::Null);
        // The latency of an asleep series not measured: not measured either.
        let mut no_latency = within("idle", "asleep");
        no_latency["latency_ns"]["p99"] = Value::Null;
        let latency = q_w3(&b(vec![no_latency]));
        assert_eq!(latency["b1"]["latency_p99_at_most_50_us"], Value::Null);
        let other = json!({ "wake": "B2", "waker": "idle", "conductor": "awake",
                            "waker_cost_lowest_mean_less_clock_ns": -3.0,
                            "waker_cost_ns": { "iqr": 1.0 } });
        let w4 = q_w4(&b(vec![empty(), other]));
        assert_eq!(
            w4["comparisons"][0]["verdict_on_the_lowest_means"],
            Value::Null
        );
    }

    #[test]
    fn q_w4_reads_a_gap_within_the_threshold_as_noise() {
        // B1 awake at +3.4 ns, B2 at +3.1 ns, calls of 0 or 1 tick.
        assert_eq!(means_verdict((3.4, 41.0), (3.1, 41.0)), "in the noise");
        // Under a tick apart, on either side of the empty pair.
        assert_eq!(means_verdict((3.0, 41.0), (-5.0, 41.0)), "in the noise");
        assert_eq!(means_verdict((10.0, 41.0), (400.0, 41.0)), "B1 cheaper");
    }

    #[test]
    fn q_w1_names_the_margins_of_the_rule_not_run_under_the_smallest() {
        let a = |margins: &[(&str, f64)]| {
            both_loads(|| {
                let mut s = every("W1", 300_000.0, 1.0, 0.001, "no accumulation");
                for (form, p99) in margins {
                    s.extend(every(form, *p99, 1.0, 0.001, "no accumulation"));
                }
                s
            })
        };
        // 50 misses, 200 meets the rule: 25 and 100 not run, 200 is not the smallest known.
        let gaps = q_w1(
            &settings(),
            &a(&[("W3-50", 60_000.0), ("W3-200", 40_000.0)]),
        );
        assert_eq!(gaps["smallest_w3_meeting_the_rule"], Value::Null);
        assert_eq!(
            gaps["w3_margins_of_the_rule_not_run"],
            json!(["W3-25", "W3-100"])
        );
        assert!(
            gaps["reading"]
                .as_str()
                .is_some_and(|r| r.contains("not measured: W3-25, W3-100 not run"))
        );
        // 25 misses, 50 meets it: the larger margins not run decide nothing.
        let read = q_w1(&settings(), &a(&[("W3-25", 60_000.0), ("W3-50", 40_000.0)]));
        assert_eq!(read["smallest_w3_meeting_the_rule"], json!("W3-50"));
        assert_eq!(read["w3_margins_of_the_rule_not_run"], json!([]));
        // Every margin run misses: those not run could meet it.
        let none = q_w1(&settings(), &a(&[("W3-25", 60_000.0)]));
        assert_eq!(none["smallest_w3_meeting_the_rule"], Value::Null);
        assert_eq!(
            none["w3_margins_of_the_rule_not_run"],
            json!(["W3-50", "W3-100", "W3-200", "W3-500"])
        );
        assert!(
            none["reading"]
                .as_str()
                .is_some_and(|r| r.ends_with("not run, and every margin run misses it"))
        );
        assert!(
            gaps["reading"]
                .as_str()
                .is_some_and(|r| r.ends_with("under the smallest margin run not known to miss it"))
        );
    }

    #[test]
    fn q_w6_names_the_forms_of_w4_not_run() {
        let w1 = both_loads(|| every("W1", 1.0, 1.0, 0.001, "no accumulation"));
        assert_eq!(
            q_w6(&w1)["reading"],
            "not measured: W4-default and W4-spin-hint not run"
        );
        let one = both_loads(|| every("W4-default", 1.0, 1.0, 0.001, "no accumulation"));
        assert_eq!(q_w6(&one)["reading"], "not measured: W4-spin-hint not run");
        let both = both_loads(|| {
            let mut s = every("W4-default", 1.0, 1.0, 0.001, "no accumulation");
            s.extend(every("W4-spin-hint", 1.0, 1.0, 0.001, "no accumulation"));
            s
        });
        let read = q_w6(&both);
        assert!(
            read["reading"]
                .as_str()
                .is_some_and(|r| r.starts_with("published"))
        );
        assert_eq!(read["comparisons"].as_array().map(Vec::len), Some(20));
    }

    #[test]
    fn q_w1_says_when_no_w3_margin_ran() {
        let a = both_loads(|| every("W1", 300_000.0, 1.0, 0.001, "no accumulation"));
        let read = q_w1(&settings(), &a);
        assert_eq!(read["w1"]["holds"], json!(false));
        assert!(
            read["reading"]
                .as_str()
                .is_some_and(|r| r.contains("no W3 margin was run"))
        );
    }

    /// The budget of Q-W1 is read on every form of the class: W1 misses it, W5 holds it, a W3
    /// margin that costs too much misses it, a form that lacks a grid is not measured; when no
    /// margin meets the rule, the reading says an open defect, never a limit.
    #[test]
    fn the_budget_is_read_on_every_form() {
        let a = every_load(|| {
            let mut s = every("W1", 300_000.0, 1.0, 0.001, "no accumulation");
            s.extend(every("W5", 100_000.0, 900_000.0, 0.001, "no accumulation"));
            s.extend(every(
                "W3-25",
                100_000.0,
                900_000.0,
                0.05,
                "no accumulation",
            ));
            for p in RULE_MARGINS_US.into_iter().skip(1) {
                s.extend(every(
                    &format!("W3-{p}"),
                    60_000.0,
                    900_000.0,
                    0.001,
                    "no accumulation",
                ));
            }
            s.extend(
                every("W2", 100_000.0, 900_000.0, 0.001, "no accumulation")
                    .into_iter()
                    .skip(1),
            );
            s
        });
        let read = q_w1(&settings(), &a);
        let of = |form: &str| {
            read["budget_by_form"]
                .as_array()
                .and_then(|rows| rows.iter().find(|r| r["form"] == form))
                .cloned()
                .unwrap_or(Value::Null)
        };
        assert_eq!(of("W1")["holds"], json!(false), "{read}");
        assert_eq!(of("W1")["p99_at_most_250_us"], json!(false));
        assert_eq!(of("W5")["holds"], json!(true), "{}", of("W5"));
        assert_eq!(of("W5")["worst_p99"]["ns"], json!(100_000.0));
        assert_eq!(of("W3-25")["cpu_at_most_2_percent"], json!(false));
        assert_eq!(of("W3-25")["holds"], json!(false));
        assert_eq!(of("W2")["holds"], json!(null), "{}", of("W2"));
        assert!(
            read["budget_rule"]
                .as_str()
                .is_some_and(|r| r.contains("maintainer"))
        );
        let none = q_w1(
            &settings(),
            &both_loads(|| {
                let mut s = every("W1", 300_000.0, 1.0, 0.001, "no accumulation");
                for p in RULE_MARGINS_US {
                    s.extend(every(
                        &format!("W3-{p}"),
                        60_000.0,
                        1.0,
                        0.001,
                        "no accumulation",
                    ));
                }
                s
            }),
        );
        let reading = none["reading"].as_str().unwrap_or("");
        assert!(reading.contains("an open defect, not a limit"), "{reading}");
        assert!(!reading.contains("written as a limit"), "{reading}");
    }

    /// The budget of a form reads the saturated cores too (002-boucle-d-image A22.7, A22.8): a
    /// miss there misses the budget, and a form not run there is not measured.
    #[test]
    fn the_budget_reads_the_saturated_cores() {
        let budget_of_w5 = |a: &[Value]| {
            q_w1(&settings(), a)["budget_by_form"]
                .as_array()
                .and_then(|rows| rows.iter().find(|r| r["form"] == "W5"))
                .cloned()
                .unwrap_or(Value::Null)
        };
        let holding = || every("W5", 100_000.0, 900_000.0, 0.001, "no accumulation");
        let mut missed = both_loads(holding);
        missed.push(load(
            "A-charge-12",
            every("W5", 100_000_000.0, 100_000_000.0, 0.001, "no accumulation"),
        ));
        let read = budget_of_w5(&missed);
        assert_eq!(read["holds"], json!(false), "{read}");
        assert_eq!(read["worst_p99"]["load"], json!("A-charge-12"));
        let not_run = budget_of_w5(&both_loads(holding));
        assert_eq!(not_run["holds"], Value::Null, "{not_run}");
        assert!(
            not_run["missing"]
                .as_array()
                .is_some_and(|m| m.iter().all(|x| x["load"] == "A-charge-12") && !m.is_empty())
        );
        assert_eq!(budget_of_w5(&every_load(holding))["holds"], json!(true));
    }

    /// The second pass takes, class by class in the order asked, the forms whose budget holds on
    /// the first pass: not a form that misses it, nor one not measured, nor a class not read.
    #[test]
    fn the_second_pass_takes_the_forms_that_hold_the_budget() {
        let in_classes = |series: Vec<Value>| -> Vec<Value> {
            ["unset", "critical", "fifo"]
                .into_iter()
                .flat_map(|class| {
                    series.iter().cloned().map(move |mut s| {
                        s["class"] = json!(class);
                        s
                    })
                })
                .collect()
        };
        let a = every_load(|| {
            let mut s = every("W5", 100_000.0, 900_000.0, 0.001, "no accumulation");
            s.extend(every(
                "W3-25",
                100_000.0,
                900_000.0,
                0.001,
                "no accumulation",
            ));
            // Misses the 99th percentile.
            s.extend(every("W1", 300_000.0, 900_000.0, 0.001, "no accumulation"));
            // Lacks a deadline of the rule: not measured.
            s.extend(
                every("W3-50", 1.0, 1.0, 0.001, "no accumulation")
                    .into_iter()
                    .skip(1),
            );
            in_classes(s)
        });
        let mut s = settings();
        s.conductor_classes = vec!["fifo", "unset", "critical"];
        let mut read = q_w1_by_class(&s, &s.conductor_classes, &a);
        let held = |ways: &[Way]| -> Vec<(String, String)> {
            ways.iter()
                .map(|w| (w.class.clone(), w.form.clone()))
                .collect()
        };
        let pairs = |list: &[(&str, &str)]| -> Vec<(String, String)> {
            list.iter()
                .map(|(c, f)| ((*c).to_owned(), (*f).to_owned()))
                .collect()
        };
        let ways = ways_holding_the_budget(&read, &s.conductor_classes);
        assert_eq!(
            held(&ways),
            pairs(&[
                ("fifo", "W3-25"),
                ("fifo", "W5"),
                ("unset", "W3-25"),
                ("unset", "W5"),
                ("critical", "W3-25"),
                ("critical", "W5"),
            ])
        );
        assert!(ways.iter().all(|w| w.cost == 0.001), "{ways:?}");
        // A class not read (a degraded pose) gives no way; nor does a class whose every form
        // misses the budget.
        read["unset"] = json!("not measured: the pose of unset was degraded");
        if let Some(rows) = read["critical"]["budget_by_form"].as_array_mut() {
            for row in rows {
                row["holds"] = json!(false);
            }
        }
        assert_eq!(
            held(&ways_holding_the_budget(&read, &s.conductor_classes)),
            pairs(&[("fifo", "W3-25"), ("fifo", "W5")])
        );
        assert!(ways_holding_the_budget(&json!({}), &s.conductor_classes).is_empty());
    }

    /// The way chosen is the least cost among those that hold (DEC-130 on the costs); equal
    /// costs, the lower worst 99.9th percentile, then the lower worst 99th; all equal, the earlier
    /// in the order asked. No way: none.
    #[test]
    fn the_chosen_way_is_the_least_cost_that_holds() {
        let way = |class: &str, form: &str, cost: f64, p99_9: f64, p99: f64| Way {
            class: class.to_owned(),
            form: form.to_owned(),
            cost,
            worst_p99_9_ns: p99_9,
            worst_p99_ns: p99,
        };
        let chosen = |ways: &[Way]| chosen_way(ways).map(|w| (w.class.clone(), w.form.clone()));
        let named = |c: &str, f: &str| Some((c.to_owned(), f.to_owned()));
        let cheap = [
            way("critical", "W5", 0.004, 500_000.0, 90_000.0),
            way("critical", "W3-25", 0.019, 100_000.0, 20_000.0),
            way("fifo", "W1", 0.002, 800_000.0, 200_000.0),
        ];
        assert_eq!(chosen(&cheap), named("fifo", "W1"));
        let equal_costs = [
            way("critical", "W5", 0.002, 500_000.0, 90_000.0),
            way("fifo", "W1", 0.002, 400_000.0, 200_000.0),
        ];
        assert_eq!(chosen(&equal_costs), named("fifo", "W1"));
        let equal_p99_9 = [
            way("critical", "W5", 0.002, 400_000.0, 90_000.0),
            way("fifo", "W1", 0.002, 400_000.0, 200_000.0),
        ];
        assert_eq!(chosen(&equal_p99_9), named("critical", "W5"));
        let all_equal = [
            way("critical", "W5", 0.002, 400_000.0, 90_000.0),
            way("fifo", "W1", 0.002, 400_000.0, 90_000.0),
        ];
        assert_eq!(chosen(&all_equal), named("critical", "W5"));
        // No thread can wake a plain sleep: a witness, never the way, even the cheapest.
        let witness = way("critical", "W2", 0.0001, 1_000.0, 1_000.0);
        assert_eq!(chosen(std::slice::from_ref(&witness)), None);
        let w5 = way("critical", "W5", 0.004, 500_000.0, 90_000.0);
        // No class posed: a witness too.
        let unposed = way("unset", "W1", 0.0001, 1_000.0, 1_000.0);
        assert_eq!(chosen(&[unposed, witness, w5]), named("critical", "W5"));
        assert_eq!(chosen(&[]), None);
    }

    /// The ways read from Q-W1 carry the cost and the worst delays the budget publishes, so that
    /// the choice reads them.
    #[test]
    fn a_way_carries_the_figures_of_its_budget() {
        let mut a = every_load(|| every("W5", 100_000.0, 900_000.0, 0.001, "no accumulation"));
        for launch in &mut a {
            if let Some(series) = launch["result"]["series"].as_array_mut() {
                for s in series {
                    s["class"] = json!("critical");
                }
            }
        }
        let mut s = settings();
        s.conductor_classes = vec!["critical"];
        let read = q_w1_by_class(&s, &s.conductor_classes, &a);
        let ways = ways_holding_the_budget(&read, &s.conductor_classes);
        assert_eq!(ways.len(), 1, "{read}");
        assert_eq!(ways[0].cost, 0.001);
        assert_eq!(ways[0].worst_p99_9_ns, 900_000.0);
        assert_eq!(ways[0].worst_p99_ns, 100_000.0);
    }

    /// The rule needs the grid at 30 Hz, the longest wait of the window and with 60 Hz its worst
    /// case (002-boucle-d-image A22.6): W1 run without it is not measured.
    #[test]
    fn the_rule_needs_the_grid_at_30_hz() {
        let without_30 = both_loads(|| {
            RULE_RELATIVE_NS
                .map(|d| series("W1", d, 1.0, 1.0))
                .into_iter()
                .chain([60, 120, 144, 240].map(|hz| grid("W1", hz, 1.0, 0.001, "no accumulation")))
                .collect()
        });
        let read = q_w1(&settings(), &without_30);
        assert_eq!(read["w1"]["holds"], Value::Null, "{read}");
        assert!(
            read["w1"]["missing"]
                .as_array()
                .is_some_and(|m| m.iter().any(|x| x["grid_hz"] == 30))
        );
    }

    #[test]
    fn q_w7_writes_the_image_rate_of_its_setting() {
        let mut s = settings();
        s.images_per_second = 90;
        let rule = q_w7(&s, &json!({ "result": { "series": [] } }))["rule"].clone();
        assert!(
            rule.as_str()
                .is_some_and(|r| r.contains("times 90 images per second"))
        );
    }

    /// A relative series of part A in `class`, with its median and interquartile range.
    fn in_class(class: &str, form: &str, deadline: u64, p50: f64, iqr: f64) -> Value {
        json!({ "class": class, "form": form, "kind": "relative", "deadline_ns": deadline,
                "lateness_ns": { "p50": p50, "iqr": iqr, "p99": p50 } })
    }

    fn launch_in(series: Vec<Value>, degraded: bool) -> Value {
        json!({ "result": { "load": "A-repos", "clock_tick_ns": 41.0, "series": series,
                "conductor_classes": [
                    { "class": "unset", "born": { "read_at_birth": "default" } },
                    { "class": "critical", "born": { "degraded": degraded } } ] } })
    }

    #[test]
    fn critical_is_read_against_unset_in_the_same_launch() {
        let mut s = settings();
        s.conductor_classes = vec!["unset", "critical"];
        let series = vec![
            // A quarter of 8.333 ms late without the class, 30 us with it: lower.
            in_class("critical", "W1", 8_333_333, 30_000.0, 5_000.0),
            in_class("unset", "W1", 8_333_333, 2_092_000.0, 20_000.0),
            // 1 us apart, interquartile ranges of 5 us: in the noise.
            in_class("critical", "W2", 8_333_333, 2_001_000.0, 5_000.0),
            in_class("unset", "W2", 8_333_333, 2_000_000.0, 5_000.0),
            in_class("critical", "W1", 4_000_000, 1_500_000.0, 1_000.0),
            in_class("unset", "W1", 4_000_000, 1_009_000.0, 1_000.0),
            // Neither moves, one step of the clock apart.
            in_class("critical", "W1", 1_000_000, 82.0, 0.0),
            in_class("unset", "W1", 1_000_000, 41.0, 0.0),
        ];
        let read = conductor_class(&s, &[launch_in(series.clone(), false)]);
        let against = &read["critical_against_unset"];
        let verdicts: Vec<&Value> = against["pairs"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|x| &x["verdict"])
            .collect();
        assert_eq!(
            verdicts,
            [
                "lower in critical",
                "in the noise",
                "higher in critical",
                "below the clock's resolution"
            ]
        );
        assert_eq!(against["verdicts_of_w1"]["lower in critical"], 1);
        assert_eq!(against["verdicts"]["in the noise"], 1);
        // A degraded pose: no verdict, and the questions of that class are not measured.
        let degraded = conductor_class(&s, &[launch_in(series.clone(), true)]);
        assert!(degraded["critical_against_unset"].is_string());
        let [w1, w2, w6] = part_a_by_class(&s, &[launch_in(series.clone(), true)]);
        for question in [&w1, &w2, &w6] {
            assert_eq!(
                question["critical"],
                "not measured: the pose of critical was degraded"
            );
            assert!(question["unset"].is_object());
        }
        // A load thread whose pose was degraded: no class is measured, the load not being the
        // one asked.
        let mut load_degraded = launch_in(series.clone(), false);
        load_degraded["result"]["load_classes"] =
            json!([{ "class": "critical", "born": { "degraded": true } }]);
        assert!(
            conductor_class(&s, &[load_degraded.clone()])["critical_against_unset"].is_string()
        );
        let [w1, w2, w6] = part_a_by_class(&s, &[load_degraded]);
        for question in [&w1, &w2, &w6] {
            for class in ["unset", "critical"] {
                assert_eq!(
                    question[class],
                    "not measured: the pose of a load thread was degraded"
                );
            }
        }
        // Two grids under another thermal pressure: no verdict for the pair.
        let grid = |class: &str, after: u64| {
            json!({ "class": class, "form": "W1", "kind": "grid", "step_ns": 8_333_333,
                    "thermal_pressure_level_before": 0, "thermal_pressure_level_after": after,
                    "lateness_ns": { "p50": 1.0, "iqr": 1.0 } })
        };
        let unread = |class: &str| {
            json!({ "class": class, "form": "W1", "kind": "grid", "step_ns": 8_333_333,
                    "thermal_pressure_level_before": null, "thermal_pressure_level_after": 0,
                    "lateness_ns": { "p50": 1.0, "iqr": 1.0 } })
        };
        let blind = conductor_class(
            &s,
            &[launch_in(vec![unread("critical"), unread("unset")], false)],
        );
        assert_eq!(
            blind["critical_against_unset"]["pairs"][0]["verdict"],
            "not read: the thermal pressure could not be read"
        );
        let hotter = conductor_class(
            &s,
            &[launch_in(
                vec![grid("critical", 1), grid("unset", 0)],
                false,
            )],
        );
        assert_eq!(
            hotter["critical_against_unset"]["pairs"][0]["verdict"],
            "not read: the thermal pressure differed between the two grids"
        );
        // One class only: nothing to read.
        let alone = conductor_class(&settings(), &[launch_in(series.clone(), false)]);
        assert!(alone["critical_against_unset"].is_string());
        // The questions of part A are read for each class, on its series only.
        let [_, q, _] = part_a_by_class(&s, &[launch_in(series, false)]);
        assert!(q.get("unset").is_some() && q.get("critical").is_some());
    }

    #[test]
    fn q_w4_says_when_the_clock_cannot_tell() {
        // Both at or under the empty pair: the only clock case of the means.
        assert_eq!(
            means_verdict((-3.0, 0.0), (-1.0, 41.0)),
            "below the clock's resolution"
        );
        assert_eq!(means_verdict((10.0, 0.0), (40.0, 1.0)), "B1 cheaper");
        assert_eq!(means_verdict((10.0, 0.0), (10.0, 0.0)), "in the noise");
        // Neither median moves: 50 ns apart, more than a tick of 41.67 ns and under 1.5, is
        // read; so is 30 ns, under a tick, a mean falling between the ticks.
        assert_eq!(means_verdict((10.0, 0.0), (60.0, 0.0)), "B1 cheaper");
        assert_eq!(means_verdict((10.0, 0.0), (40.0, 0.0)), "B1 cheaper");
        assert_eq!(means_verdict((60.0, 0.0), (10.0, 0.0)), "B1 dearer");
    }

    #[test]
    fn the_noise_rule_says_what_q_w4_reads_and_its_factor() {
        let factor = format!("past {iqrs} times", iqrs = noise_iqrs());
        let rule = noise_rule();
        assert!(
            rule.starts_with(&noise_rule_text_with_the_clock())
                && rule.contains(&factor)
                && rule.contains("Q-W4: between the lowest means less the clock")
                && rule.contains("between two medians (noise_gap)")
                && rule.contains("noise_gap_of_means, for Q-W4's means (no clock's case")
        );
        let note = q_w4(&json!({ "result": { "series": [] } }))["note"].clone();
        // Part B did not run: the share is not measured, like the tick, never "null %".
        // Said once, never "null".
        let unmeasured = |text: &Value| {
            text.as_str().is_some_and(|n| {
                n.matches("lowest share (kept_percent: not measured) of")
                    .count()
                    == 1
                    && !n.contains("null")
            })
        };
        assert!(unmeasured(&note));
        assert!(unmeasured(
            &q_w3(&json!({ "result": { "series": [] } }))["cost_read_on"]
        ));
        assert!(
            note.as_str()
                .is_some_and(|n| n.contains(&format!("at most {iqrs} times", iqrs = noise_iqrs())))
        );
    }
}
