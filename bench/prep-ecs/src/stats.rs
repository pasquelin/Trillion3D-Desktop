//! The statistics of the bench: the samples of every launch of a case put together, their
//! median and quartiles, and, for each question of the demand, the figures its rule reads.
//! The bench computes what each rule compares and says where a gap is in the noise; it does
//! not write the design's answer: the measuring agent reads it with the figures, the design
//! applies it.

use bench_runner::{Gap, NOISE_IQRS, ONE_STEP_FACTOR, noise_gap};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

// The thresholds of the rules of the first round, each written once, each from the demand
// (`docs/plan/P1-bancs-preparatoires/ecs.md`, « Ce que chaque mesure tranche, et la règle qui
// décidera »), with its question. DEC-130 removed every relative threshold: they decide
// nothing any more, their fields are published for comparison with the first round only
// (`FIRST_ROUND_THRESHOLDS`), and each verdict is read from the noise (`dec_130`, `noise`,
// `gap`). The absolute budget of Q-ECS4 stays.

/// The margins of Q-ECS1 that T1 may lose by against the best library: settings of the bench
/// (`T3DD_PREP_ECS_Q_ECS1_HOT_MARGIN`, `T3DD_PREP_ECS_Q_ECS1_STRUCTURE_MARGIN`), 0 by default:
/// DEC-130 removed the 10 % of DEC-114 and the 25 % of DEC-128, every gain read beyond the
/// noise counts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Q1Margins {
    /// On the hot operations (A1, A2, A3, A7).
    pub hot: f64,
    /// On the structural changes (A4, A5).
    pub structure: f64,
}

impl Q1Margins {
    /// The margins as the result publishes them (the settings and Q-ECS1).
    pub fn json(self) -> Value {
        json!({ "hot": self.hot, "structure": self.structure })
    }
}

/// Q-ECS1, first round: T1 kept within 10 % of the best library on every hot operation
/// (DEC-114), and the architect's reading of 25 % on the structural changes (DEC-128); both
/// removed by DEC-130, published for comparison with the first round only.
const Q_ECS1_FIRST_ROUND_MARGINS: Q1Margins = Q1Margins {
    hot: 0.10,
    structure: 0.25,
};

/// Q-ECS2: A1 and A2 within 5 % of the best time (a factor of it).
const Q_ECS2_TRAVERSAL_FACTOR: f64 = 1.05;
/// Q-ECS2: A4 not more than 10 % above the best (a factor of it).
const Q_ECS2_CHANGES_FACTOR: f64 = 1.10;
/// Q-ECS3 (1) and (2): the tracked slice's writer at most 10 % above the raw slice's, row by
/// row at most 10 % above unmarked (a factor of the other).
const Q_ECS3_WRITER_FACTOR: f64 = 1.10;
/// Q-ECS3 (1): writer + reader smaller than the raw slice's; Q-ECS4: at 1 %, at least as fast
/// as `bevy_ecs` with its summary tick; and the ratios published without a threshold: the
/// other itself, no margin.
const NO_MARGIN: f64 = 1.0;
/// Q-ECS4: at 0 %, the reader of T1 costs less than 1 µs (in ns) …
const Q_ECS4_READER_NS: f64 = 1e3;
/// … for 1 000 000 entities (the threshold scaled to the size measured).
const Q_ECS4_ENTITIES: f64 = 1e6;
/// Nanoseconds in a microsecond: the unit the rule of Q-ECS4 writes its threshold in.
const NS_PER_MICROSECOND: f64 = 1e3;
/// Q-ECS5: the smallest least batch that reaches 90 % of the efficiency of the largest.
const Q_ECS5_SHARE_OF_THE_LARGEST: f64 = 0.9;
/// Q-ECS6: interleaving chosen only if faster by 5 % (a factor of the contiguous time).
const Q_ECS6_INTERLEAVED_FACTOR: f64 = 0.95;
/// Q-ECS7: three columns only if at least 1.3 times faster.
const Q_ECS7_THREE_COLUMNS_SPEEDUP: f64 = 1.3;
/// Q-ECS10: the form B stays if its borrows cost at most 1 % of the loop's time.
const Q_ECS10_BORROWS_SHARE: f64 = 0.01;
/// Q-ECS11: (b) stays the form of `ReduceInOrder` if it costs at most 1.5 times (a) per row.
const Q_ECS11_PAIRWISE_FACTOR: f64 = 1.5;

/// The digits a threshold shows in a rule's text: its float noise rounded off (`1.1 × 100` reads
/// `110`, not `110.00000000000001`).
const TEXT_ROUNDING: f64 = 1e9;

/// `x` as a rule's text writes it.
fn shown(x: f64) -> f64 {
    (x * TEXT_ROUNDING).round() / TEXT_ROUNDING
}

/// A share as a rule's text writes it, in percent (`0.1` → `10 %`).
fn percent(share: f64) -> String {
    format!("{} %", shown(share * 100.0))
}

/// A whole number as a rule's text writes it, its thousands spaced (`1 000 000`).
fn spaced(x: f64) -> String {
    let digits = shown(x).to_string();
    let mut out = String::new();
    for (k, digit) in digits.chars().enumerate() {
        if k > 0 && (digits.len() - k).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(digit);
    }
    out
}

/// A factor as a rule's text writes it (`2` → `twice`, `1.5` → `1.5 times`).
fn times(factor: f64) -> String {
    match shown(factor) {
        2.0 => "twice".to_owned(),
        f => format!("{f} times"),
    }
}

/// The witnesses of A7 whose threads pose no class, on purpose (`scope-empty` less the pose).
const UNPOSED_WITNESS: &str = "scope-empty-unposed";
/// The start of what the threads of a form made at each pass say of their pose (`when`, in
/// `loops/src/part_a7.rs`).
const POSED_AT_EACH_PASS: &str = "at each pass";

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

/// The noise rule as the result writes it: that of `bench_runner` (DEC-103), between two medians
/// (`noise_gap`), its factors read there, with the step of the clock in the unit of the samples.
pub fn noise_rule() -> String {
    format!(
        "DEC-103, the rule of bench_runner between two medians (noise_gap): a gap is read only past {} the larger interquartile range of the two; otherwise: in the noise; both ranges zero and the gap under {ONE_STEP_FACTOR} ticks of the clock: below the clock's resolution. A tick is in the unit of the samples: the step of the clock (clock_step_ns, read by bench_runner::clock_step_ns) divided by the passes of a sample and by the units of a pass, the fewest passes of the launches (ns_per_unit.clock_tick_ns); without the step, the clock's case is left out. Against a threshold (a factor of the other), the other's median, interquartile range and tick are scaled by the factor; a difference of medians takes the larger interquartile range and the larger tick of its terms; two statistics read the larger of their ticks",
        times(NOISE_IQRS)
    )
}

/// What a case that failed its check says ("id: reason"); `None` when it passed.
pub fn check_failure(case: &Value) -> Option<String> {
    (!case["check_failed"].is_null()).then(|| format!("{}: {}", case["id"], case["check_failed"]))
}

/// Adds the cases of a launch to `merged`, by id: the samples of each metric appended, the
/// passes per sample kept per launch. The cases that passed their check are merged; then the
/// merge is refused if one failed its check, or if one id came twice in the launch (two cases
/// of one name would be taken for two launches of one case).
pub fn merge(merged: &mut Vec<Value>, launch: &Value) -> Result<(), String> {
    // What each launch adds to a list of its own: the merged key, the key of the launch.
    const PER_LAUNCH: [(&str, &str); 3] = [
        ("passes_per_sample", "passes_per_sample"),
        ("facts_by_launch", "facts"),
        ("thread_classes_by_launch", "thread_classes"),
    ];
    let mut refused = Vec::new();
    let mut seen = BTreeSet::new();
    for case in launch["cases"].as_array().ok_or("a launch has no cases")? {
        if !seen.insert(case["id"].to_string()) {
            refused.push(format!("{}: twice in one launch", case["id"]));
            continue;
        }
        if let Some(failure) = check_failure(case) {
            refused.push(failure);
            continue;
        }
        match merged.iter_mut().find(|m| m["id"] == case["id"]) {
            None => {
                let mut first = case.clone();
                for (key, from) in PER_LAUNCH {
                    first[key] = json!([case[from]]);
                }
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
                    let more = b["samples_ns_per_unit"].as_array().ok_or("no samples")?;
                    a["samples_ns_per_unit"]
                        .as_array_mut()
                        .ok_or("no samples")?
                        .extend_from_slice(more);
                }
                for (key, from) in PER_LAUNCH {
                    m[key]
                        .as_array_mut()
                        .ok_or("a merged case lacks a list")?
                        .push(case[from].clone());
                }
            }
        }
    }
    if refused.is_empty() {
        Ok(())
    } else {
        Err(refused.join("; "))
    }
}

/// The statistics of every metric of every case, each with the tick of the clock in its unit
/// (`clock_tick_ns`, [`clock_tick`]) when the step of the clock (`clock_step_ns`) is known.
pub fn summarise(cases: &mut [Value], clock_step_ns: Option<f64>) {
    for case in cases {
        let fewest_passes = fewest_passes(&case["passes_per_sample"]);
        for metric in case["metrics"].as_array_mut().into_iter().flatten() {
            let samples: Vec<f64> = metric["samples_ns_per_unit"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_f64)
                .collect();
            let tick = clock_tick(
                clock_step_ns,
                fewest_passes,
                metric["units_per_pass"].as_u64(),
            );
            metric["ns_per_unit"] = summary(&samples);
            metric["ns_per_unit"]["clock_tick_ns"] = json!(tick);
        }
    }
}

/// The fewest passes of a sample over the launches of a case (`passes_per_sample`: one number
/// per launch once merged, one number for a single launch); `None` without one.
fn fewest_passes(passes: &Value) -> Option<u64> {
    match passes.as_array() {
        Some(list) => list.iter().filter_map(Value::as_u64).min(),
        None => passes.as_u64(),
    }
}

/// The tick of the clock in the unit of a sample (ns per unit): a sample is a time in whole
/// nanoseconds divided by its passes and by the units of a pass (as the loads divide it,
/// `units_per_pass` at least one), so it moves by the step over that count; the coarsest sample,
/// of the fewest passes, gives the tick. That is the tick the noise rule reads, not the error of
/// a sample: a load timed in one block over its passes is off by one step at most, but one timed
/// pass by pass and summed (B2, A5's creation and destruction, A6's reader when it writes) is off
/// by up to one step per pass, up to the step over the units of a pass in the sample's unit.
/// `None` without the step, the passes or the units.
fn clock_tick(step: Option<f64>, fewest_passes: Option<u64>, units: Option<u64>) -> Option<f64> {
    let count = fewest_passes.filter(|&p| p > 0)? as f64 * units?.max(1) as f64;
    Some(step? / count)
}

