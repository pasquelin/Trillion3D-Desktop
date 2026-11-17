//! Readings of this process on macOS, through safe interfaces only: its footprint
//! (`phys_footprint`, the figure of Activity Monitor) and its lifetime peak by `libproc`
//! (`proc_pid_rusage`), its resident size by `memory-stats` (`resident_size`), its thread count
//! and its start time by `libproc` (`proc_pidinfo`), and the malloc zones the system gives it by
//! `vmmap`.

use crate::harness::mib;
use libproc::bsd_info::BSDInfo;
use libproc::pid_rusage::{RUsageInfoV4, pidrusage};
use libproc::proc_pid::pidinfo;
use libproc::task_info::TaskAllInfo;
use serde_json::{Value, json};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The memory of the process at one moment, in bytes; `None` where a reading failed.
#[derive(Clone, Copy, Default)]
pub struct Memory {
    pub footprint: Option<u64>,
    pub resident: Option<u64>,
    pub lifetime_peak_footprint: Option<u64>,
}

fn pid() -> i32 {
    // A process number of macOS fits in i32.
    i32::try_from(std::process::id()).unwrap_or(i32::MAX)
}

/// The memory of the process now. Neither reading allocates when it succeeds.
pub fn memory() -> Memory {
    let usage = pidrusage::<RUsageInfoV4>(pid()).ok();
    Memory {
        footprint: usage.as_ref().map(|u| u.ri_phys_footprint),
        resident: memory_stats::memory_stats().map(|m| m.physical_mem as u64),
        lifetime_peak_footprint: usage.as_ref().map(|u| u.ri_lifetime_max_phys_footprint),
    }
}

/// The footprint of the process now, alone (`pidrusage`): the reading made during a load.
pub fn footprint() -> Option<u64> {
    pidrusage::<RUsageInfoV4>(pid())
        .ok()
        .map(|u| u.ri_phys_footprint)
}

/// When the system started this process (`proc_pidinfo`, to the microsecond).
pub fn process_start() -> Option<SystemTime> {
    let info = pidinfo::<BSDInfo>(pid(), 0).ok()?;
    UNIX_EPOCH.checked_add(
        Duration::from_secs(info.pbi_start_tvsec) + Duration::from_micros(info.pbi_start_tvusec),
    )
}

impl Memory {
    pub fn to_json(self) -> Value {
        json!({
            "footprint_mib": self.footprint.map(mib),
            "resident_mib": self.resident.map(mib),
            "lifetime_peak_footprint_mib": self.lifetime_peak_footprint.map(mib),
        })
    }
}

/// The number of threads of the process now.
pub fn threads() -> Option<u64> {
    pidinfo::<TaskAllInfo>(pid(), 0)
        .ok()
        .and_then(|info| u64::try_from(info.ptinfo.pti_threadnum).ok())
}

/// The malloc zones of the process as `vmmap --summary` lists them (the table that follows the
/// header `MALLOC ZONE`), or why it could not be read. It runs a program: read outside any
/// timing.
pub fn malloc_zones() -> Value {
    let output = Command::new("/usr/bin/vmmap")
        .args(["--summary", &std::process::id().to_string()])
        .output();
    match output {
        Err(e) => json!({ "error": e.to_string() }),
        Ok(out) if !out.status.success() => json!({
            "error": format!("vmmap: {}", out.status),
            "stderr": String::from_utf8_lossy(&out.stderr).lines().take(5).collect::<Vec<_>>(),
        }),
        Ok(out) => {
            let text = String::from_utf8_lossy(&out.stdout);
            let table: Vec<&str> = text
                .lines()
                .skip_while(|l| !l.trim_start().starts_with("MALLOC ZONE"))
                .take_while(|l| !l.trim().is_empty())
                .collect();
            json!({ "malloc_zone_table": table })
        }
    }
}
