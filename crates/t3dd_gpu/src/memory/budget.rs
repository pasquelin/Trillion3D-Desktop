//! The budget of the memory of a device and its pressure. The budget is read at each service
//! point by one indirect call (the system's figure: the recommended working set under Metal,
//! the budget of the memory segment under Direct3D 12, the budget extension under Vulkan where
//! it is read) and kept in two atomics; the pressure is classed by two thresholds; a change of
//! either is told back to the module, which republishes the fact `gpu.memory.budget_bytes`
//! and emits `gpu.memory.pressure_changed`. Nothing is read in a frame.

use core::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering};

use crate::backend::objects::MemoryReading;
use crate::device::GpuDevice;
use crate::settings::memory::GpuMemorySettings;

/// Fixed (math): the thousandths of a whole, the unit of the thresholds.
const PERMILLE: u128 = 1_000;

/// How close the memory in use is to the budget.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum MemoryPressure {
    /// Under `gpu.memory.warning_permille` of the budget.
    #[default]
    Normal,
    /// From `gpu.memory.warning_permille` of the budget on.
    Warning,
    /// From `gpu.memory.critical_permille` of the budget on: the service point gives the empty
    /// blocks back.
    Critical,
}

impl MemoryPressure {
    /// Fixed (structure): every pressure, in the order of its rank.
    const ALL: [MemoryPressure; 3] = [Self::Normal, Self::Warning, Self::Critical];

    /// The text form, for the commands and the event.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Warning => "warning",
            Self::Critical => "critical",
        }
    }

    /// The pressure of `used` bytes under `budget`, against the two thresholds in thousandths.
    fn of(used: u64, budget: u64, warning: u32, critical: u32) -> Self {
        let used = u128::from(used) * PERMILLE;
        let at = |threshold: u32| used >= u128::from(budget) * u128::from(threshold);
        if at(critical) {
            Self::Critical
        } else if at(warning) {
            Self::Warning
        } else {
            Self::Normal
        }
    }
}

/// The memory of a device, as last read.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct MemoryStatus {
    /// The budget the system gives, in bytes.
    pub budget_bytes: u64,
    /// What the process holds of it, in bytes.
    pub used_bytes: u64,
    /// The pressure.
    pub pressure: MemoryPressure,
}

/// What a reading of the budget changed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct BudgetChange {
    /// The new budget, when it changed: the fact `gpu.memory.budget_bytes` to republish.
    pub budget_bytes: Option<u64>,
    /// The new pressure, when it changed: `gpu.memory.pressure_changed`.
    pub pressure: Option<MemoryPressure>,
}

/// The budget and the pressure of a device, kept in atomics: written by the service point,
/// read by any thread.
pub(crate) struct MemoryBudget {
    budget: AtomicU64,
    used: AtomicU64,
    pressure: AtomicU8,
    warning: AtomicU32,
    critical: AtomicU32,
}

impl MemoryBudget {
    /// The budget of a device opened with `budget_bytes` listed, its thresholds `settings`.
    pub(crate) fn new(budget_bytes: u64, settings: &GpuMemorySettings) -> Self {
        Self {
            budget: AtomicU64::new(budget_bytes),
            used: AtomicU64::new(0),
            pressure: AtomicU8::new(MemoryPressure::Normal as u8),
            warning: AtomicU32::new(settings.warning_permille),
            critical: AtomicU32::new(settings.critical_permille),
        }
    }

    /// The pressure as last classed.
    pub(crate) fn pressure(&self) -> MemoryPressure {
        MemoryPressure::ALL
            .get(usize::from(self.pressure.load(Ordering::Relaxed)))
            .copied()
            .unwrap_or_default()
    }

    /// Keeps `reading` and classes it: what changed.
    pub(crate) fn read(&self, reading: MemoryReading) -> BudgetChange {
        let before = self.budget.swap(reading.budget_bytes, Ordering::Relaxed);
        self.used.store(reading.used_bytes, Ordering::Relaxed);
        let pressure = MemoryPressure::of(
            reading.used_bytes,
            reading.budget_bytes,
            self.warning.load(Ordering::Relaxed),
            self.critical.load(Ordering::Relaxed),
        );
        let previous = self.pressure.swap(pressure as u8, Ordering::Relaxed);
        BudgetChange {
            budget_bytes: (before != reading.budget_bytes).then_some(reading.budget_bytes),
            pressure: (previous != pressure as u8).then_some(pressure),
        }
    }
}

impl GpuDevice {
    /// The memory as last read at a service point: two atomic loads.
    pub fn memory_status(&self) -> MemoryStatus {
        let budget = &self.objects.budget;
        MemoryStatus {
            budget_bytes: budget.budget.load(Ordering::Relaxed),
            used_bytes: budget.used.load(Ordering::Relaxed),
            pressure: budget.pressure(),
        }
    }

    /// Takes the thresholds of `settings` (`gpu.memory.*`, which take effect at once): the
    /// pressure is classed against them from the next service point on.
    pub fn set_memory_settings(&self, settings: &GpuMemorySettings) {
        let budget = &self.objects.budget;
        budget
            .warning
            .store(settings.warning_permille, Ordering::Relaxed);
        budget
            .critical
            .store(settings.critical_permille, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thresholds_class_the_pressure() {
        let settings = GpuMemorySettings::default();
        let budget = MemoryBudget::new(1_000, &settings);
        let read = |used| {
            budget.read(MemoryReading {
                budget_bytes: 1_000,
                used_bytes: used,
            })
        };
        assert_eq!(read(100).pressure, None);
        assert_eq!(read(850).pressure, Some(MemoryPressure::Warning));
        assert_eq!(read(900).pressure, None);
        assert_eq!(read(950).pressure, Some(MemoryPressure::Critical));
        assert_eq!(read(10).pressure, Some(MemoryPressure::Normal));
        let change = budget.read(MemoryReading {
            budget_bytes: 2_000,
            used_bytes: 10,
        });
        assert_eq!(change.budget_bytes, Some(2_000));
        assert_eq!(change.pressure, None);
    }
}
