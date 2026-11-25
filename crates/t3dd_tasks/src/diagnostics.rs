//! What the commands `task.*` read of the scheduler (`docs/design/ordonnanceur.md` §9, §3.17,
//! §3.23, §3.24, §3.25 point 3; lot L5), and the form they give it.
//!
//! The commands reach the scheduler through the state the facade publishes with the registry
//! of the commands (`RegistryBuilder::publish`): a `SchedulerHandle`, which holds the scheduler
//! weakly. A command reads it off the frame, on the caller's thread: the readings allocate
//! their answer and may take the ordinary locks of the scheduler that serve off the frame (the
//! list of the threads, the topology), never a lock of the path of a frame.

use std::sync::{Arc, Weak};

use t3dd_base::{HasErrorCode, ModuleName};
use t3dd_command::{CommandError, Registry, published};
use t3dd_topology::{
    BLOCKING_SHARE, COUNT_HARDWARE_THREADS, FAST_LEVEL_MIN_CAPACITY, FRAME_MIN_SHARE,
    HARDWARE_THREADS_NOT_TOLD, LevelRatioReading, ReadBack, SERVICE_MIN_SHARE, Share, ThreadClass,
    TopologySource,
};

use crate::counters::Counter;
use crate::graph::{
    Determinism, GraphError, GraphSlot, NodeOrigin, NodeReading, SuspendedSystem,
    codes as graph_codes,
};
use crate::lane::LaneReading;
use crate::participant::{
    AttachedRole, Family, Occupant, ParticipantSlot, Scheduler, ThrottleReading, lock,
};
use crate::queue::Band;
use crate::threads::{
    CoreOccupancy, DedicatedRole, PinState, ThreadKind, ThreadRecord, ThreadState,
};
use crate::timer::TimerReading;

/// The scheduler as the commands reach it: published by the facade with the registry of the
/// commands, it holds the scheduler weakly, so that the registry never keeps it alive. The
/// facade keeps the scheduler in an `Arc` and stops it in its order; a command that comes after
/// is told the scheduler stops.
pub struct SchedulerHandle {
    scheduler: Weak<Scheduler>,
}

impl SchedulerHandle {
    /// The handle of `scheduler`.
    pub fn new(scheduler: &Arc<Scheduler>) -> Self {
        Self {
            scheduler: Arc::downgrade(scheduler),
        }
    }

    /// The scheduler, while it lives.
    ///
    /// # Errors
    ///
    /// `task.stopping` once it is gone.
    pub fn scheduler(&self) -> Result<Arc<Scheduler>, CommandError> {
        self.scheduler.upgrade().ok_or_else(|| {
            CommandError::new(
                crate::participant::codes::STOPPING,
                t3dd_base::message!(
                    "the scheduler has stopped: no command of the domain `task` reads it now"
                ),
            )
        })
    }
}

/// The scheduler the facade published with `registry`.
///
/// # Errors
///
/// `command.unavailable` when no scheduler was published; `task.stopping` once it is gone.
pub(crate) fn scheduler_of(registry: &Registry) -> Result<Arc<Scheduler>, CommandError> {
    published::<SchedulerHandle>(registry)
        .ok_or_else(|| {
            CommandError::new(
                t3dd_command::codes::UNAVAILABLE,
                t3dd_base::message!("this host published no scheduler: the commands of the domain `task` have nothing to read"),
            )
        })?
        .scheduler()
}

/// A refusal of the graphs as a command answers it.
pub(crate) fn graph_error(error: &GraphError) -> CommandError {
    CommandError::new(
        error.code(),
        t3dd_base::message!("the graphs refused: {reason}", reason = error.to_string()),
    )
}

// ----- the slot of a graph, as a text -----------------------------------------------------

/// A slot of graph as the commands write it: `<index>v<generation>`.
pub(crate) fn slot_text(slot: GraphSlot) -> String {
    format!("{}v{}", slot.index, slot.generation)
}

/// The slot `text` names.
///
/// # Errors
///
/// `task.unknown_graph` for a text of another form.
pub(crate) fn parse_slot(text: &str) -> Result<GraphSlot, CommandError> {
    text.split_once('v')
        .and_then(|(index, generation)| {
            Some(GraphSlot {
                index: index.parse().ok()?,
                generation: generation.parse().ok()?,
            })
        })
        .ok_or_else(|| {
            CommandError::new(
                graph_codes::UNKNOWN_GRAPH,
                t3dd_base::message!("a slot of graph is written `<index>v<generation>`, as `task.graph.list` gives it"; hint_command = "task.graph.list"),
            )
        })
}

// ----- the forms the commands answer --------------------------------------------------------

/// A count of the participants, by its name.
#[t3dd_command::command_result]
#[reflect(name = "task.counter_value", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CounterValue {
    /// Its name.
    #[reflect(trusted)]
    pub name: String,
    /// Its value since start or the last clear.
    pub value: u64,
}

/// The counters in the order of `Counter::ALL`, with their names.
fn counter_values(read: impl Fn(Counter) -> u64) -> Vec<CounterValue> {
    Counter::ALL
        .iter()
        .map(|counter| CounterValue {
            name: counter.name().to_owned(),
            value: read(*counter),
        })
        .collect()
}

