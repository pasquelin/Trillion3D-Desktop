//! The counters of the allocations of a counted series: written once, written by the measured
//! program and read by its command (`#[path]`).

/// The allocations of the whole process over the series.
pub const ALLOCATIONS: &str = "allocations_all_threads";
/// Its reallocations, a call to the allocator too.
pub const REALLOCATIONS: &str = "reallocations_all_threads";
/// The bytes it allocated.
pub const BYTES_ALLOCATED: &str = "bytes_allocated_all_threads";
