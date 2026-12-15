//! Clock, allocation count and statistics, the same for every part.

use crate::fields;
use crate::percentiles::add_percentiles;
use bench_runner::quantile;
use serde_json::{Map, Value, json};
use std::sync::OnceLock;
use std::time::Instant;

/// The origin of [`now_ns`], set once at the start of the process.
static ORIGIN: OnceLock<Instant> = OnceLock::new();

/// Sets the origin of [`now_ns`]; called first thing in `main`.
pub fn start_clock() {
    let _origin = ORIGIN.get_or_init(Instant::now);
}

/// Nanoseconds since the start of the process: one monotonic clock shared by every thread,
/// so that a time read on one thread compares with a time read on another.
pub fn now_ns() -> u64 {
    let origin = *ORIGIN.get_or_init(Instant::now);
    to_u64(origin.elapsed().as_nanos())
}

pub use crate::count::to_u64;

/// The allocations and reallocations of the whole process since it started.
pub fn allocations() -> u64 {
    let stats = crate::GLOBAL.stats();
    (stats.allocations + stats.reallocations) as u64
}

/// The statistics of `values` (sorted here): count, mean, min, p10, q1, p50, q3, p90, p99,
/// p99.9, max and the interquartile range. Empty: the count alone.
pub fn summary(values: &mut [f64]) -> Value {
    values.sort_by(f64::total_cmp);
    if values.is_empty() {
        return json!({ fields::COUNT: 0 });
    }
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let mut out = Map::new();
    out.insert(fields::COUNT.into(), json!(values.len()));
    out.insert(fields::MEAN.into(), json!(mean));
    out.insert(fields::MIN.into(), json!(values[0]));
    add_percentiles(
        &mut out,
        &|p| quantile(values, p),
        json!(values[values.len() - 1]),
    );
    Value::Object(out)
}

/// [`summary`] of whole numbers.
pub fn summary_u64(values: &[u64]) -> Value {
    let mut as_real: Vec<f64> = values.iter().map(|v| *v as f64).collect();
    summary(&mut as_real)
}

/// The multiply-adds of an element of the load of a task, as the shape of C and D writes them.
pub(crate) const MULTIPLY_ADDS_PER_ELEMENT: &str = "multiply_adds_per_element";

/// Sub-buckets per power of two in a [`Histogram`]: a value is kept within 1/32 (3 %).
const SUB_BUCKETS_LOG2: u32 = 5;
/// Values under this are kept exactly.
const EXACT: u64 = 2 << SUB_BUCKETS_LOG2;
/// Buckets of a [`Histogram`]: the exact ones, then the sub-buckets of every power of two
/// from [`EXACT`] to 2^63.
const BUCKETS: usize =
    EXACT as usize + ((64 - (SUB_BUCKETS_LOG2 + 1)) as usize) * (1 << SUB_BUCKETS_LOG2);

/// Durations in nanoseconds, counted without allocating once made: for the timings taken in
/// a loop whose allocations are counted (part C). A value is kept within 1/32.
pub struct Histogram {
    counts: Box<[u64]>,
    total: u64,
    sum: u128,
    max: u64,
}

impl Histogram {
    pub fn new() -> Histogram {
        Histogram {
            counts: vec![0; BUCKETS].into_boxed_slice(),
            total: 0,
            sum: 0,
            max: 0,
        }
    }

    fn bucket(value: u64) -> usize {
        if value < EXACT {
            return value as usize;
        }
        let power = 63 - value.leading_zeros();
        let sub = (value >> (power - SUB_BUCKETS_LOG2)) & ((1 << SUB_BUCKETS_LOG2) - 1);
        EXACT as usize
            + ((power - (SUB_BUCKETS_LOG2 + 1)) as usize) * (1 << SUB_BUCKETS_LOG2)
            + sub as usize
    }

    /// The smallest value of bucket `index`.
    fn floor(index: usize) -> u64 {
        if index < EXACT as usize {
            return index as u64;
        }
        let rest = index - EXACT as usize;
        let power = (rest >> SUB_BUCKETS_LOG2) as u32 + SUB_BUCKETS_LOG2 + 1;
        let sub = (rest & ((1 << SUB_BUCKETS_LOG2) - 1)) as u64;
        (1 << power) | (sub << (power - SUB_BUCKETS_LOG2))
    }

    pub fn record(&mut self, value: u64) {
        self.counts[Self::bucket(value)] += 1;
        self.total += 1;
        self.sum += u128::from(value);
        self.max = self.max.max(value);
    }

    pub fn merge(&mut self, other: &Histogram) {
        for (mine, theirs) in self.counts.iter_mut().zip(other.counts.iter()) {
            *mine += theirs;
        }
        self.total += other.total;
        self.sum += other.sum;
        self.max = self.max.max(other.max);
    }

