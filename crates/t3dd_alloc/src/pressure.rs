//! The memory pressure of the system: read by a service task at an interval that grows at
//! rest, published in one atomic value, simulated by one override.
//!
//! The service task owns a `PressureWatcher` and calls `poll` at the interval it returns;
//! the conductor reads `pressure()` at each service point and sets off the trim the
//! settings ask (`MemorySettingsValues::trim_for_pressure`). The same reading re-reads the
//! memory the process is allowed to use: a container limit may change while the engine
//! runs.

use std::sync::atomic::{AtomicU8, Ordering};

use crate::machine::{FactOrigin, PressureProbe, ProbeReading};
use crate::settings::MemorySettingsValues;

/// The pressure of the system on memory.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum MemoryPressure {
    /// `normal`.
    Normal,
    /// `warning`: the system asks programs to give back what they can.
    Warning,
    /// `critical`: the system is about to stop programs.
    Critical,
}

impl MemoryPressure {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Warning => "warning",
            Self::Critical => "critical",
        }
    }

    const fn bits(self) -> u8 {
        match self {
            Self::Normal => NORMAL_BITS,
            Self::Warning => WARNING_BITS,
            Self::Critical => CRITICAL_BITS,
        }
    }

    const fn from_bits(bits: u8) -> Self {
        match bits {
            NORMAL_BITS => Self::Normal,
            WARNING_BITS => Self::Warning,
            _ => Self::Critical,
        }
    }
}

/// The code of `normal` in the published byte.
const NORMAL_BITS: u8 = 0;
/// The code of `warning` in the published byte.
const WARNING_BITS: u8 = 1;
/// Fixed (structure): the code of `critical` in the published byte, the third value the two
/// bits of a level hold.
const CRITICAL_BITS: u8 = 2;

/// The published pressure, in one byte: the two low bits hold the level read, the next
/// two the simulated one plus one (zero: no simulation). One relaxed load reads both.
static PUBLISHED: AtomicU8 = AtomicU8::new(0);
/// Fixed (structure): the two bits of the level read, low in the published byte.
const READ_MASK: u8 = 0b0011;
/// Fixed (structure): where the simulated level starts, after the two bits of the level
/// read.
const SIMULATED_SHIFT: u32 = 2;

/// The pressure in force: the simulated level if one is set, else the level read. One
/// relaxed atomic load; never allocates.
#[inline]
pub fn pressure() -> MemoryPressure {
    let published = PUBLISHED.load(Ordering::Relaxed);
    match published >> SIMULATED_SHIFT {
        0 => MemoryPressure::from_bits(published & READ_MASK),
        simulated => MemoryPressure::from_bits(simulated - 1),
    }
}

/// The level read and the simulated one, apart (`memory.pressure.get`).
pub fn pressure_parts() -> (MemoryPressure, Option<MemoryPressure>) {
    let published = PUBLISHED.load(Ordering::Relaxed);
    let simulated = published >> SIMULATED_SHIFT;
    (
        MemoryPressure::from_bits(published & READ_MASK),
        (simulated != 0).then(|| MemoryPressure::from_bits(simulated - 1)),
    )
}

/// Sets the simulated pressure, or clears it with `None`. The single override: the command
/// `memory.pressure.simulate` and the simulation of the fact `memory.pressure` both land
/// here. In development only, by the commands that call it.
pub fn simulate_pressure(level: Option<MemoryPressure>) {
    let simulated = level.map_or(0, |level| level.bits() + 1) << SIMULATED_SHIFT;
    let _previous = PUBLISHED.try_update(Ordering::Relaxed, Ordering::Relaxed, |published| {
        Some((published & READ_MASK) | simulated)
    });
}

/// Publishes the level read, keeping the simulated one.
fn publish_read(level: MemoryPressure) {
    let _previous = PUBLISHED.try_update(Ordering::Relaxed, Ordering::Relaxed, |published| {
        Some((published & !READ_MASK) | level.bits())
    });
}

/// Where a pressure reading came from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PressureSource {
    /// The kernel's own level (the Apple systems).
    KernelLevel,
    /// The kernel's stall shares (Linux, Android).
    StallShares,
    /// The memory available on the machine against two thresholds (Windows, and Linux
    /// without stall shares nor a control group limit).
    AvailableMemory,
    /// The memory free in the process's control group against the same thresholds (Linux
    /// without stall shares, in a container whose memory is limited).
    GroupFreeMemory,
    /// Nothing could be read: normal is assumed, for this reason.
    Unreadable {
        /// Why.
        reason: &'static str,
    },
}

