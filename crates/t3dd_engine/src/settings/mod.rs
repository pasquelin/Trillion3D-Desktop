//! The two sets of the facade and what it inscribes (docs/design/core.md §3.7, §9, amendments
//! 24 and 25 points 3, 4, 6, 11 to 14): `EngineCoreSettings` for the crates of layer 0,
//! `CommandCoreSettings` for `t3dd_command`, both declared here; inscribed as their crates
//! declare them, the sets `setting.*`, `task.*`, `ecs.*`, `frame.*` and those the program of
//! a host passes. A key inscribed twice stops the start, both sets named.

pub mod apply;
pub mod boundary;
pub mod build;
pub mod command;
pub mod foundation;
pub mod memory;

use t3dd_base::ModuleName;
use t3dd_ecs::settings::EcsSettings;
use t3dd_frame::settings::{
    FrameClockSourceSettings, FrameLockstepSettings, FrameMailboxSettings, FrameOutputSettings,
    FramePacingSettings, FramePipelineSettings, FrameSimSettings, FrameTimeSettings,
    FrameTracksSettings, FrameVariableStepSettings, FrameWaitSettings,
};
use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::commands::{FileSettings, SETTING_MODULE, UserSettings};
use t3dd_settings::{
    Address, Lookup, Position, SettingSetDecl, SettingsBuilder, SettingsError, SettingsRegistry,
};
use t3dd_tasks::{
    GraphTableSettings, TaskBackgroundSettings, TaskDedicatedClassSettings,
    TaskDedicatedStackSettings, TaskEditorSettings, TaskFixedTaskSlotsSettings,
    TaskGlobalQueueSlotsSettings, TaskJobSlotsSettings, TaskNoiseSettings, TaskPanicSettings,
    TaskPerfHintSettings, TaskPortsSettings, TaskRuleSettings, TaskServiceSettings,
    TaskSettingSets, TaskSettings, TaskSpinCalibrationSettings, TaskSpinRatioSettings,
    TaskSpinSettings, TaskStackSettings, TaskTestSettings, TaskThreadsSettings,
    TaskThrottleSettings, TaskTopologySettings,
};

use self::build::BUILD_SETS;
use self::command::{
    COMMAND_SETS, CommandCoreSettings, CommandEnvelopeSettings, CommandPlaySettings,
    CommandSearchSettings, CommandSettings, ConfirmationSettings, EventSettings, GestureSettings,
    HistorySettings, JobSettings, PersistSettings, ScriptSettings, SessionSettings,
};
use self::foundation::{
    EngineSettings, FOUNDATION_SETS, IdSettings, JOURNAL_CHANNELS, JournalSettings, NameSettings,
    ServiceOnlySettings, journal_channel_keys,
};
use self::memory::{
    MEMORY_SETS, MemoryAllocatorSettings, MemoryArenaSettings, MemoryBlockSettings,
    MemoryBudgetSettings, MemoryPoolSettings, MemoryPressureSettings, MemoryReleaseSettings,
    MemorySets, MemorySettings, MemoryTrimSettings,
};
use crate::boot::error::{self, EngineError};

/// The module the facade declares its two sets for: the foundation.
pub const FACADE_MODULE: ModuleName = ModuleName("engine");

/// The module of the world, whose sets the facade inscribes.
const ECS_MODULE: ModuleName = ModuleName("ecs");

/// The module of the conductor, whose sets the facade inscribes.
const FRAME_MODULE: ModuleName = ModuleName("frame");

/// Every set of the conductor, as `t3dd_frame` declares them.
pub const FRAME_SETS: &[&SettingSetDecl] = &[
    FrameTimeSettings::DECL,
    FrameTracksSettings::DECL,
    FramePipelineSettings::DECL,
    FrameSimSettings::DECL,
    FrameVariableStepSettings::DECL,
    FrameLockstepSettings::DECL,
    FrameMailboxSettings::DECL,
    FrameClockSourceSettings::DECL,
    FrameOutputSettings::DECL,
    FramePacingSettings::DECL,
    FrameWaitSettings::DECL,
];

/// The sets `EngineCoreSettings` gathers: the crates of layer 0 and the engine.
pub fn engine_core_sets() -> impl Iterator<Item = &'static SettingSetDecl> {
    MEMORY_SETS
        .iter()
        .chain(FOUNDATION_SETS)
        .chain(BUILD_SETS)
        .copied()
}

/// The sets `CommandCoreSettings` gathers.
pub fn command_core_sets() -> impl Iterator<Item = &'static SettingSetDecl> {
    COMMAND_SETS.iter().copied()
}

/// The module a set of a host is inscribed for: the first segment of its domain.
fn module_of(set: &'static SettingSetDecl) -> ModuleName {
    ModuleName(set.domain.split('.').next().unwrap_or(set.domain))
}