/// A system suspended after a panic (§3.24 point 1).
#[t3dd_command::command_result]
#[reflect(name = "task.suspended_system", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SuspendedEntry {
    /// The slot of its graph, `<index>v<generation>`.
    #[reflect(trusted)]
    pub slot: String,
    /// Its node, by rank.
    pub node: u32,
    /// Its name.
    #[reflect(trusted)]
    pub system: String,
    /// Its module.
    #[reflect(trusted)]
    pub module: String,
    /// The mark of the step it panicked at, given by the owner of the input.
    pub step: u64,
}

impl SuspendedEntry {
    /// The entry of `system`.
    pub(crate) fn of(system: &SuspendedSystem) -> Self {
        Self {
            slot: slot_text(system.slot),
            node: system.node.0,
            system: system.name.to_owned(),
            module: system.module.0.to_owned(),
            step: system.step,
        }
    }
}

/// What `task.status` answers.
#[t3dd_command::command_result]
#[reflect(name = "task.status_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StatusReport {
    /// The workers of the frame family applied.
    pub frame_workers: u32,
    /// The workers of the service family applied.
    pub service_workers: u32,
    /// The blocking tasks allowed at once.
    pub blocking_allowed: u32,
    /// The workers alive.
    pub live_workers: u32,
    /// The workers of the frame family asleep.
    pub frame_asleep: u32,
    /// The workers of the service family asleep.
    pub service_asleep: u32,
    /// The workers of the frame family searching for work.
    pub frame_searching: u32,
    /// The workers of the service family searching for work.
    pub service_searching: u32,
    /// The counters, summed over the participants: tasks by band, steals, sleeps, wakes,
    /// overflows, blocking waits, probes.
    pub counters: Vec<CounterValue>,
    /// Whether the counters count (`task.counters`).
    pub counters_on: bool,
    /// Whether every batch is timed (`task.node_timing`): when off, the durations and the
    /// overruns of the nodes are those of one batch in `task.cost_sample_period`.
    pub node_timing: bool,
    /// The tasks of fixed payload in flight.
    pub pool_in_use: u64,
    /// The places of the reserve of tasks.
    pub pool_capacity: u64,
    /// The places of each global queue.
    pub global_queue_slots: u64,
    /// The places of participants: workers and attached threads.
    pub participant_places: u64,
    /// The tasks that wait in the inboxes of the attached threads.
    pub inbox_waiting: u64,
    /// The units the threads that occupy a core during the frame hold (`cpu.occupied_units`).
    pub occupied_units: u32,
    /// The session of the performance hint: `absent`, `active` or `refused`.
    #[reflect(trusted)]
    pub perf_hint: String,
    /// The lists of waiting tasks of the graphs grown during a run, every queue full.
    pub graph_spill_growths: u64,
    /// The last batches of a node a slow helper gave back to the fast family.
    pub graph_tail_handoffs: u64,
    /// The systems suspended after a panic.
    pub suspended_systems: Vec<SuspendedEntry>,
    /// The places of the jobs of the commands.
    pub job_command_places: u32,
    /// The places of the jobs in steps.
    pub job_stepped_places: u32,
    /// The places that hold a job now.
    pub jobs_in_use: u32,
    /// Whether the background jobs are paused for energy.
    pub background_paused: bool,
    /// Why: `low_power`, `heat`; empty when not paused.
    #[reflect(trusted)]
    pub background_paused_for: Vec<String>,
    /// The jobs paused for energy now.
    pub jobs_paused: u32,
    /// The tokens a full shelf refused and kept (`task.overflowed`).
    pub jobs_overflowed: u64,
    /// The jobs of the commands dropped because their registry was gone.
    pub jobs_registry_gone: u64,
    /// The steps longer than their budget (`task.step_overran`).
    pub step_overruns: u64,
    /// The jobs in steps sent to the service family for their overruns.
    pub job_demotions: u64,
    /// The name of the last job whose step overran; empty for none.
    #[reflect(trusted)]
    pub last_step_overran: String,
    /// The timers armed.
    pub timers_armed: u32,
    /// The rounds of departures of the timers: the wakes they cost.
    pub timer_rounds: u64,
    /// The departures of the timers.
    pub timers_fired: u64,
    /// The periods a late round skipped.
    pub timer_periods_skipped: u64,
}

