//! Linux and Android: the topology read from the files of the kernel, by the standard
//! library (§3.23 points 1 and 2): the logical processors, their cores, the capacity of
//! each core by the written fallback chain (capacity, then highest frequency, then type,
//! then nothing), the cache each shares last, the memory nodes, and the quota of the control
//! group. The reading of the texts is separate from the reading of the files, so that the
//! continuous integration of every system plays it on sample texts. Designed, not measured.

use crate::description::{
    AbsentFact, CapacitySource, CpuQuota, DomainDescription, LevelDescription, LevelLabel,
    TopologyDescription, TopologyFact, UnitDescription,
};
use crate::noise::real;
use crate::units::UnitSet;

/// Two cores whose capacities (or highest frequencies) are within this ratio of each other
/// belong to one level: the kernel spreads the cores of one level by a few hundredths (the
/// favoured cores of a processor), while the levels of a hybrid processor stand a quarter
/// apart or more. A rule of the reading, not a setting.
pub(crate) const SAME_LEVEL_RATIO: f64 = 0.9;

/// Kibibytes and mebibytes, for the sizes of the caches the kernel writes (`32768K`).
const KIB: u64 = 1024;
const MIB: u64 = KIB * KIB;

/// The label of the level of the large cores of a hybrid processor, by the name the kernel
/// gives their list.
const CORE_LEVEL: &str = "cpu_core";
/// The label of the level of its small cores.
const ATOM_LEVEL: &str = "cpu_atom";

/// Why the capacity is absent when only the type of each core is read.
const CAPACITY_FROM_TYPE: &str =
    "the kernel gives neither the capacity nor the highest frequency of the cores, only their type";
/// Why the capacity is absent when nothing tells the cores apart.
const CAPACITY_NOT_GIVEN: &str =
    "the kernel gives nothing that tells the cores apart: one level of every core";
/// Why the threads are not told apart.
const THREADS_NOT_TOLD: &str =
    "the kernel does not give the core of every logical processor: each counts as a core";
/// Why the domains are absent.
const NO_CACHES: &str =
    "the kernel announces no cache shared by the cores: one domain of every unit";
/// Why the memory nodes are absent.
const NO_NODES: &str = "the kernel lists no memory node: one node is taken";

/// One cache of a logical processor, as the kernel writes it.
#[derive(Clone, Debug, Default)]
pub(crate) struct SysfsCache {
    /// `level`.
    pub(crate) level: Option<String>,
    /// `type`: `Data`, `Instruction`, `Unified`.
    pub(crate) kind: Option<String>,
    /// `size`, such as `32768K`.
    pub(crate) size: Option<String>,
    /// `shared_cpu_list`.
    pub(crate) shared: Option<String>,
}

/// One logical processor, as the kernel writes it.
#[derive(Clone, Debug, Default)]
pub(crate) struct SysfsCpu {
    /// Its number.
    pub(crate) id: u16,
    /// `topology/core_id`.
    pub(crate) core_id: Option<String>,
    /// `topology/physical_package_id`.
    pub(crate) package_id: Option<String>,
    /// `cpu_capacity`.
    pub(crate) capacity: Option<String>,
    /// `cpufreq/cpuinfo_max_freq`.
    pub(crate) max_frequency: Option<String>,
    /// `cache/index*`.
    pub(crate) caches: Vec<SysfsCache>,
}

/// What a reading of the files of the kernel gives, as texts.
#[derive(Clone, Debug, Default)]
pub(crate) struct SysfsSample {
    /// `devices/system/cpu/online`.
    pub(crate) online: String,
    /// `devices/system/cpu/possible`.
    pub(crate) possible: Option<String>,
    /// The logical processors.
    pub(crate) cpus: Vec<SysfsCpu>,
    /// `devices/cpu_core/cpus`, on a hybrid processor.
    pub(crate) core_list: Option<String>,
    /// `devices/cpu_atom/cpus`, on a hybrid processor.
    pub(crate) atom_list: Option<String>,
    /// `devices/system/node/node<N>/cpulist`, with `N`.
    pub(crate) nodes: Vec<(u16, String)>,
}

