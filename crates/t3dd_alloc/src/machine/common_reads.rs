//! The readings Linux, Android and Windows share, written once: the page through
//! `page_size`, the physical and the available memory through `sysinfo`.

use crate::pressure::{PressureReading, PressureSource, PressureThresholds};

pub(super) fn read_page_bytes() -> Result<u32, &'static str> {
    u32::try_from(page_size::get()).map_err(|_| "the page size is past 32 bits")
}

pub(super) fn read_total_bytes() -> Result<u64, &'static str> {
    let mut system = sysinfo::System::new().map_err(|_| "the system's memory cannot be read")?;
    system.refresh_memory();
    match system.total_memory() {
        0 => Err("the system gives no physical memory"),
        total => Ok(total),
    }
}

/// Reads the pressure from the available memory against two thresholds: the rule of the
/// systems that give no signal safe code can read (Windows, Linux without stall shares).
pub(crate) struct AvailableMemoryProbe {
    /// Made on first use, refreshed at each reading.
    system: Option<sysinfo::System>,
}

impl AvailableMemoryProbe {
    pub(crate) const fn new() -> Self {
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
