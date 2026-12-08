//! The readings of the Apple systems (macOS, iOS and iPadOS, tvOS, visionOS): kernel keys,
//! through `sysctl`, and each change of the memory pressure, through the system's signal
//! (`t3dd_apple_pressure_signal`). One kernel for all of them; iOS, iPadOS, tvOS and visionOS
//! are designed, not measured.

use sysctl::{Ctl, CtlType, Sysctl};
use t3dd_apple_pressure_signal::SystemPressure;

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
        FactOrigin::Fallback {
            reason: "this system gives a program no reading of the memory it may use: the physical memory is taken",
        },
    )
}

/// Reads the kernel's pressure level: once the system's signal is armed, the level it last
/// posted, one atomic load; else the kernel key at each reading.
pub(crate) struct PressureProbe {
    /// Where each reading takes the level.
    source: LevelSource,
}

/// Where a reading of the pressure takes the level.
enum LevelSource {
    /// The system's signal is armed: each change of level comes from it; until its first,
    /// the level the key gave at arming is in force.
    Signal { at_arming: PressureReading },
    /// The signal could not be armed: the key, found once with its type, read by name at
    /// each reading.
    Key(Option<Ctl>),
}

impl PressureProbe {
    /// Arms the system's signal, then reads the key once (two allocations, at creation, off
    /// the frame): armed first, so that a change between the two is not lost.
    pub(crate) fn new() -> Self {
        let key = Ctl::new_with_type(PRESSURE_KEY, CtlType::Int, PRESSURE_FORMAT).ok();
        let source = if t3dd_apple_pressure_signal::arm() {
            LevelSource::Signal {
                at_arming: read_key(key.as_ref()),
            }
        } else {
            LevelSource::Key(key)
        };
        Self { source }
    }

    /// The pressure and the allowed memory now. With the signal armed, allocates nothing and
    /// calls nothing of the system; without it, allocates twice (the kernel key's library
    /// reads into a buffer of its own), on the service thread, at the pressure interval.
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

    /// The kernel's level: the signal's last, or the key's.
    fn pressure(&self) -> PressureReading {
        match &self.source {
            LevelSource::Key(key) => read_key(key.as_ref()),
            LevelSource::Signal { at_arming } => {
                t3dd_apple_pressure_signal::latest().map_or(*at_arming, |posted| PressureReading {
                    level: match posted {
                        SystemPressure::Normal => MemoryPressure::Normal,
                        SystemPressure::Warning => MemoryPressure::Warning,
                        SystemPressure::Critical => MemoryPressure::Critical,
                    },
                    source: PressureSource::KernelLevel,
                })
            }
        }
    }
}

/// The kernel's level, read from its key.
fn read_key(key: Option<&Ctl>) -> PressureReading {
    let Some(key) = key else {
        return PressureReading::unreadable("the kernel's pressure key is missing");
    };
    match key.value().ok().as_ref().and_then(integer_of) {
        Some(level) => PressureReading {
            level: if level >= KERNEL_PRESSURE_CRITICAL {
                MemoryPressure::Critical
            } else if level >= KERNEL_PRESSURE_WARNING {
                MemoryPressure::Warning
            } else {
                MemoryPressure::Normal
            },
            source: PressureSource::KernelLevel,
        },
        None => PressureReading::unreadable("the kernel's pressure key cannot be read"),
    }
}
