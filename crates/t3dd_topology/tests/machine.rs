//! The reading of the machine the tests run on (docs/design/ordonnanceur.md §3.3): every
//! unit the standard library counts is in the topology; under macOS, each level is what the
//! kernel keys of the level say, read here by the system's own tool, and the rule gives its
//! numbers from them; the energy state is read where the system gives it, and absent with
//! its reason elsewhere; the facts a description leaves absent stay with the topology.

use std::process::Command;

use t3dd_topology::{
    AbsentFact, CpuTopology, LevelDescription, TopologyDescription, TopologyFact, TopologyReader,
    TopologySource, WorkerRules, plan_workers, read_energy_state, read_topology,
};

/// A line and a page as the memory of the engine would give them; the rule reads neither.
const LINE: u32 = 128;
const PAGE: u32 = 16_384;

/// The ratio of one level the design declares (`task.topology.same_level_ratio`).
const SAME_LEVEL: f64 = 0.9;

/// The values of the rule the design declares (`task.rule.*`).
const RULES: WorkerRules = WorkerRules {
    frame_min_share: 0.5,
    service_min_share: 1.0 / 16.0,
    fast_level_min_capacity: 0.6,
    blocking_share: 0.5,
    count_hardware_threads: false,
};

/// The topology of this machine.
fn this_machine() -> CpuTopology {
    match read_topology(LINE, PAGE, SAME_LEVEL) {
        Ok(topology) => topology,
        Err(error) => panic!("{error}"),
    }
}

#[test]
fn the_machine_is_read_with_every_unit_the_process_may_use() {
    let topology = this_machine();
    assert_eq!(topology.source(), TopologySource::Read);
    assert_eq!((topology.line_bytes(), topology.page_bytes()), (LINE, PAGE));
    assert!(!topology.levels().is_empty());
    let counted = std::thread::available_parallelism().map_or(1, |units| units.get());
    let permitted = usize::try_from(topology.permitted_units().len()).unwrap_or(0);
    assert!(
        permitted >= counted,
        "{permitted} units for {counted} counted"
    );
    if let Some(bound) = topology.units_bound() {
        let bound = usize::try_from(bound).unwrap_or(usize::MAX);
        assert!(bound >= counted, "a bound of {bound} for {counted} counted");
    }
    let plan = plan_workers(&topology, 0, &RULES);
    assert!(plan.frame >= 1 && plan.service >= 1);
    assert!(topology.units_max() >= topology.permitted_units().len());
}

