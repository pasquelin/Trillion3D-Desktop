//! The readings of Windows: the page through `page_size`, the memory through `sysinfo`, the
//! cache line through the identification instruction on x86-64. Designed, not measured:
//! the CI runs them.
//!
//! Two facts have no safe reading: the limit of a job object holding the process (read
//! only through calls that are `unsafe`), so the allowed memory is the physical memory and
//! the facts say so; and the cache line on ARM, which takes the alignment of the target.

use super::FactOrigin;
use crate::pressure::{PressureReading, PressureSource, PressureThresholds};

pub(super) fn read_page_bytes() -> Result<u32, &'static str> {
    u32::try_from(page_size::get()).map_err(|_| "the page size is past 32 bits")
}

#[cfg(target_arch = "x86_64")]
pub(super) fn read_cache_line_bytes() -> Result<u32, &'static str> {
    super::x86::cache_line_bytes()
}

#[cfg(not(target_arch = "x86_64"))]
pub(super) fn read_cache_line_bytes() -> Result<u32, &'static str> {
    Err("no safe reading of the cache line on this processor under Windows")
}

pub(super) fn read_total_bytes() -> Result<u64, &'static str> {
    let mut system = sysinfo::System::new().map_err(|_| "the system's memory cannot be read")?;
    system.refresh_memory();
    match system.total_memory() {
        0 => Err("the system gives no physical memory"),
        total => Ok(total),
    }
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

/// Reads the pressure: the available memory against two thresholds, the system giving no
/// signal that safe code can wait on.
pub(crate) struct PressureProbe {
    /// Made on first use, refreshed at each reading.
    system: Option<sysinfo::System>,
}

impl PressureProbe {
    pub(crate) fn new() -> Self {
        Self { system: None }
    }

    /// The level now. Allocates a little, on the service thread, at the pressure interval.
    pub(crate) fn read(&mut self, thresholds: &PressureThresholds) -> PressureReading {
        if self.system.is_none() {
            self.system = sysinfo::System::new().ok();
        }
        let Some(system) = &mut self.system else {
            return PressureReading::unreadable("the system's memory cannot be read");
        };
        system.refresh_memory();
        PressureReading {
            level: thresholds.level_of_available(system.available_memory()),
            source: PressureSource::AvailableMemory,
        }
    }
}
