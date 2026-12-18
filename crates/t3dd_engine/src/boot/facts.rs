//! The facts of the machine (docs/design/core.md §3.7 step 1, §6.3; reglages.md §3.6), read
//! once at the start: the memory, the topology of the cores, the energy, the four folders of
//! the user, the resolution of the clock, the host. Facts given (`--fact`,
//! `setting.facts_override`) replace what is read, and the topology the scheduler starts on is
//! then built from the levels given.

use t3dd_alloc::{DeviceClass, MachineMemoryFacts, memory_returns_to_system, pressure};
use t3dd_base::{HostKind, HostProfile, MonotonicClock, NameKey};
use t3dd_settings::fact_names::{
    ARCH, CLOCK_RESOLUTION_NS, CPU_ALLOWED_UNITS, CPU_AVAILABLE_TOTAL, CPU_CACHE_LINE_BYTES,
    CPU_LEVELS, CPU_OCCUPIED_UNITS, CPU_QUOTA, DEVICE_CLASS, HOST_CALLER_MAY_WAIT, HOST_KIND,
    HOST_PROFILE, MEMORY_ALLOWED_BYTES, MEMORY_PAGE_BYTES, MEMORY_PRESSURE,
    MEMORY_RETURNS_TO_SYSTEM, MEMORY_TOTAL_BYTES, OS, POWER_LOW_POWER_MODE, POWER_THERMAL_STATE,
    USER_CACHE_DIR, USER_CONFIG_DIR, USER_DATA_DIR, USER_RUNTIME_DIR,
};
use t3dd_settings::{CpuLevel, FactSet, FactValue};
use t3dd_topology::{
    CpuTopology, EnergyState, LevelDescription, ThermalLevel, TopologyDescription, TopologyFact,
};
use t3dd_user_folders::UserFolders;

// The names `t3dd_topology`, below the settings, gives the facts it reads and says absent,
// beside the names of their declarations: the energy of the machine is matched by them.
t3dd_base::named_below! {
    CPU_LEVELS => TopologyFact::Levels.name(),
    CPU_ALLOWED_UNITS => TopologyFact::AllowedMask.name(),
    CPU_QUOTA => TopologyFact::Quota.name(),
    POWER_LOW_POWER_MODE => TopologyFact::LowPowerMode.name(),
    POWER_THERMAL_STATE => TopologyFact::ThermalState.name(),
}

/// The resolution of the monotonic clock: the smaller of two steps of the clock seen one
/// after the other, each read from one change of its value to the next.
pub fn clock_resolution(clock: &MonotonicClock) -> u64 {
    let changed = |from: u64| loop {
        let now = clock.now().0;
        if now != from {
            break now;
        }
    };
    let first = changed(clock.now().0);
    let second = changed(first);
    let third = changed(second);
    (second - first).min(third - second)
}

/// The class of the device: no system gives a reading of it yet (the battery is read with the
/// modules of the host), so every host takes `desktop`, and the start says so in the journal.
pub const UNREAD_DEVICE_CLASS: DeviceClass = DeviceClass::Desktop;

/// Fixed (structure): the units other hosts of the machine occupy, as the facade knows them at
/// the start: none, until a host shares its machine with another.
const UNITS_OCCUPIED_AT_START: u32 = 0;

/// A count as a fact.
fn count(value: impl Into<u64>) -> FactValue {
    FactValue::Unsigned(value.into())
}

/// A folder as a fact: absent where the system gives none, or gives one that is not text.
fn folder(path: Option<&std::path::Path>) -> FactValue {
    path.and_then(std::path::Path::to_str)
        .map_or(FactValue::Absent, |text| FactValue::Text(Box::from(text)))
}

/// The levels of `topology` as the fact `cpu.levels`, each with the frame workers
/// `frame_workers` gives it by its rank in `CpuTopology::levels` (0 where it gives none).
fn levels_of(topology: &CpuTopology, frame_workers: &[u32]) -> FactValue {
    let levels: Vec<CpuLevel> = topology
        .levels()
        .iter()
        .enumerate()
        .filter_map(|(rank, level)| {
            Some(CpuLevel {
                name: NameKey::new(level.label.as_str()).ok()?,
                available: u32::from(level.units_permitted),
                max: u32::from(level.cores_max) * u32::from(level.threads_per_core),
                l1d_bytes: u64::from(level.l1d_bytes),
                l2_bytes: level.l2_bytes,
                cores_per_l2: u32::from(level.cores_per_l2),
                frame_workers: frame_workers.get(rank).copied().unwrap_or(0),
            })
        })
        .collect();
    FactValue::Levels(levels.into_boxed_slice())
}

