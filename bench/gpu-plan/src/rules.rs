//! The reading of the launches, and the rule that decides on the figures (README.md of the bench,
//! « La règle qui décide »). For each path and each build, at p50: the median of the values of
//! every lot kept, over every launch of that build, with the interquartile range of those values;
//! at p99: the 99th percentile of each launch, from its own lots, then the median of those
//! percentiles and their interquartile range: the noise of the tail is read in the tail itself,
//! from one launch to the next. The interquartile range is always that of the quantity compared.
//! Between the two builds, the noise rule of bench/shared (DEC-103, `noise_gap`), whose step is
//! the resolution of one image's value: the step of the clock times the readings of the clock that
//! value sums (one for a plan, the calls of the parts for the parts), the most prudent, since each
//! reading is read to one step. No relative threshold on top (DEC-130). The quantiles are
//! interpolated between the two nearest ranks (`bench_runner::quantile`).
//!
//! A measure decides only after the control « A against A » of its session passed: a run whose
//! two builds hold the same crate, read by the same rule, which must read no gap beyond the noise
//! on any path ([`Control`]).

use bench_runner::{
    Gap, hide_personal, noise_gap, noise_rule_text_with_the_clock, noise_threshold, quantile,
};
use serde_json::{Value, json};

use crate::copies::Build;
use crate::settings::{CONTROL, HEAD, REFERENCE};

