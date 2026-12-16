//! The reading of the launches of a pair: for each path and each build, at p50, the median of the
//! values of every lot kept, over every launch of that build, with the interquartile range of
//! those values; at p99, the 99th percentile of each launch, from its own lots, then the median of
//! those percentiles and their interquartile range: the noise of the tail is read in the tail
//! itself, from one launch to the next. The interquartile range is always that of the quantity
//! compared. Between the two builds, the noise rule (DEC-103, [`crate::noise_gap`]) at the step
//! of the path ([`TickRule`]); no relative threshold on top (DEC-130). Quantiles interpolated
//! between the two nearest ranks ([`crate::quantile`]).

use serde_json::{Value, json};

use super::Build;
use crate::{
    Gap, LOWER_QUARTILE, MEDIAN, P99, UPPER_QUARTILE, noise_gap, noise_rule_text_with_the_clock,
    noise_threshold, quantile,
};

/// The end of the rule every bench of two builds writes, after what is its own: the order of the
/// builds and the reading at p50 and p99 of this module.
const READING_WORDS: &str = "the head is first, the reference second; at p50, the median of all \
     the values of a build with their interquartile range; at p99, the median of the 99th \
     percentiles of the executions of a build, each from its own lots, with the interquartile \
     range of those percentiles; no relative threshold (DEC-130)";

/// The rule as the result of a bench of two builds writes it: the common text of the noise rule,
/// then `own`, what is the bench's own (how the step of a path is given), then the reading of the
/// two builds.
pub(crate) fn noise_rule(own: &str) -> String {
    format!(
        "{}; {own}; {READING_WORDS}",
        noise_rule_text_with_the_clock()
    )
}

/// What the rule reads of a set of values.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Summary {
    /// The values.
    pub count: usize,
    /// Their median.
    pub p50: f64,
    /// Their 99th percentile.
    pub p99: f64,
    /// Their lower quartile.
    pub q1: f64,
    /// Their upper quartile.
    pub q3: f64,
    /// Their interquartile range.
    pub iqr: f64,
    /// The least.
    pub min: f64,
    /// The most.
    pub max: f64,
}

impl Summary {
    /// The summary of `values`; of none, every figure but the count not a number (`null`).
    pub(crate) fn of(values: &[f64]) -> Summary {
        let mut sorted = values.to_vec();
        sorted.sort_by(f64::total_cmp);
        let q = |p| quantile(&sorted, p);
        let (q1, q3) = (q(LOWER_QUARTILE), q(UPPER_QUARTILE));
        Summary {
            count: sorted.len(),
            p50: q(MEDIAN),
            p99: q(P99),
            q1,
            q3,
            iqr: q3 - q1,
            min: sorted.first().copied().unwrap_or(f64::NAN),
            max: sorted.last().copied().unwrap_or(f64::NAN),
        }
    }

    /// As a result writes it, in ns.
    pub(crate) fn written(&self) -> Value {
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
    /// Its build.
    pub build: Build,
    /// What the measured program printed: `result.paths`, `result.clock_step_ns`.
    pub output: Value,
    /// Why the machine was not at rest around it; empty when it was.
    pub not_at_rest: Vec<String>,
}

/// The field of a launch's path that [`Launch::written`] replaces by the summary of its values.
pub const SUMMARY: &str = "summary";

impl Launch {
    /// The reading of `path` in this launch.
    pub(crate) fn path(&self, path: &str) -> Option<&Value> {
        self.output["result"]["paths"]
            .as_array()?
            .iter()
            .find(|p| p["path"] == json!(path))
    }

    /// The values of `path` in this launch.
    pub(crate) fn values(&self, path: &str) -> Vec<f64> {
        self.path(path)
            .map(|p| crate::written_numbers(&p["values"]))
            .unwrap_or_default()
    }

