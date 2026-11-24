//! Statistics over the samples of a series, and the pseudo-random numbers of the bench. The
//! quantiles are interpolated between the two nearest ranks (the method of the other benches of
//! P1); the noise rule of DEC-103 and the step of the clock it reads are bench/shared's.

use serde_json::{Value, json};
use std::time::Instant;

/// The time since `start`, in whole nanoseconds; past 584 years, the largest. The one reading of
/// a timed pass (T1, T3).
pub fn nanos(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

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

/// The summary of the samples of a series, in the order they were taken: the samples, their
/// median, quartiles and interquartile range (what the noise rule reads), lowest and highest.
pub fn series(samples: &[f64]) -> Value {
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let q = |p| quantile(&sorted, p);
    json!({
        "count": sorted.len(),
        "median": q(0.5),
        "q1": q(0.25),
        "q3": q(0.75),
        "iqr": q(0.75) - q(0.25),
        "min": sorted.first().copied().unwrap_or(0.0),
        "max": sorted.last().copied().unwrap_or(0.0),
        "samples": samples,
    })
}

/// SplitMix64: the pseudo-random numbers of the bench (orders of the rounds, frames drawn over a
/// day), from a seed the result writes.
pub struct Rng(u64);

impl Rng {
    /// A stream from `seed`, mixed with `stream` so that two uses of one seed differ.
    pub fn new(seed: u64, stream: u64) -> Self {
        let mut rng = Rng(seed ^ stream.wrapping_mul(0xD6E8_FEB8_6659_FD93));
        rng.next();
        rng
    }

    /// The next number.
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number in `0..bound` (`bound` at least 1). The remainder leans to the low numbers by at
    /// most `bound / 2⁶⁴`: under 10⁻¹² for a day of frames.
    pub fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound
    }

    /// The order `0..count`, shuffled (Fisher-Yates).
    pub fn order(&mut self, count: usize) -> Vec<usize> {
        let mut order: Vec<usize> = (0..count).collect();
        for i in (1..count).rev() {
            // `i + 1` fits in a u64, and the remainder is at most `i`: no loss either way.
            let j = self.below(i as u64 + 1) as usize;
            order.swap(i, j);
        }
        order
    }
}

/// A short tag of a text, to mix a stream of [`Rng`] with: FNV-1a over its bytes.
pub fn tag(text: &str) -> u64 {
    text.bytes().fold(0xCBF2_9CE4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01B3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantiles_are_interpolated_between_ranks() {
        let sorted = [1.0, 2.0, 3.0, 4.0, 5.0];
        assert_eq!(quantile(&sorted, 0.5), 3.0);
        assert_eq!(quantile(&sorted, 0.25), 2.0);
        assert_eq!(quantile(&[1.0, 2.0], 0.5), 1.5);
        assert_eq!(quantile(&[], 0.5), 0.0);
        let s = series(&[5.0, 1.0, 3.0, 2.0, 4.0]);
        assert_eq!(s["median"], json!(3.0));
        assert_eq!(s["iqr"], json!(2.0));
        assert_eq!(s["samples"], json!([5.0, 1.0, 3.0, 2.0, 4.0]));
    }

    #[test]
    fn an_order_holds_every_index_once_and_follows_its_seed() {
        let mut order = Rng::new(20_261_119, 1).order(9);
        assert_eq!(order, Rng::new(20_261_119, 1).order(9));
        assert_ne!(order, Rng::new(20_261_119, 2).order(9));
        order.sort_unstable();
        assert_eq!(order, (0..9).collect::<Vec<_>>());
        assert!(Rng::new(1, 1).order(0).is_empty());
        assert_ne!(tag("start"), tag("day_end"));
    }
}
