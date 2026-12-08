//! The budget of the memory of a device and its pressure. The budget is read at each service
//! point by one indirect call (the system's figure: the recommended working set under Metal,
//! the budget of the memory segment under Direct3D 12, the budget extension under Vulkan where
//! it is read) and kept in two atomics; the pressure is classed by two thresholds; a change of
//! either is returned in `ServiceReport::budget` by the service point that saw it. The service
//! point of the module publishes the fact `gpu.memory.budget_bytes` again when it reads a
//! budget changed; no service point is asked for the budget alone, so a change is seen at the
//! next one, whatever asked it. No event says a change of the pressure yet, which
//! `ServiceReport` carries. Nothing is read in a frame.
//!
//! The bytes in use are the system's when it says them; while it does not (some APIs, until
//! their reading is written), they stay unread, never a zero, and the pressure is classed on
//! what the engine itself took: the heaps it made and the resources of their own allocation,
//! counted at their creation and at their release (one atomic add each, off the frame).

use core::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering};

use crate::backend::objects::MemoryReading;
use crate::device::GpuDevice;
use crate::settings::memory::{GpuMemorySettings, PERMILLE};
#[cfg(test)]
use crate::test_support::OnceStep;

/// Fixed (format): the bytes in use while the system has not said them.
const UNREAD: u64 = u64::MAX;

/// The two thresholds of `settings` in one word: the warning in its low 32 bits, the critical
/// one in its high 32 bits, so that they are written and read as one.
fn thresholds_of(settings: &GpuMemorySettings) -> u64 {
    u64::from(settings.warning_permille) | u64::from(settings.critical_permille) << u32::BITS
}

/// The warning and the critical thresholds of a word of `thresholds_of`.
fn thresholds_in(word: u64) -> (u32, u32) {
    let low = u64::from(u32::MAX);
    let part = |bits: u64| t3dd_base::noise::saturated_u32_of(bits & low);
    (part(word), part(word >> u32::BITS))
}

/// How close the memory in use is to the budget: the pressure of the base layer, one type for
/// the memory of the system and for the memory of a device; the field that carries it says which
/// (`MemoryStatus::pressure`, the event `gpu.memory.pressure_changed`). On a device, `normal` is
/// under `gpu.memory.warning_permille` of the budget, `warning` from it on, and `critical` from
/// `gpu.memory.critical_permille` on, where the service point gives the empty blocks back.
pub use t3dd_alloc::MemoryPressure;

/// Fixed (format): the code of `normal`, in the atomic byte of the budget and in the first word
/// of `gpu.memory.pressure_changed`.
const PRESSURE_NORMAL: u8 = 0;
/// Fixed (format): the code of `warning`, likewise.
const PRESSURE_WARNING: u8 = 1;
/// Fixed (format): the code of `critical`, likewise.
const PRESSURE_CRITICAL: u8 = 2;

/// The code of `pressure` in the atomic byte of the budget and in the event: written here, so
/// that it never depends on the order of the cases of a type of another crate.
pub(crate) const fn pressure_code(pressure: MemoryPressure) -> u8 {
    match pressure {
        MemoryPressure::Normal => PRESSURE_NORMAL,
        MemoryPressure::Warning => PRESSURE_WARNING,
        MemoryPressure::Critical => PRESSURE_CRITICAL,
    }
}

/// The pressure of a code of `pressure_code`; any other code is `normal`.
const fn pressure_from_code(code: u8) -> MemoryPressure {
    match code {
        PRESSURE_WARNING => MemoryPressure::Warning,
        PRESSURE_CRITICAL => MemoryPressure::Critical,
        _ => MemoryPressure::Normal,
    }
}

/// The pressure of `used` bytes under `budget`, against the two thresholds in thousandths.
fn pressure_of(used: u64, budget: u64, warning: u32, critical: u32) -> MemoryPressure {
    let used = u128::from(used) * u128::from(PERMILLE);
    let at = |threshold: u32| used >= u128::from(budget) * u128::from(threshold);
    if at(critical) {
        MemoryPressure::Critical
    } else if at(warning) {
        MemoryPressure::Warning
    } else {
        MemoryPressure::Normal
    }
}

/// The memory of a device, as last read.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct MemoryStatus {
    /// The budget the system gives, in bytes.
    pub budget_bytes: u64,
    /// What the process holds of it, in bytes, as the system says it; `None` while it does
    /// not.
    pub used_bytes: Option<u64>,
    /// What the engine took itself, in bytes: its heaps and its resources of their own
    /// allocation.
    pub taken_bytes: u64,
    /// The pressure: classed on `used_bytes`, or on `taken_bytes` while it is unread.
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
    /// The bytes in use as last read, `UNREAD` while the system does not say them.
    used: AtomicU64,
    /// The bytes the engine took itself.
    taken: AtomicU64,
    /// The heaps the API made of other bytes than their footprint since the opening.
    heaps_past_footprint: AtomicU64,
    pressure: AtomicU8,
    /// The warning threshold in the low 32 bits, the critical one in the high: written and
    /// read as one, so that a service point never classes on an old one and a new one.
    thresholds: AtomicU64,
    /// `gpu.memory.list_limit`: the page of the commands that list the resources, read by them
    /// alone, off the frame.
    list_limit: AtomicU32,
    /// For the tests: what a change of the thresholds runs once its word is written, once.
    #[cfg(test)]
    after_thresholds: OnceStep<MemoryBudget>,
}