/// The units the process may use on every level of `topology`.
fn available_total(topology: &CpuTopology) -> u64 {
    topology
        .levels()
        .iter()
        .map(|level| u64::from(level.units_permitted))
        .sum()
}

/// The facts `topology` gives: its levels, and the units the process may use on them. One
/// function for the start, a topology given, and every rereading.
pub fn topology_facts(facts: &mut FactSet, topology: &CpuTopology) {
    let units = count(available_total(topology));
    // The topology says no plan of workers: the facade fills them from the plan applied, once
    // the scheduler runs on it (`frame_worker_facts`, docs/design/core.md amendment 49 point 3).
    facts.set(CPU_LEVELS, levels_of(topology, &[]));
    facts.set(CPU_ALLOWED_UNITS, units.clone());
    facts.set(CPU_AVAILABLE_TOTAL, units);
}

/// The fact `cpu.levels` of `topology` with, for each level, the frame workers the scheduler
/// placed on it: `frame_units`, the unit the plan applied gives each frame worker that runs
/// (`SchedulerControl::frame_worker_units`), each counted on the level that holds it — a domain
/// over several levels splits its workers as their units do. A unit no level permits counts
/// nowhere. `given`, the levels the person gives without their frame workers: they stay the
/// fact, each given the frame workers of the level of `topology` of its name (none for a name
/// `topology` does not hold). Never supposed of a machine (DEC-148): counted from the plan
/// applied. Off the frame: it allocates.
pub fn frame_worker_facts(
    facts: &mut FactSet,
    topology: &CpuTopology,
    frame_units: &[u16],
    given: Option<&[CpuLevel]>,
) {
    let counts: Vec<u32> = topology
        .levels()
        .iter()
        .map(|level| {
            let units = topology.permitted_units_of_level(level.rank);
            t3dd_base::saturated_u32(
                frame_units
                    .iter()
                    .filter(|unit| units.contains(**unit))
                    .count(),
            )
        })
        .collect();
    let levels = match given {
        None => levels_of(topology, &counts),
        Some(given) => FactValue::Levels(
            given
                .iter()
                .map(|level| CpuLevel {
                    frame_workers: topology
                        .levels()
                        .iter()
                        .zip(&counts)
                        .filter(|(read, _)| read.label.as_str() == level.name.as_str())
                        .map(|(_, count)| *count)
                        .sum(),
                    ..*level
                })
                .collect(),
        ),
    };
    facts.set(CPU_LEVELS, levels);
}

/// What the person gives of `cpu.levels` (`--fact`, a file of facts), as the frame workers the
/// engine writes read it (docs/design/core.md amendment 118 point 2 (d)).
#[derive(Clone, Copy, Debug)]
pub enum LevelsGiven<'a> {
    /// No level given: the levels of the topology read.
    None,
    /// Levels given, none with `frame_workers` (0 read as absent): the engine fills them.
    Levels(&'a [CpuLevel]),
    /// Levels given, one at least with `frame_workers`: they win, the engine never writes them.
    WithFrameWorkers,
}

impl<'a> LevelsGiven<'a> {
    /// What `given`, the facts the person gives, holds of `cpu.levels`.
    pub fn of(given: &'a FactSet) -> Self {
        match given.get(CPU_LEVELS) {
            FactValue::Levels(levels) if levels.iter().any(|level| level.frame_workers > 0) => {
                Self::WithFrameWorkers
            }
            FactValue::Levels(levels) => Self::Levels(levels),
            _ => Self::None,
        }
    }

    /// The levels the frame workers are said on (`frame_worker_facts`): those given without
    /// their frame workers, else `None`, the levels of the topology read.
    pub const fn to_fill(self) -> Option<&'a [CpuLevel]> {
        match self {
            Self::Levels(levels) => Some(levels),
            Self::None | Self::WithFrameWorkers => None,
        }
    }
}