/// A kernel key read by the system's own tool.
fn key(name: &str) -> Option<String> {
    let output = Command::new("sysctl").arg("-n").arg(name).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// An integer kernel key read by the system's own tool.
fn number(name: &str) -> Option<u64> {
    key(name)?.parse().ok()
}

#[test]
fn the_levels_of_macos_are_those_of_the_kernel_keys() {
    if !cfg!(target_os = "macos") {
        return;
    }
    let topology = this_machine();
    let Some(count) = number("hw.nperflevels") else {
        // A Mac without levels (an Intel processor, a virtual machine): one level, said.
        assert!(topology.absent_reason(TopologyFact::Levels).is_some());
        return;
    };
    let levels = topology.levels();
    assert_eq!(u64::try_from(levels.len()).ok(), Some(count));
    for (rank, level) in levels.iter().enumerate() {
        let at = |field: &str| number(&format!("hw.perflevel{rank}.{field}"));
        assert_eq!(
            at("physicalcpu"),
            Some(u64::from(level.cores_permitted)),
            "level {rank}"
        );
        assert_eq!(
            at("physicalcpu_max"),
            Some(u64::from(level.cores_max)),
            "level {rank}"
        );
        assert_eq!(at("l2cachesize"), Some(level.l2_bytes), "level {rank}");
        assert_eq!(
            at("l1dcachesize"),
            Some(u64::from(level.l1d_bytes)),
            "level {rank}"
        );
        // The key counts logical processors per cache; the level, cores.
        assert_eq!(
            at("cpusperl2"),
            Some(u64::from(level.cores_per_l2) * u64::from(level.threads_per_core)),
            "level {rank}"
        );
        let name = key(&format!("hw.perflevel{rank}.name")).unwrap_or_default();
        assert_eq!(
            level.label.as_str(),
            name.to_ascii_lowercase(),
            "level {rank}"
        );
        assert_eq!(level.capacity, None);
    }
    // One domain for each group of cores sharing a cache of the second level.
    let domains: u64 = levels
        .iter()
        .map(|level| {
            u64::from(level.cores_permitted).div_ceil(u64::from(level.cores_per_l2.max(1)))
        })
        .sum();
    assert_eq!(u64::try_from(topology.domains().len()).ok(), Some(domains));
    assert_eq!(topology.memory_nodes(), 1);
    assert!(
        topology
            .absent_reason(TopologyFact::LevelCapacity)
            .is_some()
    );
    // The rule on the levels read: every fast core to the frame, the rest to the service.
    let plan = plan_workers(&topology, 0, &RULES);
    let units: u32 = levels
        .iter()
        .map(|level| u32::from(level.cores_permitted))
        .sum();
    assert_eq!(plan.frame + plan.service, units.max(2));
    if levels.len() > 1 {
        let service_floor = units.div_ceil(16).max(1);
        let expected = u32::from(levels[0].cores_permitted)
            .max(units.div_ceil(2))
            .min(units - service_floor);
        assert_eq!(plan.frame, expected);
    }
}

#[test]
fn a_rereading_of_the_same_machine_rebuilds_nothing() {
    let mut reader = TopologyReader::new();
    match reader.read(LINE, PAGE, SAME_LEVEL) {
        Ok(read) => assert!(read.changed),
        Err(error) => panic!("{error}"),
    }
    let Ok(again) = reader.read(LINE, PAGE, SAME_LEVEL) else {
        panic!("the machine reads again");
    };
    // The same machine: the topology kept, not changed.
    assert!(!again.changed);
    // Another line and page are another topology.
    let Ok(other) = reader.read(LINE / 2, PAGE, SAME_LEVEL) else {
        panic!("the machine reads again");
    };
    assert!(other.changed);
    assert_eq!(other.topology.line_bytes(), LINE / 2);
    assert!(reader.topology().is_some());
}

#[test]
fn the_energy_state_is_read_or_said_absent() {
    let state = read_energy_state();
    if cfg!(target_vendor = "apple") {
        assert!(state.low_power.is_some() && state.thermal.is_some());
        assert!(state.absent.is_empty());
    } else if cfg!(target_os = "linux") {
        // Read where the machine has a platform profile, said absent with its reason
        // elsewhere.
        assert_eq!(
            state.low_power.is_none(),
            state.absent_reason(TopologyFact::LowPowerMode).is_some()
        );
    } else {
        assert!(state.low_power.is_none());
        assert!(state.absent_reason(TopologyFact::LowPowerMode).is_some());
    }
    assert_eq!(
        state.thermal.is_none(),
        state.absent_reason(TopologyFact::ThermalState).is_some()
    );
}

#[test]
fn absent_facts_are_recorded() {
    // A machine of Windows, without the flags of the units allocated to another process,
    // and a machine without energy state: each absent fact stays, with its reason.
    let mut description = TopologyDescription::of_levels(
        vec![
            LevelDescription::cores("performance", 8),
            LevelDescription::cores("efficiency", 4),
        ],
        64,
        4096,
    );
    let reason = "read only by calls without a safe interface";
    description.absent.push(AbsentFact {
        fact: TopologyFact::UnitsAllocatedElsewhere,
        reason,
    });
    let Ok(topology) = CpuTopology::from_description(&description) else {
        panic!("a machine");
    };
    assert_eq!(topology.units_allocated_elsewhere(), None);
    assert_eq!(
        topology.absent_reason(TopologyFact::UnitsAllocatedElsewhere),
        Some(reason)
    );
    assert_eq!(topology.absent_facts().len(), 1);
    assert_eq!(
        TopologyFact::UnitsAllocatedElsewhere.name(),
        "cpu.units_allocated_elsewhere"
    );
    let energy = t3dd_topology::EnergyState::unread("no energy state here");
    assert_eq!(
        energy.absent_reason(TopologyFact::LowPowerMode),
        Some("no energy state here")
    );
    assert_eq!(
        energy.absent_reason(TopologyFact::ThermalState),
        Some("no energy state here")
    );
    assert_eq!(TopologyFact::ThermalState.name(), "power.thermal_state");
}