/// `task.status`, read off the frame.
pub(crate) fn status_of(scheduler: &Scheduler) -> StatusReport {
    let status = scheduler.status();
    let shared = &scheduler.shared;
    let jobs = status.jobs;
    let mut paused_for = Vec::new();
    if jobs.paused_for_low_power {
        paused_for.push("low_power".to_owned());
    }
    if jobs.paused_for_heat {
        paused_for.push("heat".to_owned());
    }
    StatusReport {
        frame_workers: status.counts.frame,
        service_workers: status.counts.service,
        blocking_allowed: status.counts.blocking_allowed,
        live_workers: status.live_workers,
        frame_asleep: status.asleep[0],
        service_asleep: status.asleep[1],
        frame_searching: status.searching[0],
        service_searching: status.searching[1],
        counters: counter_values(|counter| status.counter(counter)),
        counters_on: status.counters_on,
        node_timing: shared
            .graphs
            .tunables
            .node_timing
            .load(core::sync::atomic::Ordering::Relaxed),
        pool_in_use: wide(status.pool_in_use),
        pool_capacity: wide(status.pool_capacity),
        global_queue_slots: wide(status.global_queue_slots),
        participant_places: wide(status.participant_places),
        inbox_waiting: wide(status.inbox_waiting),
        occupied_units: status.occupied_units,
        perf_hint: status.perf_hint.name().to_owned(),
        graph_spill_growths: status.graph_spill_growths,
        graph_tail_handoffs: status.graph_tail_handoffs,
        suspended_systems: scheduler
            .suspended_systems()
            .iter()
            .map(SuspendedEntry::of)
            .collect(),
        job_command_places: jobs.command_places,
        job_stepped_places: jobs.stepped_places,
        jobs_in_use: jobs.in_use,
        background_paused: jobs.background_paused,
        background_paused_for: paused_for,
        jobs_paused: jobs.paused,
        jobs_overflowed: jobs.overflowed,
        jobs_registry_gone: jobs.registry_gone,
        step_overruns: jobs.step_overruns,
        job_demotions: jobs.demotions,
        last_step_overran: jobs.last_overran.unwrap_or_default().to_owned(),
        timers_armed: status.timers.armed,
        timer_rounds: status.timers.rounds,
        timers_fired: status.timers.fired,
        timer_periods_skipped: status.timers.skipped_periods,
    }
}

/// A count of places, as a command writes it.
fn wide(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// A level of cores, as `task.topology.get` gives it.
#[t3dd_command::command_result]
#[reflect(name = "task.level", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LevelEntry {
    /// Its rank: 0 is the fastest.
    pub rank: u32,
    /// Its name.
    #[reflect(untrusted)]
    pub label: String,
    /// Its capacity relative to the fastest level in use, when the system gives it.
    pub capacity: Option<f64>,
    /// The cores the process may use.
    pub cores_permitted: u32,
    /// The most cores the level may ever have.
    pub cores_max: u32,
    /// The hardware threads of each core.
    pub threads_per_core: u32,
    /// The logical processors the process may use.
    pub units_permitted: u32,
    /// The first level data cache of a core, in bytes (0: not given).
    pub l1d_bytes: u64,
    /// The second level cache, in bytes (0: not given).
    pub l2_bytes: u64,
    /// The cores that share one cache of the second level (0: not given).
    pub cores_per_l2: u32,
}

/// A group of units that share a last level of cache.
#[t3dd_command::command_result]
#[reflect(name = "task.domain", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DomainEntry {
    /// Its units.
    pub units: u32,
    /// The size of the cache they share, when given.
    pub last_level_bytes: Option<u64>,
    /// The memory node it sits on.
    pub memory_node: u32,
}

/// A fact that is not known, and why.
#[t3dd_command::command_result]
#[reflect(name = "task.absent_fact", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AbsentEntry {
    /// The fact, as the settings name it.
    #[reflect(trusted)]
    pub fact: String,
    /// Why it is absent, and what is taken instead.
    #[reflect(trusted)]
    pub reason: String,
}

/// The rule of the numbers of workers (§3.3, EX-12): its constants and what it gives.
#[t3dd_command::command_result]
#[reflect(name = "task.worker_rule", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorkerRuleEntry {
    /// The least share of the units the frame family takes, `numerator/denominator`.
    #[reflect(trusted)]
    pub frame_min_share: String,
    /// The least share of the units the service family takes.
    #[reflect(trusted)]
    pub service_min_share: String,
    /// The least capacity of a fast level.
    pub fast_level_min_capacity: f64,
    /// The share of the service family that may block.
    #[reflect(trusted)]
    pub blocking_share: String,
    /// Whether the rule counts hardware threads rather than cores.
    pub count_hardware_threads: bool,
    /// The units the rule counted.
    pub units: u32,
    /// The units of the fast levels.
    pub fast_units: u32,
    /// What it gives for the frame family.
    pub frame: u32,
    /// What it gives for the service family.
    pub service: u32,
    /// What it gives for the blocking tasks.
    pub blocking: u32,
    /// Whether it makes more threads than units.
    pub oversubscribed: bool,
}

/// A share, as a command writes it.
fn share_text(share: Share) -> String {
    format!("{}/{}", share.numerator, share.denominator)
}

