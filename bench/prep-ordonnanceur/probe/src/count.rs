//! The count of a `Duration` as a `u64`, one conversion for the probe and for the bench's command,
//! which includes this file too (`src/main.rs`, for the seed drawn from the clock).

/// A count of a [`std::time::Duration`] (`as_nanos`, `as_micros`, `as_millis`) as a `u64`: a
/// process does not run for 584 years, and the nanoseconds since 1970 fit until 2554; a count
/// that would not fit saturates rather than wraps.
#[inline]
pub fn to_u64(count: u128) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}
