//! The reading of the launches, and the rule that decides on the figures
//! (docs/design/ordonnanceur.md, amendment 34, point 30 (e)). For each path and each build, the
//! values of every lot kept, over every launch of that build; their 50th and 99th percentiles,
//! each with the interquartile range of the values. Between the two builds, the noise rule of
//! bench/shared (DEC-103, `noise_gap`), the step of the clock given divided by N: a lot's value
//! is one difference of two reads in whole nanoseconds divided by N, so the clock's case is read
//! at that scale. No relative threshold on top (DEC-130). The quantiles are interpolated between
//! the two nearest ranks, as the other benches of P1 read them.

use bench_runner::{Gap, noise_gap, noise_rule_text_with_the_clock, noise_threshold};
use serde_json::{Value, json};

use crate::copies::Build;

/// Fixed (math): the quantile of the median, the 50th percentile.
const P50: f64 = 0.5;
/// Fixed (math): the quantile of the 99th percentile.
const P99: f64 = 0.99;
/// Fixed (math): the quantile of the lower quartile.
const Q1: f64 = 0.25;
/// Fixed (math): the quantile of the upper quartile.
const Q3: f64 = 0.75;

/// The `q` quantile of sorted values, interpolated between the two nearest ranks; 0 when there
/// is none.
pub fn quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let at = q * (sorted.len() - 1) as f64;
    // Whole numbers already, between 0 and the last rank (`q` is in [0, 1]): the conversions
    // drop nothing.
    let (low, high) = (at.floor() as usize, at.ceil() as usize);
    sorted[low] + (sorted[high] - sorted[low]) * (at - at.floor())
}

/// What the rule reads of a set of values.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Summary {
    pub count: usize,
    pub p50: f64,
    pub p99: f64,
    pub q1: f64,
    pub q3: f64,
    pub iqr: f64,
    pub min: f64,
    pub max: f64,
}

impl Summary {
    pub fn of(values: &[f64]) -> Summary {
        let mut sorted = values.to_vec();
        sorted.sort_by(f64::total_cmp);
        let q = |p| quantile(&sorted, p);
        Summary {
            count: sorted.len(),
            p50: q(P50),
            p99: q(P99),
            q1: q(Q1),
            q3: q(Q3),
            iqr: q(Q3) - q(Q1),
            min: sorted.first().copied().unwrap_or(0.0),
            max: sorted.last().copied().unwrap_or(0.0),
        }
    }

    pub fn written(&self) -> Value {
        json!({
            "count": self.count,
            "p50_ns": self.p50,
            "p99_ns": self.p99,
            "q1_ns": self.q1,
            "q3_ns": self.q3,
            "iqr_ns": self.iqr,
            "min_ns": self.min,
            "max_ns": self.max,
        })
    }
}

/// One launch of the measured program, as the command read it.
pub struct Launch {
    /// Its rank among the launches of the run.
    pub rank: u64,
    pub build: Build,
    /// What the measured program printed: `result.paths`, `result.clock_step_ns`.
    pub output: Value,
    /// Why the machine was not at rest around it; empty when it was.
    pub not_at_rest: Vec<String>,
}

impl Launch {
    /// The reading of `path` in this launch.
    fn path(&self, path: &str) -> Option<&Value> {
        self.output["result"]["paths"]
            .as_array()?
            .iter()
            .find(|p| p["path"] == json!(path))
    }

    /// The values of `path` in this launch.
    fn values(&self, path: &str) -> Vec<f64> {
        self.path(path)
            .and_then(|p| p["values"].as_array())
            .map(|v| v.iter().filter_map(Value::as_f64).collect())
            .unwrap_or_default()
    }

    /// What this launch says of its paths, for the result: each path's summary, and its lot
    /// refused.
    pub fn written(&self, paths: &[String]) -> Value {
        let read: Vec<Value> = paths
            .iter()
            .map(|path| {
                let one = self.path(path);
                json!({
                    "path": path,
                    "fires_per_lot": one.map(|p| p["fires_per_lot"].clone()),
                    "summary": Summary::of(&self.values(path)).written(),
                    "refused": one.map(|p| p["refused"].clone()),
                    "table": one.map(|p| p["table"].clone()),
                })
            })
            .collect();
        json!({
            "rank": self.rank,
            "build": self.build.name(),
            "clock_step_ns": self.output["result"]["clock_step_ns"],
            "machine_at_rest": self.not_at_rest.is_empty(),
            "not_at_rest_because": self.not_at_rest,
            "paths": read,
        })
    }
}

