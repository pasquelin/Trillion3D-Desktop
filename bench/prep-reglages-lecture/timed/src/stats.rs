//! Statistics over the passes of a series: quantiles and the mean. The quantiles and the mean
//! (none for an empty series, written `null`, as its least and most) are bench/shared's
//! (`quantile`, `mean`); the noise rule of DEC-103 and the step of the clock it reads too
//! (`noise_gap`, `clock_step_ns`), read by the command; the pseudo-random numbers of the bench
//! too (`SplitMix64`), read by the program.

use crate::fields;
use bench_runner::{P99, mean, quantile, quartiles};
use serde_json::{Value, json};

/// The summary of sorted values, each divided by `per`: count, mean, p50, the quartiles and
/// their range, p99, least and most; of an empty series, every figure but the count is `null`.
pub fn summary(sorted: &[f64], per: f64) -> Value {
    let (q1, p50, q3) = quartiles(sorted);
    let (q1, p50, q3) = (q1 / per, p50 / per, q3 / per);
    json!({
        fields::COUNT: sorted.len(),
        "mean": mean(sorted) / per,
        fields::P50: p50,
        "q1": q1,
        "q3": q3,
        fields::IQR: q3 - q1,
        "p99": quantile(sorted, P99) / per,
        "min": sorted.first().copied().unwrap_or(f64::NAN) / per,
        "max": sorted.last().copied().unwrap_or(f64::NAN) / per,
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
        let empty = summary(&[], 10.0);
        assert_eq!(empty["count"], json!(0));
        for figure in ["mean", "p50", "iqr", "min", "max"] {
            assert_eq!(empty[figure], json!(null), "{figure}");
        }
    }
}