impl MemoryBudget {
    /// The budget of a device opened with `budget_bytes` listed, its thresholds `settings`.
    pub(crate) fn new(budget_bytes: u64, settings: &GpuMemorySettings) -> Self {
        Self {
            budget: AtomicU64::new(budget_bytes),
            used: AtomicU64::new(UNREAD),
            taken: AtomicU64::new(0),
            heaps_past_footprint: AtomicU64::new(0),
            pressure: AtomicU8::new(pressure_code(MemoryPressure::Normal)),
            thresholds: AtomicU64::new(thresholds_of(settings)),
            list_limit: AtomicU32::new(settings.list_limit),
            #[cfg(test)]
            after_thresholds: OnceStep::new(),
        }
    }

    /// Takes the two thresholds of `settings`, in one write.
    fn set_thresholds(&self, settings: &GpuMemorySettings) {
        self.thresholds
            .store(thresholds_of(settings), Ordering::Relaxed);
        #[cfg(test)]
        self.after_thresholds.run(self);
    }

    /// The pressure as last classed.
    pub(crate) fn pressure(&self) -> MemoryPressure {
        pressure_from_code(self.pressure.load(Ordering::Relaxed))
    }

    /// The engine took `bytes` more: a heap or a resource of its own allocation made.
    pub(crate) fn take(&self, bytes: u64) {
        self.taken.fetch_add(bytes, Ordering::Relaxed);
    }

    /// Counts a heap the API made of other bytes than its footprint.
    pub(crate) fn note_heap_past_footprint(&self) {
        // Relaxed: a count shown, never a proof.
        self.heaps_past_footprint.fetch_add(1, Ordering::Relaxed);
    }

    /// The heaps the API made of other bytes than their footprint since the opening.
    pub(crate) fn heaps_past_footprint(&self) -> u64 {
        // Relaxed: a count shown, never a proof.
        self.heaps_past_footprint.load(Ordering::Relaxed)
    }

    /// The engine gave `bytes` back: a heap or a resource of its own allocation released, the
    /// bytes it took at its creation.
    pub(crate) fn give(&self, bytes: u64) {
        self.taken.fetch_sub(bytes, Ordering::Relaxed);
    }

    /// The bytes that may still be taken before the measure the pressure reads (the bytes in
    /// use when the system says them, else what the engine took) reaches the critical threshold
    /// of the budget, `gpu.memory.critical_permille`, as last read: 0 at or past it.
    pub(crate) fn room_under_critical(&self) -> u64 {
        let (_, critical) = thresholds_in(self.thresholds.load(Ordering::Relaxed));
        let budget = self.budget.load(Ordering::Relaxed);
        let threshold = u128::from(budget) * u128::from(critical) / u128::from(PERMILLE);
        let used = match self.used.load(Ordering::Relaxed) {
            UNREAD => self.taken.load(Ordering::Relaxed),
            used => used,
        };
        u64::try_from(threshold.saturating_sub(u128::from(used))).unwrap_or(u64::MAX)
    }

    /// Keeps `reading` and classes it, on what the engine took while the bytes in use are
    /// unread: what changed.
    pub(crate) fn read(&self, reading: MemoryReading) -> BudgetChange {
        let before = self.budget.swap(reading.budget_bytes, Ordering::Relaxed);
        self.used
            .store(reading.used_bytes.unwrap_or(UNREAD), Ordering::Relaxed);
        // One load: the two thresholds of one change, never one of before and one of after.
        let (warning, critical) = thresholds_in(self.thresholds.load(Ordering::Relaxed));
        let pressure = pressure_of(
            reading
                .used_bytes
                .unwrap_or_else(|| self.taken.load(Ordering::Relaxed)),
            reading.budget_bytes,
            warning,
            critical,
        );
        let previous = self
            .pressure
            .swap(pressure_code(pressure), Ordering::Relaxed);
        BudgetChange {
            budget_bytes: (before != reading.budget_bytes).then_some(reading.budget_bytes),
            pressure: (previous != pressure_code(pressure)).then_some(pressure),
        }
    }
}

impl GpuDevice {
    /// The memory as last read at a service point: four atomic loads.
    pub fn memory_status(&self) -> MemoryStatus {
        let budget = &self.objects.budget;
        let used = budget.used.load(Ordering::Relaxed);
        MemoryStatus {
            budget_bytes: budget.budget.load(Ordering::Relaxed),
            used_bytes: (used != UNREAD).then_some(used),
            taken_bytes: budget.taken.load(Ordering::Relaxed),
            pressure: budget.pressure(),
        }
    }

