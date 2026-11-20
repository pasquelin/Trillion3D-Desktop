//! The readings of Linux and Android (one kernel): the page through `page_size`, the
//! memory and the control group limit through `sysinfo`, the cache line and the pressure
//! from kernel files read by the standard library. Designed, not measured: the CI runs
//! them on Linux; Android is compiled, and read on a device later.

use std::path::{Path, PathBuf};

use super::FactOrigin;
use super::common_reads::SystemMemory;
pub(super) use super::common_reads::{read_page_bytes, read_total_bytes};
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

/// The smaller of the physical memory and the limit of the process's control group; read
/// through a probe made for it, which looks for no pressure file.
pub(super) fn read_allowed_bytes(total_bytes: u64) -> (u64, FactOrigin) {
    PressureProbe::for_allowance().allowance(total_bytes)
}

/// Reads the pressure and the allowed memory, with one `System` kept from one reading to
/// the next: the pressure file of the process's control group, else the system-wide one;
/// without either, the memory free in the control group when it has a limit, else the
/// memory available on the machine, against two thresholds.
pub(crate) struct PressureProbe {
    /// The pressure file found at creation, if any.
    stall_file: Option<PathBuf>,
    /// The process, found at creation.
    pid: Option<sysinfo::Pid>,
    /// The system's memory, kept.
    memory: SystemMemory,
    /// The control group limit `read` just took its level from, for the `allowance` that
    /// follows it in the same poll: the group's files are read once per poll, not twice.
    group_limit_just_read: Option<u64>,
}

impl PressureProbe {
    pub(crate) fn new() -> Self {
        Self {
            stall_file: find_stall_file(),
            ..Self::for_allowance()
        }
    }

    /// A probe that reads the allowed memory only: no pressure file is looked for.
    fn for_allowance() -> Self {
        Self {
            stall_file: None,
            pid: sysinfo::get_current_pid().ok(),
            memory: SystemMemory::new(),
            group_limit_just_read: None,
        }
    }

    /// The limits of the process's control group, if it has a memory limit. The process
    /// is listed once, at the first call; the group's files are read at each.
    fn group_limits(&mut self) -> Option<sysinfo::CGroupLimits> {
        let pid = self.pid?;
        let system = self.memory.system()?;
        if system.process(pid).is_none() {
            system.refresh_processes_specifics(
                sysinfo::ProcessesToUpdate::Some(&[pid]),
                false,
                sysinfo::ProcessRefreshKind::nothing().without_tasks(),
            );
        }
        system
            .process(pid)
            .and_then(sysinfo::Process::cgroup_limits)
            .filter(|limits| limits.total_memory > 0)
    }

    /// The smaller of the physical memory and the limit of the control group.
    pub(crate) fn allowance(&mut self, total_bytes: u64) -> (u64, FactOrigin) {
        if self.pid.is_none() {
            return (
                total_bytes,
                FactOrigin::Fallback {
                    reason: "the process cannot be found",
                },
            );
        }
        if self.memory.system().is_none() {
            return (
                total_bytes,
                FactOrigin::Fallback {
                    reason: "the system cannot be read",
                },
            );
        }
        let limit = self
            .group_limit_just_read
            .take()
            .or_else(|| self.group_limits().map(|limits| limits.total_memory));
        (
            limit.map_or(total_bytes, |limit| limit.min(total_bytes)),
            FactOrigin::Read,
        )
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
        // In a container, the host's free memory says nothing of the container's limit:
        // the thresholds, drawn from the allowed memory, compare to what the group has left.
        if let Some(limits) = self.group_limits() {
            self.group_limit_just_read = Some(limits.total_memory);
            return PressureReading {
                level: thresholds.level_of_available(limits.free_memory),
                source: PressureSource::GroupFreeMemory,
            };
        }
        self.memory.available_reading(thresholds)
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
