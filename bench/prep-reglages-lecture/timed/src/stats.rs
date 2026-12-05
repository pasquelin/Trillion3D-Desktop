//! Statistics over the passes of a series: quantiles and the mean. The quantiles (none for an
//! empty series, written `null`) are bench/shared's (`quantile`); the noise rule of DEC-103 and
//! the step of the clock it reads too (`noise_gap`, `clock_step_ns`), read by the command;
//! the pseudo-random numbers of the bench too (`SplitMix64`), read by the program.

use bench_runner::quantile;
use serde_json::{Value, json};

/// The summary of sorted values, each divided by `per`: count, mean, p50, the quartiles and
/// their range, p99, least and most.
pub fn summary(sorted: &[f64], per: f64) -> Value {
    let count = sorted.len();
    let mean = if count == 0 {
        0.0
    } else {
        sorted.iter().sum::<f64>() / count as f64
    };
    let q = |p| quantile(sorted, p) / per;
    let (q1, q3) = (q(0.25), q(0.75));
    json!({
        "count": count,
        "mean": mean / per,
        "p50": q(0.5),
        "q1": q1,
        "q3": q3,
        "iqr": q3 - q1,
        "p99": q(0.99),
        "min": sorted.first().copied().unwrap_or(0.0) / per,
        "max": sorted.last().copied().unwrap_or(0.0) / per,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_summary_divides_every_figure_but_the_count() {
        let s = summary(&[10.0, 20.0, 30.0, 40.0], 10.0);
        assert_eq!(s["count"], json!(4));
        assert_eq!(s["p50"], json!(2.5));
        assert_eq!(s["mean"], json!(2.5));
        assert_eq!(s["iqr"], json!(1.5));
        assert_eq!(s["min"], json!(1.0));
        assert_eq!(s["max"], json!(4.0));
    }
}