/// The numbers of a list the kernel writes (`0-3,8,10-11`); `None` when it cannot be read.
pub(crate) fn parse_list(text: &str) -> Option<Vec<u16>> {
    let mut units = Vec::new();
    for part in text
        .trim()
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        match part.split_once('-') {
            Some((first, last)) => {
                let (first, last) = (
                    first.trim().parse::<u16>().ok()?,
                    last.trim().parse::<u16>().ok()?,
                );
                if last < first {
                    return None;
                }
                units.extend(first..=last);
            }
            None => units.push(part.parse().ok()?),
        }
    }
    Some(units)
}

/// A size the kernel writes (`32768K`, `8M`, `512`), in bytes.
fn parse_size(text: &str) -> Option<u64> {
    let text = text.trim();
    let (digits, unit) = match text.char_indices().last()? {
        (at, 'K' | 'k') => (&text[..at], KIB),
        (at, 'M' | 'm') => (&text[..at], MIB),
        _ => (text, 1),
    };
    digits.trim().parse::<u64>().ok()?.checked_mul(unit)
}

/// A number the kernel writes.
fn parse_number(text: Option<&String>) -> Option<u64> {
    text?.trim().parse().ok()
}

/// The files of logical processor `unit` in `sample`.
fn cpu_of(sample: &SysfsSample, unit: u16) -> Option<&SysfsCpu> {
    sample.cpus.iter().find(|cpu| cpu.id == unit)
}

/// The levels of values `values` (one per unit, all present), from the largest: values
/// within `SAME_LEVEL_RATIO` of the one above them join its level. The level of each unit,
/// and the mean value of each level relative to the mean of level 0 (1 for level 0).
fn levels_by_value(values: &[u64]) -> (Vec<u8>, Vec<f32>) {
    let mut distinct: Vec<u64> = values.to_vec();
    distinct.sort_unstable_by(|a, b| b.cmp(a));
    distinct.dedup();
    let mut level_of_value: Vec<(u64, u8)> = Vec::with_capacity(distinct.len());
    let mut rank: u8 = 0;
    let mut above: Option<u64> = None;
    for &value in &distinct {
        if let Some(above) = above
            && real(value) < real(above) * SAME_LEVEL_RATIO
        {
            rank = rank.saturating_add(1);
        }
        level_of_value.push((value, rank));
        above = Some(value);
    }
    let levels: Vec<u8> = values
        .iter()
        .map(|value| {
            level_of_value
                .iter()
                .find(|(v, _)| v == value)
                .map_or(0, |&(_, rank)| rank)
        })
        .collect();
    let count = usize::from(rank) + 1;
    let mut sums = vec![(0_u128, 0_u128); count];
    for (&value, &level) in values.iter().zip(&levels) {
        let (sum, members) = &mut sums[usize::from(level)];
        *sum += u128::from(value);
        *members += 1;
    }
    let (first_sum, first_members) = sums[0];
    let scale = u128::from(u16::MAX);
    // The mean of a level over the mean of level 0, in steps of 1/65535, in whole numbers:
    // (sum × members of level 0) ÷ (members × sum of level 0), never above 1 since level 0
    // holds the largest values.
    let relative = sums
        .iter()
        .map(|&(sum, members)| {
            let steps = (sum * first_members * scale) / (members * first_sum).max(1);
            f32::from(u16::try_from(steps).unwrap_or(u16::MAX)) / f32::from(u16::MAX)
        })
        .collect();
    (levels, relative)
}

