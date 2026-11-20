//! The readings of Linux and Android (one kernel): the page through `page_size`, the
//! memory and the control group limit through `sysinfo`, the cache line and the pressure
//! from kernel files read by the standard library. Designed, not measured: the CI runs
//! them on Linux; Android is compiled, and read on a device later.

use std::path::{Path, PathBuf};

use super::FactOrigin;
use super::psi::{parse_stall_shares, unified_group_path};
use crate::pressure::{PressureReading, PressureSource, PressureThresholds};

/// The kernel file of the cache line of the first core's first cache.
const CACHE_LINE_FILE: &str = "/sys/devices/system/cpu/cpu0/cache/index0/coherency_line_size";
/// The kernel file that names the control group of the process.
const OWN_GROUP_FILE: &str = "/proc/self/cgroup";
/// Where the unified control group hierarchy is mounted.
const GROUP_ROOT: &str = "/sys/fs/cgroup";
/// The pressure file of a control group, in its folder.
const GROUP_PRESSURE_FILE: &str = "memory.pressure";
/// The system-wide pressure file.
const SYSTEM_PRESSURE_FILE: &str = "/proc/pressure/memory";

pub(super) fn read_page_bytes() -> Result<u32, &'static str> {
    u32::try_from(page_size::get()).map_err(|_| "the page size is past 32 bits")
}

pub(super) fn read_cache_line_bytes() -> Result<u32, &'static str> {
    let from_file = std::fs::read_to_string(CACHE_LINE_FILE)
        .ok()
        .and_then(|text| text.trim().parse::<u32>().ok())
        .filter(|line| *line > 0);
    match from_file {
        Some(line) => Ok(line),
        None => cache_line_from_processor(),
    }
}

/// On x86-64, the identification instruction gives the line.
#[cfg(target_arch = "x86_64")]
fn cache_line_from_processor() -> Result<u32, &'static str> {
    super::x86::cache_line_bytes()
}

/// Elsewhere, nothing more to read.
#[cfg(not(target_arch = "x86_64"))]
fn cache_line_from_processor() -> Result<u32, &'static str> {
    Err("the kernel does not give the cache line")
}

pub(super) fn read_total_bytes() -> Result<u64, &'static str> {
    let mut system = sysinfo::System::new().map_err(|_| "the system's memory cannot be read")?;
    system.refresh_memory();
    match system.total_memory() {
        0 => Err("the system gives no physical memory"),
        total => Ok(total),
    }
}

/// The smaller of the physical memory and the limit of the process's control group.
pub(super) fn read_allowed_bytes(total_bytes: u64) -> (u64, FactOrigin) {
    let Ok(pid) = sysinfo::get_current_pid() else {
        return (
            total_bytes,
            FactOrigin::Fallback {
                reason: "the process cannot be found",
            },
        );
    };
    let Ok(mut system) = sysinfo::System::new() else {
        return (
            total_bytes,
            FactOrigin::Fallback {
                reason: "the system cannot be read",
            },
        );
    };
    system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(&[pid]),
        false,
        sysinfo::ProcessRefreshKind::nothing(),
    );
    let limit = system
        .process(pid)
        .and_then(sysinfo::Process::cgroup_limits)
        .map(|limits| limits.total_memory)
        .filter(|limit| *limit > 0);
    (
        limit.map_or(total_bytes, |limit| limit.min(total_bytes)),
        FactOrigin::Read,
    )
}

/// Reads the pressure: the pressure file of the process's control group, else the
/// system-wide one, else the available memory against two thresholds.
pub(crate) struct PressureProbe {
    /// The pressure file found at creation, if any.
    stall_file: Option<PathBuf>,
    /// For the rule of the available memory, made on first use.
    system: Option<sysinfo::System>,
}

impl PressureProbe {
    pub(crate) fn new() -> Self {
        Self {
            stall_file: find_stall_file(),
            system: None,
        }
    }

    /// The level now. Allocates a little, on the service thread, at the pressure interval.
    pub(crate) fn read(&mut self, thresholds: &PressureThresholds) -> PressureReading {
        if let Some(path) = &self.stall_file {
            let shares = std::fs::read_to_string(path)
                .ok()
                .and_then(|text| parse_stall_shares(&text));
            match shares {
                Some(shares) => {
                    return PressureReading {
                        level: shares.level(thresholds),
                        source: PressureSource::StallShares,
                    };
                }
                // The file went away (the group moved): look again next time.
                None => self.stall_file = find_stall_file(),
            }
        }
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

/// The pressure file to read: the control group's, else the system's; none without
/// pressure stall information.
fn find_stall_file() -> Option<PathBuf> {
    let group = std::fs::read_to_string(OWN_GROUP_FILE)
        .ok()
        .and_then(|text| {
            unified_group_path(&text).map(|group| {
                Path::new(GROUP_ROOT)
                    .join(group.trim_start_matches('/'))
                    .join(GROUP_PRESSURE_FILE)
            })
        });
    group
        .filter(|path| readable(path))
        .or_else(|| Some(PathBuf::from(SYSTEM_PRESSURE_FILE)).filter(|path| readable(path)))
}

/// Whether a pressure file reads and parses.
fn readable(path: &Path) -> bool {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| parse_stall_shares(&text))
        .is_some()
}
