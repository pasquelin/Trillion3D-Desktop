//! The units shared by the crates of the engine, written once: a crate that counts time in
//! nanoseconds or milliseconds, a share in thousandths or a size in kibibytes reads its unit
//! here, never from a copy of its own.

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

/// Fixed (math): thousandths in a whole, the unit of a share written per mille.
pub const PERMILLE: u64 = 1_000;

/// Fixed (math): bytes in a kibibyte, 2¹⁰.
pub const KIB: u64 = 1 << 10;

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
