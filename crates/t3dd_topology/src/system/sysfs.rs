//! Linux and Android: the topology read from the files of the kernel, by the standard
//! library (§3.23 points 1 and 2): the logical processors, their cores, the capacity of
//! each core by the written fallback chain (capacity, then highest frequency, then type,
//! then nothing), the cache each shares last, the memory nodes, and the quota of the control
//! group. The reading of the texts is separate from the reading of the files, so that the
//! continuous integration of every system plays it on sample texts. The structure is read
//! again only when the list of online processors or the turbo changes, and the topology is
//! rebuilt only when the mask or the quota changes too: a rereading every two seconds reads
//! those few files. Designed, not measured.

use std::collections::BTreeMap;
use std::path::Path;

use t3dd_alloc::own_groups::{GroupUnproven, OwnGroups};
use t3dd_alloc::system_reads::{
    CPUSET_CONTROLLER, GroupHierarchy, LIMIT_UNREAD, PROCESSOR_CONTROLLER, ProcessGroups,
    read_limit_file,
};
use t3dd_base::noise::real;
use t3dd_base::{KIB, MIB};

use crate::description::{
    AbsentFact, CapacitySource, CpuQuota, DomainDescription, LevelDescription, LevelLabel,
    TopologyDescription, TopologyFact, UnitDescription,
};
use crate::units::UnitSet;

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
    /// `topology/core_cpus_list`, or `topology/thread_siblings_list` on an older kernel: the
    /// logical processors of its core, which tells the core whatever its numbers.
    pub(crate) core_siblings: Option<String>,
    /// `topology/core_id`: numbered again from 0 in each cluster on ARM.
    pub(crate) core_id: Option<String>,
    /// `topology/physical_package_id`.
    pub(crate) package_id: Option<String>,
    /// `topology/die_id`.
    pub(crate) die_id: Option<String>,
    /// `topology/cluster_id`.
    pub(crate) cluster_id: Option<String>,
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
    /// The logical processors, in the increasing order of their numbers.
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

/// Fixed (format): the line of `/proc/<pid>/status` that lists the units its main thread may
/// run on.
const ALLOWED_LIST_KEY: &str = "Cpus_allowed_list:";

/// The units the status of a process (`/proc/self/status`) lists as permitted to its main
/// thread, at any count of processors: the reading when the mask of the system call, of a
/// fixed size, cannot hold the processors of the machine. `None` when the line is missing or
/// cannot be read.
pub(crate) fn allowed_units_of_status(text: &str) -> Option<UnitSet> {
    let list = text
        .lines()
        .find_map(|line| line.strip_prefix(ALLOWED_LIST_KEY))?;
    Some(parse_list(list)?.into_iter().collect())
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

/// The files of logical processor `unit` in `sample`, found by halving: the processors are
/// kept in the order of their numbers.
fn cpu_of(sample: &SysfsSample, unit: u16) -> Option<&SysfsCpu> {
    let at = sample.cpus.binary_search_by_key(&unit, |cpu| cpu.id).ok()?;
    sample.cpus.get(at)
}

/// Fixed (format): the numbers that name a core in the files of the kernel: its package, its
/// die, its cluster and its own.
const CORE_NUMBERS: usize = 4;

/// Fixed (format): the level of the first cache, as the kernel numbers the levels of the
/// caches (`cache/index*/level`).
const FIRST_CACHE_LEVEL: u64 = 1;

/// Fixed (format): the level of the second cache, as the kernel numbers the levels of the
/// caches (`cache/index*/level`).
const SECOND_CACHE_LEVEL: u64 = 2;

/// What tells the physical core of a logical processor apart.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum CoreKey {
    /// The lowest logical processor of its core, from the kernel's list of the core.
    Siblings(u16),
    /// Package, die, cluster and core numbers: the core number alone repeats in each cluster
    /// on ARM (the package is 0 there, the core numbered again in each cluster).
    Numbers([u64; CORE_NUMBERS]),
    /// Nothing tells it: the logical processor is a core of its own.
    Alone(u16),
}

/// The core of logical processor `unit`; `Alone` when the kernel does not tell it.
fn core_key(cpu: Option<&SysfsCpu>, unit: u16) -> CoreKey {
    let Some(cpu) = cpu else {
        return CoreKey::Alone(unit);
    };
    if let Some(first) = cpu
        .core_siblings
        .as_deref()
        .and_then(parse_list)
        .and_then(|siblings| siblings.into_iter().min())
    {
        return CoreKey::Siblings(first);
    }
    let number = |text: &Option<String>| parse_number(text.as_ref()).unwrap_or(0);
    match parse_number(cpu.core_id.as_ref()) {
        Some(core) => CoreKey::Numbers([
            number(&cpu.package_id),
            number(&cpu.die_id),
            number(&cpu.cluster_id),
            core,
        ]),
        None => CoreKey::Alone(unit),
    }
}

/// The levels of values `values` (one per unit, all present), from the largest: values
/// within `same_level_ratio` of the one above them join its level (the setting
/// `task.topology.same_level_ratio`: the kernel spreads the cores of one level by a few
/// hundredths, the favoured cores of a processor, while the levels of a hybrid processor
/// stand a quarter apart or more). The level of each unit, and the mean value of each level
/// relative to the mean of level 0 (1 for level 0).
fn levels_by_value(values: &[u64], same_level_ratio: f64) -> (Vec<u8>, Vec<f32>) {
    let mut distinct: Vec<u64> = values.to_vec();
    distinct.sort_unstable_by(|a, b| b.cmp(a));
    distinct.dedup();
    // The rank of each distinct value, in the same order: found by halving in `distinct`.
    let mut ranks: Vec<u8> = Vec::with_capacity(distinct.len());
    let mut rank: u8 = 0;
    let mut above: Option<u64> = None;
    for &value in &distinct {
        if let Some(above) = above
            && real(value) < real(above) * same_level_ratio
        {
            rank = rank.saturating_add(1);
        }
        ranks.push(rank);
        above = Some(value);
    }
    let levels: Vec<u8> = values
        .iter()
        .map(|value| {
            distinct
                .binary_search_by(|probe| value.cmp(probe))
                .ok()
                .and_then(|at| ranks.get(at).copied())
                .unwrap_or(0)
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
            f32::from(t3dd_base::saturated_u16_of_u128(steps)) / f32::from(u16::MAX)
        })
        .collect();
    (levels, relative)
}

