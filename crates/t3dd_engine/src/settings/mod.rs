//! The two sets of the facade and what it inscribes (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/006-core-demarrage-allumage-entretien-arr.md §3.7,
//! §9): `EngineCoreSettings` for the crates of layer 0,
//! `CommandCoreSettings` for `t3dd_command`, both declared here; inscribed as their crates
//! declare them, the sets `setting.*`, `task.*`, `ecs.*` (`ecs.spatial.*` among them),
//! `frame.*` and those the program of a host passes. A key inscribed twice stops the start, both sets named.

pub(crate) mod apply;
pub mod boundary;
pub mod build;
pub mod command;
pub mod foundation;
pub mod memory;

use t3dd_base::{HostProfile, ModuleName};
use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::commands::SETTING_MODULE;
use t3dd_settings::{
    Address, DeclaredKey, Lookup, Position, SettingSetDecl, SettingsBuilder, SettingsError,
    SettingsRegistry,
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
    COMMAND_SETS, CommandCoreSettings, CommandEnvelopeSettings, CommandLocalSettings,
    CommandPlaySettings, CommandSearchSettings, CommandSettings, ConfirmationSettings,
    EventSettings, GestureSettings, HistorySettings, JobSettings, PersistSettings, ScriptSettings,
    SessionSettings,
};
use self::foundation::{
    FOUNDATION_SETS, IdSettings, JOURNAL_CHANNELS, ServiceOnlySettings, journal_level_keys,
};
use self::memory::{
    MEMORY_SETS, MemoryAllocatorSettings, MemoryArenaSettings, MemoryBlockSettings,
    MemoryBudgetSettings, MemoryPoolSettings, MemoryPressureSettings, MemoryReleaseSettings,
    MemorySets, MemorySettings, MemoryTrimSettings,
};
use crate::boot::error::{self, EngineError};

/// The module the facade declares its two sets for: the foundation; the editor puts its settings
/// in force under it.
pub const FACADE_MODULE: ModuleName = ModuleName("engine");

/// The sets `EngineCoreSettings` gathers: the crates of layer 0 and the engine.
pub(crate) fn engine_core_sets() -> impl Iterator<Item = &'static SettingSetDecl> {
    MEMORY_SETS
        .iter()
        .chain(FOUNDATION_SETS)
        .chain(BUILD_SETS)
        .copied()
}

/// The sets `CommandCoreSettings` gathers.
pub(crate) fn command_core_sets() -> impl Iterator<Item = &'static SettingSetDecl> {
    COMMAND_SETS.iter().copied()
}

/// The module a set of a host is inscribed for: the first segment of its domain.
fn module_of(set: &'static SettingSetDecl) -> ModuleName {
    ModuleName(
        set.domain
            .split_once('.')
            .map_or(set.domain, |(module, _)| module),
    )
}

/// Inscribes `set` for `module`: a key that another set holds already stops the start, both
/// sets named.
pub(crate) fn inscribe(
    builder: &mut SettingsBuilder,
    module: ModuleName,
    set: &'static SettingSetDecl,
) -> Result<(), EngineError> {
    builder
        .add_set(module, set)
        .map_err(|refused| refusal(builder, set, &refused))
}

/// What stops the start when `builder` refused `set`: a key that another set holds already, both
/// sets named; any other refusal, the set named.
fn refusal(
    builder: &SettingsBuilder,
    set: &'static SettingSetDecl,
    refused: &SettingsError,
) -> EngineError {
    match refused {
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
        other => error::declaration(set.type_name, other),
    }
}

