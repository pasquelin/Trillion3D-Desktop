//! The durations of the creations (§3.13): their median, their 99th centile and the longest, kept
//! in a fixed histogram of logarithmic buckets, the buckets of a sketch of quantiles with a
//! relative accuracy: recording one is a few operations and allocates nothing, and a quantile read
//! is within half a bucket of its value, whatever its size.

/// Fixed (structure): the ratio between the bounds of two neighbour buckets: a quantile is read
/// within about 4.3 % of its value (`(r - 1) / (r + 1)`).
const BUCKET_RATIO: f64 = 1.09;

/// Fixed (structure): the buckets, from one microsecond: the last starts past an hour
/// (1.09^255 µs), beyond any creation.
const BUCKETS: usize = 256;

/// The durations recorded, in microseconds.
#[derive(Clone, Debug)]
pub(crate) struct Durations {
    counts: [u32; BUCKETS],
    total: u64,
    longest: u64,
}

impl Default for Durations {
    fn default() -> Self {
        Self {
            counts: [0; BUCKETS],
            total: 0,
            longest: 0,
        }
    }
}

/// The bucket of `micros`: the smallest whose upper bound, `BUCKET_RATIO` to its rank, holds it.
fn bucket_of(micros: u64) -> usize {
    if micros <= 1 {
        return 0;
    }
    let rank = ((micros as f64).ln() / BUCKET_RATIO.ln()).ceil();
    if rank >= (BUCKETS - 1) as f64 {
        BUCKETS - 1
    } else {
        rank as usize
    }
}

impl Durations {
    /// Records one creation of `micros`. No allocation.
    pub(crate) fn record(&mut self, micros: u64) {
        let bucket = &mut self.counts[bucket_of(micros)];
        *bucket = bucket.saturating_add(1);
        self.total = self.total.saturating_add(1);
        self.longest = self.longest.max(micros);
    }

    /// The duration below which `numerator / denominator` of the creations ended, in
    /// microseconds: the middle of its bucket, never past the longest; 0 before any.
    pub(crate) fn quantile(&self, numerator: u64, denominator: u64) -> u64 {
        if self.total == 0 || denominator == 0 {
            return 0;
        }
        // The rank of the creation asked, from one: at least the first.
        let rank = (self.total.saturating_mul(numerator))
            .div_ceil(denominator)
            .max(1);
        let mut seen = 0_u64;
        for (bucket, count) in self.counts.iter().enumerate() {
            seen = seen.saturating_add(u64::from(*count));
            if seen >= rank {
                let upper = BUCKET_RATIO.powi(i32::try_from(bucket).unwrap_or(i32::MAX));
                // The middle of the bucket, by its relative error: 2 r^i / (1 + r).
                let middle = 2.0 * upper / (1.0 + BUCKET_RATIO);
                return (middle.round() as u64).min(self.longest);
            }
        }
        self.longest
    }

    /// The longest creation recorded, in microseconds.
    pub(crate) fn longest(&self) -> u64 {
        self.longest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The quantiles of known durations are read within the error of a bucket, the longest exact,
    /// and nothing before any. Fault seen failing: a bucket read at its lower bound, half an error
    /// too low.
    #[test]
    fn quantiles_within_a_bucket() {
        let mut durations = Durations::default();
        assert_eq!(durations.quantile(1, 2), 0);
        for micros in 1..=1_000 {
            durations.record(micros);
        }
        let within = |read: u64, exact: f64| {
            (read as f64 - exact).abs() <= exact * (BUCKET_RATIO - 1.0) / (BUCKET_RATIO + 1.0) + 1.0
        };
        assert!(
            within(durations.quantile(1, 2), 500.0),
            "{}",
            durations.quantile(1, 2)
        );
        assert!(
            within(durations.quantile(99, 100), 990.0),
            "{}",
            durations.quantile(99, 100)
        );
        assert_eq!(durations.longest(), 1_000);
        assert!(durations.quantile(1, 1) <= 1_000);
    }
}
