//! The facts of the machine (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/006-core-demarrage-allumage-entretien-arr.md §3.7 step 1, §6.3; docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md §3.6), read
//! once at the start: the memory, the topology of the cores, the energy, the four folders of
//! the user, the resolution of the clock, the host. Facts given (`--fact`,
//! `setting.facts_override`) replace what is read, and the topology the scheduler starts on is
//! then built from the levels given.

use t3dd_alloc::{DeviceClass, MachineMemoryFacts, memory_returns_to_system, pressure_parts};
use t3dd_base::{HostKind, HostProfile, MonotonicClock, NameKey};
use t3dd_settings::fact_names::{
    ARCH, CLOCK_RESOLUTION_NS, CPU_ALLOWED_UNITS, CPU_AVAILABLE_TOTAL, CPU_CACHE_LINE_BYTES,
    CPU_LEVELS, CPU_OCCUPIED_UNITS, CPU_QUOTA, DEVICE_CLASS, HOST_CALLER_MAY_WAIT, HOST_KIND,
    HOST_PROFILE, MEMORY_ALLOWED_BYTES, MEMORY_PAGE_BYTES, MEMORY_PRESSURE,
    MEMORY_RETURNS_TO_SYSTEM, MEMORY_TOTAL_BYTES, OS, POWER_LOW_POWER_MODE, POWER_THERMAL_STATE,
    USER_CACHE_DIR, USER_CONFIG_DIR, USER_DATA_DIR, USER_RUNTIME_DIR,
};
use t3dd_settings::{CpuLevel, FactSet, FactValue};
use t3dd_topology::{AbsentFact, CpuQuota, CpuTopology, EnergyState, ThermalLevel, TopologyFact};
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
    // A system that does not tell threads from cores says neither: 0, not said.
    let told = |count: u32| {
        if topology.hardware_threads_told() {
            count
        } else {
            0
        }
    };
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
                threads_per_core: told(u32::from(level.threads_per_core)),
                available_cores: told(u32::from(level.cores_permitted)),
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

/// The facts `topology`, read on the machine, gives: those of its levels, and the quota of the
/// process. One function for the start and every rereading: a container whose quota changed has the
/// workers of the new one.
pub fn read_topology_facts(facts: &mut FactSet, topology: &CpuTopology) {
    quota_topology_facts(facts, topology, topology.quota());
}

/// The facts the levels of `topology` give, and `cpu.quota` for `quota`, the quota read on the
/// machine: a share of the units of `topology`. Levels given say nothing of the quota: the
/// processors the process is given stay those read, their share is of the units given.
pub fn quota_topology_facts(facts: &mut FactSet, topology: &CpuTopology, quota: Option<CpuQuota>) {
    topology_facts(facts, topology);
    facts.set(
        CPU_QUOTA,
        quota.map_or(FactValue::Absent, |quota| {
            // A share of the units available, as the rules read it, never a count of processors.
            let units = t3dd_base::noise::real(available_total(topology));
            FactValue::Float(quota.processors() / units)
        }),
    );
}

/// The facts the levels of `topology` give: the levels, and the units the process may use on them.
/// They say nothing of the quota, a share of these units (`quota_topology_facts`).
pub fn topology_facts(facts: &mut FactSet, topology: &CpuTopology) {
    let units = count(available_total(topology));
    // The topology says no plan of workers: the facade fills them from the plan applied, once
    // the scheduler runs on it (`frame_worker_facts`, docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md amendment 49 point 3).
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
/// engine writes read it (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md amendment 118 point 2 (d)).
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
            FactValue::Text(Box::from(pressure_parts().0.as_str())),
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
    read_topology_facts(&mut facts, topology);
    energy_facts(&mut facts, energy);
    facts
}