/// The cases, indexed for the questions.
pub struct Cases<'a>(pub &'a [Value]);

/// One case's statistic.
#[derive(Clone, Copy, Debug)]
pub struct Stat {
    pub median: f64,
    pub iqr: f64,
    /// The tick of the clock in the unit of the statistic (`clock_tick_ns`), when known.
    pub tick: Option<f64>,
}

impl Stat {
    fn json(self) -> Value {
        json!({ "median": self.median, "iqr": self.iqr, "clock_tick_ns": self.tick })
    }

    /// The statistic a summary holds ([`summary`] with its `clock_tick_ns`, or [`Stat::json`]);
    /// `None` without a median or an interquartile range.
    fn from_json(v: &Value) -> Option<Stat> {
        Some(Stat {
            median: v["median"].as_f64()?,
            iqr: v["iqr"].as_f64()?,
            tick: v["clock_tick_ns"].as_f64(),
        })
    }

    /// `factor` times the statistic: a threshold made of another, its spread and its tick
    /// scaled alike.
    fn scaled(self, factor: f64) -> Stat {
        Stat {
            median: self.median * factor,
            iqr: self.iqr * factor,
            tick: self.tick.map(|t| t * factor),
        }
    }

    /// The difference of two medians, with the larger interquartile range and the larger tick
    /// of the two.
    fn minus(self, other: Stat) -> Stat {
        Stat {
            median: self.median - other.median,
            iqr: self.iqr.max(other.iqr),
            tick: larger_tick(self, other),
        }
    }

    /// A value known without spread (a threshold of the demand), read by no clock.
    fn exact(value: f64) -> Stat {
        Stat {
            median: value,
            iqr: 0.0,
            tick: None,
        }
    }
}

/// The larger tick of two statistics, the one the rule reads between them; `None` when neither
/// has one.
fn larger_tick(a: Stat, b: Stat) -> Option<f64> {
    match (a.tick, b.tick) {
        (Some(x), Some(y)) => Some(x.max(y)),
        (x, y) => x.or(y),
    }
}

/// The common noise rule (`bench_runner::noise_gap`, DEC-103) between the medians of two
/// statistics, with the larger of their ticks.
fn gap_between(a: Stat, b: Stat) -> Gap {
    noise_gap((a.median, a.iqr), (b.median, b.iqr), larger_tick(a, b))
}

/// The noise rule on two statistics: "a faster" when `a` is below `b` out of the noise; "in the
/// noise" or "below the clock's resolution" when the rule tells nothing.
fn noise(a: Stat, b: Stat) -> &'static str {
    gap_between(a, b).words("a faster", "b faster")
}

/// `a` against `factor` times `b`, as a rule reads it: the ratio, whether it is within the
/// factor, and the noise rule on `a` against the threshold ("a faster": within it out of the
/// noise; "b faster": beyond it out of the noise).
fn against(a: Stat, b: Stat, factor: f64) -> Value {
    json!({
        "ratio": a.median / b.median,
        "factor": factor,
        "within": a.median <= factor * b.median,
        "noise": noise(a, b.scaled(factor)),
    })
}

impl<'a> Cases<'a> {
    /// The cases of part `part`, load `op`, at `n` (any when `None`).
    fn of(&self, part: &str, op: &str, n: Option<u64>) -> impl Iterator<Item = &'a Value> {
        self.0
            .iter()
            .filter(move |c| c["part"] == part && c["op"] == op && n.is_none_or(|n| c["n"] == n))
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
    Stat::from_json(&m["ns_per_unit"])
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

/// Q-ECS1: the witness T1 (its best form, of the first round or corrected) against the best of
/// `bevy_ecs` and `hecs`, load by load and size by size (A7 thread count by thread count): the
/// ratio, the two interquartile ranges, and whether the gap is beyond the noise (DEC-103); with
/// the margins of `margins` (0 by default, DEC-130: every readable gain counts). Each row of A7
/// publishes beside it what the threads made at each pass cost (the verdict keeps it).
fn q_ecs1(c: &Cases, margins: Q1Margins) -> Value {
    let mut rows = Vec::new();
    let loads: [(&str, &str, bool); 7] = [
        ("A1", "pass", true),
        ("A2", "pass", true),
        ("A3", "pass", true),
        ("A7", "pass", true),
        ("A4", "pass", false),
        ("A5", "create", false),
        ("A5", "destroy", false),
    ];
    let first = Q_ECS1_FIRST_ROUND_MARGINS;
    for (op, metric, hot) in loads {
        let (margin, first_round_margin) = if hot {
            (margins.hot, first.hot)
        } else {
            (margins.structure, first.structure)
        };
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
                let admissible = best(
                    c.of("A", op, Some(n))
                        .filter(same)
                        .filter(|x| x["candidate"] == ADMISSIBLE_LIBRARY),
                    metric,
                );
                let (Some((tf, ts)), Some((lf, ls))) = (t1, lib) else {
                    continue;
                };
                let ratio = ts.median / ls.median;
                let against_margin = noise(ts, ls.scaled(1.0 + margin));
                let against_first_round = noise(ts, ls.scaled(1.0 + first_round_margin));
                let mut row = json!({
                    "op": op, "metric": metric, "n": n, "threads": k,
                    "hot": hot,
                    "t1_best": { "form": tf, "stat": ts.json() },
                    "library_best": { "form": lf, "stat": ls.json() },
                    "t1_over_library": ratio,
                    "t1_iqr": ts.iqr,
                    "library_iqr": ls.iqr,
                    "gap": gap(ts, ls),
                    "noise": noise(ts, ls),
                    // The margin set for this run (0 by default, DEC-130): not the first
                    // round's, whose fields follow. `noise_against_the_margin` keeps the
                    // sense of a threshold: `a faster` is T1 under the library scaled by the
                    // margin, which with a margin set may contradict `noise`, and `gap` when
                    // the gap is in the noise.
                    "margin": margin,
                    "within_margin": ratio <= 1.0 + margin,
                    "noise_against_the_margin": against_margin,
                    "library_faster_beyond_the_noise_and_the_margin": against_margin == "b faster",
                    "first_round_margin": first_round_margin,
                    "within_the_first_round_margin": ratio <= 1.0 + first_round_margin,
                    "noise_against_the_first_round_margin": against_first_round,
                    "every_form": c.of("A", op, Some(n)).filter(same).filter_map(|x| Some(json!({ "case": x["id"], "stat": stat(x, metric)?.json() }))).collect::<Vec<_>>(),
                });
                // DEC-128 read with DEC-130: the best form of T1 against the best of the
                // admissible library, every form of it.
                if let Some((hf, hs)) = admissible {
                    row["t1_against_hecs"] = json!({
                        "hecs_best": { "form": hf, "stat": hs.json() },
                        "t1_over_hecs": ts.median / hs.median,
                        "t1_iqr": ts.iqr,
                        "hecs_iqr": hs.iqr,
                        "gap": gap(ts, hs),
                        "margin": margin,
                        "verdict": against_hecs(ts, hs, margin),
                    });
                }
                if let Some(k) = k.filter(|_| op == "A7") {
                    row["scope_threads_per_pass"] = scope_threads(c, n, k, metric);
                }
                rows.push(row);
            }
        }
    }
    // The hot rows against `hecs`: how many each side wins beyond the noise, and which case of
    // the rule that gives; none when no hot row was compared with it (a launch without them).
    let count = |kind: bool, verdict: &str| {
        rows.iter()
            .filter(|r| r["hot"] == kind && r["t1_against_hecs"]["verdict"] == verdict)
            .count()
    };
    let (hecs_wins, t1_wins) = (count(true, HECS_FASTER), count(true, T1_FASTER));
    let compared = rows
        .iter()
        .any(|r| r["hot"] == true && r["t1_against_hecs"].is_object());
    let case_of_the_rule = match (compared, hecs_wins > 0, t1_wins > 0) {
        (false, _, _) => None,
        (true, true, false) => Some(
            "2: hecs faster beyond the noise (and the margin) on at least one hot row, T1 on none: the storage is taken from hecs",
        ),
        (true, true, true) => Some(
            "3: each faster beyond the noise on different hot rows (hecs beyond the noise and the margin): combination first (DEC-130), designed by the architect",
        ),
        (true, false, _) => Some(
            "4: no hot row reads beyond the noise (and the margin) in favour of hecs: our storage stays",
        ),
    };
    // The two verdicts that tell nothing, in the common rule's words.
    let in_the_noise = Gap::InTheNoise.words(T1_FASTER, HECS_FASTER);
    let below_the_clock = Gap::BelowTheClock.words(T1_FASTER, HECS_FASTER);
    json!({
        "rule": format!("capacity first (design §10); then DEC-128 read with DEC-130, without a relative threshold: (1) each hot row (A1, A2, A3, A7) compares the best form of T1 (first round or corrected) with the best form of hecs, the admissible library: ratio of the medians, the two interquartile ranges, and the verdict beyond the noise (DEC-103, the common rule of bench_runner: the gap past {} the larger interquartile range), in it, or below the clock's resolution; (2) hecs faster beyond the noise on at least one hot row, T1 on none: the storage is taken from hecs; (3) each faster on different rows: combination first; (4) none in favour of hecs: our storage stays; (5) the structural rows (A4, A5) published alike, a readable gain of hecs or bevy_ecs handled by combination, never switching the storage alone. Margins (settings of the bench, DEC-130: 0 by default) {} on the hot rows, {} on the structural rows; the margin spares T1 only: hecs faster counts beyond the noise and the margin, T1 faster beyond the noise alone. `library_best` (the best of bevy_ecs and hecs) published beside, for comparison with the first round", times(NOISE_IQRS), percent(margins.hot), percent(margins.structure)),
        "margins": margins.json(),
        "first_round_margins": first.json(),
        "first_round_rule": format!("T1 kept if within {} of the best library on every hot operation (A1, A2, A3, A7; DEC-114); the architect's reading: within {} on the structural changes (A4, A5); read again in `rows[].first_round_margin`, `within_the_first_round_margin`, `noise_against_the_first_round_margin`", percent(first.hot), percent(first.structure)),
        "run_margin_fields": Q_ECS1_RUN_MARGIN_FIELDS,
        "thresholds": Q_ECS1_FIRST_ROUND_THRESHOLDS,
        "hot_rows_against_hecs": {
            "hecs_faster_beyond_the_noise_and_the_margin": hecs_wins,
            "hecs_faster_beyond_the_noise_within_the_margin": count(true, HECS_WITHIN_THE_MARGIN),
            "t1_faster_beyond_the_noise": t1_wins,
            "in_the_noise": count(true, in_the_noise),
            "below_the_clocks_resolution": count(true, below_the_clock),
            "case_of_the_rule": case_of_the_rule,
        },
        "structural_rows_against_hecs": {
            "hecs_faster_beyond_the_noise_and_the_margin": count(false, HECS_FASTER),
            "hecs_faster_beyond_the_noise_within_the_margin": count(false, HECS_WITHIN_THE_MARGIN),
            "t1_faster_beyond_the_noise": count(false, T1_FASTER),
            "in_the_noise": count(false, in_the_noise),
            "below_the_clocks_resolution": count(false, below_the_clock),
        },
        "rows": rows,
        "a7_scaling": a7_scaling(c),
    })
}