/// One reading of the pressure.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PressureReading {
    /// The level read.
    pub level: MemoryPressure,
    /// How.
    pub source: PressureSource,
}

impl PressureReading {
    /// A reading that could not be made: normal, and the reason.
    pub(crate) const fn unreadable(reason: &'static str) -> Self {
        Self {
            level: MemoryPressure::Normal,
            source: PressureSource::Unreadable { reason },
        }
    }
}

/// The thresholds of the readings that need them, from `memory.pressure.*`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PressureThresholds {
    /// `memory.pressure.psi_warning_percent`.
    pub psi_warning_percent: f64,
    /// `memory.pressure.psi_critical_percent`.
    pub psi_critical_percent: f64,
    /// `memory.pressure.available_warning_bytes`.
    pub available_warning_bytes: u64,
    /// `memory.pressure.available_critical_bytes`.
    pub available_critical_bytes: u64,
}

impl PressureThresholds {
    /// The thresholds `values` give.
    pub const fn from_values(values: &MemorySettingsValues) -> Self {
        Self {
            psi_warning_percent: values.pressure_psi_warning_percent,
            psi_critical_percent: values.pressure_psi_critical_percent,
            available_warning_bytes: values.pressure_available_warning_bytes,
            available_critical_bytes: values.pressure_available_critical_bytes,
        }
    }

    /// The level the available memory gives: critical at or under the critical threshold,
    /// warning at or under the warning one.
    pub const fn level_of_available(&self, available_bytes: u64) -> MemoryPressure {
        if available_bytes <= self.available_critical_bytes {
            MemoryPressure::Critical
        } else if available_bytes <= self.available_warning_bytes {
            MemoryPressure::Warning
        } else {
            MemoryPressure::Normal
        }
    }
}

/// What one poll of the watcher found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PressurePoll {
    /// The reading.
    pub reading: PressureReading,
    /// The pressure in force after it (simulated if set).
    pub in_force: MemoryPressure,
    /// Whether the pressure in force changed since the previous poll: the facade emits
    /// `memory.pressure.changed` and pushes the fact `memory.pressure`.
    pub changed: bool,
    /// The allowed memory re-read.
    pub allowed_bytes: u64,
    /// How it was known.
    pub allowed_origin: FactOrigin,
    /// Whether it changed since the previous poll: the facade pushes the fact
    /// `memory.allowed_bytes`, and the rules that read it are evaluated again.
    pub allowed_changed: bool,
    /// When to poll again, in milliseconds; `None` when the reading is off.
    pub next_poll_ms: Option<u32>,
}

/// The service-side reader of the pressure and of the allowed memory. Owned by the memory
/// service task, outside the frame graph; each poll allocates a little (the system's
/// readings), never on a worker of the frame.
pub struct PressureWatcher {
    probe: PressureProbe,
    thresholds: PressureThresholds,
    poll_interval_ms: u32,
    idle_poll_max_ms: u32,
    idle_backoff_factor: f64,
    interval_ms: u32,
    /// The physical memory the allowed memory is read against: the fact, or
    /// `memory.unread_total_bytes` when it is absent, fixed at creation (the setting takes
    /// effect at the next start of the host).
    total_bytes: u64,
    /// The allowed memory last known: at start, the one read with the facts.
    allowed_bytes: u64,
    /// The pressure in force last seen: at start, the one published.
    in_force: MemoryPressure,
}

impl PressureWatcher {
    /// A watcher with the settings `values`, for a machine of `total_bytes` of physical
    /// memory (`None`: the fact is absent, and `values.unread_total_bytes` stands for it)
    /// whose process was allowed `allowed_bytes` at start (the facts read then). The first
    /// poll already tells a change from these, and from the pressure published.
    pub fn new(
        values: &MemorySettingsValues,
        total_bytes: Option<u64>,
        allowed_bytes: u64,
    ) -> Self {
        let mut watcher = Self {
            probe: PressureProbe::new(),
            thresholds: PressureThresholds::from_values(values),
            poll_interval_ms: 0,
            idle_poll_max_ms: 0,
            idle_backoff_factor: 1.0,
            interval_ms: 0,
            total_bytes: total_bytes.unwrap_or(values.unread_total_bytes),
            allowed_bytes,
            in_force: pressure(),
        };
        watcher.apply_settings(values);
        watcher
    }

