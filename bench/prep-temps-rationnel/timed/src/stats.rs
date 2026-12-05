//! Statistics over the samples of a series, and the pseudo-random numbers of the bench. The
//! quantiles are interpolated between the two nearest ranks (the method of the other benches of
//! P1); the noise rule of DEC-103 and the step of the clock it reads are bench/shared's.

use bench_runner::SplitMix64;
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

/// Fixed (math): what the tag of a [`stream`] is multiplied by before it is mixed (exclusive or)
/// with the seed: it sets the sequence of each use of one seed apart from the others. Any odd
/// number would do (an odd multiplier keeps two tags apart); part of what the draws are, not a
/// setting.
const STREAM_MIX: u64 = 0xD6E8_FEB8_6659_FD93;

/// The pseudo-random numbers of the bench (orders of the rounds, frames drawn over a day), on
/// the generator every bench shares: a stream from `seed`, the seed the result writes, mixed
/// with `stream` so that two uses of one seed differ, its first number left out. A draw below a
/// bound leans to the low numbers by at most `bound / 2⁶⁴`: under 10⁻¹² for a day of frames.
pub fn stream(seed: u64, stream: u64) -> SplitMix64 {
    let mut rng = SplitMix64::new(seed ^ stream.wrapping_mul(STREAM_MIX));
    rng.next_u64();
    rng
}

/// A short tag of a text, to mix a [`stream`] with: FNV-1a over its bytes.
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
        let mut order = stream(20_261_119, 1).order(9);
        assert_eq!(order, stream(20_261_119, 1).order(9));
        assert_ne!(order, stream(20_261_119, 2).order(9));
        order.sort_unstable();
        assert_eq!(order, (0..9).collect::<Vec<_>>());
        assert!(stream(1, 1).order(0).is_empty());
        assert_ne!(tag("start"), tag("day_end"));
    }
}
