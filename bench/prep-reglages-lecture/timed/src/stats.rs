//! Statistics over the passes of a series: quantiles interpolated between the two nearest ranks
//! (the method of the other benches of P1), and the mean. The noise rule of DEC-103 and the step
//! of the clock it reads are bench/shared's (`noise_gap`, `clock_step_ns`), read by the command;
//! the pseudo-random numbers of the bench too (`SplitMix64`), read by the program.

use serde_json::{Value, json};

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
    fn quantiles_of_one_an_even_count_and_none() {
        assert_eq!(quantile(&[5.0], 0.99), 5.0);
        let even = [1.0, 2.0, 3.0, 4.0];
        assert_eq!(quantile(&even, 0.5), 2.5);
        assert_eq!(quantile(&even, 0.25), 1.75);
        assert_eq!(quantile(&[], 0.5), 0.0);
    }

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