/// The speed probe and the ratio of the levels (§3.25 point 3).
#[t3dd_command::command_result]
#[reflect(name = "task.probe_reading", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProbeEntry {
    /// The fact `cpu.throttled`: `true`, `false`, or `absent`.
    #[reflect(trusted)]
    pub throttled: String,
    /// The ratio of the last probe to its reference.
    pub last_ratio: Option<f64>,
    /// The age of the last probe, in nanoseconds; none before the first.
    pub age_ns: Option<u64>,
    /// Why the probe does not run: `clock_too_coarse`, `level_ratio_unmeasured`; empty when
    /// it runs.
    #[reflect(trusted)]
    pub blocked: String,
    /// The factor the probe judges with.
    pub slowdown_factor: Option<f64>,
    /// The ratio of the levels in force.
    pub level_ratio: Option<f64>,
    /// Where it comes from: `one_level`, `capacity`, `measured`, `project` or `unmeasured`.
    #[reflect(trusted)]
    pub level_ratio_source: String,
    /// Whether the class of the main thread is reread at its service point: `available`, or
    /// `unavailable` when no main thread is attached (a slight bridle posed after the launch
    /// is then not seen).
    #[reflect(trusted)]
    pub main_thread_reread: String,
    /// What the class of the main thread says: `true`, `false`, or `unknown`.
    #[reflect(trusted)]
    pub main_thread_says: String,
    /// The rereads of the class of the main thread done.
    pub main_thread_rereads: u64,
    /// The probes run.
    pub probes_run: u64,
    /// The limits of the probe on this system, by their names.
    #[reflect(trusted)]
    pub limits: Vec<String>,
}

/// The measure of the ratio of the levels (§3.25 point 3).
#[t3dd_command::command_result]
#[reflect(name = "task.level_measure", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LevelMeasureEntry {
    /// The measures launched.
    pub launched: u32,
    /// The measures cut by a lot posted.
    pub cut: u32,
    /// The ratio the last one read.
    pub ratio: Option<f64>,
    /// Why the last one read no ratio, by their names.
    #[reflect(trusted)]
    pub absent: Vec<String>,
    /// The groups the durations were cut in.
    pub groups: u32,
    /// The durations kept.
    pub durations_kept: u64,
    /// The loops left out as interrupted.
    pub loops_interrupted: u64,
    /// Whether the participants are counted by core: `level_ratio_hardware_threads_not_told`
    /// when the topology does not tell hardware threads from cores; empty otherwise.
    #[reflect(trusted)]
    pub participants: String,
}

/// What `task.topology.get` answers.
#[t3dd_command::command_result]
#[reflect(name = "task.topology_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TopologyReport {
    /// `read` from the system, or `given` (`setting.facts_override`, a test).
    #[reflect(trusted)]
    pub source: String,
    /// The levels, from the fastest.
    pub levels: Vec<LevelEntry>,
    /// The levels the process may use.
    pub levels_in_use: u32,
    /// The most units the process may ever see.
    pub units_max: u32,
    /// A count of units the system bounds the process to, without saying which.
    pub units_bound: Option<u32>,
    /// The share of processor time given to the process, in processors.
    pub quota_processors: Option<f64>,
    /// The cache line, in bytes.
    pub line_bytes: u32,
    /// The page, in bytes.
    pub page_bytes: u32,
    /// The groups of units that share a last level of cache.
    pub domains: Vec<DomainEntry>,
    /// The memory nodes.
    pub memory_nodes: u32,
    /// The link of the chain that told the levels apart.
    #[reflect(trusted)]
    pub capacity_source: String,
    /// Whether the system tells the hardware threads of a core from cores.
    pub hardware_threads_told: bool,
    /// The facts that are not known, each with its reason.
    pub absent_facts: Vec<AbsentEntry>,
    /// The rule of the numbers of workers and what it gives.
    pub rule: WorkerRuleEntry,
    /// The numbers applied.
    pub frame_workers: u32,
    /// See `frame_workers`.
    pub service_workers: u32,
    /// See `frame_workers`.
    pub blocking_allowed: u32,
    /// The speed probe.
    pub probe: ProbeEntry,
    /// The measure of the ratio of the levels.
    pub level_measure: LevelMeasureEntry,
}

/// `true`, `false` or the word of an absent value.
fn tri(value: Option<bool>, absent: &str) -> String {
    match value {
        Some(true) => "true".to_owned(),
        Some(false) => "false".to_owned(),
        None => absent.to_owned(),
    }
}

/// The limits of the probe on this system (§3.25 point 3, table by platform): what it cannot
/// see. The class of the main thread is a sign only on the Apple systems (amendment 3 point
/// 16), and only where the main thread is attached, with a service point of ours.
fn probe_limits(main_attached: bool) -> Vec<String> {
    let apple = cfg!(target_vendor = "apple");
    let mut limits = Vec::new();
    if apple {
        // A process confined to the slow cores looks like a healthy thread on a slow core.
        limits.push("confined_to_slow_cores_not_told_apart".to_owned());
        limits.push("bridled_from_launch_in_background_not_seen".to_owned());
    }
    if !(apple && main_attached) {
        limits.push("slight_bridle_after_launch_not_seen".to_owned());
    }
    if cfg!(target_os = "linux") {
        limits.push("quota_not_seen_by_the_probe".to_owned());
    }
    limits
}

/// Where the ratio of the levels in force comes from.
fn level_ratio_source(
    levels_in_use: u32,
    capacities_given: bool,
    reading: &ThrottleReading,
    last: Option<&LevelRatioReading>,
) -> &'static str {
    match reading.level_ratio {
        None => "unmeasured",
        Some(_) if levels_in_use <= 1 => "one_level",
        Some(_) if capacities_given => "capacity",
        Some(ratio) if last.and_then(|last| last.ratio) == Some(ratio) => "measured",
        Some(_) => "project",
    }
}