/// The level of each unit, the capacity of each level, how they were told apart, and the
/// reason the capacity is absent, by the chain of §3.23 point 2; `same_level_ratio` as
/// `levels_by_value` reads it.
fn tell_levels(
    sample: &SysfsSample,
    units: &[u16],
    same_level_ratio: f64,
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
            let (levels, means) = levels_by_value(&values, same_level_ratio);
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
        let atoms: UnitSet = atoms.into_iter().collect();
        let levels: Vec<u8> = units
            .iter()
            .map(|&unit| u8::from(atoms.contains(unit)))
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
/// read. The mask, the quota and the bound are the reader's to add; `same_level_ratio` tells
/// the levels apart (`levels_by_value`).
pub(crate) fn describe(
    sample: &SysfsSample,
    line_bytes: u32,
    page_bytes: u32,
    same_level_ratio: f64,
) -> Option<TopologyDescription> {
    let mut online = parse_list(&sample.online)?;
    online.sort_unstable();
    online.dedup();
    if online.is_empty() {
        return None;
    }
    let online_set: UnitSet = online.iter().copied().collect();
    // Each list of a memory node, read once.
    let nodes: Vec<(u16, UnitSet)> = sample
        .nodes
        .iter()
        .filter_map(|(node, list)| Some((*node, parse_list(list)?.into_iter().collect())))
        .collect();
    let node_of = |unit: u16| -> u16 {
        nodes
            .iter()
            .find(|(_, units)| units.contains(unit))
            .map_or(0, |(node, _)| *node)
    };
    let cpu = |unit: u16| cpu_of(sample, unit);
    let mut absent = Vec::new();
    // The physical core of each unit, numbered in the order the units are met.
    let mut core_numbers: BTreeMap<CoreKey, u32> = BTreeMap::new();
    let mut cores = Vec::with_capacity(online.len());
    let mut threads_told = true;
    for &unit in &online {
        let key = core_key(cpu(unit), unit);
        threads_told &= !matches!(key, CoreKey::Alone(_));
        let next = t3dd_base::saturated_u32(core_numbers.len());
        cores.push(*core_numbers.entry(key).or_insert(next));
    }
    if !threads_told {
        absent.push(AbsentFact {
            fact: TopologyFact::HardwareThreads,
            reason: THREADS_NOT_TOLD,
        });
    }
    // The core of a unit, by halving in the sorted online list.
    let core_of = |unit: u16| online.binary_search(&unit).ok().map(|at| cores[at]);
    let (levels_of_units, capacities, source, no_capacity) =
        tell_levels(sample, &online, same_level_ratio);
    if let Some(reason) = no_capacity {
        absent.push(AbsentFact {
            fact: TopologyFact::LevelCapacity,
            reason,
        });
    }
    let mut units = Vec::with_capacity(online.len());
    let mut members: Vec<Vec<usize>> = vec![Vec::new(); capacities.len()];
    for (at, ((&os_id, &core), &level)) in
        online.iter().zip(&cores).zip(&levels_of_units).enumerate()
    {
        units.push(UnitDescription {
            os_id,
            level,
            core,
            memory_node: node_of(os_id),
        });
        if let Some(of_level) = members.get_mut(usize::from(level)) {
            of_level.push(at);
        }
    }
    let mut levels = Vec::with_capacity(capacities.len());
    for (rank, (capacity, of_level)) in capacities.iter().zip(&members).enumerate() {
        let rank = t3dd_base::saturated_u8(rank);
        let Some(&first) = of_level.first() else {
            continue;
        };
        let mut level_cores: Vec<u32> = of_level.iter().map(|&at| cores[at]).collect();
        level_cores.sort_unstable();
        let units_count = level_cores.len();
        level_cores.dedup();
        let core_count = t3dd_base::saturated_u16(level_cores.len());
        let threads = u8::try_from(units_count.div_ceil(level_cores.len().max(1))).unwrap_or(1);
        let first_cpu = cpu(online[first]);
        let l1d = first_cpu.and_then(|c| cache_of(c, FIRST_CACHE_LEVEL, "Data"));
        let l2 = first_cpu.and_then(|c| cache_of(c, SECOND_CACHE_LEVEL, "Unified"));
        let cores_per_l2 = l2.as_ref().map_or(0, |(_, shared)| {
            let mut shared_cores: Vec<u32> = shared.iter().filter_map(|&u| core_of(u)).collect();
            shared_cores.sort_unstable();
            shared_cores.dedup();
            t3dd_base::saturated_u16(shared_cores.len())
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
    if nodes.is_empty() {
        absent.push(AbsentFact {
            fact: TopologyFact::MemoryNodes,
            reason: NO_NODES,
        });
    }
    let mut domains: Vec<DomainDescription> = Vec::new();
    let mut covered = UnitSet::new();
    for &unit in &online {
        if covered.contains(unit) {
            continue;
        }
        let Some((_, size, shared)) = cpu(unit).and_then(last_cache) else {
            continue;
        };
        let members: UnitSet = shared
            .into_iter()
            .filter(|&u| online_set.contains(u))
            .collect();
        if members.is_empty() || members.meets(&covered) {
            continue;
        }
        covered.add_all(&members);
        super::push_cut_by_node(&mut domains, &members, size, node_of);
    }
    if domains.is_empty() {
        absent.push(AbsentFact {
            fact: TopologyFact::CacheDomains,
            reason: NO_CACHES,
        });
        // No shared cache told, several memory nodes: a domain of each node, as under
        // Windows (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, point 6).
        if !nodes.is_empty() {
            super::push_cut_by_node(&mut domains, &online_set, None, node_of);
        }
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

/// Fixed (format): the runtime of a `cpu.max` of version 2 that gives no limit.
const NO_LIMIT_V2: &str = "max";
/// Fixed (format): the `cpu.cfs_quota_us` of version 1 that gives no limit.
const NO_LIMIT_V1: &str = "-1";

/// The quota of `runtime` in every `period`, both in microseconds; `Err` when they are no quota.
fn quota_of(runtime: &str, period: Option<&str>) -> Result<Option<CpuQuota>, &'static str> {
    let positive = |text: &str| text.parse::<u64>().ok().filter(|&us| us > 0);
    positive(runtime)
        .zip(period.and_then(positive))
        .map(|(runtime_us, period_us)| {
            Some(CpuQuota {
                runtime_us,
                period_us,
            })
        })
        .ok_or(LIMIT_UNREAD)
}

/// The quota of a `cpu.max` file of version 2 (`250000 100000`); `Ok(None)` for `max`.
fn quota_of_v2(text: &str) -> Result<Option<CpuQuota>, &'static str> {
    let mut fields = text.split_whitespace();
    match fields.next().unwrap_or_default() {
        NO_LIMIT_V2 => Ok(None),
        runtime => quota_of(runtime, fields.next()),
    }
}

/// The quota of the two files of version 1 (`cpu.cfs_quota_us`, `cpu.cfs_period_us`);
/// `Ok(None)` for no limit (`-1`).
fn quota_of_v1(quota: &str, period: Option<&str>) -> Result<Option<CpuQuota>, &'static str> {
    match quota.trim() {
        NO_LIMIT_V1 => Ok(None),
        runtime => quota_of(runtime, period.map(str::trim)),
    }
}

/// The quota the group of version 2 of the folder `at` puts; `Ok(None)`: none.
fn unified_quota_at(at: &Path) -> Result<Option<CpuQuota>, &'static str> {
    read_limit_file(&at.join("cpu.max"))?.map_or(Ok(None), |text| quota_of_v2(&text))
}

/// The quota the group of version 1 of the folder `at` puts; `Ok(None)`: none.
fn legacy_quota_at(at: &Path) -> Result<Option<CpuQuota>, &'static str> {
    let Some(quota) = read_limit_file(&at.join("cpu.cfs_quota_us"))? else {
        return Ok(None);
    };
    quota_of_v1(&quota, read_file(&at.join("cpu.cfs_period_us")).as_deref())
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

/// A file, when it can be read.
pub(crate) fn read_file(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// The roots where the control groups are usually mounted: the unified hierarchy, the
/// processor controller of the first one under either of its names (the first that exists is
/// taken: under systemd, `cpu` is a link to `cpu,cpuacct`, one hierarchy, read once), and its
/// cpuset controller.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GroupRoots<'a> {
    /// The usual mount of the unified hierarchy.
    pub(crate) unified: &'a str,
    /// The usual mounts of the processor controller of the first hierarchy.
    pub(crate) processor: &'a [&'a str],
    /// The usual mount of the cpuset controller of the first hierarchy.
    pub(crate) cpuset: &'a str,
}

/// Visits the folder of the process's group `group` in `hierarchy`, then every folder above it
/// up to the mount it lies under. Nothing, and why, when no folder is proven to be the
/// process's (`OwnGroups::find`): a limit that may be another group's is never read.
fn each_upwards(
    own: &mut OwnGroups,
    hierarchy: GroupHierarchy,
    group: &str,
    usual_root: &str,
    visit: impl FnMut(&Path),
) -> Result<(), GroupUnproven> {
    own.find(hierarchy, group, usual_root)?
        .up_to_the_mount()
        .for_each(visit);
    Ok(())
}

/// The quota of the process's control groups `groups`: the tightest of its group and of
/// those above it, under version 2 and under version 1, each folder proven the process's by
/// `own`. `Ok(None)`: no quota; `Err`: a tighter quota may hold, because the file of a quota does
/// not read, or because none is found and the group of the hierarchy that holds the processor
/// controller is not proven.
pub(crate) fn quota_under(
    groups: ProcessGroups<'_>,
    own: &mut OwnGroups,
    roots: GroupRoots<'_>,
) -> Result<Option<CpuQuota>, QuotaUnread> {
    let mut quota = None;
    let mut every_file_read = true;
    let mut take = |found: Result<Option<CpuQuota>, &'static str>| match found {
        Ok(found) => quota = tighter(quota, found),
        Err(_) => every_file_read = false,
    };
    let mut proven = Ok(());
    if let Some(group) = groups.unified {
        proven = each_upwards(own, GroupHierarchy::Unified, group, roots.unified, |at| {
            take(unified_quota_at(at));
        });
    }
    let usual = roots
        .processor
        .iter()
        .find(|mount| Path::new(mount).exists())
        .or(roots.processor.first());
    if let (Some(group), Some(usual)) = (groups.processor, usual) {
        let hierarchy = GroupHierarchy::Legacy(PROCESSOR_CONTROLLER);
        proven = each_upwards(own, hierarchy, group, usual, |at| {
            take(legacy_quota_at(at));
        });
    }
    match quota {
        read if !every_file_read => Err(QuotaUnread::LimitFile { read }),
        Some(quota) => Ok(Some(quota)),
        None => proven.map(|()| None).map_err(QuotaUnread::Unproven),
    }
}

/// The units the cpuset of the process's control groups `groups` gives it (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`,
/// point 13): `cpuset.cpus.effective` under version 2, `cpuset.effective_cpus` or else
/// `cpuset.cpus` under version 1, the tightest of the group and of those above it (their
/// intersection), each folder proven the process's by `own`. `None` when no group gives one,
/// or none is proven: the mask of the main thread, which the kernel keeps within the cpuset,
/// bounds the units then.
pub(crate) fn cpuset_under(
    groups: ProcessGroups<'_>,
    own: &mut OwnGroups,
    roots: GroupRoots<'_>,
) -> Option<UnitSet> {
    let mut units: Option<UnitSet> = None;
    let mut narrow = |found: Option<String>| {
        let Some(list) = found.as_deref().and_then(parse_list) else {
            return;
        };
        let found: UnitSet = list.into_iter().collect();
        units = Some(match units.take() {
            Some(seen) => seen.intersection(&found),
            None => found,
        });
    };
    if let Some(group) = groups.unified {
        let _proven = each_upwards(own, GroupHierarchy::Unified, group, roots.unified, |at| {
            narrow(read_file(&at.join("cpuset.cpus.effective")));
        });
    }
    if let Some(group) = groups.cpuset {
        let hierarchy = GroupHierarchy::Legacy(CPUSET_CONTROLLER);
        let _proven = each_upwards(own, hierarchy, group, roots.cpuset, |at| {
            narrow(
                read_file(&at.join("cpuset.effective_cpus"))
                    .or_else(|| read_file(&at.join("cpuset.cpus"))),
            );
        });
    }
    units
}