/// What the rule reads between the two builds at one percentile: the gap, and as written.
fn gap_at(head: (f64, f64), reference: (f64, f64), tick: f64) -> (Gap, Value) {
    let gap = noise_gap(head, reference, Some(tick));
    let written = json!({
        "head_ns": head.0,
        "reference_ns": reference.0,
        "threshold_ns": noise_threshold(head.1, reference.1),
        "tick_ns": tick,
        "verdict": gap.words("the head is faster", "the head is slower"),
        "head_slower": gap == Gap::SecondLower,
        "below_the_clock": gap == Gap::BelowTheClock,
    });
    (gap, written)
}

/// The reading of one path over every launch: its two sides and the rule at p50 and p99, or why
/// it cannot be read.
pub fn read_path(launches: &[Launch], path: &str, step: Option<f64>) -> Value {
    let mut blocked = Vec::new();
    let mut fires = Vec::new();
    for launch in launches {
        match launch.path(path) {
            None => blocked.push(format!(
                "launch {} ({}) did not play {path}",
                launch.rank,
                launch.build.name()
            )),
            Some(one) => {
                if !one["refused"].is_null() {
                    blocked.push(format!(
                        "launch {} ({}) refused a lot of {path}: {}",
                        launch.rank,
                        launch.build.name(),
                        one["refused"]
                    ));
                }
                if let Some(n) = one["fires_per_lot"].as_u64()
                    && !fires.contains(&n)
                {
                    fires.push(n);
                }
            }
        }
    }
    let side = |build: Build| -> Summary {
        let values: Vec<f64> = launches
            .iter()
            .filter(|l| l.build == build)
            .flat_map(|l| l.values(path))
            .collect();
        Summary::of(&values)
    };
    let (head, reference) = (side(Build::Head), side(Build::Reference));
    for (build, summary) in [(Build::Head, &head), (Build::Reference, &reference)] {
        if summary.count == 0 {
            blocked.push(format!("no lot of {path} kept for the {}", build.name()));
        }
    }
    let n = match fires.as_slice() {
        [n] if *n > 0 => Some(*n),
        _ => {
            blocked.push(format!(
                "the fires of a lot of {path} differ or are none: {fires:?}"
            ));
            None
        }
    };
    if step.is_none() {
        blocked.push("the step of the clock was not read".to_owned());
    }
    let mut written = json!({
        "path": path,
        "fires_per_lot": n,
        "head": head.written(),
        "reference": reference.written(),
    });
    match (step, n) {
        (Some(step), Some(n)) if blocked.is_empty() => {
            let tick = step / n as f64;
            let (at_p50, p50) = gap_at((head.p50, head.iqr), (reference.p50, reference.iqr), tick);
            let (at_p99, p99) = gap_at((head.p99, head.iqr), (reference.p99, reference.iqr), tick);
            let gaps = [at_p50, at_p99];
            let slower = gaps.contains(&Gap::SecondLower);
            let clock = gaps.contains(&Gap::BelowTheClock);
            written["p50"] = p50;
            written["p99"] = p99;
            written["head_slower"] = json!(slower);
            written["below_the_clock"] = json!(clock);
        }
        _ => {
            written["not_read_because"] = json!(blocked);
        }
    }
    written
}

/// Fixed (format): the issue where the head is not slower beyond the noise on any path.
pub const NOT_SLOWER: u64 = 1;
/// Fixed (format): the issue where the head is slower beyond the noise on a path at least.
pub const SLOWER: u64 = 2;
/// Fixed (format): the issue where the bench does not decide.
pub const UNDECIDED: u64 = 3;

