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

/// Fixed (math): a whole, in percent.
const WHOLE_PERCENT: u64 = 100;

/// One core, in percent of a core, a whole: the unit of a load as `ps` gives it.
pub const ONE_CORE_PERCENT: u64 = WHOLE_PERCENT;

/// Setting bound (dev.bench.load_limit_percent): the least limit given, in percent of one core:
/// a limit of none would never let a run start. The build-time tool reads it as the least of
/// the same setting.
pub const LEAST_LOAD_LIMIT_PERCENT: u64 = 1;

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
    /// A limit given, in percent of one core: at least [`LEAST_LOAD_LIMIT_PERCENT`].
    Given(u64),
}

impl LoadLimit {
    /// The setting written `text`: [`DERIVED`] or a whole number, at least
    /// [`LEAST_LOAD_LIMIT_PERCENT`]; `None` otherwise.
    pub fn parse(text: &str) -> Option<Self> {
        if text == DERIVED {
            return Some(Self::Derived);
        }
        match text.parse::<u64>() {
            Ok(percent) if percent >= LEAST_LOAD_LIMIT_PERCENT => Some(Self::Given(percent)),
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

/// The levels of cores of this machine, read on it when the run starts; where the system gives a
/// value for each core rather than its level, the values within `same_level_percent` of the
/// greatest of a level are of that level (the setting `T3DD_BENCH_SAME_LEVEL_PERCENT`).
pub fn machine_core_levels(same_level_percent: u64) -> CoreLevels {
    platform::core_levels(same_level_percent)
}

/// Setting default (dev.bench.same_level_percent): how close, in percent, a value read for a
/// core (its capacity, its highest frequency) must be to the greatest value of a level to be of
/// that level, 10. A few cores of one level may be given a little more than the others (the
/// favoured cores of a chip, which boost a few percent higher): read as levels of their own,
/// they would cut a level in two and set the limit as if the rest of the level were slower. The
/// levels of a hybrid chip differ by far more (a fifth and over between its fast and its
/// efficient cores).
pub const DEFAULT_SAME_LEVEL_PERCENT: u64 = 10;

/// Setting bound (dev.bench.same_level_percent): the most, a whole: every core is then of one
/// level.
pub const MOST_SAME_LEVEL_PERCENT: u64 = WHOLE_PERCENT;

/// The logical cores of each level, the fastest first, from a value read for each logical core
/// (its capacity, its highest frequency): the values sorted from the greatest, a level being
/// the values within `same_level_percent` of its greatest.
#[cfg(any(target_os = "linux", target_os = "android", test))]
fn levels_of(values: &[u64], same_level_percent: u64) -> Vec<u64> {
    let mut sorted = values.to_vec();
    sorted.sort_unstable_by(|a, b| b.cmp(a));
    let mut levels: Vec<u64> = Vec::new();
    let mut greatest_of_level = 0;
    for value in sorted {
        let close = !levels.is_empty()
            && u128::from(value) * u128::from(WHOLE_PERCENT)
                >= u128::from(greatest_of_level)
                    * u128::from(WHOLE_PERCENT.saturating_sub(same_level_percent));
        match levels.last_mut() {
            Some(count) if close => *count += 1,
            _ => {
                levels.push(1);
                greatest_of_level = value;
            }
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

    /// The levels the system gives; it gives no value for each core, so the closeness of a
    /// level is not read here.
    pub(super) fn core_levels(_same_level_percent: u64) -> CoreLevels {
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
    //! Linux gives the levels in its folder of devices: read there ([`super::sysfs`]).

    use super::CoreLevels;
    use std::path::Path;

    /// Where Linux mounts its folder of devices.
    const DEVICES_ROOT: &str = "/sys";

    pub(super) fn core_levels(same_level_percent: u64) -> CoreLevels {
        super::sysfs::levels_under(Path::new(DEVICES_ROOT), same_level_percent)
    }
}

/// The levels of cores as Linux gives them under its folder of devices (`/sys`), of the online
/// logical cores only (a core taken offline is not counted, and does not stop the reading):
/// - the type of each core, where the system gives it (`devices/cpu_core/cpus`, the fast
///   cores, and `devices/cpu_atom/cpus`, the efficient ones, on the hybrid chips of Intel);
/// - otherwise the capacity of each core (`cpu_capacity`), or else its highest frequency
///   (`cpufreq/cpuinfo_max_freq`), grouped into levels by [`levels_of`].
///
/// Built for the tests on every system: they read a folder of devices made by hand.
#[cfg(any(target_os = "linux", target_os = "android", test))]
mod sysfs {
    use super::CoreLevels;
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::Path;

    /// Where the logical cores are listed, under the folder of devices.
    const CORES: &str = "devices/system/cpu";
    /// The lists of the cores of each type, the fast type first, under the folder of devices.
    const CORE_TYPES: &[&str] = &["devices/cpu_core/cpus", "devices/cpu_atom/cpus"];
    /// What each core is read for, the first found for every online core.
    const MEASURES: &[&str] = &["cpu_capacity", "cpufreq/cpuinfo_max_freq"];
    /// The file that says whether a core is online (`0` when it is not); a core without one
    /// (the first, often) is always online.
    const ONLINE: &str = "online";
    /// What [`ONLINE`] holds for a core taken offline.
    const OFFLINE: &str = "0";
    /// How the levels are read when the system gives the type of each core.
    const READ_BY_TYPE: &str =
        "/sys/devices/cpu_core/cpus and /sys/devices/cpu_atom/cpus, online cores";
    /// How the levels are read from a value read for each core.
    const READ_BY_VALUE: &str = "/sys/devices/system/cpu/cpu<n>/cpu_capacity, else \
                                 cpufreq/cpuinfo_max_freq, online cores, close values one level";

    /// The levels read under `root`, the folder of devices; values within `same_level_percent`
    /// of the greatest of a level are of that level.
    pub(super) fn levels_under(root: &Path, same_level_percent: u64) -> CoreLevels {
        let cores = root.join(CORES);
        let online = online_cores(&cores);
        if let Some(by_type) = levels_by_type(root, &online) {
            return CoreLevels {
                logical_cores: by_type,
                read_with: READ_BY_TYPE,
            };
        }
        let logical_cores = MEASURES
            .iter()
            .find_map(|measure| {
                let values: Option<Vec<u64>> = online
                    .iter()
                    .map(|core| {
                        fs::read_to_string(cores.join(format!("cpu{core}")).join(measure))
                            .ok()
                            .and_then(|text| text.trim().parse().ok())
                    })
                    .collect();
                values.filter(|values| !values.is_empty())
            })
            .map(|values| super::levels_of(&values, same_level_percent))
            .unwrap_or_default();
        CoreLevels {
            logical_cores,
            read_with: READ_BY_VALUE,
        }
    }

    /// The numbers of the online logical cores listed in `cores`: each folder `cpu<n>`, but
    /// those whose [`ONLINE`] file says [`OFFLINE`].
    fn online_cores(cores: &Path) -> BTreeSet<u64> {
        let Ok(entries) = fs::read_dir(cores) else {
            return BTreeSet::new();
        };
        entries
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let name = entry.file_name();
                let number: u64 = name
                    .to_str()?
                    .strip_prefix("cpu")
                    .filter(|number| number.bytes().all(|b| b.is_ascii_digit()))?
                    .parse()
                    .ok()?;
                let offline = fs::read_to_string(entry.path().join(ONLINE))
                    .is_ok_and(|text| text.trim() == OFFLINE);
                (!offline).then_some(number)
            })
            .collect()
    }

    /// The online cores of each type, the fast type first, a type without an online core left
    /// out; `None` when the system does not give the fast type, gives a list it cannot read,
    /// or lists no core that is online: the levels are then read from the values of the cores.
    fn levels_by_type(root: &Path, online: &BTreeSet<u64>) -> Option<Vec<u64>> {
        let mut levels = Vec::with_capacity(CORE_TYPES.len());
        for (index, list) in CORE_TYPES.iter().enumerate() {
            let text = match fs::read_to_string(root.join(list)) {
                Ok(text) => text,
                // The fast type tells that the system gives types; a chip may lack the other.
                Err(_) if index == 0 => return None,
                Err(_) => continue,
            };
            let count = cores_listed(&text)?
                .into_iter()
                .filter(|core| online.contains(core))
                .count() as u64;
            if count > 0 {
                levels.push(count);
            }
        }
        (!levels.is_empty()).then_some(levels)
    }

    /// The cores of a list as Linux writes one (`0-7,16,18-19`); `None` when it is not one.
    pub(super) fn cores_listed(text: &str) -> Option<Vec<u64>> {
        let text = text.trim();
        if text.is_empty() {
            return Some(Vec::new());
        }
        let mut cores = Vec::new();
        for range in text.split(',') {
            match range.split_once('-') {
                Some((first, last)) => {
                    let (first, last): (u64, u64) = (first.parse().ok()?, last.parse().ok()?);
                    if last < first {
                        return None;
                    }
                    cores.extend(first..=last);
                }
                None => cores.push(range.parse().ok()?),
            }
        }
        Some(cores)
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

    /// One level: nothing is read, so the closeness of a level is not read either.
    pub(super) fn core_levels(_same_level_percent: u64) -> CoreLevels {
        CoreLevels {
            logical_cores: Vec::new(),
            read_with: READ_WITH,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The levels of `values` at the default closeness of a level.
    fn levels_of(values: &[u64]) -> Vec<u64> {
        super::levels_of(values, DEFAULT_SAME_LEVEL_PERCENT)
    }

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
    fn levels_are_the_groups_of_close_values_the_greatest_first() {
        assert_eq!(levels_of(&[512, 1024, 1024, 512, 1024]), [3, 2]);
        assert_eq!(levels_of(&[3_000_000; 4]), [4]);
        assert_eq!(levels_of(&[]), Vec::<u64>::new());
        // Two favoured cores boosting higher than the six others of their level (5.8 and
        // 5.5 GHz, in kHz), and eight efficient cores at 4.3 GHz: two levels, not three.
        let mut favoured = vec![5_800_000, 5_800_000];
        favoured.extend([5_500_000; 6]);
        favoured.extend([4_300_000; 8]);
        assert_eq!(levels_of(&favoured), [8, 8]);
        assert_eq!(load_limit_rule(&levels_of(&favoured)), 800);
        // Preferred cores, each a little apart from the next: one level.
        assert_eq!(
            levels_of(&[
                5_575_000, 5_700_000, 5_600_000, 5_675_000, 5_650_000, 5_625_000
            ]),
            [6]
        );
        // The bound itself is of the level; just under it, a level of its own.
        assert_eq!(levels_of(&[1_000, 900]), [2]);
        assert_eq!(levels_of(&[1_000, 899]), [1, 1]);
        // The setting sets the bound: one percent more takes the value in; a whole takes every
        // value, none takes only the equal ones.
        assert_eq!(
            super::levels_of(&[1_000, 899], DEFAULT_SAME_LEVEL_PERCENT + 1),
            [2]
        );
        assert_eq!(super::levels_of(&[1_000, 1], MOST_SAME_LEVEL_PERCENT), [2]);
        assert_eq!(super::levels_of(&[1_000, 999, 1_000], 0), [2, 1]);
    }

    /// A folder of devices made by hand under the temporary folder, for one test: each file
    /// of `files` written in it, its path relative to it.
    fn devices(test: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!(
            "bench-runner-devices-{}-{test}",
            std::process::id()
        ));
        let _absent = std::fs::remove_dir_all(&root);
        for (path, text) in files {
            let file = root.join(path);
            let made = file
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(&file, text));
            assert!(made.is_ok(), "{made:?}");
        }
        root
    }

    #[test]
    fn the_type_of_each_core_is_read_first_online_cores_only() {
        let root = devices(
            "types",
            &[
                (
                    "devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq",
                    "5800000",
                ),
                ("devices/system/cpu/cpu1/online", "1"),
                (
                    "devices/system/cpu/cpu1/cpufreq/cpuinfo_max_freq",
                    "5500000",
                ),
                ("devices/system/cpu/cpu2/online", "1\n"),
                (
                    "devices/system/cpu/cpu2/cpufreq/cpuinfo_max_freq",
                    "4300000",
                ),
                ("devices/system/cpu/cpu3/online", "0\n"),
                ("devices/system/cpu/cpu4/online", "1"),
                (
                    "devices/system/cpu/cpu4/cpufreq/cpuinfo_max_freq",
                    "4300000",
                ),
                ("devices/cpu_core/cpus", "0-1\n"),
                ("devices/cpu_atom/cpus", "2-4\n"),
            ],
        );
        let levels = sysfs::levels_under(&root, DEFAULT_SAME_LEVEL_PERCENT);
        let _cleaned = std::fs::remove_dir_all(&root);
        // The offline core 3 is not counted.
        assert_eq!(levels.logical_cores, [2, 2]);
        assert!(levels.read_with.contains("cpu_core"));

        // Lists of types that name no online core: the levels come from the values.
        let unlisted = devices(
            "types-offline",
            &[
                ("devices/system/cpu/cpu0/cpu_capacity", "1024"),
                ("devices/system/cpu/cpu1/cpu_capacity", "512"),
                ("devices/system/cpu/cpu7/online", "0"),
                ("devices/cpu_core/cpus", "7\n"),
                ("devices/cpu_atom/cpus", "\n"),
            ],
        );
        let by_value = sysfs::levels_under(&unlisted, DEFAULT_SAME_LEVEL_PERCENT);
        let _cleaned = std::fs::remove_dir_all(&unlisted);
        assert_eq!(by_value.logical_cores, [1, 1]);
        assert!(!by_value.read_with.contains("cpu_core"));
    }

    #[test]
    fn values_of_the_online_cores_are_grouped_when_no_type_is_given() {
        // Core 3 is offline and gives no frequency: the reading goes on without it.
        let frequencies = devices(
            "frequencies",
            &[
                (
                    "devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq",
                    "5800000",
                ),
                (
                    "devices/system/cpu/cpu1/cpufreq/cpuinfo_max_freq",
                    "5500000",
                ),
                (
                    "devices/system/cpu/cpu2/cpufreq/cpuinfo_max_freq",
                    "4300000",
                ),
                ("devices/system/cpu/cpu3/online", "0"),
                (
                    "devices/system/cpu/cpu4/cpufreq/cpuinfo_max_freq",
                    "4300000",
                ),
                (
                    "devices/system/cpu/cpu5/cpufreq/cpuinfo_max_freq",
                    "4300000",
                ),
                ("devices/system/cpu/possible", "0-5"),
            ],
        );
        // The capacity first, where every online core gives one.
        let capacities = devices(
            "capacities",
            &[
                ("devices/system/cpu/cpu0/cpu_capacity", "1024"),
                ("devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq", "1"),
                ("devices/system/cpu/cpu1/cpu_capacity", "1024"),
                ("devices/system/cpu/cpu1/cpufreq/cpuinfo_max_freq", "2"),
                ("devices/system/cpu/cpu2/cpu_capacity", "512"),
                ("devices/system/cpu/cpu2/cpufreq/cpuinfo_max_freq", "3"),
            ],
        );
        let nothing = devices("nothing", &[("devices/system/cpu/cpu0/online", "1")]);
        let read = [&frequencies, &capacities, &nothing]
            .map(|root| sysfs::levels_under(root, DEFAULT_SAME_LEVEL_PERCENT));
        for root in [frequencies, capacities, nothing] {
            let _cleaned = std::fs::remove_dir_all(root);
        }
        assert_eq!(read[0].logical_cores, [2, 3]);
        assert_eq!(read[1].logical_cores, [2, 1]);
        assert!(read[2].logical_cores.is_empty());
        assert_eq!(load_limit_rule(&read[2].logical_cores), ONE_CORE_PERCENT);
    }

    #[test]
    fn a_list_of_cores_is_read_as_linux_writes_it() {
        assert_eq!(
            sysfs::cores_listed("0-3,8,10-11\n"),
            Some(vec![0, 1, 2, 3, 8, 10, 11])
        );
        assert_eq!(sysfs::cores_listed(""), Some(Vec::new()));
        for refused in ["a", "3-1", "1,,2", "-"] {
            assert_eq!(sysfs::cores_listed(refused), None, "{refused}");
        }
    }

    /// On this machine, the levels read sum to the logical cores the system gives, where it
    /// gives them.
    #[test]
    fn the_levels_of_this_machine_are_read() {
        let levels = machine_core_levels(DEFAULT_SAME_LEVEL_PERCENT);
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