/// What the host is, as facts.
pub struct HostFacts {
    /// Its kind.
    pub kind: HostKind,
    /// Its profile of launch.
    pub profile: HostProfile,
    /// Whether its calling thread may wait (the provider of threads says it).
    pub caller_may_wait: bool,
}

/// The energy state as facts: each absent where the system does not give it.
pub fn energy_facts(facts: &mut FactSet, energy: &EnergyState) {
    facts.set(
        POWER_LOW_POWER_MODE,
        energy.low_power.map_or(FactValue::Absent, FactValue::Bool),
    );
    facts.set(
        POWER_THERMAL_STATE,
        energy.thermal.map_or(FactValue::Absent, |thermal| {
            FactValue::Text(Box::from(thermal.name()))
        }),
    );
}

/// Every fact read on the machine.
pub fn machine_facts(
    memory: &MachineMemoryFacts,
    topology: &CpuTopology,
    energy: &EnergyState,
    folders: &UserFolders,
    resolution_ns: u64,
    host: &HostFacts,
) -> FactSet {
    let mut facts = FactSet::new()
        .with(OS, FactValue::Text(Box::from(std::env::consts::OS)))
        .with(ARCH, FactValue::Text(Box::from(std::env::consts::ARCH)))
        .with(USER_CONFIG_DIR, folder(folders.config.as_deref()))
        .with(USER_DATA_DIR, folder(folders.data.as_deref()))
        .with(USER_CACHE_DIR, folder(folders.cache.as_deref()))
        .with(USER_RUNTIME_DIR, folder(folders.runtime.as_deref()))
        .with(
            CPU_QUOTA,
            topology.quota().map_or(FactValue::Absent, |quota| {
                FactValue::Float(quota.processors())
            }),
        )
        .with(CPU_OCCUPIED_UNITS, count(UNITS_OCCUPIED_AT_START))
        .with(
            CPU_CACHE_LINE_BYTES,
            memory.cache_line_bytes.map_or(FactValue::Absent, count),
        )
        .with(MEMORY_PAGE_BYTES, count(memory.page_bytes))
        .with(
            MEMORY_TOTAL_BYTES,
            memory.total_bytes.map_or(FactValue::Absent, count),
        )
        .with(MEMORY_ALLOWED_BYTES, count(memory.allowed_bytes))
        .with(
            MEMORY_PRESSURE,
            FactValue::Text(Box::from(pressure().as_str())),
        )
        .with(
            MEMORY_RETURNS_TO_SYSTEM,
            FactValue::Bool(memory_returns_to_system()),
        )
        .with(CLOCK_RESOLUTION_NS, count(resolution_ns))
        .with(HOST_KIND, FactValue::Text(Box::from(host.kind.as_str())))
        .with(
            HOST_PROFILE,
            FactValue::Text(Box::from(host.profile.as_str())),
        )
        .with(HOST_CALLER_MAY_WAIT, FactValue::Bool(host.caller_may_wait))
        .with(
            DEVICE_CLASS,
            FactValue::Text(Box::from(UNREAD_DEVICE_CLASS.as_str())),
        );
    topology_facts(&mut facts, topology);
    energy_facts(&mut facts, energy);
    facts
}

