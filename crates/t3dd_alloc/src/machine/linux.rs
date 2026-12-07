//! The readings of Linux and Android (one kernel): the page through `page_size`, the
//! memory and the control group limit through `sysinfo`, the cache line and the pressure
//! from kernel files read by the standard library. Designed, not measured: the CI runs
//! them on Linux; Android is compiled, and read on a device later.

use std::path::{Path, PathBuf};

use super::common_reads::SystemMemory;
pub(super) use super::common_reads::{read_page_bytes, read_total_bytes};
use super::psi::{allowed_under_group, memory_stat_value, parse_stall_shares, working_free_bytes};
use super::{FactOrigin, ProbeReading};
use crate::pressure::{PressureReading, PressureSource, PressureThresholds};
use crate::system_reads::{
    GroupHierarchy, GroupMount, MEMORY_CONTROLLER, group_folders, group_mounts, process_groups,
};

/// The kernel file of the cache line of the first core's first cache.
const CACHE_LINE_FILE: &str = "/sys/devices/system/cpu/cpu0/cache/index0/coherency_line_size";
/// The kernel file that names the control group of the process.
const OWN_GROUP_FILE: &str = "/proc/self/cgroup";
/// The kernel file that lists the mounts the process sees.
const OWN_MOUNTS_FILE: &str = "/proc/self/mountinfo";
/// Where the unified control group hierarchy is mounted.
const GROUP_ROOT: &str = "/sys/fs/cgroup";
/// The pressure file of a control group, in its folder.
const GROUP_PRESSURE_FILE: &str = "memory.pressure";
/// The memory counts of a control group, in its folder.
const GROUP_STAT_FILE: &str = "memory.stat";
/// Where the memory controller of the first control group hierarchy is mounted.
const LEGACY_MEMORY_ROOT: &str = "/sys/fs/cgroup/memory";
/// The inactive file cache of a group, in `memory.stat`, under the unified hierarchy.
const UNIFIED_INACTIVE_FILE_KEY: &str = "inactive_file";
/// The same under the first hierarchy, the group's subtree included.
const LEGACY_INACTIVE_FILE_KEY: &str = "total_inactive_file";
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
    let mut probe = PressureProbe::for_allowance();
    let limits = probe.group_limits();
    probe.allowed_from(limits.as_ref(), total_bytes)
}

/// Reads the pressure and the allowed memory, with one `System` kept from one reading to
/// the next and one reading of the control group per poll: the pressure file of the
/// process's control group, else the system-wide one; without either, the memory the group
/// still has for work when it has a limit, else the memory available on the machine,
/// against two thresholds.
pub(crate) struct PressureProbe {
    /// The pressure file found at creation, if any.
    stall_file: Option<PathBuf>,
    /// The group's `memory.stat` and the key of its inactive file cache, found at creation.
    stat_file: Option<(PathBuf, &'static str)>,
    /// The process, found at creation.
    pid: Option<sysinfo::Pid>,
    /// The system's memory, kept.
    memory: SystemMemory,
}

impl PressureProbe {
    pub(crate) fn new() -> Self {
        // The mounts read and parsed once, for the two searches of a file of the group.
        let mounts = own_mounts();
        Self {
            stall_file: find_stall_file(&mounts),
            stat_file: find_stat_file(&mounts),
            ..Self::for_allowance()
        }
    }

