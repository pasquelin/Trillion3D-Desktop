//! The reading of the launches, and the rule that decides on the figures
//! (docs/design/ordonnanceur.md, amendment 34, point 30 (e)). For each path and each build, at
//! p50: the median of the values of every lot kept, over every launch of that build, with the
//! interquartile range of those values; at p99: the 99th percentile of each launch, from its own
//! lots, then the median of those percentiles and their interquartile range: the noise of the
//! tail is read in the tail itself, from one launch to the next. The interquartile range is
//! always that of the quantity compared. Between the two builds, the noise rule of bench/shared
//! (DEC-103, `noise_gap`), the resolution of the path (`resolution_ns`, the finest a lot's time
//! is read to: the step of the clock, or the sweep of « steal » when coarser, as the measured
//! program writes it) divided by N: a lot's value is one such reading divided by N, so the case
//! below the resolution is read at that scale. No relative threshold on top (DEC-130). The quantiles are interpolated between the two
//! nearest ranks (`bench_runner::quantile`).
//!
//! A measure decides only after the control « A against A » of its session passed: a run whose
//! two builds hold the same crate, read by the same rule, which must read no gap beyond the
//! noise on any path ([`Control`]).

use bench_runner::{
    Gap, hide_personal, noise_gap, noise_rule_text_with_the_clock, noise_threshold, quantile,
};
use serde_json::{Value, json};

use crate::copies::Build;
use crate::parts::Part;
use crate::settings::{CONTROL, HEAD, REFERENCE};