/// `task.topology.get`, read off the frame.
pub(crate) fn topology_of(scheduler: &Scheduler) -> TopologyReport {
    let shared = &scheduler.shared;
    let topology = lock(&shared.topology).clone();
    let plan = lock(&shared.plan).clone();
    let status = scheduler.status();
    let reading = status.throttle;
    let probes_run = status.counter(Counter::ProbesRun);
    let level = status.calibration.level;
    let main_attached = shared
        .main_participant
        .load(core::sync::atomic::Ordering::Acquire)
        != 0;
    let levels_in_use = topology.levels_in_use();
    TopologyReport {
        source: match topology.source() {
            TopologySource::Read => "read",
            TopologySource::Given => "given",
        }
        .to_owned(),
        levels: topology
            .levels()
            .iter()
            .map(|level| LevelEntry {
                rank: u32::from(level.rank),
                label: level.label.as_str().to_owned(),
                capacity: level.capacity.map(f64::from),
                cores_permitted: u32::from(level.cores_permitted),
                cores_max: u32::from(level.cores_max),
                threads_per_core: u32::from(level.threads_per_core),
                units_permitted: u32::from(level.units_permitted),
                l1d_bytes: u64::from(level.l1d_bytes),
                l2_bytes: level.l2_bytes,
                cores_per_l2: u32::from(level.cores_per_l2),
            })
            .collect(),
        levels_in_use,
        units_max: topology.units_max(),
        units_bound: topology.units_bound(),
        quota_processors: topology.quota().map(|quota| quota.processors()),
        line_bytes: topology.line_bytes(),
        page_bytes: topology.page_bytes(),
        domains: topology
            .domains()
            .iter()
            .map(|domain| DomainEntry {
                units: domain.units.len(),
                last_level_bytes: domain.last_level_bytes,
                memory_node: u32::from(domain.memory_node),
            })
            .collect(),
        memory_nodes: u32::from(topology.memory_nodes()),
        capacity_source: topology.capacity_source().name().to_owned(),
        hardware_threads_told: topology.hardware_threads_told(),
        absent_facts: topology
            .absent_facts()
            .iter()
            .map(|absent| AbsentEntry {
                fact: absent.fact.name().to_owned(),
                reason: absent.reason.to_owned(),
            })
            .collect(),
        rule: WorkerRuleEntry {
            frame_min_share: share_text(FRAME_MIN_SHARE),
            service_min_share: share_text(SERVICE_MIN_SHARE),
            fast_level_min_capacity: f64::from(FAST_LEVEL_MIN_CAPACITY),
            blocking_share: share_text(BLOCKING_SHARE),
            count_hardware_threads: COUNT_HARDWARE_THREADS,
            units: plan.units,
            fast_units: plan.fast_units,
            frame: plan.frame,
            service: plan.service,
            blocking: plan.blocking,
            oversubscribed: plan.oversubscribed,
        },
        frame_workers: status.counts.frame,
        service_workers: status.counts.service,
        blocking_allowed: status.counts.blocking_allowed,
        probe: ProbeEntry {
            throttled: tri(reading.throttled, "absent"),
            last_ratio: reading.last_ratio,
            age_ns: reading.age.map(|age| age.0),
            blocked: reading
                .blocked
                .map(|blocked| blocked.name())
                .unwrap_or_default()
                .to_owned(),
            slowdown_factor: reading.slowdown_factor,
            level_ratio: reading.level_ratio,
            level_ratio_source: level_ratio_source(
                levels_in_use,
                topology.capacities_given(),
                &reading,
                level.last.as_ref(),
            )
            .to_owned(),
            main_thread_reread: if main_attached {
                "available"
            } else {
                "unavailable"
            }
            .to_owned(),
            main_thread_says: tri(reading.main_thread_says, "unknown"),
            main_thread_rereads: reading.main_thread_rereads,
            probes_run,
            limits: probe_limits(main_attached),
        },
        level_measure: LevelMeasureEntry {
            launched: level.launched,
            cut: level.cut,
            ratio: level.last.as_ref().and_then(|last| last.ratio),
            absent: level
                .last
                .as_ref()
                .map(|last| {
                    last.absent
                        .iter()
                        .map(|absence| absence.name().to_owned())
                        .collect()
                })
                .unwrap_or_default(),
            groups: level.last.as_ref().map_or(0, |last| last.groups),
            durations_kept: level.last.as_ref().map_or(0, |last| last.durations_kept),
            loops_interrupted: level.last.as_ref().map_or(0, |last| last.loops_interrupted),
            participants: if topology.hardware_threads_told() {
                String::new()
            } else {
                HARDWARE_THREADS_NOT_TOLD.to_owned()
            },
        },
    }
}

/// A class as the commands write it.
fn class_name(class: ThreadClass) -> String {
    class.name().to_owned()
}