/// The library the switch of DEC-114 would take its storage from (DEC-128).
const ADMISSIBLE_LIBRARY: &str = "hecs";

/// The verdicts of T1 against `hecs` (`rows[].t1_against_hecs.verdict`).
const T1_FASTER: &str = "t1 faster beyond the noise";
/// `hecs` faster beyond the noise, and beyond the margin set (none by default).
const HECS_FASTER: &str = "hecs faster beyond the noise and the margin";
/// `hecs` faster beyond the noise, but by less than the margin set (never with no margin).
const HECS_WITHIN_THE_MARGIN: &str = "hecs faster beyond the noise, within the margin";

/// T1 against `hecs` on one row: T1 faster is read from the noise alone; `hecs` faster from
/// the noise, then against `margin` (its median, interquartile range and tick scaled by
/// `1 + margin`), so that the margin only ever spares T1, and `gap` (the noise alone) never
/// contradicts it; otherwise the words of the common rule.
fn against_hecs(t1: Stat, hecs: Stat, margin: f64) -> &'static str {
    let hecs_faster = if gap_between(t1, hecs.scaled(1.0 + margin)) == Gap::SecondLower {
        HECS_FASTER
    } else {
        HECS_WITHIN_THE_MARGIN
    };
    gap_between(t1, hecs).words(T1_FASTER, hecs_faster)
}

/// Whether the gap of two statistics is beyond the noise, in it, or below the clock's
/// resolution (DEC-103, the common rule).
fn gap(a: Stat, b: Stat) -> &'static str {
    gap_between(a, b).words("beyond the noise", "beyond the noise")
}

