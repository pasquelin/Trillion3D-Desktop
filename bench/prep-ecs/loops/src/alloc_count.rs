//! The count of heap allocations, in the build that has it (feature `count-allocations`) and in
//! the tests (a test counts the passes of A7 in a process of its own, alone): a counting
//! allocator (`stats_alloc`) in front of the system's. Its counters are atomics that every
//! allocation of every thread touches: the timed builds do not have it.

use crate::fields;
use serde_json::{Value, json};

#[cfg(any(test, feature = "count-allocations"))]
mod counting {
    use stats_alloc::{INSTRUMENTED_SYSTEM, Region, StatsAlloc};
    use std::alloc::System;

    #[global_allocator]
    static GLOBAL: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;

    /// (allocations, reallocations, deallocations, bytes allocated) during `f`.
    pub fn during(f: impl FnOnce()) -> Option<[u64; 4]> {
        let region = Region::new(GLOBAL);
        f();
        let s = region.change();
        Some([
            s.allocations as u64,
            s.reallocations as u64,
            s.deallocations as u64,
            s.bytes_allocated as u64,
        ])
    }
}

#[cfg(not(any(test, feature = "count-allocations")))]
mod counting {
    pub fn during(f: impl FnOnce()) -> Option<[u64; 4]> {
        f();
        None
    }
}

/// Whether this build counts allocations: the build `count-allocations` only. It stays false in
/// the tests, which count too but are no build of the bench.
pub const COUNTS: bool = cfg!(feature = "count-allocations");

/// The allocations made while `f` runs `passes` passes, per pass, in the build
/// `count-allocations` and in the tests; `None` anywhere else (`f` still runs).
pub fn per_pass(passes: u64, f: impl FnOnce()) -> Option<Value> {
    let [allocations, reallocations, deallocations, bytes] = counting::during(f)?;
    let per = |x: u64| x as f64 / passes.max(1) as f64;
    Some(json!({
        "passes": passes,
        fields::ALLOCATIONS: allocations,
        "reallocations": reallocations,
        "deallocations": deallocations,
        "bytes_allocated": bytes,
        fields::ALLOCATIONS_PER_PASS: per(allocations),
        fields::REALLOCATIONS_PER_PASS: per(reallocations),
        "bytes_allocated_per_pass": per(bytes),
    }))
}