/// A class read back as the commands write it: its name, `differs:<name>`, or `not_readable`.
fn read_back_name(read_back: ReadBack) -> String {
    match read_back {
        ReadBack::Exact(class) => class.name().to_owned(),
        ReadBack::Differs(class) => format!("differs:{}", class.name()),
        ReadBack::NotReadable => "not_readable".to_owned(),
    }
}

/// A placement as the commands write it.
fn pin_name(pin: PinState) -> String {
    match pin {
        PinState::NotAsked => "not_asked".to_owned(),
        PinState::Placed => "placed".to_owned(),
        PinState::Refused(refusal) => format!("refused:{}", refusal.name()),
        PinState::ReleaseRefused(refusal) => format!("release_refused:{}", refusal.name()),
    }
}

/// The role of a thread as the commands write it.
fn kind_name(kind: ThreadKind) -> String {
    match kind {
        ThreadKind::Worker(family) => format!("worker:{}", family.name()),
        ThreadKind::Attached(AttachedRole::Conductor) => "attached:conductor".to_owned(),
        ThreadKind::Attached(AttachedRole::Main) => "attached:main".to_owned(),
        ThreadKind::Attached(AttachedRole::Participant(name)) => format!("attached:{name}"),
        ThreadKind::Dedicated(DedicatedRole::Service) => "dedicated:service".to_owned(),
        ThreadKind::Dedicated(DedicatedRole::Peripheral { clock: false }) => {
            "dedicated:peripheral".to_owned()
        }
        ThreadKind::Dedicated(DedicatedRole::Peripheral { clock: true }) => {
            "dedicated:peripheral_clock".to_owned()
        }
    }
}

/// A thread of the scheduler, as `task.thread.list` gives it.
#[t3dd_command::command_result]
#[reflect(name = "task.thread", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ThreadEntry {
    /// Its name.
    #[reflect(trusted)]
    pub name: String,
    /// Its role: `worker:frame`, `attached:main`, `dedicated:peripheral_clock`…
    #[reflect(trusted)]
    pub role: String,
    /// The class asked.
    #[reflect(trusted)]
    pub requested: String,
    /// The class read back.
    #[reflect(trusted)]
    pub read_back: String,
    /// `ok`, or `refused` when the system took another class.
    #[reflect(trusted)]
    pub state: String,
    /// Its stack, when the scheduler made it.
    pub stack_bytes: Option<u64>,
    /// `during_frame` when it occupies a core during the frame, `sleeping` otherwise.
    #[reflect(trusted)]
    pub occupancy: String,
    /// Its place among the participants, when it runs tasks.
    pub participant: Option<u64>,
    /// Whether it was fixed to its units, and why not.
    #[reflect(trusted)]
    pub pinned: String,
    /// Whether the timer slack asked for it was refused.
    pub slack_refused: bool,
}

impl ThreadEntry {
    /// The entry of `record`.
    fn of(record: &ThreadRecord) -> Self {
        Self {
            name: record.name.clone(),
            role: kind_name(record.kind),
            requested: class_name(record.requested),
            read_back: read_back_name(record.read_back),
            state: match record.state {
                ThreadState::Ok => "ok",
                ThreadState::Refused => "refused",
            }
            .to_owned(),
            stack_bytes: record.stack_bytes.map(wide),
            occupancy: match record.occupancy {
                CoreOccupancy::DuringFrame => "during_frame",
                CoreOccupancy::Sleeping => "sleeping",
            }
            .to_owned(),
            participant: record.participant.map(|place| wide(place.0)),
            pinned: pin_name(record.pinned),
            slack_refused: record.slack_refused,
        }
    }
}

/// What `task.thread.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "task.thread_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ThreadList {
    /// The threads made or attached by the scheduler.
    pub threads: Vec<ThreadEntry>,
}

/// `task.thread.list`, read off the frame.
pub(crate) fn threads_of(scheduler: &Scheduler) -> ThreadList {
    ThreadList {
        threads: scheduler
            .thread_list()
            .iter()
            .map(ThreadEntry::of)
            .collect(),
    }
}

/// A participant, as `task.worker.list` gives it.
#[t3dd_command::command_result]
#[reflect(name = "task.worker", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorkerEntry {
    /// Its place among the participants.
    pub participant: u64,
    /// `frame`, `service`, `attached` or `main`.
    #[reflect(trusted)]
    pub role: String,
    /// `running`, `idle` (searching or asleep) or `leaving`.
    #[reflect(trusted)]
    pub state: String,
    /// Its domain of cache, when it knows it.
    pub domain: Option<u32>,
    /// The class asked, when its thread is listed.
    #[reflect(trusted)]
    pub requested: String,
    /// The class read back.
    #[reflect(trusted)]
    pub read_back: String,
    /// Whether it was fixed to its units.
    #[reflect(trusted)]
    pub pinned: String,
    /// The memory of its queues, in bytes.
    pub queue_bytes: u64,
    /// Its counters.
    pub counters: Vec<CounterValue>,
}

/// What `task.worker.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "task.worker_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorkerList {
    /// The participants.
    pub workers: Vec<WorkerEntry>,
}