/// The noise rule on two statistics, told by name: `names[0]` when `a` is faster beyond the
/// noise, `names[1]` when `b` is, `names[2]` when the rule tells nothing (in the noise, or below
/// the clock's resolution).
fn faster_of(a: Stat, b: Stat, names: [&'static str; 3]) -> &'static str {
    match gap_between(a, b) {
        Gap::FirstLower => names[0],
        Gap::SecondLower => names[1],
        Gap::InTheNoise | Gap::BelowTheClock => names[2],
    }
}

/// The ranks of `stats` that no other beats beyond the noise (DEC-130: the option faster
/// beyond the noise is taken, whatever its gain).
fn unbeaten(stats: &[Option<Stat>]) -> Vec<usize> {
    (0..stats.len())
        .filter(|&i| {
            stats[i].is_some_and(|s| {
                !stats
                    .iter()
                    .flatten()
                    .any(|other| gap_between(*other, s) == Gap::FirstLower)
            })
        })
        .collect()
}

/// The text of the thresholds of the first-round rules (DEC-130), with `$except` (a literal)
/// written after the list of their fields: written once, for every question and for Q-ECS1.
macro_rules! first_round_thresholds {
    ($except:literal) => {
        concat!(
            "DEC-130: the fields read against a relative threshold of the first round (`within…`, `…_within_…`, `…first_round_margin…`, `meets_the_rule`, `smallest_fraction_meeting_the_rule`, `reaches_90_percent`, `q_ecs5_smallest_least_batch_at_90_percent_of_the_largest`, `…_at_least_1_3_times_faster…`, `noise_against_1_3_times`, `loops_where_three_columns_are_1_3_times_faster_at_the_largest_size`, `of_them_out_of_the_noise`, `three_columns_on_two_loops_of_three`, `interleaved_faster_by_5_percent`, `within_1_percent`, `…_within_1_5_times`)",
            $except,
            " are published for comparison with the first round only: they decide nothing; the verdict is read from the noise (`dec_130`, `noise`, `gap`)"
        )
    };
}

/// What every question but Q-ECS1 says of the thresholds of its first-round rule (DEC-130).
const FIRST_ROUND_THRESHOLDS: &str = first_round_thresholds!("");

/// What Q-ECS1 says of them: the same, but for its fields that follow the margin of the run.
const Q_ECS1_FIRST_ROUND_THRESHOLDS: &str = first_round_thresholds!(
    ", but for the fields of `run_margin_fields`, which follow the margin of the run,"
);

/// Q-ECS1 alone: its fields read against the margins set for the run, not the first round's.
const Q_ECS1_RUN_MARGIN_FIELDS: &str = "`margin`, `within_margin`, `noise_against_the_margin`, `library_faster_beyond_the_noise_and_the_margin`, `t1_against_hecs.margin`, `t1_against_hecs.verdict`, the counts of that verdict in `hot_rows_against_hecs` and `structural_rows_against_hecs` that read the margin (`hecs_faster_beyond_the_noise_and_the_margin`, `hecs_faster_beyond_the_noise_within_the_margin`) and the `case_of_the_rule` drawn from them follow the margins set for the run (0 by default), not the first round's (its `first_round_margin` fields do): they do not compare with the first round. `library_faster_beyond_the_noise_and_the_margin` and `t1_against_hecs.verdict` read the margin on the library's side only (it spares T1 only); `noise_against_the_margin` alone keeps the sense of a threshold";

/// A7 at `n` on `k` threads, beside T1: what the threads made at each pass cost per pass, made
/// and posed (`scope-empty`), made without the pose (`scope-empty-unposed`), and the pose (their
/// difference), in the row's unit and per pass; and the forms that pay them (the pools pay the
/// pose once, at their start).
fn scope_threads(c: &Cases, n: u64, k: u64, metric: &str) -> Value {
    let witness = |form: &str| {
        c.of("A", "A7", Some(n))
            .find(|x| x["candidate"] == "overhead" && x["form"] == format!("{form}@{k}"))
            .and_then(|x| stat(x, metric))
    };
    let (posed, unposed) = (witness("scope-empty"), witness(UNPOSED_WITNESS));
    let pose = posed.zip(unposed).map(|(p, u)| p.minus(u));
    let per_pass = |s: Option<Stat>| s.map(|s| s.scaled(n as f64).json());
    let paid_by: Vec<&Value> = c
        .of("A", "A7", Some(n))
        .filter(|x| x["candidate"] != "overhead" && x["config"]["threads"] == k)
        .filter(|x| {
            x["thread_classes_by_launch"][0]["when"]
                .as_str()
                .is_some_and(|w| w.starts_with(POSED_AT_EACH_PASS))
        })
        .map(|x| &x["id"])
        .collect();
    json!({
        "threads_made_per_pass": k.saturating_sub(1),
        "paid_by": paid_by,
        "made_and_posed": posed.map(Stat::json),
        "made_unposed": unposed.map(Stat::json),
        "pose": pose.map(Stat::json),
        "per_pass_ns": {
            "made_and_posed": per_pass(posed),
            "made_unposed": per_pass(unposed),
            "pose": per_pass(pose),
        },
    })
}

/// A7, the speedup of each form on k threads over the same form on one, and its efficiency
/// (the speedup over k), at each size: the metric of the demand. The witnesses of overhead
/// (`scope-empty`, `workers-empty`) do no work to speed up: they are left out.
fn a7_scaling(c: &Cases) -> Vec<Value> {
    // The form without its count of threads (`scope@4` → `scope`).
    let base_form = |x: &Value| {
        x["form"]
            .as_str()
            .and_then(|f| f.rsplit_once('@'))
            .map(|(f, _)| f.to_owned())
    };
    let working = |x: &&Value| x["candidate"] != "overhead";
    let mut out = Vec::new();
    for n in c.sizes("A", "A7") {
        let one_thread: Vec<(&Value, String, Stat)> = c
            .of("A", "A7", Some(n))
            .filter(working)
            .filter(|x| x["config"]["threads"] == 1)
            .filter_map(|x| Some((&x["candidate"], base_form(x)?, stat(x, "pass")?)))
            .collect();
        for x in c.of("A", "A7", Some(n)).filter(working) {
            let (Some(form), Some(k), Some(tk)) = (
                base_form(x),
                x["config"]["threads"].as_f64(),
                stat(x, "pass"),
            ) else {
                continue;
            };
            let Some((_, _, t1)) = one_thread
                .iter()
                .find(|(candidate, f, _)| **candidate == x["candidate"] && *f == form)
            else {
                continue;
            };
            let speedup = t1.median / tk.median;
            out.push(json!({
                "n": n,
                "candidate": x["candidate"],
                "form": form,
                "threads": x["config"]["threads"],
                "speedup": speedup,
                "efficiency": speedup / k,
                "one_thread": t1.json(),
                "on_k_threads": tk.json(),
                "noise": noise(tk, *t1),
            }));
        }
    }
    out
}

/// Q-ECS2: the median of each load of B1 at each chunk size, the best form of T1 there (the
/// forms of the first round and the corrected ones, every one published beside), and the
/// smallest fraction whose A1 and A2 are within 5 % of the best while A4 is within 10 % of its
/// best.
fn q_ecs2(c: &Cases, fractions: &[(String, Option<f64>)]) -> Value {
    let mut by_load: Map<String, Value> = Map::new();
    let mut every_form: Map<String, Value> = Map::new();
    for op in ["A1", "A2", "A3", "A4"] {
        // The cases of T1, grouped by chunk size in one walk.
        let mut at_label: BTreeMap<&str, Vec<&Value>> = BTreeMap::new();
        for x in c.of("B1", op, None).filter(|x| x["candidate"] == "t1") {
            if let Some(label) = x["config"]["chunk"].as_str() {
                at_label.entry(label).or_default().push(x);
            }
        }
        let (mut row, mut forms) = (Map::new(), Map::new());
        for (label, cases) in at_label {
            if let Some((form, s)) = best(cases.iter().copied(), "pass") {
                let mut entry = s.json();
                entry["form"] = json!(form);
                row.insert(label.to_owned(), entry);
            }
            let each: Vec<Value> = cases
                .iter()
                .filter_map(|x| Some(json!({ "form": x["form"], "stat": stat(x, "pass")?.json() })))
                .collect();
            forms.insert(label.to_owned(), json!(each));
        }
        by_load.insert(op.to_owned(), Value::Object(row));
        every_form.insert(op.to_owned(), Value::Object(forms));
    }
    let at = |op: &str, label: &str| Stat::from_json(&by_load[op][label]);
    // The fractions with chunks, smallest first (the column without chunks is left out).
    let mut ordered: Vec<(&String, f64)> = fractions
        .iter()
        .filter_map(|(label, fraction)| Some((label, (*fraction)?)))
        .collect();
    ordered.sort_by(|a, b| a.1.total_cmp(&b.1));
    let best_of = |op: &str| {
        ordered
            .iter()
            .filter_map(|(l, _)| at(op, l))
            .min_by(|a, b| a.median.total_cmp(&b.median))
    };
    let (b1, b2, b4) = (best_of("A1"), best_of("A2"), best_of("A4"));
    let rule_of = [
        ("A1", b1, Q_ECS2_TRAVERSAL_FACTOR),
        ("A2", b2, Q_ECS2_TRAVERSAL_FACTOR),
        ("A4", b4, Q_ECS2_CHANGES_FACTOR),
    ];
    let by_fraction: Vec<Value> = ordered
        .iter()
        .map(|(label, fraction)| {
            let mut row = Map::new();
            row.insert("label".into(), json!(label));
            row.insert("fraction".into(), json!(fraction));
            let mut meets = true;
            for (op, best, factor) in rule_of {
                let compared = match (at(op, label), best) {
                    (Some(m), Some(b)) => against(m, b, factor),
                    _ => Value::Null,
                };
                meets &= compared["within"] == true;
                row.insert(format!("{op}_against_its_best"), compared);
            }
            row.insert("meets_the_rule".into(), json!(meets));
            Value::Object(row)
        })
        .collect();
    let chosen = by_fraction
        .iter()
        .find(|row| row["meets_the_rule"] == true)
        .map(|row| json!({ "label": row["label"], "fraction": row["fraction"] }));
    // DEC-130: on each load, the fractions no other beats beyond the noise; and those unbeaten
    // on all four. A load measured at no fraction (B1 not in the launch) has none: null, and so
    // is the set of all four, which cannot be read without it.
    let mut unbeaten_by_load = Map::new();
    let mut on_every_load: Option<BTreeSet<&str>> =
        Some(ordered.iter().map(|(l, _)| l.as_str()).collect());
    for op in ["A1", "A2", "A3", "A4"] {
        let stats: Vec<Option<Stat>> = ordered.iter().map(|(l, _)| at(op, l)).collect();
        if stats.iter().all(Option::is_none) {
            on_every_load = None;
            unbeaten_by_load.insert(op.into(), Value::Null);
            continue;
        }
        let labels: BTreeSet<&str> = unbeaten(&stats)
            .into_iter()
            .map(|i| ordered[i].0.as_str())
            .collect();
        if let Some(kept) = on_every_load.as_mut() {
            kept.retain(|l| labels.contains(l));
        }
        unbeaten_by_load.insert(op.into(), json!(labels));
    }
    json!({
        "by_load": by_load,
        "by_load_every_form_of_t1": every_form,
        "by_fraction": by_fraction,
        "rule": "DEC-130: the fraction no other beats beyond the noise on A1, A2, A3 and A4 (`dec_130.unbeaten_on_every_load`); every fraction in the noise: ½, the written default; one fraction winning the traversal and another A4: a combination sought, otherwise the traversal wins (the architect's reading). At each fraction, the best form of T1 (`by_load[op][label].form`); the column without chunks is shown, not chosen",
        "dec_130": {
            "unbeaten_by_load": unbeaten_by_load,
            "unbeaten_on_every_load": on_every_load,
        },
        "first_round_rule": format!("the smallest fraction whose A1 and A2 are within {} of the best time, if A4 there is not more than {} above the best", percent(Q_ECS2_TRAVERSAL_FACTOR - NO_MARGIN), percent(Q_ECS2_CHANGES_FACTOR - NO_MARGIN)),
        "thresholds": FIRST_ROUND_THRESHOLDS,
        "smallest_fraction_meeting_the_rule": chosen,
    })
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
        let ratio = |a: Option<Stat>, b: Option<Stat>, factor: f64| match (a, b) {
            (Some(a), Some(b)) => against(a, b, factor),
            _ => Value::Null,
        };
        // DEC-130, (1): among the forms that mark, those whose writer + reader no other beats
        // beyond the noise.
        let marking = ["raw-slice", "tracked-slice", "rows", "enabled-runs"];
        let sums: Vec<Option<Stat>> = marking.iter().map(|w| get(w, "writer+reader")).collect();
        let unbeaten_sums: Vec<&str> = unbeaten(&sums).into_iter().map(|i| marking[i]).collect();
        let tracked_vs_raw = match (
            get("tracked-slice", "writer+reader"),
            get("raw-slice", "writer+reader"),
        ) {
            (Some(a), Some(b)) => {
                json!({ "ratio": a.median / b.median, "tracked_iqr": a.iqr, "raw_iqr": b.iqr, "noise": noise(a, b) })
            }
            _ => Value::Null,
        };
        rows.push(json!({
            "fraction_really_changed": f,
            "forms": forms,
            "dec_130": {
                "writer_plus_reader_unbeaten_beyond_the_noise": unbeaten_sums,
                "tracked_against_raw_writer_plus_reader": tracked_vs_raw,
            },
            "tracked_writer_over_raw_writer": ratio(get("tracked-slice", "writer"), get("raw-slice", "writer"), Q_ECS3_WRITER_FACTOR),
            "tracked_sum_over_raw_sum": ratio(get("tracked-slice", "writer+reader"), get("raw-slice", "writer+reader"), NO_MARGIN),
            "rows_writer_over_unmarked_writer": ratio(get("rows", "writer"), get("unmarked", "writer"), Q_ECS3_WRITER_FACTOR),
            "enabled_runs_writer_over_tracked_writer": ratio(get("enabled-runs", "writer"), get("tracked-slice", "writer"), NO_MARGIN),
            "pose_tracked_writer_over_pose_raw_writer": ratio(get("pose-tracked-slice", "writer"), get("pose-raw-slice", "writer"), Q_ECS3_WRITER_FACTOR),
            "tracked_minus_raw_writer_ns_per_row": match (get("tracked-slice", "writer"), get("raw-slice", "writer")) {
                (Some(a), Some(b)) => json!(a.median - b.median),
                _ => Value::Null,
            },
        }));
    }
    json!({
        "rule": "DEC-130: (1) the form whose writer + downstream reader costs the least beyond the noise at 1 % and at 10 % becomes the default (`rows[].dec_130.writer_plus_reader_unbeaten_beyond_the_noise`, among the forms that mark); in the noise, the tracked slice, the written default; (2) not measured again (settled beyond the noise in the first round); (3) published: at 100 %, what the tracked slice costs more than the raw slice",
        "first_round_rule": format!("(1) the tracked slice is the default if its writer costs at most {writer} more than the raw slice, or if writer + reader is smaller than the raw slice's at 1 % and at 10 %; (2) marking by row is the default if row by row costs at most {writer} more than unmarked", writer = percent(Q_ECS3_WRITER_FACTOR - NO_MARGIN)),
        "thresholds": FIRST_ROUND_THRESHOLDS,
        "rows": rows,
    })
}

/// Q-ECS4: A6, the reader of T1 at 0 % (per pass, for the world's entities, against 1 µs per
/// 1 000 000 entities) and, at each other fraction written, against `bevy_ecs` with its
/// summary tick.
fn q_ecs4(c: &Cases) -> Value {
    let mut rows = Vec::new();
    for case in c.of("A", "A6", None) {
        let (Some(s), Some(n)) = (stat(case, "reader"), case["n"].as_f64()) else {
            continue;
        };
        let alone = stat(case, "writer-alone");
        rows.push(json!({
            "case": case["id"],
            "fraction_written": case["config"]["fraction_written"],
            "ns_per_entity": s.json(),
            "ns_per_pass": s.median * n,
            "iqr_ns_per_pass": s.iqr * n,
            "writer_alone_ns_per_pass": alone.map(|a| a.scaled(n).json()),
        }));
    }
    let pick = |candidate: &str, form: &str, f: f64| {
        c.of("A", "A6", None).find(|x| {
            x["candidate"] == candidate
                && x["form"].as_str().is_some_and(|s| s.starts_with(form))
                && x["config"]["fraction_written"].as_f64() == Some(f)
        })
    };
    // At 0 %: the block of the passes (the writer that writes nothing, then the reader), and
    // the same less the writer alone; each against the threshold of the demand at this size.
    let at_zero = pick("t1", "versions", 0.0).and_then(|x| {
        let n = x["n"].as_f64()?;
        // Per pass: the statistic per entity times the world's entities.
        let block = stat(x, "reader")?.scaled(n);
        // 1 µs for 1 000 000 entities, in ns per pass at `n`.
        let threshold = Stat::exact(Q_ECS4_READER_NS * n / Q_ECS4_ENTITIES);
        let reader = stat(x, "writer-alone").map(|a| block.minus(a.scaled(n)));
        Some(json!({
            "n": n,
            "threshold_ns_per_pass": threshold.median,
            "block_ns_per_pass": block.json(),
            "block_under_the_threshold": block.median < threshold.median,
            "block_noise": noise(block, threshold),
            "reader_net_of_the_writer_ns_per_pass": reader.map(Stat::json),
            "reader_net_under_the_threshold": reader.map(|r| r.median < threshold.median),
            "reader_net_noise": reader.map(|r| noise(r, threshold)),
        }))
    });
    let mut written: Vec<f64> = c
        .of("A", "A6", None)
        .filter_map(|x| x["config"]["fraction_written"].as_f64())
        .filter(|&f| f > 0.0)
        .collect();
    written.sort_by(f64::total_cmp);
    written.dedup();
    let against_bevy: Vec<Value> = written
        .iter()
        .filter_map(|&f| {
            let t1 = stat(pick("t1", "versions", f)?, "reader")?;
            let bevy = stat(pick("bevy_ecs", "summary-tick", f)?, "reader")?;
            Some(json!({ "fraction_written": f, "t1_against_bevy_summary_tick": against(t1, bevy, NO_MARGIN) }))
        })
        .collect();
    json!({
        "rule": format!("at 0 % of rows changed, the reader of T1 costs less than {} µs for {} entities (the threshold scaled to the size measured; an absolute budget, kept by DEC-130); at 1 %, at least as fast as bevy_ecs with its summary tick, without a margin; if that summary wins beyond the noise, its idea is taken into our marks (DEC-130)", shown(Q_ECS4_READER_NS / NS_PER_MICROSECOND), spaced(Q_ECS4_ENTITIES)),
        "at_0_percent": at_zero,
        "at_each_fraction_written": against_bevy,
        "rows": rows,
    })
}

/// Q-ECS5 and Q-ECS6: E, efficiency of each spread and least batch at each chunk size, over two
/// baselines: the same scheduler on one worker, contiguous, at the same least batch, and T1 on
/// one thread without cells. Q-ECS5 reads one reference for every least batch: the one worker
/// at the largest. The probes have a time, no efficiency.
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
    // The threads of the scheduler: the most among its cases.
    let k = c
        .of("E", "A1", None)
        .filter(|x| x["candidate"] == "t1b")
        .filter_map(|x| x["config"]["threads"].as_u64())
        .max()
        .unwrap_or(1);
    for label in labels {
        let base = c
            .of("E", "A1", None)
            .find(|x| {
                x["candidate"] == "t1"
                    && x["config"]["chunk"].as_str() == Some(&format!("1-thread@{label}"))
            })
            .and_then(|x| stat(x, "pass"));
        let Some(base) = base else { continue };
        // The scheduler's case of `spread` and `probe` at `threads` and least batch `m`.
        let scheduler = |spread: &str, probe: &str, threads: u64, m: u64| {
            c.of("E", "A1", None)
                .find(|x| {
                    x["candidate"] == "t1b"
                        && x["config"]["chunk"] == label.as_str()
                        && x["config"]["spread"] == spread
                        && x["config"]["probe"] == probe
                        && x["config"]["threads"] == threads
                        && x["config"]["least_chunks_per_batch"] == m
                })
                .and_then(|x| stat(x, "pass"))
        };
        let mut batches: Vec<u64> = c
            .of("E", "A1", None)
            .filter(|x| x["candidate"] == "t1b" && x["config"]["chunk"] == label.as_str())
            .filter_map(|x| x["config"]["least_chunks_per_batch"].as_u64())
            .collect();
        batches.sort_unstable();
        batches.dedup();
        // The same scheduler on one worker, contiguous, at least batch `m`, for every form
        // (at k = 1, the contiguous case on k workers is that case).
        let one_worker = |m: u64| scheduler("contiguous", "loop", 1, m);
        let kf = k as f64;
        let mut spreads = Map::new();
        for (name, spread, probe) in [
            ("contiguous", "contiguous", "loop"),
            ("interleaved", "interleaved", "loop"),
            ("contiguous-borrows-only", "contiguous", "borrows-only"),
            ("contiguous-claims-only", "contiguous", "claims-only"),
        ] {
            // A probe leaves the loop out: over the whole loop, an efficiency would mean
            // nothing; its time alone is read (Q-ECS10).
            let whole_loop = probe == "loop";
            let list: Vec<Value> = batches
                .iter()
                .filter_map(|&m| {
                    let s = scheduler(spread, probe, k, m)?;
                    let one = if whole_loop { one_worker(m) } else { None };
                    Some(json!({
                        "least_chunks_per_batch": m,
                        "stat": s.json(),
                        "one_worker": one.map(Stat::json),
                        "efficiency": one.map(|o| o.median / s.median / kf),
                        "efficiency_over_t1_one_thread": whole_loop.then(|| base.median / s.median / kf),
                    }))
                })
                .collect();
            spreads.insert(name.into(), json!(list));
        }
        let contiguous: Vec<(u64, Stat)> = batches
            .iter()
            .filter_map(|&m| Some((m, scheduler("contiguous", "loop", k, m)?)))
            .collect();
        // Q-ECS5: one reference for every least batch, the same scheduler on one worker at
        // the largest: the efficiency of `m` is one(top) ÷ (k × t(m)), and it reaches 90 % of
        // that of the largest when t(m) ≤ t(top) ÷ 0.9. A reference per `m` would cancel the
        // cost of small batches, paid on one worker as on k, out of the ratio; that value is
        // published beside, without a verdict.
        let q5_rows: Vec<Value> = contiguous
            .last()
            .map(|&(top_m, top)| {
                let top_one = one_worker(top_m);
                contiguous
                    .iter()
                    .map(|&(m, s)| {
                        let each_over_its_own = one_worker(m)
                            .zip(top_one)
                            .map(|(one, top_one)| {
                                (one.median / s.median) / (top_one.median / top.median)
                            });
                        json!({
                            "least_chunks_per_batch": m,
                            "efficiency": top_one.map(|o| o.median / s.median / kf),
                            "efficiency_over_the_largest": top.median / s.median,
                            "reaches_90_percent": against(s, top, 1.0 / Q_ECS5_SHARE_OF_THE_LARGEST),
                            "efficiency_over_the_largest_each_over_its_own_one_worker": each_over_its_own,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let q5 = q5_rows
            .iter()
            .find(|v| v["reaches_90_percent"]["within"] == true)
            .map(|v| v["least_chunks_per_batch"].clone());
        // DEC-130: the smallest least batch no other beats beyond the noise (in the noise
        // everywhere: the smallest, 1 by default).
        let times: Vec<Option<Stat>> = contiguous.iter().map(|&(_, s)| Some(s)).collect();
        let q5_unbeaten: Vec<u64> = unbeaten(&times)
            .into_iter()
            .map(|i| contiguous[i].0)
            .collect();
        let q6: Vec<Value> = contiguous
            .iter()
            .filter_map(|&(m, cv)| {
                let iv = scheduler("interleaved", "loop", k, m)?;
                Some(json!({
                    "least_chunks_per_batch": m,
                    "interleaved_over_contiguous": iv.median / cv.median,
                    "interleaved_iqr": iv.iqr,
                    "contiguous_iqr": cv.iqr,
                    "noise": noise(iv, cv),
                    "interleaved_faster_beyond_the_noise": noise(iv, cv) == "a faster",
                    "interleaved_faster_by_5_percent": against(iv, cv, Q_ECS6_INTERLEAVED_FACTOR),
                }))
            })
            .collect();
        let q10: Vec<Value> = contiguous
            .iter()
            .filter_map(|&(m, whole)| {
                let borrows = scheduler("contiguous", "borrows-only", k, m)?;
                let claims = scheduler("contiguous", "claims-only", k, m)?;
                let (net, loop_net) = (borrows.minus(claims), whole.minus(claims));
                Some(json!({
                    "least_chunks_per_batch": m,
                    "borrows_net_of_claims_over_loop_net_of_claims": net.median / loop_net.median,
                    "borrows_only_over_loop": borrows.median / whole.median,
                    "borrows_iqr": borrows.iqr,
                    "claims_iqr": claims.iqr,
                    "borrows_against_claims_noise": noise(borrows, claims),
                    "cost_of_the_borrows_beyond_the_noise": noise(borrows, claims) == "b faster",
                    "within_1_percent": against(net, loop_net, Q_ECS10_BORROWS_SHARE),
                }))
            })
            .collect();
        by_chunk.push(json!({
            "chunk": label,
            "threads": k,
            "t1_one_thread": base.json(),
            "spreads": spreads,
            "q_ecs5_by_least_batch": q5_rows,
            "q_ecs5_smallest_least_batch_at_90_percent_of_the_largest": q5,
            "q_ecs5_dec_130_unbeaten_beyond_the_noise": q5_unbeaten,
            "q_ecs5_dec_130_smallest_unbeaten": q5_unbeaten.first(),
            "q_ecs6_by_least_batch": q6,
            "q_ecs10_borrows": q10,
        }));
    }
    json!({
        "rule_q_ecs5_dec_130": "information for ordonnanceur.md, DEC-130: the smallest least batch no other beats beyond the noise, at each chunk size, on the time on k workers (`q_ecs5_dec_130_smallest_unbeaten`); every batch in the noise: 1, the default of ordonnanceur.md",
        "rule_q_ecs6_dec_130": "information for ordonnanceur.md, DEC-130: interleaving taken if it is faster beyond the noise, whatever its gain (`interleaved_faster_beyond_the_noise`)",
        "rule_q_ecs10_dec_130": "the borrows of the form B cost something readable when the probe with the borrows is slower than the probe of the claims alone beyond the noise (`q_ecs10_borrows[].cost_of_the_borrows_beyond_the_noise`)",
        "thresholds": FIRST_ROUND_THRESHOLDS,
        "rule_q_ecs5": format!("first round, for comparison: the smallest least batch that reaches {} of the efficiency of the largest, at each chunk size (contiguous ranges, the scheduler's split); one reference for every least batch, the same scheduler on one worker at the largest least batch (its dispatch and borrows paid as on k), so that m reaches it when its time on k workers is at most that of the largest divided by {}; the efficiency of each m over the one worker at its own m published beside, without a verdict (the cost of small batches, paid on both sides, cancels out of it); over T1 on one thread without cells also published", percent(Q_ECS5_SHARE_OF_THE_LARGEST), shown(Q_ECS5_SHARE_OF_THE_LARGEST)),
        "rule_q_ecs6": format!("first round, for comparison: contiguous ranges unless interleaving is faster by {} out of the noise", percent(NO_MARGIN - Q_ECS6_INTERLEAVED_FACTOR)),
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
                    "three_columns_at_least_1_3_times_faster": o.median >= Q_ECS7_THREE_COLUMNS_SPEEDUP * t.median,
                    "one_column_iqr": o.iqr,
                    "three_columns_iqr": t.iqr,
                    "noise": noise(o, t),
                    "gap": gap(o, t),
                    "winner_beyond_the_noise": faster_of(o, t, ["one column", "three columns", "none"]),
                    "noise_against_1_3_times": noise(t, o.scaled(1.0 / Q_ECS7_THREE_COLUMNS_SPEEDUP)),
                    "f64_one_column_over_f32": single.map(|s| o.median / s.median),
                }));
            }
        }
    }
    // The rule reads the largest size (1 048 576 by default): how many of the three loops
    // the three columns win there by 1.3 times, and how many of them out of the noise.
    let largest = rows.iter().filter_map(|r| r["n"].as_u64()).max();
    let at_largest = |out_of_noise: bool| {
        rows.iter()
            .filter(|r| r["n"].as_u64() == largest)
            .filter(|r| r["three_columns_at_least_1_3_times_faster"] == true)
            .filter(|r| !out_of_noise || r["noise_against_1_3_times"] == "a faster")
            .count()
    };
    let (wins, wins_out_of_noise) = (at_largest(false), at_largest(true));
    let winners = |who: &str| {
        rows.iter()
            .filter(|r| r["winner_beyond_the_noise"] == who)
            .map(|r| json!({ "op": r["op"], "n": r["n"] }))
            .collect::<Vec<_>>()
    };
    json!({
        "rule": "DEC-130: three columns if they win beyond the noise; if each arrangement wins a different loop, the derivation offers both (a combination), with a measured default; all in the noise: one column ([f64; 3] per row). Every loop at every size, each with its ratio, its two interquartile ranges and its verdict (`winner_beyond_the_noise`); the cost of f64 over f32 published without threshold",
        "dec_130": {
            "three_columns_win_beyond_the_noise": winners("three columns"),
            "one_column_wins_beyond_the_noise": winners("one column"),
        },
        "first_round_rule": format!("one column unless three columns are at least {} faster on two of the three loops at 1 048 576", times(Q_ECS7_THREE_COLUMNS_SPEEDUP)),
        "thresholds": FIRST_ROUND_THRESHOLDS,
        "largest_size": largest,
        "loops_where_three_columns_are_1_3_times_faster_at_the_largest_size": wins,
        "of_them_out_of_the_noise": wins_out_of_noise,
        "three_columns_on_two_loops_of_three": wins >= 2,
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

/// The form of T1 that T1-B is compared with in Q-ECS10: the raw slices with one allocation per
/// chunk, the arrangement of T1-B (the forms arranged by segments are not T1-B's).
const Q_ECS10_T1_FORM: &str = "slices-raw";

/// Q-ECS10: what the borrows of T1-B cost against T1, in A1 (one thread), A7, and B1.
fn q_ecs10(c: &Cases) -> Value {
    let mut a1 = Vec::new();
    for n in c.sizes("A", "A1") {
        let t1 = c
            .of("A", "A1", Some(n))
            .find(|x| x["candidate"] == "t1" && x["form"] == Q_ECS10_T1_FORM)
            .and_then(|x| stat(x, "pass"));
        let t1b = c
            .of("A", "A1", Some(n))
            .find(|x| x["candidate"] == "t1b")
            .and_then(|x| stat(x, "pass"));
        if let (Some(a), Some(b)) = (t1, t1b) {
            a1.push(json!({ "n": n, "t1b_over_t1": b.median / a.median, "noise": noise(b, a), "within_1_percent": against(b, a, 1.0 + Q_ECS10_BORROWS_SHARE) }));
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
        // The pass of `candidate` at the same size and threads, in the form that starts so.
        let alongside = |candidate: &str, form: &str| {
            c.of("A", "A7", x["n"].as_u64())
                .find(|y| {
                    y["candidate"] == candidate
                        && y["config"]["threads"] == *k
                        && y["form"].as_str().is_some_and(|f| f.starts_with(form))
                })
                .and_then(|y| stat(y, "pass"))
        };
        let (Some(l), Some(b)) = (stat(x, "pass"), alongside("t1b", "workers-borrows-only")) else {
            continue;
        };
        let e = alongside("overhead", "workers-empty").unwrap_or(Stat::exact(0.0));
        let (net, loop_net) = (b.minus(e), l.minus(e));
        a7.push(json!({
            "n": x["n"], "threads": k,
            "borrows_over_loop": net.median / loop_net.median,
            "borrows_against_dispatch_noise": noise(b, e),
            "cost_of_the_borrows_beyond_the_noise": noise(b, e) == "b faster",
            "within_1_percent": against(net, loop_net, Q_ECS10_BORROWS_SHARE),
            "loop": l.json(), "borrows_only": b.json(), "dispatch_only": e.json(),
        }));
    }
    let mut b1 = Vec::new();
    for x in c.of("B1", "A1", None).filter(|x| x["candidate"] == "t1b") {
        let label = &x["config"]["chunk"];
        // T1 in the same arrangement as T1-B: one allocation per chunk.
        let same_arrangement = label.as_str().map(|l| format!("{Q_ECS10_T1_FORM}@{l}"));
        let t1 = c
            .of("B1", "A1", None)
            .find(|y| {
                y["candidate"] == "t1"
                    && y["config"]["chunk"] == *label
                    && y["form"].as_str() == same_arrangement.as_deref()
            })
            .and_then(|y| stat(y, "pass"));
        if let (Some(a), Some(b)) = (t1, stat(x, "pass")) {
            b1.push(json!({ "chunk": label, "t1b_over_t1": b.median / a.median, "noise": noise(b, a), "within_1_percent": against(b, a, 1.0 + Q_ECS10_BORROWS_SHARE) }));
        }
    }
    json!({
        "rule": "DEC-130: the form B stays if its cost is not readable beyond the noise (T1-B against T1, `noise` of `a1_one_thread` and `b1`, \"a faster\" meaning T1-B faster; the borrows net of the dispatch in A7, `cost_of_the_borrows_beyond_the_noise`; net of the scheduling in E, Q-ECS5-and-6.by_chunk[].q_ecs10_borrows), at the retained chunk size; as soon as it is, the store is taken at the node, once per run, by amendment; the gap published",
        "first_round_rule": format!("the form B stays if it costs at most {} of the loop's time", percent(Q_ECS10_BORROWS_SHARE)),
        "thresholds": FIRST_ROUND_THRESHOLDS,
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
                let at_chunk = |cases: &[&Value]| {
                    cases
                        .iter()
                        .find(|b| b["config"]["threads"] == 1 && b["config"]["chunk"] == *chunk)
                        .and_then(|b| stat(b, "pass"))
                };
                let (lv, sv) = (at_chunk(&levels), at_chunk(&simple));
                Some(json!({
                    "chunk": chunk,
                    "levels_over_sequential": lv.map(|b| b.median / sa.median),
                    "simple_over_sequential": sv.map(|b| b.median / sa.median),
                    "levels_within_1_5_times": lv.map(|b| against(b, sa, Q_ECS11_PAIRWISE_FACTOR)),
                    "simple_within_1_5_times": sv.map(|b| against(b, sa, Q_ECS11_PAIRWISE_FACTOR)),
                }))
            })
            .collect();
        let errors: Vec<Value> = c
            .of("F", "F", Some(n))
            .map(|x| json!({ "case": x["id"], "relative_error": x["facts"]["relative_error"], "result_bits": x["facts"]["result_bits"] }))
            .collect();
        let (pairwise_bits, sequential_bits) = (bits(&pairwise_all), bits(&seq));
        // (a): the gap between its results at the chunk sizes, and that gap over the exact sum.
        let results: Vec<f64> = seq
            .iter()
            .flat_map(|x| x["facts_by_launch"].as_array().into_iter().flatten())
            .filter_map(|f| f["result"].as_f64())
            .collect();
        let exact = seq.iter().find_map(|x| x["facts"]["exact"].as_f64());
        let spread = results.iter().copied().fold(f64::NEG_INFINITY, f64::max)
            - results.iter().copied().fold(f64::INFINITY, f64::min);
        let gap = (!results.is_empty()).then_some(spread);
        rows.push(json!({
            "n": n,
            "pairwise_identical_in_every_configuration": pairwise_bits.len() == 1,
            "pairwise_results_bits": pairwise_bits,
            "sequential_differs_between_chunk_sizes": sequential_bits.len() > 1,
            "sequential_results_bits": sequential_bits,
            "sequential_gap_between_chunk_sizes": gap,
            "sequential_gap_over_the_exact_sum": gap.zip(exact).map(|(g, e)| (g / e).abs()),
            "one_thread": { "a": one_thread(&seq), "b_levels": one_thread(&levels), "b_simple": one_thread(&simple) },
            "b_over_a_one_thread": ratio_b_over_a,
            "errors": errors,
        }));
    }
    json!({
        "rule": format!("(b) identical bit for bit in the four configurations (otherwise a defect of design, reviewed before the gate); (b) stays the form of ReduceInOrder if it costs at most {} (a) per row on one thread (first round; with DEC-130, the faster beyond the noise is taken: not measured again, (b) was already faster beyond the noise); the relative errors of (a) and (b) published", times(Q_ECS11_PAIRWISE_FACTOR)),
        "thresholds": FIRST_ROUND_THRESHOLDS,
        "rows": rows,
    })
}

/// A7: the class of service each form's threads posed and read back, over every launch, and
/// the calling thread of each launch of A7 (`runs`); whether every thread read the class asked
/// (`null` when no case of A7 ran). The witness that poses nothing on purpose is left out.
pub fn thread_classes(cases: &[Value], runs: &[Value]) -> Value {
    let read_only = |read: &Value, asked: &Value| {
        read.as_object()
            .is_some_and(|r| r.keys().all(|k| Some(k.as_str()) == asked.as_str()))
    };
    let mut every = true;
    let mut by_case = Vec::new();
    for case in Cases(cases).of("A", "A7", None).filter(|x| {
        x["form"]
            .as_str()
            .is_none_or(|f| !f.starts_with(UNPOSED_WITNESS))
    }) {
        let launches: Vec<&Value> = case["thread_classes_by_launch"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|l| !l.is_null())
            .collect();
        let Some(first) = launches.first() else {
            every = false;
            by_case.push(json!({ "case": case["id"], "read": "nothing: the case posed no class" }));
            continue;
        };
        let mut read: Map<String, Value> = Map::new();
        let (mut failed, mut degraded) = (0, 0);
        for launch in &launches {
            for (class, n) in launch["read"].as_object().into_iter().flatten() {
                let before = read.get(class).and_then(Value::as_u64).unwrap_or(0);
                read.insert(class.clone(), json!(before + n.as_u64().unwrap_or(0)));
            }
            failed += launch["pose_failed"].as_u64().unwrap_or(0);
            degraded += launch["pose_degraded"].as_u64().unwrap_or(0);
        }
        let read = Value::Object(read);
        let all = read_only(&read, &first["asked"]) && failed == 0;
        every &= all;
        by_case.push(json!({
            "case": case["id"], "asked": first["asked"], "posed_by": first["posed_by"], "when": first["when"],
            "read": read, "pose_failed": failed, "pose_degraded": degraded,
            "every_thread_read_the_class_asked": all,
        }));
    }
    let calling: Vec<Value> = runs
        .iter()
        .filter(|r| r["calling_thread_class"]["asked"].is_string())
        .map(|r| {
            let c = &r["calling_thread_class"];
            let all = read_only(&c["read"], &c["asked"]) && c["pose_failed"] == 0;
            every &= all;
            json!({ "launch": r["launch"], "class": c, "read_the_class_asked": all })
        })
        .collect();
    json!({
        "rule": "the demand: A7 in the class of service « interactive for the user » if the frame allows it in safe Rust on our side; every thread that computes poses it at its start and reads it back",
        "every_a7_thread_read_the_class_asked": (!by_case.is_empty()).then_some(every),
        "calling_thread_by_launch": calling,
        "by_case": by_case,
    })
}

/// The forms that must allocate nothing in steady state (the corrected forms of T1 in A4 and
/// A5, second round): each with its count, and whether every one held (`null` when none was
/// counted).
pub fn allocations_expected(cases: &Value) -> Value {
    let rows: Vec<Value> = cases
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| !c["allocations_as_expected"].is_null())
        .map(|c| {
            json!({
                "case": c["id"],
                "expected_per_pass": c["config"]["allocations_expected_per_pass"],
                "allocations_per_pass": c["allocations"]["allocations_per_pass"],
                "reallocations_per_pass": c["allocations"]["reallocations_per_pass"],
                "held": c["allocations_as_expected"],
            })
        })
        .collect();
    json!({
        "rule": "the second round (DEC-128): the corrected forms of T1 in A4 and A5 allocate and reallocate nothing per pass in steady state, after the warm-up passes; published, the measure goes on either way",
        "every_one_held": (!rows.is_empty()).then(|| rows.iter().all(|r| r["held"] == true)),
        "cases": rows,
    })
}

/// Every question's table.
pub fn questions(
    cases: &[Value],
    fractions: &[(String, Option<f64>)],
    memory: &[Value],
    derive: &Value,
    margins: Q1Margins,
) -> Value {
    let c = Cases(cases);
    json!({
        "Q-ECS1": q_ecs1(&c, margins),
        "Q-ECS2": q_ecs2(&c, fractions),
        "Q-ECS3": q_ecs3(&c),
        "Q-ECS4": q_ecs4(&c),
        "Q-ECS5-and-6": q_ecs5_6(&c),
        "Q-ECS7": q_ecs7(&c),
        "Q-ECS8": {
            "rule": "information: the time per type of the serde derivation (a) becomes the budget of our derivation, checked after its implementation by bench/macros-expansion; the number of versions of syn published. The bench gives the time per type over the witness of the cold build (mostly the dependencies compiled once) and of the incremental build (incremental_seconds_per_type_over_none: what grows with each type, the figure the budget reads); the architect makes the final choice",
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
    fn every_thread_of_a7_must_read_the_class_asked() {
        let classes = |read: Value| json!({ "asked": "interactive", "posed_by": "p", "when": "w", "read": read, "pose_failed": 0, "pose_degraded": 0 });
        let mut cases = vec![case(
            "a",
            "A",
            "A7",
            10,
            "t1",
            "scope@2",
            json!({ "threads": 2 }),
            1.0,
        )];
        cases[0]["thread_classes_by_launch"] = json!([
            classes(json!({ "interactive": 3 })),
            classes(json!({ "interactive": 2 }))
        ]);
        let runs = vec![
            json!({ "launch": "a7", "calling_thread_class": classes(json!({ "interactive": 1 })) }),
            json!({ "launch": "main", "calling_thread_class": { "posed": "nothing", "read": "default" } }),
        ];
        let t = thread_classes(&cases, &runs);
        assert_eq!(t["every_a7_thread_read_the_class_asked"], true, "{t}");
        assert_eq!(t["by_case"][0]["read"]["interactive"], 5);
        assert_eq!(
            t["calling_thread_by_launch"].as_array().map(Vec::len),
            Some(1)
        );
        cases[0]["thread_classes_by_launch"][1] =
            classes(json!({ "interactive": 1, "default": 1 }));
        assert_eq!(
            thread_classes(&cases, &runs)["every_a7_thread_read_the_class_asked"],
            false
        );
        assert_eq!(
            thread_classes(&[], &runs)["every_a7_thread_read_the_class_asked"],
            Value::Null
        );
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
    fn the_noise_rule_is_the_common_one_with_the_tick_of_the_samples() {
        let at = |median: f64, iqr: f64, tick: Option<f64>| Stat { median, iqr, tick };
        assert_eq!(
            noise(at(10.0, 1.0, None), at(12.0, 0.5, None)),
            "in the noise"
        );
        assert_eq!(noise(at(10.0, 1.0, None), at(12.5, 0.5, None)), "a faster");
        assert_eq!(noise(at(12.5, 0.5, None), at(10.0, 1.0, None)), "b faster");
        // Neither moving, one tick apart: below the clock, the larger tick of the two read; two
        // ticks apart, the gap is read; without a tick, the clock's case is left out.
        let tick = Some(0.5);
        assert_eq!(
            noise(at(10.0, 0.0, tick), at(10.5, 0.0, None)),
            "below the clock's resolution"
        );
        assert_eq!(
            gap(at(10.0, 0.0, None), at(10.5, 0.0, tick)),
            "below the clock's resolution"
        );
        assert_eq!(noise(at(10.0, 0.0, tick), at(11.0, 0.0, tick)), "a faster");
        assert_eq!(noise(at(10.0, 0.0, None), at(10.5, 0.0, None)), "a faster");
        // A threshold made of a statistic scales its tick; one known exactly has none.
        assert_eq!(at(1.0, 0.0, tick).scaled(4.0).tick, Some(2.0));
        assert_eq!(
            at(1.0, 0.0, tick).minus(at(0.5, 0.0, Some(1.0))).tick,
            Some(1.0)
        );
        assert_eq!(Stat::exact(1.0).tick, None);
        // Against `hecs`, below the clock is said in the rule's words.
        assert_eq!(
            against_hecs(at(10.0, 0.0, tick), at(10.5, 0.0, tick), 0.0),
            "below the clock's resolution"
        );
    }

    #[test]
    fn a_tick_is_the_step_over_the_passes_and_the_units_of_the_coarsest_sample() {
        let launch = |m: f64, passes: u64| {
            let mut c = case("x", "A", "A1", 10, "t1", "f", json!({}), m);
            c["passes_per_sample"] = json!(passes);
            c["metrics"][0]["units_per_pass"] = json!(10);
            json!({ "cases": [c] })
        };
        let mut merged = Vec::new();
        assert!(merge(&mut merged, &launch(1.0, 4)).is_ok());
        assert!(merge(&mut merged, &launch(1.0, 2)).is_ok());
        summarise(&mut merged, Some(40.0));
        let tick = merged[0]["metrics"][0]["ns_per_unit"]["clock_tick_ns"].as_f64();
        // 40 ns over 2 passes (the fewest) of 10 units.
        assert_eq!(tick, Some(2.0));
        assert_eq!(stat(&merged[0], "pass").and_then(|s| s.tick), Some(2.0));
        // Without the step, or without the units of a pass, no tick.
        summarise(&mut merged, None);
        assert_eq!(
            merged[0]["metrics"][0]["ns_per_unit"]["clock_tick_ns"],
            Value::Null
        );
        let mut unknown = vec![case("y", "A", "A1", 10, "t1", "f", json!({}), 1.0)];
        summarise(&mut unknown, Some(40.0));
        assert_eq!(
            unknown[0]["metrics"][0]["ns_per_unit"]["clock_tick_ns"],
            Value::Null
        );
    }

    #[test]
    fn launches_merge_and_refuse_a_failed_check() {
        let launch =
            |m: f64| json!({ "cases": [case("x", "A", "A1", 10, "t1", "f", json!({}), m)] });
        let mut merged = Vec::new();
        assert!(merge(&mut merged, &launch(1.0)).is_ok());
        assert!(merge(&mut merged, &launch(2.0)).is_ok());
        summarise(&mut merged, None);
        assert_eq!(merged[0]["metrics"][0]["ns_per_unit"]["samples"], 6);
        assert_eq!(merged[0]["metrics"][0]["ns_per_unit"]["median"], 1.5);
        assert_eq!(merged[0]["passes_per_sample"], json!([3, 3]));
        let mut bad = launch(1.0);
        bad["cases"][0]["check_failed"] = json!("wrong");
        assert!(merge(&mut merged, &bad).is_err());
        // What passed is merged before the refusal; an id twice in one launch is refused.
        let mut mixed = json!({ "cases": [
            case("y", "A", "A1", 10, "t1", "f", json!({}), 1.0),
            case("z", "A", "A1", 10, "t1", "f", json!({}), 1.0),
        ] });
        mixed["cases"][1]["check_failed"] = json!("wrong");
        assert!(merge(&mut merged, &mixed).is_err());
        assert!(merged.iter().any(|m| m["id"] == "y"));
        assert!(!merged.iter().any(|m| m["id"] == "z"));
        let twice = json!({ "cases": [
            case("w", "A", "A1", 10, "t1", "f", json!({}), 1.0),
            case("w", "A", "A1", 10, "t1", "f", json!({}), 1.0),
        ] });
        assert!(merge(&mut merged, &twice).is_err());
    }

    #[test]
    fn a_threshold_reads_the_noise_of_what_it_is_made_of() {
        let (a, b) = (
            Stat {
                median: 10.5,
                iqr: 0.1,
                tick: None,
            },
            Stat {
                median: 10.0,
                iqr: 0.1,
                tick: None,
            },
        );
        let within = against(a, b, 1.10);
        assert_eq!(within["within"], true);
        assert_eq!(within["noise"], "a faster");
        assert_eq!(against(a, b, 1.05)["noise"], "in the noise");
        assert_eq!(
            against(
                Stat {
                    median: 12.0,
                    iqr: 0.1,
                    tick: None,
                },
                b,
                1.10
            )["noise"],
            "b faster"
        );
        assert_eq!(a.minus(b).median, 0.5);
        assert_eq!(
            a.minus(Stat {
                median: 1.0,
                iqr: 3.0,
                tick: None,
            })
            .iqr,
            3.0
        );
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
        summarise(&mut cases, None);
        // DEC-130: no margin by default, a gain beyond the noise counts however small.
        let none = Q1Margins {
            hot: 0.0,
            structure: 0.0,
        };
        let q = q_ecs1(&Cases(&cases), none);
        let row = &q["rows"][0];
        assert_eq!(row["t1_best"]["form"], "t1/slices-raw");
        assert_eq!(row["library_best"]["form"], "hecs/rows");
        assert_eq!(row["gap"], "beyond the noise");
        assert_eq!(row["t1_iqr"], 0.0);
        assert_eq!(row["within_margin"], false);
        assert_eq!(row["library_faster_beyond_the_noise_and_the_margin"], true);
        // A margin given by its setting is read.
        let tenth = Q1Margins {
            hot: 0.1,
            structure: 0.25,
        };
        let q_tenth = q_ecs1(&Cases(&cases), tenth);
        let row = &q_tenth["rows"][0];
        assert_eq!(row["within_margin"], true);
        assert_eq!(row["library_faster_beyond_the_noise_and_the_margin"], false);
        // The margin only spares T1: slower by 5 %, beyond the noise, it is not said faster,
        // and `gap` (the noise alone) agrees with the verdict.
        assert_eq!(
            row["t1_against_hecs"]["verdict"],
            "hecs faster beyond the noise, within the margin"
        );
        assert_eq!(row["t1_against_hecs"]["gap"], "beyond the noise");
        let hot = &q_tenth["hot_rows_against_hecs"];
        assert_eq!(hot["t1_faster_beyond_the_noise"], 0);
        assert_eq!(hot["hecs_faster_beyond_the_noise_and_the_margin"], 0);
        assert_eq!(hot["hecs_faster_beyond_the_noise_within_the_margin"], 1);
        assert!(
            hot["case_of_the_rule"]
                .as_str()
                .is_some_and(|s| s.starts_with('4'))
        );
        // The first round's margins are read whatever the margins set.
        for q in [&q, &q_tenth] {
            let row = &q["rows"][0];
            assert_eq!(row["first_round_margin"], 0.1);
            assert_eq!(row["within_the_first_round_margin"], true);
        }
        // Against hecs, the admissible library: hecs faster on the only hot row, T1 on none.
        let row = &q["rows"][0];
        assert_eq!(
            row["t1_against_hecs"]["verdict"],
            "hecs faster beyond the noise and the margin"
        );
        let hot = &q["hot_rows_against_hecs"];
        assert_eq!(hot["hecs_faster_beyond_the_noise_and_the_margin"], 1);
        assert!(
            hot["case_of_the_rule"]
                .as_str()
                .is_some_and(|s| s.starts_with('2'))
        );
        // A faster form of T1 on another row: each wins a row, combination first.
        cases.push(case("6", "A", "A2", 10, "t1", "slices-raw", json!({}), 0.5));
        cases.push(case("7", "A", "A2", 10, "hecs", "rows", json!({}), 1.0));
        summarise(&mut cases, None);
        let q = q_ecs1(&Cases(&cases), none);
        assert!(
            q["hot_rows_against_hecs"]["case_of_the_rule"]
                .as_str()
                .is_some_and(|s| s.starts_with('3'))
        );
        // T1 faster with a margin set: still faster (the margin never plays on its side).
        assert_eq!(
            q_ecs1(&Cases(&cases), tenth)["rows"][1]["t1_against_hecs"]["verdict"],
            "t1 faster beyond the noise"
        );
        // No hot row compared with hecs (a launch of B2 alone, say): no case of the rule.
        let mut structure_only = vec![
            case("8", "A", "A4", 10, "t1", "deferred", json!({}), 1.0),
            case("9", "A", "A4", 10, "hecs", "insert-remove", json!({}), 2.0),
        ];
        summarise(&mut structure_only, None);
        let q = q_ecs1(&Cases(&structure_only), none);
        assert_eq!(q["hot_rows_against_hecs"]["case_of_the_rule"], Value::Null);
        assert_eq!(
            q["structural_rows_against_hecs"]["t1_faster_beyond_the_noise"],
            1
        );
        assert_eq!(
            q_ecs1(&Cases(&[]), none)["hot_rows_against_hecs"]["case_of_the_rule"],
            Value::Null
        );
    }

    #[test]
    fn the_unbeaten_are_those_no_other_beats_beyond_the_noise() {
        let s = |median: f64, iqr: f64| {
            Some(Stat {
                median,
                iqr,
                tick: None,
            })
        };
        // 1.0 and 1.1 in the noise of each other; 2.0 beaten by both; none missing counts.
        assert_eq!(
            unbeaten(&[s(1.1, 0.1), s(2.0, 0.1), s(1.0, 0.1), None]),
            vec![0, 2]
        );
        assert_eq!(unbeaten(&[s(1.0, 0.0), s(1.0, 0.0)]), vec![0, 1]);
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
        summarise(&mut cases, None);
        let fractions = vec![
            ("0.125".to_owned(), Some(0.125)),
            ("0.25".to_owned(), Some(0.25)),
            ("0.5".to_owned(), Some(0.5)),
        ];
        let q = q_ecs2(&Cases(&cases), &fractions);
        assert_eq!(q["smallest_fraction_meeting_the_rule"]["label"], "0.25");
        // A3 measured at no fraction: no set unbeaten on every load.
        assert_eq!(q["dec_130"]["unbeaten_by_load"]["A3"], Value::Null);
        assert_eq!(q["dec_130"]["unbeaten_on_every_load"], Value::Null);
        assert_eq!(
            q_ecs2(&Cases(&[]), &fractions)["dec_130"]["unbeaten_on_every_load"],
            Value::Null
        );
        // A corrected form faster at 1/8 makes it meet the rule: the best form of T1 is read.
        for op in ["A1", "A2"] {
            cases.push(case(
                &format!("{op}0.125s"),
                "B1",
                op,
                10,
                "t1",
                "y",
                json!({ "chunk": "0.125" }),
                1.0,
            ));
        }
        summarise(&mut cases, None);
        let q = q_ecs2(&Cases(&cases), &fractions);
        assert_eq!(q["smallest_fraction_meeting_the_rule"]["label"], "0.125");
        assert_eq!(q["by_load"]["A1"]["0.125"]["form"], "t1/y");
        assert_eq!(
            q["by_load_every_form_of_t1"]["A1"]["0.125"]
                .as_array()
                .map(Vec::len),
            Some(2)
        );
        // A3 measured too: the fractions unbeaten on all four loads are read (1/4 beaten
        // beyond the noise on A1, A2 and A4).
        for label in ["0.125", "0.25", "0.5"] {
            cases.push(case(
                &format!("A3{label}"),
                "B1",
                "A3",
                10,
                "t1",
                "x",
                json!({ "chunk": label }),
                1.0,
            ));
        }
        summarise(&mut cases, None);
        let q = q_ecs2(&Cases(&cases), &fractions);
        assert_eq!(
            q["dec_130"]["unbeaten_on_every_load"],
            json!(["0.125", "0.5"])
        );
    }

    #[test]
    fn the_forms_that_must_allocate_nothing_are_published() {
        let counted = |id: &str, expected: Option<u64>, allocations: f64| {
            let mut c = json!({ "id": id, "config": {}, "allocations": { "allocations_per_pass": allocations, "reallocations_per_pass": 0.0 } });
            if let Some(e) = expected {
                c["config"]["allocations_expected_per_pass"] = json!(e);
                c["allocations_as_expected"] = json!(allocations == 0.0);
            }
            c
        };
        let all = json!([counted("a", Some(0), 0.0), counted("b", None, 4.0)]);
        let out = allocations_expected(&all);
        assert_eq!(out["every_one_held"], true);
        assert_eq!(out["cases"].as_array().map(Vec::len), Some(1));
        let one_fails = json!([counted("a", Some(0), 0.0), counted("c", Some(0), 2.0)]);
        assert_eq!(allocations_expected(&one_fails)["every_one_held"], false);
        assert_eq!(
            allocations_expected(&json!([]))["every_one_held"],
            Value::Null
        );
    }

    #[test]
    fn q_ecs5_reads_one_reference_for_every_least_batch() {
        let scheduler = |m: u64, threads: u64, probe: &str, median: f64| {
            let config = json!({ "chunk": "x", "spread": "contiguous", "probe": probe, "threads": threads, "least_chunks_per_batch": m });
            case(
                &format!("{m}{threads}{probe}"),
                "E",
                "A1",
                10,
                "t1b",
                "f",
                config,
                median,
            )
        };
        // At m = 1, everything 67 % slower than at m = 16, on one worker as on two: over its
        // own one worker, as efficient as the largest; over the common reference, not.
        let mut cases = vec![
            case(
                "t1",
                "E",
                "A1",
                10,
                "t1",
                "1-thread",
                json!({ "chunk": "1-thread@x" }),
                1.0,
            ),
            scheduler(1, 1, "loop", 1.67),
            scheduler(1, 2, "loop", 0.835),
            scheduler(16, 1, "loop", 1.0),
            scheduler(16, 2, "loop", 0.5),
            scheduler(16, 2, "borrows-only", 0.1),
        ];
        summarise(&mut cases, None);
        let q = q_ecs5_6(&Cases(&cases));
        let chunk = &q["by_chunk"][0];
        assert_eq!(
            chunk["q_ecs5_smallest_least_batch_at_90_percent_of_the_largest"],
            16
        );
        let first = &chunk["q_ecs5_by_least_batch"][0];
        assert_eq!(first["reaches_90_percent"]["within"], false);
        let own = first["efficiency_over_the_largest_each_over_its_own_one_worker"].as_f64();
        assert!(own.is_some_and(|e| (e - 1.0).abs() < 1e-9), "{own:?}");
        // A probe has its time, no efficiency.
        let probe = &chunk["spreads"]["contiguous-borrows-only"][0];
        assert!(probe["efficiency"].is_null() && probe["one_worker"].is_null());
        assert!(probe["stat"]["median"].is_number());
    }
}