/// The topology the levels given describe, on the line and the page read: what the scheduler
/// starts on when `cpu.levels` is given rather than read. `None` when the fact is not given as
/// levels.
///
/// # Errors
///
/// Levels the topology refuses (none, more units available than its most), with the reason:
/// the start stops, never two sources that say otherwise.
pub fn given_topology(
    levels: &FactValue,
    line_bytes: u32,
    page_bytes: u32,
) -> Result<Option<CpuTopology>, String> {
    let FactValue::Levels(levels) = levels else {
        return Ok(None);
    };
    // A name names one level: the frame workers the engine writes on the levels given go to the
    // level of their name (`frame_worker_facts`).
    if let Some((rank, level)) = levels.iter().enumerate().find(|(rank, level)| {
        levels[..*rank]
            .iter()
            .any(|before| before.name == level.name)
    }) {
        return Err(format!(
            "the fact {CPU_LEVELS} given names two levels `{}` (level {rank}): give each level a name of its own",
            level.name.as_str()
        ));
    }
    let described: Vec<LevelDescription> = levels
        .iter()
        .map(|level| LevelDescription {
            cores: t3dd_base::saturated_u16_of_u32(level.available),
            cores_max: t3dd_base::saturated_u16_of_u32(level.max),
            cores_per_l2: t3dd_base::saturated_u16_of_u32(level.cores_per_l2),
            l1d_bytes: t3dd_base::saturated_u32_of(level.l1d_bytes),
            l2_bytes: level.l2_bytes,
            ..LevelDescription::cores(level.name.as_str(), u16::MAX)
        })
        .collect();
    CpuTopology::from_description(&TopologyDescription::of_levels(
        described, line_bytes, page_bytes,
    ))
    .map(Some)
    .map_err(|refused| format!("the fact {CPU_LEVELS} given is refused by the topology: {refused}"))
}

/// The low power mode and the thermal state the facts give, without allocating: each absent
/// where the facts do not say it.
pub fn power_of(facts: &FactSet) -> (Option<bool>, Option<ThermalLevel>) {
    let low_power = match facts.get(POWER_LOW_POWER_MODE) {
        FactValue::Bool(on) => Some(*on),
        _ => None,
    };
    let thermal = match facts.get(POWER_THERMAL_STATE) {
        FactValue::Text(name) => [
            ThermalLevel::Cool,
            ThermalLevel::Warm,
            ThermalLevel::Hot,
            ThermalLevel::Overheat,
        ]
        .into_iter()
        .find(|level| level.name() == &**name),
        _ => None,
    };
    (low_power, thermal)
}