/// The level of each unit, the capacity of each level, how they were told apart, and the
/// reason the capacity is absent, by the chain of §3.23 point 2.
fn tell_levels(
    sample: &SysfsSample,
    units: &[u16],
) -> (
    Vec<u8>,
    Vec<Option<f32>>,
    CapacitySource,
    Option<&'static str>,
) {
    let all_of = |field: fn(&SysfsCpu) -> Option<&String>| -> Option<Vec<u64>> {
        units
            .iter()
            .map(|&unit| parse_number(cpu_of(sample, unit).and_then(field)).filter(|&v| v > 0))
            .collect()
    };
    for (field, source) in [
        (
            (|cpu: &SysfsCpu| cpu.capacity.as_ref()) as fn(&SysfsCpu) -> Option<&String>,
            CapacitySource::Capacity,
        ),
        (
            |cpu: &SysfsCpu| cpu.max_frequency.as_ref(),
            CapacitySource::MaxFrequency,
        ),
    ] {
        if let Some(values) = all_of(field) {
            let (levels, means) = levels_by_value(&values);
            return (levels, means.into_iter().map(Some).collect(), source, None);
        }
    }
    let lists = sample
        .core_list
        .as_deref()
        .and_then(parse_list)
        .zip(sample.atom_list.as_deref().and_then(parse_list));
    if let Some((_, atoms)) = lists.filter(|(cores, atoms)| !cores.is_empty() && !atoms.is_empty())
    {
        let levels: Vec<u8> = units
            .iter()
            .map(|unit| u8::from(atoms.contains(unit)))
            .collect();
        if levels.contains(&0) {
            return (
                levels,
                vec![None, None],
                CapacitySource::CoreType,
                Some(CAPACITY_FROM_TYPE),
            );
        }
    }
    (
        vec![0; units.len()],
        vec![None],
        CapacitySource::NamesOnly,
        Some(CAPACITY_NOT_GIVEN),
    )
}

/// The last cache of a logical processor that is not an instruction cache: its level, its
/// size and the units that share it.
fn last_cache(cpu: &SysfsCpu) -> Option<(u64, Option<u64>, Vec<u16>)> {
    cpu.caches
        .iter()
        .filter(|cache| cache.kind.as_deref().map(str::trim) != Some("Instruction"))
        .filter_map(|cache| {
            let level = parse_number(cache.level.as_ref())?;
            let shared = parse_list(cache.shared.as_deref()?)?;
            Some((level, cache.size.as_deref().and_then(parse_size), shared))
        })
        .max_by_key(|(level, ..)| *level)
}

/// The size of the cache of `level` and `kind` of `cpu`, and the units that share it.
fn cache_of(cpu: &SysfsCpu, level: u64, kind: &str) -> Option<(u64, Vec<u16>)> {
    cpu.caches.iter().find_map(|cache| {
        let matches = parse_number(cache.level.as_ref()) == Some(level)
            && cache.kind.as_deref().map(str::trim) == Some(kind);
        if !matches {
            return None;
        }
        let size = cache.size.as_deref().and_then(parse_size)?;
        let shared = cache
            .shared
            .as_deref()
            .and_then(parse_list)
            .unwrap_or_default();
        Some((size, shared))
    })
}

