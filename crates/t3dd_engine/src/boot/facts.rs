//! The facts of the machine (docs/design/core.md §3.7 step 1, §6.3; reglages.md §3.6), read
//! once at the start: the memory, the topology of the cores, the energy, the four folders of
//! the user, the resolution of the clock, the host. Facts given (`--fact`,
//! `setting.facts_override`) replace what is read, and the topology the scheduler starts on is
//! then built from the levels given.

use t3dd_alloc::{DeviceClass, MachineMemoryFacts, memory_returns_to_system, pressure};
use t3dd_base::{HostKind, HostProfile, MonotonicClock, NameKey};
use t3dd_settings::{CpuLevel, FactSet, FactValue};
use t3dd_topology::{
    CpuTopology, EnergyState, LevelDescription, ThermalLevel, TopologyDescription,
};

use super::folders::UserFolders;

/// The fact of the levels of cores.
pub const LEVELS: &str = "cpu.levels";
/// The fact of the low power mode.
pub const LOW_POWER: &str = "power.low_power_mode";
/// The fact of the thermal state.
pub const THERMAL: &str = "power.thermal_state";
/// The fact of the memory the process may use.
pub const ALLOWED: &str = "memory.allowed_bytes";
/// The fact of the pressure on the memory of the machine.
pub const PRESSURE: &str = "memory.pressure";
/// The fact of the class of the device.
pub const DEVICE_CLASS: &str = "device.class";
/// The fact of the folder of configuration of the user: the root `user` of the storage.
pub const USER_CONFIG: &str = "os.user_config_dir";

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

/// The levels of `topology` as the fact `cpu.levels`.
fn levels_of(topology: &CpuTopology) -> FactValue {
    let levels: Vec<CpuLevel> = topology
        .levels()
        .iter()
        .filter_map(|level| {
            Some(CpuLevel {
                name: NameKey::new(level.label.as_str()).ok()?,
                available: u32::from(level.units_permitted),
                max: u32::from(level.cores_max) * u32::from(level.threads_per_core),
                l1d_bytes: u64::from(level.l1d_bytes),
                l2_bytes: level.l2_bytes,
                cores_per_l2: u32::from(level.cores_per_l2),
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
    facts.set(LEVELS, levels_of(topology));
    facts.set("cpu.allowed_units", units.clone());
    facts.set("cpu.available_total", units);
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
        LOW_POWER,
        energy.low_power.map_or(FactValue::Absent, FactValue::Bool),
    );
    facts.set(
        THERMAL,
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
        .with("os", FactValue::Text(Box::from(std::env::consts::OS)))
        .with("arch", FactValue::Text(Box::from(std::env::consts::ARCH)))
        .with(USER_CONFIG, folder(folders.config.as_deref()))
        .with("os.user_data_dir", folder(folders.data.as_deref()))
        .with("os.user_cache_dir", folder(folders.cache.as_deref()))
        .with("os.user_runtime_dir", folder(folders.runtime.as_deref()))
        .with(
            "cpu.quota",
            topology.quota().map_or(FactValue::Absent, |quota| {
                FactValue::Float(quota.processors())
            }),
        )
        .with("cpu.occupied_units", count(UNITS_OCCUPIED_AT_START))
        .with(
            "cpu.cache_line_bytes",
            memory.cache_line_bytes.map_or(FactValue::Absent, count),
        )
        .with("memory.page_bytes", count(memory.page_bytes))
        .with(
            "memory.total_bytes",
            memory.total_bytes.map_or(FactValue::Absent, count),
        )
        .with(ALLOWED, count(memory.allowed_bytes))
        .with(PRESSURE, FactValue::Text(Box::from(pressure().as_str())))
        .with(
            "memory.returns_to_system",
            FactValue::Bool(memory_returns_to_system()),
        )
        .with("clock.resolution_ns", count(resolution_ns))
        .with("host.kind", FactValue::Text(Box::from(host.kind.as_str())))
        .with(
            "host.profile",
            FactValue::Text(Box::from(host.profile.as_str())),
        )
        .with(
            "host.caller_may_wait",
            FactValue::Bool(host.caller_may_wait),
        )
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
    let described: Vec<LevelDescription> = levels
        .iter()
        .map(|level| LevelDescription {
            cores: u16::try_from(level.available).unwrap_or(u16::MAX),
            cores_max: u16::try_from(level.max).unwrap_or(u16::MAX),
            cores_per_l2: u16::try_from(level.cores_per_l2).unwrap_or(u16::MAX),
            l1d_bytes: u32::try_from(level.l1d_bytes).unwrap_or(u32::MAX),
            l2_bytes: level.l2_bytes,
            ..LevelDescription::cores(level.name.as_str(), u16::MAX)
        })
        .collect();
    CpuTopology::from_description(&TopologyDescription::of_levels(
        described, line_bytes, page_bytes,
    ))
    .map(Some)
    .map_err(|refused| format!("the fact {LEVELS} given is refused by the topology: {refused}"))
}

/// The low power mode and the thermal state the facts give, without allocating: each absent
/// where the facts do not say it.
pub fn power_of(facts: &FactSet) -> (Option<bool>, Option<ThermalLevel>) {
    let low_power = match facts.get(LOW_POWER) {
        FactValue::Bool(on) => Some(*on),
        _ => None,
    };
    let thermal = match facts.get(THERMAL) {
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
                (name == LOW_POWER && low_power.is_none()) || (name == THERMAL && thermal.is_none())
            })
            .copied()
            .collect(),
    }
}
