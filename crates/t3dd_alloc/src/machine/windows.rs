//! The readings of Windows: the page through `page_size`, the memory through `sysinfo`, the
//! cache line through the identification instruction on x86-64. Designed, not measured:
//! the CI runs them.
//!
//! Two facts have no safe reading: the limits of a job object holding the process, on its memory
//! and on its processor time (read only through calls that are `unsafe`), so the allowed memory
//! is the physical memory, no quota is known, and the facts say so; and the cache line on ARM,
//! which is then absent, its reason said.

use super::common_reads::SystemMemory;
pub(super) use super::common_reads::{READS_TOTAL, read_page_bytes, read_total_bytes};
use super::{FactOrigin, ProbeReading};
use crate::pressure::PressureThresholds;

#[cfg(target_arch = "x86_64")]
pub(super) fn read_cache_line_bytes() -> Result<u32, &'static str> {
    super::x86::cache_line_bytes()
}

#[cfg(not(target_arch = "x86_64"))]
pub(super) fn read_cache_line_bytes() -> Result<u32, &'static str> {
    Err("no safe reading of the cache line on this processor under Windows")
}

/// The physical memory: the limits of a job object cannot be read without `unsafe`. The reason
/// names the limit of the processor time too, so that one record of the journal says both.
pub(super) fn read_allowed_bytes(total_bytes: u64) -> (u64, FactOrigin) {
    (
        total_bytes,
        FactOrigin::NoReading {
            reason: "no safe reading of the memory and processor limits of a job object: the whole machine is taken",
        },
    )
}

/// Reads the pressure from the available memory against two thresholds, the system giving
/// no signal that safe code can wait on; one `System` kept from one reading to the next.
pub(crate) struct PressureProbe {
    memory: SystemMemory,
}

impl PressureProbe {
    pub(crate) const fn new() -> Self {
        Self {
            memory: SystemMemory::new(),
        }
    }

    /// The pressure and the allowed memory now. Allocates a little, on the service
    /// thread, at the pressure interval.
    pub(super) fn read_system(
        &mut self,
        thresholds: &PressureThresholds,
        total_bytes: u64,
    ) -> ProbeReading {
        let (allowed_bytes, allowed_origin) = read_allowed_bytes(total_bytes);
        ProbeReading {
            pressure: self.memory.available_reading(thresholds),
            allowed_bytes,
            allowed_origin,
        }
    }
}