/// The energy state the facts give: what `Scheduler::set_energy_state` takes, simulated facts
/// included; a fact absent keeps the reason the reading gave.
pub fn energy_of(facts: &FactSet, read: &EnergyState) -> EnergyState {
    let (low_power, thermal) = power_of(facts);
    EnergyState {
        low_power,
        thermal,
        absent: read
            .absent
            .iter()
            .filter(|absent| {
                let name = absent.fact.name();
                (name == POWER_LOW_POWER_MODE && low_power.is_none())
                    || (name == POWER_THERMAL_STATE && thermal.is_none())
            })
            .copied()
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use t3dd_settings::fact_names::CPU_LEVELS;
    use t3dd_settings::{FactSet, FactValue};
    use t3dd_topology::{
        CpuTopology, DomainDescription, LevelDescription, TopologyDescription, UnitSet, WorkerPlan,
    };

    /// Fixed (test): the cores of each of the two levels of the machine of the test.
    const CORES: u16 = 4;

    /// Fixed (test): the cache line and the page of the machine of the test, in bytes.
    const LINE_AND_PAGE: (u32, u32) = (64, 4_096);

    /// A machine of two levels of `CORES` cores, units `0..CORES` the fast one; each level in a
    /// cache domain of its own (domain 0 the fast one) when `split`, else one domain over both.
    fn two_levels(split: bool) -> CpuTopology {
        let mut description = TopologyDescription::of_levels(
            vec![
                LevelDescription::cores("performance", CORES),
                LevelDescription::cores("efficiency", CORES),
            ],
            LINE_AND_PAGE.0,
            LINE_AND_PAGE.1,
        );
        let domain = |units: UnitSet| DomainDescription {
            units,
            last_level_bytes: None,
            memory_node: 0,
        };
        if split {
            description.domains = vec![
                domain(UnitSet::range(0, CORES)),
                domain(UnitSet::range(CORES, CORES)),
            ];
        }
        CpuTopology::from_description(&description)
            .unwrap_or_else(|refused| panic!("the machine of the test: {refused}"))
    }

    /// A plan of frame workers in `domains`, over the units of the frame `frame_units`.
    fn plan(domains: &[u16], frame_units: UnitSet) -> WorkerPlan {
        WorkerPlan {
            frame: t3dd_base::saturated_u32(domains.len()),
            service: 1,
            blocking: 1,
            oversubscribed: false,
            units: u32::from(CORES) * 2,
            fast_units: u32::from(CORES),
            frame_domains: domains.to_vec(),
            service_domains: Vec::new(),
            frame_units,
            kept_free: UnitSet::default(),
        }
    }

    /// The frame workers of each level `cpu.levels` says in `facts`.
    fn said(facts: &FactSet) -> Vec<u32> {
        let FactValue::Levels(levels) = facts.get(CPU_LEVELS) else {
            panic!("cpu.levels is written");
        };
        levels.iter().map(|level| level.frame_workers).collect()
    }

    /// The frame workers of each level `cpu.levels` says, the `workers` frame workers of `plan`
    /// on their units, as `SchedulerControl::frame_worker_units` gives them.
    fn frame_workers(topology: &CpuTopology, plan: &WorkerPlan, workers: usize) -> Vec<u32> {
        let units: Vec<u16> = (0..workers)
            .filter_map(|rank| {
                t3dd_tasks::SchedulerControl::frame_worker_unit(topology, plan, rank)
            })
            .collect();
        assert_eq!(units.len(), workers, "every frame worker has a unit");
        let mut facts = FactSet::new();
        super::frame_worker_facts(&mut facts, topology, &units, None);
        said(&facts)
    }

    /// `cpu.levels` says, for each level, the frame workers the scheduler placed there: none
    /// before a plan, on one level, then on both; more workers than units of the frame, each
    /// counted; a domain over both levels splits its workers as their units do; a unit no level
    /// permits counts nowhere.
    #[test]
    fn cpu_levels_say_the_frame_workers_of_each_level() {
        let split = two_levels(true);
        let mut facts = FactSet::new();
        super::topology_facts(&mut facts, &split);
        assert_eq!(said(&facts), [0, 0], "the topology alone says none");
        let fast = UnitSet::range(0, CORES);
        let all = UnitSet::range(0, CORES * 2);
        assert_eq!(
            frame_workers(&split, &plan(&[0, 0, 0], fast.clone()), 3),
            [3, 0],
            "on one level"
        );
        // More workers than units of the frame (`task.frame_workers` written past them): the
        // ranks past them, which the placement leaves unpinned, are counted on the unit
        // `rank % count` of the units of the frame (a choice of the agent that drives the work,
        // 2026-12-18), so that no worker vanishes from the count.
        assert_eq!(
            frame_workers(&split, &plan(&[0, 0], fast), 6),
            [6, 0],
            "more workers than units of the frame, each counted"
        );
        assert_eq!(
            frame_workers(&split, &plan(&[0, 0, 1], all.clone()), 3),
            [2, 1],
            "on both"
        );
        // One domain over both levels, the units of the frame all the units allowed: the
        // workers past the fast cores are on the slow ones.
        let shared = two_levels(false);
        assert_eq!(
            frame_workers(&shared, &plan(&[0; 6], all), 6),
            [4, 2],
            "a domain over both levels splits its workers by their units"
        );
        let mut facts = FactSet::new();
        super::frame_worker_facts(&mut facts, &split, &[0, u16::MAX], None);
        assert_eq!(
            said(&facts),
            [1, 0],
            "a unit no level permits counts nowhere"
        );
    }

    /// Two levels given under one name are refused when the facts given are read: the frame
    /// workers the engine writes go to the level of their name.
    #[test]
    fn levels_given_under_one_name_are_refused() {
        let level = |name: &str| t3dd_settings::CpuLevel {
            name: t3dd_base::NameKey::new(name)
                .unwrap_or_else(|refused| panic!("a name of a level: {refused:?}")),
            available: u32::from(CORES),
            max: u32::from(CORES),
            l1d_bytes: 0,
            l2_bytes: 0,
            cores_per_l2: 0,
            frame_workers: 0,
        };
        let twice = FactValue::Levels(Box::new([level("fast"), level("fast")]));
        let Err(refused) = super::given_topology(&twice, LINE_AND_PAGE.0, LINE_AND_PAGE.1) else {
            panic!("two levels of one name are refused");
        };
        assert!(refused.contains("fast"), "the name is said: {refused}");
        let two = FactValue::Levels(Box::new([level("fast"), level("slow")]));
        assert!(
            super::given_topology(&two, LINE_AND_PAGE.0, LINE_AND_PAGE.1).is_ok(),
            "two names, two levels"
        );
    }
}
