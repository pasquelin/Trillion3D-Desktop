//! The units shared by the crates of the engine, written once: a crate that counts time in
//! nanoseconds or milliseconds, a share in thousandths or a size in kibibytes reads its unit
//! here, never from a copy of its own.

use crate::integer::exact_u32_of_u64;

/// Fixed (math): nanoseconds in a microsecond.
pub const NS_PER_US: u64 = 1_000;

/// Fixed (math): nanoseconds in a millisecond.
pub const NS_PER_MS: u64 = 1_000_000;

/// Fixed (math): nanoseconds in a second.
pub const NS_PER_SECOND: u64 = 1_000_000_000;

/// Fixed (math): milliseconds in a second.
pub const MS_PER_SECOND: u64 = 1_000;

/// Fixed (math): microseconds in a second.
pub const US_PER_SECOND: u64 = NS_PER_SECOND / NS_PER_US;

/// Fixed (math): microseconds in a millisecond.
pub const US_PER_MS: u64 = NS_PER_MS / NS_PER_US;

/// A count of nanoseconds as seconds, a real number: the one passage of a count of the engine to
/// the seconds of a clock of the system (Core Animation, a period of a display).
#[inline]
pub fn seconds_from_nanoseconds(nanoseconds: u64) -> f64 {
    nanoseconds as f64 / NS_PER_SECOND as f64
}

/// Seconds as whole nanoseconds, rounded: zero if negative or not a number, the largest count past
/// it (a conversion that saturates, named), the way back of [`seconds_from_nanoseconds`].
#[inline]
pub fn nanoseconds_from_seconds(seconds: f64) -> u64 {
    let counted = (seconds * NS_PER_SECOND as f64).round();
    if counted.is_nan() || counted <= 0.0 {
        0
    } else if counted >= u64::MAX as f64 {
        u64::MAX
    } else {
        counted as u64
    }
}

/// Fixed (math): thousandths in a whole, the unit of a share written per mille.
pub const PERMILLE: u64 = 1_000;

/// [`PERMILLE`] in 32 bits, the width of a setting or a progress written per mille: the one
/// narrowing of it, checked at compile time.
pub const PERMILLE_U32: u32 = exact_u32_of_u64(PERMILLE);

/// Fixed (math): bytes in a kibibyte, 2¹⁰.
pub const KIB: u64 = 1 << 10;

/// [`KIB`] in 32 bits, the width of a size a setting holds: the one narrowing of it, checked at
/// compile time.
pub const KIB_U32: u32 = exact_u32_of_u64(KIB);

/// Fixed (math): bytes in a mebibyte, 2²⁰.
pub const MIB: u64 = 1 << 20;

/// Fixed (math): bytes in a gibibyte, 2³⁰.
pub const GIB: u64 = 1 << 30;

/// The processing units the process may use, as the standard library counts them
/// (`available_parallelism`: the mask and the quota under Linux); none where it cannot tell,
/// or past what a `u32` holds. The one reading of it: the machine is read once, at the start, by
/// the topology; a crate under it that must count before (a test, a tool) reads it here.
pub fn processing_units_seen() -> Option<u32> {
    std::thread::available_parallelism()
        .ok()
        .and_then(|units| u32::try_from(units.get()).ok())
}

#[cfg(test)]
mod tests {
    use super::{NS_PER_SECOND, nanoseconds_from_seconds, seconds_from_nanoseconds};

    #[test]
    fn seconds_and_nanoseconds_go_both_ways() {
        assert_eq!(seconds_from_nanoseconds(NS_PER_SECOND / 2), 0.5);
        assert_eq!(nanoseconds_from_seconds(0.5), NS_PER_SECOND / 2);
        assert_eq!(
            nanoseconds_from_seconds(seconds_from_nanoseconds(123_456_789)),
            123_456_789
        );
    }

    #[test]
    fn nanoseconds_saturate_and_refuse_what_is_not_a_time() {
        assert_eq!(nanoseconds_from_seconds(-1.0), 0);
        assert_eq!(nanoseconds_from_seconds(f64::NAN), 0);
        assert_eq!(nanoseconds_from_seconds(f64::INFINITY), u64::MAX);
    }
}