/// The role of an occupant.
fn occupant_name(occupant: Occupant) -> Option<&'static str> {
    match occupant {
        Occupant::Free => None,
        Occupant::FrameWorker => Some(Family::Frame.name()),
        Occupant::ServiceWorker => Some(Family::Service.name()),
        Occupant::AttachedParticipant => Some("attached"),
        Occupant::AttachedMain => Some("main"),
    }
}

/// The entry of the participant at `place`, with its thread among `threads`.
fn worker_entry(
    place: usize,
    slot: &ParticipantSlot,
    role: &str,
    threads: &[ThreadRecord],
) -> WorkerEntry {
    use core::sync::atomic::Ordering;
    let state = &slot.state;
    let thread = threads
        .iter()
        .find(|record| record.participant.is_some_and(|index| index.0 == place));
    let domain = state.domain.load(Ordering::Relaxed);
    // A place of a queue holds a reference of a task: one word.
    let entry_bytes = u64::from(u64::BITS / u8::BITS);
    WorkerEntry {
        participant: wide(place),
        role: role.to_owned(),
        state: if state.departure_asked() {
            "leaving"
        } else if state.running.load(Ordering::Acquire) != 0 {
            "running"
        } else {
            "idle"
        }
        .to_owned(),
        domain: (domain != crate::participant::NO_DOMAIN).then_some(domain),
        requested: thread.map_or_else(String::new, |record| class_name(record.requested)),
        read_back: thread.map_or_else(String::new, |record| read_back_name(record.read_back)),
        pinned: thread.map_or_else(String::new, |record| pin_name(record.pinned)),
        queue_bytes: slot
            .queues
            .iter()
            .map(|queue| wide(queue.capacity()).saturating_mul(entry_bytes))
            .sum(),
        counters: counter_values(|counter| slot.counters.get(counter)),
    }
}

/// `task.worker.list`, read off the frame: the participants of `family`, or all.
pub(crate) fn workers_of(scheduler: &Scheduler, family: Option<Family>) -> WorkerList {
    let threads = scheduler.thread_list();
    WorkerList {
        workers: scheduler
            .shared
            .slots
            .iter()
            .enumerate()
            .filter_map(|(place, slot)| {
                let occupant = slot.occupant();
                let role = occupant_name(occupant)?;
                (family.is_none() || occupant.family() == family)
                    .then(|| worker_entry(place, slot, role, &threads))
            })
            .collect(),
    }
}

/// A slot of graph, as `task.graph.list` gives it.
#[t3dd_command::command_result]
#[reflect(name = "task.graph_slot", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphEntry {
    /// The slot, `<index>v<generation>`: what `task.graph.get` takes.
    #[reflect(trusted)]
    pub slot: String,
    /// The version of the body installed.
    pub version: u64,
    /// Its nodes.
    pub nodes: u32,
    /// Whether a run of it is in flight.
    pub run_in_flight: bool,
}

/// What `task.graph.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "task.graph_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphList {
    /// The slots that hold a graph.
    pub graphs: Vec<GraphEntry>,
}

/// `task.graph.list`, read off the frame: a body held an instant by an installation reads as
/// no graph.
pub(crate) fn graphs_of(scheduler: &Scheduler) -> GraphList {
    use core::sync::atomic::Ordering;
    let mut graphs = Vec::new();
    scheduler.shared.graphs.each_slot(|index, state| {
        let Ok(body) = state.body.try_borrow() else {
            return;
        };
        let Some(body) = body.as_ref() else {
            return;
        };
        graphs.push(GraphEntry {
            slot: slot_text(GraphSlot {
                index,
                generation: state.reservation.load(Ordering::Acquire),
            }),
            version: state.version.load(Ordering::Acquire),
            nodes: u32::try_from(body.nodes.len()).unwrap_or(u32::MAX),
            run_in_flight: state.run.busy.load(Ordering::Acquire),
        });
    });
    GraphList { graphs }
}

/// A node of a graph, as `task.graph.get` gives it.
#[t3dd_command::command_result]
#[reflect(name = "task.graph_node", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NodeEntry {
    /// Its rank.
    pub rank: u32,
    /// Its name.
    #[reflect(trusted)]
    pub name: String,
    /// Its module.
    #[reflect(trusted)]
    pub module: String,
    /// `parallel`, `exclusive` or `milestone`.
    #[reflect(trusted)]
    pub kind: String,
    /// Its band.
    #[reflect(trusted)]
    pub band: String,
    /// `system` or `template`.
    #[reflect(trusted)]
    pub origin: String,
    /// `required` or `free`.
    #[reflect(trusted)]
    pub determinism: String,
    /// Its GPU version, declared and never chosen in this version.
    pub gpu_variant: Option<u32>,
    /// The keys it reads.
    pub reads: Vec<u32>,
    /// The keys it writes.
    pub writes: Vec<u32>,
    /// Its successors, by rank.
    pub successors: Vec<u32>,
    /// The cost learnt per row, in nanoseconds; 0: not learnt.
    pub cost_per_row_ns: f64,
    /// The batches past their budget.
    pub overruns: u32,
    /// The longest of them, in nanoseconds.
    pub longest_ns: u64,
    /// Whether it is suspended after a panic.
    pub suspended: bool,
}