/// Inscribes `set` for `module`: a key that another set holds already stops the start, both
/// sets named.
fn inscribe(
    builder: &mut SettingsBuilder,
    module: ModuleName,
    set: &'static SettingSetDecl,
) -> Result<(), EngineError> {
    builder
        .add_set(module, set)
        .map_err(|refused| match refused {
            SettingsError::Duplicate(name) => {
                let other = match builder.decl_index().lookup(name) {
                    Lookup::Found { key, .. } => builder
                        .decl_index()
                        .location(key)
                        .map_or("a set of the registry", |(held, _)| held.type_name),
                    Lookup::ModuleAbsent(_) | Lookup::Unknown => "a set of the registry",
                };
                error::key_twice(name, other, set.type_name)
            }
            other => error::declaration(set.type_name, &other),
        })
}

/// Inscribes every set of the host, in a fixed order: those of the registry of settings and of
/// the scheduler first, as their crates declare them; the two of the facade; the world, the
/// conductor; the sets the program passes (`host_sets`). The keys of `journal.level.*` are the
/// channels of the journal known now.
pub fn inscribe_every_set(
    builder: &mut SettingsBuilder,
    host_sets: &[&'static SettingSetDecl],
) -> Result<(), EngineError> {
    for set in [FileSettings::DECL, UserSettings::DECL] {
        inscribe(builder, SETTING_MODULE, set)?;
    }
    t3dd_tasks::declare_sets(builder).map_err(|refused| error::declaration("task.*", &refused))?;
    builder.declare_keys(JOURNAL_CHANNELS, &journal_channel_keys());
    for set in engine_core_sets().chain(command_core_sets()) {
        inscribe(builder, FACADE_MODULE, set)?;
    }
    for set in EcsSettings::SETS {
        inscribe(builder, ECS_MODULE, set)?;
    }
    for set in FRAME_SETS {
        inscribe(builder, FRAME_MODULE, set)?;
    }
    for set in host_sets {
        inscribe(builder, module_of(set), set)?;
    }
    Ok(())
}

/// The running values of `set`, as its type; its declared defaults where the registry holds
/// none, which an inscribed set never is.
pub(crate) fn resolved<T: Reflect + Clone + Default>(
    registry: &SettingsRegistry,
    set: &'static SettingSetDecl,
) -> T {
    registry
        .current(set, None)
        .and_then(|values| value_as::<T>(values))
        .cloned()
        .unwrap_or_default()
}

/// Whether a source other than the declared default gives `name`: a rule of the scheduler is
/// then replaced by the value of the author.
pub fn authored(registry: &SettingsRegistry, name: &str) -> bool {
    match registry.decl_index().lookup(name) {
        Lookup::Found { key, .. } => !matches!(
            registry.position(key, Address::Common),
            Some(Position::Default { .. }) | None
        ),
        Lookup::ModuleAbsent(_) | Lookup::Unknown => false,
    }
}

/// The resolved values of every set `memory.*`.
pub fn memory_sets(registry: &SettingsRegistry) -> MemorySets {
    MemorySets {
        arena: resolved::<MemoryArenaSettings>(registry, MemoryArenaSettings::DECL),
        pool: resolved::<MemoryPoolSettings>(registry, MemoryPoolSettings::DECL),
        trim: resolved::<MemoryTrimSettings>(registry, MemoryTrimSettings::DECL),
        release: resolved::<MemoryReleaseSettings>(registry, MemoryReleaseSettings::DECL),
        allocator: resolved::<MemoryAllocatorSettings>(registry, MemoryAllocatorSettings::DECL),
        pressure: resolved::<MemoryPressureSettings>(registry, MemoryPressureSettings::DECL),
        block: resolved::<MemoryBlockSettings>(registry, MemoryBlockSettings::DECL),
        budget: resolved::<MemoryBudgetSettings>(registry, MemoryBudgetSettings::DECL),
        memory: resolved::<MemorySettings>(registry, MemorySettings::DECL),
    }
}

/// The resolved values of every set of `t3dd_command`.
pub fn command_sets(registry: &SettingsRegistry) -> CommandCoreSettings {
    CommandCoreSettings {
        command: resolved::<CommandSettings>(registry, CommandSettings::DECL),
        search: resolved::<CommandSearchSettings>(registry, CommandSearchSettings::DECL),
        play: resolved::<CommandPlaySettings>(registry, CommandPlaySettings::DECL),
        envelope: resolved::<CommandEnvelopeSettings>(registry, CommandEnvelopeSettings::DECL),
        job: resolved::<JobSettings>(registry, JobSettings::DECL),
        event: resolved::<EventSettings>(registry, EventSettings::DECL),
        session: resolved::<SessionSettings>(registry, SessionSettings::DECL),
        script: resolved::<ScriptSettings>(registry, ScriptSettings::DECL),
        gesture: resolved::<GestureSettings>(registry, GestureSettings::DECL),
        confirmation: resolved::<ConfirmationSettings>(registry, ConfirmationSettings::DECL),
        history: resolved::<HistorySettings>(registry, HistorySettings::DECL),
        persist: resolved::<PersistSettings>(registry, PersistSettings::DECL),
    }
}

/// The resolved values of every set `task.*`.
pub fn task_sets(registry: &SettingsRegistry) -> TaskSettingSets {
    TaskSettingSets {
        task: resolved::<TaskSettings>(registry, TaskSettings::DECL),
        service: resolved::<TaskServiceSettings>(registry, TaskServiceSettings::DECL),
        spin_ratio: resolved::<TaskSpinRatioSettings>(registry, TaskSpinRatioSettings::DECL),
        spin_calibration: resolved::<TaskSpinCalibrationSettings>(
            registry,
            TaskSpinCalibrationSettings::DECL,
        ),
        stack: resolved::<TaskStackSettings>(registry, TaskStackSettings::DECL),
        dedicated_stack: resolved::<TaskDedicatedStackSettings>(
            registry,
            TaskDedicatedStackSettings::DECL,
        ),
        dedicated_class: resolved::<TaskDedicatedClassSettings>(
            registry,
            TaskDedicatedClassSettings::DECL,
        ),
        graphs: resolved::<GraphTableSettings>(registry, GraphTableSettings::DECL),
        ports: resolved::<TaskPortsSettings>(registry, TaskPortsSettings::DECL),
        timer: resolved::<t3dd_tasks::TaskTimerSettings>(
            registry,
            t3dd_tasks::TaskTimerSettings::DECL,
        ),
        background: resolved::<TaskBackgroundSettings>(registry, TaskBackgroundSettings::DECL),
        steal: resolved::<t3dd_tasks::TaskStealSettings>(
            registry,
            t3dd_tasks::TaskStealSettings::DECL,
        ),
        perf_hint: resolved::<TaskPerfHintSettings>(registry, TaskPerfHintSettings::DECL),
        editor: resolved::<TaskEditorSettings>(registry, TaskEditorSettings::DECL),
        throttle: resolved::<TaskThrottleSettings>(registry, TaskThrottleSettings::DECL),
        panic: resolved::<TaskPanicSettings>(registry, TaskPanicSettings::DECL),
        topology: resolved::<TaskTopologySettings>(registry, TaskTopologySettings::DECL),
        test: resolved::<TaskTestSettings>(registry, TaskTestSettings::DECL),
        rule: resolved::<TaskRuleSettings>(registry, TaskRuleSettings::DECL),
        job_slots: resolved::<TaskJobSlotsSettings>(registry, TaskJobSlotsSettings::DECL),
        global_queue_slots: resolved::<TaskGlobalQueueSlotsSettings>(
            registry,
            TaskGlobalQueueSlotsSettings::DECL,
        ),
        fixed_task_slots: resolved::<TaskFixedTaskSlotsSettings>(
            registry,
            TaskFixedTaskSlotsSettings::DECL,
        ),
        noise: resolved::<TaskNoiseSettings>(registry, TaskNoiseSettings::DECL),
        spin: resolved::<TaskSpinSettings>(registry, TaskSpinSettings::DECL),
        threads: resolved::<TaskThreadsSettings>(registry, TaskThreadsSettings::DECL),
    }
}

/// The values of the foundation the facade reads apart from the sets it applies.
pub struct Foundation {
    /// `journal.*`.
    pub journal: JournalSettings,
    /// `name.*`.
    pub name: NameSettings,
    /// `id.*`.
    pub id: IdSettings,
    /// `engine.*`.
    pub engine: EngineSettings,
    /// `engine.service_only.*`.
    pub service_only: ServiceOnlySettings,
}

/// The resolved values of the journal, the names, the identities and the engine.
pub fn foundation(registry: &SettingsRegistry) -> Foundation {
    Foundation {
        journal: resolved::<JournalSettings>(registry, JournalSettings::DECL),
        name: resolved::<NameSettings>(registry, NameSettings::DECL),
        id: resolved::<IdSettings>(registry, IdSettings::DECL),
        engine: resolved::<EngineSettings>(registry, EngineSettings::DECL),
        service_only: resolved::<ServiceOnlySettings>(registry, ServiceOnlySettings::DECL),
    }
}

/// Whether `set` is one of `sets`, by its address: the identity of a set.
pub fn is_one_of(set: &'static SettingSetDecl, sets: &[&'static SettingSetDecl]) -> bool {
    sets.iter().any(|held| core::ptr::eq(*held, set))
}
