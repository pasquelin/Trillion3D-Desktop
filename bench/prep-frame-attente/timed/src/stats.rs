//! Statistics over the samples of a series: quantiles interpolated between the two nearest
//! ranks (the method of the other benches of P1), the mean, and the noise rule of DEC-103.

use crate::nanos;
use bench_runner::Gap;
use serde_json::{Value, json};
use std::time::Instant;

/// The `q` quantile of sorted values, interpolated between the two nearest ranks; 0 when
/// there is none.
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

/// The median and the interquartile range of sorted values, the two numbers the noise rule
/// reads.
pub fn median_iqr(sorted: &[f64]) -> (f64, f64) {
    (
        quantile(sorted, 0.5),
        quantile(sorted, 0.75) - quantile(sorted, 0.25),
    )
}

/// The summary of durations in nanoseconds: count, mean, p50, p90, p99, p99.9, maximum, and
/// the quartiles. The samples are sorted in place.
pub fn durations(samples: &mut [u64]) -> Value {
    samples.sort_unstable();
    let sorted: Vec<f64> = samples.iter().map(|&x| x as f64).collect();
    summary(&sorted)
}

/// [`durations`] for values already sorted.
pub fn summary(sorted: &[f64]) -> Value {
    let count = sorted.len();
    let mean = if count == 0 {
        0.0
    } else {
        sorted.iter().sum::<f64>() / count as f64
    };
    let q = |p| quantile(sorted, p);
    json!({
        "count": count,
        "mean": mean,
        "p50": q(0.5),
        "p90": q(0.9),
        "p99": q(0.99),
        "p99_9": q(0.999),
        "max": sorted.last().copied().unwrap_or(0.0),
        "q1": q(0.25),
        "q3": q(0.75),
        "iqr": q(0.75) - q(0.25),
    })
}

/// A share in percent is at most the whole.
pub const WHOLE_PERCENT: usize = 100;

/// The mean of the lowest `kept_percent` % of sorted durations (the count kept rounded up, one
/// at least when there is any): the mean less the rare long calls a preemption makes, which a
/// mean of every call takes in whole. The median cannot stand for it on a cheap call: it moves
/// by whole ticks of the clock, the mean of many calls does not. Leaving out the highest share
/// is not free of bias: with no call preempted, it lowers the mean by at most that share of the
/// spread of the calls (highest less lowest); that is 1 % of a tick at the default share when
/// every call reads within one tick (the call of a conductor awake), more when they spread
/// wider. 0 when there is none.
pub fn lowest_mean(sorted: &[u64], kept_percent: usize) -> f64 {
    let kept = (sorted.len() * kept_percent.min(WHOLE_PERCENT)).div_ceil(WHOLE_PERCENT);
    if kept == 0 {
        0.0
    } else {
        sorted[..kept].iter().map(|&x| x as f64).sum::<f64>() / kept as f64
    }
}

/// The step of the clock, in ns: the smallest gap above zero between two readings of `Instant`
/// taken one after the other, over `pairs` pairs; `None` when no pair moved. The noise rule
/// reads it: two medians that never move and part by one step at most are not told apart.
pub fn clock_tick_ns(pairs: u64) -> Option<f64> {
    (0..pairs)
        .filter_map(|_| {
            let first = Instant::now();
            let gap = nanos(Instant::now().saturating_duration_since(first));
            (gap > 0).then_some(gap)
        })
        .min()
        .map(|t| t as f64)
}

/// The noise rule between two medians, each with its interquartile range, and the step of the
/// clock (`bench_runner::noise_gap`, the one rule of the bench and of its command): in which
/// words the result writes it.
pub fn noise_verdict(a: (f64, f64), b: (f64, f64), tick: Option<f64>) -> &'static str {
    match bench_runner::noise_gap(a, b, tick) {
        Gap::FirstLower => "a lower",
        Gap::SecondLower => "b lower",
        undecided => undecided.undecided().unwrap_or("in the noise"),
    }
}

/// SplitMix64: the pseudo-random numbers of the bench (orders of the rounds, data of part D),
/// from a seed.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed)
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number in [0, 1).
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// The order `0..count`, shuffled (Fisher-Yates).
    pub fn order(&mut self, count: usize) -> Vec<usize> {
        let mut order: Vec<usize> = (0..count).collect();
        for i in (1..count).rev() {
            // `i + 1` fits in a u64, and the remainder is at most `i`: no loss either way.
            let j = (self.next() % (i as u64 + 1)) as usize;
            order.swap(i, j);
        }
        order
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantiles_of_one_an_even_count_and_a_thousand() {
        assert_eq!(quantile(&[5.0], 0.999), 5.0);
        let even = [1.0, 2.0, 3.0, 4.0];
        assert_eq!(quantile(&even, 0.5), 2.5);
        assert_eq!(quantile(&even, 0.25), 1.75);
        let thousand: Vec<f64> = (0..1000).map(f64::from).collect();
        assert!((quantile(&thousand, 0.999) - 998.001).abs() < 1e-9);
        assert_eq!(quantile(&[], 0.5), 0.0);
    }

    #[test]
    fn a_summary_sorts_and_reads_its_samples() {
        let mut samples = vec![30, 10, 20];
        let s = durations(&mut samples);
        assert_eq!(samples, vec![10, 20, 30]);
        assert_eq!(s["p50"], json!(20.0));
        assert_eq!(s["max"], json!(30.0));
        assert_eq!(s["mean"], json!(20.0));
        assert_eq!(s["count"], json!(3));
    }

    #[test]
    fn the_lowest_mean_leaves_out_the_preemptions_the_mean_takes() {
        // 10⁵ calls of 10 ns, a hundred of them preempted for 50 µs: the mean gains 50 ns.
        let mut calls = vec![10u64; 99_900];
        calls.extend([50_000u64; 100]);
        let s = durations(&mut calls);
        assert!(s["mean"].as_f64().is_some_and(|m| m > 59.0));
        assert_eq!(lowest_mean(&calls, 99), 10.0);
        // Every call kept: the mean; the count kept rounded up; none: 0.
        assert_eq!(lowest_mean(&[10, 20, 30], 100), 20.0);
        assert_eq!(lowest_mean(&[10, 20, 30], 50), 15.0);
        assert_eq!(lowest_mean(&[7], 1), 7.0);
        assert_eq!(lowest_mean(&[], 99), 0.0);
    }

    #[test]
    fn the_noise_rule_is_twice_the_larger_interquartile_range_and_never_under_one_tick() {
        assert_eq!(
            noise_verdict((10.0, 1.0), (12.0, 0.5), None),
            "in the noise"
        );
        assert_eq!(noise_verdict((10.0, 1.0), (12.5, 0.5), None), "a lower");
        assert_eq!(noise_verdict((12.5, 0.5), (10.0, 1.0), None), "b lower");
        assert_eq!(
            noise_verdict((41.0, 0.0), (82.0, 0.0), Some(41.0)),
            "below the clock's resolution"
        );
        assert!(clock_tick_ns(1000).is_some_and(|t| t > 0.0));
    }

    #[test]
    fn an_order_holds_every_index_once() {
        let mut rng = Rng::new(7);
        let mut order = rng.order(9);
        order.sort_unstable();
        assert_eq!(order, (0..9).collect::<Vec<_>>());
        let u = Rng::new(1).unit();
        assert!((0.0..1.0).contains(&u));
    }
}