/// Inscribes every set of the host, in a fixed order: those of the registry of settings and of
/// the scheduler first, as their crates declare them; the two of the facade; the world, the
/// conductor; the sets the program passes (`host_sets`). The keys of `journal.level.*` are the
/// channels of the journal frozen now, each as it was declared at the freeze (a second host of the
/// process keeps the channels of the first), with its default for a host of `profile`
/// (`journal_level_keys`); those of `frame.family.*.budget_permille`, `families`,
/// the families of systems of the modules of the host, each with its default (none for a host
/// without a track), declared once, before the sets of the conductor that read them; those of
/// `ecs.relation.on_target_destroyed.*`, the types of link of `world_sets` (the sets of
/// components of the main world: the socle's, the step's and each module present's), declared
/// with their set, which is never inscribed without them (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md amendment 52 point
/// 4, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 49 point 2).
pub(crate) fn inscribe_every_set(
    builder: &mut SettingsBuilder,
    host_sets: &[&'static SettingSetDecl],
    profile: HostProfile,
    families: &[DeclaredKey],
    world_sets: &[&'static t3dd_ecs::ComponentSet],
) -> Result<(), EngineError> {
    for set in t3dd_settings::SETTING_SETS {
        inscribe(builder, SETTING_MODULE, set)?;
    }
    t3dd_tasks::declare_sets(builder).map_err(|refused| error::declaration("task.*", &refused))?;
    let frozen: Vec<t3dd_journal::ChannelDeclaration> = t3dd_journal::channels()
        .iter()
        .map(t3dd_journal::JournalChannel::declaration)
        .collect();
    builder.declare_keys(JOURNAL_CHANNELS, &journal_level_keys(profile, &frozen));
    for set in engine_core_sets().chain(command_core_sets()) {
        inscribe(builder, FACADE_MODULE, set)?;
    }
    // The world's, then the placement's, where the count of passes of the propagation is read.
    for set in t3dd_ecs::settings::inscribed_sets() {
        inscribe(builder, t3dd_ecs::MODULE_NAME, set)?;
    }
    let links = t3dd_ecs::settings::relation_keys(world_sets)
        .map_err(|refused| error::declared_keys(t3dd_ecs::settings::RELATION_KEYS, &refused))?;
    builder.declare_keys(t3dd_ecs::settings::RELATION_KEYS, &links);
    for set in t3dd_ecs::settings::RELATION_SETS {
        inscribe(builder, t3dd_ecs::MODULE_NAME, set)?;
    }
    builder.declare_keys(t3dd_frame::FAMILY_KEYS, families);
    // The sets of the conductor whose every setting has a reader; a refusal names its set.
    t3dd_frame::declare_sets_to_run(builder)
        .map_err(|(set, refused)| refusal(builder, set, &refused))?;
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

/// Whether the scheduler takes the running value of `name` as it is, in place of its own rule: a
/// source other than the declared default gives it, or gives the one that waits to replace it at a
/// reload; or a limit of the device brought the value of the rule within its bounds, which the
/// rule of the scheduler does not know. An entry `auto` leaves it to the rule.
pub(crate) fn authored(registry: &SettingsRegistry, name: &str) -> bool {
    let Lookup::Found { key, .. } = registry.decl_index().lookup(name) else {
        return false;
    };
    let written = |at: Position| !(matches!(at, Position::Default { .. }) || at.by_rule());
    registry
        .running_from(key, Address::Common)
        .is_some_and(|(running, clamped)| clamped || written(running))
        || registry.position(key, Address::Common).is_some_and(written)
}

/// Whether the running value of `name` comes from the rule of its setting, never because it
/// equals what the rule gives.
pub(crate) fn by_rule(registry: &SettingsRegistry, name: &str) -> bool {
    match registry.decl_index().lookup(name) {
        Lookup::Found { key, .. } => registry.running_by_rule(key, Address::Common) == Some(true),
        Lookup::ModuleAbsent(_) | Lookup::Unknown => false,
    }
}

/// The resolved values of every set `memory.*`.
pub(crate) fn memory_sets(registry: &SettingsRegistry) -> MemorySets {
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
pub(crate) fn command_sets(registry: &SettingsRegistry) -> CommandCoreSettings {
    CommandCoreSettings {
        command: resolved::<CommandSettings>(registry, CommandSettings::DECL),
        search: resolved::<CommandSearchSettings>(registry, CommandSearchSettings::DECL),
        play: resolved::<CommandPlaySettings>(registry, CommandPlaySettings::DECL),
        envelope: resolved::<CommandEnvelopeSettings>(registry, CommandEnvelopeSettings::DECL),
        local: resolved::<CommandLocalSettings>(registry, CommandLocalSettings::DECL),
        job: resolved::<JobSettings>(registry, JobSettings::DECL),
        event: resolved::<EventSettings>(registry, EventSettings::DECL),
        session: resolved::<SessionSettings>(registry, SessionSettings::DECL),
        script: resolved::<ScriptSettings>(registry, ScriptSettings::DECL),
        gesture: resolved::<GestureSettings>(registry, GestureSettings::DECL),
        confirmation: resolved::<ConfirmationSettings>(registry, ConfirmationSettings::DECL),
        history: resolved::<HistorySettings>(registry, HistorySettings::DECL),
        persist: resolved::<PersistSettings>(registry, PersistSettings::DECL),
        #[cfg(feature = "federation")]
        provider: resolved::<self::command::CommandProviderSettings>(
            registry,
            self::command::CommandProviderSettings::DECL,
        ),
    }
}

/// The resolved values of every set `task.*`.
pub(crate) fn task_sets(registry: &SettingsRegistry) -> TaskSettingSets {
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
        priming: resolved::<t3dd_tasks::TaskPrimingSettings>(
            registry,
            t3dd_tasks::TaskPrimingSettings::DECL,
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
        preparation: resolved::<t3dd_tasks::TaskPreparationSettings>(
            registry,
            t3dd_tasks::TaskPreparationSettings::DECL,
        ),
    }
}

/// The values of the foundation the facade reads apart from the sets it applies.
pub(crate) struct Foundation {
    /// `id.*`.
    pub id: IdSettings,
    /// `engine.service_only.*`.
    pub service_only: ServiceOnlySettings,
}

/// The resolved values of the identities and of the service loop.
pub(crate) fn foundation(registry: &SettingsRegistry) -> Foundation {
    Foundation {
        id: resolved::<IdSettings>(registry, IdSettings::DECL),
        service_only: resolved::<ServiceOnlySettings>(registry, ServiceOnlySettings::DECL),
    }
}

/// Whether `set` is one of `sets`, by its address: the identity of a set.
pub(crate) fn is_one_of(set: &'static SettingSetDecl, sets: &[&'static SettingSetDecl]) -> bool {
    sets.iter().any(|held| core::ptr::eq(*held, set))
}
