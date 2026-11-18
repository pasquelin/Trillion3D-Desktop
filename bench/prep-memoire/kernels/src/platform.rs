//! Readings of this process on macOS, through safe interfaces only: its footprint
//! (`phys_footprint`, the figure of Activity Monitor) and its lifetime peak by `libproc`
//! (`proc_pid_rusage`), its resident size by `memory-stats` (`resident_size`), its thread count
//! and its start time by `libproc` (`proc_pidinfo`), the malloc zones the system gives it by
//! `vmmap`, and the totals of its memory by kind, among them what the system holds reclaimable,
//! by `footprint`.
//!
//! The bench runs on macOS only (README.md): elsewhere this module is left out, and the build
//! stops on what needs it.
#![cfg(target_os = "macos")]

use crate::harness::mib;
use libproc::bsd_info::BSDInfo;
use libproc::pid_rusage::{RUsageInfoV4, pidrusage};
use libproc::proc_pid::pidinfo;
use libproc::task_info::TaskAllInfo;
use serde_json::{Value, json};
use std::path::Path;
use std::process::{Command, Stdio};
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

/// The name the system gives its cache line size under `sysctl`: a name of macOS, like the
/// paths of `footprint` and `vmmap`, not a setting.
const CACHE_LINE_SYSCTL: &str = "hw.cachelinesize";

/// The cache line of this machine, in bytes (`sysctl hw.cachelinesize`), or why it could not be
/// read.
pub fn cache_line_bytes() -> Result<u64, String> {
    read_sysctl_whole(CACHE_LINE_SYSCTL)
}

/// The control `name` of `sysctl` (`Ctl::new`) and its first value (`value`), a whole number at
/// least zero; or why the control could not be opened or read, or why its value is not one. The
/// one way the bench opens a control: the reading of the pressure (D2, before the measure and in
/// it) and that of the cache line go through it, and refuse alike a control that is not a
/// number.
pub fn open_sysctl(name: &str) -> Result<(sysctl::Ctl, u64), String> {
    use sysctl::Sysctl as _;
    let fail = |e: sysctl::SysctlError| format!("sysctl {name}: {e}");
    let ctl = sysctl::Ctl::new(name).map_err(fail)?;
    let value = ctl.value().map_err(fail)?;
    let whole = whole_of(&value)
        .ok_or_else(|| format!("sysctl {name}: {value:?} is not a whole number"))?;
    Ok((ctl, whole))
}

/// One reading of the control `name` as a whole number at least zero ([`open_sysctl`]), or why
/// it is not one.
pub fn read_sysctl_whole(name: &str) -> Result<u64, String> {
    open_sysctl(name).map(|(_, whole)| whole)
}

/// A value of `sysctl` as a whole number at least zero, when it is one.
fn whole_of(value: &sysctl::CtlValue) -> Option<u64> {
    use sysctl::CtlValue as V;
    match *value {
        V::Int(n) | V::S32(n) => u64::try_from(n).ok(),
        V::S64(n) | V::Long(n) => u64::try_from(n).ok(),
        V::S8(n) => u64::try_from(n).ok(),
        V::S16(n) => u64::try_from(n).ok(),
        V::Uint(n) | V::U32(n) => Some(u64::from(n)),
        V::Ulong(n) | V::U64(n) => Some(n),
        V::U8(n) => Some(u64::from(n)),
        V::U16(n) => Some(u64::from(n)),
        _ => None,
    }
}

/// The number of threads of the process now.
pub fn threads() -> Option<u64> {
    pidinfo::<TaskAllInfo>(pid(), 0)
        .ok()
        .and_then(|info| u64::try_from(info.ptinfo.pti_threadnum).ok())
}

/// The totals of this process's memory by kind, as `/usr/bin/footprint` counts them, in bytes.
pub struct Kinds {
    /// Resident memory marked available for reuse, which the system can take back at any time
    /// without writing it out (`Reclaimable`).
    pub reclaimable: u64,
    /// Memory written to, neither backed by a file nor reclaimable: the footprint (`Dirty`).
    pub dirty: u64,
    /// The part of `dirty` compressed or swapped out (`(Swapped)`).
    pub swapped: u64,
    /// The footprint of the process as the tool totals it.
    pub footprint: u64,
    /// The `phys_footprint` the tool reads with it (its auxiliary data): `footprint` should
    /// equal it.
    pub phys_footprint: Option<u64>,
}

