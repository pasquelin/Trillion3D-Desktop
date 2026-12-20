//! The readings Linux, Android and Windows share, written once: the page through
//! `page_size`, the physical and the available memory through `sysinfo`.

use crate::pressure::{PressureReading, PressureSource, PressureThresholds};

pub(super) fn read_page_bytes() -> Result<u32, &'static str> {
    u32::try_from(page_size::get()).map_err(|_| "the page size is past 32 bits")
}

/// The physical memory has a reading here.
pub(super) const READS_TOTAL: bool = true;

pub(super) fn read_total_bytes() -> Result<u64, &'static str> {
    let mut system = sysinfo::System::new().map_err(|_| "the system's memory cannot be read")?;
    system.refresh_memory();
    match system.total_memory() {
        0 => Err("the system gives no physical memory"),
        total => Ok(total),
    }
}

/// The system's memory, read through one `sysinfo::System` that its owner keeps from one
/// reading to the next instead of making a new one each time.
pub(crate) struct SystemMemory {
    /// Made on first use.
    system: Option<sysinfo::System>,
}

impl SystemMemory {
    pub(crate) const fn new() -> Self {
        Self { system: None }
    }

    /// The kept `System`, made on first use; `None` when the system cannot be read.
    fn system(&mut self) -> Option<&mut sysinfo::System> {
        if self.system.is_none() {
            self.system = sysinfo::System::new().ok();
        }
        self.system.as_mut()
    }

    /// The pressure from the memory available on the machine against two thresholds: the
    /// rule of the systems that give no signal safe code can read (Windows, Linux without
    /// stall shares nor a control group limit). Allocates a little, on the service thread.
    pub(crate) fn available_reading(&mut self, thresholds: &PressureThresholds) -> PressureReading {
        let Some(system) = self.system() else {
            return PressureReading::unreadable("the system's memory cannot be read");
        };
        system.refresh_memory();
        PressureReading {
            level: thresholds.level_of_available(system.available_memory()),
            source: PressureSource::AvailableMemory,
        }
    }
}
