//! Where the indices and instants of a group of T1 fall, and whether they stay in 64 bits. One
//! source for both sides: the timed program places its groups with it, and the command
//! (included by `src/main.rs`, read by `src/settings.rs`) refuses a setting that would leave 64 bits
//! before the lock and the build. Self-contained: a rate is its `num` and `den`. It also holds
//! the few values both sides read: the written form of a rate, the bound of the images a
//! timecode counts in a second.

use crate::fields;
use serde_json::{Value, json};

use bench_runner::NANOS_PER_SECOND;

/// The families of indices, by the demand's words: consecutive from `k₀` (what a conductor
/// does), and near the end of a day. The third, past 64 bits, is the bench's own, for
/// information: the indices from which `k × 10⁹ × den` no longer fits in 64 bits (from about
/// 3.6 days of images at 60000/1001 and 8.9 days at 24000/1001; at a whole rate, from
/// 1.8 × 10¹⁰ steps, about 4.9 years at 120), where the 128-bit division takes its long path.
pub const FAMILIES: [&str; 3] = [START, DAY_END, PAST_64_BITS];
/// `calls` indices in a row from `k₀`.
pub const START: &str = "start";
/// The `calls` indices that end with the first image of the next day.
pub const DAY_END: &str = "day_end";
/// `calls` indices from the first whose `k × 10⁹ × den` reaches 2⁶⁴.
pub const PAST_64_BITS: &str = "past_64_bits";

/// The most images a timecode counts in one of its seconds: its images field is 16 bits (the
/// sketch of the interface of `t3dd_base` in `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `Timecode`; `Code` of `timecode.rs`), so
/// it holds the numbers 0 to 65 535 of 65 536 images. The command refuses a format past it
/// before the build, the timed program before it counts.
pub const LARGEST_NOMINAL: u64 = u16::MAX as u64 + 1;

/// The written form of a reduced rate, as the design writes it: `120` when `den = 1`,
/// `24000/1001` otherwise.
pub fn rate_text(num: u32, den: u32) -> String {
    if den == 1 {
        num.to_string()
    } else {
        format!("{num}/{den}")
    }
}

/// The index of the first image of the day after `day_seconds`: the least `k` whose instant is
/// `day_seconds` or later, `⌈day_seconds × num / den⌉`. Where the parts end a day (T1, T2).
pub fn first_of_next_day(day_seconds: u64, num: u32, den: u32) -> u128 {
    (u128::from(day_seconds) * u128::from(num)).div_ceil(u128::from(den))
}

/// The least index whose product `k × 10⁹ × den` reaches 2⁶⁴.
fn first_past_64_bits(den: u32) -> u128 {
    (1u128 << 64).div_ceil(u128::from(NANOS_PER_SECOND) * u128::from(den))
}

/// The instant of `k`, `⌊k × 10⁹ × den / num⌋`, in 128 bits.
fn instant_wide(k: u128, num: u32, den: u32) -> u128 {
    k * u128::from(NANOS_PER_SECOND) * u128::from(den) / u128::from(num)
}

/// Whether a group of `family` at a rate of denominator `den` times forms that compute in 64
/// bits: the whole forms, and the `den = 1` branch, run at a whole rate only, and never past 64
/// bits (their products would wrap). At `den ≠ 1`, the `den = 1` branch takes 128 bits.
pub fn uses_64_bits(family: &str, den: u32) -> bool {
    den == 1 && family != PAST_64_BITS
}

/// The indices and instants a group calls the forms on.
#[derive(Debug, PartialEq, Eq)]
pub struct Span {
    /// First and last index, both called.
    pub first: u64,
    pub last: u64,
    /// Calls per sample: `last − first + 1`.
    pub calls: u64,
    /// The instant of the first index, where the inverse forms start.
    pub first_ns: u64,
    /// What the instant given to an inverse form moves by from one call to the next: the period,
    /// floored to the nanosecond. The instants fall behind those of the indices, by at most the
    /// calls times the fraction of a nanosecond the floor drops, and most often in the image
    /// before; the cost of a call does not depend on it.
    pub stride_ns: u64,
    /// The last instant given to an inverse form.
    pub last_ns: u64,
}

impl Span {
    /// The span as a result writes it.
    pub fn written(&self) -> Value {
        json!({
            "first_index": self.first,
            "last_index": self.last,
            fields::CALLS: self.calls,
            "first_ns": self.first_ns,
            "stride_ns": self.stride_ns,
            "last_ns": self.last_ns,
        })
    }
}

