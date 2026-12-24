//! The memory pressure of the system: read by a service task at an interval that grows at
//! rest, published in one atomic value, simulated by one override.
//!
//! The service task owns a `PressureWatcher` and calls `poll` at the interval it returns;
//! the conductor reads `pressure()` at each service point and sets off the trim the
//! settings in force ask (`settings::pressure_trim_in_force`). The same reading re-reads the
//! memory the process is allowed to use: a container limit may change while the engine
//! runs.

use core::fmt;
use std::sync::atomic::{AtomicU8, Ordering};

use t3dd_base::{ErrorCode, HasErrorCode};

use crate::codes;
use crate::machine::{FactOrigin, PressureProbe, ProbeReading};
use crate::settings::{
    MemorySettingsValues, PRESSURE_IDLE_BACKOFF_FACTOR_HIGHEST,
    PRESSURE_IDLE_BACKOFF_FACTOR_LOWEST, PRESSURE_IDLE_POLL_MAX_MS_HIGHEST,
    PRESSURE_POLL_INTERVAL_MS_HIGHEST, PRESSURE_POLL_INTERVAL_MS_LOWEST,
    PSI_CRITICAL_PERCENT_HIGHEST, PSI_CRITICAL_PERCENT_LOWEST, PSI_WARNING_PERCENT_HIGHEST,
    PSI_WARNING_PERCENT_LOWEST, names,
};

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

t3dd_base::define_choice_table!(MemoryPressure { Normal, Warning, Critical } read byte);

impl MemoryPressure {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Warning => "warning",
            Self::Critical => "critical",
        }
    }

    /// Its code in one byte, what an atomic holds it as; `from_code` reads it back.
    pub const fn code(self) -> u8 {
        self.byte()
    }

    /// The level of a code (`code`, or the published byte); any code past `warning` is
    /// `critical`.
    pub const fn from_code(bits: u8) -> Self {
        match Self::from_byte(bits) {
            Some(level) => level,
            None => Self::Critical,
        }
    }
}

/// The published pressure, in one byte: the two low bits hold the level read, the next
/// two the simulated one plus one (zero: no simulation). One relaxed load reads both.
/// It starts at a `normal` level read, with no simulation.
static PUBLISHED: AtomicU8 = AtomicU8::new(MemoryPressure::Normal.byte());
/// Fixed (structure): the two bits of the level read, low in the published byte.
const READ_MASK: u8 = 0b0011;
// Every level fits the two bits of the level read.
const _: () = assert!(MemoryPressure::Critical.byte() <= READ_MASK);
/// Fixed (structure): where the simulated level starts, after the two bits of the level
/// read.
const SIMULATED_SHIFT: u32 = 2;

/// The pressure in force: the simulated level if one is set, else the level read. One
/// relaxed atomic load; never allocates.
#[inline]
pub fn pressure() -> MemoryPressure {
    let published = PUBLISHED.load(Ordering::Relaxed);
    match published >> SIMULATED_SHIFT {
        0 => MemoryPressure::from_code(published & READ_MASK),
        simulated => MemoryPressure::from_code(simulated - 1),
    }
}

/// The level read and the simulated one, apart (`memory.pressure.get`).
pub fn pressure_parts() -> (MemoryPressure, Option<MemoryPressure>) {
    let published = PUBLISHED.load(Ordering::Relaxed);
    let simulated = published >> SIMULATED_SHIFT;
    (
        MemoryPressure::from_code(published & READ_MASK),
        (simulated != 0).then(|| MemoryPressure::from_code(simulated - 1)),
    )
}

/// Sets the simulated pressure, or clears it with `None`. The single override: the command
/// `memory.pressure.simulate` and the simulation of the fact `memory.pressure` both land
/// here. In development only, by the commands that call it.
pub fn simulate_pressure(level: Option<MemoryPressure>) {
    let simulated = level.map_or(0, |level| level.byte() + 1) << SIMULATED_SHIFT;
    let _previous = PUBLISHED.try_update(Ordering::Relaxed, Ordering::Relaxed, |published| {
        Some((published & READ_MASK) | simulated)
    });
}

