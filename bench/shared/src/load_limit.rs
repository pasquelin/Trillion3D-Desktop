//! The load the other programs of the machine may take while a bench or a series runs: a rule
//! on the levels of cores read on the machine, never a number of one machine (DEC-105,
//! DEC-148). Written once here; every bench and the series of the build-time tool read it.
//!
//! The rule: the load the other programs can take without touching the cores of the fastest
//! level, that is one core (100 %) for each logical core of every level but the fastest. On a
//! machine of one level, one core: any load past it takes a core from the measure. A machine
//! whose levels the system does not give is read as a machine of one level.
//!
//! What the rule gives: 400 % on a chip of 8 performance and 4 efficiency cores; 100 % on one
//! level of 16 cores; 1 600 % on a hybrid chip of 8 performance cores of two threads each and
//! 16 efficiency cores; 100 % on one or two cores.

use serde_json::{Value, json};

/// One core, in percent of a core: the unit of a load as `ps` gives it.
pub const ONE_CORE_PERCENT: u64 = 100;

/// The word that asks for the rule, in place of a number, in the setting of the limit.
pub const DERIVED: &str = "auto";

/// The logical cores of each level of cores of a machine, the fastest level first; empty when
/// the system does not give them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CoreLevels {
    /// The logical cores of each level, the fastest first.
    pub logical_cores: Vec<u64>,
    /// How they were read, written in a result beside them.
    pub read_with: &'static str,
}

impl CoreLevels {
    /// The levels as a result writes them.
    pub fn to_json(&self) -> Value {
        json!({ "logical_cores": self.logical_cores, "read_with": self.read_with })
    }
}

/// The load limit, in percent of one core, that the rule gives for the levels `levels` (the
/// logical cores of each, the fastest first): one core for each logical core of every level
/// but the fastest, and one core when that is none (one level, or none read).
pub fn load_limit_rule(levels: &[u64]) -> u64 {
    let slower: u64 = levels.iter().skip(1).sum();
    ONE_CORE_PERCENT.saturating_mul(slower.max(1))
}

/// The setting of the load limit: the rule, or a number of percent given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadLimit {
    /// The rule on the levels of the machine ([`load_limit_rule`]), read when the run starts.
    Derived,
    /// A limit given, in percent of one core: at least 1.
    Given(u64),
}

impl LoadLimit {
    /// The setting written `text`: [`DERIVED`] or a whole number, at least 1; `None` otherwise.
    pub fn parse(text: &str) -> Option<Self> {
        if text == DERIVED {
            return Some(Self::Derived);
        }
        match text.parse::<u64>() {
            Ok(percent) if percent >= 1 => Some(Self::Given(percent)),
            _ => None,
        }
    }

    /// The limit, in percent of one core, on the machine whose levels `levels` gives.
    pub fn percent(self, levels: &CoreLevels) -> u64 {
        match self {
            Self::Derived => load_limit_rule(&levels.logical_cores),
            Self::Given(percent) => percent,
        }
    }

    /// The setting as a result writes it.
    pub fn written(self) -> Value {
        match self {
            Self::Derived => json!(DERIVED),
            Self::Given(percent) => json!(percent),
        }
    }
}

/// The levels of cores of this machine, read on it when the run starts.
pub fn machine_core_levels() -> CoreLevels {
    platform::core_levels()
}

/// The sizes of the groups of equal values of `values`, the group of the greatest value first:
/// the logical cores of each level, from a value read for each logical core that is the same
/// within a level and differs between levels (its capacity, its highest frequency).
pub fn levels_of(values: &[u64]) -> Vec<u64> {
    let mut sorted = values.to_vec();
    sorted.sort_unstable_by(|a, b| b.cmp(a));
    let mut levels: Vec<u64> = Vec::new();
    for (index, value) in sorted.iter().enumerate() {
        if index > 0 && sorted.get(index - 1) == Some(value) {
            if let Some(count) = levels.last_mut() {
                *count += 1;
            }
        } else {
            levels.push(1);
        }
    }
    levels
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
mod platform {
    //! The systems of Apple give the levels of cores (`hw.nperflevels`), the fastest as level 0,
    //! with the logical cores of each (`hw.perflevel<n>.logicalcpu`).

    use super::CoreLevels;

    /// How the levels are read here.
    const READ_WITH: &str = "sysctl hw.nperflevels, hw.perflevel<n>.logicalcpu";

    pub(super) fn core_levels() -> CoreLevels {
        let read = |key: &str| {
            crate::text("sysctl", &["-n", key])
                .ok()
                .and_then(|value| value.parse::<u64>().ok())
        };
        let logical_cores = read("hw.nperflevels")
            .map(|levels| {
                (0..levels)
                    .map_while(|level| read(&format!("hw.perflevel{level}.logicalcpu")))
                    .collect()
            })
            .unwrap_or_default();
        CoreLevels {
            logical_cores,
            read_with: READ_WITH,
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
mod platform {
    //! Linux gives the capacity of each logical core where the levels differ
    //! (`cpu_capacity`), and otherwise its highest frequency, which tells the levels of a
    //! hybrid chip apart (`cpufreq/cpuinfo_max_freq`).

    use super::{CoreLevels, levels_of};
    use std::fs;
    use std::path::Path;

    /// Where the logical cores are listed.
    const CORES: &str = "/sys/devices/system/cpu";
    /// What each core is read for, the first found for every core.
    const MEASURES: [&str; 2] = ["cpu_capacity", "cpufreq/cpuinfo_max_freq"];
    /// How the levels are read here.
    const READ_WITH: &str =
        "/sys/devices/system/cpu/cpu<n>/cpu_capacity, else cpufreq/cpuinfo_max_freq";

    pub(super) fn core_levels() -> CoreLevels {
        let cores: Vec<std::path::PathBuf> = fs::read_dir(CORES)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.path())
                    .filter(|path| is_core(path))
                    .collect()
            })
            .unwrap_or_default();
        let logical_cores = MEASURES
            .iter()
            .find_map(|measure| {
                let values: Option<Vec<u64>> = cores
                    .iter()
                    .map(|core| {
                        fs::read_to_string(core.join(measure))
                            .ok()
                            .and_then(|text| text.trim().parse().ok())
                    })
                    .collect();
                values.filter(|values| !values.is_empty())
            })
            .map(|values| levels_of(&values))
            .unwrap_or_default();
        CoreLevels {
            logical_cores,
            read_with: READ_WITH,
        }
    }

    /// Whether `path` is the folder of a logical core: `cpu` and a number.
    fn is_core(path: &Path) -> bool {
        path.file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_prefix("cpu"))
            .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
    }
}