/// The rule of point 30 (e) over the paths read and the launches: issue 3 when a launch was not
/// at rest or a path could not be read (a lot refused among them), whatever else; then issue 2
/// when the head is slower beyond the noise on a path at least, at p50 or p99; then issue 3 when
/// a gap is below the clock's resolution, or when both builds hold the same crate
/// (`same_crate`: a control of the noise, which compares nothing); issue 1 otherwise.
pub fn decide(paths: &[Value], launches: &[Launch], same_crate: bool) -> Value {
    let mut undecided: Vec<String> = launches
        .iter()
        .filter(|l| !l.not_at_rest.is_empty())
        .map(|l| {
            format!(
                "launch {} ({}) not at rest: {}",
                l.rank,
                l.build.name(),
                l.not_at_rest.join("; ")
            )
        })
        .collect();
    let named = |p: &Value| p["path"].as_str().unwrap_or_default().to_owned();
    for path in paths {
        if let Some(why) = path["not_read_because"].as_array() {
            undecided.extend(
                why.iter()
                    .map(|w| format!("{}: {}", named(path), w.as_str().unwrap_or_default())),
            );
        }
    }
    if paths.is_empty() {
        undecided.push("no path was played".to_owned());
    }
    let slower: Vec<String> = paths
        .iter()
        .filter(|p| p["head_slower"] == json!(true))
        .map(named)
        .collect();
    let clock: Vec<String> = paths
        .iter()
        .filter(|p| p["below_the_clock"] == json!(true))
        .map(named)
        .collect();
    let (issue, words) = if !undecided.is_empty() {
        (
            UNDECIDED,
            format!(
                "issue {UNDECIDED}: the bench does not decide ({}); run it again (point 30 (e))",
                undecided.join("; ")
            ),
        )
    } else if !slower.is_empty() {
        (
            SLOWER,
            format!(
                "issue {SLOWER}: the head is slower beyond the noise on {}: a loss; the lot does \
                 not merge, its fire is restructured, its machine code read again, and the bench \
                 run again (point 30 (e))",
                slower.join(", ")
            ),
        )
    } else if !clock.is_empty() {
        (
            UNDECIDED,
            format!(
                "issue {UNDECIDED}: below the clock's resolution on {}: the bench does not \
                 decide; run it again with N raised (point 30 (e))",
                clock.join(", ")
            ),
        )
    } else if same_crate {
        (
            UNDECIDED,
            format!(
                "issue {UNDECIDED}: the head and the reference hold the same crate t3dd_tasks: \
                 a control of the noise, which compares nothing; name the reference the head \
                 took (point 30 (c))"
            ),
        )
    } else {
        (
            NOT_SLOWER,
            format!(
                "issue {NOT_SLOWER}: the head is not slower beyond the noise on any path, at p50 \
                 nor at p99 (in the noise, or faster): for the fire of a timer, « the same \
                 instructions on return » reads « not slower, measured » (point 30 (e))"
            ),
        )
    };
    json!({ "issue": issue, "words": words })
}

