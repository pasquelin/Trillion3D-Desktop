//! Work-stealing task scheduler and per-frame dependency graph.
//!
//! Work package P1. Design: `docs/design/ordonnanceur.md` (lots L2 to L5).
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
mod output;
mod participant;
mod probe;
mod queue;
mod sleep;
mod threads;
mod timer;
mod wait;
#[cfg(test)]
mod wake_model;

pub use commands::{
    AudioFallback, AutoOff, AutoOnOff, CODE_LISTS, DedicatedClass, EditorClass, FrameClass,
    FrameHelps, GraphTableSettings, OnPanic, PauseAtThermal, PinWorkers, SYSTEM_RESUMED,
    ServiceClass, ServiceHelps, SimulateArgs, SimulatedLevel, TASK_MODULE, TASK_SET, THROTTLED,
    TaskBackgroundSettings, TaskDedicatedClassSettings, TaskDedicatedStackSettings,
    TaskEditorSettings, TaskEventWords, TaskEvents, TaskPanicSettings, TaskPerfHintSettings,
    TaskPortsSettings, TaskServiceSettings, TaskSettingSets, TaskSettings,
    TaskSpinCalibrationSettings, TaskSpinRatioSettings, TaskStackSettings, TaskStealSettings,
    TaskTestSettings, TaskThrottleSettings, TaskTimerSettings, TaskTopologySettings,
    ThrottleEvents, UNTHROTTLED, WakeChoice, declare_sets, service_class_rule, task_codes,
};
pub use counters::Counter;
pub use diagnostics::{
    AbsentEntry, CounterValue, DomainEntry, EnergyEntry, GraphEntry, GraphList, GraphReport,
    LaneEntry, LaneList, LevelEntry, LevelMeasureEntry, NodeEntry, ProbeEntry, SchedulerHandle,
    StatusReport, SuspendedEntry, ThreadEntry, ThreadList, TimerEntry, TimerList, TopologyReport,
    WorkerEntry, WorkerList, WorkerRuleEntry,
};
pub use fixed::{TaskKind, TaskPayload, TaskTraits};
pub use graph::{
    AccessKey, AccessSet, BindError, BindRefused, BoundGraph, CompiledGraph, CompletionPort,
    Determinism, ExclusiveOutcome, ExclusiveTask, FrameTask, GpuVariantId, GraphConfig, GraphError,
    GraphSlot, GraphSpec, InstallRefused, MOST_BLOCKS, MOST_GRAPHS, MOST_NODES, MOST_ROWS,
    MilestoneRef, ModulePresence, NodeId, NodeKind, NodeOrigin, NodeReading, NodeSpec,
    OrderConstraint, PanicPolicy, PlanInput, PortId, RunInput, RunOutcome, RunRefused, RunReport,
    RunTicket, SuspendedSystem, TaskFault, VersionBase, WorkPlan, codes as graph_codes,
};
pub use job::{
    JOB_SLOTS_LEAST, JOB_SLOTS_MAX, JOB_SLOTS_MIN, JOB_SLOTS_PER_PARTICIPANT, JobConfig, JobHandle,
    JobRunner, JobSpawner, JobStatus, JobTraits, PAUSE_AT_THERMAL_LEAST, STEP_OVERRUNS_LEAST,
    STEP_OVERRUNS_MOST, SteppedJob, SteppedJobState,
};
pub use lane::{Lane, LaneClosed, LaneConfig, LaneReading, LaneSpec, MAX_LANES_MOST};
pub use local::WorkerLocal;
pub use output::{BlockCase, BlockOutput, OutputError};
pub use participant::{
    ApplyReport, AttachedId, AttachedRole, AttachedThread, CalibrationReport, Choice, Count,
    DEFAULT_FACTOR_MARGIN, DEFAULT_FRAME_PERIOD, DEFAULT_LEVEL_CALIBRATION,
    DEFAULT_REREAD_INTERVAL, DEFAULT_REREAD_INTERVAL_MS, FIXED_TASKS_MIN,
    FIXED_TASKS_PER_PARTICIPANT, Family, FrameHelpsBackground, GLOBAL_SLOTS_MIN,
    GLOBAL_SLOTS_PER_PARTICIPANT, Hysteresis, LevelMeasureReport, NoPerfHint, NodeRank, OsThreadId,
    PERF_HINT_QUEUE_SLOTS_MAX, PERF_HINT_QUEUE_SLOTS_MIN, PROBE_AGE_INTERVALS, PROBE_AGE_LEAST_MS,
    PROBE_AGE_MOST_MS, ParticipantIndex, PerfHintSink, PerfHintState, ProbeValue, PumpReport,
    RunWait, Scheduler, SchedulerConfig, SchedulerStatus, SpinCalibration, StopReport, TaskContext,
    TaskError, TaskHandle, ThrottleConfig, ThrottleReading, WaitReport, WakePolicy, WorkerCounts,
    codes, probe_age_rule_ms,
};
#[cfg(feature = "allocation-probe")]
pub use probe::install_allocation_probe;
pub use probe::{ProbeStatus, ProbedTask};
pub use queue::Band;
pub use sleep::SPIN_CALIBRATION_MAX;
pub use threads::{
    CoreOccupancy, DedicatedContext, DedicatedRole, DedicatedSpec, DedicatedThread, NativeThreads,
    NoThreads, PinState, ThreadKind, ThreadProvider, ThreadRecord, ThreadState,
};
pub use timer::{
    MAX_TIMERS_MOST, TIMER_SLACK_US_MOST, TOLERANCE_FRACTION_MOST, TimerConfig, TimerHandle,
    TimerReading, TimerSpec, TimerStatus,
};