/// Publishes the level read, keeping the simulated one.
fn publish_read(level: MemoryPressure) {
    let _previous = PUBLISHED.try_update(Ordering::Relaxed, Ordering::Relaxed, |published| {
        Some((published & !READ_MASK) | level.byte())
    });
}

/// Where a pressure reading came from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PressureSource {
    /// The kernel's own level, read from its key (the Apple systems).
    KernelLevel,
    /// The level the system's memory pressure signal holds, read without calling the system
    /// (the Apple systems, at the normal level or when the key cannot be read).
    SystemSignal,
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
    /// Whether the pressure changed since the previous poll, the level read or the simulated
    /// one: the facade pushes the fact `memory.pressure`, which is the level read, a level read
    /// under a simulation included.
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
/// service task, outside the frame graph, never on a worker of the frame. A poll allocates
/// what the system's reading allocates: nothing on the Apple systems at the normal level, two
/// allocations there under pressure, the readings of the libraries and kernel files elsewhere.
pub struct PressureWatcher {
    probe: PressureProbe,
    thresholds: PressureThresholds,
    poll_interval_ms: u32,
    idle_poll_max_ms: u32,
    idle_backoff_factor: f64,
    interval_ms: u32,
    /// The physical memory the allowed memory is read against: the fact, `None` when it is
    /// absent.
    total_bytes: Option<u64>,
    /// `memory.unread_total_bytes`, read against in its place when it is absent; fixed at
    /// creation (the setting takes effect at the next start of the host).
    unread_total_bytes: u64,
    /// The allowed memory last known: at start, the one read with the facts.
    allowed_bytes: u64,
    /// The level read and the simulated one last seen: at start, those published.
    seen: (MemoryPressure, Option<MemoryPressure>),
}

impl PressureWatcher {
    /// A watcher with the settings `values`, for a machine of `total_bytes` of physical
    /// memory (`None`: the fact is absent, and `values.unread_total_bytes` stands for it)
    /// whose process was allowed `allowed_bytes` at start (the facts read then). The first
    /// poll already tells a change from these, and from the pressure published. A value
    /// of `memory.pressure.*` out of its range is refused with the range
    /// (`check_pressure_settings`), never brought back within it.
    pub fn new(
        values: &MemorySettingsValues,
        total_bytes: Option<u64>,
        allowed_bytes: u64,
    ) -> Result<Self, PressureSettingRefused> {
        check_pressure_settings(values)?;
        Ok(Self {
            probe: PressureProbe::new(),
            thresholds: PressureThresholds::from_values(values),
            poll_interval_ms: values.pressure_poll_interval_ms,
            idle_poll_max_ms: values.pressure_idle_poll_max_ms,
            idle_backoff_factor: values.pressure_idle_backoff_factor,
            interval_ms: values.pressure_poll_interval_ms,
            total_bytes,
            unread_total_bytes: values.unread_total_bytes,
            allowed_bytes,
            seen: pressure_parts(),
        })
    }

    /// Takes new values of the settings; the next interval starts from the base again. A
    /// value out of its range is refused with the range, and the watcher keeps the values
    /// it had.
    pub fn apply_settings(
        &mut self,
        values: &MemorySettingsValues,
    ) -> Result<(), PressureSettingRefused> {
        check_pressure_settings(values)?;
        self.thresholds = PressureThresholds::from_values(values);
        self.poll_interval_ms = values.pressure_poll_interval_ms;
        self.idle_poll_max_ms = values.pressure_idle_poll_max_ms;
        self.idle_backoff_factor = values.pressure_idle_backoff_factor;
        self.interval_ms = self.poll_interval_ms;
        Ok(())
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
        } = self
            .probe
            .read(&self.thresholds, self.total_bytes, self.unread_total_bytes);
        publish_read(reading.level);
        let (read, simulated) = pressure_parts();
        let changed = self.seen != (read, simulated);
        self.seen = (read, simulated);
        let allowed_changed = self.allowed_bytes != allowed_bytes;
        self.allowed_bytes = allowed_bytes;
        let next_poll_ms = self.next_interval(at_rest && !changed && !allowed_changed);
        PressurePoll {
            reading,
            in_force: simulated.unwrap_or(read),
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

/// `memory.pressure.*` given out of its range to the watcher, by code that does not go
/// through the registry (which refuses the same values first): `memory.setting_out_of_range`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PressureSettingRefused {
    /// The settings in cause: the one refused, then the one its bound reads, if any.
    pub settings: &'static [&'static str],
    /// The value given.
    pub value: f64,
    /// The lowest value of its range.
    pub lowest: f64,
    /// The highest.
    pub highest: f64,
    /// Whether 0, which turns the reading off, is also in its range.
    pub zero_turns_off: bool,
}

