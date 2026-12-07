//! The scheduler of the host: its configuration from the resolved values of `task.*`,
//! `memory.arena.*`, `job.max_running` and the fact `clock.resolution_ns`; no period of an image (a
//! host without a track has none); the threads of the system; the energy state, and the facts it
//! gives back to the registry, written only when they change.

pub(crate) mod upkeep;

use std::sync::Arc;

use t3dd_base::{MonotonicClock, NanoDuration};
use t3dd_settings::fact_names::{CPU_LEVEL_RATIO, CPU_THROTTLED};
use t3dd_settings::{FactSet, FactValue, SettingsRegistry};
use t3dd_tasks::{
    NativeThreads, Scheduler, SchedulerConfig, TaskTopologySettings, ThrottleReading,
};
use t3dd_topology::{CpuTopology, EnergyState, ThermalLevel};

use crate::boot::MachineReads;
use crate::boot::error::{self, EngineError};
use crate::boot::facts::{energy_of, power_of};
use crate::settings::command::JobSettings;
use crate::settings::memory::MemorySets;
use crate::settings::{authored, resolved, task_sets};

/// The configuration of the scheduler of a host without a track: the resolved values, a rule
/// of the machine left to the scheduler unless an author wrote it. Every configuration the
/// host gives is built here.
pub fn scheduler_config(
    registry: &SettingsRegistry,
    memory: &MemorySets,
    resolution_ns: u64,
) -> SchedulerConfig {
    let mut config = SchedulerConfig::default();
    task_sets(registry).apply_to(&mut config, &|name| authored(registry, name));
    config.arena_initial_bytes = usize::try_from(memory.arena.initial_bytes).ok();
    config.arena_retention = memory.arena_retention();
    config.arena_high_water_window = memory.arena_window();
    config.clock_resolution = NanoDuration(resolution_ns);
    config.initial_frame_period = None;
    config.jobs.command_places = resolved::<JobSettings>(registry, JobSettings::DECL).max_running;
    config
}

/// Starts the scheduler with the threads of the system, on `clock`, the clock of its host.
pub fn start_scheduler(
    config: &SchedulerConfig,
    topology: &CpuTopology,
    clock: MonotonicClock,
) -> Result<Arc<Scheduler>, EngineError> {
    Scheduler::start_on(config, topology, Box::new(NativeThreads), clock)
        .map(Arc::new)
        .map_err(|refused| error::scheduler(&refused))
}

/// The ratio of two cores of one level, as the first reading of the topology takes it: the
/// declared default, the registry not frozen yet.
pub const FIRST_SAME_LEVEL_RATIO: f64 = TaskTopologySettings::SAME_LEVEL_RATIO_DEFAULT;

/// The topology read again once the registry froze, when the author changed
/// `task.topology.same_level_ratio` from the default the first reading took; never
/// for `task.throttle.calibration_runs`. `None` when nothing
/// is to read again, or when the topology was given rather than read.
pub fn topology_after_freeze(
    registry: &SettingsRegistry,
    given: bool,
    line_bytes: u32,
    page_bytes: u32,
    reads: &mut MachineReads,
) -> Option<CpuTopology> {
    if given {
        return None;
    }
    let ratio = task_sets(registry).topology.same_level_ratio;
    if ratio == FIRST_SAME_LEVEL_RATIO {
        return None;
    }
    match reads.topology(line_bytes, page_bytes, ratio) {
        Ok(topology) => Some(topology),
        Err(refused) => {
            t3dd_journal::journal!(
                warn,
                "engine",
                "the topology could not be read again on task.topology.same_level_ratio, the first reading is kept: {}",
                refused.to_string()
            );
            None
        }
    }
}

/// The facts the scheduler gives back to the registry: written only when they change.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SchedulerFacts {
    /// `cpu.throttled`, as last written.
    throttled: Option<bool>,
    /// `cpu.level_ratio`, as last written.
    level_ratio: Option<f64>,
}

impl SchedulerFacts {
    /// The facts of `reading` that changed since the last call, into `out`. Nothing allocates
    /// when nothing changed.
    pub fn changed(&mut self, reading: &ThrottleReading, out: &mut Option<FactSet>) {
        if reading.throttled != self.throttled {
            self.throttled = reading.throttled;
            out.get_or_insert_with(FactSet::new).set(
                CPU_THROTTLED,
                reading.throttled.map_or(FactValue::Absent, FactValue::Bool),
            );
        }
        if reading.level_ratio != self.level_ratio {
            self.level_ratio = reading.level_ratio;
            out.get_or_insert_with(FactSet::new).set(
                CPU_LEVEL_RATIO,
                reading
                    .level_ratio
                    .map_or(FactValue::Absent, FactValue::Float),
            );
        }
    }
}

/// The energy state passed to the scheduler last: passed again only when the facts of the
/// power change, simulated facts included. A lot where they do not change reads two facts and
/// allocates nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnergyFollower {
    /// The low power mode passed.
    low_power: Option<bool>,
    /// The thermal state passed.
    thermal: Option<ThermalLevel>,
    /// The state the start read: the reasons of the facts absent.
    read: EnergyState,
}

impl EnergyFollower {
    /// Passes the state the facts give at the start.
    pub fn started(scheduler: &Scheduler, facts: &FactSet, read: EnergyState) -> Self {
        let state = energy_of(facts, &read);
        scheduler.set_energy_state(&state);
        Self {
            low_power: state.low_power,
            thermal: state.thermal,
            read,
        }
    }

    /// Passes the state the facts give when it changed.
    pub fn follow(&mut self, scheduler: &Scheduler, facts: &FactSet) {
        if let Some(state) = self.changed(facts) {
            scheduler.set_energy_state(&state);
        }
    }

    /// The state the facts give, when it changed since the last call: two reads of facts, no
    /// allocation when nothing changed. Who calls it passes the state to the scheduler.
    pub fn changed(&mut self, facts: &FactSet) -> Option<EnergyState> {
        let (low_power, thermal) = power_of(facts);
        if (low_power, thermal) == (self.low_power, self.thermal) {
            return None;
        }
        self.low_power = low_power;
        self.thermal = thermal;
        Some(energy_of(facts, &self.read))
    }
}