/// What `task.graph.get` answers.
#[t3dd_command::command_result]
#[reflect(name = "task.graph_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphReport {
    /// The slot.
    #[reflect(trusted)]
    pub slot: String,
    /// Whether every batch is timed: when off, the durations and the overruns come from one
    /// batch in `task.cost_sample_period`.
    pub node_timing: bool,
    /// The nodes, by rank.
    pub nodes: Vec<NodeEntry>,
}

impl NodeEntry {
    /// The entry of `node`.
    fn of(node: &NodeReading) -> Self {
        Self {
            rank: node.rank.0,
            name: node.name.to_owned(),
            module: module_name(node.module),
            kind: node.kind.to_owned(),
            band: band_name(node.band),
            origin: match node.origin {
                NodeOrigin::System => "system",
                NodeOrigin::Template => "template",
            }
            .to_owned(),
            determinism: match node.determinism {
                Determinism::Required => "required",
                Determinism::Free => "free",
            }
            .to_owned(),
            gpu_variant: node.gpu_variant.map(|variant| variant.0),
            reads: node.access.reads().iter().map(|key| key.0).collect(),
            writes: node.access.writes().iter().map(|key| key.0).collect(),
            successors: node.successors.iter().map(|next| next.0).collect(),
            cost_per_row_ns: node.cost_per_row_ns,
            overruns: node.overruns,
            longest_ns: node.longest_ns,
            suspended: node.suspended,
        }
    }
}

/// A module as the commands write it.
fn module_name(module: ModuleName) -> String {
    module.0.to_owned()
}

/// A band as the commands write it.
fn band_name(band: Band) -> String {
    band.name().to_owned()
}

/// `task.graph.get`, read off the frame.
///
/// # Errors
///
/// `task.unknown_graph`; `task.graph_busy` while an installation holds the body.
pub(crate) fn graph_of(scheduler: &Scheduler, slot: GraphSlot) -> Result<GraphReport, GraphError> {
    let nodes = scheduler.graph_nodes(slot)?;
    Ok(GraphReport {
        slot: slot_text(slot),
        node_timing: scheduler
            .shared
            .graphs
            .tunables
            .node_timing
            .load(core::sync::atomic::Ordering::Relaxed),
        nodes: nodes.iter().map(NodeEntry::of).collect(),
    })
}

/// A lane, as `task.lane.list` gives it.
#[t3dd_command::command_result]
#[reflect(name = "task.lane", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LaneEntry {
    /// Its name.
    #[reflect(trusted)]
    pub name: String,
    /// Its band.
    #[reflect(trusted)]
    pub band: String,
    /// The most of its elements that run together.
    pub max_concurrent: u32,
    /// The places taken now.
    pub active: u32,
    /// The elements that wait, the head stopped included.
    pub waiting: u64,
    /// Whether its head waits for a prerequisite.
    pub stopped: bool,
    /// The elements dropped at the closes of the lanes of its case, since start.
    pub dropped: u64,
}

/// What `task.lane.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "task.lane_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LaneList {
    /// The lanes open.
    pub lanes: Vec<LaneEntry>,
}

/// `task.lane.list`.
pub(crate) fn lanes_of(scheduler: &Scheduler) -> LaneList {
    LaneList {
        lanes: scheduler
            .lane_list()
            .iter()
            .map(|lane: &LaneReading| LaneEntry {
                name: lane.name.to_owned(),
                band: band_name(lane.band),
                max_concurrent: lane.max_concurrent,
                active: lane.active,
                waiting: wide(lane.waiting),
                stopped: lane.stopped,
                dropped: lane.dropped,
            })
            .collect(),
    }
}

/// A timer, as `task.timer.list` gives it.
#[t3dd_command::command_result]
#[reflect(name = "task.timer", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TimerEntry {
    /// Its name.
    #[reflect(trusted)]
    pub name: String,
    /// Its module.
    #[reflect(trusted)]
    pub module: String,
    /// The task it runs.
    #[reflect(trusted)]
    pub task: String,
    /// Its next due, in nanoseconds of the clock of the scheduler.
    pub next_due_ns: u64,
    /// Its period, in nanoseconds; none for one due.
    pub period_ns: Option<u64>,
    /// Its tolerance, in nanoseconds.
    pub tolerance_ns: u64,
}

/// What `task.timer.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "task.timer_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TimerList {
    /// The timers armed.
    pub timers: Vec<TimerEntry>,
}

/// `task.timer.list`.
pub(crate) fn timers_of(scheduler: &Scheduler) -> TimerList {
    TimerList {
        timers: scheduler
            .timer_list()
            .iter()
            .map(|timer: &TimerReading| TimerEntry {
                name: timer.name.to_owned(),
                module: module_name(timer.module),
                task: timer.task.to_owned(),
                next_due_ns: timer.next_due.0,
                period_ns: timer.period.map(|period| period.0),
                tolerance_ns: timer.tolerance.0,
            })
            .collect(),
    }
}