/// The description a sample gives; `None` when its list of online processors cannot be
/// read. The mask, the quota and the bound are the reader's to add.
pub(crate) fn describe(
    sample: &SysfsSample,
    line_bytes: u32,
    page_bytes: u32,
) -> Option<TopologyDescription> {
    let mut online = parse_list(&sample.online)?;
    online.sort_unstable();
    online.dedup();
    if online.is_empty() {
        return None;
    }
    let cpu = |unit: u16| cpu_of(sample, unit);
    let mut absent = Vec::new();
    // The physical core of each unit: package and core numbers; a unit without them is a
    // core of its own.
    let mut keys: Vec<(u64, u64)> = Vec::new();
    let mut cores = Vec::with_capacity(online.len());
    let mut threads_told = true;
    for &unit in &online {
        let key = cpu(unit).and_then(|cpu| {
            Some((
                parse_number(cpu.package_id.as_ref()).unwrap_or(0),
                parse_number(cpu.core_id.as_ref())?,
            ))
        });
        let key = key.unwrap_or_else(|| {
            threads_told = false;
            (u64::MAX, u64::from(unit))
        });
        let core = keys.iter().position(|k| *k == key).unwrap_or_else(|| {
            keys.push(key);
            keys.len() - 1
        });
        cores.push(u32::try_from(core).unwrap_or(u32::MAX));
    }
    if !threads_told {
        absent.push(AbsentFact {
            fact: TopologyFact::HardwareThreads,
            reason: THREADS_NOT_TOLD,
        });
    }
    let (levels_of_units, capacities, source, no_capacity) = tell_levels(sample, &online);
    if let Some(reason) = no_capacity {
        absent.push(AbsentFact {
            fact: TopologyFact::LevelCapacity,
            reason,
        });
    }
    let mut units = Vec::with_capacity(online.len());
    for ((&os_id, &core), &level) in online.iter().zip(&cores).zip(&levels_of_units) {
        units.push(UnitDescription { os_id, level, core });
    }
    let mut levels = Vec::with_capacity(capacities.len());
    for (rank, capacity) in capacities.iter().enumerate() {
        let rank = u8::try_from(rank).unwrap_or(u8::MAX);
        let members: Vec<&UnitDescription> = units.iter().filter(|u| u.level == rank).collect();
        let Some(first) = members.first() else {
            continue;
        };
        let mut level_cores: Vec<u32> = members.iter().map(|u| u.core).collect();
        level_cores.sort_unstable();
        let units_count = level_cores.len();
        level_cores.dedup();
        let core_count = u16::try_from(level_cores.len()).unwrap_or(u16::MAX);
        let threads = u8::try_from(units_count.div_ceil(level_cores.len().max(1))).unwrap_or(1);
        let first_cpu = cpu(first.os_id);
        let l1d = first_cpu.and_then(|c| cache_of(c, 1, "Data"));
        let l2 = first_cpu.and_then(|c| cache_of(c, 2, "Unified"));
        let cores_per_l2 = l2.as_ref().map_or(0, |(_, shared)| {
            let mut shared_cores: Vec<u32> = units
                .iter()
                .filter(|u| shared.contains(&u.os_id))
                .map(|u| u.core)
                .collect();
            shared_cores.sort_unstable();
            shared_cores.dedup();
            u16::try_from(shared_cores.len()).unwrap_or(u16::MAX)
        });
        let label = match source {
            CapacitySource::CoreType if rank == 0 => LevelLabel::from_system_name(CORE_LEVEL),
            CapacitySource::CoreType => LevelLabel::from_system_name(ATOM_LEVEL),
            _ => LevelLabel::ranked(rank),
        };
        levels.push(LevelDescription {
            label,
            capacity: *capacity,
            cores: core_count,
            cores_max: core_count,
            threads_per_core: threads.max(1),
            cores_per_l2,
            l1d_bytes: l1d
                .and_then(|(size, _)| u32::try_from(size).ok())
                .unwrap_or(0),
            l2_bytes: l2.map_or(0, |(size, _)| size),
        });
    }
    let node_of = |unit: u16| -> u16 {
        sample
            .nodes
            .iter()
            .find(|(_, list)| parse_list(list).is_some_and(|units| units.contains(&unit)))
            .map_or(0, |(node, _)| *node)
    };
    if sample.nodes.is_empty() {
        absent.push(AbsentFact {
            fact: TopologyFact::MemoryNodes,
            reason: NO_NODES,
        });
    }
    let mut domains: Vec<DomainDescription> = Vec::new();
    for &unit in &online {
        let Some((_, size, shared)) = cpu(unit).and_then(last_cache) else {
            continue;
        };
        if domains.iter().any(|domain| domain.units.contains(unit)) {
            continue;
        }
        let members: UnitSet = shared.into_iter().filter(|u| online.contains(u)).collect();
        if members.is_empty() || domains.iter().any(|domain| domain.units.meets(&members)) {
            continue;
        }
        domains.push(DomainDescription {
            memory_node: node_of(members.first().unwrap_or(unit)),
            units: members,
            last_level_bytes: size,
        });
    }
    if domains.is_empty() {
        absent.push(AbsentFact {
            fact: TopologyFact::CacheDomains,
            reason: NO_CACHES,
        });
    }
    let possible = sample
        .possible
        .as_deref()
        .and_then(parse_list)
        .and_then(|units| u32::try_from(units.len()).ok());
    let mut description = TopologyDescription::of_levels(levels, line_bytes, page_bytes);
    description.units = units;
    description.domains = domains;
    description.units_max = possible;
    description.hardware_threads_told = threads_told;
    description.capacity_source = source;
    description.absent = absent;
    Some(description)
}

