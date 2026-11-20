//! The kernel's pressure stall information (Linux, Android) and the control group of the
//! process: read from text files, parsed here, without a system call of our own. Compiled
//! on every system for its tests, which run on sample texts.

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

/// The path of the control group of the process under the unified hierarchy (version 2),
/// from the text of `/proc/self/cgroup`: the line `0::<path>`. `None` under the version 1
/// hierarchy alone.
pub(crate) fn unified_group_path(text: &str) -> Option<&str> {
    text.lines()
        .find_map(|line| line.strip_prefix("0::"))
        .map(str::trim)
        .filter(|path| path.starts_with('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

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