    /// What this launch says of its paths, for the result: for each path, its fields `fields`
    /// as the measured program wrote them, in that order, [`SUMMARY`] standing for the summary
    /// of its values (its `p99_ns` is the 99th percentile of this launch the rule reads).
    pub fn written(&self, paths: &[String], fields: &[&str]) -> Value {
        let read: Vec<Value> = paths
            .iter()
            .map(|path| {
                let one = self.path(path);
                let mut written = serde_json::Map::new();
                written.insert("path".to_owned(), json!(path));
                for &field in fields {
                    let value = if field == SUMMARY {
                        Summary::of(&self.values(path)).written()
                    } else {
                        json!(one.map(|p| p[field].clone()))
                    };
                    written.insert(field.to_owned(), value);
                }
                Value::Object(written)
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
pub struct Side {
    /// The values of every lot kept, over every launch of the build: read at p50.
    pub all: Summary,
    /// The 99th percentile of each launch of the build, from its own lots, in launch order.
    pub(crate) tails: Vec<f64>,
    /// Those percentiles: their median and their interquartile range are read at p99.
    pub tail: Summary,
}

impl Side {
    /// The side of `build` on `path`; a launch without a value of the path adds no percentile.
    pub fn of(launches: &[Launch], path: &str, build: Build) -> Side {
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

    /// As a result writes it.
    pub fn written(&self) -> Value {
        let mut written = self.all.written();
        written["p99_of_each_execution_ns"] = json!(self.tails);
        written["p99_of_the_executions"] = self.tail.written();
        written
    }
}

/// The names of the two quantities a gap compares, as a result writes them: the first and the
/// second (the keys `<first>_ns`, `<second>_ns`…), and the words of the first faster and slower.
pub struct Sides {
    /// The first, its keys.
    pub first: &'static str,
    /// The second, its keys.
    pub second: &'static str,
    /// The words of the first faster beyond the noise.
    pub faster: &'static str,
    /// The words of the first slower beyond the noise.
    pub slower: &'static str,
}

/// The head against the reference.
const HEAD_AGAINST_REFERENCE: Sides = Sides {
    first: "head",
    second: "reference",
    faster: "the head is faster",
    slower: "the head is slower",
};

/// What the rule reads between two quantities at one percentile, `first` and `second`, each a
/// value and the interquartile range of the quantity it is read from, at the step `tick`: the
/// gap, and as written under the names of `sides`.
pub fn gap_at(first: (f64, f64), second: (f64, f64), tick: f64, sides: &Sides) -> (Gap, Value) {
    let gap = noise_gap(first, second, Some(tick));
    let (a, b) = (sides.first, sides.second);
    let mut written = serde_json::Map::new();
    for (key, value) in [
        (format!("{a}_ns"), json!(first.0)),
        (format!("{a}_iqr_ns"), json!(first.1)),
        (format!("{b}_ns"), json!(second.0)),
        (format!("{b}_iqr_ns"), json!(second.1)),
        (
            "threshold_ns".to_owned(),
            json!(noise_threshold(first.1, second.1)),
        ),
        ("tick_ns".to_owned(), json!(tick)),
        (
            "verdict".to_owned(),
            json!(gap.words(sides.faster, sides.slower)),
        ),
        (format!("{a}_slower"), json!(gap == Gap::SecondLower)),
        (format!("{a}_faster"), json!(gap == Gap::FirstLower)),
        (
            "below_the_clock".to_owned(),
            json!(gap == Gap::BelowTheClock),
        ),
    ] {
        written.insert(key, value);
    }
    (gap, Value::Object(written))
}

/// How the step of a path is read from what its launches wrote: always from the largest
/// resolution they wrote (`resolution_ns`, the finest one reading of the clock is read to), the
/// most prudent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TickRule {
    /// A lot's value is one reading divided by its units N (`units_per_lot`): the resolution
    /// divided by N.
    DividedByUnits,
    /// A value sums several readings (`readings_per_unit`, the largest the launches wrote): the
    /// resolution times them.
    TimesReadings,
}

/// What reading a path on the launches of some builds finds: why it cannot be read, its units N
/// when every launch gives one and the same, its resolution, the largest `resolution_ns` the
/// launches wrote, and, under [`TickRule::TimesReadings`], the largest `readings_per_unit`.
pub struct Reading {
    /// Why it cannot be read; empty when it can.
    pub blocked: Vec<String>,
    /// N.
    pub(crate) units: Option<u64>,
    /// The resolution.
    pub(crate) resolution: Option<f64>,
    /// The readings a value sums.
    pub(crate) readings: Option<u64>,
    /// How its step is read.
    pub(crate) rule: TickRule,
}

impl Reading {
    /// The step of one value, when what it is read from is read.
    pub fn tick(&self) -> Option<f64> {
        match self.rule {
            TickRule::DividedByUnits => Some(self.resolution? / self.units? as f64),
            TickRule::TimesReadings => Some(self.resolution? * self.readings? as f64),
        }
    }
}

/// Reads `path` on the launches of `builds` by `rule`: blocked by a launch that did not play it,
/// a lot refused, a build without a lot kept, units that differ or none, a resolution not written,
/// and under [`TickRule::TimesReadings`], by a launch that kept values, readings not written or
/// written as none; with `rest`, by a launch of those builds not at rest too (the decision says
/// that one itself for the paths it reads).
pub fn blocked_on(
    launches: &[Launch],
    path: &str,
    builds: &[Build],
    rest: bool,
    rule: TickRule,
) -> Reading {
    let mut blocked = Vec::new();
    let mut units = Vec::new();
    let mut resolution: Option<f64> = None;
    let mut resolution_missing = false;
    let mut readings: Option<u64> = None;
    let mut readings_missing = false;
    let mut readings_zero = false;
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
                // A value kept, as `Side::of` counts it (`Launch::values`), without collecting them.
                let has_values = one["values"]
                    .as_array()
                    .is_some_and(|v| v.iter().any(|x| x.as_f64().is_some()));
                // A launch that kept no value read none: it has no readings to write, and the lot
                // it refused, or the build without a lot kept, says why.
                if rule == TickRule::TimesReadings && has_values {
                    match one["readings_per_unit"].as_u64() {
                        Some(0) => readings_zero = true,
                        Some(n) => readings = Some(readings.map_or(n, |was| was.max(n))),
                        None => readings_missing = true,
                    }
                }
                if !kept.contains(&launch.build) && has_values {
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
    if readings_missing {
        blocked.push(format!(
            "the readings of the clock a value of {path} sums were not written"
        ));
    }
    // A launch that wrote none: its values sum no reading of the clock, so none was read.
    if readings_zero {
        blocked.push(format!(
            "a launch wrote that a value of {path} sums no reading of the clock: none of its \
             values was read"
        ));
    }
    Reading {
        blocked,
        units: n,
        resolution,
        readings: readings.filter(|_| !readings_missing && !readings_zero),
        rule,
    }
}

/// The reading of one path over every launch by `rule`: its two sides and the rule at p50 and
/// p99, or why it cannot be read.
pub fn read_path(launches: &[Launch], path: &str, rule: TickRule) -> Value {
    let reading = blocked_on(launches, path, Build::BOTH, false, rule);
    let head = Side::of(launches, path, Build::Head);
    let reference = Side::of(launches, path, Build::Reference);
    let mut written = json!({
        "path": path,
        "units_per_lot": reading.units,
        "resolution_ns": reading.resolution,
    });
    if rule == TickRule::TimesReadings {
        written["readings_per_unit"] = json!(reading.readings);
    }
    written["head"] = head.written();
    written["reference"] = reference.written();
    match reading.tick() {
        Some(tick) if reading.blocked.is_empty() => {
            let (at_p50, p50) = gap_at(
                (head.all.p50, head.all.iqr),
                (reference.all.p50, reference.all.iqr),
                tick,
                &HEAD_AGAINST_REFERENCE,
            );
            let (at_p99, p99) = gap_at(
                (head.tail.p50, head.tail.iqr),
                (reference.tail.p50, reference.tail.iqr),
                tick,
                &HEAD_AGAINST_REFERENCE,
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixed (test): the step of the clock of the machine of the moment, 24 MHz.
    const STEP: f64 = 41.67;

    fn launch(rank: u64, build: Build, path: Value) -> Launch {
        Launch {
            rank,
            build,
            output: json!({ "result": { "paths": [path] } }),
            not_at_rest: Vec::new(),
        }
    }

    fn path(values: &[f64], readings: Value) -> Value {
        json!({
            "path": "p",
            "units_per_lot": 16,
            "resolution_ns": STEP,
            "readings_per_unit": readings,
            "values": values,
            "refused": null,
        })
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

    /// The step is the resolution divided by N, or times the readings a value sums.
    #[test]
    fn a_path_s_step_follows_its_rule() {
        let launches = [
            launch(0, Build::Reference, path(&[1.0], json!(8))),
            launch(1, Build::Head, path(&[1.0], json!(8))),
        ];
        let by_units = blocked_on(&launches, "p", Build::BOTH, false, TickRule::DividedByUnits);
        assert_eq!(by_units.tick(), Some(STEP / 16.0));
        let by_readings = blocked_on(&launches, "p", Build::BOTH, false, TickRule::TimesReadings);
        assert_eq!(by_readings.tick(), Some(STEP * 8.0));
        assert!(by_readings.blocked.is_empty());
    }

    /// Readings not written block a path read by them, not one read by its units.
    #[test]
    fn readings_not_written_block_their_rule_only() {
        let launches = [
            launch(0, Build::Reference, path(&[1.0], Value::Null)),
            launch(1, Build::Head, path(&[1.0], json!(8))),
        ];
        let read = read_path(&launches, "p", TickRule::TimesReadings);
        assert!(read["not_read_because"].is_array(), "{read}");
        let read = read_path(&launches, "p", TickRule::DividedByUnits);
        assert!(read["not_read_because"].is_null(), "{read}");
    }

    /// Readings written as zero block the path with their own reason, not « not written ».
    #[test]
    fn zero_readings_say_so() {
        let launches = [
            launch(0, Build::Reference, path(&[1.0], json!(0))),
            launch(1, Build::Head, path(&[1.0], json!(8))),
        ];
        let read = blocked_on(&launches, "p", Build::BOTH, false, TickRule::TimesReadings);
        assert_eq!(read.tick(), None);
        assert_eq!(read.blocked.len(), 1, "{:?}", read.blocked);
        assert!(read.blocked[0].contains("no reading"), "{:?}", read.blocked);
        // A launch that kept no value writes no readings: only the lot it lacks is said.
        let launches = [
            launch(0, Build::Reference, path(&[], Value::Null)),
            launch(1, Build::Head, path(&[1.0], json!(8))),
        ];
        let read = blocked_on(&launches, "p", Build::BOTH, false, TickRule::TimesReadings);
        assert_eq!(read.blocked.len(), 1, "{:?}", read.blocked);
        assert!(read.blocked[0].contains("no lot"), "{:?}", read.blocked);
    }

    /// A launch's path writes the fields asked, the summary where it is named.
    #[test]
    fn a_launch_writes_the_fields_asked() {
        let one = launch(0, Build::Head, path(&[1.0, 3.0], json!(1)));
        let written = one.written(&["p".to_owned()], &["units_per_lot", SUMMARY]);
        let fields: Vec<&String> = written["paths"][0]
            .as_object()
            .map(|o| o.keys().collect())
            .unwrap_or_default();
        assert_eq!(fields, ["path", "units_per_lot", "summary"]);
        assert_eq!(written["paths"][0]["summary"]["p50_ns"], json!(2.0));
    }
}
