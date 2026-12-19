//! The readings of the Apple systems (macOS, iOS and iPadOS, tvOS, visionOS): kernel keys,
//! through `sysctl`, and each change of the memory pressure, through the system's signal
//! (`t3dd_apple_pressure_signal`). One kernel for all of them; iOS, iPadOS, tvOS and visionOS
//! are designed, not measured.

use std::sync::OnceLock;

use sysctl::{Ctl, CtlType, Sysctl};
use t3dd_apple_pressure_signal::{Posted, SystemPressure};

use super::{FactOrigin, ProbeReading};
use crate::pressure::{MemoryPressure, PressureReading, PressureSource, PressureThresholds};
use crate::system_reads::{integer_of, kernel_integer};

/// The key of the page size.
const PAGE_KEY: &str = "hw.pagesize";
/// The key of the cache line size.
const CACHE_LINE_KEY: &str = "hw.cachelinesize";
/// The key of the physical memory.
const MEMORY_KEY: &str = "hw.memsize";
/// The key of the kernel's memory pressure level.
const PRESSURE_KEY: &str = "kern.memorystatus_vm_pressure_level";
/// Fixed (format): the kernel's format of the pressure key, a signed 32-bit integer. Given
/// with its name, the key is read by name in two calls to the kernel and two allocations
/// (the name made a C string, the value's buffer), where reading it by its identifier asks
/// the kernel its format first, in three calls and five allocations.
const PRESSURE_FORMAT: &str = "I";

/// Fixed (standard): the kernel's level of a warning pressure (its levels are bits:
/// 1 normal, 2 warning, 4 critical).
const KERNEL_PRESSURE_WARNING: u64 = 2;
/// Fixed (standard): the kernel's level of a critical pressure.
const KERNEL_PRESSURE_CRITICAL: u64 = 4;

/// A key that fits 32 bits.
fn read_key_u32(name: &str) -> Result<u32, &'static str> {
    kernel_integer(name)
        .and_then(|v| u32::try_from(v).map_err(|_| "the kernel key is past 32 bits"))
}

pub(super) fn read_page_bytes() -> Result<u32, &'static str> {
    read_key_u32(PAGE_KEY)
}

pub(super) fn read_cache_line_bytes() -> Result<u32, &'static str> {
    read_key_u32(CACHE_LINE_KEY)
}

/// The physical memory has a reading here.
pub(super) const READS_TOTAL: bool = true;

pub(super) fn read_total_bytes() -> Result<u64, &'static str> {
    kernel_integer(MEMORY_KEY)
}

/// macOS exposes no limit per process: the allowed memory is the physical memory, and
/// that is what the system says.
#[cfg(target_os = "macos")]
pub(super) fn read_allowed_bytes(total_bytes: u64) -> (u64, FactOrigin) {
    (total_bytes, FactOrigin::Read)
}

/// iOS, iPadOS, tvOS and visionOS stop a program well under the physical memory, at a
/// limit no safe interface gives: the physical memory is taken, and the facts say so.
#[cfg(not(target_os = "macos"))]
pub(super) fn read_allowed_bytes(total_bytes: u64) -> (u64, FactOrigin) {
    (
        total_bytes,
        FactOrigin::NoReading {
            reason: "this system gives a program no reading of the memory it may use: the physical memory is taken",
        },
    )
}

/// Reads the kernel's pressure level: once the system's signal is armed, the level it holds,
/// one atomic load at the normal level; else the kernel key at each reading.
pub(crate) struct PressureProbe {
    /// Where each reading takes the level.
    source: LevelSource,
}

/// Where a reading of the pressure takes the level.
enum LevelSource {
    /// The system's signal is armed: at the normal level, each rise comes from it; under
    /// pressure, or when it marks a level to read again, the key is read at each pass.
    Signal,
    /// The signal could not be armed: the key, read by name at each reading.
    Key,
}

/// The pressure key, found once with its type, shared by the probes of the process; `None`
/// when it is missing.
static PRESSURE_CTL: OnceLock<Option<Ctl>> = OnceLock::new();

/// The pressure key; found at the first call, on the service thread.
fn pressure_key() -> Option<&'static Ctl> {
    PRESSURE_CTL
        .get_or_init(|| Ctl::new_with_type(PRESSURE_KEY, CtlType::Int, PRESSURE_FORMAT).ok())
        .as_ref()
}

impl PressureProbe {
    /// Arms the system's signal, then reads the key once (two allocations, at creation, off the
    /// frame) and gives the level to the signal: armed first, so that a change between the two
    /// is not lost; a key unreadable then marks the level to read again.
    pub(crate) fn new() -> Self {
        let source = if t3dd_apple_pressure_signal::arm() {
            let seen = t3dd_apple_pressure_signal::posted();
            let _settled = t3dd_apple_pressure_signal::settle(seen, system_level(read_key()));
            LevelSource::Signal
        } else {
            LevelSource::Key
        };
        Self { source }
    }

    /// The pressure and the allowed memory now. With the signal armed at the normal level,
    /// allocates nothing and calls nothing of the system; under pressure, or without the
    /// signal, allocates twice (the kernel key's library reads into a buffer of its own), on
    /// the service thread, at the pressure interval.
    pub(super) fn read_system(
        &mut self,
        _thresholds: &PressureThresholds,
        total_bytes: u64,
    ) -> ProbeReading {
        let (allowed_bytes, allowed_origin) = read_allowed_bytes(total_bytes);
        ProbeReading {
            pressure: self.pressure(),
            allowed_bytes,
            allowed_origin,
        }
    }

