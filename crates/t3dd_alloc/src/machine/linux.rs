//! The readings of Linux and Android (one kernel): the page through `page_size`, the
//! memory through `sysinfo`, the cache line, the pressure and the limit of the control group
//! from kernel files read by the standard library. Designed, not measured: the CI runs
//! them on Linux; Android is compiled, and read on a device later.

use std::io::ErrorKind;

use super::common_reads::SystemMemory;
pub(super) use super::common_reads::{READS_TOTAL, read_page_bytes, read_total_bytes};
use super::group_memory::{GroupMemory, MemoryLimit, MemoryRoots, memory_limit, stall_shares};
use super::psi::allowed_under_group;
use super::{FactOrigin, ProbeReading};
use crate::own_groups::OwnGroups;
use crate::pressure::{PressureReading, PressureSource, PressureThresholds};

/// The kernel file of the cache line of the first core's first cache.
const CACHE_LINE_FILE: &str = "/sys/devices/system/cpu/cpu0/cache/index0/coherency_line_size";
/// The kernel file that names the control group of the process.
const OWN_GROUP_FILE: &str = "/proc/self/cgroup";
/// The kernel file that lists the mounts the process sees.
const OWN_MOUNTS_FILE: &str = "/proc/self/mountinfo";
/// Fixed (format): where the control groups are usually mounted, and the pressure file of the
/// whole system.
const USUAL_ROOTS: MemoryRoots<'static> = MemoryRoots {
    unified: "/sys/fs/cgroup",
    legacy: "/sys/fs/cgroup/memory",
    system_stall: "/proc/pressure/memory",
};
/// Why the limit of the memory is not known when the groups of the process do not read.
const GROUPS_UNREAD: &str =
    "the control groups of the process cannot be read: a limit put on its memory is not known";

/// Why the pressure of a limited group is not known when what it uses does not read.
const GROUP_USE_UNREAD: &str =
    "the memory used by a control group of the process cannot be read: what is free is not known";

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

/// The smaller of the physical memory and the limit of the process's control group.
pub(super) fn read_allowed_bytes(total_bytes: u64) -> (u64, FactOrigin) {
    PressureProbe::new()
        .read_limit(&read_groups(), total_bytes)
        .1
}

/// The groups of the process, the text of `/proc/self/cgroup`: empty on a kernel without control
/// groups, where nothing bounds the process.
fn read_groups() -> Result<String, &'static str> {
    match std::fs::read_to_string(OWN_GROUP_FILE) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(String::new()),
        Err(_) => Err(GROUPS_UNREAD),
    }
}

/// Reads the pressure and the allowed memory, with one `System` and the control groups found
/// kept from one reading to the next: the pressure file of the process's control group, else
/// the system-wide one; without either, the memory the group still has for work when it has a
/// limit, else the memory available on the machine, against two thresholds. A group is read
/// only when it is proven to be the process's (`OwnGroups`).
pub(crate) struct PressureProbe {
    /// The groups of the process, kept.
    own: OwnGroups,
    /// The system's memory, kept.
    memory: SystemMemory,
}

impl PressureProbe {
    pub(crate) fn new() -> Self {
        Self {
            own: OwnGroups::default(),
            memory: SystemMemory::new(),
        }
    }

    /// The limit of the process's group among `groups`, and the memory allowed under it, the
    /// mounts read again.
    fn read_limit(
        &mut self,
        groups: &Result<String, &'static str>,
        total_bytes: u64,
    ) -> (Option<MemoryLimit>, (u64, FactOrigin)) {
        self.own
            .take_mounts(std::fs::read_to_string(OWN_MOUNTS_FILE).ok().as_deref());
        let GroupMemory { limit, unknown } = match groups {
            Ok(groups) => memory_limit(&mut self.own, groups, USUAL_ROOTS, total_bytes),
            Err(reason) => GroupMemory::unknown(reason),
        };
        let bytes = limit.as_ref().map(|limit| limit.bytes);
        (limit, allowed_under_group(bytes, unknown, total_bytes))
    }

    /// The pressure and the allowed memory now, from one reading of the groups of the process;
    /// the group's `memory.stat` is read only when the group has a limit and no pressure file
    /// answers. Allocates a little, on the service thread, at the pressure interval.
    pub(super) fn read_system(
        &mut self,
        thresholds: &PressureThresholds,
        total_bytes: u64,
    ) -> ProbeReading {
        let groups = read_groups();
        let (limit, (allowed_bytes, allowed_origin)) = self.read_limit(&groups, total_bytes);
        ProbeReading {
            pressure: self.pressure(thresholds, &groups.unwrap_or_default(), limit.as_ref()),
            allowed_bytes,
            allowed_origin,
        }
    }

    /// The pressure, given the groups of the process and the limit just read.
    fn pressure(
        &mut self,
        thresholds: &PressureThresholds,
        groups: &str,
        limit: Option<&MemoryLimit>,
    ) -> PressureReading {
        if let Some(shares) = stall_shares(&mut self.own, groups, USUAL_ROOTS) {
            return PressureReading {
                level: shares.level(thresholds),
                source: PressureSource::StallShares,
            };
        }
        // In a container, the host's free memory says nothing of the container's limit: the
        // thresholds, drawn from the allowed memory, compare to what the group still has for
        // work.
        if let Some(limit) = limit {
            return match limit.working_free() {
                Some(free) => PressureReading {
                    level: thresholds.level_of_available(free),
                    source: PressureSource::GroupFreeMemory,
                },
                None => PressureReading::unreadable(GROUP_USE_UNREAD),
            };
        }
        self.memory.available_reading(thresholds)
    }
}