/// The topology the levels given describe, on the line and the page of `read`, the topology read:
/// what the scheduler starts on when `cpu.levels` is given rather than read. `None` when the fact
/// is not given as levels. It keeps why `read` does not know the quota: the levels given say
/// nothing of it, and a rereading that does not know it for the same cause says it no more.
///
/// # Errors
///
/// Levels the topology refuses (none, more units available than its most), with the reason:
/// the start stops, never two sources that say otherwise.
pub fn given_topology(
    levels: &FactValue,
    read: &CpuTopology,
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
    if let Some(level) = levels.iter().find(|level| level.available > level.max) {
        return Err(format!(
            "the fact {CPU_LEVELS} given says {} units available of the {} of the level `{}`",
            level.available,
            level.max,
            level.name.as_str()
        ));
    }
    let Some(mut given) =
        t3dd_tasks::machine_of_levels(levels, read.line_bytes(), read.page_bytes())
    else {
        return Err(format!(
            "the fact {CPU_LEVELS} given has more units than a machine numbers"
        ));
    };
    let quota = TopologyFact::Quota;
    given
        .absent
        .extend(read.absent_reason(quota).map(|reason| AbsentFact {
            fact: quota,
            reason,
        }));
    CpuTopology::from_description(&given)
        .map(Some)
        .map_err(|refused| {
            format!("the fact {CPU_LEVELS} given is refused by the topology: {refused}")
        })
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
        CpuTopology, DomainDescription, LevelDescription, TopologyDescription, UnitSet,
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

    /// The frame workers of each level `cpu.levels` says in `facts`.
    fn said(facts: &FactSet) -> Vec<u32> {
        let FactValue::Levels(levels) = facts.get(CPU_LEVELS) else {
            panic!("cpu.levels is written");
        };
        levels.iter().map(|level| level.frame_workers).collect()
    }

    /// The frame workers of each level `cpu.levels` says, the frame workers on the units
    /// `units`, as `SchedulerControl::frame_worker_units` gives them (one per worker).
    fn frame_workers(topology: &CpuTopology, units: &[u16]) -> Vec<u32> {
        let mut facts = FactSet::new();
        super::frame_worker_facts(&mut facts, topology, units, None);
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
        assert_eq!(frame_workers(&split, &[0, 1, 2]), [3, 0], "on one level");
        assert_eq!(frame_workers(&split, &[0, 1, CORES]), [2, 1], "on both");
        // More workers than units of the frame (`task.frame_workers` written past them): the
        // ranks past them, which the placement leaves unpinned, are counted on the unit
        // `rank % count` of the units of the frame (a choice of the agent that drives the work,
        // 2026-12-18), so that no worker vanishes from the count: six workers on the four fast
        // units, the last two on the first two units again.
        assert_eq!(
            frame_workers(&split, &[0, 1, 2, 3, 0, 1]),
            [6, 0],
            "more workers than units of the frame, each counted"
        );
        // One domain over both levels, the units of the frame all the units allowed: the
        // workers past the fast cores are on the slow ones.
        let shared = two_levels(false);
        let six: Vec<u16> = (0..6).collect();
        assert_eq!(
            frame_workers(&shared, &six),
            [4, 2],
            "a domain over both levels splits its workers by their units"
        );
        assert_eq!(
            frame_workers(&split, &[0, u16::MAX]),
            [1, 0],
            "a unit no level permits counts nowhere"
        );
    }

    /// A machine whose cores have two threads, some closed to the process: the levels its facts
    /// say, given back, describe the same cores and units. Fault seen failing: each unit given
    /// back was a core of its own.
    #[test]
    fn levels_said_and_given_back_keep_their_cores() {
        let mut description = TopologyDescription::of_levels(
            vec![
                LevelDescription::cores("fast", CORES).with_threads(2),
                LevelDescription::cores("slow", CORES),
            ],
            LINE_AND_PAGE.0,
            LINE_AND_PAGE.1,
        );
        // One thread of each of the three first cores, then the whole of the fourth; two slow
        // cores of the four.
        description.allowed = Some([0, 2, 4, 6, 7, 8, 9].into_iter().collect());
        let read = CpuTopology::from_description(&description)
            .unwrap_or_else(|refused| panic!("the machine of the test: {refused}"));
        let mut facts = FactSet::new();
        super::topology_facts(&mut facts, &read);
        let given = super::given_topology(facts.get(CPU_LEVELS), &read);
        let Ok(Some(given)) = given else {
            panic!("the levels said are taken back: {given:?}");
        };
        let counted = |topology: &CpuTopology| -> Vec<(u16, u16, u8)> {
            topology
                .levels()
                .iter()
                .map(|level| {
                    (
                        level.cores_permitted,
                        level.units_permitted,
                        level.threads_per_core,
                    )
                })
                .collect()
        };
        assert_eq!(counted(&read), [(4, 5, 2), (2, 2, 1)]);
        assert_eq!(counted(&given), counted(&read));
    }

    /// Two levels given under one name are refused when the facts given are read: the frame
    /// workers the engine writes go to the level of their name.
    #[test]
    fn levels_given_under_one_name_are_refused() {
        let level = |name: &str| given_level(name, u32::from(CORES), u32::from(CORES));
        let twice = FactValue::Levels(Box::new([level("fast"), level("fast")]));
        let read = two_levels(false);
        let Err(refused) = super::given_topology(&twice, &read) else {
            panic!("two levels of one name are refused");
        };
        assert!(refused.contains("fast"), "the name is said: {refused}");
        let two = FactValue::Levels(Box::new([level("fast"), level("slow")]));
        assert!(
            super::given_topology(&two, &read).is_ok(),
            "two names, two levels"
        );
    }
    /// A level given by hand: `available` units of its `max`, the rest not said.
    fn given_level(name: &str, available: u32, max: u32) -> t3dd_settings::CpuLevel {
        t3dd_settings::CpuLevel {
            name: t3dd_base::NameKey::new(name)
                .unwrap_or_else(|refused| panic!("a name of a level: {refused:?}")),
            available,
            max,
            l1d_bytes: 0,
            l2_bytes: 0,
            cores_per_l2: 0,
            threads_per_core: 0,
            available_cores: 0,
            frame_workers: 0,
        }
    }

    /// Why the levels `levels` given over the machine of the test are refused.
    fn refusal_of(levels: &[t3dd_settings::CpuLevel]) -> String {
        match super::given_topology(&FactValue::Levels(Box::from(levels)), &two_levels(false)) {
            Err(refused) => refused,
            Ok(taken) => panic!("the levels given are refused, not taken: {taken:?}"),
        }
    }

    /// A level given with more units available than it has is refused, the level and its two
    /// counts said: never cut to its most in silence.
    #[test]
    fn a_level_given_with_more_units_available_than_its_most_is_refused() {
        let cores = u32::from(CORES);
        let refused = refusal_of(&[
            given_level("fast", cores, cores),
            given_level("slow", cores + 1, cores),
        ]);
        assert!(
            refused.contains("5 units available of the 4 of the level `slow`"),
            "{refused}"
        );
    }

    /// Levels given with more units than a machine numbers (a unit is a `u16`) are refused: they
    /// are never taken for a fact not given.
    #[test]
    fn levels_given_past_the_units_a_machine_numbers_are_refused() {
        let half = u32::from(u16::MAX).div_ceil(2);
        let refused = refusal_of(&[
            given_level("fast", half, half),
            given_level("slow", half + 1, half + 1),
        ]);
        assert!(
            refused.contains("more units than a machine numbers"),
            "{refused}"
        );
    }
}
