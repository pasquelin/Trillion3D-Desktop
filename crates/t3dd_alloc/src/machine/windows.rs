//! The readings of Windows: the page through `page_size`, the memory through `sysinfo`, the
//! cache line through the identification instruction on x86-64. Designed, not measured:
//! the CI runs them.
//!
//! Two facts have no safe reading: the limit of a job object holding the process (read
//! only through calls that are `unsafe`), so the allowed memory is the physical memory and
//! the facts say so; and the cache line on ARM, which takes the alignment of the target.

use super::FactOrigin;
// The pressure: the available memory against two thresholds, the system giving no signal
// that safe code can wait on.
pub(crate) use super::common_reads::AvailableMemoryProbe as PressureProbe;
pub(super) use super::common_reads::{read_page_bytes, read_total_bytes};

#[cfg(target_arch = "x86_64")]
pub(super) fn read_cache_line_bytes() -> Result<u32, &'static str> {
    super::x86::cache_line_bytes()
}

#[cfg(not(target_arch = "x86_64"))]
pub(super) fn read_cache_line_bytes() -> Result<u32, &'static str> {
    Err("no safe reading of the cache line on this processor under Windows")
}

/// The physical memory: the limit of a job object cannot be read without `unsafe`.
pub(super) fn read_allowed_bytes(total_bytes: u64) -> (u64, FactOrigin) {
    (
        total_bytes,
        FactOrigin::Fallback {
            reason: "the limit of a job object has no safe reading: the physical memory is taken",
        },
    )
}
