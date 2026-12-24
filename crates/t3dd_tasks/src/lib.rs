//! Work-stealing task scheduler and per-frame dependency graph.
//!
//! Work package P1. Design: `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (lots L2 to L5).
//!
//! One scheduler for all the work of the processor, which never supposes the machine it runs
//! on: two families of workers whose numbers are a rule of what the process may use
//! (`t3dd_topology`), four bands of priority shared by every queue, a fixed queue per
//! participant that others steal from, global queues of a capacity fixed at start, a sleep
//! that costs nothing and loses no wake, a spinning calibrated on the cost of a wake of this
//! machine, tasks of fixed payload taken from a reserve and boxed tasks, attached and
//! dedicated threads, an arena lent to each task, values per participant, counters, the
//! families that follow the topology without restarting, the speed probe against a bridled
//! process, and threads that come from a provider — the system's, or none at all. Lot L4 adds
//! the lanes (sequencer and limiter, prerequisites that stop the head), the timers grouped
//! by their tolerance, and the background jobs — those of the commands, run through
//! `JobRunner`, and the jobs in steps of the engine, which give way to energy when they are
//! of the background.
//!
//! No allocation per task in steady state, no lock on the path of a frame, nothing
//! `unsafe`.

mod atomics;
mod commands;
mod counters;
mod diagnostics;
mod fixed;
mod graph;
mod job;
mod lane;
mod local;
mod node_catch;
mod opener;
mod output;
mod participant;
mod preparation;
mod priming;
#[cfg(test)]
mod priming_model;
mod probe;
mod queue;
mod sleep;
mod threads;
mod timer;
mod wait;
#[cfg(test)]
mod wake_model;

