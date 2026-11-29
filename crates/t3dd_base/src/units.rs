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

/// Fixed (math): thousandths in a whole, the unit of a share written per mille.
pub const PERMILLE: u64 = 1_000;

/// Fixed (math): bytes in a kibibyte, 2¹⁰.
pub const KIB: u64 = 1 << 10;

/// Fixed (math): bytes in a mebibyte, 2²⁰.
pub const MIB: u64 = 1 << 20;

/// Fixed (math): bytes in a gibibyte, 2³⁰.
pub const GIB: u64 = 1 << 30;