/// The units the process may use (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, point 13): the mask of its main thread (no
/// mask holds for a whole process under Linux: a mask posed by `taskset` on one thread only
/// is seen for that thread only) crossed with the cpuset of its control groups, which bounds
/// the process for real; either alone when the other is missing, the mask alone when the two
/// share nothing.
pub(crate) fn permitted_mask(
    main_thread: Option<UnitSet>,
    cpuset: Option<UnitSet>,
) -> Option<UnitSet> {
    // A process runs on one unit at least: an empty set says nothing.
    let said = |units: Option<UnitSet>| units.filter(|units| !units.is_empty());
    match (said(main_thread), said(cpuset)) {
        (Some(mask), Some(cpuset)) => {
            let both = mask.intersection(&cpuset);
            Some(if both.is_empty() { mask } else { both })
        }
        (mask, cpuset) => mask.or(cpuset),
    }
}

/// The profile that says the low power mode (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, points 6 and 14).
#[cfg(any(target_os = "linux", test))]
const LOW_POWER_PROFILE: &str = "low-power";

/// The profiles that say the low power mode only on a machine that does not offer
/// `low-power` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, point 14): a laptop that offers only `quiet` or `cool` saves its
/// energy there; one that offers `low-power` too names by them a noise or a heat the user
/// chose.
#[cfg(any(target_os = "linux", test))]
const SAVING_PROFILES_WITHOUT_LOW_POWER: &[&str] = &["quiet", "cool"];

/// Whether `profile`, the text of `/sys/firmware/acpi/platform_profile`, says the low power
/// mode; `choices` the text of `platform_profile_choices`, the profiles offered, separated by
/// spaces. When the choices do not read, no `low-power` is known to be offered: `quiet` and
/// `cool` count.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn low_power_of_profile(profile: &str, choices: Option<&str>) -> bool {
    let profile = profile.trim();
    if profile == LOW_POWER_PROFILE {
        return true;
    }
    let offers_low_power = choices.is_some_and(|choices| {
        choices
            .split_whitespace()
            .any(|choice| choice == LOW_POWER_PROFILE)
    });
    !offers_low_power && SAVING_PROFILES_WITHOUT_LOW_POWER.contains(&profile)
}

/// The state of the turbo, as the files of the kernel give it, a file absent counting as a
/// value: a change of the turbo changes the highest frequencies, so the levels (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`,
/// point 15).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TurboState {
    /// `intel_pstate/no_turbo`.
    pub(crate) no_turbo: Option<String>,
    /// `cpufreq/boost`.
    pub(crate) boost: Option<String>,
    /// The highest frequency of each frequency policy (`cpufreq/policy<N>/cpuinfo_max_freq`),
    /// by policy number: a turbo cut by policy, as `amd-pstate` does, changes it.
    pub(crate) policies: Vec<(u32, Option<String>)>,
}

/// The files of the kernel under a root: `/` live, a tree of files in a test. Paths from the
/// root.
const ONLINE: &str = "sys/devices/system/cpu/online";
/// The folder of the logical processors.
const CPU_FOLDER: &str = "sys/devices/system/cpu";
/// The turbo of the Intel driver: `1` when off.
const NO_TURBO: &str = "sys/devices/system/cpu/intel_pstate/no_turbo";
/// The turbo of the other drivers: `0` when off.
const BOOST: &str = "sys/devices/system/cpu/cpufreq/boost";
/// The folder of the frequency policies, `policy<N>` each.
const POLICY_FOLDER: &str = "sys/devices/system/cpu/cpufreq";
/// The list of the large cores of a hybrid processor.
const CORE_LIST: &str = "sys/devices/cpu_core/cpus";
/// The list of its small cores.
const ATOM_LIST: &str = "sys/devices/cpu_atom/cpus";
/// The folder of the memory nodes.
const NODE_FOLDER: &str = "sys/devices/system/node";

/// The list of the online processors under `root`.
pub(crate) fn online_under(root: &Path) -> Option<String> {
    read_file(&root.join(ONLINE))
}

/// The state of the turbo under `root`.
pub(crate) fn turbo_under(root: &Path) -> TurboState {
    let mut policies: Vec<(u32, Option<String>)> = std::fs::read_dir(root.join(POLICY_FOLDER))
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|entry| {
                    let number = entry
                        .file_name()
                        .to_str()?
                        .strip_prefix("policy")?
                        .parse::<u32>()
                        .ok()?;
                    Some((number, read_file(&entry.path().join("cpuinfo_max_freq"))))
                })
                .collect()
        })
        .unwrap_or_default();
    policies.sort_unstable_by_key(|(number, _)| *number);
    TurboState {
        no_turbo: read_file(&root.join(NO_TURBO)),
        boost: read_file(&root.join(BOOST)),
        policies,
    }
}

/// The files of the logical processor `id`, in the folder of the processors `cpus`.
fn read_cpu(cpus: &Path, id: u16) -> SysfsCpu {
    let base = cpus.join(format!("cpu{id}"));
    let mut caches = Vec::new();
    // The kernel numbers the caches of a processor from `index0`, without gaps: the reading
    // stops at the first that is missing.
    for index in 0..=u32::MAX {
        let cache = base.join("cache").join(format!("index{index}"));
        if !cache.exists() {
            break;
        }
        caches.push(SysfsCache {
            level: read_file(&cache.join("level")),
            kind: read_file(&cache.join("type")),
            size: read_file(&cache.join("size")),
            shared: read_file(&cache.join("shared_cpu_list")),
        });
    }
    let topology = base.join("topology");
    SysfsCpu {
        id,
        core_siblings: read_file(&topology.join("core_cpus_list"))
            .or_else(|| read_file(&topology.join("thread_siblings_list"))),
        core_id: read_file(&topology.join("core_id")),
        package_id: read_file(&topology.join("physical_package_id")),
        die_id: read_file(&topology.join("die_id")),
        cluster_id: read_file(&topology.join("cluster_id")),
        capacity: read_file(&base.join("cpu_capacity")),
        max_frequency: read_file(&base.join("cpufreq/cpuinfo_max_freq")),
        caches,
    }
}

/// The memory nodes in the folder `folder`, and their lists.
fn read_nodes(folder: &Path) -> Vec<(u16, String)> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut nodes = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(number) = name.to_str().and_then(|n| n.strip_prefix("node")) else {
            continue;
        };
        let (Ok(node), Some(list)) = (
            number.parse::<u16>(),
            read_file(&entry.path().join("cpulist")),
        ) else {
            continue;
        };
        nodes.push((node, list));
    }
    nodes.sort_unstable_by_key(|(node, _)| *node);
    nodes
}

/// The structure of the processors of the list `online` under `root`; `None` when the list
/// does not read.
pub(crate) fn sample_under(root: &Path, online: String) -> Option<SysfsSample> {
    let cpus = root.join(CPU_FOLDER);
    let mut ids = parse_list(&online)?;
    ids.sort_unstable();
    ids.dedup();
    let cpu_files = ids.into_iter().map(|id| read_cpu(&cpus, id)).collect();
    Some(SysfsSample {
        online,
        possible: read_file(&cpus.join("possible")),
        cpus: cpu_files,
        core_list: read_file(&root.join(CORE_LIST)),
        atom_list: read_file(&root.join(ATOM_LIST)),
        nodes: read_nodes(&root.join(NODE_FOLDER)),
    })
}

/// The files of the kernel a reading reads: the live ones, or those of a test.
pub(crate) trait KernelFiles {
    /// The list of the online processors.
    fn online(&self) -> Option<String>;
    /// The state of the turbo.
    fn turbo(&self) -> TurboState;
    /// The structure of the processors of the list `online`.
    fn sample(&self, online: String) -> Option<SysfsSample>;
    /// The units the process may use, and the quota of its control groups (`Err` when it
    /// is not known): one reading of the control groups serves both, with the groups `own` found
    /// before.
    fn bounds(
        &self,
        own: &mut OwnGroups,
    ) -> (Option<UnitSet>, Result<Option<CpuQuota>, QuotaUnread>);
}

/// Why the quota is not known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QuotaUnread {
    /// The control groups of the process do not read.
    Groups,
    /// No folder is proven to be the process's group.
    Unproven(GroupUnproven),
    /// The file of a limit of those groups is there and does not read, or the folder of one of
    /// them is not there.
    LimitFile {
        /// The tightest quota of the other files: it bounds the process, a tighter one may.
        read: Option<CpuQuota>,
    },
}

/// What the structure was read for: the online list, the turbo, and the ratio that tells
/// the levels apart (as its bits), so that a new ratio reads the structure again.
#[derive(Clone, Debug, PartialEq, Eq)]
struct StructureKey {
    /// `None` when the list does not read: no structure is known then.
    online: Option<String>,
    turbo: TurboState,
    same_level_ratio: u64,
}

/// What a topology is built from.
#[derive(Debug, PartialEq, Eq)]
struct Inputs {
    structure: StructureKey,
    mask: Option<UnitSet>,
    quota: Result<Option<CpuQuota>, QuotaUnread>,
    line_bytes: u32,
    page_bytes: u32,
}

/// What a reader keeps between two readings of the kernel: what the last topology was built
/// from, with the structure read for its online list and turbo.
#[derive(Debug, Default)]
pub(crate) struct KernelCache {
    last: Option<(Inputs, TopologyDescription)>,
    /// The control groups of the process found, so that their folders are walked once.
    own: OwnGroups,
}

