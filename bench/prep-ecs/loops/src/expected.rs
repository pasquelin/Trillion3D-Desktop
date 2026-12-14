//! The key of a case's configuration that says what its passes must allocate, which the measured
//! program writes and the command reads (`#[path]`): written once.

/// The key of a case's configuration that says how many heap allocations and reallocations a
/// pass of it must make in steady state (the corrected forms of T1 in A4 and A5: none); the
/// count of the allocations reads it (`main.rs`).
pub const ALLOCATIONS_EXPECTED: &str = "allocations_expected_per_pass";
