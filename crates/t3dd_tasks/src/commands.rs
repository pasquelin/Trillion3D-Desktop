//! What the scheduler offers to the commands and to the settings (`docs/design/ordonnanceur.md`
//! §9, lot L5): the settings `task.*`, declared by the derivation of `t3dd_settings`; the
//! commands `task.*` and their topics, declared by the macros of `t3dd_command`, which read the
//! scheduler through the state the facade publishes with the registry (`SchedulerHandle`); and
//! the closed list of the codes of the domain `task`.

mod declared;
mod settings;
mod topics;

pub use declared::{
    SET as TASK_SET, SYSTEM_RESUMED, SimulateArgs, SimulatedLevel, THROTTLED, UNTHROTTLED,
};
pub use settings::{
    AudioFallback, AutoOff, AutoOnOff, DedicatedClass, EditorClass, FrameClass, FrameHelps,
    GraphTableSettings, OnPanic, PauseAtThermal, PinWorkers, ServiceClass, ServiceHelps,
    TASK_MODULE, TaskBackgroundSettings, TaskDedicatedClassSettings, TaskDedicatedStackSettings,
    TaskEditorSettings, TaskPanicSettings, TaskPerfHintSettings, TaskPortsSettings,
    TaskServiceSettings, TaskSettingSets, TaskSettings, TaskSpinCalibrationSettings,
    TaskSpinRatioSettings, TaskStackSettings, TaskStealSettings, TaskTestSettings,
    TaskThrottleSettings, TaskTimerSettings, TaskTopologySettings, WakeChoice, declare_sets,
    service_class_rule,
};
pub(crate) use settings::{service_helps_on, service_spin_ratio};
pub use topics::{TaskEventWords, TaskEvents, ThrottleEvents};

use t3dd_base::ErrorCode;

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
