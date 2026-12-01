//! The error and warning codes of the domain `memory`, owned by this crate.

use t3dd_base::ErrorCode;

t3dd_base::error_code!(
    /// A pool is full: it may not grow, or it reached its ceiling of blocks.
    pub POOL_FULL = "memory.pool_full"
);
t3dd_base::error_code!(
    /// A flat pool asked with the overflow `grow_and_report`: a flat pool never grows, so
    /// it takes `memory.pool.default_overflow = refuse`. Refused, never corrected.
    pub POOL_LAYOUT_NEEDS_REFUSE = "memory.pool_layout_needs_refuse"
);
t3dd_base::error_code!(
    /// The limits of a pool cannot describe a pool: no block, a ceiling under the start, a
    /// block size that is not a power of two, or more slots than a handle can name.
    pub POOL_LIMITS_INVALID = "memory.pool_limits_invalid"
);
t3dd_base::error_code!(
    /// Giving the global allocator's memory back to the system is not available: the
    /// setting `memory.release.on` is `never`, or memory never returns to the system here.
    pub RELEASE_UNAVAILABLE = "memory.release_unavailable"
);
t3dd_base::error_code!(
    /// Huge pages asked where the system offers none to a program.
    pub HUGE_PAGES_UNAVAILABLE = "memory.huge_pages_unavailable"
);
t3dd_base::error_code!(
    /// mimalloc runs, and its version and statistics are not read: the interface of the
    /// library that reads them does not build on this target.
    pub ALLOCATOR_READINGS_UNAVAILABLE = "memory.allocator_readings_unavailable"
);
t3dd_base::error_code!(
    /// The cache line read on the machine is larger than the alignment compiled for the
    /// target: the engine stays correct, false sharing may come back.
    pub CACHE_LINE_LARGER = "memory.cache_line_larger"
);
t3dd_base::error_code!(
    /// Every one of the 65536 memory tags is declared already.
    pub ACCOUNTS_FULL = "memory.accounts_full"
);
t3dd_base::error_code!(
    /// A large block could not be taken from the system, or has no typed view.
    pub DIRECT_BUFFER_FAILED = "memory.direct_buffer_failed"
);
t3dd_base::error_code!(
    /// A value of a memory setting given out of its range, by code that does not go through
    /// the registry: refused with the range, never brought back within it.
    pub SETTING_OUT_OF_RANGE = "memory.setting_out_of_range"
);

/// Every code of the domain `memory` that this crate declares.
pub static ALL: &[&ErrorCode] = &[
    &POOL_FULL,
    &POOL_LAYOUT_NEEDS_REFUSE,
    &POOL_LIMITS_INVALID,
    &RELEASE_UNAVAILABLE,
    &HUGE_PAGES_UNAVAILABLE,
    &ALLOCATOR_READINGS_UNAVAILABLE,
    &CACHE_LINE_LARGER,
    &ACCOUNTS_FULL,
    &DIRECT_BUFFER_FAILED,
    &SETTING_OUT_OF_RANGE,
];

#[cfg(test)]
mod tests {
    use super::ALL;

    #[test]
    fn memory_codes_are_distinct_and_in_their_domain() {
        for (at, code) in ALL.iter().enumerate() {
            assert_eq!(code.domain(), "memory");
            assert!(
                ALL[at + 1..].iter().all(|other| other != code),
                "{code} twice"
            );
        }
    }
}