impl HasErrorCode for PressureSettingRefused {
    fn code(&self) -> ErrorCode {
        codes::SETTING_OUT_OF_RANGE
    }
}

impl fmt::Display for PressureSettingRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` is {}, out of its range: {} to {}",
            self.settings.first().copied().unwrap_or_default(),
            self.value,
            self.lowest,
            self.highest
        )?;
        if self.zero_turns_off {
            f.write_str(", or 0, which turns the reading off")?;
        }
        Ok(())
    }
}

impl std::error::Error for PressureSettingRefused {}

/// `value` of the first of `settings`, within `lowest` to `highest` (the others: the settings
/// a bound reads); a value that is not a number is out of any range.
fn within(
    settings: &'static [&'static str],
    value: f64,
    lowest: f64,
    highest: f64,
) -> Result<(), PressureSettingRefused> {
    if (lowest..=highest).contains(&value) {
        Ok(())
    } else {
        Err(PressureSettingRefused {
            settings,
            value,
            lowest,
            highest,
            zero_turns_off: false,
        })
    }
}

/// Whether the values of `memory.pressure.*` in `values` are ones the watcher takes
/// (`check_pressure_values`).
fn check_pressure_settings(values: &MemorySettingsValues) -> Result<(), PressureSettingRefused> {
    check_pressure_values(
        values.pressure_poll_interval_ms,
        values.pressure_idle_poll_max_ms,
        values.pressure_idle_backoff_factor,
        &PressureThresholds::from_values(values),
    )
}

/// Whether values of `memory.pressure.*` are ones the watcher takes, the bounds read from
/// their constants `Setting bound`: the base interval `poll_interval_ms` (or 0, the reading
/// off), the ceiling at rest `idle_poll_max_ms` from the base interval, the backoff factor,
/// the two stall shares of `thresholds`, and its critical threshold on available memory up
/// to the warning one. The one judge of these values: the watcher calls it on the values it
/// is given, a registry of settings on the values it would resolve, before it takes them.
pub fn check_pressure_values(
    poll_interval_ms: u32,
    idle_poll_max_ms: u32,
    idle_backoff_factor: f64,
    thresholds: &PressureThresholds,
) -> Result<(), PressureSettingRefused> {
    if poll_interval_ms != 0 {
        within(
            &[names::MEMORY_PRESSURE_POLL_INTERVAL_MS],
            f64::from(poll_interval_ms),
            f64::from(PRESSURE_POLL_INTERVAL_MS_LOWEST),
            f64::from(PRESSURE_POLL_INTERVAL_MS_HIGHEST),
        )
        .map_err(|refused| PressureSettingRefused {
            zero_turns_off: true,
            ..refused
        })?;
    }
    within(
        &[
            names::MEMORY_PRESSURE_IDLE_POLL_MAX_MS,
            names::MEMORY_PRESSURE_POLL_INTERVAL_MS,
        ],
        f64::from(idle_poll_max_ms),
        f64::from(poll_interval_ms),
        f64::from(PRESSURE_IDLE_POLL_MAX_MS_HIGHEST),
    )?;
    within(
        &[names::MEMORY_PRESSURE_IDLE_BACKOFF_FACTOR],
        idle_backoff_factor,
        PRESSURE_IDLE_BACKOFF_FACTOR_LOWEST,
        PRESSURE_IDLE_BACKOFF_FACTOR_HIGHEST,
    )?;
    within(
        &[names::MEMORY_PRESSURE_PSI_WARNING_PERCENT],
        thresholds.psi_warning_percent,
        PSI_WARNING_PERCENT_LOWEST,
        PSI_WARNING_PERCENT_HIGHEST,
    )?;
    within(
        &[names::MEMORY_PRESSURE_PSI_CRITICAL_PERCENT],
        thresholds.psi_critical_percent,
        PSI_CRITICAL_PERCENT_LOWEST,
        PSI_CRITICAL_PERCENT_HIGHEST,
    )?;
    // The bytes are compared as integers; only the refusal holds them as reals.
    if thresholds.available_critical_bytes > thresholds.available_warning_bytes {
        return Err(PressureSettingRefused {
            settings: &[
                names::MEMORY_PRESSURE_AVAILABLE_CRITICAL_BYTES,
                names::MEMORY_PRESSURE_AVAILABLE_WARNING_BYTES,
            ],
            value: thresholds.available_critical_bytes as f64,
            lowest: 0.0,
            highest: thresholds.available_warning_bytes as f64,
            zero_turns_off: false,
        });
    }
    Ok(())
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
    use crate::machine::{UNREAD_TOTAL_TAKEN, read_machine_memory_facts};
    use crate::settings::DEFAULT_UNREAD_TOTAL_BYTES;
    use crate::test_support::desktop_values;
    use t3dd_base::sync::MutexThroughPoison;
    use t3dd_base::{GIB, MIB};

    /// The published value is shared by the whole process: the tests that write it take
    /// turns.
    fn published_alone() -> std::sync::MutexGuard<'static, ()> {
        static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
        TURN.locked()
    }

    fn values() -> MemorySettingsValues {
        desktop_values(16_384, 16 * GIB)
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
        // Every level fits its two bits, read or simulated, beside the other.
        for read in [
            MemoryPressure::Normal,
            MemoryPressure::Warning,
            MemoryPressure::Critical,
        ] {
            publish_read(read);
            for simulated in [
                None,
                Some(MemoryPressure::Normal),
                Some(MemoryPressure::Warning),
                Some(MemoryPressure::Critical),
            ] {
                simulate_pressure(simulated);
                assert_eq!(pressure_parts(), (read, simulated));
                assert_eq!(pressure(), simulated.unwrap_or(read));
            }
        }
        simulate_pressure(None);
        publish_read(MemoryPressure::Normal);
        assert_eq!(pressure(), MemoryPressure::Normal);
    }

    #[test]
    fn available_memory_gives_its_levels() {
        let thresholds = PressureThresholds::from_values(&values());
        assert_eq!(thresholds.available_warning_bytes, 1000 * MIB);
        assert_eq!(
            thresholds.level_of_available(4 * GIB),
            MemoryPressure::Normal
        );
        assert_eq!(
            thresholds.level_of_available(900 * MIB),
            MemoryPressure::Warning
        );
        assert_eq!(
            thresholds.level_of_available(100 * MIB),
            MemoryPressure::Critical
        );
        // Each threshold belongs to its level; a byte above it, to the level above.
        let (warning, critical) = (
            thresholds.available_warning_bytes,
            thresholds.available_critical_bytes,
        );
        assert_eq!(
            thresholds.level_of_available(warning),
            MemoryPressure::Warning
        );
        assert_eq!(
            thresholds.level_of_available(warning + 1),
            MemoryPressure::Normal
        );
        assert_eq!(
            thresholds.level_of_available(critical),
            MemoryPressure::Critical
        );
        assert_eq!(
            thresholds.level_of_available(critical + 1),
            MemoryPressure::Warning
        );
    }

    #[test]
    fn the_interval_grows_at_rest_and_comes_back() -> Result<(), PressureSettingRefused> {
        assert_eq!(grow_interval(1000, 2.0, 10_000), 2000);
        assert_eq!(grow_interval(8000, 2.0, 10_000), 10_000);
        assert_eq!(grow_interval(1000, 1.0, 10_000), 1000);
        assert_eq!(grow_interval(1000, 1.5, 10_000), 1500);
        let mut watcher = PressureWatcher::new(&values(), Some(16 * GIB), 16 * GIB)?;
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
        watcher.apply_settings(&off)?;
        assert_eq!(watcher.next_interval(true), None);
        Ok(())
    }

    #[test]
    fn the_watcher_takes_its_values_in_range_as_given() -> Result<(), PressureSettingRefused> {
        // A ceiling set at 1.5 s and a factor of 3 give exactly those.
        let mut given = values();
        given.pressure_idle_poll_max_ms = 1500;
        given.pressure_idle_backoff_factor = 3.0;
        let mut watcher = PressureWatcher::new(&given, Some(16 * GIB), 16 * GIB)?;
        assert_eq!(watcher.next_interval(true), Some(1500));
        given.pressure_idle_poll_max_ms = 600_000;
        watcher.apply_settings(&given)?;
        assert_eq!(watcher.next_interval(true), Some(3000));
        assert_eq!(watcher.next_interval(true), Some(9000));
        Ok(())
    }

    /// One setting the watcher checks: its name, its range, read from its constants (or, for
    /// the ceiling at rest, from the base interval of the values), and how to write it.
    struct Checked {
        settings: &'static [&'static str],
        lowest: f64,
        highest: f64,
        zero_turns_off: bool,
        whole: bool,
        write: fn(&mut MemorySettingsValues, f64),
    }

    #[test]
    fn each_setting_is_taken_at_its_bounds_and_refused_past_them() {
        // The base interval at its default, the ceiling at rest at its highest: the range of
        // one never hangs on the value given to the other.
        let mut base = values();
        base.pressure_idle_poll_max_ms = PRESSURE_IDLE_POLL_MAX_MS_HIGHEST;
        let checked = [
            Checked {
                settings: &["memory.pressure.poll_interval_ms"],
                lowest: f64::from(PRESSURE_POLL_INTERVAL_MS_LOWEST),
                highest: f64::from(PRESSURE_POLL_INTERVAL_MS_HIGHEST),
                zero_turns_off: true,
                whole: true,
                write: |values, value| values.pressure_poll_interval_ms = value as u32,
            },
            Checked {
                settings: &[
                    "memory.pressure.idle_poll_max_ms",
                    "memory.pressure.poll_interval_ms",
                ],
                lowest: f64::from(base.pressure_poll_interval_ms),
                highest: f64::from(PRESSURE_IDLE_POLL_MAX_MS_HIGHEST),
                zero_turns_off: false,
                whole: true,
                write: |values, value| values.pressure_idle_poll_max_ms = value as u32,
            },
            Checked {
                settings: &["memory.pressure.idle_backoff_factor"],
                lowest: PRESSURE_IDLE_BACKOFF_FACTOR_LOWEST,
                highest: PRESSURE_IDLE_BACKOFF_FACTOR_HIGHEST,
                zero_turns_off: false,
                whole: false,
                write: |values, value| values.pressure_idle_backoff_factor = value,
            },
            Checked {
                settings: &["memory.pressure.psi_warning_percent"],
                lowest: PSI_WARNING_PERCENT_LOWEST,
                highest: PSI_WARNING_PERCENT_HIGHEST,
                zero_turns_off: false,
                whole: false,
                write: |values, value| values.pressure_psi_warning_percent = value,
            },
            Checked {
                settings: &["memory.pressure.psi_critical_percent"],
                lowest: PSI_CRITICAL_PERCENT_LOWEST,
                highest: PSI_CRITICAL_PERCENT_HIGHEST,
                zero_turns_off: false,
                whole: false,
                write: |values, value| values.pressure_psi_critical_percent = value,
            },
        ];
        assert_eq!(check_pressure_settings(&base), Ok(()));
        for case in checked {
            // The value next to a bound, outside: one unit for a whole number, the next real
            // for a real.
            let (under, over) = if case.whole {
                (case.lowest - 1.0, case.highest + 1.0)
            } else {
                (case.lowest.next_down(), case.highest.next_up())
            };
            for admitted in [case.lowest, case.highest] {
                let mut given = base;
                (case.write)(&mut given, admitted);
                assert_eq!(
                    check_pressure_settings(&given),
                    Ok(()),
                    "{:?} {admitted}",
                    case.settings
                );
            }
            for refused in [under, over] {
                let mut given = base;
                (case.write)(&mut given, refused);
                assert_eq!(
                    check_pressure_settings(&given),
                    Err(PressureSettingRefused {
                        settings: case.settings,
                        value: refused,
                        lowest: case.lowest,
                        highest: case.highest,
                        zero_turns_off: case.zero_turns_off,
                    }),
                    "{:?} {refused}",
                    case.settings
                );
            }
        }
        // 0 turns the reading off: in the range of the base interval.
        let mut off = base;
        off.pressure_poll_interval_ms = 0;
        assert_eq!(check_pressure_settings(&off), Ok(()));
    }

    #[test]
    fn a_value_out_of_its_range_is_refused_with_the_range() -> Result<(), PressureSettingRefused> {
        // The defaults are in their ranges.
        let mut watcher = PressureWatcher::new(&values(), Some(16 * GIB), 16 * GIB)?;
        // A backoff factor under its bound: refused with the range, never raised to it.
        let mut slow = values();
        slow.pressure_idle_backoff_factor = 0.5;
        let refused = PressureWatcher::new(&slow, Some(16 * GIB), 16 * GIB).err();
        let expected = PressureSettingRefused {
            settings: &["memory.pressure.idle_backoff_factor"],
            value: 0.5,
            lowest: PRESSURE_IDLE_BACKOFF_FACTOR_LOWEST,
            highest: PRESSURE_IDLE_BACKOFF_FACTOR_HIGHEST,
            zero_turns_off: false,
        };
        assert_eq!(refused, Some(expected));
        assert_eq!(expected.code(), codes::SETTING_OUT_OF_RANGE);
        assert_eq!(
            expected.to_string(),
            "`memory.pressure.idle_backoff_factor` is 0.5, out of its range: 1 to 16"
        );
        // Refused by `apply_settings` too, the watcher keeping what it had.
        assert_eq!(watcher.apply_settings(&slow), Err(expected));
        assert_eq!(watcher.next_interval(true), Some(2000));
        // A ceiling at rest under the base interval: its range starts at the base.
        let mut short = values();
        short.pressure_idle_poll_max_ms = 500;
        assert_eq!(
            watcher.apply_settings(&short),
            Err(PressureSettingRefused {
                settings: &[
                    "memory.pressure.idle_poll_max_ms",
                    "memory.pressure.poll_interval_ms",
                ],
                value: 500.0,
                lowest: 1000.0,
                highest: f64::from(PRESSURE_IDLE_POLL_MAX_MS_HIGHEST),
                zero_turns_off: false,
            })
        );
        // A base interval under its bound, which is not 0: the range says 0 turns it off.
        let mut quick = values();
        quick.pressure_poll_interval_ms = 10;
        let refused = watcher.apply_settings(&quick).err();
        assert!(refused.is_some_and(|refused| refused.zero_turns_off));
        assert!(refused.is_some_and(|refused| {
            refused
                .to_string()
                .ends_with(", or 0, which turns the reading off")
        }));
        // A stall share past the whole time, and a share that is not a number.
        for percent in [100.5, f64::NAN] {
            let mut stalled = values();
            stalled.pressure_psi_critical_percent = percent;
            assert!(
                watcher.apply_settings(&stalled).is_err_and(
                    |refused| refused.settings == ["memory.pressure.psi_critical_percent"]
                ),
                "{percent}"
            );
        }
        // A critical threshold on available memory equal to the warning one: taken.
        let mut equal = values();
        equal.pressure_available_critical_bytes = equal.pressure_available_warning_bytes;
        assert_eq!(check_pressure_settings(&equal), Ok(()));
        // Above it: refused.
        let mut crossed = values();
        crossed.pressure_available_critical_bytes = crossed.pressure_available_warning_bytes + 1;
        assert!(watcher.apply_settings(&crossed).is_err_and(|refused| {
            refused.settings
                == [
                    "memory.pressure.available_critical_bytes",
                    "memory.pressure.available_warning_bytes",
                ]
        }));
        assert_eq!(watcher.next_interval(true), Some(4000));
        Ok(())
    }

    #[test]
    fn an_absent_physical_memory_reads_its_setting() -> Result<(), PressureSettingRefused> {
        let _alone = published_alone();
        // The fact absent, the allowed memory is re-read against `memory.unread_total_bytes`.
        for unread in [3 * GIB, 5 * GIB] {
            let mut given = values();
            given.unread_total_bytes = unread;
            let mut watcher = PressureWatcher::new(&given, None, unread)?;
            let poll = watcher.poll(false);
            assert!(
                poll.allowed_bytes > 0 && poll.allowed_bytes <= unread,
                "{unread} {poll:?}"
            );
            #[cfg(not(any(target_os = "linux", target_os = "android")))]
            assert_eq!(poll.allowed_bytes, unread, "{poll:?}");
            // The setting's value is said not read, never read on the machine, with the
            // reason that says the setting is taken.
            if poll.allowed_bytes >= unread {
                assert_eq!(
                    poll.allowed_origin,
                    FactOrigin::Fallback {
                        reason: UNREAD_TOTAL_TAKEN
                    },
                    "{poll:?}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn a_poll_reads_the_machine_and_publishes_its_level() -> Result<(), PressureSettingRefused> {
        let _alone = published_alone();
        simulate_pressure(None);
        let facts = read_machine_memory_facts(DEFAULT_UNREAD_TOTAL_BYTES);
        // Whatever the level published before, the poll publishes the one it read, and
        // tells a change only away from it: every level, so that one of them is the level
        // read and the others are not.
        for before in [
            MemoryPressure::Critical,
            MemoryPressure::Warning,
            MemoryPressure::Normal,
        ] {
            publish_read(before);
            let mut watcher =
                PressureWatcher::new(&values(), facts.total_bytes, facts.allowed_bytes)?;
            let poll = watcher.poll(false);
            assert_eq!(pressure_parts(), (poll.reading.level, None), "{before:?}");
            assert_eq!(poll.in_force, poll.reading.level);
            assert_eq!(poll.changed, poll.in_force != before, "{before:?}");
        }
        // Under a simulation too, a level read that changed is told: the fact is the level read,
        // and the end of the simulation gives it back.
        simulate_pressure(Some(MemoryPressure::Critical));
        for before in MemoryPressure::ALL {
            publish_read(before);
            let mut watcher =
                PressureWatcher::new(&values(), facts.total_bytes, facts.allowed_bytes)?;
            let poll = watcher.poll(false);
            assert_eq!(poll.in_force, MemoryPressure::Critical);
            assert_eq!(poll.changed, poll.reading.level != before, "{before:?}");
        }
        simulate_pressure(None);
        publish_read(MemoryPressure::Normal);
        let mut watcher = PressureWatcher::new(&values(), facts.total_bytes, facts.allowed_bytes)?;
        let first = watcher.poll(false);
        assert!(!first.allowed_changed);
        assert_eq!(first.next_poll_ms, Some(1000));
        let total = facts.total_bytes.unwrap_or(DEFAULT_UNREAD_TOTAL_BYTES);
        assert!(first.allowed_bytes > 0 && first.allowed_bytes <= total);
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        assert!(matches!(
            first.reading.source,
            PressureSource::SystemSignal | PressureSource::KernelLevel
        ));
        #[cfg(target_os = "windows")]
        assert_eq!(first.reading.source, PressureSource::AvailableMemory);
        #[cfg(any(target_os = "linux", target_os = "android"))]
        assert!(matches!(
            first.reading.source,
            PressureSource::StallShares
                | PressureSource::GroupFreeMemory
                | PressureSource::AvailableMemory
        ));
        Ok(())
    }

    #[test]
    fn the_first_poll_tells_a_change_from_the_start() -> Result<(), PressureSettingRefused> {
        let _alone = published_alone();
        publish_read(MemoryPressure::Normal);
        simulate_pressure(None);
        let facts = read_machine_memory_facts(DEFAULT_UNREAD_TOTAL_BYTES);
        // Started at what the facts said, then the system's limit seen as different.
        let mut watcher = PressureWatcher::new(&values(), facts.total_bytes, 1)?;
        // A critical pressure before the first poll is a change, not a starting point.
        simulate_pressure(Some(MemoryPressure::Critical));
        let first = watcher.poll(false);
        simulate_pressure(None);
        assert_eq!(first.in_force, MemoryPressure::Critical);
        assert!(first.changed);
        assert!(first.allowed_changed);
        publish_read(MemoryPressure::Normal);
        Ok(())
    }
}