/// The totals of this process's memory by kind: `/usr/bin/footprint --pid <pid> -f bytes -w
/// --json <file>`, its JSON read back from `file` (the tool writes it only to a file, which
/// stays with the raw outputs); or why it could not be read. It runs a program: read outside
/// any timing.
pub fn kinds(file: &Path) -> Result<Kinds, String> {
    let pid = std::process::id();
    let out = Command::new("/usr/bin/footprint")
        .args(["--pid", &pid.to_string(), "-f", "bytes", "-w", "--json"])
        .arg(file)
        // Its text is not read (the JSON is in `file`); its errors are.
        .stdout(Stdio::null())
        .output()
        .map_err(|e| format!("footprint: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "footprint: {}: {}",
            out.status,
            stderr.lines().next().unwrap_or("")
        ));
    }
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let json: Value = serde_json::from_str(&text).map_err(|e| format!("footprint: {e}"))?;
    kinds_of(&json, pid)
}

/// The totals of the process `pid` in the JSON of `footprint`: its entry of `processes`, each
/// column summed over its categories (a category `total`, which the tool writes only at times,
/// left out), in units of `bytes per unit`.
fn kinds_of(json: &Value, pid: u32) -> Result<Kinds, String> {
    let unit = json["bytes per unit"]
        .as_u64()
        .ok_or("footprint: no 'bytes per unit'")?;
    let process = json["processes"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|p| p["pid"].as_u64() == Some(u64::from(pid)))
        .ok_or_else(|| format!("footprint: no process {pid}"))?;
    let categories = process["categories"]
        .as_object()
        .ok_or("footprint: no categories")?;
    let column = |name: &str| -> Result<u64, String> {
        let mut sum = 0;
        for (category, figures) in categories {
            if category != "total" {
                sum += figures[name]
                    .as_u64()
                    .ok_or_else(|| format!("footprint: no {name} for {category}"))?;
            }
        }
        Ok(sum * unit)
    };
    let read = |value: &Value| value.as_u64().map(|n| n * unit);
    Ok(Kinds {
        reclaimable: column("reclaimable")?,
        dirty: column("dirty")?,
        swapped: column("swapped")?,
        footprint: read(&process["footprint"]).ok_or("footprint: no footprint")?,
        phys_footprint: read(&process["auxiliary"]["phys_footprint"]),
    })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cache_line_is_read_and_held_by_an_own_line() {
        let line = cache_line_bytes();
        assert!(
            line.as_ref().is_ok_and(|&l| l > 0 && l.is_power_of_two()),
            "{line:?}"
        );
        // On every Mac this bench builds for (Apple chips: 128 bytes; Intel: 64).
        assert!(crate::harness::check_own_lines(&line).is_ok());
    }

    #[test]
    fn a_value_of_sysctl_is_read_as_a_whole_number_when_it_is_one() {
        use sysctl::CtlValue as V;
        assert_eq!(whole_of(&V::Int(3)), Some(3));
        assert_eq!(whole_of(&V::S64(128)), Some(128));
        assert_eq!(whole_of(&V::U32(7)), Some(7));
        assert_eq!(whole_of(&V::Int(-1)), None);
        assert_eq!(whole_of(&V::String("1".into())), None);
        // The pressure of D2 and the cache line, through the same reading. The name of the
        // pressure is the default of the command's setting `T3DD_PREP_MEMOIRE_D2_SYSCTL_NAME`
        // (`bench/prep-memoire/src/main.rs`, another project), which this program receives in
        // its parameters and cannot read here.
        assert!(read_sysctl_whole("kern.memorystatus_vm_pressure_level").is_ok());
        assert!(read_sysctl_whole("hw.no-such-control").is_err());
    }

    #[test]
    fn the_totals_of_a_process_are_read_from_the_json_of_footprint() {
        // The form `footprint --pid <pid> -f bytes -w --json` wrote on the reference machine
        // (macOS 27.0), shortened.
        let json = json!({
            "unit": "byte", "bytes per unit": 1,
            "processes": [{
                "name": "zsh", "pid": 16303, "footprint": 2687432,
                "categories": {
                    "Malloc Small": { "dirty": 1114112, "swapped": 16384, "clean": 0,
                                      "reclaimable": 32768 },
                    "__TEXT": { "dirty": 1573320, "swapped": 0, "clean": 589824,
                                "reclaimable": 0 },
                    // Written at times; left out of the sums.
                    "total": { "dirty": 2687432, "swapped": 16384, "clean": 589824,
                               "reclaimable": 32768, "wired": 328136, "regions": 544 },
                },
                "auxiliary": { "phys_footprint_peak": 2703792, "phys_footprint": 2687432 },
            }],
        });
        let k = kinds_of(&json, 16303);
        assert!(k.as_ref().is_ok_and(|k| k.reclaimable == 32768
            && k.dirty == 2_687_432
            && k.swapped == 16384
            && k.footprint == 2_687_432
            && k.phys_footprint == Some(2_687_432)));
        assert!(kinds_of(&json, 1).is_err());
        assert!(kinds_of(&json!({}), 16303).is_err());
    }
}
