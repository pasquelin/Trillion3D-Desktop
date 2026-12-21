//! Statistics over the samples of a series: quantiles and the mean. The quantiles and the mean
//! (none for an empty series, written `null`, as its maximum), the noise rule of DEC-103 and the
//! step of the clock it reads are bench/shared's (`quantile`, `mean`, `noise_gap`,
//! `clock_step_ns`).

use crate::fields;
use bench_runner::{P90, P95, P99, P999, mean, quantile, quartiles};
use serde_json::{Value, json};

/// The summary of durations in nanoseconds: count, mean, p50, p90, p95, p99, p99.9, maximum, and
/// the quartiles. The samples are sorted in place.
pub fn durations(samples: &mut [u64]) -> Value {
    samples.sort_unstable();
    let sorted: Vec<f64> = samples.iter().map(|&x| x as f64).collect();
    summary(&sorted)
}

/// [`durations`] for values already sorted; of an empty series, every figure but the count is
/// `null`.
pub fn summary(sorted: &[f64]) -> Value {
    let q = |p| quantile(sorted, p);
    let (q1, p50, q3) = quartiles(sorted);
    json!({
        "count": sorted.len(),
        "mean": mean(sorted),
        fields::P50: p50,
        "p90": q(P90),
        fields::P95: q(P95),
        fields::P99: q(P99),
        fields::P99_9: q(P999),
        "max": sorted.last().copied().unwrap_or(f64::NAN),
        "q1": q1,
        "q3": q3,
        fields::IQR: q3 - q1,
    })
}

/// The mean of the lowest `kept_percent` % of sorted durations (the count kept rounded up, one
/// at least when there is any): the mean less the rare long calls a preemption makes, which a
/// mean of every call takes in whole. The median cannot stand for it on a cheap call: it moves
/// by whole ticks of the clock, the mean of many calls does not. Leaving out the highest share
/// is not free of bias: with no call preempted, it lowers the mean by at most that share of the
/// spread of the calls (highest less lowest); that is 1 % of a tick at the default share when
/// every call reads within one tick (the call of a conductor awake), more when they spread
/// wider. Not a number when none is kept, as [`mean`]: a result writes it `null` (not
/// measured), never a figure of 0, which the rules would read as under the clock's resolution.
pub fn lowest_mean(sorted: &[u64], kept_percent: u64) -> f64 {
    let whole = bench_runner::WHOLE_PERCENT;
    let count = u64::try_from(sorted.len()).unwrap_or(u64::MAX);
    let kept = count
        .saturating_mul(kept_percent.min(whole))
        .div_ceil(whole);
    // At most the count of `sorted`, a `usize` already.
    let kept = usize::try_from(kept).map_or(sorted.len(), |k| k.min(sorted.len()));
    if kept == 0 {
        return f64::NAN;
    }
    sorted[..kept].iter().map(|&x| x as f64).sum::<f64>() / kept as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_summary_sorts_and_reads_its_samples() {
        let mut samples = vec![30, 10, 20];
        let s = durations(&mut samples);
        assert_eq!(samples, vec![10, 20, 30]);
        assert_eq!(s["p50"], json!(20.0));
        assert_eq!(s["max"], json!(30.0));
        assert_eq!(s["mean"], json!(20.0));
        assert_eq!(s["count"], json!(3));
        // The 95th percentile, between the ranks around it: 20 + 0.9 · (30 − 20).
        assert!(
            s[fields::P95]
                .as_f64()
                .is_some_and(|p95| (p95 - 29.0).abs() < 1e-9),
            "{s}"
        );
        let empty = summary(&[]);
        assert_eq!(empty["count"], json!(0));
        for figure in ["mean", "p50", "p95", "p99_9", "max", "iqr"] {
            assert_eq!(empty[figure], json!(null), "{figure}");
        }
    }

    #[test]
    fn the_lowest_mean_leaves_out_the_preemptions_the_mean_takes() {
        // 10⁵ calls of 10 ns, a hundred of them preempted for 50 µs: the mean gains 50 ns.
        let mut calls = vec![10u64; 99_900];
        calls.extend([50_000u64; 100]);
        let s = durations(&mut calls);
        assert!(s["mean"].as_f64().is_some_and(|m| m > 59.0));
        assert_eq!(lowest_mean(&calls, 99), 10.0);
        // Every call kept: the mean; the count kept rounded up; none: not a number.
        assert_eq!(lowest_mean(&[10, 20, 30], 100), 20.0);
        assert_eq!(lowest_mean(&[10, 20, 30], 50), 15.0);
        assert_eq!(lowest_mean(&[7], 1), 7.0);
        assert!(lowest_mean(&[], 99).is_nan());
        assert_eq!(json!(lowest_mean(&[], 99)), json!(null));
    }
}
