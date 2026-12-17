//! The durations of the creations (§3.13): their median, their 99th centile and the longest, kept
//! in a fixed histogram of log-linear buckets, in whole numbers only: each power of two is cut in
//! `SUB_BUCKETS` buckets of the same width, so that the bucket of a duration is its highest bit and
//! the few bits under it. Recording one is a few integer operations and allocates nothing, and a
//! quantile read is within half a bucket of its value: at most 1 / (2 `SUB_BUCKETS`) of it.

/// Fixed (structure): the bits under the highest bit of a duration that choose its bucket: each
/// power of two cut in sixteen, a quantile read within 1/32 (about 3.1 %) of its value.
const SUB_BITS: u32 = 4;

/// The buckets of one power of two; the durations under it are each their own bucket, exact.
const SUB_BUCKETS: u64 = 1 << SUB_BITS;

/// Fixed (structure): the highest bit of the last power of two cut in buckets: past 2^33
/// microseconds (about two hours and a quarter), beyond any creation, every duration is in the
/// last bucket, and read no further than the longest.
const TOP_BIT: u32 = 32;

/// Fixed (structure): the buckets: the exact ones under `SUB_BUCKETS`, then `SUB_BUCKETS` per
/// power of two from `SUB_BITS` up to `TOP_BIT`.
const BUCKETS: usize = ((TOP_BIT - SUB_BITS + 2) as usize) << SUB_BITS;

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

/// The bucket of `micros`: itself under `SUB_BUCKETS`; else its power of two and the `SUB_BITS`
/// bits under its highest bit.
fn bucket_of(micros: u64) -> usize {
    if micros < SUB_BUCKETS {
        return usize::try_from(micros).unwrap_or(0);
    }
    let high = micros.ilog2();
    if high > TOP_BIT {
        return BUCKETS - 1;
    }
    let shift = high - SUB_BITS;
    let sub = (micros >> shift) & (SUB_BUCKETS - 1);
    let rank = u64::from(shift + 1) * SUB_BUCKETS + sub;
    usize::try_from(rank).unwrap_or(BUCKETS - 1)
}

/// The middle of `bucket`, in microseconds: the value itself for an exact one.
fn middle_of(bucket: usize) -> u64 {
    let rank = u64::try_from(bucket).unwrap_or(u64::MAX);
    if rank < SUB_BUCKETS {
        return rank;
    }
    let shift = u32::try_from(rank / SUB_BUCKETS - 1).unwrap_or(TOP_BIT - SUB_BITS);
    let lower = (SUB_BUCKETS + rank % SUB_BUCKETS) << shift;
    lower + ((1_u64 << shift) >> 1)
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
                return middle_of(bucket).min(self.longest);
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

    /// Within half a bucket: `read` of `exact`, at most 1 / (2 `SUB_BUCKETS`) of it, plus one for
    /// the rounding of a whole number.
    fn within(read: u64, exact: u64) -> bool {
        read.abs_diff(exact) <= exact / (2 * SUB_BUCKETS) + 1
    }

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
        let median = durations.quantile(1, 2);
        assert!(within(median, 500), "{median}");
        let high = durations.quantile(99, 100);
        assert!(within(high, 990), "{high}");
        assert_eq!(durations.longest(), 1_000);
        assert!(durations.quantile(1, 1) <= 1_000);
    }

    /// Every duration falls in a bucket whose middle is within half a bucket of it, the short ones
    /// exact, the buckets in the order of the durations; one past the last power of two is in the
    /// last bucket. Fault seen failing: a bucket past the table for a duration of hours, or two
    /// powers of two sharing a bucket.
    #[test]
    fn each_duration_in_its_bucket() {
        let mut before = 0;
        for micros in (0..SUB_BUCKETS).chain((SUB_BITS..=TOP_BIT).flat_map(|bit| {
            let base = 1_u64 << bit;
            [base, base + base / 3, base * 2 - 1]
        })) {
            let bucket = bucket_of(micros);
            assert!(bucket < BUCKETS, "{micros}");
            assert!(bucket >= before, "{micros}");
            before = bucket;
            assert!(within(middle_of(bucket), micros), "{micros}");
        }
        assert_eq!(
            bucket_of(SUB_BUCKETS - 1),
            usize::try_from(SUB_BUCKETS - 1).unwrap_or(0)
        );
        assert_eq!(bucket_of(u64::MAX), BUCKETS - 1);
        let mut durations = Durations::default();
        durations.record(u64::MAX);
        assert_eq!(durations.quantile(1, 2), middle_of(BUCKETS - 1));
    }
}
