//! What the scheduler offers to the commands and to the settings (`docs/design/ordonnanceur.md`
//! §9, lot L5): the settings `task.*`, declared by the derivation of `t3dd_settings`; the
//! commands `task.*` and their topics, declared by the macros of `t3dd_command`, which read the
//! scheduler through the state the facade publishes with the registry (`SchedulerHandle`); and
//! the closed list of the codes of the domain `task`.

mod declared;
mod preparation;
mod settings;
mod topics;

pub use declared::{
    GraphGetCommand, GraphListCommand, TaskCounterClearCommand, TaskLaneListCommand,
    TaskPrimingListCommand, TaskProbeStatusCommand, TaskStatusCommand, TaskSystemResumeCommand,
    TaskThreadListCommand, TaskTimerListCommand, TaskTopologyGetCommand, TaskTopologyRereadCommand,
    TaskTopologySimulateCommand, TaskWorkerListCommand,
};
pub use declared::{
    SET as TASK_SET, SYSTEM_RESUMED, SimulateArgs, SimulatedLevel, THROTTLED, UNTHROTTLED,
};
pub(crate) use preparation::preparation_of;
pub use preparation::{PreparationSetEntry, PreparationStatus};
pub use settings::{
    AudioFallback, AutoOff, DedicatedClass, EditorClass, FrameClass, GraphTableSettings,
    InPlayClass, KEPT_PLACES, OnPanic, PREPARATION_HELPERS_MOST, PauseAtThermal, PreparationClass,
    ServiceClass, ServiceHelps, TASK_MODULE, TASK_SETS, TaskBackgroundSettings,
    TaskDedicatedClassSettings, TaskDedicatedStackSettings, TaskEditorSettings,
    TaskFixedTaskSlotsSettings, TaskGlobalQueueSlotsSettings, TaskJobSlotsSettings,
    TaskNoiseSettings, TaskPanicSettings, TaskPerfHintSettings, TaskPortsSettings,
    TaskPreparationSettings, TaskPrimingSettings, TaskRuleSettings, TaskServiceSettings,
    TaskSettingSets, TaskSettings, TaskSpinCalibrationSettings, TaskSpinRatioSettings,
    TaskSpinSettings, TaskStackSettings, TaskStealSettings, TaskTestSettings, TaskThreadsSettings,
    TaskThrottleSettings, TaskTimerSettings, TaskTopologySettings, declare_sets,
    service_class_rule,
};
pub(crate) use settings::{CONDUCTOR_PLAYER_PLACES, TIMEKEEPER_PLACES};
pub(crate) use settings::{
    JOB_SLOTS_MOST, MOST_PARTICIPANT_PLACES, REREAD_INTERVAL_LEAST_MS, blocking_within,
    calibration_runs_valid, creation_floor_valid, factors_valid, frame_workers_valid,
    frame_workers_within, host_plays_images, in_play_class_valid, interrupt_valid,
    iterations_valid, lifted_to_floor, local_queue_valid, participants_within,
    reread_interval_valid, reserve_participants, rules_in, service_class_floor_of_system,
    service_class_of_host, service_helps_on, service_spin_ratio, service_workers_within,
    wake_fill_valid, workers_valid,
};
pub use topics::{
    TaskEvents, ThrottleEvents, WORKER_PANIC_FAMILY, WORKER_PANIC_HEAD, WORKER_PANIC_ORIGIN,
    WORKER_PANIC_PLACE,
};

use t3dd_base::{ErrorCode, NS_PER_SECOND, NS_PER_US, NanoDuration};
use t3dd_topology::CpuQuota;

/// Fixed (math): the period a share of processor time is written in, one second in
/// microseconds, to give the rule a quota: the rule reads only the quotient of the two, never
/// this number.
const QUOTA_PERIOD_US: u64 = NS_PER_SECOND / NS_PER_US;

/// A share of processor time of `processors` processors, as the rule reads it: for the
/// settings, from the facts, and for `task.topology.simulate`, from its arguments.
fn quota_of(processors: f64) -> CpuQuota {
    CpuQuota {
        runtime_us: crate::participant::fraction_of(NanoDuration(QUOTA_PERIOD_US), processors)
            .max(1),
        period_us: QUOTA_PERIOD_US,
    }
}

/// The closed list of the codes of the domain `task` (`commandes.md` §3.5.3; §4, amendments
/// 5 point 14, 13, 14, 15, 16, 20, 21 point 16): those of the participants, of the graphs and
/// of the topology, each declared once where it is raised.
pub static CODE_LISTS: &[&[&ErrorCode]] = &[
    crate::participant::codes::ALL,
    crate::graph::codes::ALL,
    t3dd_topology::codes::ALL,
];

/// Every code of the domain `task`, in the order of `CODE_LISTS`.
pub fn task_codes() -> impl Iterator<Item = &'static ErrorCode> {
    CODE_LISTS.iter().flat_map(|list| list.iter().copied())
}
