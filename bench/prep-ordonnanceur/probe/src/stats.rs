//! Clock, allocation count and statistics, the same for every part.

use serde_json::{Value, json};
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

/// The `q` quantile of sorted values, interpolated between the two nearest ranks (the same
/// rule as `prep-maths`).
pub fn quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let at = q * (sorted.len() - 1) as f64;
    // Whole numbers between 0 and the last rank (`q` is in [0, 1]): nothing is dropped.
    let (low, high) = (at.floor() as usize, at.ceil() as usize);
    sorted[low] + (sorted[high] - sorted[low]) * (at - at.floor())
}

/// The statistics of `values` (sorted here): count, mean, min, p10, q1, p50, q3, p90, p99,
/// p99.9, max and the interquartile range. Empty: the count alone.
pub fn summary(values: &mut [f64]) -> Value {
    values.sort_by(f64::total_cmp);
    if values.is_empty() {
        return json!({ "count": 0 });
    }
    let q = |p| quantile(values, p);
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    json!({
        "count": values.len(),
        "mean": mean,
        "min": values[0],
        "p10": q(0.10),
        "q1": q(0.25),
        "p50": q(0.50),
        "q3": q(0.75),
        "p90": q(0.90),
        "p99": q(0.99),
        "p999": q(0.999),
        "max": values[values.len() - 1],
        "iqr": q(0.75) - q(0.25),
    })
}

/// [`summary`] of whole numbers.
pub fn summary_u64(values: &[u64]) -> Value {
    let mut as_real: Vec<f64> = values.iter().map(|v| *v as f64).collect();
    summary(&mut as_real)
}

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
            return json!({ "count": 0 });
        }
        let q = |p| self.quantile(p);
        json!({
            "count": self.total,
            "mean": self.sum as f64 / self.total as f64,
            "p10": q(0.10),
            "q1": q(0.25),
            "p50": q(0.50),
            "q3": q(0.75),
            "p90": q(0.90),
            "p99": q(0.99),
            "p999": q(0.999),
            "max": self.max,
            "iqr": q(0.75) - q(0.25),
            "resolution": "each value is kept within 1/32 (a bucket's smallest value is given), the max exactly",
        })
    }
}

/// The pairs of reads of [`clock_overhead`]: enough for its p99 to be read. Part of what the
/// figure is, not a setting (README.md, « Ce qui n'est pas un réglage »).
pub const CLOCK_OVERHEAD_READS: usize = 10_000;

/// A gap of a pair of reads of the clock above this (ns) is not the cost of the reads but an
/// interruption between them (the thread taken off its core): it is left out of `kept_mean`, the
/// mean the bench's command subtracts, and counted apart. Six steps of the reference machine's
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
    result["kept_mean"] = json!(kept.iter().sum::<f64>() / kept.len() as f64);
    result["cut_ns"] = json!(CLOCK_GAP_CUT_NS);
    result["left_out"] = json!({ "count": left_out.len(), "max": left_out.last() });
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
pub const CLOCK_STEP_CHANGES: usize = 10_000;

/// A change of the clock at most this many times the smallest change seen is one step; above,
/// the reader missed a step (it was taken off its core, or a read lasted longer than a step).
/// The steps of the reference machine's clock read 41 or 42 ns, two steps 83: any factor between
/// the two would do. Part of what the figure is, not a setting (README.md, « Ce qui n'est pas un
/// réglage »).
const ONE_STEP_FACTOR: f64 = 1.5;

/// The step of the clock as a reader of `Instant` sees it, on the calling thread: the clock read
/// in a row until it has changed [`CLOCK_STEP_CHANGES`] times, then [`clock_step_of`] those
/// changes. An operation shorter than a step reads none or one: what is timed alone is a
/// multiple of it.
pub fn clock_step() -> Value {
    let mut changes = Vec::with_capacity(CLOCK_STEP_CHANGES);
    let mut last = Instant::now();
    while changes.len() < CLOCK_STEP_CHANGES {
        let now = Instant::now();
        let change = now.duration_since(last).as_nanos();
        if change > 0 {
            changes.push(change as f64);
            last = now;
        }
    }
    clock_step_of(&mut changes)
}

/// The step of a clock from the `changes` (ns) seen between successive distinct reads: the mean
/// of those of one step (at most [`ONE_STEP_FACTOR`] times the smallest), the others counted
/// apart. A clock of 24 MHz read in nanoseconds changes by 41 or 42: its step is their mean,
/// 41.67.
pub fn clock_step_of(changes: &mut [f64]) -> Value {
    changes.sort_by(f64::total_cmp);
    let Some(&smallest) = changes.first() else {
        return json!({ "step_ns": null, "changes_seen": 0 });
    };
    let one = changes.partition_point(|c| *c <= smallest * ONE_STEP_FACTOR);
    let single = &changes[..one];
    json!({
        "step_ns": single.iter().sum::<f64>() / single.len() as f64,
        "smallest_change_ns": smallest,
        "largest_single_step_ns": single.last(),
        "changes_seen": changes.len(),
        "single_steps": one,
        "larger_changes": changes.len() - one,
        "one_step_factor": ONE_STEP_FACTOR,
        "reading": "the mean of the changes of one step (at most one_step_factor times the smallest change seen) between successive distinct reads of Instant on one thread; an operation timed alone reads a multiple of it",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn the_step_of_the_clock_is_the_mean_of_its_single_changes() {
        // A clock of 24 MHz read in nanoseconds: one change in three of 41, two of 42, and two
        // missed steps (83 and 125), which are not one step.
        let mut changes: Vec<f64> = [41.0, 42.0, 42.0].repeat(1_000);
        changes.extend([83.0, 125.0]);
        let s = clock_step_of(&mut changes);
        assert!((s["step_ns"].as_f64().unwrap_or(0.0) - 125.0 / 3.0).abs() < 1e-9);
        assert_eq!(s["single_steps"], 3_000);
        assert_eq!(s["larger_changes"], 2);
        assert_eq!(s["smallest_change_ns"], 41.0);
        assert_eq!(clock_step_of(&mut [])["step_ns"], Value::Null);
        // The clock of this machine: a step, and as many changes as watched.
        let live = clock_step();
        assert!(live["step_ns"].as_f64().is_some_and(|s| s > 0.0));
        assert_eq!(live["changes_seen"], CLOCK_STEP_CHANGES);
    }
}