    /// Takes the settings `gpu.memory.*`, which take effect at once: the pressure is classed
    /// against the two thresholds from the next service point on, both together; the next
    /// page of the resources listed takes `gpu.memory.list_limit`.
    pub fn set_memory_settings(&self, settings: &GpuMemorySettings) {
        let budget = &self.objects.budget;
        budget.set_thresholds(settings);
        // Relaxed: a value of a setting, read alone by the next command.
        budget
            .list_limit
            .store(settings.list_limit, Ordering::Relaxed);
    }

    /// `gpu.memory.list_limit` as the device took it last: the entries of a page of the
    /// resources listed when the caller asks no size. One atomic load.
    pub fn list_limit(&self) -> u32 {
        // Relaxed: a value of a setting, read alone; it orders nothing.
        self.objects.budget.list_limit.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each pressure is given back by its code (`docs/design/gpu.md` amendment 34 line 6 (d)).
    /// Fault seen failing: `warning` written on the code of `critical`, which reads back as
    /// `critical`.
    #[test]
    fn the_pressure_code_round_trips() {
        for pressure in [
            MemoryPressure::Normal,
            MemoryPressure::Warning,
            MemoryPressure::Critical,
        ] {
            assert_eq!(pressure_from_code(pressure_code(pressure)), pressure);
        }
    }

    #[test]
    fn the_thresholds_class_the_pressure() {
        let settings = GpuMemorySettings::default();
        let budget = MemoryBudget::new(1_000, &settings);
        let read = |used| {
            budget.read(MemoryReading {
                budget_bytes: 1_000,
                used_bytes: Some(used),
            })
        };
        assert_eq!(read(100).pressure, None);
        assert_eq!(read(850).pressure, Some(MemoryPressure::Warning));
        assert_eq!(read(900).pressure, None);
        assert_eq!(read(950).pressure, Some(MemoryPressure::Critical));
        assert_eq!(read(10).pressure, Some(MemoryPressure::Normal));
        let change = budget.read(MemoryReading {
            budget_bytes: 2_000,
            used_bytes: Some(10),
        });
        assert_eq!(change.budget_bytes, Some(2_000));
        assert_eq!(change.pressure, None);
    }

    /// Fixed (test): the budget of the test of a change of the thresholds.
    const BUDGET_BYTES: u64 = 1_000;
    /// Fixed (test): what is in use, 920 thousandths of that budget.
    const USED_BYTES: u64 = 920;
    /// Fixed (test): the thresholds before the change, under which that use is critical.
    const BEFORE: (u32, u32) = (800, 900);
    /// Fixed (test): the thresholds after it, under which that use is normal; the warning of
    /// before with the critical threshold of after would class it a warning.
    const AFTER: (u32, u32) = (950, 980);

    #[test]
    fn the_two_thresholds_round_trip_through_their_word() {
        let lowest = *GpuMemorySettings::WARNING_PERMILLE_RANGE.start();
        let highest = *GpuMemorySettings::CRITICAL_PERMILLE_RANGE.end();
        // At the two declared bounds, and in the reverse order: each read back in its place.
        for (warning_permille, critical_permille) in [(lowest, highest), (highest, lowest)] {
            let settings = GpuMemorySettings {
                warning_permille,
                critical_permille,
                ..GpuMemorySettings::default()
            };
            assert_eq!(
                thresholds_in(thresholds_of(&settings)),
                (warning_permille, critical_permille)
            );
        }
    }

    #[test]
    fn the_two_thresholds_change_together() {
        let settings = |(warning_permille, critical_permille)| GpuMemorySettings {
            warning_permille,
            critical_permille,
            ..GpuMemorySettings::default()
        };
        let (before, after) = (settings(BEFORE), settings(AFTER));
        let of = |settings: &GpuMemorySettings| {
            pressure_of(
                USED_BYTES,
                BUDGET_BYTES,
                settings.warning_permille,
                settings.critical_permille,
            )
        };
        let either = [of(&before), of(&after)];
        assert_eq!(either, [MemoryPressure::Critical, MemoryPressure::Normal]);
        let budget = MemoryBudget::new(BUDGET_BYTES, &before);
        let reading = MemoryReading {
            budget_bytes: BUDGET_BYTES,
            used_bytes: Some(USED_BYTES),
        };
        // A service point in the middle of the change classes on the pair of before or on that
        // of after, never on one threshold of each.
        let seen = std::sync::Arc::new(std::sync::OnceLock::new());
        let told = std::sync::Arc::clone(&seen);
        budget
            .after_thresholds
            .set(Box::new(move |budget: &MemoryBudget| {
                budget.read(reading);
                let _ = told.set(budget.pressure());
            }));
        budget.set_thresholds(&after);
        let seen = *seen
            .get()
            .unwrap_or_else(|| panic!("a service point in the change"));
        assert!(either.contains(&seen), "{seen:?} from neither pair");
        budget.read(reading);
        assert_eq!(budget.pressure(), of(&after));
    }
}
