//! The kernel's pressure stall information (Linux, Android) and the control group of the
//! process: read from text files, parsed here, without a system call of our own. Compiled
//! on every system for its tests, which run on sample texts.

use std::path::{Path, PathBuf};

use super::FactOrigin;
use crate::pressure::{MemoryPressure, PressureThresholds};

/// Fixed (format): the fields of a line of `/proc/self/cgroup`, `<id>:<controllers>:<path>`.
const GROUP_LINE_FIELDS: usize = 3;

/// Fixed (format): the fields of a line of `mountinfo` before the root of the mount: the
/// mount's identifier, its parent's and the device.
const MOUNT_FIELDS_BEFORE_ROOT: usize = 3;

/// Fixed (format): the bytes of an escape in a path of `mountinfo`, a backslash and three
/// octal digits.
const OCTAL_ESCAPE_BYTES: usize = 4;

/// Fixed (math): the base of an octal digit.
const OCTAL_BASE: u8 = 8;

/// The shares of time the tasks of the group stalled on memory over the last 10 seconds,
/// in percent: `some` (at least one task), `full` (all of them).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct StallShares {
    /// The `some avg10` share.
    pub(crate) some: f64,
    /// The `full avg10` share; absent from the system-wide file of old kernels.
    pub(crate) full: Option<f64>,
}

impl StallShares {
    /// The level these shares give: critical when the full share reaches the critical
    /// percent, warning when the partial share reaches the warning percent.
    pub(crate) fn level(&self, thresholds: &PressureThresholds) -> MemoryPressure {
        if self
            .full
            .is_some_and(|full| full >= thresholds.psi_critical_percent)
        {
            MemoryPressure::Critical
        } else if self.some >= thresholds.psi_warning_percent {
            MemoryPressure::Warning
        } else {
            MemoryPressure::Normal
        }
    }
}

/// Reads a pressure file: lines `some avg10=… avg60=… avg300=… total=…` and
/// `full avg10=…`. `None` when the `some` line or its `avg10` is missing or unreadable.
pub(crate) fn parse_stall_shares(text: &str) -> Option<StallShares> {
    let mut some = None;
    let mut full = None;
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let kind = words.next();
        let avg10 = words
            .find_map(|word| word.strip_prefix("avg10="))
            .and_then(|value| value.parse::<f64>().ok())
            .filter(|value| value.is_finite() && *value >= 0.0);
        match kind {
            Some("some") => some = avg10,
            Some("full") => full = avg10,
            _ => {}
        }
    }
    some.map(|some| StallShares { some, full })
}

/// The path of the control group of the process under the unified hierarchy (version 2),
/// from the text of `/proc/self/cgroup`: the line `0::<path>`. `None` under the version 1
/// hierarchy alone.
pub(crate) fn unified_group_path(text: &str) -> Option<&str> {
    text.lines()
        .find_map(|line| line.strip_prefix("0::"))
        .map(str::trim)
        .filter(|path| path.starts_with('/'))
}

/// The path of the process's group in the memory controller of the version 1 hierarchy,
/// from the text of `/proc/self/cgroup`: the line `<id>:<controllers>:<path>` whose
/// controllers name `memory`.
pub(crate) fn legacy_memory_group_path(text: &str) -> Option<&str> {
    text.lines().find_map(|line| {
        let mut fields = line.splitn(GROUP_LINE_FIELDS, ':');
        let _id = fields.next()?;
        let controllers = fields.next()?;
        let path = fields.next()?.trim();
        (controllers.split(',').any(|name| name == "memory") && path.starts_with('/'))
            .then_some(path)
    })
}

/// The control group hierarchies a folder of the process's group is looked for in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum GroupHierarchy {
    /// The unified hierarchy (version 2), a `cgroup2` mount.
    Unified,
    /// The memory controller of the first hierarchy, a `cgroup` mount with `memory` among
    /// its options.
    LegacyMemory,
}