    /// A probe that reads the allowed memory only: no pressure file is looked for.
    fn for_allowance() -> Self {
        Self {
            stall_file: None,
            stat_file: None,
            pid: sysinfo::get_current_pid().ok(),
            memory: SystemMemory::new(),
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

    /// The smaller of the physical memory and the limit already read, and how it is known
    /// (`allowed_under_group`); the system is not read when the process is not found.
    fn allowed_from(
        &mut self,
        limits: Option<&sysinfo::CGroupLimits>,
        total_bytes: u64,
    ) -> (u64, FactOrigin) {
        let process_found = self.pid.is_some();
        let system_read = process_found && self.memory.system().is_some();
        allowed_under_group(
            process_found,
            system_read,
            limits.map(|limits| limits.total_memory),
            total_bytes,
        )
    }

    /// The pressure and the allowed memory now, from one reading of the group's limits,
    /// made at each call; the group's `memory.stat` is read only when the group has a
    /// limit and no pressure file answers. Allocates a little, on the service thread, at
    /// the pressure interval.
    pub(super) fn read_system(
        &mut self,
        thresholds: &PressureThresholds,
        total_bytes: u64,
    ) -> ProbeReading {
        let limits = self.group_limits();
        let (allowed_bytes, allowed_origin) = self.allowed_from(limits.as_ref(), total_bytes);
        ProbeReading {
            pressure: self.pressure(thresholds, limits.as_ref()),
            allowed_bytes,
            allowed_origin,
        }
    }

    /// The pressure, given the limits just read.
    fn pressure(
        &mut self,
        thresholds: &PressureThresholds,
        limits: Option<&sysinfo::CGroupLimits>,
    ) -> PressureReading {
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
                None => self.stall_file = find_stall_file(&own_mounts()),
            }
        }
        // In a container, the host's free memory says nothing of the container's limit:
        // the thresholds, drawn from the allowed memory, compare to what the group still
        // has for work, its inactive file cache counted as free (the kernel reclaims it
        // before anyone stalls).
        if let Some(limits) = limits {
            let inactive_file = self
                .stat_file
                .as_ref()
                .and_then(|(path, key)| {
                    let text = std::fs::read_to_string(path).ok()?;
                    memory_stat_value(&text, key)
                })
                .unwrap_or(0);
            let working_free =
                working_free_bytes(limits.free_memory, inactive_file, limits.total_memory);
            return PressureReading {
                level: thresholds.level_of_available(working_free),
                source: PressureSource::GroupFreeMemory,
            };
        }
        self.memory.available_reading(thresholds)
    }
}

/// The mounts of control groups the process sees, read and parsed once per search.
fn own_mounts() -> Vec<GroupMount> {
    group_mounts(&std::fs::read_to_string(OWN_MOUNTS_FILE).unwrap_or_default())
}

/// The `memory.stat` of the process's group and the key of its inactive file cache:
/// `total_inactive_file` (its subtree included) under the memory controller of the first
/// hierarchy, which holds the limit when it exists; else `inactive_file` under the unified
/// hierarchy. The group's folder is found through the mounts the process sees, as the
/// reading of the limits finds it, else at the usual mount points (`group_folders`).
fn find_stat_file(mounts: &[GroupMount]) -> Option<(PathBuf, &'static str)> {
    let text = std::fs::read_to_string(OWN_GROUP_FILE).ok()?;
    let groups = process_groups(&text);
    let legacy = groups
        .memory
        .map(|group| {
            group_folders(
                mounts,
                GroupHierarchy::Legacy(MEMORY_CONTROLLER),
                group,
                LEGACY_MEMORY_ROOT,
            )
        })
        .unwrap_or_default()
        .into_iter()
        .map(|found| (found.folder.join(GROUP_STAT_FILE), LEGACY_INACTIVE_FILE_KEY));
    let unified = groups
        .unified
        .map(|group| group_folders(mounts, GroupHierarchy::Unified, group, GROUP_ROOT))
        .unwrap_or_default()
        .into_iter()
        .map(|found| {
            (
                found.folder.join(GROUP_STAT_FILE),
                UNIFIED_INACTIVE_FILE_KEY,
            )
        });
    legacy.chain(unified).find(|(path, key)| {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| memory_stat_value(&text, key))
            .is_some()
    })
}

/// The pressure file to read: the control group's, found through the mounts the process
/// sees as `memory.stat` is (`group_folders`), else the system's; none without pressure
/// stall information.
fn find_stall_file(mounts: &[GroupMount]) -> Option<PathBuf> {
    let text = std::fs::read_to_string(OWN_GROUP_FILE).unwrap_or_default();
    process_groups(&text)
        .unified
        .map(|group| group_folders(mounts, GroupHierarchy::Unified, group, GROUP_ROOT))
        .unwrap_or_default()
        .into_iter()
        .map(|found| found.folder.join(GROUP_PRESSURE_FILE))
        .chain([PathBuf::from(SYSTEM_PRESSURE_FILE)])
        .find(|path| readable(path))
}

/// Whether a pressure file reads and parses.
fn readable(path: &Path) -> bool {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| parse_stall_shares(&text))
        .is_some()
}