/// Why Linux gives no list of its processors.
const NO_KERNEL_LIST: &str = "the kernel's list of online processors cannot be read: one level of every unit the process may use";
/// Why the mask is absent when the kernel lists no processor either.
const MASK_COUNTED: &str = "neither the mask of the main thread nor the cpuset of the control groups nor the online processors can be read: the standard library counts the units";
/// Why the mask is absent.
const MASK_UNREAD: &str = "neither the mask of the main thread nor the cpuset of the control groups can be read: every online unit counts as permitted";
/// Why the quota is absent.
const QUOTA_UNREAD: &str =
    "the control groups of the process cannot be read: the standard library counts the units";

/// What a reading reads every time: the online list, the turbo, the mask and the quota.
fn read_inputs(
    files: &dyn KernelFiles,
    own: &mut OwnGroups,
    line_bytes: u32,
    page_bytes: u32,
    same_level_ratio: f64,
) -> Inputs {
    let (mask, quota) = files.bounds(own);
    Inputs {
        structure: StructureKey {
            online: files.online(),
            turbo: files.turbo(),
            same_level_ratio: same_level_ratio.to_bits(),
        },
        mask,
        quota,
        line_bytes,
        page_bytes,
    }
}

/// The structure of the processors of the list `inputs` read; `None` when it does not read.
fn structure_of(files: &dyn KernelFiles, inputs: &Inputs) -> Option<TopologyDescription> {
    let sample = files.sample(inputs.structure.online.clone()?)?;
    let same_level_ratio = f64::from_bits(inputs.structure.same_level_ratio);
    describe(
        &sample,
        inputs.line_bytes,
        inputs.page_bytes,
        same_level_ratio,
    )
}

/// The machine whose processors the kernel does not list: one level of the units the process is
/// known to use. These are the units of its mask; without a mask, those the standard library
/// counts. That count may take a quota without a proof that it is the process's (`bounded`): it
/// then gives too few units, never too many nor none, and nothing else counts them here.
fn unlisted(inputs: &Inputs) -> TopologyDescription {
    let (line_bytes, page_bytes) = (inputs.line_bytes, inputs.page_bytes);
    let (description, mask_unread) = match &inputs.mask {
        Some(mask) => {
            let units: Vec<UnitDescription> = mask
                .iter()
                .map(|os_id| UnitDescription {
                    os_id,
                    level: 0,
                    core: u32::from(os_id),
                    memory_node: 0,
                })
                .collect();
            let count = t3dd_base::saturated_u16(units.len());
            let mut description =
                super::one_level_of(count, line_bytes, page_bytes, NO_KERNEL_LIST);
            description.units = units;
            (description, MASK_UNREAD)
        }
        None => (
            super::one_level(line_bytes, page_bytes, NO_KERNEL_LIST),
            MASK_COUNTED,
        ),
    };
    bounded(description, inputs, mask_unread)
}

/// The description of the structure `structure`, with the line, the page, the mask and the
/// quota of `inputs`; a mask not read is said absent for the reason `mask_unread`. The count of
/// the standard library bounds the units only when the groups of the process do not read: it
/// takes the quota of the folder that bears the name of the group, without a proof that the group
/// is the process's, and finds none without that name.
fn bounded(
    mut description: TopologyDescription,
    inputs: &Inputs,
    mask_unread: &'static str,
) -> TopologyDescription {
    description.line_bytes = inputs.line_bytes;
    description.page_bytes = inputs.page_bytes;
    match &inputs.mask {
        Some(mask) => description.allowed = Some(mask.clone()),
        None => description.absent.push(AbsentFact {
            fact: TopologyFact::AllowedMask,
            reason: mask_unread,
        }),
    }
    match inputs.quota {
        Ok(quota) => description.quota = quota,
        Err(QuotaUnread::Groups) => {
            description.units_bound = t3dd_base::processing_units_seen();
            description.absent.push(AbsentFact {
                fact: TopologyFact::Quota,
                reason: QUOTA_UNREAD,
            });
        }
        Err(QuotaUnread::Unproven(unproven)) => description.absent.push(AbsentFact {
            fact: TopologyFact::Quota,
            reason: unproven.reason(),
        }),
        Err(QuotaUnread::LimitFile { read }) => {
            description.quota = read;
            description.absent.push(AbsentFact {
                fact: TopologyFact::Quota,
                reason: LIMIT_UNREAD,
            });
        }
    }
    description
}

/// Reads the topology from `files` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, point 15): the online list, the turbo, the
/// mask and the quota every time; when they, the line and the page are those of the last
/// topology and the reader `kept` it, `Unchanged`, nothing rebuilt; the structure read again
/// only when the online list, the turbo or `same_level_ratio` changed.
pub(crate) fn read_with<K>(
    files: &dyn KernelFiles,
    cache: &mut KernelCache,
    line_bytes: u32,
    page_bytes: u32,
    same_level_ratio: f64,
    kept: Option<K>,
) -> super::SystemReading<K> {
    let inputs = read_inputs(
        files,
        &mut cache.own,
        line_bytes,
        page_bytes,
        same_level_ratio,
    );
    let kept = match kept {
        Some(kept) if cache.last.as_ref().is_some_and(|(seen, _)| *seen == inputs) => {
            return super::SystemReading::Unchanged(kept);
        }
        other => other,
    };
    let structure = match cache.last.take() {
        Some((seen, structure)) if seen.structure == inputs.structure => Some(structure),
        _ => structure_of(files, &inputs),
    };
    let Some(structure) = structure else {
        return super::SystemReading::Read {
            description: unlisted(&inputs),
            kept,
        };
    };
    let description = bounded(structure.clone(), &inputs, MASK_UNREAD);
    cache.last = Some((inputs, structure));
    super::SystemReading::Read { description, kept }
}

/// Reads the topology from `files` once, keeping nothing.
pub(crate) fn read_once(
    files: &dyn KernelFiles,
    line_bytes: u32,
    page_bytes: u32,
    same_level_ratio: f64,
) -> TopologyDescription {
    let inputs = read_inputs(
        files,
        &mut OwnGroups::default(),
        line_bytes,
        page_bytes,
        same_level_ratio,
    );
    structure_of(files, &inputs).map_or_else(
        || unlisted(&inputs),
        |structure| bounded(structure, &inputs, MASK_UNREAD),
    )
}