    /// The kernel's level: the signal's, the key's when the signal asks it.
    fn pressure(&self) -> PressureReading {
        match self.source {
            LevelSource::Key => read_key(),
            LevelSource::Signal => {
                let seen = t3dd_apple_pressure_signal::posted();
                let (reading, read) = under_signal(seen, read_key);
                if let Some(read) = read {
                    let _settled = t3dd_apple_pressure_signal::settle(seen, read);
                }
                reading
            }
        }
    }
}

/// The reading under the signal, which held `seen`: the level held, while it is normal and not
/// marked; else the key read (`read_key`), and what to give back to the signal (`Some`): the
/// level read, or `None` when the key cannot be read, which keeps the level held, marked.
fn under_signal(
    seen: Posted,
    read_key: impl FnOnce() -> PressureReading,
) -> (PressureReading, Option<Option<SystemPressure>>) {
    let held = seen.level().map(|level| PressureReading {
        level: engine_level(level),
        source: PressureSource::SystemSignal,
    });
    if !seen.to_read() {
        return (held.unwrap_or_else(read_key), None);
    }
    let read = read_key();
    match (system_level(read), held) {
        (Some(level), _) => (read, Some(Some(level))),
        (None, Some(held)) => (held, Some(None)),
        (None, None) => (read, Some(None)),
    }
}

/// The level of the signal, in the engine's words.
const fn engine_level(level: SystemPressure) -> MemoryPressure {
    match level {
        SystemPressure::Normal => MemoryPressure::Normal,
        SystemPressure::Warning => MemoryPressure::Warning,
        SystemPressure::Critical => MemoryPressure::Critical,
    }
}

/// The level of a reading of the key, in the signal's words; `None` when it was not read.
const fn system_level(reading: PressureReading) -> Option<SystemPressure> {
    if let PressureSource::Unreadable { .. } = reading.source {
        return None;
    }
    Some(match reading.level {
        MemoryPressure::Normal => SystemPressure::Normal,
        MemoryPressure::Warning => SystemPressure::Warning,
        MemoryPressure::Critical => SystemPressure::Critical,
    })
}

/// The kernel's level, read from its key.
fn read_key() -> PressureReading {
    let Some(key) = pressure_key() else {
        return PressureReading::unreadable("the kernel's pressure key is missing");
    };
    match key.value().ok().as_ref().and_then(integer_of) {
        Some(value) => PressureReading {
            level: level_of_kernel(value),
            source: PressureSource::KernelLevel,
        },
        None => PressureReading::unreadable("the kernel's pressure key cannot be read"),
    }
}

/// The engine's level of the kernel's value of the key.
const fn level_of_kernel(value: u64) -> MemoryPressure {
    if value >= KERNEL_PRESSURE_CRITICAL {
        MemoryPressure::Critical
    } else if value >= KERNEL_PRESSURE_WARNING {
        MemoryPressure::Warning
    } else {
        MemoryPressure::Normal
    }
}

/// On the Apple systems, the reading of the kernel's pressure key now, with the thresholds and
/// the conversion of the probe: what the tests compare the signal's level with.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub fn kernel_pressure_now() -> PressureReading {
    read_key()
}

/// On the Apple systems, the level the system's memory pressure signal holds now, in the
/// engine's words; `None` when nothing was posted.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub fn signal_pressure_now() -> Option<MemoryPressure> {
    t3dd_apple_pressure_signal::posted()
        .level()
        .map(engine_level)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reading of the key at `level`.
    const fn key_at(level: MemoryPressure) -> PressureReading {
        PressureReading {
            level,
            source: PressureSource::KernelLevel,
        }
    }

    /// A key that cannot be read.
    const UNREADABLE: PressureReading = PressureReading::unreadable("no key in this test");

    #[test]
    fn at_the_normal_level_the_key_is_not_read() {
        let seen = Posted::for_test(Some(SystemPressure::Normal), false);
        let (reading, read) = under_signal(seen, || unreachable!("the key is read"));
        assert_eq!(reading.level, MemoryPressure::Normal);
        assert_eq!(reading.source, PressureSource::SystemSignal);
        assert_eq!(read, None);
    }

    #[test]
    fn a_level_the_signal_posts_is_read_and_kept_when_the_key_agrees_or_fails() {
        let critical = Posted::for_test(Some(SystemPressure::Critical), false);
        let (reading, read) = under_signal(critical, || key_at(MemoryPressure::Critical));
        assert_eq!(reading, key_at(MemoryPressure::Critical));
        assert_eq!(read, Some(Some(SystemPressure::Critical)));
        let (reading, read) = under_signal(critical, || UNREADABLE);
        assert_eq!(reading.level, MemoryPressure::Critical);
        assert_eq!(reading.source, PressureSource::SystemSignal);
        assert_eq!(read, Some(None));
    }

    #[test]
    fn a_warning_without_its_event_back_returns_to_normal_at_the_next_pass() {
        let warning = Posted::for_test(Some(SystemPressure::Warning), false);
        let (reading, read) = under_signal(warning, || key_at(MemoryPressure::Normal));
        assert_eq!(reading, key_at(MemoryPressure::Normal));
        assert_eq!(read, Some(Some(SystemPressure::Normal)));
    }

    #[test]
    fn a_level_marked_or_never_known_is_read_again() {
        let marked = Posted::for_test(Some(SystemPressure::Normal), true);
        let (reading, read) = under_signal(marked, || key_at(MemoryPressure::Warning));
        assert_eq!(reading, key_at(MemoryPressure::Warning));
        assert_eq!(read, Some(Some(SystemPressure::Warning)));
        // A key unreadable at arming, and still: the reading says why.
        let unknown = Posted::for_test(None, true);
        let (reading, read) = under_signal(unknown, || UNREADABLE);
        assert_eq!(reading, UNREADABLE);
        assert_eq!(read, Some(None));
    }
}
