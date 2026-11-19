//! Statistics over the passes of a series: quantiles interpolated between the two nearest ranks
//! (the method of the other benches of P1), and the mean; the pseudo-random numbers of the
//! bench. The noise rule of DEC-103 and the step of the clock it reads are bench/shared's
//! (`noise_gap`, `clock_step_ns`), read by the command.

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

/// SplitMix64: the pseudo-random numbers of the bench (the values of the columns, the order of
/// the series in each round), from a seed.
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

    #[test]
    fn an_order_holds_every_index_once_and_follows_its_seed() {
        let mut order = Rng::new(7).order(9);
        assert_eq!(order, Rng::new(7).order(9));
        order.sort_unstable();
        assert_eq!(order, (0..9).collect::<Vec<_>>());
        let u = Rng::new(1).unit();
        assert!((0.0..1.0).contains(&u));
    }
}