    /// Takes new values of the settings, checked by the registry and taken as they are;
    /// the next interval starts from the base again.
    pub fn apply_settings(&mut self, values: &MemorySettingsValues) {
        self.thresholds = PressureThresholds::from_values(values);
        self.poll_interval_ms = values.pressure_poll_interval_ms;
        self.idle_poll_max_ms = values.pressure_idle_poll_max_ms;
        self.idle_backoff_factor = values.pressure_idle_backoff_factor;
        self.interval_ms = self.poll_interval_ms;
    }

    /// Reads the pressure and the allowed memory, publishes the level read, and says when
    /// to poll again: the base interval while the engine runs or the level changes; at
    /// rest, the interval grows by the backoff factor at each reading without a change, up
    /// to its ceiling. `at_rest`: the loop sleeps (nothing in flight).
    pub fn poll(&mut self, at_rest: bool) -> PressurePoll {
        let ProbeReading {
            pressure: reading,
            allowed_bytes,
            allowed_origin,
        } = self.probe.read(&self.thresholds, self.total_bytes);
        publish_read(reading.level);
        let in_force = pressure();
        let changed = self.in_force != in_force;
        self.in_force = in_force;
        let allowed_changed = self.allowed_bytes != allowed_bytes;
        self.allowed_bytes = allowed_bytes;
        let next_poll_ms = self.next_interval(at_rest && !changed && !allowed_changed);
        PressurePoll {
            reading,
            in_force,
            changed,
            allowed_bytes,
            allowed_origin,
            allowed_changed,
            next_poll_ms,
        }
    }

    /// The next interval: the base, or the grown one at rest.
    fn next_interval(&mut self, quiet_at_rest: bool) -> Option<u32> {
        if self.poll_interval_ms == 0 {
            return None;
        }
        self.interval_ms = if quiet_at_rest {
            grow_interval(
                self.interval_ms,
                self.idle_backoff_factor,
                self.idle_poll_max_ms,
            )
        } else {
            self.poll_interval_ms
        };
        Some(self.interval_ms)
    }
}