/// The reading of the live files of the kernel.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) mod live {
    use std::path::Path;

    use t3dd_alloc::own_groups::OwnGroups;
    use t3dd_alloc::system_reads::{process_groups, read_groups_file};

    use super::{
        GroupRoots, KernelFiles, QuotaUnread, SysfsSample, TurboState, allowed_units_of_status,
        cpuset_under, online_under, permitted_mask, quota_under, read_file, sample_under,
        turbo_under,
    };
    use crate::description::CpuQuota;
    use crate::units::UnitSet;

    /// The root of the live files: the root of the file system.
    const LIVE_ROOT: &str = "/";
    /// The control groups of the process.
    const PROCESS_CGROUPS: &str = "/proc/self/cgroup";
    /// The mounts the process sees.
    const PROCESS_MOUNTS: &str = "/proc/self/mountinfo";
    /// The status of the process, read for its main thread.
    const PROCESS_STATUS: &str = "/proc/self/status";
    /// Fixed (format): where the control groups are usually mounted: the unified hierarchy;
    /// the processor controller of version 1 under either of its two names, the first that
    /// exists read; the cpuset controller of version 1.
    const USUAL_ROOTS: GroupRoots<'static> = GroupRoots {
        unified: "/sys/fs/cgroup",
        processor: &["/sys/fs/cgroup/cpu,cpuacct", "/sys/fs/cgroup/cpu"],
        cpuset: "/sys/fs/cgroup/cpuset",
    };
    /// The profile of the platform (Linux).
    #[cfg(target_os = "linux")]
    const PLATFORM_PROFILE: &str = "/sys/firmware/acpi/platform_profile";
    /// The profiles the platform offers (Linux).
    #[cfg(target_os = "linux")]
    const PLATFORM_PROFILE_CHOICES: &str = "/sys/firmware/acpi/platform_profile_choices";

    /// The live files of the kernel.
    pub(crate) struct LiveKernel;

    impl KernelFiles for LiveKernel {
        fn online(&self) -> Option<String> {
            online_under(Path::new(LIVE_ROOT))
        }

        fn turbo(&self) -> TurboState {
            turbo_under(Path::new(LIVE_ROOT))
        }

        fn sample(&self, online: String) -> Option<SysfsSample> {
            sample_under(Path::new(LIVE_ROOT), online)
        }

        /// The mask of the main thread (the thread whose number is the process's, which no
        /// placement of the engine touches) crossed with the cpuset of the control groups,
        /// and the quota of those groups: `/proc/self/cgroup` and the mounts read once. The
        /// mask of the system call holds `CpuSet::MAX_CPU` processors; a machine with more
        /// refuses it, and the mask is read from the status of the process instead.
        fn bounds(
            &self,
            own: &mut OwnGroups,
        ) -> (Option<UnitSet>, Result<Option<CpuQuota>, QuotaUnread>) {
            let main_thread = rustix::thread::sched_getaffinity(Some(rustix::process::getpid()))
                .ok()
                .map(|mask| {
                    (0..rustix::thread::CpuSet::MAX_CPU)
                        .filter(|&unit| mask.is_set(unit))
                        .filter_map(|unit| u16::try_from(unit).ok())
                        .collect::<UnitSet>()
                })
                .or_else(|| {
                    read_file(Path::new(PROCESS_STATUS))
                        .and_then(|status| allowed_units_of_status(&status))
                });
            let Some(text) = read_groups_file(Path::new(PROCESS_CGROUPS)) else {
                return (main_thread, Err(QuotaUnread::Groups));
            };
            // The mounts read and parsed once, for the searches of a group's folder.
            own.take_mounts(read_file(Path::new(PROCESS_MOUNTS)).as_deref());
            let groups = process_groups(&text);
            let cpuset = cpuset_under(groups, own, USUAL_ROOTS);
            (
                permitted_mask(main_thread, cpuset),
                quota_under(groups, own, USUAL_ROOTS),
            )
        }
    }

    /// The profile of the platform and the profiles it offers, when the machine has one.
    #[cfg(target_os = "linux")]
    pub(crate) fn read_platform_profile() -> Option<(String, Option<String>)> {
        let profile = read_file(Path::new(PLATFORM_PROFILE))?;
        Some((profile, read_file(Path::new(PLATFORM_PROFILE_CHOICES))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::machine;
    use t3dd_alloc::system_reads::{group_folders, group_mounts, process_groups};

    #[test]
    fn the_status_of_the_process_gives_its_mask_past_a_thousand_processors() {
        let status = "Name:\tgame\nCpus_allowed:\tff\nCpus_allowed_list:\t0-1499,2000\nMems_allowed_list:\t0-3\n";
        let allowed = allowed_units_of_status(status);
        assert_eq!(
            allowed,
            Some((0..1500_u16).chain([2000]).collect::<UnitSet>())
        );
        assert_eq!(allowed_units_of_status("Name:\tgame\n"), None);
        assert_eq!(allowed_units_of_status("Cpus_allowed_list:\t3-1\n"), None);
    }

    /// The ratio of one level, the value of the tests (`fixture::values`).
    const SAME_LEVEL: f64 = crate::fixture::values::levels::SAME_LEVEL_RATIO;

    /// The description `sample` gives, with lines of 64 bytes and pages of 4 KiB; fails with
    /// `what` when it gives none.
    #[track_caller]
    fn described(sample: &SysfsSample, what: &str) -> TopologyDescription {
        let Some(description) = describe(sample, 64, 4096, SAME_LEVEL) else {
            panic!("{what}");
        };
        description
    }

    /// The sample the files under `tree` give, `online` the processors online.
    #[track_caller]
    fn sample_of(tree: &crate::fixture::Tree, online: String) -> SysfsSample {
        let Some(sample) = sample_under(tree.root(), online) else {
            panic!("the tree reads");
        };
        sample
    }

    /// Two domains of four units each, the first on the memory node 0, the second on 1.
    #[track_caller]
    fn assert_two_nodes_of_four(domains: &[DomainDescription]) {
        assert_eq!(domains.len(), 2);
        assert_eq!(domains[0].units, UnitSet::range(0, 4));
        assert_eq!(domains[1].units, UnitSet::range(4, 4));
        assert_eq!((domains[0].memory_node, domains[1].memory_node), (0, 1));
    }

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
            core_siblings: None,
            core_id: Some(format!("{core}\n")),
            package_id: Some("0\n".to_owned()),
            die_id: None,
            cluster_id: None,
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
        let description = described(&two_complexes(), "the sample is readable");
        let topology = machine(&description, "the sample is a machine");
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
        let bare = described(&bare, "the bare sample is readable");
        let bare = machine(&bare, "the bare sample is a machine");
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
            let description = described(sample, "the sample is readable");
            machine(&description, "the sample is a machine")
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

    /// A board of the RK3588 kind under a kernel since 5.19: four small cores in one cluster,
    /// two pairs of large cores in two more; the package 0 everywhere, the core numbered again
    /// from 0 in each cluster.
    fn clusters(siblings: bool) -> SysfsSample {
        let placement = [
            (0, 0),
            (0, 1),
            (0, 2),
            (0, 3),
            (1, 0),
            (1, 1),
            (2, 0),
            (2, 1),
        ];
        let cpus = placement
            .iter()
            .zip(0_u16..)
            .map(|(&(cluster, core), id)| {
                let capacity = if id < 4 { "414\n" } else { "1024\n" };
                let mut entry = cpu(id, core, Some(capacity), None, Vec::new());
                entry.cluster_id = Some(format!("{cluster}\n"));
                entry.core_siblings = siblings.then(|| format!("{id}\n"));
                entry
            })
            .collect();
        SysfsSample {
            online: "0-7\n".to_owned(),
            possible: Some("0-7\n".to_owned()),
            cpus,
            core_list: None,
            atom_list: None,
            nodes: vec![(0, "0-7\n".to_owned())],
        }
    }

    #[test]
    fn clusters_of_arm_keep_their_cores_apart() {
        for siblings in [true, false] {
            let description = described(&clusters(siblings), "the sample is readable");
            let topology = machine(&description, "the sample is a machine");
            let levels = topology.levels();
            assert_eq!(levels.len(), 2);
            // The four large cores first, each a core of its own, one thread each.
            assert_eq!(
                (levels[0].cores_permitted, levels[0].threads_per_core),
                (4, 1)
            );
            assert_eq!(
                (levels[1].cores_permitted, levels[1].threads_per_core),
                (4, 1)
            );
            assert!(topology.hardware_threads_told());
        }
        // Without the cluster nor the list of the core, the numbers would merge cpu4 and cpu6:
        // the list of the core alone keeps them apart.
        let mut only_siblings = clusters(true);
        for cpu in &mut only_siblings.cpus {
            cpu.cluster_id = None;
        }
        let description = described(&only_siblings, "the sample is readable");
        let topology = machine(&description, "the sample is a machine");
        assert_eq!(topology.levels()[0].cores_permitted, 4);
    }

    #[test]
    fn the_profile_of_the_platform_says_the_low_power_mode() {
        // `low-power` always says it.
        let with_low_power = Some("low-power quiet cool balanced performance\n");
        let without_low_power = Some("quiet balanced performance\n");
        for choices in [with_low_power, without_low_power, None] {
            assert!(low_power_of_profile("low-power\n", choices), "{choices:?}");
            assert!(!low_power_of_profile("balanced\n", choices), "{choices:?}");
            assert!(!low_power_of_profile("performance", choices), "{choices:?}");
        }
        // `quiet` and `cool` say it only where `low-power` is not offered: there they name a
        // noise or a heat the user chose.
        for saving in ["quiet\n", "cool"] {
            assert!(low_power_of_profile(saving, without_low_power), "{saving}");
            assert!(low_power_of_profile(saving, None), "{saving}");
            assert!(!low_power_of_profile(saving, with_low_power), "{saving}");
        }
    }

    /// The quota `quota_under` reads with the mounts of `mountinfo`, which bounds the process
    /// even when a tighter one may hold; the reason left out.
    fn quota_in(
        groups: ProcessGroups<'_>,
        mountinfo: &str,
        roots: GroupRoots<'_>,
    ) -> Option<CpuQuota> {
        let mut own = OwnGroups::default();
        own.take_mounts(Some(mountinfo));
        match quota_under(groups, &mut own, roots) {
            Ok(quota) | Err(QuotaUnread::LimitFile { read: quota }) => quota,
            Err(_) => None,
        }
    }

    /// The cpuset `cpuset_under` reads with the mounts of `mountinfo`.
    fn cpuset_in(
        groups: ProcessGroups<'_>,
        mountinfo: &str,
        roots: GroupRoots<'_>,
    ) -> Option<UnitSet> {
        let mut own = OwnGroups::default();
        own.take_mounts(Some(mountinfo));
        cpuset_under(groups, &mut own, roots)
    }

    /// The text of a path of a tree of a test.
    fn text_of(path: &Path) -> &str {
        path.to_str().unwrap_or_default()
    }

    #[test]
    fn the_cpuset_of_the_control_groups_bounds_the_mask() {
        let tree = crate::fixture::Tree::new("cpuset");
        // Version 2: the group of the game holds units 0 to 3, its parent 0 to 7.
        tree.write("unified/system.slice/cpuset.cpus.effective", "0-7\n");
        tree.write(
            "unified/system.slice/game.scope/cpuset.cpus.effective",
            "0-3\n",
        );
        tree.write("unified/system.slice/game.scope/cpu.max", "250000 100000\n");
        tree.write("unified/system.slice/cpu.max", "max 100000\n");
        tree.write("unified/system.slice/game.scope/cgroup.procs", &listed());
        let unified = tree.root().join("unified");
        let cpuset_mount = tree.root().join("cpuset");
        let first = tree.root().join("cpu,cpuacct");
        let second = tree.root().join("cpu");
        let processor = [text_of(&first), text_of(&second)];
        let roots = GroupRoots {
            unified: text_of(&unified),
            processor: &processor,
            cpuset: text_of(&cpuset_mount),
        };
        let v2 = process_groups("0::/system.slice/game.scope\n");
        let Some(cpuset) = cpuset_in(v2, "", roots) else {
            panic!("the cpuset of version 2 is read");
        };
        assert_eq!(cpuset, UnitSet::range(0, 4));
        let quota = quota_in(v2, "", roots);
        assert_eq!(quota.map(CpuQuota::whole_processors), Some(3));
        // Version 1: `cpuset.effective_cpus`, else `cpuset.cpus`; the tightest of the line.
        tree.write("cpuset/games/cpuset.cpus", "2-5\n");
        tree.write("cpuset/games/game/cpuset.effective_cpus", "4-9\n");
        tree.write("cpuset/games/game/cgroup.procs", &listed());
        let v1 = process_groups("5:cpuset:/games/game\n");
        assert_eq!(cpuset_in(v1, "", roots), Some(UnitSet::range(4, 2)));
        // The main thread's mask crossed with the cpuset; either alone; the mask when they
        // share nothing.
        let thread = UnitSet::range(0, 8);
        assert_eq!(
            permitted_mask(Some(thread.clone()), Some(UnitSet::range(2, 2))),
            Some(UnitSet::range(2, 2))
        );
        assert_eq!(
            permitted_mask(None, Some(UnitSet::range(2, 2))),
            Some(UnitSet::range(2, 2))
        );
        assert_eq!(
            permitted_mask(Some(thread.clone()), Some(UnitSet::range(20, 2))),
            Some(thread)
        );
        assert_eq!(permitted_mask(None, None), None);
        // An empty set (a cpuset of version 1 not set) says nothing: the process runs.
        assert_eq!(permitted_mask(None, Some(UnitSet::default())), None);
        // No group, nothing read.
        assert_eq!(cpuset_in(process_groups(""), "", roots), None);
        // Version 1 of the quota: the first mount that exists only.
        tree.write("cpu,cpuacct/games/cpu.cfs_quota_us", "50000\n");
        tree.write("cpu,cpuacct/games/cpu.cfs_period_us", "100000\n");
        tree.write("cpu,cpuacct/games/cgroup.procs", &listed());
        let v1 = process_groups("3:cpu,cpuacct:/games\n");
        let quota = quota_in(v1, "", roots);
        assert_eq!(quota.map(CpuQuota::whole_processors), Some(1));
    }

    /// A limit put on a group above the process's still holds when the folder of the process's
    /// own group is missing (a group just made, a view of the folders that lags): the walk
    /// starts where the mount the kernel lists names the group, and goes up.
    #[test]
    fn a_limit_above_a_missing_group_still_holds() {
        let tree = crate::fixture::Tree::new("missing_group");
        tree.write("unified/system.slice/cpu.max", "100000 100000\n");
        tree.write("unified/system.slice/cpuset.cpus.effective", "2-3\n");
        let unified = tree.root().join("unified");
        let roots = GroupRoots {
            unified: text_of(&unified),
            processor: &[],
            cpuset: text_of(tree.root()),
        };
        let groups = process_groups("0::/system.slice/gone.scope\n");
        let mounts = format!(
            "30 24 0:26 / {} rw - cgroup2 cgroup2 rw\n",
            text_of(&unified)
        );
        let quota = quota_in(groups, &mounts, roots);
        assert_eq!(quota.map(CpuQuota::whole_processors), Some(1));
        // The limit of the missing group itself is not known, and said so.
        let mut own = OwnGroups::default();
        own.take_mounts(Some(&mounts));
        assert_eq!(
            quota_under(groups, &mut own, roots),
            Err(QuotaUnread::LimitFile { read: quota })
        );
        assert_eq!(
            cpuset_in(groups, &mounts, roots),
            Some(UnitSet::range(2, 2))
        );
        // The same names guessed, no mount read: nothing proves they are the process's.
        assert_eq!(quota_in(groups, "", roots), None);
        assert_eq!(cpuset_in(groups, "", roots), None);
        // A group out of the root the process sees: no folder of the mount is above it.
        tree.write("unified/cpu.max", "100000 100000\n");
        let outside = process_groups("0::/../other\n");
        assert_eq!(quota_in(outside, &mounts, roots), None);
    }

    /// A container that reads the names of the host, its mounts unread, the process moved into a
    /// group below the root of the container: the group that lists the process is read, with
    /// the one above it; never the group that bears the name, whose limits are tighter. Not
    /// listed anywhere, no limit is read.
    #[test]
    fn only_the_limits_of_a_group_proven_its_own_are_read() {
        let tree = crate::fixture::Tree::new("proven_group");
        tree.write("unified/cpu.max", "400000 100000\n");
        tree.write("unified/cpuset.cpus.effective", "0-7\n");
        tree.write("unified/cgroup.procs", "1\n");
        tree.write("unified/docker/abc/cpu.max", "100000 100000\n");
        tree.write("unified/docker/abc/cpuset.cpus.effective", "0\n");
        tree.write("unified/docker/abc/cgroup.procs", "1\n");
        tree.write("unified/init.scope/cpu.max", "300000 100000\n");
        let unified = tree.root().join("unified");
        let roots = GroupRoots {
            unified: text_of(&unified),
            processor: &[],
            cpuset: text_of(tree.root()),
        };
        let groups = process_groups("0::/docker/abc\n");
        assert_eq!(quota_in(groups, "", roots), None);
        assert_eq!(cpuset_in(groups, "", roots), None);
        tree.write("unified/init.scope/cgroup.procs", &listed());
        let quota = quota_in(groups, "", roots);
        assert_eq!(quota.map(CpuQuota::whole_processors), Some(3));
        assert_eq!(cpuset_in(groups, "", roots), Some(UnitSet::range(0, 8)));
    }

    /// Checks a container that reads the names of the host's groups, its mounts unknown, its
    /// own group the root of the mount, whose files `list` writes to list the process: a group
    /// of the container named as a group of the host above the process's, with a tighter
    /// limit, is not read.
    #[track_caller]
    fn the_root_alone_is_read(name: &str, list: impl FnOnce(&crate::fixture::Tree)) {
        let tree = crate::fixture::Tree::new(name);
        tree.write("unified/cpu.max", "400000 100000\n");
        tree.write("unified/cpuset.cpus.effective", "0-7\n");
        list(&tree);
        // A group of the container that bears the name of the host's group above it.
        tree.write("unified/docker/cpu.max", "100000 100000\n");
        tree.write("unified/docker/cpuset.cpus.effective", "0\n");
        let unified = tree.root().join("unified");
        let roots = GroupRoots {
            unified: text_of(&unified),
            processor: &[],
            cpuset: text_of(tree.root()),
        };
        let groups = process_groups("0::/docker/abc\n");
        let quota = quota_in(groups, "", roots);
        assert_eq!(quota.map(CpuQuota::whole_processors), Some(4));
        assert_eq!(cpuset_in(groups, "", roots), Some(UnitSet::range(0, 8)));
    }

    /// The numbers a group lists: another, then this process's.
    fn listed() -> String {
        format!("1\n{}\n", std::process::id())
    }

    #[test]
    fn a_group_of_the_container_named_as_one_of_the_host_is_not_read() {
        the_root_alone_is_read("host_names", |tree| {
            tree.write("unified/cgroup.procs", &listed());
        });
    }

    /// The root of the container is a threaded group: the reading of its processes fails (here
    /// a folder stands in the place of the file), its threads are listed.
    #[test]
    fn a_container_whose_root_is_a_threaded_group_reads_its_own_limits() {
        the_root_alone_is_read("host_names_threaded", |tree| {
            tree.write("unified/cgroup.procs/unreadable", "");
            tree.write("unified/cgroup.threads", &listed());
        });
    }

    /// A container of the first hierarchy whose own group is the root of its mounts: its quota
    /// is read in the folder of the mount, the group of its memory; not in the folder the group
    /// pasted under the usual root names, a group of another (here a tighter quota).
    #[test]
    fn quota_and_memory_read_the_same_group() {
        let tree = crate::fixture::Tree::new("same_group");
        let cpu_mount = tree.root().join("cpu");
        let memory_mount = tree.root().join("memory");
        tree.write("cpu/cpu.cfs_quota_us", "200000\n");
        tree.write("cpu/cpu.cfs_period_us", "100000\n");
        tree.write("cpu/docker/abc/cpu.cfs_quota_us", "50000\n");
        tree.write("cpu/docker/abc/cpu.cfs_period_us", "100000\n");
        tree.write("memory/memory.stat", "inactive_file 0\n");
        let mountinfo = format!(
            "1052 1046 0:31 /docker/abc {memory} ro - cgroup cgroup rw,memory\n\
             1053 1046 0:32 /docker/abc {cpu} ro - cgroup cgroup rw,cpu,cpuacct\n",
            memory = text_of(&memory_mount),
            cpu = text_of(&cpu_mount),
        );
        let groups = process_groups("12:cpu,cpuacct:/docker/abc\n11:memory:/docker/abc\n");
        let processor = [text_of(&cpu_mount)];
        let roots = GroupRoots {
            unified: text_of(tree.root()),
            processor: &processor,
            cpuset: text_of(tree.root()),
        };
        let quota = quota_in(groups, &mountinfo, roots);
        assert_eq!(quota.map(CpuQuota::whole_processors), Some(2));
        // The memory finds the folder of its group by the same rule: the folder of the mount.
        let memory = group_folders(
            &group_mounts(&mountinfo),
            GroupHierarchy::Legacy(t3dd_alloc::system_reads::MEMORY_CONTROLLER),
            groups.memory.unwrap_or_default(),
            text_of(&memory_mount),
        );
        assert_eq!(
            memory.first().map(|found| &found.folder),
            Some(&memory_mount)
        );
    }

    /// The files of a kernel of a test: a fixed structure, a turbo and a mask that change,
    /// and a count of the structures read.
    struct TestKernel {
        turbo: core::cell::RefCell<TurboState>,
        mask: core::cell::RefCell<Option<UnitSet>>,
        samples: core::cell::Cell<u32>,
        online: Option<&'static str>,
        quota: Result<Option<CpuQuota>, QuotaUnread>,
    }

    impl TestKernel {
        /// A kernel that lists eight processors and gives the process the units of `mask`.
        fn listing(mask: Option<UnitSet>) -> Self {
            Self {
                turbo: core::cell::RefCell::new(TurboState::default()),
                mask: core::cell::RefCell::new(mask),
                samples: core::cell::Cell::new(0),
                online: Some("0-7\n"),
                quota: Ok(None),
            }
        }
    }

    impl KernelFiles for TestKernel {
        fn online(&self) -> Option<String> {
            self.online.map(str::to_owned)
        }

        fn turbo(&self) -> TurboState {
            self.turbo.borrow().clone()
        }

        fn sample(&self, _online: String) -> Option<SysfsSample> {
            self.samples.set(self.samples.get() + 1);
            Some(hybrid(true, true, false))
        }

        fn bounds(
            &self,
            _own: &mut OwnGroups,
        ) -> (Option<UnitSet>, Result<Option<CpuQuota>, QuotaUnread>) {
            (self.mask.borrow().clone(), self.quota)
        }
    }

    /// The file of a quota that is there and does not read (a folder stands in its place) is a
    /// quota not known, never none, under either version; the quota of the group above, read,
    /// still bounds the process.
    #[test]
    fn a_quota_file_that_does_not_read_is_not_an_absent_quota() {
        for (version, groups, file, above) in [
            ("v2", "0::/games/game\n", "cpu.max", "200000 100000\n"),
            (
                "v1",
                "3:cpu,cpuacct:/games/game\n",
                "cpu.cfs_quota_us",
                "200000\n",
            ),
        ] {
            let tree = crate::fixture::Tree::new(&format!("unread_quota_{version}"));
            let root = [text_of(tree.root())];
            let roots = GroupRoots {
                unified: root[0],
                processor: &root,
                cpuset: root[0],
            };
            let read = || quota_under(process_groups(groups), &mut OwnGroups::default(), roots);
            tree.write("games/game/cgroup.procs", &listed());
            assert_eq!(read(), Ok(None), "{version}");
            tree.write(&format!("games/game/{file}/unreadable"), "");
            let unread = Err(QuotaUnread::LimitFile { read: None });
            assert_eq!(read(), unread, "{version}");
            tree.write(&format!("games/{file}"), above);
            tree.write("games/cpu.cfs_period_us", "100000\n");
            let Err(QuotaUnread::LimitFile { read: Some(bound) }) = read() else {
                panic!("the quota above bounds, the one below is not known: {version}");
            };
            assert_eq!(bound.whole_processors(), 2, "{version}");
        }
    }

    /// A machine whose processors the kernel does not list holds the units of the mask, named as
    /// the system names them; without a mask, those the standard library counts, whatever is known
    /// of the quota: never one unit of a machine of many. It can always be built.
    #[test]
    fn processors_not_listed_are_those_of_the_mask_or_counted() {
        let counted = t3dd_base::processing_units_seen().unwrap_or(1);
        let quota = CpuQuota {
            runtime_us: 200_000,
            period_us: 100_000,
        };
        let unproven = QuotaUnread::Unproven(GroupUnproven::NotFound);
        let limit_file = QuotaUnread::LimitFile { read: Some(quota) };
        let mask = UnitSet::of([4, 6, 9]);
        for (mask, quota, units, bound, quota_said) in [
            (Some(mask.clone()), Ok(Some(quota)), 3, None, None),
            (
                Some(mask.clone()),
                Err(unproven),
                3,
                None,
                Some(GroupUnproven::NotFound.reason()),
            ),
            (
                Some(mask),
                Err(QuotaUnread::Groups),
                3,
                Some(counted),
                Some(QUOTA_UNREAD),
            ),
            (None, Ok(None), counted, None, None),
            (
                None,
                Err(unproven),
                counted,
                None,
                Some(GroupUnproven::NotFound.reason()),
            ),
            (None, Err(limit_file), counted, None, Some(LIMIT_UNREAD)),
            (
                None,
                Err(QuotaUnread::Groups),
                counted,
                Some(counted),
                Some(QUOTA_UNREAD),
            ),
        ] {
            let kernel = TestKernel {
                online: None,
                quota,
                ..TestKernel::listing(mask.clone())
            };
            let once = read_once(&kernel, 64, 4096, SAME_LEVEL);
            let mut cache = KernelCache::default();
            let super::super::SystemReading::Read { description, .. } =
                read_with::<()>(&kernel, &mut cache, 64, 4096, SAME_LEVEL, None)
            else {
                panic!("nothing kept: read");
            };
            assert_eq!(description, once);
            assert_eq!(once.units_bound, bound);
            let bounding = match quota {
                Ok(quota) | Err(QuotaUnread::LimitFile { read: quota }) => quota,
                Err(_) => None,
            };
            assert_eq!(once.quota, bounding);
            let machine = crate::fixture::machine(&once, "a machine not listed is a machine");
            assert_eq!(machine.permitted_units().len(), units, "{mask:?} {quota:?}");
            if let Some(mask) = &mask {
                assert_eq!(machine.permitted_units(), mask);
            }
            assert_eq!(machine.absent_reason(TopologyFact::Quota), quota_said);
            assert_eq!(
                machine.absent_reason(TopologyFact::AllowedMask).is_some(),
                mask.is_none()
            );
            assert!(machine.absent_reason(TopologyFact::Levels).is_some());
        }
    }

    /// A quota not known is an absent fact, with why. The count of the standard library, which
    /// reads the quota by the name of the group alone, bounds the units only when no group reads,
    /// whether the mask reads or not.
    #[test]
    fn a_quota_not_known_says_why() {
        let described_under = |mask: Option<UnitSet>, quota| {
            let inputs = Inputs {
                structure: StructureKey {
                    online: Some("0-7".to_owned()),
                    turbo: TurboState::default(),
                    same_level_ratio: 0,
                },
                mask,
                quota,
                line_bytes: 64,
                page_bytes: 4096,
            };
            let levels = vec![LevelDescription::cores("one", 8)];
            let described = bounded(
                TopologyDescription::of_levels(levels, 64, 4096),
                &inputs,
                MASK_UNREAD,
            );
            let quota =
                crate::description::absent_reason_in(&described.absent, TopologyFact::Quota);
            (quota, described.units_bound)
        };
        let described = |quota| {
            let read = described_under(Some(UnitSet::range(0, 8)), quota);
            assert_eq!(described_under(None, quota), read);
            read
        };
        assert_eq!(described(Ok(None)), (None, None));
        for unproven in [GroupUnproven::NoMount, GroupUnproven::NotFound] {
            assert_eq!(
                described(Err(QuotaUnread::Unproven(unproven))),
                (Some(unproven.reason()), None)
            );
        }
        assert_eq!(
            described(Err(QuotaUnread::Groups)),
            (Some(QUOTA_UNREAD), t3dd_base::processing_units_seen())
        );
    }

    #[test]
    fn a_rereading_rebuilds_only_what_changed() {
        use super::super::SystemReading;
        let kernel = TestKernel::listing(Some(UnitSet::range(0, 8)));
        let mut cache = KernelCache::default();
        let read = |cache: &mut KernelCache, kept: bool| {
            read_with(&kernel, cache, 64, 4096, SAME_LEVEL, kept.then_some(()))
        };
        assert!(matches!(
            read(&mut cache, false),
            SystemReading::Read { .. }
        ));
        assert_eq!(kernel.samples.get(), 1);
        // Nothing changed: nothing is read again, nothing rebuilt.
        assert!(matches!(
            read(&mut cache, true),
            SystemReading::Unchanged(())
        ));
        assert_eq!(kernel.samples.get(), 1);
        // A reader that kept no topology gets one, from the structure kept.
        assert!(matches!(
            read(&mut cache, false),
            SystemReading::Read { .. }
        ));
        assert_eq!(kernel.samples.get(), 1);
        // The mask changes: rebuilt, the structure kept.
        *kernel.mask.borrow_mut() = Some(UnitSet::range(0, 4));
        let SystemReading::Read {
            description: masked,
            kept: Some(()),
        } = read(&mut cache, true)
        else {
            panic!("a new mask rebuilds the topology");
        };
        assert_eq!(masked.allowed, Some(UnitSet::range(0, 4)));
        assert_eq!(kernel.samples.get(), 1);
        // The turbo goes off: the structure is read again.
        kernel.turbo.borrow_mut().no_turbo = Some("1\n".to_owned());
        assert!(matches!(read(&mut cache, true), SystemReading::Read { .. }));
        assert_eq!(kernel.samples.get(), 2);
        assert!(matches!(
            read(&mut cache, true),
            SystemReading::Unchanged(())
        ));
        kernel.turbo.borrow_mut().boost = Some("0\n".to_owned());
        assert!(matches!(read(&mut cache, true), SystemReading::Read { .. }));
        assert_eq!(kernel.samples.get(), 3);
    }

    /// Writes under `tree` the files of a socket of eight processors, one thread per core,
    /// one last cache of 32 MiB over all of them when `caches`, each with its highest
    /// frequency under its own frequency policy; `nodes` the list of each memory node.
    fn write_socket(tree: &crate::fixture::Tree, nodes: &[&str], caches: bool) {
        tree.write(ONLINE, "0-7\n");
        tree.write(&format!("{CPU_FOLDER}/possible"), "0-7\n");
        for id in 0..8 {
            let cpu = format!("{CPU_FOLDER}/cpu{id}");
            tree.write(
                &format!("{cpu}/topology/core_cpus_list"),
                &format!("{id}\n"),
            );
            tree.write(&format!("{cpu}/topology/core_id"), &format!("{id}\n"));
            tree.write(&format!("{cpu}/topology/physical_package_id"), "0\n");
            tree.write(&format!("{cpu}/cpufreq/cpuinfo_max_freq"), "3500000\n");
            let told = if caches { 4 } else { 0 };
            for (index, level, kind, size, shared) in [
                (0, "1", "Data", "48K", format!("{id}")),
                (1, "1", "Instruction", "32K", format!("{id}")),
                (2, "2", "Unified", "2048K", format!("{id}")),
                (3, "3", "Unified", "32768K", "0-7".to_owned()),
            ]
            .into_iter()
            .take(told)
            {
                let cache = format!("{cpu}/cache/index{index}");
                tree.write(&format!("{cache}/level"), &format!("{level}\n"));
                tree.write(&format!("{cache}/type"), &format!("{kind}\n"));
                tree.write(&format!("{cache}/size"), &format!("{size}\n"));
                tree.write(&format!("{cache}/shared_cpu_list"), &format!("{shared}\n"));
            }
            tree.write(
                &format!("{POLICY_FOLDER}/policy{id}/cpuinfo_max_freq"),
                "3500000\n",
            );
        }
        for (node, list) in nodes.iter().enumerate() {
            tree.write(
                &format!("{NODE_FOLDER}/node{node}/cpulist"),
                &format!("{list}\n"),
            );
        }
    }

    #[test]
    fn a_last_cache_over_two_memory_nodes_is_cut_by_node() {
        // A processor whose memory is split in two clusters: one last cache over the whole
        // socket, two memory nodes.
        let tree = crate::fixture::Tree::new("clusters");
        write_socket(&tree, &["0-3", "4-7"], true);
        let Some(online) = online_under(tree.root()) else {
            panic!("the online list reads");
        };
        let sample = sample_of(&tree, online);
        let description = described(&sample, "the tree is a machine");
        let domains = &description.domains;
        assert_two_nodes_of_four(domains);
        // Each part takes the cache in proportion to its units: half of 32 MiB.
        assert_eq!(domains[0].last_level_bytes, Some(16 * MIB));
        assert_eq!(domains[1].last_level_bytes, Some(16 * MIB));
        let topology = machine(&description, "the description is a machine");
        assert_eq!(topology.memory_nodes(), 2);
        // One node: one domain, the whole cache.
        let tree = crate::fixture::Tree::new("one_node");
        write_socket(&tree, &["0-7"], true);
        let sample = sample_of(&tree, "0-7".to_owned());
        let description = described(&sample, "the tree is a machine");
        assert_eq!(description.domains.len(), 1);
        assert_eq!(description.domains[0].last_level_bytes, Some(32 * MIB));
    }

    #[test]
    fn without_a_shared_cache_each_memory_node_is_a_domain() {
        // No cache told, two memory nodes: a domain of each node (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, point 6).
        let tree = crate::fixture::Tree::new("no_caches");
        write_socket(&tree, &["0-3", "4-7"], false);
        let sample = sample_of(&tree, "0-7".to_owned());
        let description = described(&sample, "the tree is a machine");
        assert!(
            description
                .absent
                .iter()
                .any(|absent| absent.fact == TopologyFact::CacheDomains)
        );
        let domains = &description.domains;
        assert_two_nodes_of_four(domains);
        assert_eq!(domains[0].last_level_bytes, None);
        assert_eq!(description.units[5].memory_node, 1);
        // No node either: no domain told, one domain of every unit is built.
        let tree = crate::fixture::Tree::new("nothing_told");
        write_socket(&tree, &[], false);
        let sample = sample_of(&tree, "0-7".to_owned());
        let description = described(&sample, "the tree is a machine");
        assert!(description.domains.is_empty());
        let topology = machine(&description, "the description is a machine");
        assert_eq!(topology.domains().len(), 1);
    }

    /// The files of a kernel under a tree of a test, with a mask and no quota, and a count
    /// of the structures read.
    struct TreeKernel<'a> {
        tree: &'a crate::fixture::Tree,
        samples: core::cell::Cell<u32>,
    }

    impl KernelFiles for TreeKernel<'_> {
        fn online(&self) -> Option<String> {
            online_under(self.tree.root())
        }

        fn turbo(&self) -> TurboState {
            turbo_under(self.tree.root())
        }

        fn sample(&self, online: String) -> Option<SysfsSample> {
            self.samples.set(self.samples.get() + 1);
            sample_under(self.tree.root(), online)
        }

        fn bounds(
            &self,
            _own: &mut OwnGroups,
        ) -> (Option<UnitSet>, Result<Option<CpuQuota>, QuotaUnread>) {
            (Some(UnitSet::range(0, 8)), Ok(None))
        }
    }

    #[test]
    fn the_highest_frequency_of_a_policy_rereads_the_structure() {
        use super::super::SystemReading;
        let tree = crate::fixture::Tree::new("policies");
        write_socket(&tree, &["0-7"], true);
        let kernel = TreeKernel {
            tree: &tree,
            samples: core::cell::Cell::new(0),
        };
        let turbo = turbo_under(tree.root());
        assert_eq!(turbo.policies.len(), 8);
        assert_eq!(turbo.policies[7], (7, Some("3500000\n".to_owned())));
        assert_eq!((turbo.no_turbo, turbo.boost), (None, None));
        let mut cache = KernelCache::default();
        assert!(matches!(
            read_with(&kernel, &mut cache, 64, 4096, SAME_LEVEL, None::<()>),
            SystemReading::Read { .. }
        ));
        assert!(matches!(
            read_with(&kernel, &mut cache, 64, 4096, SAME_LEVEL, Some(())),
            SystemReading::Unchanged(())
        ));
        assert_eq!(kernel.samples.get(), 1);
        // The turbo of policy 3 cut: its highest frequency falls, the structure is read again.
        tree.write(
            &format!("{POLICY_FOLDER}/policy3/cpuinfo_max_freq"),
            "2400000\n",
        );
        assert!(matches!(
            read_with(&kernel, &mut cache, 64, 4096, SAME_LEVEL, Some(())),
            SystemReading::Read { .. }
        ));
        assert_eq!(kernel.samples.get(), 2);
        // A new ratio of one level reads the structure again, to tell its levels anew.
        assert!(matches!(
            read_with(&kernel, &mut cache, 64, 4096, SAME_LEVEL / 2.0, Some(())),
            SystemReading::Read { .. }
        ));
        assert_eq!(kernel.samples.get(), 3);
        // A reading once keeps nothing and gives the same description.
        let SystemReading::Read {
            description: kept, ..
        } = read_with(
            &kernel,
            &mut KernelCache::default(),
            64,
            4096,
            SAME_LEVEL,
            None::<()>,
        )
        else {
            panic!("a fresh cache reads");
        };
        assert_eq!(read_once(&kernel, 64, 4096, SAME_LEVEL), kept);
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
        let Ok(quota) = quota_of_v2("250000 100000\n") else {
            panic!("a quota of version 2 is read");
        };
        assert_eq!(quota.map(CpuQuota::whole_processors), Some(3));
        assert_eq!(quota_of_v2("max 100000\n"), Ok(None));
        assert_eq!(quota_of_v1("-1\n", None), Ok(None));
        for text in ["", "x 100000", "0 100000", "250000", "250000 0"] {
            assert_eq!(quota_of_v2(text), Err(LIMIT_UNREAD), "{text}");
        }
        assert_eq!(quota_of_v1("50000\n", None), Err(LIMIT_UNREAD));
        let Ok(v1) = quota_of_v1("50000\n", Some("100000\n")) else {
            panic!("a quota of version 1 is read");
        };
        assert_eq!(v1.map(CpuQuota::whole_processors), Some(1));
        assert_eq!(tighter(quota, v1), v1);
        assert_eq!(tighter(None, quota), quota);
        let (levels, means) = levels_by_value(&[1024, 1014, 840, 400, 1024], SAME_LEVEL);
        assert_eq!(levels, [0, 0, 1, 2, 0]);
        assert_eq!(means.len(), 3);
    }

    /// `task.topology.same_level_ratio` decides which cores share a level: a lower ratio
    /// joins what the default parts.
    #[test]
    fn the_ratio_of_one_level_tells_the_levels_apart() {
        let values = [1024, 1014, 840, 400, 1024];
        assert_eq!(levels_by_value(&values, SAME_LEVEL).0, [0, 0, 1, 2, 0]);
        assert_eq!(levels_by_value(&values, 0.5).0, [0, 0, 0, 1, 0]);
    }
}