/// The folders where the files of the process's group `group` (a path from
/// `/proc/self/cgroup`) may be, most likely first: through each mount of `hierarchy` in
/// `mountinfo` (the text of `/proc/self/mountinfo`) whose root holds the group; then the
/// group pasted under `usual_root`, the usual mount point; then `usual_root` itself, where
/// a container that sees its own group as the root of the mount finds it (Docker under the
/// first hierarchy, or a container sharing the host's group names).
pub(crate) fn group_folders(
    mountinfo: &str,
    hierarchy: GroupHierarchy,
    group: &str,
    usual_root: &str,
) -> Vec<PathBuf> {
    let mounted = mountinfo.lines().filter_map(|line| {
        let mut fields = line.split(' ');
        // The mount's identifier, its parent's and the device come first.
        let root = fields.nth(MOUNT_FIELDS_BEFORE_ROOT)?;
        let mount_point = fields.next()?;
        // The optional fields end with a lone dash.
        if !fields.by_ref().any(|field| field == "-") {
            return None;
        }
        let filesystem = fields.next()?;
        let _source = fields.next()?;
        let options = fields.next()?;
        let wanted = match hierarchy {
            GroupHierarchy::Unified => filesystem == "cgroup2",
            GroupHierarchy::LegacyMemory => {
                filesystem == "cgroup" && options.split(',').any(|option| option == "memory")
            }
        };
        if !wanted {
            return None;
        }
        let root = decode_mount_path(root);
        let inside = Path::new(group).strip_prefix(&root).ok()?;
        Some(Path::new(&decode_mount_path(mount_point)).join(inside))
    });
    let pasted = Path::new(usual_root).join(group.trim_start_matches('/'));
    let mut folders: Vec<PathBuf> = mounted.collect();
    for folder in [pasted, PathBuf::from(usual_root)] {
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    folders
}

/// A path of `mountinfo`, whose space, tab, line feed and backslash the kernel writes as
/// three octal digits after a backslash.
fn decode_mount_path(field: &str) -> String {
    let bytes = field.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let escaped = if byte == b'\\' {
            bytes
                .get(at + 1..at + OCTAL_ESCAPE_BYTES)
                .and_then(octal_byte)
        } else {
            None
        };
        match escaped {
            Some(value) => {
                decoded.push(value);
                at += OCTAL_ESCAPE_BYTES;
            }
            None => {
                decoded.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8(decoded).unwrap_or_else(|_| field.to_owned())
}

/// The byte three octal digits write.
fn octal_byte(digits: &[u8]) -> Option<u8> {
    digits.iter().try_fold(0_u8, |value, digit| {
        let digit = digit
            .checked_sub(b'0')
            .filter(|digit| *digit < OCTAL_BASE)?;
        value.checked_mul(OCTAL_BASE)?.checked_add(digit)
    })
}

/// The value of `key` in a group's `memory.stat`: lines `<key> <bytes>`.
pub(crate) fn memory_stat_value(text: &str, key: &str) -> Option<u64> {
    text.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        (words.next()? == key)
            .then(|| words.next()?.parse().ok())
            .flatten()
    })
}

/// The memory the group still has for work: its limit less its usage, the inactive file
/// cache (which the kernel reclaims before stalling anyone) counted as free, as container
/// tools measure the working set. `free_bytes` is the limit less the usage; never above the
/// limit.
pub(crate) fn working_free_bytes(
    free_bytes: u64,
    inactive_file_bytes: u64,
    limit_bytes: u64,
) -> u64 {
    free_bytes
        .saturating_add(inactive_file_bytes)
        .min(limit_bytes)
}

/// The memory the process is allowed, and how it is known: once the process
/// (`process_found`) and the system (`system_read`) are read, the smaller of the physical
/// memory `total_bytes` and the memory limit of the process's control group
/// (`group_limit_bytes`, `None` when the reading gives no limit); else `total_bytes`, with
/// the reason.
pub(crate) fn allowed_under_group(
    process_found: bool,
    system_read: bool,
    group_limit_bytes: Option<u64>,
    total_bytes: u64,
) -> (u64, FactOrigin) {
    if !process_found {
        return (
            total_bytes,
            FactOrigin::Fallback {
                reason: "the process cannot be found",
            },
        );
    }
    if !system_read {
        return (
            total_bytes,
            FactOrigin::Fallback {
                reason: "the system cannot be read",
            },
        );
    }
    (
        group_limit_bytes.map_or(total_bytes, |limit| limit.min(total_bytes)),
        FactOrigin::Read,
    )
}

#[cfg(test)]
mod tests {
    use t3dd_base::MIB;

    use super::*;

    #[test]
    fn the_inactive_file_cache_counts_as_free() {
        let unified = "anon 104857600\nfile 734003200\nkernel 4194304\nactive_file 104857600\ninactive_file 629145600\nslab 2097152\n";
        assert_eq!(
            memory_stat_value(unified, "inactive_file"),
            Some(629_145_600)
        );
        assert_eq!(memory_stat_value(unified, "active_file"), Some(104_857_600));
        assert_eq!(memory_stat_value(unified, "missing"), None);
        let legacy =
            "cache 734003200\nrss 104857600\ninactive_file 1\ntotal_inactive_file 629145600\n";
        assert_eq!(
            memory_stat_value(legacy, "total_inactive_file"),
            Some(629_145_600)
        );
        assert_eq!(
            memory_stat_value("inactive_file x\n", "inactive_file"),
            None
        );
        // A 1 GiB group using 900 MiB, 600 MiB of it inactive file cache: 724 MiB for work,
        // not the 124 MiB its usage alone would say.
        assert_eq!(
            working_free_bytes(124 * MIB, 600 * MIB, 1024 * MIB),
            724 * MIB
        );
        assert_eq!(
            working_free_bytes(1000 * MIB, 600 * MIB, 1024 * MIB),
            1024 * MIB
        );
    }

    #[test]
    fn the_allowed_memory_is_the_smaller_of_the_host_and_the_group_limit() {
        let host = 64 * 1024 * MIB;
        // A wide host, a narrow limit: the limit.
        assert_eq!(
            allowed_under_group(true, true, Some(512 * MIB), host),
            (512 * MIB, FactOrigin::Read)
        );
        // No limit: the host.
        assert_eq!(
            allowed_under_group(true, true, None, host),
            (host, FactOrigin::Read)
        );
        // A limit above the host (a group left at its largest value): the host.
        assert_eq!(
            allowed_under_group(true, true, Some(u64::MAX), host),
            (host, FactOrigin::Read)
        );
        // Nothing read: the host, with the reason, whatever the limit.
        for (process_found, system_read) in [(false, true), (true, false), (false, false)] {
            let (allowed, origin) =
                allowed_under_group(process_found, system_read, Some(512 * MIB), host);
            assert_eq!(allowed, host);
            assert!(
                matches!(origin, FactOrigin::Fallback { .. }),
                "{process_found} {system_read}: {origin:?}"
            );
        }
    }

    #[test]
    fn the_memory_group_of_the_first_hierarchy_is_found() {
        let legacy = "12:cpu,cpuacct:/docker/abc\n11:memory:/docker/abc\n0::/\n";
        assert_eq!(legacy_memory_group_path(legacy), Some("/docker/abc"));
        let joined = "4:memory,hugetlb:/kubepods/pod1\n";
        assert_eq!(legacy_memory_group_path(joined), Some("/kubepods/pod1"));
        assert_eq!(legacy_memory_group_path("0::/user.slice\n"), None);
        assert_eq!(legacy_memory_group_path("7:memoryx:/a\n"), None);
    }

    #[test]
    fn the_group_folder_is_found_through_the_mounts() {
        let legacy_root = "/sys/fs/cgroup/memory";
        // Docker under the first hierarchy: its own group is the root of the mount.
        let docker = "\
            1046 1039 0:93 / /sys/fs/cgroup ro,nosuid shared:1 - tmpfs tmpfs rw\n\
            1052 1046 0:31 /docker/abc /sys/fs/cgroup/memory ro,nosuid master:15 - cgroup cgroup rw,memory\n\
            1053 1046 0:32 /docker/abc /sys/fs/cgroup/cpu ro,nosuid - cgroup cgroup rw,cpu,cpuacct\n";
        let folders = group_folders(
            docker,
            GroupHierarchy::LegacyMemory,
            "/docker/abc",
            legacy_root,
        );
        // The mount's folder and the root of the usual mount are one folder, kept once.
        assert_eq!(
            folders,
            [
                PathBuf::from("/sys/fs/cgroup/memory"),
                PathBuf::from("/sys/fs/cgroup/memory/docker/abc"),
            ]
        );
        // The unified hierarchy at an unusual place, the group under the mount's root.
        let moved = "\
            30 23 0:26 / /run/groups rw,nosuid shared:4 - cgroup2 cgroup2 rw,nsdelegate\n\
            31 23 0:27 / /sys/fs/cgroup/memory rw - cgroup cgroup rw,memory\n";
        let unified = group_folders(
            moved,
            GroupHierarchy::Unified,
            "/user.slice/app",
            "/sys/fs/cgroup",
        );
        assert_eq!(
            unified.first(),
            Some(&PathBuf::from("/run/groups/user.slice/app"))
        );
        assert_eq!(
            unified.get(1),
            Some(&PathBuf::from("/sys/fs/cgroup/user.slice/app"))
        );
        // A mount whose root does not hold the group gives no folder; the fallbacks stay.
        let elsewhere = "40 23 0:26 /other /mnt/groups rw - cgroup2 cgroup2 rw\n";
        let fallbacks = group_folders(
            elsewhere,
            GroupHierarchy::Unified,
            "/user.slice",
            "/sys/fs/cgroup",
        );
        assert_eq!(
            fallbacks,
            [
                PathBuf::from("/sys/fs/cgroup/user.slice"),
                PathBuf::from("/sys/fs/cgroup")
            ]
        );
        // With the host's group names in a container and no readable mounts, the pasted
        // path comes first, then the root of the mount.
        let blind = group_folders("", GroupHierarchy::LegacyMemory, "/docker/abc", legacy_root);
        assert_eq!(blind.len(), 2);
        // An escaped space in a mount point.
        let spaced = "50 23 0:26 / /mnt/my\\040groups rw - cgroup2 cgroup2 rw\n";
        let decoded = group_folders(spaced, GroupHierarchy::Unified, "/a", "/sys/fs/cgroup");
        assert_eq!(decoded.first(), Some(&PathBuf::from("/mnt/my groups/a")));
        // The pressure file is looked for the same way: under an unusual mount of the
        // unified hierarchy, the group's folder there comes before the usual place.
        let pressure = group_folders(moved, GroupHierarchy::Unified, "/app", "/sys/fs/cgroup")
            .into_iter()
            .map(|folder| folder.join("memory.pressure"))
            .collect::<Vec<_>>();
        assert_eq!(
            pressure,
            [
                PathBuf::from("/run/groups/app/memory.pressure"),
                PathBuf::from("/sys/fs/cgroup/app/memory.pressure"),
                PathBuf::from("/sys/fs/cgroup/memory.pressure"),
            ]
        );
        assert_eq!(decode_mount_path("a\\134b\\9"), "a\\b\\9");
    }

    fn thresholds() -> PressureThresholds {
        PressureThresholds {
            psi_warning_percent: 7.0,
            psi_critical_percent: 70.0,
            available_warning_bytes: 0,
            available_critical_bytes: 0,
        }
    }

    #[test]
    fn stall_files_give_their_levels() {
        let calm = "some avg10=0.00 avg60=0.00 avg300=0.00 total=0\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=0\n";
        let shares = parse_stall_shares(calm);
        assert_eq!(
            shares,
            Some(StallShares {
                some: 0.0,
                full: Some(0.0)
            })
        );
        assert_eq!(
            shares.map(|s| s.level(&thresholds())),
            Some(MemoryPressure::Normal)
        );

        let partial = "some avg10=12.50 avg60=3.10 avg300=0.80 total=81234\nfull avg10=1.00 avg60=0.20 avg300=0.05 total=4000\n";
        assert_eq!(
            parse_stall_shares(partial).map(|s| s.level(&thresholds())),
            Some(MemoryPressure::Warning)
        );

        let stalled = "some avg10=95.00 avg60=80.00 avg300=40.00 total=9999999\nfull avg10=71.20 avg60=50.00 avg300=20.00 total=8888888\n";
        assert_eq!(
            parse_stall_shares(stalled).map(|s| s.level(&thresholds())),
            Some(MemoryPressure::Critical)
        );

        // Some tasks stall past the critical share, never all of them at once: a warning.
        let some_only = "some avg10=80.00 avg60=40.00 avg300=10.00 total=700000\nfull avg10=10.00 avg60=5.00 avg300=1.00 total=90000\n";
        assert_eq!(
            parse_stall_shares(some_only).map(|s| s.level(&thresholds())),
            Some(MemoryPressure::Warning)
        );

        // An old kernel's system-wide file without the `full` line.
        let old = "some avg10=8.00 avg60=1.00 avg300=0.00 total=10\n";
        assert_eq!(
            parse_stall_shares(old).map(|s| s.level(&thresholds())),
            Some(MemoryPressure::Warning)
        );

        for unreadable in [
            "",
            "full avg10=1.00\n",
            "some avg60=1.00\n",
            "some avg10=x\n",
            "some avg10=-1\n",
        ] {
            assert_eq!(parse_stall_shares(unreadable), None, "{unreadable:?}");
        }
    }

    #[test]
    fn the_unified_group_is_found() {
        let unified = "0::/user.slice/user-1000.slice/session-2.scope\n";
        assert_eq!(
            unified_group_path(unified),
            Some("/user.slice/user-1000.slice/session-2.scope")
        );
        let mixed = "12:memory:/docker/abc\n0::/docker/abc\n";
        assert_eq!(unified_group_path(mixed), Some("/docker/abc"));
        let legacy = "12:memory:/docker/abc\n11:cpu,cpuacct:/docker/abc\n";
        assert_eq!(unified_group_path(legacy), None);
        assert_eq!(unified_group_path("0::/\n"), Some("/"));
    }
}