/// `interval × factor`, at most `ceiling`.
fn grow_interval(interval_ms: u32, factor: f64, ceiling_ms: u32) -> u32 {
    let grown = f64::from(interval_ms) * factor;
    if grown.is_nan() || grown >= f64::from(ceiling_ms) {
        ceiling_ms
    } else {
        // Between zero and the ceiling, so within `u32`: the conversion only drops the
        // fraction of a millisecond.
        grown as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::budget::DeviceClass;
    use crate::rules::GIB;
    use crate::settings::MemoryRuleFacts;

    /// The published value is shared by the whole process: the tests that write it take
    /// turns.
    fn published_alone() -> std::sync::MutexGuard<'static, ()> {
        static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
        TURN.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn values() -> MemorySettingsValues {
        MemorySettingsValues::with_rules(&MemoryRuleFacts {
            page_bytes: 16_384,
            allowed_bytes: 16 * GIB,
            device_class: DeviceClass::Desktop,
            os: std::env::consts::OS,
        })
    }

    #[test]
    fn one_simulated_value_overrides_the_reading() {
        let _alone = published_alone();
        publish_read(MemoryPressure::Normal);
        simulate_pressure(Some(MemoryPressure::Warning));
        assert_eq!(pressure(), MemoryPressure::Warning);
        assert_eq!(
            pressure_parts(),
            (MemoryPressure::Normal, Some(MemoryPressure::Warning))
        );
        simulate_pressure(Some(MemoryPressure::Critical));
        publish_read(MemoryPressure::Warning);
        assert_eq!(pressure(), MemoryPressure::Critical);
        simulate_pressure(None);
        assert_eq!(pressure(), MemoryPressure::Warning);
        assert_eq!(pressure_parts(), (MemoryPressure::Warning, None));
        publish_read(MemoryPressure::Normal);
        assert_eq!(pressure(), MemoryPressure::Normal);
    }

    #[test]
    fn available_memory_gives_its_levels() {
        let thresholds = PressureThresholds::from_values(&values());
        assert_eq!(thresholds.available_warning_bytes, 1000 * crate::rules::MIB);
        assert_eq!(
            thresholds.level_of_available(4 * GIB),
            MemoryPressure::Normal
        );
        assert_eq!(
            thresholds.level_of_available(900 * crate::rules::MIB),
            MemoryPressure::Warning
        );
        assert_eq!(
            thresholds.level_of_available(100 * crate::rules::MIB),
            MemoryPressure::Critical
        );
    }

    #[test]
    fn the_interval_grows_at_rest_and_comes_back() {
        assert_eq!(grow_interval(1000, 2.0, 10_000), 2000);
        assert_eq!(grow_interval(8000, 2.0, 10_000), 10_000);
        assert_eq!(grow_interval(1000, 1.0, 10_000), 1000);
        assert_eq!(grow_interval(1000, 1.5, 10_000), 1500);
        let mut watcher = PressureWatcher::new(&values(), Some(16 * GIB), 16 * GIB);
        let mut intervals = Vec::new();
        for _ in 0..6 {
            intervals.push(watcher.next_interval(true));
        }
        assert_eq!(
            intervals,
            [
                Some(2000),
                Some(4000),
                Some(8000),
                Some(10_000),
                Some(10_000),
                Some(10_000)
            ]
        );
        assert_eq!(watcher.next_interval(false), Some(1000));
        let mut off = values();
        off.pressure_poll_interval_ms = 0;
        watcher.apply_settings(&off);
        assert_eq!(watcher.next_interval(true), None);
    }

    #[test]
    fn the_watcher_takes_its_values_as_given() {
        // The registry checks the values; the watcher brings none back within bounds. A
        // ceiling set at 1.5 s and a factor of 3 give exactly those.
        let mut given = values();
        given.pressure_idle_poll_max_ms = 1500;
        given.pressure_idle_backoff_factor = 3.0;
        let mut watcher = PressureWatcher::new(&given, Some(16 * GIB), 16 * GIB);
        assert_eq!(watcher.next_interval(true), Some(1500));
        given.pressure_idle_poll_max_ms = 600_000;
        watcher.apply_settings(&given);
        assert_eq!(watcher.next_interval(true), Some(3000));
        assert_eq!(watcher.next_interval(true), Some(9000));
        // A ceiling under the base interval is not raised to it here: the declaration
        // refuses it, and what reaches the watcher is used as it is.
        given.pressure_idle_poll_max_ms = 500;
        watcher.apply_settings(&given);
        assert_eq!(watcher.next_interval(true), Some(500));
    }

    #[test]
    fn an_absent_physical_memory_reads_its_setting() {
        let _alone = published_alone();
        // The fact absent, the allowed memory is re-read against `memory.unread_total_bytes`.
        for unread in [3 * GIB, 5 * GIB] {
            let mut given = values();
            given.unread_total_bytes = unread;
            let mut watcher = PressureWatcher::new(&given, None, unread);
            let poll = watcher.poll(false);
            assert!(
                poll.allowed_bytes > 0 && poll.allowed_bytes <= unread,
                "{unread} {poll:?}"
            );
            #[cfg(not(any(target_os = "linux", target_os = "android")))]
            assert_eq!(poll.allowed_bytes, unread, "{poll:?}");
        }
    }

    #[test]
    fn a_poll_reads_the_machine() {
        let _alone = published_alone();
        let facts =
            crate::machine::read_machine_memory_facts(crate::settings::DEFAULT_UNREAD_TOTAL_BYTES);
        let before = pressure();
        let mut watcher = PressureWatcher::new(&values(), facts.total_bytes, facts.allowed_bytes);
        let first = watcher.poll(false);
        assert_eq!(first.changed, first.in_force != before);
        assert!(!first.allowed_changed);
        assert_eq!(first.next_poll_ms, Some(1000));
        let total = facts
            .total_bytes
            .unwrap_or(crate::settings::DEFAULT_UNREAD_TOTAL_BYTES);
        assert!(first.allowed_bytes > 0 && first.allowed_bytes <= total);
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        assert_eq!(first.reading.source, PressureSource::KernelLevel);
        #[cfg(target_os = "windows")]
        assert_eq!(first.reading.source, PressureSource::AvailableMemory);
        #[cfg(any(target_os = "linux", target_os = "android"))]
        assert!(matches!(
            first.reading.source,
            PressureSource::StallShares
                | PressureSource::GroupFreeMemory
                | PressureSource::AvailableMemory
        ));
    }

    #[test]
    fn the_first_poll_tells_a_change_from_the_start() {
        let _alone = published_alone();
        publish_read(MemoryPressure::Normal);
        simulate_pressure(None);
        let facts =
            crate::machine::read_machine_memory_facts(crate::settings::DEFAULT_UNREAD_TOTAL_BYTES);
        // Started at what the facts said, then the system's limit seen as different.
        let mut watcher = PressureWatcher::new(&values(), facts.total_bytes, 1);
        // A critical pressure before the first poll is a change, not a starting point.
        simulate_pressure(Some(MemoryPressure::Critical));
        let first = watcher.poll(false);
        simulate_pressure(None);
        assert_eq!(first.in_force, MemoryPressure::Critical);
        assert!(first.changed);
        assert!(first.allowed_changed);
        publish_read(MemoryPressure::Normal);
    }
}