/// Fixed (math): the quantile of the median, the 50th percentile.
const P50: f64 = 0.5;
/// Fixed (math): the quantile of the 99th percentile.
const P99: f64 = 0.99;
/// Fixed (math): the quantile of the lower quartile.
const Q1: f64 = 0.25;
/// Fixed (math): the quantile of the upper quartile.
const Q3: f64 = 0.75;
/// Fixed (format): the characters of a date (`2026-12-03`) at the head of an RFC 3339 text.
const DAY_CHARS: usize = 10;
/// The settings a control may hold otherwise than its measure: the reference, which is its
/// head, and the file of the control itself (point 30 (e)).
const NOT_COMPARED: &[&str] = &[REFERENCE, CONTROL];
/// Fixed (format): the name of this bench, as the envelope of its results writes it (`bench`).
pub const BENCH: &str = "ordonnanceur";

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

    /// What this launch says of its paths, for the result: each path's summary (its `p99_ns`
    /// is the 99th percentile of this launch the rule reads), and its lot refused.
    pub fn written(&self, paths: &[String]) -> Value {
        let read: Vec<Value> = paths
            .iter()
            .map(|path| {
                let one = self.path(path);
                json!({
                    "path": path,
                    "units_per_lot": one.map(|p| p["units_per_lot"].clone()),
                    "resolution_ns": one.map(|p| p["resolution_ns"].clone()),
                    "summary": Summary::of(&self.values(path)).written(),
                    "refused": one.map(|p| p["refused"].clone()),
                    "table": one.map(|p| p["table"].clone()),
                    "scheduler_config": one.map(|p| p["scheduler_config"].clone()),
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

/// The settings in force of the scheduler of each build, as its launches wrote them for every
/// path (`scheduler_config`, every setting, those the bench changes and those left at the
/// default of the crate built): the distinct ones of each build, and whether the two builds ran
/// with the same, which the bench, where only the crate changes, expects.
pub fn scheduler_configs(launches: &[Launch]) -> Value {
    let of = |build: Build| -> Vec<Value> {
        let mut seen: Vec<Value> = Vec::new();
        let written = launches
            .iter()
            .filter(|l| l.build == build)
            .filter_map(|l| l.output["result"]["paths"].as_array())
            .flatten()
            .map(|p| p["scheduler_config"].clone());
        for config in written {
            if !seen.contains(&config) {
                seen.push(config);
            }
        }
        seen
    };
    let (head, reference) = (of(Build::Head), of(Build::Reference));
    json!({
        "same_in_both_builds": head == reference,
        "head": head,
        "reference": reference,
    })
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

/// What reading `path` on the launches of some builds finds: why it cannot be read, its units N
/// when every launch gives one and the same, and its resolution, the largest `resolution_ns` the
/// launches wrote for it (the finest a lot's time is read to: the step of the clock, or more for
/// a path read by sweeps, the one source of it).
struct Reading {
    blocked: Vec<String>,
    units: Option<u64>,
    resolution: Option<f64>,
}

impl Reading {
    /// The resolution of one unit: the resolution divided by N, when both are read.
    fn tick(&self) -> Option<f64> {
        Some(self.resolution? / self.units? as f64)
    }
}

/// Reads `path` on the launches of `builds`: blocked by a launch that did not play it, a lot
/// refused, a build without a lot kept, units that differ or none, a resolution not written;
/// with `rest`, by a launch of those builds not at rest too (the decision says that one itself
/// for the paths it reads).
fn blocked_on(launches: &[Launch], path: &str, builds: &[Build], rest: bool) -> Reading {
    let mut blocked = Vec::new();
    let mut units = Vec::new();
    let mut resolution: Option<f64> = None;
    let mut resolution_missing = false;
    let mut kept = Vec::new();
    for launch in launches.iter().filter(|l| builds.contains(&l.build)) {
        let (rank, build) = (launch.rank, launch.build.name());
        if rest && !launch.not_at_rest.is_empty() {
            blocked.push(format!(
                "launch {rank} ({build}) not at rest: {}",
                launch.not_at_rest.join("; ")
            ));
        }
        match launch.path(path) {
            None => blocked.push(format!("launch {rank} ({build}) did not play {path}")),
            Some(one) => {
                if !one["refused"].is_null() {
                    blocked.push(format!(
                        "launch {rank} ({build}) refused a lot of {path}: {}",
                        one["refused"]
                    ));
                }
                if let Some(n) = one["units_per_lot"].as_u64()
                    && !units.contains(&n)
                {
                    units.push(n);
                }
                match one["resolution_ns"].as_f64() {
                    Some(r) => resolution = Some(resolution.map_or(r, |was| was.max(r))),
                    None => resolution_missing = true,
                }
                // A value kept, as `Side::of` counts it.
                if !kept.contains(&launch.build) && !launch.values(path).is_empty() {
                    kept.push(launch.build);
                }
            }
        }
    }
    for &build in builds {
        if !kept.contains(&build) {
            blocked.push(format!("no lot of {path} kept for the {}", build.name()));
        }
    }
    let n = match units.as_slice() {
        [n] if *n > 0 => Some(*n),
        _ => {
            blocked.push(format!(
                "the units of a lot of {path} differ or are none: {units:?}"
            ));
            None
        }
    };
    let resolution = resolution.filter(|_| !resolution_missing);
    // A launch that played the path without writing it; one that did not play it is said above.
    if resolution_missing {
        blocked.push(format!("the resolution of a lot of {path} was not read"));
    }
    Reading {
        blocked,
        units: n,
        resolution,
    }
}

/// The reading of one path over every launch: its two sides and the rule at p50 and p99, or why
/// it cannot be read.
pub fn read_path(launches: &[Launch], path: &str) -> Value {
    let reading = blocked_on(launches, path, Build::BOTH, false);
    let head = Side::of(launches, path, Build::Head);
    let reference = Side::of(launches, path, Build::Reference);
    let mut written = json!({
        "path": path,
        "units_per_lot": reading.units,
        "resolution_ns": reading.resolution,
        "head": head.written(),
        "reference": reference.written(),
    });
    match reading.tick() {
        Some(tick) if reading.blocked.is_empty() => {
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
            written["not_read_because"] = json!(reading.blocked);
        }
    }
    written
}

/// What the rule knows of the control « A against A » of the session (point 30 (e)).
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

/// What a measure keeps of the result `envelope` of its control, in its own result: the file
/// of the control lives in the raw folder and goes with it once the result is versed, so the
/// result holds what its decision rests on: the control's date, its commit of the bench, its
/// heads, its decision, and for each path its readings at p50 and at p99.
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

/// The day of a date in RFC 3339 (`2026-12-03` of `2026-12-03T08:00:00Z`); none when it is too
/// short to hold one.
fn day_of(date: &str) -> Option<&str> {
    date.get(..DAY_CHARS)
}

/// Why the result `envelope` of a control does not serve the measure, empty when it does: it is
/// not a result of this bench; the machine side set its run aside (`integrity_problems`); it
/// does not say « control passed », or its run was not at rest;
/// its reference is not its head; one of its settings differs from the measure's, but those of
/// [`NOT_COMPARED`] (its head among them: another head); the settings of its machine side differ;
/// it is not of the measure's day; it ran at another commit of the bench; it ran on another
/// machine. What the measure reads in clear (its settings, those of its machine side, its
/// machine) is compared under the mask its result is written with
/// (docs/design/ordonnanceur.md, amendment 34, point 36).
fn control_refusals(envelope: &Value, measure: &Measure) -> Vec<String> {
    let mut why = Vec::new();
    let mut written = |value: &Value| {
        as_written(value).unwrap_or_else(|e| {
            why.push(e);
            Value::Null
        })
    };
    // Every value of the measure compared with the envelope goes under the envelope's mask, the
    // texts as much as the objects: a commit or a date holds what a user's name may be made of.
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
        // Neither its reference nor any setting can be read: one reason, not one per setting.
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

/// Why the settings by variable of a control, `its`, do not serve the measure's, `settings`:
/// its reference is not its head; a setting differs, but those of [`NOT_COMPARED`] (its head
/// among them: another head).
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

/// The rule of point 30 (e) over the paths read and the launches, `control` what is known of
/// the control of the session: issue 3 when a launch was not at rest or a path could not be read
/// (a lot refused among them), whatever else; then, for the control itself, issue 3, « control
/// passed » when no path reads a gap beyond the noise, at p50 nor at p99, slower nor faster, or
/// the paths where it fails; then, for a measure, issue 3 without a passed control; then issue 2
/// when the head is slower beyond the noise on a path at least, at p50 or p99; then issue 3 when
/// a gap is below the clock's resolution; issue 1 otherwise.
pub fn decide(part: Part, paths: &[Value], launches: &[Launch], control: &Control) -> Value {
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
                "issue {UNDECIDED}: the bench does not decide ({}); run it again (point 30 (e))",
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
             may follow, its file named by T3DD_ORDONNANCEUR_CONTROL"
                .to_owned()
        } else {
            format!(
                "the control fails on {}: the rule does not hold on this machine today; the \
                 measure is not played (machine at rest again, or N raised)",
                failed.join(", ")
            )
        };
        (
            UNDECIDED,
            format!(
                "issue {UNDECIDED}: both builds hold the same crate t3dd_tasks, a control « A \
                 against A », which compares nothing; {read} (point 30 (e))"
            ),
        )
    } else if let Some(because) = control.missing_because() {
        (
            UNDECIDED,
            format!(
                "issue {UNDECIDED}: no passed control « A against A » of this session \
                 ({because}); the measure decides only after one (point 30 (e))"
            ),
        )
    } else if !slower.is_empty() {
        (SLOWER, loss_words(part, &slower))
    } else if !clock.is_empty() {
        (
            UNDECIDED,
            format!(
                "issue {UNDECIDED}: below the clock's resolution on {}: the bench does not \
                 decide; run it again with N raised (point 30 (e))",
                clock.join(", ")
            ),
        )
    } else {
        (NOT_SLOWER, not_slower_words(part, &faster))
    };
    // Faster beyond the noise is read only at issue 1: elsewhere the paths faster say nothing a
    // reader may act on.
    let faster_written: &[String] = if issue == NOT_SLOWER { &faster } else { &[] };
    json!({
        "issue": issue,
        "words": words,
        "control": written_control,
        "part": part.name(),
        "head_faster_on": faster_written,
    })
}

/// The words of issue 2 for the part `part`, the head slower on `slower`.
fn loss_words(part: Part, slower: &[String]) -> String {
    match part.change() {
        None => format!(
            "issue {SLOWER}: the head is slower beyond the noise on {}: a loss; the lot does not \
             merge, its fire is restructured, its machine code read again, and the bench run \
             again (point 30 (e))",
            slower.join(", ")
        ),
        Some(change) => format!(
            "issue {SLOWER}: the head is slower beyond the noise on {}: {change} is a loss there \
             (DEC-080); it is not kept as it is: the head is read again, and the bench run again",
            slower.join(", ")
        ),
    }
}

/// The words of issue 1 for the part `part`, the head faster on `faster`: its change pays only
/// when one of the paths that prove it (`Part::proves`) is among them.
fn not_slower_words(part: Part, faster: &[String]) -> String {
    let proving: Vec<&String> = faster.iter().filter(|p| part.proves(p)).collect();
    match part.change() {
        None => format!(
            "issue {NOT_SLOWER}: the head is not slower beyond the noise on any path, at p50 nor \
             at p99 (in the noise, or faster): for the fire of a timer, « the same instructions \
             on return » reads « not slower, measured » (point 30 (e))"
        ),
        Some(change) if !proving.is_empty() => format!(
            "issue {NOT_SLOWER}: the head is not slower beyond the noise on any path, at p50 nor \
             at p99, and faster beyond it on {}: {change} pays, measured on this machine",
            faster.join(", ")
        ),
        Some(change) if !faster.is_empty() => format!(
            "issue {NOT_SLOWER}: the head is not slower beyond the noise on any path, at p50 nor \
             at p99, and faster on {}, which does not tell whether {change} pays: no path that \
             proves it is faster ({})",
            faster.join(", "),
            part.proving_paths()
        ),
        Some(change) => format!(
            "issue {NOT_SLOWER}: the head is neither slower nor faster beyond the noise on any \
             path, at p50 nor at p99: {change} gains nothing measured on this machine; it stays \
             written, not coded (amendment 43 point 3)"
        ),
    }
}

/// The reading of two paths of the same build, `first` against `second` (`Part::contrasts`):
/// for each build, at p50 and p99, by the same rule as the head against the reference, the
/// coarser resolution of one unit of the two (resolution divided by N), the more prudent;
/// `first` is read slower when its value passes the second's beyond the noise. Not read, with
/// why, when either path is not read on that build (a launch not at rest, said once for the
/// pair; a lot refused, a path not played, no lot kept, units that differ, a resolution not
/// written). A contrast never changes the issue: it
/// bounds, on the code of a build, what a change not yet written may gain.
pub fn contrasts(pairs: &[(String, String)], launches: &[Launch]) -> Vec<Value> {
    let mut read = Vec::new();
    for (first, second) in pairs {
        for &build in Build::BOTH {
            let (a, b) = (
                Side::of(launches, first, build),
                Side::of(launches, second, build),
            );
            // A launch not at rest is said once for the pair, with the first path.
            let (one, other) = (
                blocked_on(launches, first, &[build], true),
                blocked_on(launches, second, &[build], false),
            );
            let ticks = (one.tick(), other.tick());
            let mut blocked = one.blocked;
            blocked.extend(other.blocked);
            let mut written = json!({
                "first": first,
                "second": second,
                "build": build.name(),
                "first_side": a.written(),
                "second_side": b.written(),
            });
            match ticks {
                (Some(ta), Some(tb)) if blocked.is_empty() => {
                    let tick = ta.max(tb);
                    let at = |x: (f64, f64), y: (f64, f64)| {
                        let gap = noise_gap(x, y, Some(tick));
                        json!({
                            "first_ns": x.0,
                            "first_iqr_ns": x.1,
                            "second_ns": y.0,
                            "second_iqr_ns": y.1,
                            "threshold_ns": noise_threshold(x.1, y.1),
                            "tick_ns": tick,
                            "verdict": gap.words("the first is faster", "the first is slower"),
                            "first_slower": gap == Gap::SecondLower,
                            "first_faster": gap == Gap::FirstLower,
                            "below_the_clock": gap == Gap::BelowTheClock,
                        })
                    };
                    written["p50"] = at((a.all.p50, a.all.iqr), (b.all.p50, b.all.iqr));
                    written["p99"] = at((a.tail.p50, a.tail.iqr), (b.tail.p50, b.tail.iqr));
                }
                _ => {
                    written["not_read_because"] = json!(blocked);
                }
            }
            read.push(written);
        }
    }
    read
}

/// The rule as the result writes it: the common text, then what is this bench's own.
pub fn noise_rule() -> String {
    format!(
        "{}; the step given is the largest resolution the launches wrote for the path (the step of the \
         clock, or the sweep of « steal » when coarser), divided by the units N of a lot (its fires, its bound nodes, its batches, its tasks; per \
         poster for « retake »); the head is first, the reference second; at p50, the \
         median of all the values of a build with their interquartile range; at p99, the median \
         of the 99th percentiles of the executions of a build, each from its own lots, with the \
         interquartile range of those percentiles; no relative threshold (DEC-130)",
        noise_rule_text_with_the_clock()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixed (test): the step of the clock of the machine of the moment, 24 MHz.
    const STEP: f64 = 41.67;
    /// Fixed (test): N, the fires of a lot.
    const FIRES: u64 = 1000;
    /// Fixed (test): the launches of each build.
    const EXECUTIONS: u64 = 10;
    /// Fixed (test): the middle of the lots, in ns per fire.
    const MIDDLE: f64 = 30.0;
    /// Fixed (test): the step between the ten levels of the middle of the lots: an
    /// interquartile range of all the lots of five of them.
    const LEVEL: f64 = 1e-5;
    /// Fixed (test): the most a lot of the tail is lengthened by, a share of the middle: 2 %.
    const MOST_TAIL: f64 = 0.02;

    /// A launch of `build` that played `one-shot` with `values`, refused or not.
    fn launch(rank: u64, build: Build, values: &[f64], refused: bool) -> Launch {
        Launch {
            rank,
            build,
            output: json!({ "result": {
                "clock_step_ns": STEP,
                "paths": [{
                    "path": "one-shot",
                    "units_per_lot": FIRES,
                    "resolution_ns": STEP,
                    "values": values,
                    "refused": if refused { json!({ "lot": 0, "expected": FIRES, "counted": FIRES - 1 }) } else { Value::Null },
                    "table": {},
                    "scheduler_config": format!("{} build", build.name()),
                }],
            }}),
            not_at_rest: Vec::new(),
        }
    }

    /// The 100 lots of one launch: the middle at `around`, on ten levels; the last lot, 1 % of
    /// them, lengthened by the share `tail` of the middle (none at 0).
    fn lots(around: f64, tail: f64) -> Vec<f64> {
        (0..100)
            .map(|i| {
                if i == 99 {
                    around * (1.0 + tail)
                } else {
                    around + f64::from(i % 10) * LEVEL
                }
            })
            .collect()
    }

    /// The launches of a run, the two builds in turn: launch `e` of the head plays
    /// `head(e)`, launch `e` of the reference `reference(e)`.
    fn run(head: impl Fn(u64) -> Vec<f64>, reference: impl Fn(u64) -> Vec<f64>) -> Vec<Launch> {
        (0..EXECUTIONS)
            .flat_map(|e| {
                [
                    launch(2 * e, Build::Reference, &reference(e), false),
                    launch(2 * e + 1, Build::Head, &head(e), false),
                ]
            })
            .collect()
    }

    /// The share execution `e` lengthens its tail by, from 0 to `MOST_TAIL`, `shift` tenths of
    /// the range further: the same deterministic rule, a different share in each execution.
    fn tail_share(e: u64, shift: u64) -> f64 {
        MOST_TAIL * (e + shift) as f64 / EXECUTIONS as f64
    }

    fn passed() -> Control {
        Control::Passed {
            file: "control.json".to_owned(),
            kept: Value::Null,
        }
    }

    fn decision(launches: &[Launch], control: &Control) -> Value {
        let paths = vec![read_path(launches, "one-shot")];
        decide(Part::Fire, &paths, launches, control)
    }

    fn decided(launches: &[Launch]) -> u64 {
        decision(launches, &passed())["issue"].as_u64().unwrap_or(0)
    }

    /// Both builds drawn from the same rule: the middle of the lots equal, and in each execution
    /// 1 % of the lots lengthened by a share from 0 to 2 %, different from one execution to the
    /// next and between the builds. The tail's noise is read from the tail: issue 1.
    #[test]
    fn a_tail_noise_shared_by_both_builds_is_not_a_loss() {
        let launches = run(
            |e| lots(MIDDLE, tail_share(e, 1)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        let path = read_path(&launches, "one-shot");
        assert_eq!(path["p50"]["verdict"], json!("in the noise"), "{path}");
        assert_eq!(path["p99"]["verdict"], json!("in the noise"), "{path}");
        assert_eq!(
            path["head"]["p99_of_each_execution_ns"]
                .as_array()
                .map(Vec::len),
            Some(10)
        );
        assert_eq!(decided(&launches), NOT_SLOWER);
    }

    /// The middle equal; in each execution of the head, the tail lengthened by far more than the
    /// factor of the noise times the interquartile range of the 99th percentiles: issue 2.
    #[test]
    fn a_head_slower_at_p99_only_is_issue_2() {
        let launches = run(
            |e| lots(MIDDLE, tail_share(e, 0) + MOST_TAIL * 5.0),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        let path = read_path(&launches, "one-shot");
        assert_eq!(path["p50"]["head_slower"], json!(false), "{path}");
        assert_eq!(path["p99"]["head_slower"], json!(true), "{path}");
        assert_eq!(decided(&launches), SLOWER);
    }

    /// The same crate on both sides is the control: the same values pass it, issue 3; the tail
    /// of one side lengthened fails it on the path, named, issue 3, never 2.
    #[test]
    fn a_control_of_the_noise_tells_whether_the_rule_holds() {
        let same = run(
            |e| lots(MIDDLE, tail_share(e, 0)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        let held = decision(&same, &Control::ThisRun);
        assert_eq!(held["issue"], json!(UNDECIDED), "{held}");
        assert_eq!(held["control"]["passed"], json!(true), "{held}");
        let longer = run(
            |e| lots(MIDDLE, tail_share(e, 0) + MOST_TAIL * 5.0),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        let failed = decision(&longer, &Control::ThisRun);
        assert_eq!(failed["issue"], json!(UNDECIDED), "{failed}");
        assert_eq!(failed["control"]["passed"], json!(false), "{failed}");
        assert_eq!(
            failed["control"]["failed_on"],
            json!(["one-shot (the head slower)"])
        );
    }

    /// The settings of a measure by variable, its reference `reference`.
    fn measure(reference: &str) -> Value {
        json!({
            HEAD: "h",
            REFERENCE: reference,
            CONTROL: "control.json",
            "T3DD_ORDONNANCEUR_LOTS": 500,
        })
    }

    /// Fixed (test): the commit of the bench of the measure.
    const BENCH_COMMIT: &str = "b";
    /// Fixed (test): the start of the measure.
    const NOW: &str = "2026-12-03T10:00:00Z";

    /// The settings of the machine side, the same for the measure and its control.
    fn machine() -> Value {
        json!({ "noise_iqr_permille": 2000 })
    }

    /// The machine the measure runs on, as `machine_facts` reads it.
    fn facts() -> Value {
        json!({ "model": "Mac14,6", "chip": "Apple M2 Max", "os": { "version": "27.0" } })
    }

    /// `envelope` of a control judged against the measure of reference `r` run at the commit of
    /// the bench `commit` on `facts`.
    fn judged_at(envelope: &Value, commit: &str, facts: &Value) -> Control {
        let (settings, machine) = (measure("r"), machine());
        let measure = Measure {
            commit,
            settings: &settings,
            machine: &machine,
            machine_facts: facts,
            now: NOW,
        };
        Control::judged("control.json", envelope, &measure)
    }

    /// `envelope` of a control judged against the measure of reference `r` run on `facts`.
    fn judged_on(envelope: &Value, facts: &Value) -> Control {
        judged_at(envelope, BENCH_COMMIT, facts)
    }

    /// `envelope` of a control judged against the measure of reference `r`, on its machine.
    fn judged(envelope: &Value) -> Control {
        judged_on(envelope, &facts())
    }

    /// Whether the control `envelope` lets the net loss decide: issue 2 when it serves, 3 when
    /// it does not.
    fn issue_after(envelope: &Value) -> Value {
        let control = judged(envelope);
        decision(&loss(), &control)["issue"].clone()
    }

    /// The net loss the measures of these tests read: issue 2 when a control serves.
    fn loss() -> Vec<Launch> {
        run(
            |e| lots(MIDDLE + 1.0, tail_share(e, 0)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        )
    }

    /// The result of a control of the head `head`, passed or not, of the day `date`, at the
    /// commit of the bench of the measure.
    fn control_file(head: &str, passed: bool, date: &str) -> Value {
        json!({
            "bench": "ordonnanceur",
            "commit": BENCH_COMMIT,
            "integrity_problems": [],
            "machine_at_rest": true,
            "date_utc": date,
            "settings": machine(),
            "machine": facts(),
            "bench_settings": { "settings_by_variable": {
                HEAD: head,
                REFERENCE: head,
                CONTROL: Value::Null,
                "T3DD_ORDONNANCEUR_LOTS": 500,
            }},
            "result": {
                "decision": { "control": { "passed": passed }, "words": "" },
                "paths": [{
                    "path": "one-shot",
                    "p50": { "verdict": "in the noise" },
                    "p99": { "verdict": "in the noise" },
                    "head": {},
                }],
            },
        })
    }

    /// A net loss decides nothing without a passed control of the same head and settings, the
    /// reference set aside: issue 3; after one, issue 2.
    #[test]
    fn a_measure_without_a_passed_control_does_not_decide() {
        let loss = loss();
        assert_eq!(
            decision(&loss, &Control::unset())["issue"],
            json!(UNDECIDED)
        );
        let failed = judged(&control_file("h", false, "2026-12-03T08:00:00Z"));
        assert_eq!(decision(&loss, &failed)["issue"], json!(UNDECIDED));
        let other_head = judged(&control_file("g", true, "2026-12-03T08:00:00Z"));
        assert_eq!(decision(&loss, &other_head)["issue"], json!(UNDECIDED));
        let other_day = judged(&control_file("h", true, "2026-12-02T23:00:00Z"));
        assert_eq!(decision(&loss, &other_day)["issue"], json!(UNDECIDED));
        let good = judged(&control_file("h", true, "2026-12-03T08:00:00Z"));
        assert!(matches!(good, Control::Passed { .. }), "{good:?}");
        let decided = decision(&loss, &good);
        assert_eq!(decided["issue"], json!(SLOWER), "{decided}");
    }

    /// Why a control is missing is said once: the variable unset named once in the decision;
    /// a file without settings by variable gives one reason, not one per setting.
    #[test]
    fn a_missing_control_is_said_once() {
        let words = decision(&loss(), &Control::unset())["words"].to_string();
        assert_eq!(
            words.matches("T3DD_ORDONNANCEUR_CONTROL").count(),
            1,
            "{words}"
        );
        let mut bare = control_file("h", true, "2026-12-03T08:00:00Z");
        bare["bench_settings"] = json!({});
        let Control::Missing { why, .. } = judged(&bare) else {
            panic!("a control without settings by variable served");
        };
        assert_eq!(why, ["it writes no settings by variable"]);
    }

    /// A measure's result holds what its control said, not only the name of a file that goes
    /// with the raw folder: the control's date, commit, decision and readings by path.
    #[test]
    fn a_measure_keeps_its_control_whole() {
        let date = "2026-12-03T08:00:00Z";
        let good = judged(&control_file("h", true, date));
        let written = decision(&loss(), &good)["control"].clone();
        assert_eq!(written["accepted"], json!(true), "{written}");
        let kept = &written["control"];
        assert_eq!(kept["date_utc"], json!(date), "{written}");
        assert_eq!(kept["commit"], json!(BENCH_COMMIT));
        assert_eq!(kept["decision"]["control"]["passed"], json!(true));
        assert_eq!(
            kept["paths"],
            json!([{
                "path": "one-shot",
                "p50": { "verdict": "in the noise" },
                "p99": { "verdict": "in the noise" },
            }])
        );
    }

    /// A control that ran at another commit of the bench checked another rule: it does not
    /// serve, issue 3.
    #[test]
    fn a_control_of_another_commit_of_the_bench_does_not_serve() {
        let mut other = control_file("h", true, "2026-12-03T08:00:00Z");
        other["commit"] = json!("a");
        let control = judged(&other);
        assert_eq!(
            decision(&loss(), &control)["issue"],
            json!(UNDECIDED),
            "{control:?}"
        );
    }

    /// A good control with `field` (a path of keys) set to `value`.
    fn control_with(field: &[&str], value: Value) -> Value {
        let mut control = control_file("h", true, "2026-12-03T08:00:00Z");
        let mut at = &mut control;
        for key in field {
            at = &mut at[*key];
        }
        *at = value;
        control
    }

    /// (3) The result of another bench has neither this rule nor these paths: it does not
    /// serve, issue 3.
    #[test]
    fn a_result_of_another_bench_does_not_serve() {
        let other = control_with(&["bench"], json!("prep-ordonnanceur"));
        assert_eq!(issue_after(&other), json!(UNDECIDED));
    }

    /// (7) A control whose run the machine side says was not at rest decides nothing, even
    /// « passed »: issue 3.
    #[test]
    fn a_control_not_at_rest_does_not_serve() {
        let busy = control_with(&["machine_at_rest"], json!(false));
        assert_eq!(issue_after(&busy), json!(UNDECIDED));
    }

    /// (9) A run whose reference is another commit than its head is not a control for a
    /// measure, even with the measure's head: issue 3.
    #[test]
    fn a_control_whose_reference_is_not_its_head_does_not_serve() {
        let other = control_with(
            &["bench_settings", "settings_by_variable", REFERENCE],
            json!("r"),
        );
        assert_eq!(issue_after(&other), json!(UNDECIDED));
    }

    /// (10) A control at another setting than the measure's, the head the same, checked another
    /// rule: issue 3.
    #[test]
    fn a_control_at_another_setting_does_not_serve() {
        let other = control_with(
            &[
                "bench_settings",
                "settings_by_variable",
                "T3DD_ORDONNANCEUR_LOTS",
            ],
            json!(400),
        );
        assert_eq!(issue_after(&other), json!(UNDECIDED));
    }

    /// (11) A control at other settings of the machine side (a wider noise factor) checked
    /// another rule: issue 3.
    #[test]
    fn a_control_at_other_machine_side_settings_does_not_serve() {
        let wider = control_with(&["settings", "noise_iqr_permille"], json!(3000));
        assert_eq!(issue_after(&wider), json!(UNDECIDED));
    }

    /// (13) A control that ran on another machine proves the rule holds there, not here: it
    /// does not serve, issue 3.
    #[test]
    fn a_control_of_another_machine_does_not_serve() {
        let good = control_file("h", true, "2026-12-03T08:00:00Z");
        assert_eq!(issue_after(&good), json!(SLOWER));
        let mut other = good.clone();
        other["machine"]["chip"] = json!("Apple M4 Pro");
        assert_eq!(issue_after(&other), json!(UNDECIDED));
    }

    /// (13) The machine the measure reads in clear is compared under the mask the control's
    /// envelope was written with: a value that holds the home folder serves, masked on one side
    /// and in clear on the other.
    #[test]
    fn the_machine_is_compared_under_the_mask_of_the_result() {
        let Ok(home) = std::env::var("HOME") else {
            panic!("HOME is not set: the mask of the result cannot be tried");
        };
        let mut here = facts();
        here["model"] = json!(format!("{home}/Mac14,6"));
        let mut control = control_file("h", true, "2026-12-03T08:00:00Z");
        control["machine"] = serde_json::from_str(&hide_personal(&here.to_string()))
            .unwrap_or_else(|e| panic!("{e}"));
        assert_ne!(control["machine"], here, "the mask hid nothing");
        let judged = judged_on(&control, &here);
        assert_eq!(
            decision(&loss(), &judged)["issue"],
            json!(SLOWER),
            "{judged:?}"
        );
    }

    /// (3), (4), (12) A user's name made of hexadecimal letters stands in a commit: the envelope
    /// of the control writes that commit masked, the measure reads it in clear; compared under
    /// the same mask, the control of the same commit serves.
    #[test]
    fn a_commit_that_holds_the_user_s_name_is_compared_under_the_mask() {
        let Ok(user) = std::env::var("USER") else {
            panic!("USER is not set: the mask of the result cannot be tried");
        };
        let commit = format!("0a{user}f1");
        let mut control = control_file("h", true, "2026-12-03T08:00:00Z");
        control["commit"] = json!(hide_personal(&commit));
        assert_ne!(control["commit"], json!(commit), "the mask hid nothing");
        let judged = judged_at(&control, &commit, &facts());
        assert_eq!(
            decision(&loss(), &judged)["issue"],
            json!(SLOWER),
            "{judged:?}"
        );
    }

    /// A control the machine side set aside (`failed.json`: the commit or the tree changed
    /// during its run) decides nothing, even passed and at rest: issue 3.
    #[test]
    fn a_control_set_aside_by_the_machine_side_does_not_serve() {
        let mut set_aside = control_file("h", true, "2026-12-03T08:00:00Z");
        set_aside["integrity_problems"] = json!(["the working tree changed during the run"]);
        let control = judged(&set_aside);
        assert_eq!(
            decision(&loss(), &control)["issue"],
            json!(UNDECIDED),
            "{control:?}"
        );
    }

    /// The settings in force of the scheduler of each build are written, once each, and whether
    /// the builds ran with the same; each launch writes its own.
    #[test]
    fn the_settings_of_each_build_s_scheduler_are_written() {
        let launches = loss();
        let configs = scheduler_configs(&launches);
        assert_eq!(configs["head"], json!(["head build"]), "{configs}");
        assert_eq!(configs["reference"], json!(["reference build"]));
        assert_eq!(configs["same_in_both_builds"], json!(false));
        let written = launches[0].written(&["one-shot".to_owned()]);
        assert_eq!(
            written["paths"][0]["scheduler_config"],
            json!("reference build")
        );
    }

    #[test]
    fn a_summary_reads_its_values_sorted() {
        let s = Summary::of(&[5.0, 1.0, 3.0, 2.0, 4.0]);
        assert_eq!((s.p50, s.iqr, s.count), (3.0, 2.0, 5));
        assert_eq!((s.min, s.max), (1.0, 5.0));
        // None: every figure but the count written `null`, never 0.
        let written = Summary::of(&[]).written();
        assert_eq!(written["count"], json!(0));
        for figure in ["p50_ns", "p99_ns", "iqr_ns", "min_ns", "max_ns"] {
            assert_eq!(written[figure], json!(null), "{figure}");
        }
    }

    /// The same values on both sides: in the noise, issue 1.
    #[test]
    fn the_same_figures_on_both_sides_are_issue_1() {
        let launches = run(
            |e| lots(MIDDLE, tail_share(e, 0)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        assert_eq!(decided(&launches), NOT_SLOWER);
    }

    /// The head faster beyond the noise: issue 1 too.
    #[test]
    fn a_faster_head_is_issue_1() {
        let launches = run(
            |e| lots(MIDDLE, tail_share(e, 0)),
            |e| lots(MIDDLE + 1.0, tail_share(e, 0)),
        );
        let path = read_path(&launches, "one-shot");
        assert_eq!(path["p50"]["verdict"], json!("the head is faster"));
        assert_eq!(decided(&launches), NOT_SLOWER);
    }

    /// The head slower beyond the noise in the middle: issue 2.
    #[test]
    fn a_slower_head_is_issue_2() {
        let launches = run(
            |e| lots(MIDDLE + 1.0, tail_share(e, 0)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        assert_eq!(decided(&launches), SLOWER);
        let path = read_path(&launches, "one-shot");
        assert_eq!(path["p50"]["verdict"], json!("the head is slower"));
    }

    /// A lot refused, or a launch not at rest, decides nothing, even beside a loss: issue 3.
    #[test]
    fn a_lot_refused_or_a_launch_not_at_rest_is_issue_3() {
        let mut refused = run(
            |e| lots(MIDDLE + 1.0, tail_share(e, 0)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        refused.push(launch(99, Build::Head, &lots(MIDDLE, 0.0), true));
        assert_eq!(decided(&refused), UNDECIDED);
        let mut busy = run(
            |e| lots(MIDDLE + 1.0, tail_share(e, 0)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        busy[0].not_at_rest.push("the load".to_owned());
        assert_eq!(decided(&busy), UNDECIDED);
        assert_eq!(
            decided(&[launch(0, Build::Head, &lots(MIDDLE, 0.0), false)]),
            UNDECIDED
        );
    }

    /// Both ranges zero and the values under 1.5 steps of N apart: below the clock, issue 3.
    #[test]
    fn a_gap_below_the_clock_is_issue_3() {
        let launches = run(|_| vec![30.05; 100], |_| vec![30.0; 100]);
        // 41.67 ns over 1 000 fires: 0.042 ns a step; 0.05 is under 1.5 steps.
        assert_eq!(decided(&launches), UNDECIDED);
        let path = read_path(&launches, "one-shot");
        assert_eq!(path["below_the_clock"], json!(true));
    }

    /// A path read no finer than a sweep (« steal ») is judged at its resolution, not at the step
    /// of the clock: a gap that passes the step divided by N stays under the sweep divided by N.
    #[test]
    fn a_path_is_judged_at_its_own_resolution() {
        // 1 ns a unit apart, both ranges zero: read beyond the noise at the step of the clock.
        let at_the_clock = run(|_| vec![31.0; 100], |_| vec![30.0; 100]);
        assert_eq!(
            read_path(&at_the_clock, "one-shot")["head_slower"],
            json!(true)
        );
        // Read within 1 ms a lot of 1 000 units: 1 000 ns a unit; the same gap is below it.
        let mut swept = at_the_clock;
        for launch in &mut swept {
            launch.output["result"]["paths"][0]["resolution_ns"] = json!(1e6);
        }
        let path = read_path(&swept, "one-shot");
        assert_eq!(path["below_the_clock"], json!(true), "{path}");
        assert_eq!(path["resolution_ns"], json!(1e6));
    }

    /// A launch of `build` that played two paths, `slow` and `fast`, with their values.
    fn two_paths(rank: u64, build: Build, slow: &[f64], fast: &[f64]) -> Launch {
        let path = |name: &str, values: &[f64]| {
            json!({
                "path": name,
                "units_per_lot": FIRES,
                "resolution_ns": STEP,
                "values": values,
                "refused": Value::Null,
                "table": {},
                "scheduler_config": "",
            })
        };
        Launch {
            rank,
            build,
            output: json!({ "result": {
                "clock_step_ns": STEP,
                "paths": [path("inbox-waiting", slow), path("inbox-away", fast)],
            }}),
            not_at_rest: Vec::new(),
        }
    }

    /// Two paths of the same build compared: the first slower beyond the noise is read so on each
    /// build; a path without values is not read.
    #[test]
    fn a_contrast_reads_two_paths_of_one_build() {
        let launches: Vec<Launch> = (0..EXECUTIONS)
            .flat_map(|e| {
                [
                    two_paths(
                        2 * e,
                        Build::Reference,
                        &lots(MIDDLE + 5.0, 0.0),
                        &lots(MIDDLE, 0.0),
                    ),
                    two_paths(
                        2 * e + 1,
                        Build::Head,
                        &lots(MIDDLE + 5.0, 0.0),
                        &lots(MIDDLE, 0.0),
                    ),
                ]
            })
            .collect();
        let pairs = vec![("inbox-waiting".to_owned(), "inbox-away".to_owned())];
        let read = contrasts(&pairs, &launches);
        assert_eq!(read.len(), 2);
        for one in &read {
            assert_eq!(one["p50"]["first_slower"], json!(true), "{one}");
            assert_eq!(one["p99"]["first_slower"], json!(true), "{one}");
        }
        let missing = vec![("inbox-waiting".to_owned(), "bound-nodes".to_owned())];
        let read = contrasts(&missing, &launches);
        assert!(read.iter().all(|one| one["not_read_because"].is_array()));
        // A resolution not written: not read.
        let mut unread = launches;
        unread[0].output["result"]["paths"][0]["resolution_ns"] = Value::Null;
        let read = contrasts(&pairs, &unread);
        assert!(read[0]["not_read_because"].is_array(), "{}", read[0]);
        // The other build still reads: only the launch without it is blocked.
        assert!(read[1]["not_read_because"].is_null(), "{}", read[1]);
        assert_eq!(read[1]["p50"]["first_slower"], json!(true), "{}", read[1]);
    }

    /// A part other than « fire » says whether its change pays: faster beyond the noise, or in
    /// the noise, which leaves it written and not coded; a loss names its paths.
    #[test]
    fn a_part_says_whether_its_change_pays() {
        let faster = run(
            |e| lots(MIDDLE - 1.0, tail_share(e, 1)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        // Faster on a path that does not prove the change: it does not tell.
        let paths = vec![read_path(&faster, "one-shot")];
        let decision = decide(Part::Grain, &paths, &faster, &passed());
        assert_eq!(decision["issue"], json!(NOT_SLOWER));
        assert_eq!(decision["head_faster_on"], json!(["one-shot"]));
        assert!(
            decision["words"]
                .as_str()
                .is_some_and(|w| w.contains("does not tell"))
        );
        // Faster on the path that proves it: it pays.
        let proving = renamed(faster, "fine-grain");
        let paths = vec![read_path(&proving, "fine-grain")];
        let decision = decide(Part::Grain, &paths, &proving, &passed());
        assert!(
            decision["words"]
                .as_str()
                .is_some_and(|w| w.contains("pays, measured"))
        );
        let same = run(
            |e| lots(MIDDLE, tail_share(e, 1)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        let paths = vec![read_path(&same, "one-shot")];
        let decision = decide(Part::Steal, &paths, &same, &passed());
        assert_eq!(decision["issue"], json!(NOT_SLOWER));
        assert!(
            decision["words"]
                .as_str()
                .is_some_and(|w| w.contains("not coded"))
        );
        let slower = run(
            |e| lots(MIDDLE + 1.0, tail_share(e, 1)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        let paths = vec![read_path(&slower, "one-shot")];
        let decision = decide(Part::Retake, &paths, &slower, &passed());
        assert_eq!(decision["issue"], json!(SLOWER));
        assert!(
            decision["words"]
                .as_str()
                .is_some_and(|w| w.contains("one-shot") && w.contains("C3"))
        );
        // Faster is written at issue 1 only.
        let mut busy = run(
            |e| lots(MIDDLE - 1.0, tail_share(e, 1)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        busy[0].not_at_rest.push("the load".to_owned());
        let paths = vec![read_path(&busy, "one-shot")];
        let decision = decide(Part::Grain, &paths, &busy, &passed());
        assert_eq!(decision["issue"], json!(UNDECIDED));
        assert_eq!(decision["head_faster_on"], json!([]));
    }

    /// The launches `launches`, their one path named `to`.
    fn renamed(mut launches: Vec<Launch>, to: &str) -> Vec<Launch> {
        for launch in &mut launches {
            launch.output["result"]["paths"][0]["path"] = json!(to);
        }
        launches
    }

    /// A contrast is not read on a build with a lot refused or a launch not at rest.
    #[test]
    fn a_contrast_is_not_read_past_a_refusal_or_a_busy_launch() {
        let mut launches: Vec<Launch> = (0..EXECUTIONS)
            .flat_map(|e| {
                [
                    two_paths(
                        2 * e,
                        Build::Reference,
                        &lots(MIDDLE, 0.0),
                        &lots(MIDDLE, 0.0),
                    ),
                    two_paths(
                        2 * e + 1,
                        Build::Head,
                        &lots(MIDDLE, 0.0),
                        &lots(MIDDLE, 0.0),
                    ),
                ]
            })
            .collect();
        launches[0].not_at_rest.push("the load".to_owned());
        launches[1].output["result"]["paths"][1]["refused"] = json!({ "lot": 0 });
        let pairs = vec![("inbox-waiting".to_owned(), "inbox-away".to_owned())];
        let read = contrasts(&pairs, &launches);
        for one in &read {
            assert!(one["not_read_because"].is_array(), "{one}");
            assert!(one["p50"].is_null(), "{one}");
        }
        // The launch not at rest is said once for the pair, not once for each path.
        let busy = read
            .iter()
            .find(|one| one["build"] == json!(launches[0].build.name()))
            .and_then(|one| one["not_read_because"].as_array())
            .map_or(0, |why| {
                why.iter()
                    .filter(|w| w.as_str().is_some_and(|w| w.contains("not at rest")))
                    .count()
            });
        assert_eq!(busy, 1);
    }
}