    pub fn count(&self) -> u64 {
        self.total
    }

    /// The smallest value of the bucket that holds the `q` quantile.
    pub fn quantile(&self, q: f64) -> u64 {
        if self.total == 0 {
            return 0;
        }
        // A rank within the count: the conversion drops nothing that matters.
        let rank = ((q * self.total as f64).ceil() as u64).clamp(1, self.total);
        let mut seen = 0;
        for (index, count) in self.counts.iter().enumerate() {
            seen += count;
            if seen >= rank {
                return Self::floor(index);
            }
        }
        self.max
    }

    pub fn summary(&self) -> Value {
        if self.total == 0 {
            return json!({ fields::COUNT: 0 });
        }
        let mut out = Map::new();
        out.insert(fields::COUNT.into(), json!(self.total));
        out.insert(
            fields::MEAN.into(),
            json!(self.sum as f64 / self.total as f64),
        );
        add_percentiles(&mut out, &|p| self.quantile(p), json!(self.max));
        out.insert(
            "resolution".into(),
            json!(
                "each value is kept within 1/32 (a bucket's smallest value is given), the max exactly"
            ),
        );
        Value::Object(out)
    }
}

/// The pairs of reads of [`clock_overhead`]: enough for its p99 to be read. Part of what the
/// figure is, not a setting (README.md, « Ce qui n'est pas un réglage »).
pub const CLOCK_OVERHEAD_READS: usize = 10_000;

/// A gap of a pair of reads of the clock above this (ns) is not the cost of the reads but an
/// interruption between them (the thread taken off its core): it is left out of `kept_mean`, the
/// mean the bench's command subtracts, and counted apart. Six steps of the measuring machine's
/// clock (41.67 ns), where a pair costs none or one step. Part of what the figure is, not a
/// setting (README.md, « Ce qui n'est pas un réglage »).
const CLOCK_GAP_CUT_NS: f64 = 250.0;

/// The gaps (ns) of [`CLOCK_OVERHEAD_READS`] pairs of reads of the clock in a row on the calling
/// thread, in the form `end.duration_since(start)` (which `start.elapsed()` is too): what each
/// timing taken around one operation carries on top of it.
pub fn clock_gaps() -> Vec<f64> {
    let mut gaps = Vec::with_capacity(CLOCK_OVERHEAD_READS);
    for _ in 0..CLOCK_OVERHEAD_READS {
        let start = Instant::now();
        let end = Instant::now();
        gaps.push(end.duration_since(start).as_nanos() as f64);
    }
    gaps
}

/// The [`summary`] of gaps of [`clock_gaps`] (of one thread, or of several put together), with
/// the mean of those at most [`CLOCK_GAP_CUT_NS`] (`kept_mean`) and the count and the largest of
/// those left out (`left_out`).
pub fn clock_summary(gaps: &mut [f64]) -> Value {
    let mut result = summary(gaps);
    // `summary` sorted the gaps: those kept come first.
    let (kept, left_out) = gaps.split_at(gaps.partition_point(|g| *g <= CLOCK_GAP_CUT_NS));
    result[fields::KEPT_MEAN] = json!(kept.iter().sum::<f64>() / kept.len() as f64);
    result["cut_ns"] = json!(CLOCK_GAP_CUT_NS);
    result[fields::LEFT_OUT] =
        json!({ fields::COUNT: left_out.len(), fields::MAX: left_out.last() });
    result
}

/// The cost of reading the clock twice in a row on the calling thread ([`clock_summary`] of
/// [`clock_gaps`]). Published; for C1 every thread that times measures it in itself, and the
/// bench's command subtracts its `kept_mean` before it draws the thresholds (README.md,
/// « Partie C »).
pub fn clock_overhead() -> Value {
    clock_summary(&mut clock_gaps())
}

/// The changes of the clock [`clock_step`] watches: enough for the mean of the single steps to
/// be read to a hundredth of a nanosecond. Part of what the figure is, not a setting (README.md,
/// « Ce qui n'est pas un réglage »).
pub const CLOCK_STEP_CHANGES: u64 = 10_000;