/// The rule as the result writes it: the common text, then what is this bench's own.
pub fn noise_rule() -> String {
    format!(
        "{}; the step given is the largest step of the clock the launches read, divided by the \
         fires N of a lot of the path; the head is first, the reference second; at p50 and at \
         p99, each with the interquartile range of all the values of its build; no relative \
         threshold (DEC-130)",
        noise_rule_text_with_the_clock()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A launch of `build` that played `path` with `values`, N = 1 000, refused or not.
    fn launch(rank: u64, build: Build, values: &[f64], refused: bool) -> Launch {
        Launch {
            rank,
            build,
            output: json!({ "result": {
                "clock_step_ns": 41.67,
                "paths": [{
                    "path": "one-shot",
                    "fires_per_lot": 1000,
                    "values": values,
                    "refused": if refused { json!({ "lot": 0, "expected": 1000, "fired": 999 }) } else { Value::Null },
                    "table": {},
                }],
            }}),
            not_at_rest: Vec::new(),
        }
    }

    fn spread(around: f64) -> Vec<f64> {
        (0..100)
            .map(|i| around + f64::from(i % 10) * 0.01)
            .collect()
    }

    fn decided(launches: &[Launch]) -> u64 {
        let paths = vec![read_path(launches, "one-shot", Some(41.67))];
        decide(&paths, launches, false)["issue"]
            .as_u64()
            .unwrap_or(0)
    }

    /// The same crate on both sides is a control of the noise: issue 3, never issue 1.
    #[test]
    fn the_same_crate_on_both_sides_is_issue_3() {
        let launches = [
            launch(0, Build::Reference, &spread(30.0), false),
            launch(1, Build::Head, &spread(30.0), false),
        ];
        let paths = vec![read_path(&launches, "one-shot", Some(41.67))];
        assert_eq!(decide(&paths, &launches, true)["issue"], json!(UNDECIDED));
    }

    #[test]
    fn quantiles_are_interpolated_between_ranks() {
        let sorted = [1.0, 2.0, 3.0, 4.0, 5.0];
        assert_eq!(quantile(&sorted, 0.5), 3.0);
        assert_eq!(quantile(&sorted, 0.25), 2.0);
        assert_eq!(quantile(&[1.0, 2.0], 0.5), 1.5);
        assert_eq!(quantile(&[], 0.5), 0.0);
        let s = Summary::of(&[5.0, 1.0, 3.0, 2.0, 4.0]);
        assert_eq!((s.p50, s.iqr, s.count), (3.0, 2.0, 5));
    }

    /// The same values on both sides: in the noise, issue 1.
    #[test]
    fn the_same_figures_on_both_sides_are_issue_1() {
        let launches = [
            launch(0, Build::Reference, &spread(30.0), false),
            launch(1, Build::Head, &spread(30.0), false),
        ];
        assert_eq!(decided(&launches), NOT_SLOWER);
    }

    /// The head faster beyond the noise: issue 1 too.
    #[test]
    fn a_faster_head_is_issue_1() {
        let launches = [
            launch(0, Build::Reference, &spread(31.0), false),
            launch(1, Build::Head, &spread(30.0), false),
        ];
        assert_eq!(decided(&launches), NOT_SLOWER);
    }

    /// The head slower beyond the noise: issue 2.
    #[test]
    fn a_slower_head_is_issue_2() {
        let launches = [
            launch(0, Build::Reference, &spread(30.0), false),
            launch(1, Build::Head, &spread(31.0), false),
        ];
        assert_eq!(decided(&launches), SLOWER);
        let path = read_path(&launches, "one-shot", Some(41.67));
        assert_eq!(path["p50"]["verdict"], json!("the head is slower"));
    }

    /// Slower at p99 only, the medians alike: issue 2.
    #[test]
    fn a_head_slower_at_p99_only_is_issue_2() {
        let mut slow_tail = spread(30.0);
        slow_tail[99] = 40.0;
        slow_tail[98] = 40.0;
        let launches = [
            launch(0, Build::Reference, &spread(30.0), false),
            launch(1, Build::Head, &slow_tail, false),
        ];
        let path = read_path(&launches, "one-shot", Some(41.67));
        assert_eq!(path["p50"]["head_slower"], json!(false));
        assert_eq!(path["p99"]["head_slower"], json!(true));
        assert_eq!(decided(&launches), SLOWER);
    }

    /// A lot refused, or a launch not at rest, decides nothing, even beside a loss: issue 3.
    #[test]
    fn a_lot_refused_or_a_launch_not_at_rest_is_issue_3() {
        let refused = [
            launch(0, Build::Reference, &spread(30.0), false),
            launch(1, Build::Head, &spread(31.0), true),
        ];
        assert_eq!(decided(&refused), UNDECIDED);
        let mut busy = [
            launch(0, Build::Reference, &spread(30.0), false),
            launch(1, Build::Head, &spread(31.0), false),
        ];
        busy[0].not_at_rest.push("the load".to_owned());
        assert_eq!(decided(&busy), UNDECIDED);
        assert_eq!(
            decided(&[launch(0, Build::Head, &spread(30.0), false)]),
            UNDECIDED
        );
    }

    /// Both ranges zero and the medians under 1.5 steps of N apart: below the clock, issue 3.
    #[test]
    fn a_gap_below_the_clock_is_issue_3() {
        let launches = [
            launch(0, Build::Reference, &[30.0; 100], false),
            launch(1, Build::Head, &[30.05; 100], false),
        ];
        // 41.67 ns over 1 000 fires: 0.042 ns a step; 0.05 is under 1.5 steps.
        assert_eq!(decided(&launches), UNDECIDED);
        let path = read_path(&launches, "one-shot", Some(41.67));
        assert_eq!(path["below_the_clock"], json!(true));
    }
}