/// The span of `family` at `num / den`: `calls` indices from `start_index`, the `calls` indices
/// that end with the first image of the next day (fewer when the day holds fewer), or `calls`
/// indices from the first past 64 bits. Refused when an index or an instant leaves 64 bits, or,
/// for a group that times 64-bit forms ([`uses_64_bits`]), when `last × 10⁹` or
/// `last_ns × num` would wrap.
pub fn span(
    family: &str,
    num: u32,
    den: u32,
    start_index: u64,
    day_seconds: u64,
    calls: u64,
) -> Result<Span, String> {
    let rate = rate_text(num, den);
    if calls == 0 {
        return Err(format!("{rate} {family}: no call"));
    }
    let calls = u128::from(calls);
    let (first, last) = match family {
        START => (u128::from(start_index), u128::from(start_index) + calls - 1),
        DAY_END => {
            let last = first_of_next_day(day_seconds, num, den);
            ((last + 1).saturating_sub(calls), last)
        }
        PAST_64_BITS => {
            let first = first_past_64_bits(den);
            (first, first + calls - 1)
        }
        _ => {
            return Err(bench_runner::unknown_among(
                fields::FAMILY,
                family,
                &FAMILIES.join(", "),
            ));
        }
    };
    let fits = |v: u128, what: &str| {
        u64::try_from(v).map_err(|_| {
            format!(
                "{rate} {family}: the {what} ({v}) leaves 64 bits; lower the index or the calls"
            )
        })
    };
    let stride = instant_wide(1, num, den);
    if stride == 0 {
        return Err(format!(
            "{rate}: a period under one nanosecond cannot be timed"
        ));
    }
    let first_ns = instant_wide(first, num, den);
    fits(instant_wide(last, num, den), "last instant")?;
    let span = Span {
        first: fits(first, "first index")?,
        last: fits(last, "last index")?,
        calls: fits(last - first + 1, "count of calls")?,
        first_ns: fits(first_ns, "first instant")?,
        stride_ns: fits(stride, "period")?,
        last_ns: fits(first_ns + (last - first) * stride, "last instant given")?,
    };
    if uses_64_bits(family, den)
        && (span.last.checked_mul(NANOS_PER_SECOND).is_none()
            || span.last_ns.checked_mul(u64::from(num)).is_none())
    {
        return Err(format!(
            "{rate} {family}: the 64-bit forms would wrap from index {} to {}; lower the index",
            span.first, span.last
        ));
    }
    Ok(span)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_families_place_their_indices() {
        let start = span("start", 120, 1, 5, 86_400, 10);
        assert_eq!(
            start.as_ref().map(|s| (s.first, s.last, s.calls)),
            Ok((5, 14, 10))
        );
        // The first image of the next day at 120: 120 × 86 400.
        let end = span("day_end", 120, 1, 0, 86_400, 10);
        assert_eq!(
            end.as_ref().map(|s| (s.first, s.last)),
            Ok((10_367_991, 10_368_000))
        );
        // At 30000/1001, a day holds 2 589 410.6 images: the next day starts at 2 589 411.
        assert_eq!(first_of_next_day(86_400, 30000, 1001), 2_589_411);
        // A short day holds fewer images than the calls asked: all of them.
        let short = span("day_end", 120, 1, 0, 1, 1000);
        assert_eq!(short.as_ref().map(|s| (s.first, s.calls)), Ok((0, 121)));
        let Ok(past) = span("past_64_bits", 30000, 1001, 0, 86_400, 3) else {
            panic!("no span past 64 bits")
        };
        assert!(u128::from(past.first) * 1_000_000_000 * 1001 >= 1u128 << 64);
        assert!(u128::from(past.first - 1) * 1_000_000_000 * 1001 < 1u128 << 64);
        assert!(span("other", 120, 1, 0, 1, 1).is_err());
        assert!(span("start", 120, 1, 0, 1, 0).is_err());
    }

    #[test]
    fn what_leaves_64_bits_is_refused() {
        // 10¹¹ steps at 120: an instant of 8.3 × 10¹⁷ ns fits in 64 bits, `k × 10⁹` does not; at
        // 120000/1001, the same instants and no 64-bit form: kept.
        assert!(span("start", 120, 1, 100_000_000_000, 86_400, 2).is_err());
        assert!(span("start", 120_000, 1001, 100_000_000_000, 86_400, 2).is_ok());
        // At one image a second, the first index past 64 bits has an instant past 2⁶⁴ ns.
        assert!(span("past_64_bits", 1, 1, 0, 86_400, 1).is_err());
        assert!(span("start", 120, 1, u64::MAX, 86_400, 2).is_err());
        assert!(span("start", 1_000_000_001, 1, 0, 86_400, 1).is_err());
        assert!(uses_64_bits("start", 1) && !uses_64_bits("past_64_bits", 1));
        assert!(!uses_64_bits("day_end", 1001));
    }
}