/// The marker of each command `task.*`: its name (`NAME`) and its reference (`REF`).
pub use commands::markers::*;
pub use commands::{
    AudioFallback, AutoOff, CODE_LISTS, DedicatedClass, EditorClass, FrameClass,
    GraphTableSettings, InPlayClass, KEPT_PLACES, OnPanic, PauseAtThermal, PreparationClass,
    PreparationSetEntry, PreparationStatus, SYSTEM_RESUMED, ServiceClass, ServiceHelps,
    SimulateArgs, SimulatedLevel, TASK_MODULE, TASK_SET, TASK_SETS, THROTTLED,
    TaskBackgroundSettings, TaskDedicatedClassSettings, TaskDedicatedStackSettings,
    TaskEditorSettings, TaskEvents, TaskFixedTaskSlotsSettings, TaskGlobalQueueSlotsSettings,
    TaskJobSlotsSettings, TaskNoiseSettings, TaskPanicSettings, TaskPerfHintSettings,
    TaskPortsSettings, TaskPreparationSettings, TaskPrimingSettings, TaskRuleSettings,
    TaskServiceSettings, TaskSettingSets, TaskSettings, TaskSpinCalibrationSettings,
    TaskSpinRatioSettings, TaskSpinSettings, TaskStackSettings, TaskStealSettings,
    TaskTestSettings, TaskThreadsSettings, TaskThrottleSettings, TaskTimerSettings,
    TaskTopologySettings, ThrottleEvents, UNTHROTTLED, WORKER_PANIC_FAMILY, WORKER_PANIC_HEAD,
    WORKER_PANIC_ORIGIN, WORKER_PANIC_PLACE, declare_sets, machine_of_levels, service_class_rule,
    task_codes,
};
pub use counters::Counter;
pub use diagnostics::{
    AbsentEntry, CounterValue, DomainEntry, EnergyEntry, GraphEntry, GraphList, GraphReport,
    HostWake, LaneEntry, LaneList, LevelEntry, LevelMeasureEntry, NodeEntry, ProbeEntry,
    SchedulerHandle, StatusReport, SuspendedEntry, ThreadEntry, ThreadList, TimerEntry, TimerList,
    TopologyReport, WorkerEntry, WorkerList, WorkerRuleEntry,
};
pub use fixed::{TaskKind, TaskPayload, TaskTraits};
pub use graph::{
    AccessKey, AccessSet, BindError, BindRefused, BoundGraph, CompiledGraph, CompletionPort,
    Determinism, ExclusiveOutcome, ExclusiveTask, FrameTask, GpuVariantId, GraphCompiler,
    GraphConfig, GraphError, GraphSlot, GraphSpec, InstallRefused, MOST_BLOCKS, MOST_GRAPHS,
    MOST_NODES, MOST_ROWS, MilestoneRef, ModulePresence, NodeActivity, NodeId, NodeKind,
    NodeOrigin, NodeReading, NodeSpec, OrderConstraint, PanicPolicy, PlanInput, PortId, RunInput,
    RunOutcome, RunRefused, RunReport, RunTicket, SuspendedSystem, SuspensionMark, TaskFault,
    VersionBase, WorkPlan, codes as graph_codes,
};
pub use job::{
    JobConfig, JobHandle, JobRunner, JobSpawner, JobStatus, JobTraits, SteppedJob, SteppedJobState,
};
pub use lane::{Lane, LaneActivity, LaneClosed, LaneConfig, LaneReading, LaneSpec};
pub use local::WorkerLocal;
pub use node_catch::NodeCatch;
pub use opener::{OwnedReport, TaskOpener};
pub use output::{BlockCase, BlockOutput, OutputError};
pub use participant::{
    ApplyReport, AttachedId, AttachedRole, AttachedThread, CalibrationReport, CallingThread,
    Choice, Count, Family, FrameHelpsBackground, Hysteresis, LevelMeasureReport, LoopPlayer,
    LoopSleep, NoPerfHint, NodeRank, OsThreadId, ParticipantIndex, PerfHintSink, PerfHintState,
    ProbeValue, PumpReport, ReserveRule, RunWait, Scheduler, SchedulerConfig, SchedulerControl,
    SchedulerStatus, SettingNumber, SpinCalibration, StopReport, TaskContext, TaskError,
    TaskHandle, ThrottleConfig, ThrottleReading, WaitReport, WakePolicy, WorkerArenaCounts,
    WorkerCounts, calling_thread, codes, on_conductor_thread, probe_age_rule_ms,
};
pub use preparation::{
    GuardConfig, GuardStage, HelperSet, InPlayMode, PreparationConfig, PreparationWindow,
    WindowKind,
};
pub use priming::{Priming, PrimingEntry, PrimingKind, PrimingList, PrimingSpec, PrimingState};
pub use probe::{ProbeStatus, ProbedTask};
#[cfg(feature = "allocation-probe")]
pub use probe::{ThreadMeasure, install_allocation_probe};
pub use queue::Band;
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub use sleep::WAKE_CALIBRATION_THREADS;
// The aids the tests of the crates that run work on a scheduler share. Exception (1) of the rule
// of the aids of tests (docs/regles/07-conventions-rust.md; `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, the audit of the code of the crate: point
// 1): declared under the option `test-support` alone, for `SchedulerConfig::for_tests`, which the
// tests of `t3dd_gpu_metal` call under the profile `bridge-alloc`, without the debug
// assertions, as they build the graph of the images themselves (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4);
// every other item of the module carries the two barriers.
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
pub use sleep::{SPIN_CLOCK_READ_EVERY, SPIN_CLOCK_READ_EVERY_DEFAULT, TIMEKEEPER_THREAD};
pub use threads::{
    CoreOccupancy, DedicatedContext, DedicatedRole, DedicatedSpec, DedicatedThread, NativeThreads,
    NoThreads, PinState, TaskOwner, ThreadKind, ThreadProvider, ThreadRecord, ThreadState,
    ThreadWatch,
};
pub use timer::{TimerConfig, TimerHandle, TimerReading, TimerSpec, TimerStatus};

/// Fixed (format): the channel of the journal of the scheduler, which its crate writes and the
/// facade lists with its owner: another name than `TASK_MODULE`, a channel of the journal, that
/// happens to be the same word; one may change without the other.
pub const CHANNEL: &str = "task";