/// The paths of the process's control groups in `/proc/self/cgroup`: the unified one
/// (version 2, `0::/path`) and the one of the processor controller (version 1).
pub(crate) fn cgroup_paths(text: &str) -> (Option<String>, Option<String>) {
    let mut unified = None;
    let mut processor = None;
    for line in text.lines() {
        let mut fields = line.splitn(3, ':');
        let (Some(id), Some(controllers), Some(path)) =
            (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        if id == "0" && controllers.is_empty() {
            unified = Some(path.trim().to_owned());
        } else if controllers.split(',').any(|c| c == "cpu") {
            processor = Some(path.trim().to_owned());
        }
    }
    (unified, processor)
}

/// The quota of a `cpu.max` file of version 2 (`250000 100000`); `None` for `max`.
pub(crate) fn quota_of_v2(text: &str) -> Option<CpuQuota> {
    let mut fields = text.split_whitespace();
    let runtime_us = fields.next()?.parse().ok()?;
    let period_us = fields.next()?.parse().ok()?;
    (runtime_us > 0 && period_us > 0).then_some(CpuQuota {
        runtime_us,
        period_us,
    })
}

/// The quota of the two files of version 1 (`cpu.cfs_quota_us`, `cpu.cfs_period_us`);
/// `None` for no limit (`-1`).
pub(crate) fn quota_of_v1(quota: &str, period: &str) -> Option<CpuQuota> {
    let runtime_us: i64 = quota.trim().parse().ok()?;
    let period_us: u64 = period.trim().parse().ok()?;
    let runtime_us = u64::try_from(runtime_us).ok().filter(|&r| r > 0)?;
    (period_us > 0).then_some(CpuQuota {
        runtime_us,
        period_us,
    })
}

/// The smaller of two quotas.
pub(crate) fn tighter(a: Option<CpuQuota>, b: Option<CpuQuota>) -> Option<CpuQuota> {
    match (a, b) {
        (Some(a), Some(b)) => Some(if b.processors() < a.processors() {
            b
        } else {
            a
        }),
        (a, b) => a.or(b),
    }
}

/// The reading of the live files of the kernel.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) mod live {
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::{
        SysfsCache, SysfsCpu, SysfsSample, cgroup_paths, parse_list, quota_of_v1, quota_of_v2,
        tighter,
    };
    use crate::description::CpuQuota;

    /// The folder of the logical processors.
    const CPU_ROOT: &str = "/sys/devices/system/cpu";
    /// The list of the large cores of a hybrid processor.
    const CORE_LIST: &str = "/sys/devices/cpu_core/cpus";
    /// The list of its small cores.
    const ATOM_LIST: &str = "/sys/devices/cpu_atom/cpus";
    /// The folder of the memory nodes.
    const NODE_ROOT: &str = "/sys/devices/system/node";
    /// The control groups of the process.
    const PROCESS_CGROUPS: &str = "/proc/self/cgroup";
    /// The root of the control groups.
    const CGROUP_ROOT: &str = "/sys/fs/cgroup";
    /// Where version 1 mounts the processor controller, under either name.
    const CGROUP_V1_MOUNTS: [&str; 2] = ["/sys/fs/cgroup/cpu,cpuacct", "/sys/fs/cgroup/cpu"];
    /// The most caches of one processor the reading looks for (`index0` to `index15`): the
    /// kernel numbers them from 0 without gaps, and a processor has a handful.
    const MOST_CACHE_INDICES: u32 = 16;

    /// A file of the kernel, when it can be read.
    fn read(path: &Path) -> Option<String> {
        fs::read_to_string(path).ok()
    }

    /// The files of one logical processor.
    fn read_cpu(id: u16) -> SysfsCpu {
        let base = PathBuf::from(CPU_ROOT).join(format!("cpu{id}"));
        let mut caches = Vec::new();
        for index in 0..MOST_CACHE_INDICES {
            let cache = base.join("cache").join(format!("index{index}"));
            if !cache.exists() {
                break;
            }
            caches.push(SysfsCache {
                level: read(&cache.join("level")),
                kind: read(&cache.join("type")),
                size: read(&cache.join("size")),
                shared: read(&cache.join("shared_cpu_list")),
            });
        }
        SysfsCpu {
            id,
            core_id: read(&base.join("topology/core_id")),
            package_id: read(&base.join("topology/physical_package_id")),
            capacity: read(&base.join("cpu_capacity")),
            max_frequency: read(&base.join("cpufreq/cpuinfo_max_freq")),
            caches,
        }
    }

    /// The memory nodes and their lists.
    fn read_nodes() -> Vec<(u16, String)> {
        let Ok(entries) = fs::read_dir(NODE_ROOT) else {
            return Vec::new();
        };
        let mut nodes = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(number) = name.to_str().and_then(|n| n.strip_prefix("node")) else {
                continue;
            };
            let (Ok(node), Some(list)) =
                (number.parse::<u16>(), read(&entry.path().join("cpulist")))
            else {
                continue;
            };
            nodes.push((node, list));
        }
        nodes.sort_unstable_by_key(|(node, _)| *node);
        nodes
    }

    /// The sample of the live files; `None` when the list of online processors is missing.
    pub(crate) fn read_sample() -> Option<SysfsSample> {
        let root = PathBuf::from(CPU_ROOT);
        let online = read(&root.join("online"))?;
        let cpus = parse_list(&online)?.into_iter().map(read_cpu).collect();
        Some(SysfsSample {
            online,
            possible: read(&root.join("possible")),
            cpus,
            core_list: read(Path::new(CORE_LIST)),
            atom_list: read(Path::new(ATOM_LIST)),
            nodes: read_nodes(),
        })
    }

    /// The tightest quota of the folder `start` and of every folder above it up to `root`,
    /// read by `quota_in`.
    fn tightest_upwards(
        root: &Path,
        start: &Path,
        quota_in: impl Fn(&Path) -> Option<CpuQuota>,
    ) -> Option<CpuQuota> {
        let mut quota = None;
        let mut folder = Some(start);
        while let Some(at) = folder {
            if !at.starts_with(root) {
                break;
            }
            quota = tighter(quota, quota_in(at));
            folder = at.parent();
        }
        quota
    }

    /// The quota of the process's control groups, the tightest of its group and of those
    /// above it, under version 2 and version 1; `None` when there is none, or when the
    /// groups cannot be read (`Err`).
    pub(crate) fn read_quota() -> Result<Option<CpuQuota>, ()> {
        let text = read(Path::new(PROCESS_CGROUPS)).ok_or(())?;
        let (unified, processor) = cgroup_paths(&text);
        let mut quota = None;
        if let Some(path) = unified {
            let root = Path::new(CGROUP_ROOT);
            let start = root.join(path.trim_start_matches('/'));
            quota = tighter(
                quota,
                tightest_upwards(root, &start, |at| {
                    read(&at.join("cpu.max")).and_then(|t| quota_of_v2(&t))
                }),
            );
        }
        if let Some(path) = processor {
            for mount in CGROUP_V1_MOUNTS {
                let root = Path::new(mount);
                let start = root.join(path.trim_start_matches('/'));
                quota = tighter(
                    quota,
                    tightest_upwards(root, &start, |at| {
                        let runtime = read(&at.join("cpu.cfs_quota_us"))?;
                        let period = read(&at.join("cpu.cfs_period_us"))?;
                        quota_of_v1(&runtime, &period)
                    }),
                );
            }
        }
        Ok(quota)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::topology::CpuTopology;

    /// A cache of a sample.
    fn cache(level: &str, kind: &str, size: &str, shared: &str) -> SysfsCache {
        SysfsCache {
            level: Some(format!("{level}\n")),
            kind: Some(format!("{kind}\n")),
            size: Some(format!("{size}\n")),
            shared: Some(format!("{shared}\n")),
        }
    }

    /// A processor of a sample: number, core, then the optional texts.
    fn cpu(
        id: u16,
        core: u16,
        capacity: Option<&str>,
        frequency: Option<&str>,
        caches: Vec<SysfsCache>,
    ) -> SysfsCpu {
        SysfsCpu {
            id,
            core_id: Some(format!("{core}\n")),
            package_id: Some("0\n".to_owned()),
            capacity: capacity.map(str::to_owned),
            max_frequency: frequency.map(str::to_owned),
            caches,
        }
    }

    /// Two complexes of 8 cores and 16 threads, one with a cache three times larger, on two
    /// memory nodes.
    fn two_complexes() -> SysfsSample {
        let mut cpus = Vec::new();
        for id in 0..32_u16 {
            let core = id % 16;
            let (shared, size) = if core < 8 {
                ("0-7,16-23", "98304K")
            } else {
                ("8-15,24-31", "32768K")
            };
            let sibling = id ^ 16;
            cpus.push(cpu(
                id,
                core,
                None,
                None,
                vec![
                    cache(
                        "1",
                        "Data",
                        "32K",
                        &format!("{},{}", id.min(sibling), id.max(sibling)),
                    ),
                    cache(
                        "1",
                        "Instruction",
                        "32K",
                        &format!("{},{}", id.min(sibling), id.max(sibling)),
                    ),
                    cache(
                        "2",
                        "Unified",
                        "1024K",
                        &format!("{},{}", id.min(sibling), id.max(sibling)),
                    ),
                    cache("3", "Unified", size, shared),
                ],
            ));
        }
        SysfsSample {
            online: "0-31\n".to_owned(),
            possible: Some("0-31\n".to_owned()),
            cpus,
            core_list: None,
            atom_list: None,
            nodes: vec![
                (0, "0-7,16-23\n".to_owned()),
                (1, "8-15,24-31\n".to_owned()),
            ],
        }
    }

    #[test]
    fn domains_read_from_sample_sysfs() {
        let Some(description) = describe(&two_complexes(), 64, 4096) else {
            panic!("the sample is readable");
        };
        let Ok(topology) = CpuTopology::from_description(&description) else {
            panic!("the sample is a machine");
        };
        assert_eq!(topology.domains().len(), 2);
        let first = &topology.domains()[0];
        assert_eq!(first.units, UnitSet::of((0..8).chain(16..24)));
        assert_eq!(first.last_level_bytes, Some(96 * MIB));
        assert_eq!(first.memory_node, 0);
        assert_eq!(topology.domains()[1].memory_node, 1);
        assert_eq!(topology.domains()[1].last_level_bytes, Some(32 * MIB));
        assert_eq!(topology.memory_nodes(), 2);
        let level = &topology.levels()[0];
        assert_eq!((level.cores_permitted, level.threads_per_core), (16, 2));
        assert_eq!(
            (level.l1d_bytes, level.l2_bytes, level.cores_per_l2),
            (32 * 1024, MIB, 1)
        );
        assert!(topology.hardware_threads_told());
        assert_eq!(topology.capacity_source(), CapacitySource::NamesOnly);
        assert!(
            topology
                .absent_reason(TopologyFact::LevelCapacity)
                .is_some()
        );
        assert!(topology.absent_reason(TopologyFact::CacheDomains).is_none());
        // Without caches nor nodes: one domain, one node, both said.
        let mut bare = two_complexes();
        for cpu in &mut bare.cpus {
            cpu.caches.clear();
        }
        bare.nodes.clear();
        let Some(bare) = describe(&bare, 64, 4096) else {
            panic!("the bare sample is readable");
        };
        let Ok(bare) = CpuTopology::from_description(&bare) else {
            panic!("the bare sample is a machine");
        };
        assert_eq!((bare.domains().len(), bare.memory_nodes()), (1, 1));
        assert!(bare.absent_reason(TopologyFact::CacheDomains).is_some());
        assert!(bare.absent_reason(TopologyFact::MemoryNodes).is_some());
    }

    /// Four large cores and four small ones, each link of the chain given or not.
    fn hybrid(capacities: bool, frequencies: bool, types: bool) -> SysfsSample {
        let cpus = (0..8_u16)
            .map(|id| {
                let large = id < 4;
                // Favoured cores: the large ones spread by a few hundredths.
                let capacity = if large { 1024 - id * 10 } else { 450 };
                let frequency = if large {
                    5_400_000 - u32::from(id) * 100_000
                } else {
                    4_000_000
                };
                cpu(
                    id,
                    id,
                    capacities.then(|| format!("{capacity}\n")).as_deref(),
                    frequencies.then(|| format!("{frequency}\n")).as_deref(),
                    Vec::new(),
                )
            })
            .collect();
        SysfsSample {
            online: "0-7".to_owned(),
            possible: Some("0-11".to_owned()),
            cpus,
            core_list: types.then(|| "0-3\n".to_owned()),
            atom_list: types.then(|| "4-7\n".to_owned()),
            nodes: vec![(0, "0-7".to_owned())],
        }
    }

    #[test]
    fn capacity_fallback_chain_on_sample_sysfs() {
        let read = |sample: &SysfsSample| {
            let Some(description) = describe(sample, 64, 4096) else {
                panic!("the sample is readable");
            };
            match CpuTopology::from_description(&description) {
                Ok(topology) => topology,
                Err(error) => panic!("{error}"),
            }
        };
        let by_capacity = read(&hybrid(true, true, true));
        assert_eq!(by_capacity.capacity_source(), CapacitySource::Capacity);
        assert_eq!(by_capacity.levels().len(), 2);
        let small = by_capacity.levels()[1].capacity.unwrap_or(0.0);
        assert!((small - 450.0 / 1009.0).abs() < 0.001, "{small}");
        assert_eq!(by_capacity.levels()[0].capacity, Some(1.0));
        assert_eq!(by_capacity.units_max(), 12);
        let by_frequency = read(&hybrid(false, true, true));
        assert_eq!(by_frequency.capacity_source(), CapacitySource::MaxFrequency);
        assert_eq!(by_frequency.levels().len(), 2);
        assert_eq!(by_frequency.levels()[0].cores_permitted, 4);
        let by_type = read(&hybrid(false, false, true));
        assert_eq!(by_type.capacity_source(), CapacitySource::CoreType);
        assert_eq!(by_type.levels()[0].label.as_str(), "cpu_core");
        assert_eq!(by_type.levels()[1].label.as_str(), "cpu_atom");
        assert_eq!(by_type.levels()[1].capacity, None);
        assert!(by_type.absent_reason(TopologyFact::LevelCapacity).is_some());
        let by_names = read(&hybrid(false, false, false));
        assert_eq!(by_names.capacity_source(), CapacitySource::NamesOnly);
        assert_eq!(by_names.levels().len(), 1);
        // A capacity that some core lacks does not serve: the next link does.
        let mut partial = hybrid(true, true, false);
        partial.cpus[5].capacity = None;
        assert_eq!(
            read(&partial).capacity_source(),
            CapacitySource::MaxFrequency
        );
    }

    #[test]
    fn texts_of_the_kernel_are_read() {
        assert_eq!(
            parse_list("0-3,8,10-11\n"),
            Some(vec![0, 1, 2, 3, 8, 10, 11])
        );
        assert_eq!(parse_list(""), Some(Vec::new()));
        assert_eq!(parse_list("3-1"), None);
        assert_eq!(parse_list("x"), None);
        assert_eq!(parse_size("32768K\n"), Some(32 * MIB));
        assert_eq!(parse_size("8M"), Some(8 * MIB));
        assert_eq!(parse_size("512"), Some(512));
        assert_eq!(parse_size(""), None);
        let groups = "12:cpu,cpuacct:/user.slice\n0::/system.slice/game.scope\n";
        assert_eq!(
            cgroup_paths(groups),
            (
                Some("/system.slice/game.scope".to_owned()),
                Some("/user.slice".to_owned())
            )
        );
        let quota = quota_of_v2("250000 100000\n");
        assert_eq!(quota.map(CpuQuota::whole_processors), Some(3));
        assert_eq!(quota_of_v2("max 100000\n"), None);
        assert_eq!(quota_of_v1("-1\n", "100000\n"), None);
        let v1 = quota_of_v1("50000\n", "100000\n");
        assert_eq!(v1.map(CpuQuota::whole_processors), Some(1));
        assert_eq!(tighter(quota, v1), v1);
        assert_eq!(tighter(None, quota), quota);
        let (levels, means) = levels_by_value(&[1024, 1014, 840, 400, 1024]);
        assert_eq!(levels, [0, 0, 1, 2, 0]);
        assert_eq!(means.len(), 3);
    }
}