/// The step of the clock as a reader of `Instant` sees it, on the calling thread, read by
/// `bench_runner::clock_step_ns` over [`CLOCK_STEP_CHANGES`] changes: the mean of the changes of
/// one step (at most `bench_runner::ONE_STEP_FACTOR` times the smallest), the one reading of the
/// step every bench shares. An operation shorter than a step reads none or one: what is timed
/// alone is a multiple of it.
pub fn clock_step() -> Value {
    json!({
        fields::STEP_NS: bench_runner::clock_step_ns(CLOCK_STEP_CHANGES),
        "changes_seen": CLOCK_STEP_CHANGES,
        "one_step_factor": bench_runner::ONE_STEP_FACTOR,
        fields::READING: "the step of Instant as bench_runner::clock_step_ns reads it: the mean of the changes of one step (at most one_step_factor times the smallest change seen) between successive distinct reads on one thread; an operation timed alone reads a multiple of it",
    })
}

/// The cut of sorted values in two groups that leaves the least spread within each, on the
/// logarithm of the values: the index of the first value of the upper group.
pub fn two_groups(sorted: &[f64]) -> usize {
    let logs: Vec<f64> = sorted
        .iter()
        .map(|v| v.max(f64::MIN_POSITIVE).ln())
        .collect();
    let n = logs.len();
    if n < 2 {
        return n;
    }
    let total: f64 = logs.iter().sum();
    let total_squares: f64 = logs.iter().map(|v| v * v).sum();
    let (mut sum, mut squares) = (0.0, 0.0);
    let (mut best, mut best_cost) = (n, f64::INFINITY);
    for (k, v) in logs.iter().enumerate().take(n - 1) {
        sum += v;
        squares += v * v;
        let low = (k + 1) as f64;
        let high = (n - k - 1) as f64;
        let cost = (squares - sum * sum / low)
            + ((total_squares - squares) - (total - sum) * (total - sum) / high);
        if cost < best_cost {
            best_cost = cost;
            best = k + 1;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_groups_are_found() {
        let values = [1.0, 1.1, 0.9, 1.05, 3.0, 3.1, 2.9];
        let mut sorted = values.to_vec();
        sorted.sort_by(f64::total_cmp);
        assert_eq!(two_groups(&sorted), 4);
        assert_eq!(two_groups(&[1.0]), 1);
    }

    #[test]
    fn buckets_round_trip_within_one_thirty_second() {
        for value in [0, 1, 63, 64, 65, 127, 128, 1000, 33_333, 1 << 40, u64::MAX] {
            let floor = Histogram::floor(Histogram::bucket(value));
            assert!(floor <= value, "{value}");
            assert!(value - floor <= value / 32, "{value} {floor}");
        }
        assert!(Histogram::bucket(u64::MAX) < BUCKETS);
    }

    #[test]
    fn histogram_quantiles() {
        let mut h = Histogram::new();
        for v in 1..=100 {
            h.record(v);
        }
        assert_eq!(h.quantile(0.5), 50);
        // From 64 on, a bucket holds two values: 99 is given as its bucket's floor, 98.
        assert_eq!(h.quantile(0.99), 98);
        assert_eq!(h.quantile(1.0), 100);
        let mut other = Histogram::new();
        other.record(10_000);
        h.merge(&other);
        assert_eq!(h.count(), 101);
        assert_eq!(h.summary()["max"], 10_000);
    }

    #[test]
    fn summary_of_known_values() {
        let mut values: Vec<f64> = (0..21).rev().map(f64::from).collect();
        let s = summary(&mut values);
        assert_eq!(s["p50"], 10.0);
        assert_eq!(s["iqr"], 10.0);
        assert_eq!(summary(&mut []), json!({ "count": 0 }));
    }

    #[test]
    fn an_interruption_is_left_out_of_the_kept_mean_of_the_clock() {
        // 6 000 pairs of no step, 4 000 of one, and one interrupted for 1 ms among them.
        let mut gaps: Vec<f64> = [0.0, 41.67].repeat(4_000);
        gaps.extend([0.0; 2_000]);
        gaps.insert(5_000, 1e6);
        let s = clock_summary(&mut gaps);
        assert!((s["kept_mean"].as_f64().unwrap_or(0.0) - 16.668).abs() < 1e-6);
        assert!(s["mean"].as_f64().unwrap_or(0.0) > 100.0);
        assert_eq!(s["left_out"], json!({ "count": 1, "max": 1e6 }));
        let s = clock_summary(&mut [0.0, 41.67]);
        assert_eq!(s["left_out"], json!({ "count": 0, "max": null }));
    }

    #[test]
    fn the_step_of_the_clock_is_the_shared_reading() {
        // The clock of this machine: a step, and as many changes as watched, with the factor of
        // the shared reading (its own test checks the mean of the changes of one step).
        let live = clock_step();
        assert_eq!(live["one_step_factor"], bench_runner::ONE_STEP_FACTOR);
        assert!(live["step_ns"].as_f64().is_some_and(|s| s > 0.0));
        assert_eq!(live["changes_seen"], CLOCK_STEP_CHANGES);
    }
}
