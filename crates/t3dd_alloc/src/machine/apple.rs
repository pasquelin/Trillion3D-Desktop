//! The readings of the Apple systems (macOS, iOS and iPadOS, tvOS, visionOS): kernel keys,
//! through `sysctl`. One kernel for all of them; iOS, iPadOS, tvOS and visionOS are
//! designed, not measured.

use sysctl::{Ctl, CtlValue, Sysctl};

use super::{FactOrigin, ProbeReading};
use crate::pressure::{MemoryPressure, PressureReading, PressureSource, PressureThresholds};

/// The key of the page size.
const PAGE_KEY: &str = "hw.pagesize";
/// The key of the cache line size.
const CACHE_LINE_KEY: &str = "hw.cachelinesize";
/// The key of the physical memory.
const MEMORY_KEY: &str = "hw.memsize";
/// The key of the kernel's memory pressure level.
const PRESSURE_KEY: &str = "kern.memorystatus_vm_pressure_level";

/// Fixed (standard): the kernel's level of a warning pressure (its levels are bits:
/// 1 normal, 2 warning, 4 critical).
const KERNEL_PRESSURE_WARNING: u64 = 2;
/// Fixed (standard): the kernel's level of a critical pressure.
const KERNEL_PRESSURE_CRITICAL: u64 = 4;

/// The value of an integer kernel key, whatever width the kernel gives it; `None` for a
/// negative number or a value that is not an integer.
fn integer_of(value: &CtlValue) -> Option<u64> {
    match *value {
        CtlValue::Int(v) | CtlValue::S32(v) => u64::try_from(v).ok(),
        CtlValue::Uint(v) | CtlValue::U32(v) => Some(u64::from(v)),
        CtlValue::Long(v) | CtlValue::S64(v) => u64::try_from(v).ok(),
        CtlValue::Ulong(v) | CtlValue::U64(v) => Some(v),
        CtlValue::U16(v) => Some(u64::from(v)),
        CtlValue::U8(v) => Some(u64::from(v)),
        CtlValue::S16(v) => u64::try_from(v).ok(),
        CtlValue::S8(v) => u64::try_from(v).ok(),
        _ => None,
    }
}

/// An integer kernel key.
fn read_key(name: &str) -> Result<u64, &'static str> {
    let ctl = Ctl::new(name).map_err(|_| "the kernel key is missing")?;
    let value = ctl.value().map_err(|_| "the kernel key cannot be read")?;
    integer_of(&value).ok_or("the kernel key is not a positive integer")
}

/// A key that fits 32 bits.
fn read_key_u32(name: &str) -> Result<u32, &'static str> {
    read_key(name).and_then(|v| u32::try_from(v).map_err(|_| "the kernel key is past 32 bits"))
}

pub(super) fn read_page_bytes() -> Result<u32, &'static str> {
    read_key_u32(PAGE_KEY)
}

pub(super) fn read_cache_line_bytes() -> Result<u32, &'static str> {
    read_key_u32(CACHE_LINE_KEY)
}

pub(super) fn read_total_bytes() -> Result<u64, &'static str> {
    read_key(MEMORY_KEY)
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

/// Reads the kernel's pressure level.
pub(crate) struct PressureProbe {
    /// The key, found once.
    key: Option<Ctl>,
}

impl PressureProbe {
    pub(crate) fn new() -> Self {
        Self {
            key: Ctl::new(PRESSURE_KEY).ok(),
        }
    }

    /// The pressure and the allowed memory now. Allocates a little, on the service
    /// thread, at the pressure interval.
    /// The origin of the allowed memory is the system's own: every caller reads
    /// through `PressureProbe::read`, the one reading of a probe, which says it.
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

    /// The kernel's level.
    fn pressure(&self) -> PressureReading {
        let Some(key) = &self.key else {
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
}
