//! The kernel's pressure stall information (Linux, Android) and the memory of the control
//! group of the process: read from text files, parsed here, without a system call of our own.
//! Compiled on every system for its tests, which run on sample texts. The group itself is
//! found by `crate::system_reads`.

use super::FactOrigin;
use crate::pressure::{MemoryPressure, PressureThresholds};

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
}