#[cfg(not(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "linux",
    target_os = "android"
)))]
mod platform {
    //! The levels of cores are not read on this system by this library: the machine is read
    //! as one level, as the rule says of a machine whose levels are not given.

    use super::CoreLevels;

    /// What a result says of the levels here.
    const READ_WITH: &str = "not read on this system: one level";

    pub(super) fn core_levels() -> CoreLevels {
        CoreLevels {
            logical_cores: Vec::new(),
            read_with: READ_WITH,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rule on the synthetic machines of the settings: one core; one level of 16; the
    /// measuring machine of the moment (8 performance and 4 efficiency cores); a hybrid chip of
    /// 8 performance cores of two threads each and 16 efficiency cores; one level of 128 cores;
    /// two levels of 128 and 64; three levels; a level that is empty; levels not read.
    #[test]
    fn load_limit_rule_on_synthetic_machines() {
        let cases: [(&[u64], u64); 10] = [
            (&[1], 100),
            (&[2], 100),
            (&[16], 100),
            (&[8, 4], 400),
            (&[16, 16], 1_600),
            (&[128], 100),
            (&[128, 64], 6_400),
            (&[2, 4, 4], 800),
            (&[8, 0], 100),
            (&[], 100),
        ];
        for (levels, expected) in cases {
            assert_eq!(load_limit_rule(levels), expected, "{levels:?}");
            // At least one core, always: the limit never stops every run.
            assert!(load_limit_rule(levels) >= ONE_CORE_PERCENT);
        }
    }

    #[test]
    fn the_setting_is_the_rule_or_a_number() {
        let m2_max = CoreLevels {
            logical_cores: vec![8, 4],
            read_with: "synthetic",
        };
        assert_eq!(LoadLimit::parse("auto"), Some(LoadLimit::Derived));
        assert_eq!(LoadLimit::parse("250"), Some(LoadLimit::Given(250)));
        for refused in ["0", "-1", "", "Auto", " 3", "4.5"] {
            assert_eq!(LoadLimit::parse(refused), None, "{refused}");
        }
        assert_eq!(LoadLimit::Derived.percent(&m2_max), 400);
        assert_eq!(LoadLimit::Given(250).percent(&m2_max), 250);
        assert_eq!(LoadLimit::Derived.written(), json!("auto"));
        assert_eq!(LoadLimit::Given(7).written(), json!(7));
    }

    #[test]
    fn levels_are_the_groups_of_equal_values_the_greatest_first() {
        assert_eq!(levels_of(&[512, 1024, 1024, 512, 1024]), [3, 2]);
        assert_eq!(levels_of(&[3_000_000; 4]), [4]);
        assert_eq!(levels_of(&[]), Vec::<u64>::new());
    }

    /// On this machine, the levels read sum to the logical cores the system gives, where it
    /// gives them.
    #[test]
    fn the_levels_of_this_machine_are_read() {
        let levels = machine_core_levels();
        let total: u64 = levels.logical_cores.iter().sum();
        if levels.logical_cores.is_empty() {
            eprintln!(
                "the levels of cores are not read here: {}",
                levels.read_with
            );
            return;
        }
        let parallelism = std::thread::available_parallelism().map(|n| n.get() as u64);
        assert!(parallelism.is_ok_and(|n| n <= total), "{levels:?}");
        assert!(load_limit_rule(&levels.logical_cores) >= ONE_CORE_PERCENT);
    }
}