/// Fixed (math): the quantile of the median, the 50th percentile.
const P50: f64 = 0.5;
/// Fixed (math): the quantile of the 99th percentile.
const P99: f64 = 0.99;
/// Fixed (math): the quantile of the lower quartile.
const Q1: f64 = 0.25;
/// Fixed (math): the quantile of the upper quartile.
const Q3: f64 = 0.75;
/// Fixed (format): the characters of a date (`2026-12-08`) at the head of an RFC 3339 text.
const DAY_CHARS: usize = 10;
/// The settings a control may hold otherwise than its measure: the reference, which is its head,
/// and the file of the control itself.
const NOT_COMPARED: &[&str] = &[REFERENCE, CONTROL];
/// Fixed (format): the name of this bench, as the envelope of its results writes it (`bench`).
pub const BENCH: &str = "gpu-plan";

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
            min: sorted.first().copied().unwrap_or(f64::NAN),
            max: sorted.last().copied().unwrap_or(f64::NAN),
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

    /// What this launch says of its paths, for the result: each path's summary (its `p99_ns` is
    /// the 99th percentile of this launch the rule reads), its lot refused and what it checked.
    pub fn written(&self, paths: &[String]) -> Value {
        let read: Vec<Value> = paths
            .iter()
            .map(|path| {
                let one = self.path(path);
                let field = |key: &str| one.map(|p| p[key].clone());
                json!({
                    "path": path,
                    "units_per_lot": field("units_per_lot"),
                    "resolution_ns": field("resolution_ns"),
                    "readings_per_unit": field("readings_per_unit"),
                    "participants_seen": field("participants_seen"),
                    "summary": Summary::of(&self.values(path)).written(),
                    "refused": field("refused"),
                    "table": field("table"),
                    "scheduler_config": field("scheduler_config"),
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

/// What the rule reads of one build on one path.
struct Side {
    /// The values of every lot kept, over every launch of the build: read at p50.
    all: Summary,
    /// The 99th percentile of each launch of the build, from its own lots, in launch order.
    tails: Vec<f64>,
    /// Those percentiles: their median and their interquartile range are read at p99.
    tail: Summary,
}

impl Side {
    /// The side of `build` on `path`; a launch without a value of the path adds no percentile.
    fn of(launches: &[Launch], path: &str, build: Build) -> Side {
        let mut all = Vec::new();
        let mut tails = Vec::new();
        for launch in launches.iter().filter(|l| l.build == build) {
            let mut values = launch.values(path);
            if values.is_empty() {
                continue;
            }
            values.sort_by(f64::total_cmp);
            tails.push(quantile(&values, P99));
            all.extend(values);
        }
        Side {
            all: Summary::of(&all),
            tail: Summary::of(&tails),
            tails,
        }
    }

    fn written(&self) -> Value {
        let mut written = self.all.written();
        written["p99_of_each_execution_ns"] = json!(self.tails);
        written["p99_of_the_executions"] = self.tail.written();
        written
    }
}

/// What the rule reads between the two builds at one percentile, each a value and the
/// interquartile range of the quantity it is read from: the gap, and as written.
fn gap_at(head: (f64, f64), reference: (f64, f64), tick: f64) -> (Gap, Value) {
    let gap = noise_gap(head, reference, Some(tick));
    let written = json!({
        "head_ns": head.0,
        "head_iqr_ns": head.1,
        "reference_ns": reference.0,
        "reference_iqr_ns": reference.1,
        "threshold_ns": noise_threshold(head.1, reference.1),
        "tick_ns": tick,
        "verdict": gap.words("the head is faster", "the head is slower"),
        "head_slower": gap == Gap::SecondLower,
        "head_faster": gap == Gap::FirstLower,
        "below_the_clock": gap == Gap::BelowTheClock,
    });
    (gap, written)
}

/// Reads `path` on every launch: why it cannot be read (a launch that did not play it, a lot
/// refused, a build without a lot kept, a resolution or a count of readings not written), and the
/// resolution of one image's value, the largest the launches wrote (their step of the clock times
/// the readings one value sums), the most prudent.
fn blocked_on(launches: &[Launch], path: &str) -> (Vec<String>, Option<f64>) {
    let mut blocked = Vec::new();
    let mut tick: Option<f64> = None;
    let mut tick_missing = false;
    let mut kept = Vec::new();
    for launch in launches {
        let (rank, build) = (launch.rank, launch.build.name());
        match launch.path(path) {
            None => blocked.push(format!("launch {rank} ({build}) did not play {path}")),
            Some(one) => {
                if !one["refused"].is_null() {
                    blocked.push(format!(
                        "launch {rank} ({build}) refused a lot of {path}: {}",
                        one["refused"]
                    ));
                }
                let read = one["resolution_ns"]
                    .as_f64()
                    .zip(one["readings_per_unit"].as_u64().filter(|n| *n > 0))
                    .map(|(step, readings)| step * readings as f64);
                match read {
                    Some(t) => tick = Some(tick.map_or(t, |was| was.max(t))),
                    None => tick_missing = true,
                }
                if !kept.contains(&launch.build) && !launch.values(path).is_empty() {
                    kept.push(launch.build);
                }
            }
        }
    }
    for &build in Build::BOTH {
        if !kept.contains(&build) {
            blocked.push(format!("no lot of {path} kept for the {}", build.name()));
        }
    }
    if tick_missing {
        blocked.push(format!(
            "the resolution of a value of {path} was not read (its step or its readings)"
        ));
    }
    (blocked, tick.filter(|_| !tick_missing))
}

/// The reading of one path over every launch: its two sides and the rule at p50 and p99, or why
/// it cannot be read.
pub fn read_path(launches: &[Launch], path: &str) -> Value {
    let (blocked, tick) = blocked_on(launches, path);
    let head = Side::of(launches, path, Build::Head);
    let reference = Side::of(launches, path, Build::Reference);
    let mut written = json!({
        "path": path,
        "tick_ns": tick,
        "head": head.written(),
        "reference": reference.written(),
    });
    match tick {
        Some(tick) if blocked.is_empty() => {
            let (at_p50, p50) = gap_at(
                (head.all.p50, head.all.iqr),
                (reference.all.p50, reference.all.iqr),
                tick,
            );
            let (at_p99, p99) = gap_at(
                (head.tail.p50, head.tail.iqr),
                (reference.tail.p50, reference.tail.iqr),
                tick,
            );
            let gaps = [at_p50, at_p99];
            written["p50"] = p50;
            written["p99"] = p99;
            written["head_slower"] = json!(gaps.contains(&Gap::SecondLower));
            written["head_faster"] = json!(gaps.contains(&Gap::FirstLower));
            written["below_the_clock"] = json!(gaps.contains(&Gap::BelowTheClock));
        }
        _ => {
            written["not_read_because"] = json!(blocked);
        }
    }
    written
}

/// What the rule knows of the control « A against A » of the session.
#[derive(Clone, Debug, PartialEq)]
pub enum Control {
    /// This run is the control: its two builds hold the same crate.
    ThisRun,
    /// A measure whose control is read and passed: the file it was read from, as given, which
    /// is not kept once the result is versed; and what the measure keeps of it
    /// ([`control_kept`]), so that its result holds its control whole.
    Passed { file: String, kept: Value },
    /// A measure without a passed control: the file named, when one was, and why it does not
    /// serve.
    Missing {
        file: Option<String>,
        why: Vec<String>,
    },
}

/// What the control of a measure is judged against: the measure, read in clear; the rule hides
/// its personal folders as its result writes them (`as_written`).
pub struct Measure<'a> {
    /// The commit of the bench the measure runs at: the control must have run at it.
    pub commit: &'a str,
    /// Its settings by variable, as in force.
    pub settings: &'a Value,
    /// The settings of its machine side, as in force.
    pub machine: &'a Value,
    /// The machine it runs on, as `bench_runner::machine_facts` reads it at its start: the
    /// control must have run on the same.
    pub machine_facts: &'a Value,
    /// Its start, in UTC, in RFC 3339: the control must be of its day.
    pub now: &'a str,
}

/// `value` as a result file writes it, the personal folders and names hidden
/// (`bench_runner::hide_personal`): what the measure reads in clear is compared with what the
/// control's envelope wrote masked, under the same mask.
fn as_written(value: &Value) -> Result<Value, String> {
    serde_json::from_str(&hide_personal(&value.to_string()))
        .map_err(|e| format!("hiding the personal folders of {value}: {e}"))
}

impl Control {
    /// The control of a measure that names no file of a control.
    pub fn unset() -> Control {
        Control::Missing {
            file: None,
            why: vec![format!(
                "{CONTROL} unset: name the result of the control « A against A » of this session"
            )],
        }
    }

    /// Why a measure has no passed control, the file named first when one was: none for a
    /// control passed or for the control itself.
    pub fn missing_because(&self) -> Option<String> {
        let Control::Missing { file, why } = self else {
            return None;
        };
        let why = why.join("; ");
        Some(match file {
            Some(file) => format!("{file}: {why}"),
            None => why,
        })
    }

    /// The control of a measure from the result file `file` of a control, as read
    /// (`envelope`), against the `measure`.
    pub fn judged(file: &str, envelope: &Value, measure: &Measure) -> Control {
        let why = control_refusals(envelope, measure);
        if why.is_empty() {
            Control::Passed {
                file: file.to_owned(),
                kept: control_kept(envelope),
            }
        } else {
            Control::Missing {
                file: Some(file.to_owned()),
                why,
            }
        }
    }

    /// The control as the settings of a run write it.
    pub fn written(&self) -> Value {
        match self {
            Control::ThisRun => json!({ "this_run_is_the_control": true }),
            Control::Passed { file, kept } => {
                json!({ "read_from": file, "accepted": true, "control": kept })
            }
            Control::Missing { file, why } => {
                json!({ "read_from": file, "accepted": false, "why_not": why })
            }
        }
    }
}

/// What a measure keeps of the result `envelope` of its control, in its own result: the control's
/// date, its commit of the bench, its head, its decision, and for each path its readings at p50
/// and at p99.
fn control_kept(envelope: &Value) -> Value {
    let result = &envelope["result"];
    let paths: Vec<Value> = result["paths"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|path| json!({ "path": path["path"], "p50": path["p50"], "p99": path["p99"] }))
        .collect();
    json!({
        "date_utc": envelope["date_utc"],
        "commit": envelope["commit"],
        "head": envelope["bench_settings"]["head"],
        "decision": result["decision"],
        "paths": paths,
    })
}

/// The day of a date in RFC 3339 (`2026-12-08` of `2026-12-08T08:00:00Z`); none when it is too
/// short to hold one.
fn day_of(date: &str) -> Option<&str> {
    date.get(..DAY_CHARS)
}

/// Why the result `envelope` of a control does not serve the measure, empty when it does: it is
/// not a result of this bench; it ran at another commit of the bench; it does not say « control
/// passed »; the machine side set its run aside (`integrity_problems`); its run was not at rest;
/// its reference is not its head; one of its settings differs from the measure's, but those of
/// [`NOT_COMPARED`] (its head among them: another head); the settings of its machine side
/// differ; it ran on another machine; it is not of the measure's day. What the measure reads in
/// clear is compared under the mask its result is written with.
fn control_refusals(envelope: &Value, measure: &Measure) -> Vec<String> {
    let mut why = Vec::new();
    let mut written = |value: &Value| {
        as_written(value).unwrap_or_else(|e| {
            why.push(e);
            Value::Null
        })
    };
    let (settings, machine, facts) = (
        written(measure.settings),
        written(measure.machine),
        written(measure.machine_facts),
    );
    let (bench, commit, now) = (
        written(&json!(BENCH)),
        written(&json!(measure.commit)),
        written(&json!(measure.now)),
    );
    let day = now.as_str().and_then(day_of);
    if envelope["bench"] != bench {
        why.push(format!(
            "it is not a result of this bench: {}",
            envelope["bench"]
        ));
    }
    if envelope["commit"] != commit {
        why.push(format!(
            "it ran at the commit {} of the bench, not at the measure's {}: the rule it checked \
             is not the one that decides",
            envelope["commit"], measure.commit
        ));
    }
    let decision = &envelope["result"]["decision"];
    if decision["control"]["passed"] != json!(true) {
        why.push(format!(
            "it does not say « control passed »: {}",
            decision["words"]
        ));
    }
    if envelope["integrity_problems"]
        .as_array()
        .is_none_or(|problems| !problems.is_empty())
    {
        why.push(format!(
            "the machine side set its run aside: {}",
            envelope["integrity_problems"]
        ));
    }
    if envelope["machine_at_rest"] != json!(true) {
        why.push(format!(
            "its run was not at rest: {}",
            envelope["not_at_rest_because"]
        ));
    }
    let its = &envelope["bench_settings"]["settings_by_variable"];
    if its.as_object().is_none() {
        why.push("it writes no settings by variable".to_owned());
    } else {
        why.extend(settings_refusals(its, &settings));
    }
    if envelope["settings"] != machine {
        why.push(format!(
            "the settings of its machine side differ from the measure's: {} (the measure: \
             {machine})",
            envelope["settings"]
        ));
    }
    if envelope["machine"] != facts {
        why.push(format!(
            "it ran on another machine, or on this one before its system changed: {} (the \
             measure: {facts}); the rule holds on this machine on this day only",
            envelope["machine"]
        ));
    }
    let its_day = envelope["date_utc"].as_str().and_then(day_of);
    if day.is_none() || its_day != day {
        why.push(format!(
            "it is of {}, not of the measure's day {} (UTC)",
            envelope["date_utc"],
            day.unwrap_or("unread")
        ));
    }
    why
}

/// Why the settings by variable of a control, `its`, do not serve the measure's, `settings`: its
/// reference is not its head; a setting differs, but those of [`NOT_COMPARED`].
fn settings_refusals(its: &Value, settings: &Value) -> Vec<String> {
    let mut why = Vec::new();
    if its[REFERENCE].is_null() || its[REFERENCE] != its[HEAD] {
        why.push(format!(
            "its reference {} is not its head {}",
            its[REFERENCE], its[HEAD]
        ));
    }
    let mut names: Vec<&str> = its
        .as_object()
        .into_iter()
        .chain(settings.as_object())
        .flat_map(|object| object.keys().map(String::as_str))
        .filter(|name| !NOT_COMPARED.contains(name))
        .collect();
    names.sort_unstable();
    names.dedup();
    let differing: Vec<String> = names
        .into_iter()
        .filter(|&name| its[name] != settings[name])
        .map(|name| format!("{name} {} (the measure: {})", its[name], settings[name]))
        .collect();
    if !differing.is_empty() {
        why.push(format!(
            "its settings differ from the measure's: {}",
            differing.join(", ")
        ));
    }
    why
}

/// Fixed (format): the issue where the head is not slower beyond the noise on any path.
pub const NOT_SLOWER: u64 = 1;
/// Fixed (format): the issue where the head is slower beyond the noise on a path at least.
pub const SLOWER: u64 = 2;
/// Fixed (format): the issue where the bench does not decide.
pub const UNDECIDED: u64 = 3;

/// The rule over the paths read and the launches, `control` what is known of the control of the
/// session: issue 3 when a launch was not at rest or a path could not be read (a lot refused
/// among them), whatever else; then, for the control itself, issue 3, « control passed » when no
/// path reads a gap beyond the noise, at p50 nor at p99, slower nor faster, or the paths where it
/// fails; then, for a measure, issue 3 without a passed control; then issue 2 when the head is
/// slower beyond the noise on a path at least, at p50 or p99; then issue 3 when a gap is below
/// the clock's resolution; issue 1 otherwise, with the paths where the head is faster.
pub fn decide(paths: &[Value], launches: &[Launch], control: &Control) -> Value {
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
    let where_read = |key: &str| -> Vec<String> {
        paths
            .iter()
            .filter(|p| p[key] == json!(true))
            .map(named)
            .collect()
    };
    let (slower, faster, clock) = (
        where_read("head_slower"),
        where_read("head_faster"),
        where_read("below_the_clock"),
    );
    let mut written_control = control.written();
    let (issue, words) = if !undecided.is_empty() {
        if *control == Control::ThisRun {
            written_control["passed"] = json!(false);
        }
        (
            UNDECIDED,
            format!(
                "issue {UNDECIDED}: the bench does not decide ({}); run it again",
                undecided.join("; ")
            ),
        )
    } else if *control == Control::ThisRun {
        let failed: Vec<String> = slower
            .iter()
            .map(|p| format!("{p} (the head slower)"))
            .chain(faster.iter().map(|p| format!("{p} (the head faster)")))
            .collect();
        written_control["passed"] = json!(failed.is_empty());
        written_control["failed_on"] = json!(failed);
        written_control["below_the_clock_on"] = json!(clock);
        let read = if failed.is_empty() {
            "control passed: no path reads a gap beyond the noise; the measure of the session \
             may follow, its file named by T3DD_GPU_PLAN_CONTROL"
                .to_owned()
        } else {
            format!(
                "the control fails on {}: the rule does not hold on this machine today; the \
                 measure is not played (machine at rest again, or more images in a lot)",
                failed.join(", ")
            )
        };
        (
            UNDECIDED,
            format!(
                "issue {UNDECIDED}: both builds hold the same crate t3dd_gpu, a control « A \
                 against A », which compares nothing; {read}"
            ),
        )
    } else if let Some(because) = control.missing_because() {
        (
            UNDECIDED,
            format!(
                "issue {UNDECIDED}: no passed control « A against A » of this session \
                 ({because}); the measure decides only after one"
            ),
        )
    } else if !slower.is_empty() {
        (
            SLOWER,
            format!(
                "issue {SLOWER}: the head is slower beyond the noise on {}: a loss (DEC-080); \
                 the change is not kept as it is: the head is read again, and the bench run again",
                slower.join(", ")
            ),
        )
    } else if !clock.is_empty() {
        (
            UNDECIDED,
            format!(
                "issue {UNDECIDED}: below the clock's resolution on {}: the bench does not \
                 decide; run it again with more images in a lot",
                clock.join(", ")
            ),
        )
    } else if faster.is_empty() {
        (
            NOT_SLOWER,
            format!(
                "issue {NOT_SLOWER}: the head is neither slower nor faster beyond the noise on \
                 any path, at p50 nor at p99: no gain measured on this machine"
            ),
        )
    } else {
        (
            NOT_SLOWER,
            format!(
                "issue {NOT_SLOWER}: the head is not slower beyond the noise on any path, at p50 \
                 nor at p99, and faster beyond it on {}: a gain measured on this machine",
                faster.join(", ")
            ),
        )
    };
    // Faster beyond the noise is read only at issue 1: elsewhere it says nothing a reader may act
    // on.
    let faster_written: &[String] = if issue == NOT_SLOWER { &faster } else { &[] };
    json!({
        "issue": issue,
        "words": words,
        "control": written_control,
        "head_faster_on": faster_written,
    })
}

/// The rule as the result writes it: the common text, then what is this bench's own.
pub fn noise_rule() -> String {
    format!(
        "{}; the step given is the resolution of the value of one image: the largest step of \
         the clock the launches wrote, times the readings of the clock that value sums (one for \
         a plan, the calls of the parts of an image for the parts); the head is first, the \
         reference second; at p50, the median of all the values of a build with their \
         interquartile range; at p99, the median of the 99th percentiles of the executions of a \
         build, each from its own lots, with the interquartile range of those percentiles; no \
         relative threshold (DEC-130)",
        noise_rule_text_with_the_clock()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixed (test): the step of the clock of the machine of the moment, 24 MHz.
    const STEP: f64 = 41.67;
    /// Fixed (test): the images of a lot.
    const IMAGES: u64 = 16;
    /// Fixed (test): the launches of each build.
    const EXECUTIONS: u64 = 10;
    /// Fixed (test): the middle of the lots, in ns per plan.
    const MIDDLE: f64 = 1000.0;
    /// Fixed (test): the step between the ten levels of the middle of the lots.
    const LEVEL: f64 = 0.5;
    /// Fixed (test): the path of the tests.
    const PATH: &str = "kept-plan";

    /// A launch of `build` that played `PATH` with `values`, refused or not.
    fn launch(rank: u64, build: Build, values: &[f64], refused: bool) -> Launch {
        Launch {
            rank,
            build,
            output: json!({ "result": {
                "clock_step_ns": STEP,
                "paths": [{
                    "path": PATH,
                    "units_per_lot": IMAGES,
                    "resolution_ns": STEP,
                    "readings_per_unit": 1,
                    "values": values,
                    "refused": if refused { json!({ "lot": 0, "image": 0, "why": "test" }) } else { Value::Null },
                    "table": {},
                    "scheduler_config": "test",
                }],
            }}),
            not_at_rest: Vec::new(),
        }
    }

    /// The 100 lots of the launch `e` of a build: the middle at `around`, on ten levels, moved
    /// by `e` levels, so that the 99th percentiles of the launches spread too.
    fn lots(around: f64, e: u64) -> Vec<f64> {
        (0..100)
            .map(|i| around + LEVEL * (f64::from(i % 10) + e as f64))
            .collect()
    }

    /// The launches of both builds in turn, `EXECUTIONS` of each.
    fn run(head: f64, reference: f64) -> Vec<Launch> {
        let mut launches = Vec::new();
        for e in 0..EXECUTIONS {
            launches.push(launch(2 * e, Build::Reference, &lots(reference, e), false));
            launches.push(launch(2 * e + 1, Build::Head, &lots(head, e), false));
        }
        launches
    }

    fn passed() -> Control {
        Control::Passed {
            file: "control.json".to_owned(),
            kept: json!({}),
        }
    }

    fn decided(launches: &[Launch], control: &Control) -> Value {
        let paths = vec![read_path(launches, PATH)];
        decide(&paths, launches, control)
    }

    #[test]
    fn the_same_figures_on_both_sides_are_issue_1() {
        let launches = run(MIDDLE, MIDDLE);
        let decision = decided(&launches, &passed());
        assert_eq!(decision["issue"], json!(NOT_SLOWER), "{decision}");
        assert_eq!(decision["head_faster_on"], json!([]));
    }

    #[test]
    fn a_faster_head_is_issue_1_and_says_where() {
        let launches = run(MIDDLE - 100.0, MIDDLE);
        let decision = decided(&launches, &passed());
        assert_eq!(decision["issue"], json!(NOT_SLOWER), "{decision}");
        assert_eq!(decision["head_faster_on"], json!([PATH]));
    }

    #[test]
    fn a_slower_head_is_issue_2() {
        let launches = run(MIDDLE + 100.0, MIDDLE);
        assert_eq!(decided(&launches, &passed())["issue"], json!(SLOWER));
    }

    #[test]
    fn a_measure_without_a_passed_control_does_not_decide() {
        let launches = run(MIDDLE + 100.0, MIDDLE);
        assert_eq!(
            decided(&launches, &Control::unset())["issue"],
            json!(UNDECIDED)
        );
    }

    #[test]
    fn a_control_of_the_noise_tells_whether_the_rule_holds() {
        let same = run(MIDDLE, MIDDLE);
        let decision = decided(&same, &Control::ThisRun);
        assert_eq!(decision["issue"], json!(UNDECIDED));
        assert_eq!(decision["control"]["passed"], json!(true), "{decision}");
        let apart = run(MIDDLE - 100.0, MIDDLE);
        let decision = decided(&apart, &Control::ThisRun);
        assert_eq!(decision["control"]["passed"], json!(false));
        assert_eq!(
            decision["control"]["failed_on"],
            json!([format!("{PATH} (the head faster)")])
        );
    }

    #[test]
    fn a_lot_refused_or_a_launch_not_at_rest_is_issue_3() {
        let mut refused = run(MIDDLE - 100.0, MIDDLE);
        refused.push(launch(99, Build::Head, &lots(MIDDLE, 0), true));
        assert_eq!(decided(&refused, &passed())["issue"], json!(UNDECIDED));
        let mut busy = run(MIDDLE - 100.0, MIDDLE);
        if let Some(first) = busy.first_mut() {
            first.not_at_rest = vec!["load".to_owned()];
        }
        assert_eq!(decided(&busy, &passed())["issue"], json!(UNDECIDED));
    }

    /// Both interquartile ranges nil and the medians within 1.5 steps of one image's value: below
    /// the clock, issue 3; the step is that of the clock times the readings one value sums.
    #[test]
    fn a_gap_below_the_clock_is_issue_3() {
        let flat = |rank, build, value| launch(rank, build, &[value; 100], false);
        let mut launches = Vec::new();
        for e in 0..EXECUTIONS {
            launches.push(flat(2 * e, Build::Reference, MIDDLE));
            launches.push(flat(2 * e + 1, Build::Head, MIDDLE - STEP));
        }
        assert_eq!(decided(&launches, &passed())["issue"], json!(UNDECIDED));
        let read = read_path(&launches, PATH);
        assert_eq!(read["tick_ns"], json!(STEP));
    }

    #[test]
    fn a_path_without_its_readings_is_not_read() {
        let mut launches = run(MIDDLE, MIDDLE);
        if let Some(first) = launches.first_mut() {
            first.output["result"]["paths"][0]["readings_per_unit"] = Value::Null;
        }
        let read = read_path(&launches, PATH);
        assert!(read["not_read_because"].is_array(), "{read}");
    }

    fn envelope(head: &str, reference: &str, passed: bool, date: &str) -> Value {
        json!({
            "bench": BENCH,
            "commit": "c",
            "date_utc": date,
            "machine_at_rest": true,
            "integrity_problems": [],
            "settings": { "machine": 1 },
            "machine": { "chip": "x" },
            "bench_settings": {
                "head": { "commit": head },
                "settings_by_variable": { HEAD: head, REFERENCE: reference, "OTHER": 1 },
            },
            "result": { "decision": { "control": { "passed": passed }, "words": "w" }, "paths": [] },
        })
    }

    fn judged(envelope: &Value, settings: &Value) -> Control {
        let measure = Measure {
            commit: "c",
            settings,
            machine: &json!({ "machine": 1 }),
            machine_facts: &json!({ "chip": "x" }),
            now: "2026-12-08T10:00:00Z",
        };
        Control::judged("control.json", envelope, &measure)
    }

    #[test]
    fn a_control_serves_only_its_measure() {
        let settings = json!({ HEAD: "h", REFERENCE: "r", "OTHER": 1 });
        let good = envelope("h", "h", true, "2026-12-08T09:00:00Z");
        assert!(matches!(judged(&good, &settings), Control::Passed { .. }));
        // Its reference is not its head.
        let not_a_control = envelope("h", "r", true, "2026-12-08T09:00:00Z");
        assert!(
            judged(&not_a_control, &settings)
                .missing_because()
                .is_some()
        );
        // It did not pass.
        let failed = envelope("h", "h", false, "2026-12-08T09:00:00Z");
        assert!(judged(&failed, &settings).missing_because().is_some());
        // Another day.
        let old = envelope("h", "h", true, "2026-12-07T09:00:00Z");
        assert!(judged(&old, &settings).missing_because().is_some());
        // Another head.
        let other = json!({ HEAD: "g", REFERENCE: "r", "OTHER": 1 });
        assert!(judged(&good, &other).missing_because().is_some());
        // Another setting.
        let more = json!({ HEAD: "h", REFERENCE: "r", "OTHER": 2 });
        assert!(judged(&good, &more).missing_because().is_some());
        // Another bench.
        let mut elsewhere = good.clone();
        elsewhere["bench"] = json!("ordonnanceur");
        assert!(judged(&elsewhere, &settings).missing_because().is_some());
    }

    #[test]
    fn a_summary_reads_its_values_sorted() {
        let summary = Summary::of(&[3.0, 1.0, 2.0, 4.0, 5.0]);
        assert_eq!(summary.p50, 3.0);
        assert_eq!(summary.min, 1.0);
        assert_eq!(summary.max, 5.0);
        assert_eq!(summary.iqr, 2.0);
    }
}
